// SPDX-License-Identifier: GPL-3.0-or-later
//! Executes MCP tool calls on the GTK main thread: connection approval,
//! the "KI-Assistent verbunden" banner, access checks and confirmations.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;
use serde_json::{json, Value};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;
use crate::fileio::Guard;
use crate::mcp::{self, Access, Event, PeerInfo, ToolCall, DATA_NOTICE};
use crate::macro_rec::Origin;
use crate::path_policy::{self, Kind};

/// Largest amount of document text returned by one call.
const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
const MAX_FIND_RESULTS: i32 = 1000;
const MAX_LINE_TEXT_CHARS: usize = 300;

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}
/// An integer argument as i32 (lines, columns, counts); out of range → None.
/// (The protocol layer already refused wrong types and out-of-range values.)
fn arg_i(args: &Value, key: &str) -> Option<i32> {
    args.get(key).and_then(|v| v.as_i64()).and_then(|n| i32::try_from(n).ok())
}
/// Text for the document: line breaks normalized, NUL characters refused.
fn text_arg(args: &Value, key: &str) -> Result<String, String> {
    let t = arg_str(args, key).ok_or_else(|| format!("{key} is required"))?;
    if t.contains('\0') {
        return Err(format!("{key} contains NUL characters; binary content is not accepted"));
    }
    Ok(crate::document::normalize_eol(&t))
}
/// Text for a document: its line breaks already in the document's ending, so
/// the buffer's own conversion never has to step in (round 18: stepping in
/// broke the iterators of MCP and made GtkSourceView's replace-all loop).
fn in_doc_eol(d: &Document, text: &str) -> String {
    crate::textio::with_eol(&crate::document::normalize_eol(text), d.eol.get())
}
fn arg_b(args: &Value, key: &str) -> bool {
    args.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn pos(it: &gtk::TextIter) -> Value {
    json!({ "line": it.line() + 1, "column": it.line_offset() + 1 })
}

fn shorten(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars).collect();
        t.push('…');
        t
    }
}

fn cut_bytes(s: &str, max: usize) -> (String, bool) {
    if s.len() <= max {
        return (s.to_string(), false);
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    (s[..end].to_string(), true)
}

type Reply = Box<dyn FnOnce(Result<Value, String>)>;
/// Work that finishes later (file I/O, dialogs) and answers through `Reply`;
/// the guard carries the call's deadline into every dialog it opens.
type Action = Box<dyn FnOnce(&Rc<Editor>, Reply, Guard)>;

/// Result of a tool call: done now, or only after the person confirms.
enum Outcome {
    Done(Result<Value, String>),
    Async(Action),
    Confirm { heading: String, body: String, accept: &'static str, run: Action },
}

/// Issue #6: closes the document's tab for close_document. A hex window with
/// unsaved bytes asks first; the answer says what really happened, and
/// "modified" is cleared only right before the tab closes. `discard_ok`: the
/// person agreed to discard the document's changes (they were there before).
fn mcp_close_now(ed: &Rc<Editor>, d: &Rc<Document>, discard_ok: bool, reply: Reply) {
    let hexes = crate::hexview::unsaved(Some(d));
    let modified_before = d.is_modified();
    let (ed2, d2) = (ed.clone(), d.clone());
    let finish = move |ok: bool| {
        if !ok {
            return reply(Err("The user kept the document open (its hex view has unsaved bytes).".into()));
        }
        // the hex question's „Speichern“ put the bytes into the document: those
        // changes were not part of the agreement – the document stays open
        if d2.is_modified() && !(discard_ok && modified_before) {
            return reply(Err("The document stays open: it has unsaved changes now (the bytes of its hex view were applied).".into()));
        }
        d2.buffer.set_modified(false);
        ed2.close_doc(&d2);
        if ed2.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d2)) {
            return reply(Err("The document is still open.".into()));
        }
        reply(Ok(json!({ "closed": d2.id })))
    };
    if hexes.is_empty() {
        finish(true);
    } else {
        crate::hexview::confirm_unsaved(ed, hexes, finish);
    }
}

/// Longest wait for file system checks of one call (network shares can hang).
const FS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const FS_TIMEOUT_MSG: &str = "Timeout: the file system did not answer within 10 seconds (network share?).";

