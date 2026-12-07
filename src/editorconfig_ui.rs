// SPDX-License-Identifier: GPL-3.0-or-later
//! .editorconfig in the window: read (in a worker thread, with a time limit)
//! after a file was loaded or saved under a new name, applied to the tab;
//! on saving (when allowed) trim_trailing_whitespace / insert_final_newline.

use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::Origin;

impl Editor {
    /// Reads the .editorconfig of the tab's file and applies it.
    pub fn refresh_editorconfig(self: &Rc<Self>, doc: &Rc<Document>) {
        let Some(path) = doc.path() else {
            *doc.editorconfig.borrow_mut() = None;
            return;
        };
        if !self.settings.borrow().editorconfig {
            *doc.editorconfig.borrow_mut() = None;
            self.configure_view(doc);
            return;
        }
        let (ed, d) = (self.clone(), doc.clone());
        glib::spawn_future_local(async move {
            let p = path.clone();
            let props = crate::fileio::blocking(Duration::from_secs(5), move || crate::editorconfig::lookup(&p)).await.unwrap_or_default();
            if d.path().as_deref() != Some(path.as_path()) {
                return; // saved under another name meanwhile
            }
            let empty = props.is_empty();
            // round 23: end_of_line only for a new or empty file (no line break yet);
            // an existing file keeps the ending of its content – the status bar
            // names the difference and offers „Umwandeln“
            let (eol, _hint) = eol_on_open(d.buffer.line_count() > 1, d.eol.get(), props.end_of_line);
            d.eol.set(eol);
            // charset only for a file that is still empty (a new file)
            if let Some(c) = props.charset.as_deref().filter(|_| d.buffer.char_count() == 0) {
                let (enc, bom) = match c {
                    "latin1" => (crate::textio::enc_for_label("iso-8859-1"), false),
                    "utf-8-bom" => (Some(crate::textio::Enc::Utf8), true),
                    "utf-16le" => (Some(crate::textio::Enc::Utf16Le), true),
                    "utf-16be" => (Some(crate::textio::Enc::Utf16Be), true),
                    _ => (Some(crate::textio::Enc::Utf8), false),
                };
                if let Some(enc) = enc {
                    d.encoding.set(enc);
                    d.bom.set(bom);
                }
            }
            warn_once(&ed, &props.warnings);
            *d.editorconfig.borrow_mut() = (!empty).then_some(props);
            ed.configure_view(&d);
            ed.update_status();
        });
    }

    pub fn refresh_editorconfig_all(self: &Rc<Self>) {
        for d in self.docs_in_tab_order() {
            self.refresh_editorconfig(&d);
        }
    }
}

/// Round 23: the line ending of a tab after reading its .editorconfig. A file
/// with line breaks keeps its own ending (`cur`, found in its content); the
/// rule only decides for a new/empty file. Returns (ending, the rule when it
/// differs – for the hint in the status bar).
pub fn eol_on_open(has_break: bool, cur: crate::textio::Eol, rule: Option<crate::textio::Eol>) -> (crate::textio::Eol, Option<crate::textio::Eol>) {
    match rule {
        Some(r) if !has_break => (r, None),
        Some(r) if r != cur => (cur, Some(r)),
        _ => (cur, None),
    }
}

/// Round 23: after undo/redo the tab's line ending follows the text again
/// when all its line breaks are of one kind (undoing „Umwandeln“ or the EOL
/// command brings the old ending back, not only the old text).
pub fn attach_eol_follow(doc: &Rc<Document>) {
    // Paket F: undo/redo insert exactly what was there (also when GTK's own
    // Ctrl+Z runs it, not Kladde++'s command): no line ending is "corrected" –
    // a mixed CRLF/LF text comes back as it was
    for sig in ["undo", "redo"] {
        let prev = Rc::new(std::cell::Cell::new(false));
        let (w, p2) = (Rc::downgrade(doc), prev.clone());
        doc.buffer.connect_local(sig, false, move |_| {
            if let Some(d) = w.upgrade() {
                p2.set(d.raw_insert.replace(true));
            }
            None
        });
        let w = Rc::downgrade(doc);
        doc.buffer.connect_local(sig, true, move |_| {
            if let Some(d) = w.upgrade() {
                d.raw_insert.set(prev.get());
            }
            None
        });
    }
    // (issue #55: the line ending after an undo or redo – after_undo, called
    // once per Ctrl+Z / Ctrl+Y by docreplace::attach_undo)
}

thread_local! {
    /// Issue #55: documents (id) whose line ending is being looked for in a
    /// worker thread after an undo or redo, and the token of that look
    static EOL_PENDING: std::cell::RefCell<std::collections::HashMap<u32, u64>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static EOL_TOKEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Round 23 / issues #53, #55: after an undo or redo the tab's line ending follows
/// the text again when all its line breaks are of one kind. A small document is
/// looked at at once. A big one (the whole text read after every undo held the
/// window 80 ms at 50 MB, #53) from a copy in a worker thread, started at once;
/// a line break typed or pasted before its answer looks at once
/// (`settle_eol_now`). Before (#53 → #55) it was looked at 300 ms later and
/// dropped when the person typed meanwhile: the document kept the old ending.
pub fn after_undo(d: &Rc<Document>, snap: Option<std::sync::Arc<String>>) {
    if d.buffer.char_count() < crate::docreplace::BIG_TEXT {
        EOL_PENDING.with(|p| p.borrow_mut().remove(&d.id));
        follow_eol(d, uniform_eol(&d.text()));
        return;
    }
    let token = EOL_TOKEN.with(|t| {
        t.set(t.get() + 1);
        t.get()
    });
    EOL_PENDING.with(|p| p.borrow_mut().insert(d.id, token));
    let text = snap.unwrap_or_else(|| std::sync::Arc::new(d.text()));
    let w = Rc::downgrade(d);
    glib::spawn_future_local(async move {
        let e = gtk::gio::spawn_blocking(move || uniform_eol(&text)).await.ok().flatten();
        let Some(d) = w.upgrade() else { return };
        // (only the newest look counts, and only while nobody looked at once)
        let current = EOL_PENDING.with(|p| {
            let mut p = p.borrow_mut();
            if p.get(&d.id) == Some(&token) {
                p.remove(&d.id);
                true
            } else {
                false
            }
        });
        if current {
            follow_eol(&d, e);
        }
    });
}

/// Issue #61: the look after an undo starts a moment later – until then a line
/// break decides at once (`settle_eol_now`).
pub fn mark_pending(d: &Document) {
    let token = EOL_TOKEN.with(|t| {
        t.set(t.get() + 1);
        t.get()
    });
    EOL_PENDING.with(|p| p.borrow_mut().insert(d.id, token));
}

/// Issue #55: a new line break goes into `d` – the line ending after an undo
/// that is still being looked for is decided now (once, from the whole text).
pub fn settle_eol_now(d: &Document) {
    if EOL_PENDING.with(|p| p.borrow_mut().remove(&d.id)).is_some() {
        follow_eol(d, uniform_eol(&d.text()));
    }
}

fn follow_eol(d: &Document, e: Option<crate::textio::Eol>) {
    if let Some(e) = e {
        if e != d.eol.get() {
            d.eol.set(e);
            if let Some(ed) = crate::fileio::the_editor() {
                ed.update_status();
            }
        }
    }
}

/// The only kind of line break in `text` (None: none or mixed).
pub fn uniform_eol(text: &str) -> Option<crate::textio::Eol> {
    use crate::textio::Eol;
    let b = text.as_bytes();
    let mut kind: Option<Eol> = None;
    let mut i = 0;
    while i < b.len() {
        let k = match b[i] {
            b'\r' if b.get(i + 1) == Some(&b'\n') => {
                i += 1;
                Eol::CrLf
            }
            b'\r' => Eol::Cr,
            b'\n' => Eol::Lf,
            _ => {
                i += 1;
                continue;
            }
        };
        i += 1;
        match kind {
            None => kind = Some(k),
            Some(x) if x != k => return None,
            _ => {}
        }
    }
    kind
}

/// Markdown keeps spaces at the line end (two of them are a hard line break).
pub fn is_markdown(p: &std::path::Path) -> bool {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| matches!(e.as_str(), "md" | "markdown" | "mdown" | "mkd" | "mkdn"))
}

/// The small changes .editorconfig asks for when saving, as byte ranges of
/// `text` with their new text (in order): the spaces/tabs at each line end
/// (not for Markdown) and a final line break in the document's ending `nl`.
/// Line endings themselves are never touched (no mixed endings appear).
pub fn save_edits(text: &str, trim: bool, final_nl: bool, nl: &str, markdown: bool) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    if trim && !markdown {
        let mut pos = 0;
        for (content, term) in crate::compare::lines(text) {
            let kept = content.trim_end_matches([' ', '\t']).len();
            if kept < content.len() {
                out.push((pos + kept, pos + content.len(), String::new()));
            }
            pos += content.len() + term.len();
        }
    }
    if final_nl && !text.is_empty() && !text.ends_with(['\n', '\r', '\u{2029}']) {
        out.push((text.len(), text.len(), nl.to_string()));
    }
    out
}