/// Runs blocking file system work in a worker thread with a time limit.
fn in_background(f: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Outcome {
    Outcome::Async(Box::new(move |_ed: &Rc<Editor>, reply: Reply, _guard: Guard| {
        glib::spawn_future_local(async move {
            match crate::fileio::blocking(FS_TIMEOUT, f).await {
                Some(r) => reply(r),
                None => reply(Err(FS_TIMEOUT_MSG.into())),
            }
        });
    }))
}

/// Debug builds only: answer confirmation dialogs automatically (self-test).
fn debug_env(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

/// The answer of compare_documents (runs in a worker thread).
fn compare_reply(a: &str, b: &str, name_a: &str, name_b: &str, o: crate::compare::Options, context: usize) -> Result<Value, String> {
    let deadline = Some(Instant::now() + std::time::Duration::from_secs(8));
    // issue #19: the comparison's own limits come localised – MCP answers in English
    let diff = crate::compare::diff(a, b, o, &|| false, deadline)
        .map_err(|_| format!("Too large to compare (more than {} MB or {} lines)", crate::compare::MAX_BYTES / 1024 / 1024, crate::compare::MAX_LINES))?
        .ok_or("the comparison was cancelled")?;
    let (add, del, chg) = diff.counts();
    let text = crate::compare::unified(a, b, &diff, name_a, name_b, context);
    let (text, truncated) = cut_bytes(&text, MAX_TEXT_BYTES);
    let mut head = format!("{add} lines added, {del} removed, {chg} changed ({} differences)", diff.blocks.len());
    if truncated {
        head.push_str("; diff truncated to 4 MB");
    }
    if diff.blocks.is_empty() {
        return Ok(Value::String(format!("{head}: the documents are equal{}.", if o.ignore_space || o.ignore_case { " (with the chosen options)" } else { "" })));
    }
    Ok(Value::String(format!("{head}\n{text}")))
}

/// Issue #12: the commands MCP's `run_command` may run – an explicit list of
/// its own (editing the text of the active tab), not the list of what a macro
/// records. No command that reads or writes the system clipboard may ever be
/// in it: "cut-line" (Ctrl+L puts the line into the clipboard), "bookmark-cut",
/// "bookmark-copy" and "bookmark-paste" are left out on purpose (an assistant
/// could read whatever the person copied, a password say, or put a command
/// into the clipboard that the person pastes later).
pub const MCP_COMMANDS: &[&str] = &[
    "duplicate-line", "delete-line", "transpose-line", "split-lines", "join-lines", "move-line-up",
    "move-line-down", "blank-line-above", "blank-line-below", "sort-lines", "sort-lines-desc",
    "sort-lines-nocase", "sort-lines-nocase-desc", "sort-lines-number", "sort-lines-number-desc",
    "sort-lines-length", "sort-lines-length-desc", "reverse-lines", "shuffle-lines", "sort-lines-locale",
    "sort-lines-locale-desc", "sort-lines-integer", "sort-lines-integer-desc", "sort-lines-decimal-comma",
    "sort-lines-decimal-comma-desc", "sort-lines-decimal-dot", "sort-lines-decimal-dot-desc",
    "spaces-to-tabs-all", "remove-duplicates", "remove-consecutive-duplicates", "remove-empty-lines",
    "remove-blank-lines", "trim-trailing", "trim-leading", "uppercase", "lowercase", "titlecase",
    "toggle-comment", "comment-add", "comment-remove", "block-comment", "tabs-to-spaces", "spaces-to-tabs",
    "insert-date", "find-next", "find-previous", "goto-brace", "bookmark-toggle", "mark-1", "mark-2",
    "mark-3", "mark-4", "mark-5", "clear-marks", "bookmark-next", "bookmark-previous", "undo", "redo",
    "unmark-1", "unmark-2", "unmark-3", "unmark-4", "unmark-5", "mark-next", "mark-previous", "sentencecase",
    "sentencecase-blend", "invertcase", "randomcase", "trim-both", "eol-to-space", "remove-unneeded-blanks",
    "select-between-braces", "select-find-next", "select-find-previous", "insert-date-long",
    "insert-date-custom", "bookmark-delete", "bookmark-delete-unmarked", "bookmark-invert", "json-format",
    "json-minify", "xml-format", "xml-minify", "base64-encode", "base64-decode", "base64url-encode",
    "base64url-decode", "url-encode", "url-decode", "hex-encode", "hex-decode", "fold", "unfold", "fold-all",
    "unfold-all", "fold-level-1", "fold-level-2", "fold-level-3", "fold-level-4", "fold-level-5",
    "fold-level-6", "fold-level-7", "fold-level-8", "unfold-level-1", "unfold-level-2", "unfold-level-3",
    "unfold-level-4", "unfold-level-5", "unfold-level-6", "unfold-level-7", "unfold-level-8",
];

/// Commands that touch the system clipboard (never in `MCP_COMMANDS`).
#[cfg_attr(not(test), allow(dead_code))]
pub const CLIPBOARD_COMMANDS: &[&str] = &["cut-line", "bookmark-cut", "bookmark-copy", "bookmark-paste", "copy", "cut", "paste", "clipboard-history"];

impl Editor {
    // ------------------------------------------------------------------
    // server lifecycle
    // ------------------------------------------------------------------

    pub fn start_mcp(self: &Rc<Self>) {
        if self.mcp_server.borrow().is_some() {
            return;
        }
        let (tx, rx) = async_channel::unbounded::<Event>();
        match mcp::Server::start(tx, self.settings.borrow().mcp_mode) {
            Ok(server) => {
                *self.mcp_path.borrow_mut() = Some(server.path.clone());
                *self.mcp_server.borrow_mut() = Some(server);
                let ed = Rc::downgrade(self);
                glib::spawn_future_local(async move {
                    while let Ok(ev) = rx.recv().await {
                        let Some(ed) = ed.upgrade() else { break };
                        match ev {
                            Event::Connected { conn, peer, approve } => ed.mcp_on_connect(conn, peer, approve),
                            Event::Disconnected { conn } => ed.mcp_on_disconnect(conn),
                            Event::Call(call) => ed.mcp_on_call(call),
                        }
                    }
                });
            }
            Err(e) => {
                eprintln!("kladde: MCP interface not started: {e}");
                self.show_error(crate::i18n::t("KI-Schnittstelle nicht gestartet"), &e.to_string());
            }
        }
    }

    /// A connection ended: its program's approval goes with its last connection.
    fn mcp_on_disconnect(&self, conn: u64) {
        self.mcp_cancel_running(Some(conn));
        self.mcp_conns.borrow_mut().remove(&conn);
        let owner = self.mcp_conn_owner.borrow_mut().remove(&conn);
        if let Some(identity) = owner {
            if !self.mcp_conn_owner.borrow().values().any(|v| *v == identity) {
                self.mcp_approved.borrow_mut().remove(&identity);
            }
        }
        self.update_mcp_banner();
    }

    /// Sets the cancel flag of running calls (of one connection or all): their
    /// dialogs close with the safe answer and nothing more is executed.
    fn mcp_cancel_running(&self, conn: Option<u64>) {
        self.mcp_running.borrow_mut().retain(|(c, flag)| {
            if conn.is_none_or(|x| x == *c) {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
                false
            } else {
                // finished calls (nobody else holds the flag) are forgotten
                std::sync::Arc::strong_count(flag) > 1
            }
        });
    }

    /// Answers all open MCP confirmation dialogs with "no" and closes them.
    fn mcp_close_dialogs(&self) {
        self.mcp_cancel_running(None);
        let dialogs: Vec<_> = self.mcp_dialogs.borrow_mut().drain(..).collect();
        for (dialog, deny) in dialogs {
            deny(false);
            if let Some(d) = dialog.upgrade() {
                d.force_close();
            }
        }
    }

    pub fn stop_mcp(&self) {
        self.mcp_close_dialogs();
        self.mcp_conn_owner.borrow_mut().clear();
        if let Some(server) = self.mcp_server.borrow_mut().take() {
            server.stop();
        }
        *self.mcp_path.borrow_mut() = None;
        self.mcp_conns.borrow_mut().clear();
        self.mcp_approved.borrow_mut().clear();
        self.update_mcp_banner();
    }

    pub fn set_mcp_mode(&self, mode: u32) {
        self.settings.borrow_mut().mcp_mode = mode;
        self.settings.borrow().save();
        if let Some(s) = self.mcp_server.borrow().as_ref() {
            s.set_mode(mode);
        }
        self.update_mcp_banner();
    }

    /// "Trennen": closes all client connections; the next one has to be allowed again.
    pub fn mcp_disconnect(&self) {
        self.mcp_close_dialogs();
        self.mcp_approved.borrow_mut().clear();
        self.mcp_conn_owner.borrow_mut().clear();
        if let Some(s) = self.mcp_server.borrow().as_ref() {
            s.disconnect_all();
        }
        self.mcp_conns.borrow_mut().clear();
        self.update_mcp_banner();
        self.toast(crate::i18n::t("KI-Assistent getrennt"));
    }

    pub fn mcp_access(&self) -> Access {
        Access::from_mode(self.settings.borrow().mcp_mode)
    }

    pub fn update_mcp_banner(&self) {
        let n = self.mcp_conns.borrow().len();
        if n == 0 {
            self.mcp_banner.set_revealed(false);
            return;
        }
        let last = self.mcp_last.borrow().clone();
        let mut title = crate::tr!("KI-Assistent verbunden ({})", crate::i18n::t(self.mcp_access().label()));
        if !last.is_empty() {
            title.push_str(&crate::tr!(" · Letzte Aktion: {last}"));
        }
        self.mcp_banner.set_title(&glib::markup_escape_text(&title));
        self.mcp_banner.set_revealed(true);
    }

    // ------------------------------------------------------------------
    // confirmations
    // ------------------------------------------------------------------

    /// Asks the person; `done(true)` only when allowed before `deadline`.
    fn ask(
        self: &Rc<Self>,
        heading: &str,
        body: &str,
        accept: &str,
        deadline: Option<Instant>,
        cancelled: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
        done: impl FnOnce(bool) + 'static,
    ) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_responses(&[("deny", crate::i18n::t("_Ablehnen")), ("allow", accept)]);
        dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("deny"));
        dialog.set_close_response("deny");
        let done: Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>> = Rc::new(RefCell::new(Some(Box::new(done))));
        let finish = {
            let done = done.clone();
            move |ok: bool| {
                if let Some(f) = done.borrow_mut().take() {
                    f(ok);
                }
            }
        };
        let f = finish.clone();
        dialog.connect_response(None, move |_, resp| f(resp == "allow"));
        // "Trennen" answers and closes every open question
        let deny: Rc<dyn Fn(bool)> = Rc::new(finish.clone());
        self.mcp_dialogs.borrow_mut().retain(|(d, _)| d.upgrade().is_some());
        self.mcp_dialogs.borrow_mut().push((dialog.downgrade(), deny));
        dialog.present(Some(&self.window));
        if let Some(deadline) = deadline {
            // closes at the deadline or when the call is cancelled (client gone, "Trennen")
            let (d, f, answered) = (dialog.clone(), finish.clone(), done.clone());
            glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                if answered.borrow().is_none() {
                    return glib::ControlFlow::Break;
                }
                let gone = cancelled.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::SeqCst));
                if gone || Instant::now() >= deadline {
                    f(false);
                    d.force_close();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        if let Some(answer) = debug_env("KLADDE_MCP_AUTO_CONFIRM") {
            let (d, f) = (dialog.clone(), finish);
            glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
                f(answer == "allow");
                d.force_close();
            });
        }
    }

    fn mcp_on_connect(self: &Rc<Self>, conn: u64, peer: PeerInfo, approve: std::sync::mpsc::Sender<bool>) {
        let identity = peer.identity.clone();
        let accept = move |ed: &Rc<Editor>| {
            // the approval belongs to this program (executable + process), not to the session
            ed.mcp_approved.borrow_mut().insert(identity.clone());
            ed.mcp_conn_owner.borrow_mut().insert(conn, identity);
            ed.mcp_conns.borrow_mut().insert(conn);
            ed.mcp_last.borrow_mut().clear();
            ed.update_mcp_banner();
        };
        // self-test (debug builds): approve automatically unless the test wants the question
        let auto = debug_env("KLADDE_MCP_SELFTEST").is_some_and(|v| v != "ask");
        if self.mcp_approved.borrow().contains(&peer.identity) || auto {
            accept(self);
            let _ = approve.send(true);
            return;
        }
        let body = crate::tr!(
            "Ein Programm möchte über die MCP-Schnittstelle auf Kladde++ zugreifen.\n\nProgramm: {} (PID {})\nModus: {}\n\nLassen Sie das nur zu, wenn Sie den KI-Assistenten gerade selbst gestartet haben. Die Zustimmung gilt nur für dieses Programm, solange es läuft. Mit „Trennen“ im Banner beenden Sie die Verbindung jederzeit.",
            peer.program,
            peer.pid,
            crate::i18n::t(self.mcp_access().label())
        );
        let ed = self.clone();
        self.ask(
            crate::i18n::t("KI-Assistent verbinden?"),
            &body,
            crate::i18n::t("_Zulassen"),
            Some(Instant::now() + mcp::APPROVAL_TIMEOUT),
            None,
            move |ok| {
                // only a connection that still waits for the answer is counted
                // (a client that left meanwhile would stay as a ghost)
                if approve.send(ok).is_ok() && ok {
                    accept(&ed);
                }
            },
        );
    }

    fn mcp_on_call(self: &Rc<Self>, call: ToolCall) {
        if call.expired() {
            let _ = call.reply.send(Err("Timeout: the call expired and was not executed.".into()));
            return;
        }
        if !self.settings.borrow().mcp_enabled {
            let _ = call.reply.send(Err("The MCP interface is switched off in Kladde++.".into()));
            return;
        }
        if !self.mcp_conns.borrow().contains(&call.conn) {
            let _ = call.reply.send(Err("This connection was closed in the editor.".into()));
            return;
        }
        let access = self.mcp_access();
        match mcp::tool_access(&call.name) {
            Some(needed) if needed <= access => {}
            Some(_) => {
                let _ = call
                    .reply
                    .send(Err(format!("The tool '{}' is not available in the current access mode ({}).", call.name, access.label_en())));
                return;
            }
            None => {
                let _ = call.reply.send(Err(format!("Unknown tool '{}'", call.name)));
                return;
            }
        }
        *self.mcp_last.borrow_mut() = call.name.clone();
        self.update_mcp_banner();
        let sender = call.reply.clone();
        let reply: Reply = Box::new(move |r| {
            let _ = sender.send(r);
        });
        let guard = Guard { deadline: call.deadline, cancelled: call.cancelled.clone() };
        self.mcp_running.borrow_mut().retain(|(_, f)| std::sync::Arc::strong_count(f) > 1);
        self.mcp_running.borrow_mut().push((call.conn, call.cancelled.clone()));
        self.mcp_run(&call.name, &call.args, reply, guard);
    }

    /// A tool call: its work and its answer. Issue #27: from here until the
    /// answer goes out, selections it makes stay out of PRIMARY.
    fn mcp_run(self: &Rc<Self>, name: &str, args: &Value, reply: Reply, guard: Guard) {
        let busy = crate::primary::McpBusy::new();
        let reply: Reply = Box::new(move |r| {
            reply(r);
            drop(busy);
        });
        let outcome = self.mcp_call(name, args);
        self.mcp_finish(outcome, reply, guard);
    }

    /// Runs an outcome: answers, runs the work, or asks the person first.
    fn mcp_finish(self: &Rc<Self>, outcome: Outcome, reply: Reply, guard: Guard) {
        match outcome {
            Outcome::Done(r) => reply(r),
            Outcome::Async(run) => run(self, reply, guard),
            Outcome::Confirm { heading, body, accept, run } => {
                let ed = self.clone();
                let deadline = guard.deadline;
                let cancelled = guard.cancelled.clone();
                self.ask(&heading, &body, accept, Some(deadline), Some(cancelled), move |ok| {
                    if guard.expired() {
                        reply(Err("Timeout: the call expired and was not executed.".into()));
                    } else if !ok {
                        reply(Err("The user declined this action in the editor.".into()));
                    } else {
                        run(&ed, reply, guard);
                    }
                });
            }
        }
    }

    // ------------------------------------------------------------------
    // tools
    // ------------------------------------------------------------------

    fn target_doc(&self, args: &Value) -> Result<Rc<Document>, String> {
        match args.get("document_id").and_then(|v| v.as_i64()) {
            Some(n) => {
                let id = u32::try_from(n).map_err(|_| format!("Invalid document id {n}"))?;
                self.doc_by_id(id).ok_or_else(|| format!("No document with id {id}"))
            }
            None => self.current().ok_or_else(|| "No document is open".to_string()),
        }
    }

    /// The target document, only when it may be changed (the editor's one check).
    fn editable_doc(&self, args: &Value) -> Result<Rc<Document>, String> {
        let d = self.target_doc(args)?;
        match d.edit_block() {
            Some(b) => Err(b.en().to_string()),
            None => Ok(d),
        }
    }

    fn doc_info(&self, d: &Document) -> Value {
        json!({
            "document_id": d.id,
            "title": d.title(),
            "path": d.file.borrow().as_ref().map(|f| f.path().map(|p| p.display().to_string()).unwrap_or_else(|| f.uri().to_string())),
            "language": d.language_id(),
            "modified": d.is_modified(),
            "lines": d.buffer.line_count(),
            "characters": d.buffer.char_count(),
            "encoding": d.encoding.get().label(),
            "line_ending": d.eol.get().short(),
            "active": self.current().map(|c| c.id) == Some(d.id),
        })
    }

    /// Issue #37: the length in bytes of the longest line a text tool would
    /// leave in the document, when it is above the limit of Einstellungen →
    /// Dateien (None: below, or no text tool). The line the text goes into
    /// counts with it (as a whole – a little more than exactly).
    fn mcp_long_line(&self, name: &str, args: &Value) -> Option<usize> {
        let limit = self.settings.borrow().long_line_warn_kb as usize * 1024;
        if limit == 0 {
            return None;
        }
        let text = match name {
            "set_document_text" | "insert_text" | "replace_range" | "replace_selection" | "new_document" => arg_str(args, "text")?,
            _ => return None,
        };
        let mut longest = crate::fileio::longest_line(text.as_bytes());
        // the line around the place it goes in
        let line = match name {
            "insert_text" | "replace_range" | "replace_selection" => self.target_doc(args).ok().map(|d| {
                let l = match name {
                    "insert_text" => arg_i(args, "line").map(|l| l - 1).unwrap_or_else(|| crate::selection::cursor(&d).line()),
                    "replace_range" => arg_i(args, "start_line").map(|l| l - 1).unwrap_or(0),
                    _ => crate::selection::cursor(&d).line(),
                };
                d.line_text(l.max(0)).len()
            }),
            _ => None,
        };
        if let Some(n) = line {
            let first = text.find(['\n', '\r']).unwrap_or(text.len());
            let last = text.rfind(['\n', '\r']).map(|i| text.len() - i - 1).unwrap_or(text.len());
            longest = longest.max(n + first.max(last));
        }
        (longest > limit).then_some(longest)
    }

    /// `find` with the engine of "Alle ersetzen" in the text as MCP reads it.
    fn mcp_find_text(&self, d: &Document, args: &Value) -> Result<Value, String> {
        let q = crate::searchcore::Query {
            text: arg_str(args, "query").ok_or("query is required")?,
            mode: if arg_b(args, "regex") { crate::searchcore::Mode::Regex } else { crate::searchcore::Mode::Normal },
            case_sensitive: arg_b(args, "case_sensitive"),
            whole_word: arg_b(args, "whole_word"),
            dot_all: false,
        };
        let max = arg_i(args, "max_results").unwrap_or(200).clamp(1, MAX_FIND_RESULTS) as usize;
        let text = crate::rawbytes::visible_from(&d.buffer, &d.text()).into_owned();
        let found = crate::i18n::english(|| crate::docreplace::plan(&text, &q, "", d.eol.get(), None))?;
        let it = |o: i32| d.buffer.iter_at_offset(o);
        let chars: Vec<char> = text.chars().collect();
        let matches: Vec<Value> = found
            .iter()
            .take(max)
            .map(|(s, e, _)| {
                let m: String = chars[*s as usize..*e as usize].iter().collect();
                json!({
                    "start": pos(&it(*s)), "end": pos(&it(*e)),
                    "match": shorten(&m, MAX_LINE_TEXT_CHARS),
                    "line_text": shorten(&crate::rawbytes::visible(&d.line_text(it(*s).line())), MAX_LINE_TEXT_CHARS),
                })
            })
            .collect();
        Ok(json!({ "notice": DATA_NOTICE, "document_id": d.id, "count": found.len(),
                   "returned": matches.len(), "matches": matches }))
    }

    fn search_context(d: &Document, args: &Value) -> Result<sourceview5::SearchContext, String> {
        let query = arg_str(args, "query").ok_or("query is required")?;
        if query.is_empty() {
            return Err("query must not be empty".into());
        }
        let settings = sourceview5::SearchSettings::new();
        settings.set_regex_enabled(arg_b(args, "regex"));
        settings.set_case_sensitive(arg_b(args, "case_sensitive"));
        settings.set_at_word_boundaries(arg_b(args, "whole_word"));
        settings.set_wrap_around(false);
        settings.set_search_text(Some(&query));
        let ctx = sourceview5::SearchContext::new(&d.buffer, Some(&settings));
        ctx.set_highlight(false);
        if ctx.regex_error().is_some() {
            // issue #19: GLib's message follows the interface language – MCP answers in English
            return Err(format!("Invalid regular expression: {query:?} could not be compiled (check brackets, quantifiers and escapes; PCRE syntax)"));
        }
        Ok(ctx)
    }

    fn mcp_call(self: &Rc<Self>, name: &str, args: &Value) -> Outcome {
        // issue #37: a very long line costs the text view much memory (a line of 4 MB:
        // over 700 MB, 14 MB: more than 1.5 GB) – like opening a file (#7), the
        // person decides first
        if let Some(longest) = self.mcp_long_line(name, args) {
            let limit = self.settings.borrow().long_line_warn_kb as usize;
            let (name, args) = (name.to_string(), args.clone());
            return Outcome::Confirm {
                heading: crate::i18n::t("Sehr lange Zeile").to_string(),
                body: crate::tr!(
                    "Ein KI-Assistent möchte eine Zeile mit {} KB in das Dokument schreiben (Grenze: {} KB, einstellbar unter Einstellungen → Dateien). Sehr lange Zeilen brauchen im Editor viel Speicher und machen ihn langsam.",
                    longest / 1024,
                    limit
                ),
                accept: crate::i18n::t("_Trotzdem schreiben"),
                run: Box::new(move |ed: &Rc<Editor>, reply: Reply, _guard: Guard| reply(ed.mcp_simple(&name, &args))),
            };
        }
        match name {
            "open_file" => self.mcp_open_file(args),
            "save_document" => self.mcp_save_document(args),
            "close_document" => self.mcp_close_document(args),
            "list_shared_folders" => self.mcp_shared_folders(),
            "list_directory" => self.mcp_list_directory(args),
            "compare_documents" => self.mcp_compare(args),
            _ => Outcome::Done(self.mcp_simple(name, args)),
        }
    }

    fn mcp_shared_folders(&self) -> Outcome {
        let folders = self.settings.borrow().mcp_folders.clone();
        in_background(move || {
            let folders: Vec<Value> = folders
                .iter()
                .map(|f| {
                    let name = std::path::Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    json!({ "path": f, "name": name, "reachable": std::path::Path::new(f).is_dir() })
                })
                .collect();
            Ok(json!({
                "folders": folders,
                "note": "Use these paths (inside Flatpak: portal paths) with list_directory, open_file and save_document. Inside Flatpak a host path below a shared folder is mapped onto its portal path (checked with the document portal)."
            }))
        })
    }

    fn mcp_list_directory(&self, args: &Value) -> Outcome {
        let Some(raw) = arg_str(args, "path") else { return Outcome::Done(Err("path is required".into())) };
        let folders = self.settings.borrow().mcp_folders.clone();
        in_background(move || {
            let entries = path_policy::list_directory(&raw, &folders)?;
            let list: Vec<Value> = entries
                .into_iter()
                .map(|(name, kind, size)| json!({ "name": name, "type": kind, "size": size }))
                .collect();
            Ok(json!({ "path": raw, "entries": list }))
        })
    }

    fn mcp_open_file(self: &Rc<Self>, args: &Value) -> Outcome {
        let Some(raw) = arg_str(args, "path") else { return Outcome::Done(Err("path is required".into())) };
        Outcome::Async(Box::new(move |ed: &Rc<Editor>, reply: Reply, guard: Guard| {
            let ed = ed.clone();
            let folders = ed.settings.borrow().mcp_folders.clone();
            let raw2 = raw.clone();
            glib::spawn_future_local(async move {
                // all file system checks run in a worker thread (a hanging network
                // share must not freeze the editor)
                let checked = match crate::fileio::blocking(FS_TIMEOUT, move || path_policy::check(&raw2, Kind::Open, &folders)).await {
                    Some(Ok(c)) => c,
                    Some(Err(e)) => return reply(Err(format!("Refused: {e}"))),
                    None => return reply(Err(FS_TIMEOUT_MSG.into())),
                };
                let run: Action = Box::new(move |ed: &Rc<Editor>, reply: Reply, guard: Guard| {
                    if guard.expired() {
                        return reply(Err("Timeout: the call expired and was not executed.".into()));
                    }
                    let ed = ed.clone();
                    let folders = ed.settings.borrow().mcp_folders.clone();
                    glib::spawn_future_local(async move {
                        // check again and read through a symlink-proof file descriptor
                        let read = crate::fileio::blocking(FS_TIMEOUT, move || {
                            let c = path_policy::check(&raw, Kind::Open, &folders)?;
                            let read = path_policy::read_checked(&c)?;
                            Ok::<_, String>((c, read))
                        })
                        .await;
                        let (c, read) = match read {
                            Some(Ok(x)) => x,
                            Some(Err(e)) => return reply(Err(format!("Refused: {e}"))),
                            None => return reply(Err(FS_TIMEOUT_MSG.into())),
                        };
                        if guard.expired() {
                            return reply(Err("Timeout: the call expired and was not executed.".into()));
                        }
                        let stamp = crate::document::Stamp { mtime_us: read.mtime_us, size: read.size };
                        let result = ed.open_bytes(gtk::gio::File::for_path(&c.path), read.bytes, stamp).map(|d| {
                            let mut info = ed.doc_info(&d);
                            if let Some(m) = &c.mapped_from {
                                info["mapped_from"] = json!(m);
                            }
                            info
                        });
                        reply(result.map_err(|e| format!("Could not open {}: {e}", c.path.display())));
                    });
                });
                let outcome = if checked.inside_shared {
                    Outcome::Async(run)
                } else {
                    Outcome::Confirm {
                        heading: crate::i18n::t("Datei für den KI-Assistenten öffnen?").into(),
                        body: crate::tr!(
                            "Der KI-Assistent möchte diese Datei öffnen und lesen:\n\n{}\n\nSie liegt nicht in einem freigegebenen Ordner.",
                            checked.path.display()
                        ),
                        accept: crate::i18n::t("_Öffnen"),
                        run,
                    }
                };
                ed.mcp_finish(outcome, reply, guard);
            });
        }))
    }

    fn mcp_save_document(self: &Rc<Self>, args: &Value) -> Outcome {
        let d = match self.target_doc(args) {
            Ok(d) => d,
            Err(e) => return Outcome::Done(Err(e)),
        };
        if let Some(b) = d.edit_block() {
            return Outcome::Done(Err(b.en().to_string()));
        }
        let own = d.path();
        let new_path = arg_str(args, "path");
        let raw = match (&new_path, &own) {
            (Some(p), _) => p.clone(),
            (None, Some(p)) => p.display().to_string(),
            (None, None) => return Outcome::Done(Err("This document has never been saved; give a path".into())),
        };
        Outcome::Async(Box::new(move |ed: &Rc<Editor>, reply: Reply, guard: Guard| {
            let ed = ed.clone();
            let folders = ed.settings.borrow().mcp_folders.clone();
            glib::spawn_future_local(async move {
                let checked = crate::fileio::blocking(FS_TIMEOUT, move || {
                    let c = path_policy::check(&raw, Kind::Save, &folders)?;
                    let own_canonical = own.as_ref().and_then(|p| std::fs::canonicalize(p).ok());
                    Ok::<_, String>((c, own_canonical))
                })
                .await;
                let (checked, own_canonical) = match checked {
                    Some(Ok(x)) => x,
                    Some(Err(e)) => return reply(Err(format!("Refused: {e}"))),
                    None => return reply(Err(FS_TIMEOUT_MSG.into())),
                };
                let is_own_file = own_canonical.as_deref() == Some(checked.path.as_path());
                let mut reasons = Vec::new();
                if !checked.inside_shared {
                    reasons.push(crate::i18n::t("Der Ort liegt nicht in einem freigegebenen Ordner."));
                }
                if !is_own_file {
                    reasons.push(crate::i18n::t("Das Dokument wird unter einem neuen Namen gespeichert."));
                    if checked.exists {
                        reasons.push(crate::i18n::t("Eine vorhandene Datei wird überschrieben."));
                    }
                }
                let doc = d.clone();
                let target = checked.path.clone();
                let run: Action = Box::new(move |ed: &Rc<Editor>, reply: Reply, guard: Guard| {
                    if guard.expired() {
                        return reply(Err("Timeout: the call expired and was not executed.".into()));
                    }
                    let ed = ed.clone();
                    let folders = ed.settings.borrow().mcp_folders.clone();
                    glib::spawn_future_local(async move {
                        let target_str = target.display().to_string();
                        let t2 = target_str.clone();
                        // check again right before saving: target folder reached without symlinks
                        let verified = crate::fileio::blocking(FS_TIMEOUT, move || {
                            let c = path_policy::check(&t2, Kind::Save, &folders)?;
                            path_policy::verify_save_target(&c)
                        })
                        .await;
                        match verified {
                            Some(Ok(())) => {}
                            Some(Err(e)) => return reply(Err(format!("Refused: {e}"))),
                            None => return reply(Err(FS_TIMEOUT_MSG.into())),
                        }
                        if guard.expired() {
                            return reply(Err("Timeout: the call expired and was not executed.".into()));
                        }
                        let (ed2, doc2) = (ed.clone(), doc.clone());
                        let done = move |ok: bool| {
                            if ok {
                                let mut info = ed2.doc_info(&doc2);
                                info["note"] = json!("Saved to disk. This cannot be undone with Ctrl+Z.");
                                reply(Ok(info))
                            } else {
                                reply(Err(format!("Not saved to {target_str} (declined or failed in the editor).")))
                            }
                        };
                        // the editor's own checks (encoding, changes by other programs, open in another tab) still apply
                        if is_own_file {
                            ed.save_doc_guarded(&doc, Some(guard), done);
                        } else {
                            ed.save_doc_to(&doc, gtk::gio::File::for_path(&target), Some(guard), done);
                        }
                    });
                });
                let outcome = if reasons.is_empty() {
                    Outcome::Async(run)
                } else {
                    Outcome::Confirm {
                        heading: crate::i18n::t("Speichern durch den KI-Assistenten erlauben?").into(),
                        body: crate::tr!(
                            "Der KI-Assistent möchte „{}“ auf der Festplatte speichern:\n\n{}\n\n{}\n\nDas lässt sich nicht mit Strg+Z rückgängig machen.",
                            d.title(),
                            checked.path.display(),
                            reasons.join("\n")
                        ),
                        accept: crate::i18n::t("_Speichern"),
                        run,
                    }
                };
                ed.mcp_finish(outcome, reply, guard);
            });
        }))
    }

    fn mcp_close_document(self: &Rc<Self>, args: &Value) -> Outcome {
        let d = match self.target_doc(args) {
            Ok(d) => d,
            Err(e) => return Outcome::Done(Err(e)),
        };
        if !d.is_modified() {
            let doc = d.clone();
            return Outcome::Async(Box::new(move |ed: &Rc<Editor>, reply: Reply, _guard: Guard| mcp_close_now(ed, &doc, false, reply)));
        }
        if !arg_b(args, "discard_changes") {
            return Outcome::Done(Err(
                "The document has unsaved changes. Ask the user to save it, or pass discard_changes: true (the user must confirm).".into(),
            ));
        }
        let doc = d.clone();
        Outcome::Confirm {
            heading: crate::i18n::t("Ungespeicherte Änderungen verwerfen?").into(),
            body: crate::tr!(
                "Der KI-Assistent möchte „{}“ schließen und dabei ungespeicherte Änderungen verwerfen.",
                d.title()
            ),
            accept: crate::i18n::t("_Verwerfen"),
            run: Box::new(move |ed: &Rc<Editor>, reply: Reply, _guard: Guard| mcp_close_now(ed, &doc, true, reply)),
        }
    }

    /// (checks, debug builds) a whole tool call as a client makes it – with its
    /// questions; `reply` gets the answer.
    #[allow(dead_code)]
    pub(crate) fn mcp_call_for_checks(self: &Rc<Self>, name: &str, args: &Value, reply: impl FnOnce(Result<Value, String>) + 'static) {
        let guard = Guard { deadline: Instant::now() + std::time::Duration::from_secs(120), cancelled: Default::default() };
        self.mcp_run(name, args, Box::new(reply), guard);
    }

    /// compare_documents: a unified diff, read only (never a comparison in the editor).
    fn mcp_compare(self: &Rc<Self>, args: &Value) -> Outcome {
        let a = match self.target_doc(args) {
            Ok(d) => d,
            Err(e) => return Outcome::Done(Err(e)),
        };
        let context = arg_i(args, "context_lines").unwrap_or(3).clamp(0, 100) as usize;
        let opts = crate::compare::Options { ignore_space: arg_b(args, "ignore_whitespace"), ignore_case: arg_b(args, "ignore_case"), ignore_eol: true };
        let (ta, name_a) = (a.text(), a.title());
        if let Some(raw) = arg_str(args, "other_path") {
            if self.mcp_access() != Access::Files {
                // issue #36: the mode in English like every MCP answer
                return Outcome::Done(Err(format!(
                    "other_path needs the access mode '{}' (the user sets it in Kladde++'s preferences); use other_document_id instead.",
                    Access::Files.label_en()
                )));
            }
            let folders = self.settings.borrow().mcp_folders.clone();
            return in_background(move || {
                let c = path_policy::check(&raw, Kind::Open, &folders)?;
                if !c.inside_shared {
                    return Err("Refused: other_path must be inside a shared folder".into());
                }
                let read = path_policy::read_checked(&c)?;
                let tb = crate::textio::decode(&read.bytes, None).map_err(|e| e.en().to_string())?.text;
                compare_reply(&ta, &tb, &name_a, &c.path.display().to_string(), opts, context)
            });
        }
        let b = match args.get("other_document_id").and_then(|v| v.as_i64()) {
            Some(n) => match u32::try_from(n).ok().and_then(|id| self.doc_by_id(id)) {
                Some(d) => d,
                None => return Outcome::Done(Err(format!("No document with id {n}"))),
            },
            None => {
                let other = if self.current().is_some_and(|c| c.id == a.id) { 1 - self.active_pane.get() } else { self.page_for(&a).and_then(|p| self.view_of_page(&p)).map(|v| 1 - v).unwrap_or(1) };
                match self.tab_views()[other].selected_page().and_then(|p| self.doc_for_page(&p)).filter(|d| d.id != a.id) {
                    Some(d) => d,
                    None => return Outcome::Done(Err("The other view shows no other document; give other_document_id (see list_documents).".into())),
                }
            }
        };
        let (tb, name_b) = (b.text(), b.title());
        in_background(move || compare_reply(&ta, &tb, &name_a, &name_b, opts, context))
    }

    pub(crate) fn mcp_simple(self: &Rc<Self>, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "list_views" => {
                let views: Vec<Value> = self
                    .tab_views()
                    .iter()
                    .enumerate()
                    .map(|(k, tv)| {
                        let selected = tv.selected_page();
                        let tabs: Vec<Value> = (0..tv.n_pages())
                            .filter_map(|i| {
                                let p = tv.nth_page(i);
                                let d = self.doc_for_page(&p)?;
                                Some(json!({ "document_id": d.id, "title": d.title(), "clone": self.is_clone_page(&p),
                                             "selected": selected.as_ref() == Some(&p) }))
                            })
                            .collect();
                        json!({ "view": if k == 0 { "main" } else { "other" }, "visible": k == 0 || tv.n_pages() > 0, "tabs": tabs })
                    })
                    .collect();
                let comparing = crate::compareui::compared(self).map(|(a, b)| json!({ "left": a.id, "right": b.id }));
                Ok(json!({ "views": views, "active_view": if self.active_pane.get() == 0 { "main" } else { "other" },
                           "split": if self.settings.borrow().split_vertical { "one above the other" } else { "side by side" },
                           "comparison": comparing }))
            }
            "list_documents" => {
                let docs: Vec<Value> = self.docs_in_tab_order().iter().map(|d| self.doc_info(d)).collect();
                Ok(json!({ "documents": docs }))
            }
            "read_document" => {
                let d = self.target_doc(args)?;
                let total = d.buffer.line_count();
                let start = arg_i(args, "start_line").unwrap_or(1).clamp(1, total);
                let end = arg_i(args, "end_line").unwrap_or(total).clamp(start, total);
                let numbers = arg_b(args, "line_numbers");
                let mut out = String::new();
                let mut last = start;
                let mut truncated = false;
                for l in start..=end {
                    // issue #35: invalid bytes of the file as U+FFFD (never the placeholders)
                    let t = crate::rawbytes::visible_from(&d.buffer, &d.line_text(l - 1)).into_owned();
                    if out.len() + t.len() + 8 > MAX_TEXT_BYTES {
                        truncated = true;
                        break;
                    }
                    if l > start {
                        out.push('\n');
                    }
                    if numbers {
                        out.push_str(&format!("{l:>6}\t{t}"));
                    } else {
                        out.push_str(&t);
                    }
                    last = l;
                }
                Ok(json!({
                    "notice": DATA_NOTICE,
                    "document_id": d.id, "title": d.title(), "start_line": start, "end_line": last,
                    "total_lines": total, "truncated": truncated, "text": out
                }))
            }
            "get_selection" => {
                let d = self.target_doc(args)?;
                // every range of the selection (today one; more with multiple cursors)
                let (all, main) = crate::multicursor::all_ranges(&d);
                let sel = crate::selection::Ranges::new(all, main);
                let it = |o: i32| d.buffer.iter_at_offset(o);
                let mut budget = MAX_TEXT_BYTES;
                let ranges: Vec<Value> = sel
                    .iter()
                    .map(|r| {
                        let (text, truncated) = cut_bytes(&crate::rawbytes::visible_from(&d.buffer, &d.buffer.text(&it(r.start()), &it(r.end()), true)), budget);
                        budget = budget.saturating_sub(text.len());
                        json!({ "start": pos(&it(r.start())), "end": pos(&it(r.end())), "cursor": pos(&it(r.cursor)),
                                "text": text, "truncated": truncated })
                    })
                    .collect();
                let p = sel.primary();
                let (text, truncated) = (ranges.first().and_then(|r| r["text"].as_str()).unwrap_or("").to_string(),
                                         ranges.first().and_then(|r| r["truncated"].as_bool()).unwrap_or(false));
                Ok(json!({
                    "notice": DATA_NOTICE,
                    "document_id": d.id, "text": text, "truncated": truncated,
                    "start": pos(&it(p.start())), "end": pos(&it(p.end())), "cursor": pos(&it(p.cursor)),
                    "ranges": ranges,
                }))
            }
            "set_document_text" => {
                let d = self.editable_doc(args)?;
                let text = in_doc_eol(&d, &text_arg(args, "text")?);
                d.unfold_all();
                if d.raw_bytes.get() {
                    // issue #35: read as U+FFFD, written back – the lines that read the same
                    // keep their invalid bytes (before, every one became U+FFFD)
                    let edits = crate::rawbytes::write_back(&d.text(), &text);
                    d.edit(Origin::Program, |buf| {
                        for (s, e, new) in edits.iter().rev() {
                            let mut a = buf.iter_at_offset(*s);
                            buf.delete(&mut a, &mut buf.iter_at_offset(*e));
                            let mut a = buf.iter_at_offset(*s);
                            buf.insert(&mut a, new);
                        }
                    })
                    .map_err(|b| b.en().to_string())?;
                    return Ok(json!({ "document_id": d.id, "lines": d.buffer.line_count(), "note": "Changed in the editor only (not saved)." }));
                }
                // Origin::Program: an AI client's edit is never part of a macro
                d.edit(Origin::Program, |buf| {
                    let (mut s, mut e) = buf.bounds();
                    buf.delete(&mut s, &mut e);
                    buf.insert(&mut s, &text);
                })
                .map_err(|b| b.en().to_string())?;
                Ok(json!({ "document_id": d.id, "lines": d.buffer.line_count(), "note": "Changed in the editor only (not saved)." }))
            }
            "insert_text" => {
                let d = self.editable_doc(args)?;
                let text = in_doc_eol(&d, &text_arg(args, "text")?);
                let at = match arg_i(args, "line") {
                    Some(l) => d.iter_at(l, arg_i(args, "column").unwrap_or(1)),
                    None => crate::selection::cursor(&d),
                }
                .offset();
                // the end from the inserted text, never from an iterator the insert may have moved
                let end = d
                    .edit(Origin::Program, |buf| {
                        let mut it = buf.iter_at_offset(at);
                        buf.insert(&mut it, &text);
                        at + text.chars().count() as i32
                    })
                    .map_err(|b| b.en().to_string())?;
                Ok(json!({ "document_id": d.id, "end": pos(&d.buffer.iter_at_offset(end)) }))
            }
            "replace_range" => {
                let d = self.editable_doc(args)?;
                let text = in_doc_eol(&d, &text_arg(args, "text")?);
                let get = |k: &str| arg_i(args, k).ok_or_else(|| format!("{k} is required"));
                let s = d.iter_at(get("start_line")?, get("start_column")?);
                let e = d.iter_at(get("end_line")?, get("end_column")?);
                // issue #36: a range that ends before it starts is a mistake of the
                // client – before, the two ends were swapped without a word
                if e.offset() < s.offset() {
                    return Err(format!(
                        "The range ends before it starts ({}:{} is after {}:{}); nothing was changed.",
                        s.line() + 1,
                        s.line_offset() + 1,
                        e.line() + 1,
                        e.line_offset() + 1
                    ));
                }
                let (removed, truncated) = cut_bytes(&crate::rawbytes::visible_from(&d.buffer, &d.buffer.text(&s, &e, true)), MAX_TEXT_BYTES);
                let (so, eo) = (s.offset(), e.offset());
                let end = d
                    .edit(Origin::Program, |buf| {
                        let mut s = buf.iter_at_offset(so);
                        buf.delete(&mut s, &mut buf.iter_at_offset(eo));
                        let mut s = buf.iter_at_offset(so);
                        buf.insert(&mut s, &text);
                        so + text.chars().count() as i32
                    })
                    .map_err(|b| b.en().to_string())?;
                Ok(json!({ "notice": DATA_NOTICE, "document_id": d.id, "replaced_text": removed,
                           "replaced_text_truncated": truncated, "end": pos(&d.buffer.iter_at_offset(end)) }))
            }
            "replace_selection" => {
                let d = self.editable_doc(args)?;
                let text = text_arg(args, "text")?;
                crate::textops::insert_text_at_cursor(&d, &text, Origin::Program).map_err(|b| b.en().to_string())?;
                Ok(json!({ "document_id": d.id, "cursor": pos(&crate::selection::cursor(&d)) }))
            }
            "find" => {
                let d = self.target_doc(args)?;
                let ctx = Self::search_context(&d, args)?;
                // issue #37: the engine of "Alle ersetzen" – a search PCRE2 gives up says so
                // ("too costly", like replace_all; before: "count 0"), and its memory stays
                // bounded in very long lines (GtkSourceView's search over one line of 14 MB
                // went above 1.5 GB). Issue #35: in the text as MCP reads it (U+FFFD for
                // invalid bytes; one character each, the positions are the same)
                drop(ctx);
                self.mcp_find_text(&d, args)
            }
            "replace_all" => {
                let d = self.editable_doc(args)?;
                // checks the query like "find" (empty, invalid regex)
                Self::search_context(&d, args)?;
                let query = arg_str(args, "query").ok_or("query is required")?;
                let r = arg_str(args, "replacement").ok_or("replacement is required")?;
                if r.contains('\0') || query.contains('\0') {
                    return Err("query or replacement contains NUL characters".into());
                }
                // round 20: the engine of the search bar and "In Dateien ersetzen" –
                // a line break (literal, or "\n" of a regex) is one line ending of the document
                let q = crate::searchcore::Query {
                    text: query,
                    mode: if arg_b(args, "regex") { crate::searchcore::Mode::Regex } else { crate::searchcore::Mode::Normal },
                    case_sensitive: arg_b(args, "case_sensitive"),
                    whole_word: arg_b(args, "whole_word"),
                    dot_all: false,
                };
                // issue #19: its errors (limits, NUL, a blocked document) in English
                let n = crate::i18n::english(|| crate::docreplace::replace_all(&d, &q, &r, None, Origin::Program))?;
                Ok(json!({ "document_id": d.id, "replacements": n }))
            }
            "goto_line" => {
                let d = self.target_doc(args)?;
                let line = arg_i(args, "line").ok_or("line is required")?;
                let col = arg_i(args, "column").unwrap_or(1);
                let it = d.iter_at(line, col);
                d.unfold_containing(it.line());
                d.buffer.place_cursor(&it);
                self.select_doc(&d);
                let d2 = d.clone();
                glib::idle_add_local_once(move || d2.scroll_to_cursor());
                Ok(json!({ "document_id": d.id, "cursor": pos(&it) }))
            }
            "new_document" => {
                let d = self.new_document();
                if args.get("text").is_some() {
                    let t = match text_arg(args, "text") {
                        Ok(t) => t,
                        Err(e) => {
                            self.close_doc(&d);
                            return Err(e);
                        }
                    };
                    // (delete + insert: GTK 4's set_text is an irreversible action
                    // and must not run inside a user action – round 20)
                    let _ = d.edit(Origin::Program, |buf| {
                        let (mut s, mut e) = buf.bounds();
                        buf.delete(&mut s, &mut e);
                        buf.insert(&mut s, &t);
                        buf.place_cursor(&buf.start_iter());
                    });
                }
                if let Some(l) = arg_str(args, "language") {
                    if !self.set_language(Some(&d), &l) {
                        return Err(format!("Unknown language '{l}' (see list_languages); document {} was created", d.id));
                    }
                }
                Ok(self.doc_info(&d))
            }
            "activate_document" => {
                let d = self.target_doc(args)?;
                self.select_doc(&d);
                Ok(self.doc_info(&d))
            }
            "list_languages" => {
                let lm = crate::udl::manager();
                let langs: Vec<Value> = lm
                    .language_ids()
                    .iter()
                    .filter_map(|id| lm.language(id))
                    .filter(|l| !l.is_hidden())
                    .map(|l| json!({ "id": l.id().to_string(), "name": l.name().to_string() }))
                    .collect();
                Ok(json!({ "languages": langs }))
            }
            "set_language" => {
                let d = self.target_doc(args)?;
                let l = arg_str(args, "language").ok_or("language is required")?;
                if self.set_language(Some(&d), &l) {
                    Ok(self.doc_info(&d))
                } else {
                    Err(format!("Unknown language '{l}' (see list_languages)"))
                }
            }
            "run_command" => {
                let cmd = arg_str(args, "command").ok_or("command is required")?;
                // editing commands only – never save, open or close; issue #12: an
                // explicit list of its own, without any clipboard command
                if !MCP_COMMANDS.contains(&cmd.as_str()) {
                    return Err(format!("Unknown or not allowed command '{cmd}'"));
                }
                {
                    if let Some(b) = self.current().and_then(|d| d.edit_block()) {
                        if crate::views::MUTATING.contains(&cmd.as_str()) || matches!(cmd.as_str(), "undo" | "redo") {
                            return Err(b.en().to_string());
                        }
                    }
                }
                // round 28: line commands finish before the answer (no worker thread)
                crate::textops::synchronously(|| gtk::prelude::WidgetExt::activate_action(&self.window, &format!("win.{cmd}"), None))
                    .map_err(|e| e.to_string())?;
                let d = self.current().ok_or("No document is open")?;
                if d.is_modified() {
                    d.ai_changed.set(true);
                }
                Ok(self.doc_info(&d))
            }
            _ => Err(format!("Unknown tool '{name}'")),
        }
    }

    /// After opening a folder: a hint with a button – the folder is shared only
    /// when the person presses it (and only while MCP may open and save files).
    pub fn offer_mcp_share(self: &Rc<Self>, folder: &std::path::Path) {
        {
            let s = self.settings.borrow();
            if !s.mcp_enabled || Access::from_mode(s.mcp_mode) != Access::Files {
                return;
            }
        }
        let folder = folder.to_path_buf();
        let ed = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let f2 = folder.clone();
            let path = crate::fileio::blocking(FS_TIMEOUT, move || std::fs::canonicalize(&f2).ok()).await.flatten().unwrap_or(folder);
            let path = path.display().to_string();
            let Some(ed) = ed.upgrade() else { return };
            if ed.settings.borrow().mcp_folders.contains(&path) {
                return;
            }
            let toast = adw::Toast::new(crate::i18n::t("Diesen Ordner für den KI-Assistenten freigeben?"));
            toast.set_button_label(Some(crate::i18n::t("Freigeben")));
            toast.set_timeout(8);
            // a plain callback, no window action with a path parameter
            let w = Rc::downgrade(&ed);
            toast.connect_button_clicked(move |_| {
                if let Some(ed) = w.upgrade() {
                    ed.add_mcp_folder(&path);
                    ed.toast(crate::i18n::t("Ordner für den KI-Assistenten freigegeben (Einstellungen → Allgemein)"));
                }
            });
            ed.toasts.add_toast(toast);
        });
    }

    fn add_mcp_folder(&self, canonical: &str) {
        self.settings.borrow_mut().add_mcp_folder(canonical);
        if !self.screenshot_mode {
            self.settings.borrow().save();
        }
    }

    /// Shares a folder the person chose in the preferences (resolved in a worker thread).
    pub fn share_folder_with_mcp(self: &Rc<Self>, folder: PathBuf, done: impl FnOnce() + 'static) {
        let ed = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let f2 = folder.clone();
            let p = crate::fileio::blocking(FS_TIMEOUT, move || std::fs::canonicalize(&f2).ok()).await.flatten().unwrap_or(folder);
            if let Some(ed) = ed.upgrade() {
                ed.add_mcp_folder(&p.display().to_string());
                done();
            }
        });
    }
}