/// When saving (round 21: only when switched on, only for changed documents,
/// after every question of saving): trim_trailing_whitespace /
/// insert_final_newline of the .editorconfig of `target` (for "Speichern
/// unter" the rules of the new folder). Small edits, one undo step – the
/// cursor, bookmarks and folds stay. True when the text changed.
pub fn on_save(d: &Rc<Document>, target: Option<&std::path::Path>, looked_up: Option<crate::editorconfig::Props>) -> bool {
    if !d.is_modified() {
        return false;
    }
    let props = match (d.editorconfig.borrow().clone(), target) {
        (Some(p), Some(t)) if p.for_file.as_deref() == Some(t) => Some(p),
        // round 23: read before, in a worker thread (save_rules_for)
        (_, Some(_)) => looked_up.filter(|p| !p.is_empty()),
        (p, None) => p,
    };
    let Some(p) = props else { return false };
    let trim = p.trim_trailing_whitespace == Some(true);
    let final_nl = p.insert_final_newline == Some(true);
    if !trim && !final_nl {
        return false;
    }
    let markdown = target.or(d.path().as_deref()).is_some_and(is_markdown);
    let text = d.text();
    let edits = save_edits(&text, trim, final_nl, d.nl(), markdown);
    if edits.is_empty() {
        return false;
    }
    // byte → character offsets (in order), applied from the end
    let mut spans = Vec::with_capacity(edits.len());
    let (mut chars, mut at) = (0i32, 0usize);
    for (s, e, new) in edits {
        chars += text[at..s].chars().count() as i32;
        let cs = chars;
        chars += text[s..e].chars().count() as i32;
        at = e;
        spans.push((cs, chars, new));
    }
    let _ = d.edit(Origin::Command, |buf| {
        for (s, e, new) in spans.iter().rev() {
            let mut a = buf.iter_at_offset(*s);
            let mut b = buf.iter_at_offset(*e);
            if s != e {
                buf.delete(&mut a, &mut b);
            }
            if !new.is_empty() {
                buf.insert(&mut a, new);
            }
        }
    });
    true
}

/// Round 23: the rules for saving `d` to `target` when the tab's own rules
/// don't belong to it ("Speichern unter" into another folder) – read in a
/// worker thread with the search budget, never in the window's thread.
pub async fn save_rules_for(d: &Rc<Document>, target: Option<&std::path::Path>) -> Option<crate::editorconfig::Props> {
    let t = target?.to_path_buf();
    if d.editorconfig.borrow().as_ref().is_some_and(|p| p.for_file.as_deref() == Some(t.as_path())) {
        return None;
    }
    crate::fileio::blocking(Duration::from_secs(5), move || crate::editorconfig::lookup(&t)).await
}

/// The rules of a tab's .editorconfig for the status bar tooltip.
pub fn describe(p: &crate::editorconfig::Props) -> String {
    let mut v = Vec::new();
    if let Some(s) = p.spaces {
        v.push(format!("indent_style = {}", if s { "space" } else { "tab" }));
    }
    if let Some(n) = p.indent_size {
        v.push(format!("indent_size = {n}"));
    }
    if let Some(n) = p.tab_width {
        v.push(format!("tab_width = {n}"));
    }
    if let Some(e) = p.end_of_line {
        v.push(format!("end_of_line = {}", e.short().to_lowercase()));
    }
    if let Some(c) = &p.charset {
        v.push(format!("charset = {c}"));
    }
    if let Some(t) = p.trim_trailing_whitespace {
        v.push(format!("trim_trailing_whitespace = {t}"));
    }
    if let Some(t) = p.insert_final_newline {
        v.push(format!("insert_final_newline = {t}"));
    }
    let files: Vec<String> = p.sources.iter().map(|s| s.display().to_string()).collect();
    crate::tr!("Regeln aus .editorconfig:\n{}\n\nDateien:\n{}", v.join("\n"), files.join("\n"))
}

thread_local! {
    static WARNED: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// (checks) the messages about ignored files so far.
pub fn warned() -> Vec<String> {
    WARNED.with(|s| s.borrow().iter().cloned().collect())
}

/// An ignored .editorconfig is reported once per run.
fn warn_once(ed: &Editor, warnings: &[String]) {
    for w in warnings {
        let new = WARNED.with(|s| s.borrow_mut().insert(w.clone()));
        if new {
            ed.toast(w);
        }
    }
}

/// Spaces and tabs at the end of every line go (line endings stay as they are).
#[cfg(test)]
pub fn trim_trailing(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (content, term) in crate::compare::lines(text) {
        out.push_str(content.trim_end_matches([' ', '\t']));
        out.push_str(term);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn trimming_keeps_line_endings() {
        assert_eq!(super::trim_trailing("a  \r\nb\t\nc \rd  "), "a\r\nb\nc\rd");
    }
}
