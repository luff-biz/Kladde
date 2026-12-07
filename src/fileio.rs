// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening, reloading and saving files (asynchronously, through gio::File) and the
//! session. Built to never lose text: atomic writes, checks for changes made by
//! other programs, encoding problems reported instead of hidden, no blocking on
//! dead mounts, and a session that is saved continuously and survives crashes.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::document::{probe, Document, Enc, Notice, Probe, Stamp};
use crate::editor::Editor;
use crate::settings::{Session, SessionTab};
use crate::textio;

/// How long after the last change the session is written …
const SESSION_DELAY: Duration = Duration::from_secs(3);
/// … and at the latest, even while typing without a pause.
const SESSION_INTERVAL: Duration = Duration::from_secs(30);
/// Longest time for reading a file (a dead network mount must not hang a tab forever).
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);

thread_local! {
    /// for the panic hook: the editor whose session must be rescued
    static EDITOR: RefCell<std::rc::Weak<Editor>> = RefCell::new(std::rc::Weak::new());
}

/// Round 23: remembers the window's editor (also in the picture mode, where
/// no panic hook is installed) for code that has only a document.
pub fn remember_editor(ed: &Rc<Editor>) {
    EDITOR.with(|e| *e.borrow_mut() = Rc::downgrade(ed));
}

/// The window's editor (one per process), if it is still there.
pub fn the_editor() -> Option<Rc<Editor>> {
    EDITOR.try_with(|e| e.try_borrow().ok().and_then(|w| w.upgrade())).ok().flatten()
}

/// Installs a panic hook that writes the session (with unsaved text) before the program ends.
pub fn install_panic_hook(ed: &Rc<Editor>) {
    EDITOR.with(|e| *e.borrow_mut() = Rc::downgrade(ed));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ed = EDITOR.try_with(|e| e.try_borrow().ok().and_then(|w| w.upgrade())).ok().flatten();
        if ed.as_ref().is_some_and(|ed| ed.nosession.get()) {
            // -nosession / -multiInst: nothing is written (the main session stays as it is)
            eprintln!("kladde: crashed – -nosession/-multiInst: no session was written, unsaved changes are lost");
            previous(info);
            return;
        }
        let saved = ed.map(|ed| ed.emergency_save());
        match saved {
            Some(Ok(())) => {
                crate::rescue::finish();
                eprintln!("kladde: crashed – the session with all unsaved tabs was saved")
            }
            Some(Err(e)) => eprintln!("kladde: crashed – emergency save of the session failed: {e}"),
            None => {}
        }
        previous(info);
    }));
}

/// A deadline for work started by an AI client (MCP): dialogs close and nothing
/// is written once it has passed or the client stopped waiting.
#[derive(Clone)]
pub struct Guard {
    pub deadline: Instant,
    pub cancelled: Arc<AtomicBool>,
}

impl Guard {
    pub fn expired(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst) || Instant::now() >= self.deadline
    }
}

fn expired(g: &Option<Guard>) -> bool {
    g.as_ref().is_some_and(|g| g.expired())
}

/// Longest time for writing a file.
pub(crate) const WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// `resolve_symlink` in a worker thread (a dead mount can't block the window).
/// Runs blocking work (file system calls that may hang on network shares)
/// in a worker thread; None when it did not finish within `timeout`.
pub async fn blocking<T: Send + 'static>(timeout: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    match glib::future_with_timeout(timeout, gio::spawn_blocking(f)).await {
        Ok(Ok(v)) => Some(v),
        _ => None,
    }
}

/// For a symbolic link the file it points to is saved (the link stays).
/// When this can't be found out in time (or the link points nowhere) the
/// save stops with an error – it never writes over the link itself.
pub(crate) async fn resolve_symlink_async(file: &gio::File) -> Result<gio::File, String> {
    let Some(p) = file.path() else { return Ok(file.clone()) };
    let r = blocking(Duration::from_secs(5), move || match std::fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_symlink() => match std::fs::canonicalize(&p) {
            Ok(real) => Ok(Some(real)),
            Err(e) => Err(crate::tr!("Die Verknüpfung zeigt auf keine erreichbare Datei ({e}).")),
        },
        // a regular file, or a new file
        _ => Ok(None),
    })
    .await;
    match r {
        Some(Ok(Some(real))) => Ok(gio::File::for_path(real)),
        Some(Ok(None)) => Ok(file.clone()),
        Some(Err(e)) => Err(e),
        None => Err(crate::i18n::t("Der Speicherort hat nicht innerhalb von 5 Sekunden geantwortet; es wurde nichts geschrieben.").into()),
    }
}

/// Issue #11: why a write failed and what the file on disk is now.
pub(crate) struct WriteFailure {
    pub message: String,
    /// Some(true): the old file is untouched; Some(false): it is incomplete; None: unknown (time-out)
    pub unchanged: Option<bool>,
}

impl WriteFailure {
    /// The sentence for the person: the error and the true state of the file.
    pub fn text(&self, location: &str) -> String {
        match self.unchanged {
            Some(true) => crate::tr!("{}\n\n{}\n\nDie Datei auf der Festplatte ist unverändert; Ihr Text ist weiterhin im Editor.", location, self.message),
            Some(false) => crate::tr!(
                "{}\n\n{}\n\nDie Datei auf der Festplatte ist jetzt unvollständig – ihr alter Inhalt ließ sich nicht wiederherstellen. Ihr Text ist weiterhin im Editor; speichern Sie ihn mit „Speichern unter …“ an einem anderen Ort.",
                location,
                self.message
            ),
            None => crate::tr!(
                "{}\n\n{}\n\nOb die Datei auf der Festplatte ersetzt wurde, ist unklar (der Speicherort antwortet nicht). Ihr Text ist weiterhin im Editor.",
                location,
                self.message
            ),
        }
    }
}

/// Issue #11: the one safe write of every save (document, copy, hex view):
/// a local file through `textio::save_bytes` in a worker thread (atomic, or
/// in place for hard links – never half written), a file without a local
/// path through GIO's replace stream that is closed with a cancelled
/// cancellable on any error (GIO then leaves the target as it was).
/// `real` is the file itself (links resolved by the caller).
pub(crate) async fn write_bytes(real: &gio::File, bytes: Vec<u8>) -> Result<(), WriteFailure> {
    // write-path(remote): a file without a local path through GIO's replace; local files through textio::save_bytes
    // write-check(caller: write_inner, write_copy, write_file): saving a document, a copy, a hex file
    let timeout = || WriteFailure { message: crate::i18n::t("Zeitüberschreitung beim Schreiben – der Speicherort antwortet nicht").to_string(), unchanged: None };
    if let Some(p) = real.path() {
        return match glib::future_with_timeout(WRITE_TIMEOUT, gio::spawn_blocking(move || textio::save_bytes(&p, &bytes))).await {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(e))) => Err(WriteFailure { unchanged: Some(!textio::left_damaged(&e)), message: e.to_string() }),
            Ok(Err(_)) => Err(WriteFailure { message: crate::i18n::t("Interner Fehler beim Schreiben").to_string(), unchanged: None }),
            Err(_) => Err(timeout()),
        };
    }
    let gc = gio::Cancellable::new();
    let work = async {
        let stream = real.replace_future(None, false, gio::FileCreateFlags::NONE, glib::Priority::DEFAULT).await.map_err(|e| (None, e))?;
        if let Err((_, e)) = stream.write_all_future(bytes, glib::Priority::DEFAULT).await {
            return Err((Some(stream), e));
        }
        match stream.close_future(glib::Priority::DEFAULT).await {
            Ok(()) => Ok(()),
            Err(e) => Err((None, e)),
        }
    };
    match glib::future_with_timeout(WRITE_TIMEOUT, work).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err((stream, e))) => {
            if let Some(s) = stream {
                // closing with a cancelled cancellable: GIO leaves the target as it was
                gc.cancel();
                let _ = s.close(Some(&gc));
            }
            Err(WriteFailure { message: e.message().to_string(), unchanged: Some(true) })
        }
        Err(_) => Err(timeout()),
    }
}

pub fn same_file(a: &gio::File, b: &gio::File) -> bool {
    a.equal(b)
}

thread_local! {
    /// when the 30-second session clock started, when the last session write began
    static SESSION_TIMES: std::cell::Cell<(Option<Instant>, Option<Instant>)> = const { std::cell::Cell::new((None, None)) };
}

/// Round 30 (Korrekturrunde K, 4): where the session clock is in its 30 s
/// (it writes at 0) – and how long ago the last session write began.
pub fn session_times() -> (Option<Duration>, Option<Duration>) {
    SESSION_TIMES.with(|t| {
        let (clock, last) = t.get();
        (clock.map(|c| Duration::from_millis((c.elapsed().as_millis() % SESSION_INTERVAL.as_millis()) as u64)), last.map(|l| l.elapsed()))
    })
}

/// Checks (debug builds, KLADDE_DEBUG_TIMES): "kladde-debug: <what> at <unix ms>".
pub fn debug_time(what: &str) {
    if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_TIMES").is_some() {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        eprintln!("kladde-debug: {what} at {ms}");
    }
}

// Checks (debug builds, KLADDE_DEBUG_LOG_DIALOGS): every message dialog on stderr.
thread_local! {
    /// (checks, debug builds) the last messages shown (dialogs and toasts)
    static LOGGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// (checks) the messages shown so far (debug builds; the last 200).
#[allow(dead_code)]
pub fn logged() -> Vec<String> {
    LOGGED.with(|l| l.borrow().clone())
}

pub fn log_dialog(heading: &str, body: &str) {
    if cfg!(debug_assertions) {
        LOGGED.with(|l| {
            let mut l = l.borrow_mut();
            l.push(format!("{heading} | {body}"));
            if l.len() > 200 {
                l.remove(0);
            }
        });
    }
    if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_LOG_DIALOGS").is_some() {
        eprintln!("kladde-dialog: {heading} | {}", body.replace('\n', " "));
    }
}

/// Issue #7: the length in bytes of the longest line of `bytes` (LF, CR or
/// CRLF end a line; UTF-16 counts its bytes too).
pub fn longest_line(bytes: &[u8]) -> usize {
    let mut longest = 0;
    let mut start = 0;
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'\n' || *b == b'\r' {
            longest = longest.max(i - start);
            start = i + 1;
        }
    }
    longest.max(bytes.len() - start)
}

pub(crate) fn file_label(f: &gio::File) -> String {
    f.path().map(|p| p.display().to_string()).unwrap_or_else(|| f.uri().to_string())
}

/// Command-line options for an opened file.
#[derive(Clone, Debug, Default)]
pub struct OpenOpts {
    /// 1-based line and column
    pub position: Option<(i32, i32)>,
    pub lang: Option<String>,
    pub readonly: bool,
    /// Paket F: -p (byte position), -monitor, -quickPrint, -loadingTime (start of the command)
    pub byte_pos: Option<i64>,
    pub monitor: bool,
    pub quick_print: bool,
    pub loading_since: Option<std::time::Instant>,
}

/// Paket F: -fullReadOnlySavingForbidden – nothing of this run is saved.
/// Korrekturrunde M (N6): one switch for the whole process (worker threads too –
/// before, a thread_local was always "allowed" in a worker thread)
static SAVING_FORBIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn forbid_saving() {
    SAVING_FORBIDDEN.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Round 26: the one check for every command that writes, renames, moves or
/// creates a file (save, save as, copy, export, backups, rename, trash, new
/// file/folder, replace in files and its undo, session files): Some(reason)
/// while -fullReadOnly or -fullReadOnlySavingForbidden is in force.
pub fn fs_writes_blocked() -> Option<&'static str> {
    if saving_forbidden() {
        Some(crate::i18n::t("In diesem Lauf werden keine Dateien geschrieben (-fullReadOnlySavingForbidden)"))
    } else if crate::document::full_readonly() {
        Some(crate::i18n::t("In diesem Lauf werden keine Dateien verändert (-fullReadOnly)"))
    } else {
        None
    }
}

/// Round 31 (Korrekturrunde L, 7): the one check before Kladde++ writes its own
/// configuration files (languages, colour schemes): never in a further
/// instance (they belong to the main one), never in a run that writes nothing.
pub fn config_writes_blocked() -> Option<&'static str> {
    // Korrekturrunde M (N6): a run that writes nothing says so first – also when
    // it is the only window (-fullReadOnly makes a run "further" by its options)
    if let Some(why) = fs_writes_blocked() {
        Some(why)
    } else if crate::instance::is_further() {
        Some(crate::i18n::t("Dies ist ein weiteres Fenster: Sprachen, Farbschemata und Einstellungen des Hauptfensters werden hier nicht geändert."))
    } else {
        None
    }
}

pub fn saving_forbidden() -> bool {
    SAVING_FORBIDDEN.load(std::sync::atomic::Ordering::SeqCst)
}

impl OpenOpts {
    pub fn apply(&self, ed: &Rc<Editor>, d: &Rc<Document>) {
        if let Some(lang) = &self.lang {
            // Notepad++ names that GtkSourceView calls differently
            let id = match lang.to_lowercase().as_str() {
                "python" => "python3".to_string(),
                "bash" | "shell" => "sh".to_string(),
                "javascript" => "js".to_string(),
                "c++" => "cpp".to_string(),
                "batch" => "dosbatch".to_string(),
                other => other.to_string(),
            };
            if !ed.set_language(Some(d), &id) && !ed.set_language(Some(d), lang) {
                ed.toast(&crate::tr!("Sprache „{lang}“ ist unbekannt"));
            }
        }
        if self.readonly && !d.user_readonly.get() {
            d.user_readonly.set(true);
            d.sync_editable();
            ed.update_tab(d);
            ed.update_action_states();
            crate::actions_extra::sync_states(ed);
        }
        if let Some((line, col)) = self.position {
            let it = d.iter_at(line, col);
            d.unfold_containing(it.line());
            d.buffer.place_cursor(&it);
            // after the first drawing, so the view really scrolls there
            let d2 = d.clone();
            glib::idle_add_local_once(move || d2.scroll_to_cursor());
        }
        // Paket F: -p<byte position>
        if let Some(p) = self.byte_pos {
            if let Some(it) = crate::actions_extra::goto_target(d, &p.to_string(), 2) {
                d.unfold_containing(it.line());
                d.buffer.place_cursor(&it);
                let d2 = d.clone();
                glib::idle_add_local_once(move || d2.scroll_to_cursor());
            }
        }
        if self.monitor && !d.monitoring.get() {
            crate::monitor::toggle(ed, d);
        }
        if self.quick_print {
            crate::printing::print_doc(ed, d, true);
        }
        if let Some(t) = self.loading_since {
            let ms = t.elapsed().as_millis();
            eprintln!("kladde: {} geladen in {ms} ms", d.title());
            ed.toast(&crate::tr!("„{}“ geladen in {ms} ms", d.title()));
        }
        if cfg!(debug_assertions) && std::env::var("KLADDE_DEBUG_CMDLINE").is_ok() {
            let c = d.cursor_iter();
            eprintln!(
                "kladde-cmdline: opened {} line={} col={} lang={:?} readonly={} offset={} locked={} monitoring={}",
                d.title(),
                c.line() + 1,
                c.line_offset() + 1,
                d.language_id(),
                d.user_readonly.get(),
                c.offset(),
                d.locked(),
                d.monitoring.get()
            );
        }
    }
}

impl Editor {
    // ------------------------------------------------------------------
    // dialogs
    // ------------------------------------------------------------------

    /// An error the person must see (instead of a toast that disappears).
    pub fn show_error(&self, heading: &str, body: &str) {
        // (issue #1: internal markers never reach the person)
        let body = &crate::safeopen::readable(body);
        log_dialog(heading, body);
        let d = adw::AlertDialog::new(Some(heading), Some(body));
        d.add_response("ok", "_OK");
        d.set_default_response(Some("ok"));
        d.set_close_response("ok");
        d.present(Some(&self.window));
    }

    /// A question with several answers; `then` gets the id of the answer.
    pub fn choose(
        &self,
        heading: &str,
        body: &str,
        answers: &[(&str, &str, Option<adw::ResponseAppearance>)],
        then: impl FnOnce(String) + 'static,
    ) {
        self.choose_until(heading, body, answers, None, then);
    }

    /// Like `choose`; with a deadline the dialog closes then with the first
    /// (safe) answer.
    pub fn choose_until(
        &self,
        heading: &str,
        body: &str,
        answers: &[(&str, &str, Option<adw::ResponseAppearance>)],
        guard: Option<Guard>,
        then: impl FnOnce(String) + 'static,
    ) {
        let body = &crate::safeopen::readable(body);
        log_dialog(heading, body);
        let d = adw::AlertDialog::new(Some(heading), Some(body));
        for (id, label, look) in answers {
            d.add_response(id, label);
            if let Some(look) = look {
                d.set_response_appearance(id, *look);
            }
        }
        let first = answers.first().map(|(id, _, _)| id.to_string()).unwrap_or_default();
        d.set_close_response(&first);
        d.set_default_response(Some(&first));
        let then: Rc<RefCell<Option<Box<dyn FnOnce(String)>>>> = Rc::new(RefCell::new(Some(Box::new(then))));
        let t = then.clone();
        d.connect_response(None, move |_, r| {
            // take it first: the answer may close dialogs, which answers again
            let f = t.borrow_mut().take();
            if let Some(f) = f {
                f(r.to_string());
            }
        });
        d.present(Some(&self.window));
        if let Some(g) = guard {
            // closes with the first (safe) answer at the deadline, when the
            // client leaves or when the person presses "Trennen"
            let (d2, t2, first2) = (d.clone(), then.clone(), first.clone());
            glib::timeout_add_local(Duration::from_millis(200), move || {
                if t2.borrow().is_none() {
                    return glib::ControlFlow::Break;
                }
                if g.expired() {
                    let f = t2.borrow_mut().take();
                    if let Some(f) = f {
                        f(first2.clone());
                    }
                    d2.force_close();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        // self-test (debug builds only): answer automatically
        if cfg!(debug_assertions) {
            if let Ok(want) = std::env::var("KLADDE_TEST_CHOOSE") {
                let ids: Vec<String> = answers.iter().map(|(id, _, _)| id.to_string()).collect();
                let answer = if ids.contains(&want) { want } else { first };
                eprintln!("kladde-test: dialog \"{heading}\" answered with {answer}");
                let d2 = d.clone();
                glib::timeout_add_local_once(Duration::from_millis(300), move || {
                    // take the answer first, then close: closing answers again
                    // (with the close response) and must find nothing borrowed
                    let f = then.borrow_mut().take();
                    d2.force_close();
                    if let Some(f) = f {
                        f(answer);
                    }
                });
            }
        }
    }

    // ------------------------------------------------------------------
    // opening and reloading
    // ------------------------------------------------------------------

    pub fn open_path(self: &Rc<Self>, path: &Path) {
        self.open_file(gio::File::for_path(path), |_| {});
    }

    /// Files and folders handed over from outside (command line, file manager,
    /// drag and drop). What they are is looked up in a worker thread with a
    /// time limit, so an unreachable network path never freezes the window.
    pub fn open_given(self: &Rc<Self>, files: Vec<gio::File>, offer_share: bool) {
        self.open_given_opts(files.into_iter().map(|f| (f, OpenOpts::default())).collect(), offer_share);
    }

    /// `open_given` with command-line options per file (position, language, read-only).
    pub fn open_given_opts(self: &Rc<Self>, files: Vec<(gio::File, OpenOpts)>, offer_share: bool) {
        // round 19: many files at once (also from another program over D-Bus): ask first
        if files.len() > crate::safeopen::MAX_FILES {
            let (ed, n) = (self.clone(), files.len());
            let files = std::cell::RefCell::new(Some(files));
            self.choose(
                &crate::tr!("{n} Dateien öffnen?"),
                &crate::tr!("Es sollen {n} Dateien auf einmal geöffnet werden (z. B. von einem anderen Programm übergeben). Das kann viel Arbeitsspeicher brauchen."),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("open", crate::i18n::t("Alle _öffnen"), Some(adw::ResponseAppearance::Suggested))],
                move |r| {
                    if let (Some(f), "open") = (files.borrow_mut().take(), r.as_str()) {
                        ed.open_given_checked(f, offer_share);
                    } else if ed.total_pages() == 0 {
                        ed.new_document();
                    }
                },
            );
            return;
        }
        self.open_given_checked(files, offer_share);
    }

    fn open_given_checked(self: &Rc<Self>, files: Vec<(gio::File, OpenOpts)>, offer_share: bool) {
        #[derive(Clone, Copy)]
        enum What {
            Folder,
            File,
            NewInFolder,
            Missing,
        }
        let ed = self.clone();
        glib::spawn_future_local(async move {
            for (f, opts) in files {
                let Some(p) = f.path() else {
                    let ed2 = ed.clone();
                    ed.open_file(f.clone(), move |r| {
                        if let Ok(d) = r {
                            opts.apply(&ed2, &d);
                        }
                    });
                    continue;
                };
                let p2 = p.clone();
                let what = blocking(Duration::from_secs(5), move || {
                    if p2.is_dir() {
                        What::Folder
                    } else if p2.exists() {
                        What::File
                    } else if p2.parent().is_some_and(|dir| dir.is_dir()) {
                        What::NewInFolder
                    } else {
                        What::Missing
                    }
                })
                .await;
                match what {
                    None => ed.show_error(
                        crate::i18n::t("Speicherort antwortet nicht"),
                        &crate::tr!("{}\n\nDer Ort hat nicht innerhalb von 5 Sekunden geantwortet (Netzlaufwerk?).", p.display()),
                    ),
                    Some(What::Folder) => {
                        ed.set_folder(&f);
                        ed.split.set_show_sidebar(true);
                        if offer_share {
                            ed.offer_mcp_share(&p);
                        }
                    }
                    Some(What::File) => {
                        let ed2 = ed.clone();
                        ed.open_file(f.clone(), move |r| {
                            if let Ok(d) = r {
                                opts.apply(&ed2, &d);
                            }
                        });
                    }
                    Some(What::NewInFolder) => {
                        // a new file name in an existing folder: a tab that saves there
                        let d = ed.new_document();
                        d.set_file(Some(f.clone()));
                        d.guess_language();
                        ed.update_tab(&d);
                        opts.apply(&ed, &d);
                    }
                    Some(What::Missing) if std::env::var("FLATPAK_ID").is_ok_and(|s| !s.is_empty()) => {
                        // inside Flatpak only files handed over by the portal are visible
                        ed.show_error(
                            crate::i18n::t("Datei nicht zugänglich"),
                            &crate::tr!(
                                "{}\n\nKladde++ läuft als Flatpak und sieht nur Dateien, die ihm übergeben werden. Öffnen Sie die Datei über „Öffnen …“, per Doppelklick im Dateimanager oder so:\n\nflatpak run --file-forwarding app.kladde.Kladde @@ datei.txt @@",
                                p.display()
                            ),
                        );
                    }
                    Some(What::Missing) => {
                        ed.show_error(crate::i18n::t("Datei nicht gefunden"), &crate::tr!("{}\n\nDer Ordner existiert nicht.", p.display()))
                    }
                }
            }
            if ed.total_pages() == 0 {
                ed.new_document();
            }
        });
    }

    /// Opens a file in a tab (or shows it when it is open already).
    pub fn open_file(self: &Rc<Self>, file: gio::File, then: impl FnOnce(Result<Rc<Document>, String>) + 'static) {
        let existing = self
            .docs
            .borrow()
            .iter()
            .find(|d| d.file.borrow().as_ref().is_some_and(|f| same_file(f, &file)))
            .cloned();
        if let Some(d) = existing {
            self.select_doc(&d);
            then(Ok(d));
            return;
        }
        // reuse an empty, untouched "Neu" tab like Notepad++ does
        let reuse = self.current().filter(|d| d.is_empty_untitled() && self.total_pages() == 1);
        let doc = self.add_document(self.make_doc(String::new()));
        doc.set_file(Some(file.clone()));
        self.update_tab(&doc);
        self.select_doc(&doc);
        let ed = self.clone();
        let d = doc.clone();
        self.load_into(&doc, file.clone(), None, false, move |res| match res {
            Ok(()) => {
                ed.watch(&d);
                if let Some(old) = reuse {
                    ed.close_doc(&old);
                }
                let loc = d.location();
                ed.settings.borrow_mut().add_recent(&loc);
                if !ed.screenshot_mode {
                    ed.settings.borrow().save();
                }
                ed.update_recent_menu();
                d.view.grab_focus();
                ed.schedule_session_save();
                then(Ok(d));
            }
            Err(e) => {
                d.buffer.set_modified(false);
                ed.close_doc(&d);
                if let Some(id) = e.strip_prefix(crate::safeopen::DUPLICATE).and_then(|i| i.parse::<u32>().ok()) {
                    // the same file under another name (hard link): its tab
                    if let Some(old) = ed.doc_by_id(id) {
                        ed.select_doc(&old);
                        ed.toast(&crate::tr!("„{}“ ist schon offen (dieselbe Datei)", file_label(&file)));
                        then(Ok(old));
                        return;
                    }
                } else if e == crate::safeopen::DECLINED {
                    // the person said no to a big file: nothing more to say
                } else if e.contains("Binärdatei") || e.contains(crate::i18n::t("Binärdatei")) {
                    // "Trotzdem öffnen": as text, read-only until the person switches that off
                    let (ed2, f2) = (ed.clone(), file.clone());
                    ed.choose(
                        crate::i18n::t("Keine Textdatei?"),
                        &crate::tr!("{}\n\n{e}\n\n„Als Hex öffnen“ zeigt und bearbeitet die Bytes selbst – Speichern schreibt genau sie zurück. „Als Text öffnen“ zeigt sie als Text (Nullbytes als �), schreibgeschützt – Bearbeiten erst nach „Bearbeiten → Schreibschutz“ aus.", file_label(&file)),
                        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("hex", crate::i18n::t("Als _Hex öffnen"), Some(adw::ResponseAppearance::Suggested)), ("open", crate::i18n::t("Als _Text öffnen"), None)],
                        move |r| {
                            if r == "open" {
                                ed2.open_lenient(f2);
                            } else if r == "hex" {
                                // Paket H: the bytes themselves – nothing is changed by decoding
                                if let Some(p) = f2.path() {
                                    if let Err(e) = crate::hexview::open_path(&ed2, &p) {
                                        ed2.show_error(crate::i18n::t("Datei konnte nicht geöffnet werden"), &e);
                                    }
                                }
                            }
                        },
                    );
                } else {
                    ed.show_error(crate::i18n::t("Datei konnte nicht geöffnet werden"), &format!("{}\n\n{e}", file_label(&file)));
                }
                then(Err(e));
            }
        });
    }

    /// Opens a file that looks binary as text anyway: read-only, lossy.
    pub fn open_lenient(self: &Rc<Self>, file: gio::File) {
        let ed = self.clone();
        glib::spawn_future_local(async move {
            // the same rules as every opening (it was looked at a moment ago, but
            // the file may have been replaced meanwhile)
            // round 19: the size questions of every opening – the text needs up
            // to three bytes per byte (U+FFFD for every unreadable byte)
            let bytes = match crate::safeopen::inspect(&file).await {
                Err(r) => Err(r.message()),
                Ok(found) => match crate::safeopen::confirm(&ed, &file, found.size, 3).await {
                    Ok(cap) => crate::safeopen::read_capped(&file, cap, LOAD_TIMEOUT).await,
                    Err(e) => Err(e),
                },
            };
            let bytes = match bytes {
                Ok(b) => b,
                Err(e) if e == crate::safeopen::DECLINED => return,
                Err(e) => {
                    ed.show_error(crate::i18n::t("Datei konnte nicht geöffnet werden"), &format!("{}\n\n{e}", file_label(&file)));
                    return;
                }
            };
            let dec = textio::decode_lenient(&bytes);
            let d = ed.add_document(ed.make_doc(String::new()));
            d.set_file(Some(file.clone()));
            d.user_readonly.set(true);
            d.lenient.set(true);
            let _ = d.apply_decoded(&dec, false);
            d.sync_editable();
            if let Probe::Exists(s) = probe(&file).await {
                d.stamp.set(Some(s));
            }
            d.guess_language();
            ed.update_tab(&d);
            ed.select_doc(&d);
            ed.update_action_states();
            crate::actions_extra::sync_states(&ed);
        });
    }

    /// Opens a file whose bytes were already read (MCP reads through a
    /// symlink-proof file descriptor).
    /// `stamp` comes from `fstat` on the descriptor the bytes were read from.
    /// Issue #19: only MCP calls it – its errors are English.
    pub fn open_bytes(self: &Rc<Self>, file: gio::File, bytes: Vec<u8>, stamp: Stamp) -> Result<Rc<Document>, String> {
        let existing = self
            .docs
            .borrow()
            .iter()
            .find(|d| d.file.borrow().as_ref().is_some_and(|f| same_file(f, &file)))
            .cloned();
        if let Some(d) = existing {
            self.select_doc(&d);
            return Ok(d);
        }
        let decoded = textio::decode(&bytes, None).map_err(|e| e.en().to_string())?;
        let doc = self.add_document(self.make_doc(String::new()));
        doc.set_file(Some(file));
        if doc.apply_decoded(&decoded, false).is_err() {
            doc.buffer.set_modified(false);
            self.close_doc(&doc);
            return Err("The content of the file could not be taken over completely into the editor.".into());
        }
        doc.guess_language();
        self.update_tab(&doc);
        self.select_doc(&doc);
        doc.stamp.set(Some(stamp));
        self.watch(&doc);
        self.update_action_states();
        self.schedule_session_save();
        Ok(doc)
    }

    /// Reads `file` into `doc` (asynchronously). `forced` uses exactly that encoding.
    pub fn load_into(
        self: &Rc<Self>,
        doc: &Rc<Document>,
        file: gio::File,
        forced: Option<Enc>,
        undoable: bool,
        then: impl FnOnce(Result<(), String>) + 'static,
    ) {
        if doc.loading.get() {
            then(Err(crate::i18n::t("Das Dokument wird gerade geladen; bitte einen Moment warten.").into()));
            return;
        }
        // issue #62: a background job (conversion, "Alle ersetzen") or a big undo
        // would go on with its remaining blocks on the newly read text – mixed line
        // endings, matches left unreplaced, or the reload taken back by the undo
        if doc.replacing.get() {
            then(Err(crate::document::EditBlock::Replacing.de().into()));
            return;
        }
        let ed = self.clone();
        let doc = doc.clone();
        // nothing may be typed while the file is read: it would be replaced
        let was_editable = doc.view.is_editable();
        doc.banner.set_sensitive(false);
        doc.loading.set(true);
        doc.view.set_editable(false);
        self.update_action_states();
        let then = {
            let (ed, doc) = (ed.clone(), doc.clone());
            move |r: Result<(), String>| {
                doc.loading.set(false);
                doc.banner.set_sensitive(true);
                // a failed (re)load leaves the previous state; a mismatch made it read only
                if r.is_err() && doc.notice.get() != crate::document::Notice::ReadOnly {
                    doc.view.set_editable(was_editable);
                }
                ed.update_action_states();
                then(r);
            }
        };
        glib::spawn_future_local(async move {
            let stamp = probe(&file).await;
            if ed.doc_by_id(doc.id).is_none() {
                // closed while the file was looked at: nothing to report
                doc.loading.set(false);
                return;
            }
            let stamp = match stamp {
                Probe::Exists(s) => Some(s),
                Probe::Missing => {
                    then(Err(crate::i18n::t("Die Datei existiert nicht (mehr).").into()));
                    return;
                }
                Probe::Unreachable(e) => {
                    then(Err(crate::tr!("Der Speicherort ist nicht erreichbar: {e}")));
                    return;
                }
            };
            // only regular files, size looked at first, read with a hard limit
            // (a question above 64 MB) – for every way a file comes in
            let mut read = crate::safeopen::read_for_tab(&ed, &file, LOAD_TIMEOUT, Some(doc.id)).await;
            if ed.doc_by_id(doc.id).is_none() {
                // closed meanwhile: nothing to put anywhere, no messages
                doc.loading.set(false);
                return;
            }
            // Issue #7: a very long line costs the text view a lot of memory (a line of
            // 20 MB: over 1.5 GB) – the person chooses how to open it
            let mut restricted = false;
            let limit = ed.settings.borrow().long_line_warn_kb as usize * 1024;
            let longest = match &read {
                Ok((bytes, _)) if limit > 0 && !doc.long_line_answered.get() => longest_line(bytes),
                _ => 0,
            };
            if limit > 0 && longest > limit {
                let (tx, rx) = async_channel::bounded::<String>(1);
                ed.choose(
                    crate::i18n::t("Sehr lange Zeile"),
                    &crate::tr!(
                        "„{}“ hat eine Zeile mit {} KB (Grenze: {} KB, einstellbar unter Einstellungen → Dateien). Sehr lange Zeilen brauchen im Editor viel Speicher und machen ihn langsam.\n\n„Eingeschränkt“ öffnet sie schreibgeschützt und ohne Zeilenumbruch, „Als Hex“ zeigt nur die Bytes.",
                        file_label(&file),
                        longest / 1024,
                        limit / 1024
                    ),
                    &[
                        ("cancel", crate::i18n::t("_Abbrechen"), None),
                        ("hex", crate::i18n::t("Als _Hex öffnen"), None),
                        ("normal", crate::i18n::t("_Trotzdem normal öffnen"), Some(adw::ResponseAppearance::Destructive)),
                        ("restricted", crate::i18n::t("_Eingeschränkt öffnen"), Some(adw::ResponseAppearance::Suggested)),
                    ],
                    move |r| {
                        let _ = tx.send_blocking(r);
                    },
                );
                match rx.recv().await.unwrap_or_default().as_str() {
                    "restricted" => restricted = true,
                    "normal" => {}
                    "hex" => {
                        if let Some(p) = file.path() {
                            let _ = crate::hexview::open_path(&ed, &p);
                        }
                        read = Err(crate::safeopen::DECLINED.into());
                    }
                    _ => read = Err(crate::safeopen::DECLINED.into()),
                }
                doc.long_line_answered.set(true);
            }
            let result = match read {
                Err(e) => Err(e),
                Ok((bytes, id)) => match {
                    // the bytes go as soon as they are decoded (round 19: lower memory peak)
                    let d = textio::decode(&bytes, forced);
                    drop(bytes);
                    d
                } {
                    Err(e) => Err(e.to_string()),
                    Ok(decoded) => {
                        let first = doc.file.borrow().as_ref().map(|f| !f.equal(&file)).unwrap_or(true)
                            || doc.buffer.language().is_none();
                        doc.set_file(Some(file.clone()));
                        let r = doc.apply_decoded(&decoded, undoable);
                        doc.stamp.set(stamp);
                        doc.file_id.set(id);
                        if restricted {
                            // (issue #7) read-only and without line wrapping
                            doc.no_wrap.set(true);
                            doc.user_readonly.set(true);
                            for v in doc.views() {
                                v.set_wrap_mode(gtk::WrapMode::None);
                            }
                            doc.sync_editable();
                            ed.toast(crate::i18n::t("Eingeschränkt geöffnet: schreibgeschützt, ohne Zeilenumbruch"));
                        }
                        ed.refresh_editorconfig(&doc);
                        if first {
                            doc.guess_language();
                            // issue #14: a file without write permission opens read-only
                            // (like Notepad++), with a notice and "Trotzdem bearbeiten"
                            if !restricted && !doc.user_readonly.get() && file.path().is_some_and(|p| p.is_file() && !textio::file_writable(&p)) {
                                doc.user_readonly.set(true);
                                doc.sync_editable();
                                doc.show_notice(
                                    Notice::NoWrite,
                                    &crate::tr!("„{}“ ist schreibgeschützt (keine Schreibrechte) und wurde schreibgeschützt geöffnet. Bearbeiten ist möglich; gespeichert werden kann dann mit „Speichern unter …“.", doc.title()),
                                );
                            }
                        }
                        r
                    }
                },
            };
            ed.update_tab(&doc);
            ed.update_status();
            ed.sync_doc_action_states();
            then(result);
        });
    }

    /// "Neu laden" / "Mit Kodierung neu öffnen": asks first when there are
    /// unsaved changes; the previous text stays reachable with Ctrl+Z.
    pub fn reload(self: &Rc<Self>, doc: &Rc<Document>, forced: Option<Enc>) {
        let Some(file) = doc.file.borrow().clone() else {
            self.show_error(crate::i18n::t("Neu laden nicht möglich"), crate::i18n::t("Dieses Dokument wurde noch nie gespeichert."));
            return;
        };
        // issue #62: not while a job or a big undo runs on it (menu, tab menu, banner)
        if doc.replacing.get() {
            self.toast(crate::document::EditBlock::Replacing.de());
            return;
        }
        let ed = self.clone();
        let d = doc.clone();
        let go = move || {
            let line = d.cursor_iter().line();
            let (ed2, d2) = (ed.clone(), d.clone());
            ed.load_into(&d, file.clone(), forced, true, move |res| match res {
                Ok(()) => {
                    let it = d2.iter_at(line + 1, 1);
                    d2.buffer.place_cursor(&it);
                    ed2.watch(&d2);
                    ed2.schedule_session_save();
                }
                Err(e) => {
                    if d2.placeholder.get() {
                        d2.make_placeholder(&e);
                    } else if e != crate::safeopen::DECLINED {
                        ed2.show_error(crate::i18n::t("Neu laden fehlgeschlagen"), &format!("{}\n\n{e}", d2.location()));
                    }
                }
            });
        };
        if doc.is_modified() && !doc.placeholder.get() {
            self.choose(
                crate::i18n::t("Ungespeicherte Änderungen verwerfen?"),
                &crate::tr!(
                    "„{}“ wird von der Festplatte neu geladen. Ihre Änderungen können Sie danach mit Strg+Z zurückholen.",
                    doc.title()
                ),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("reload", crate::i18n::t("_Neu laden"), Some(adw::ResponseAppearance::Destructive))],
                move |r| {
                    if r == "reload" {
                        go();
                    }
                },
            );
        } else {
            go();
        }
    }

    /// Shows the "changed by another program" banner when that is the case (asynchronously).
    pub fn check_disk(self: &Rc<Self>, doc: &Rc<Document>) {
        let Some(file) = doc.file.borrow().clone() else { return };
        if doc.placeholder.get() || doc.monitoring.get() {
            // a monitored file follows the disk by itself (monitor.rs)
            return;
        }
        let (d, ed) = (doc.clone(), Rc::downgrade(self));
        glib::spawn_future_local(async move {
            let p = probe(&file).await;
            // issue #13: a deleted (or moved) file: the text is only in Kladde++ now –
            // closing and quitting ask, the session and the closed tabs keep it
            if p == Probe::Missing && d.stamp.get().is_some() {
                if !d.missing.replace(true) {
                    d.show_notice(Notice::Missing, &crate::tr!("„{}“ wurde außerhalb von Kladde++ gelöscht oder verschoben. Der Text ist nur noch im Editor; Speichern legt die Datei neu an.", d.location()));
                    if let Some(ed) = ed.upgrade() {
                        ed.update_tab(&d);
                        ed.sync_doc_action_states();
                        ed.schedule_session_save();
                    }
                }
                return;
            }
            if d.missing.get() && matches!(p, Probe::Exists(_)) {
                // it is back (another program put it there again)
                d.missing.set(false);
                if let Some(ed) = ed.upgrade() {
                    ed.update_tab(&d);
                }
            }
            if d.differs_from(&p) && d.notice.get() != Notice::ChangedOnDisk {
                let what = if p == Probe::Missing { crate::i18n::t("gelöscht oder verschoben") } else { crate::i18n::t("geändert") };
                d.show_notice(Notice::ChangedOnDisk, &crate::tr!("Die Datei wurde außerhalb von Kladde++ {what}."));
            }
        });
    }

    pub fn watch(self: &Rc<Self>, doc: &Rc<Document>) {
        let Some(file) = doc.file.borrow().clone() else { return };
        if let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>) {
            let (d, ed) = (Rc::downgrade(doc), Rc::downgrade(self));
            mon.connect_changed(move |_, _, _, ev| {
                if matches!(
                    ev,
                    gio::FileMonitorEvent::ChangesDoneHint
                        | gio::FileMonitorEvent::Created
                        | gio::FileMonitorEvent::Deleted
                        | gio::FileMonitorEvent::Changed
                ) && (ev != gio::FileMonitorEvent::Changed || d.upgrade().is_some_and(|d| d.monitoring.get()))
                {
                    let (d, ed) = (d.clone(), ed.clone());
                    // after our own save the new stamp is set a moment later
                    glib::timeout_add_local_once(Duration::from_millis(400), move || {
                        if let (Some(d), Some(ed)) = (d.upgrade(), ed.upgrade()) {
                            if d.monitoring.get() {
                                // "Überwachen": follow the file right away (the poll is the fallback)
                                crate::monitor::check(&ed, &d);
                            } else {
                                ed.check_disk(&d);
                            }
                        }
                    });
                }
            });
            *doc.monitor.borrow_mut() = Some(mon);
        }
    }

    // ------------------------------------------------------------------
    // saving
    // ------------------------------------------------------------------

    pub fn save_doc(self: &Rc<Self>, doc: &Rc<Document>, then: impl FnOnce(bool) + 'static) {
        self.save_doc_guarded(doc, None, then);
    }

    pub fn save_doc_guarded(self: &Rc<Self>, doc: &Rc<Document>, guard: Option<Guard>, then: impl FnOnce(bool) + 'static) {
        let file = doc.file.borrow().clone();
        match file {
            Some(f) => self.write_to(doc.clone(), f, true, guard, Box::new(then)),
            None if guard.is_none() => self.save_doc_as(doc, then),
            None => then(false),
        }
    }

    pub fn save_doc_as(self: &Rc<Self>, doc: &Rc<Document>, then: impl FnOnce(bool) + 'static) {
        if let Some(why) = fs_writes_blocked() {
            self.toast(why);
            then(false);
            return;
        }
        if doc.placeholder.get() {
            self.show_error(crate::i18n::t("Speichern nicht möglich"), crate::i18n::t("Diese Datei war nicht erreichbar; ihr Inhalt wurde nie geladen."));
            then(false);
            return;
        }
        let initial = if doc.file.borrow().is_some() { doc.title() } else { format!("{}.txt", doc.untitled) };
        let dialog = gtk::FileDialog::builder().title(crate::i18n::t("Speichern unter")).modal(true).initial_name(initial.as_str()).build();
        // Paket F: the folder after the preferences
        if let Some(dir) = crate::prefs24::dialog_folder(self) {
            dialog.set_initial_folder(Some(&dir));
        }
        let ed = self.clone();
        let doc = doc.clone();
        dialog.save(Some(&self.window), None::<&gio::Cancellable>, move |res| match res {
            Ok(f) => {
                crate::prefs24::note_dialog_folder(&ed, &f);
                ed.save_doc_to(&doc, f, None, then)
            }
            Err(_) => then(false),
        });
    }

    /// Saves under a new file (after "Speichern unter" or an MCP request). The
    /// file chooser already asked about overwriting; a file that is open in
    /// another tab needs one more confirmation.
    pub fn save_doc_to(self: &Rc<Self>, doc: &Rc<Document>, target: gio::File, guard: Option<Guard>, then: impl FnOnce(bool) + 'static) {
        let other = self
            .docs
            .borrow()
            .iter()
            .find(|d| d.id != doc.id && d.file.borrow().as_ref().is_some_and(|f| same_file(f, &target)))
            .cloned();
        let ed = self.clone();
        let d = doc.clone();
        let g = guard.clone();
        let go = move || {
            let old_file = d.file.borrow().clone();
            let old_stamp = d.stamp.get();
            d.set_file(Some(target.clone()));
            d.stamp.set(None);
            let (ed2, d2) = (ed.clone(), d.clone());
            ed.write_to(
                d.clone(),
                target,
                false,
                g,
                Box::new(move |ok| {
                    if ok {
                        // the new place may have another .editorconfig (round 19)
                        ed2.refresh_editorconfig(&d2);
                        if d2.buffer.language().is_none() {
                            d2.guess_language();
                        }
                        ed2.watch(&d2);
                    } else {
                        // keep the old file when saving under the new name failed
                        d2.set_file(old_file);
                        d2.stamp.set(old_stamp);
                    }
                    ed2.update_tab(&d2);
                    then(ok);
                }),
            );
        };
        match other {
            Some(o) => self.choose_until(
                crate::i18n::t("Datei ist in einem anderen Tab geöffnet"),
                &crate::tr!(
                    "„{}“ ist bereits in einem anderen Tab geöffnet{}. Wenn Sie hier speichern, wird diese Datei überschrieben, und der andere Tab zeigt danach einen veralteten Stand.",
                    o.title(),
                    if o.is_modified() { crate::i18n::t(" – mit ungespeicherten Änderungen") } else { "" }
                ),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("overwrite", crate::i18n::t("_Überschreiben"), Some(adw::ResponseAppearance::Destructive))],
                guard.clone(),
                move |r| {
                    if r == "overwrite" && !expired(&guard) {
                        go();
                    }
                },
            ),
            None => go(),
        }
    }

    /// One save at a time per document: a second Ctrl+S waits until the first
    /// one is finished (otherwise an older save could finish last).
    fn write_to(self: &Rc<Self>, doc: Rc<Document>, target: gio::File, check_stamp: bool, guard: Option<Guard>, then: Box<dyn FnOnce(bool)>) {
        // Paket F: -fullReadOnlySavingForbidden
        if let Some(why) = fs_writes_blocked() {
            self.toast(why);
            then(false);
            return;
        }
        if doc.saving.replace(true) {
            let d2 = doc.clone();
            doc.pending_saves
                .borrow_mut()
                .push_back(Box::new(move |ed: &Rc<Editor>| ed.write_to(d2, target, check_stamp, guard, then)));
            return;
        }
        let (ed, d) = (self.clone(), doc.clone());
        let then: Box<dyn FnOnce(bool)> = Box::new(move |ok| {
            d.saving.set(false);
            then(ok);
            let next = d.pending_saves.borrow_mut().pop_front();
            if let Some(next) = next {
                next(&ed);
            }
        });
        self.write_inner(doc, target, check_stamp, guard, then);
    }

    /// The core of every save: encoding check, lossy-read check, check for
    /// changes by other programs, then an atomic asynchronous write.
    fn write_inner(self: &Rc<Self>, doc: Rc<Document>, target: gio::File, check_stamp: bool, guard: Option<Guard>, then: Box<dyn FnOnce(bool)>) {
        // write-check(caller: write_to): saving a document
        if doc.placeholder.get() {
            self.show_error(
                crate::i18n::t("Nicht gespeichert"),
                &crate::tr!("„{}“ war nicht erreichbar; ihr Inhalt wurde nie geladen und wird deshalb nicht überschrieben.", doc.location()),
            );
            then(false);
            return;
        }
        if let Some(b) = doc.edit_block() {
            self.show_error(crate::i18n::t("Nicht gespeichert"), b.de());
            then(false);
            return;
        }
        if expired(&guard) {
            then(false);
            return;
        }
        // 0. opened with "Trotzdem öffnen": first the plain question what saving
        // does to the file (round 18; before, an encoding message came first)
        if doc.lenient.get() && doc.lossy.get() {
            let ed = self.clone();
            let g = guard.clone();
            self.choose_until(
                crate::i18n::t("Ursprünglichen Inhalt überschreiben?"),
                &crate::tr!(
                    "„{}“ wurde mit „Trotzdem öffnen“ als Text gezeigt, obwohl sie keine Textdatei ist. Speichern schreibt den angezeigten Text als UTF-8 (mit � statt der nicht lesbaren Bytes) über die Datei – ihr ursprünglicher Inhalt geht dabei verloren und lässt sich nicht wiederherstellen.",
                    doc.title()
                ),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("save", crate::i18n::t("_Überschreiben"), Some(adw::ResponseAppearance::Destructive))],
                guard,
                move |r| {
                    if r == "save" && !expired(&g) {
                        doc.lossy.set(false);
                        doc.lenient.set(false);
                        // issue #66: part of the save point – if writing fails, an
                        // undo back to the saved text keeps the document changed
                        crate::savepoint::before_property_change(&doc);
                        doc.encoding.set(Enc::Utf8);
                        doc.buffer.set_modified(true);
                        ed.update_tab(&doc);
                        ed.write_inner(doc, target, check_stamp, g, then);
                    } else {
                        then(false);
                    }
                },
            );
            return;
        }
        // 1. can the encoding hold every character? (snapshot of the text + change counter)
        let mut edits_at_start = doc.edits.get();
        let mut bytes = match doc.disk_bytes() {
            Ok(b) => b,
            Err(e) => {
                let guessed = doc.enc_guessed.get();
                let ed = self.clone();
                let g = guard.clone();
                self.choose_until(
                    crate::i18n::t("Zeichen passen nicht in die Kodierung"),
                    &if guessed {
                        // a guessed encoding may simply be wrong: UTF-8 is not the suggestion then
                        crate::tr!(
                            "{e}\n\nKodierung wurde nur geschätzt – bitte prüfen. Ist {} falsch, laden Sie die Datei mit der richtigen Kodierung neu. Gespeichert wurde nichts.",
                            doc.encoding.get().label()
                        )
                    } else {
                        crate::tr!("{e}\n\nGespeichert wurde nichts. Als UTF-8 bleiben alle Zeichen erhalten.")
                    },
                    &if guessed {
                        vec![
                            ("cancel", crate::i18n::t("_Abbrechen"), None),
                            ("show", crate::i18n::t("_Zur Stelle springen"), None),
                            ("utf8", crate::i18n::t("Als _UTF-8 speichern"), None),
                            ("reload", crate::i18n::t("Mit anderer _Kodierung neu laden"), Some(adw::ResponseAppearance::Suggested)),
                        ]
                    } else {
                        vec![
                            ("cancel", crate::i18n::t("_Abbrechen"), None),
                            ("show", crate::i18n::t("_Zur Stelle springen"), None),
                            ("utf8", crate::i18n::t("Als _UTF-8 speichern"), Some(adw::ResponseAppearance::Suggested)),
                        ]
                    },
                    guard,
                    move |r| {
                        if r == "reload" {
                            // the encoding menu of the status bar ("Mit Kodierung neu laden")
                            ed.select_doc(&doc);
                            if ed.st_encoding.is_mapped() {
                                ed.st_encoding.popup();
                            } else {
                                ed.toast(crate::i18n::t("Statusleiste → Kodierung → Gruppe → „Mit Kodierung neu laden“"));
                            }
                            then(false);
                        } else if r == "show" {
                            // the first character the encoding can't hold
                            let it = doc.iter_at(e.line as i32, e.column as i32);
                            doc.unfold_containing(it.line());
                            doc.buffer.select_range(&it, &doc.buffer.iter_at_offset(it.offset() + 1));
                            doc.scroll_to_cursor();
                            doc.active_view().grab_focus();
                            then(false);
                        } else if r == "utf8" && !expired(&g) {
                            // issue #66 (as for "Überschreiben" above)
                            crate::savepoint::before_property_change(&doc);
                            doc.encoding.set(Enc::Utf8);
                            doc.bom.set(false);
                            doc.buffer.set_modified(true);
                            doc.enc_guessed.set(false);
                            ed.update_status();
                            ed.sync_doc_action_states();
                            ed.write_inner(doc, target, check_stamp, g, then);
                        } else {
                            then(false);
                        }
                    },
                );
                return;
            }
        };
        // 2. was the file read without losses?
        if doc.lossy.get() {
            let ed = self.clone();
            let g = guard.clone();
            let body = crate::tr!(
                "Beim Öffnen von „{}“ ließen sich Zeichen nicht umwandeln (sie erscheinen als �). Speichern ersetzt die ursprünglichen Bytes dieser Stellen endgültig – sie gehen verloren.\n\nTipp: „Mit Kodierung neu laden“ in der Statusleiste versucht eine andere Kodierung.",
                doc.title()
            );
            self.choose_until(
                crate::i18n::t("Datei wurde nicht verlustfrei gelesen"),
                &body,
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("save", crate::i18n::t("_Trotzdem speichern"), Some(adw::ResponseAppearance::Destructive))],
                guard,
                move |r| {
                    if r == "save" && !expired(&g) {
                        doc.lossy.set(false);
                        ed.write_inner(doc, target, check_stamp, g, then);
                    } else {
                        then(false);
                    }
                },
            );
            return;
        }
        let ed = self.clone();
        glib::spawn_future_local(async move {
            // 3. did another program change the file? (asynchronous; a dead mount can't hang the editor)
            if check_stamp {
                let p = probe(&target).await;
                if let Probe::Unreachable(e) = &p {
                    ed.show_error(
                        crate::i18n::t("Speicherort nicht erreichbar"),
                        &crate::tr!("{}\n\n{e}\n\nGespeichert wurde nichts; Ihr Text ist weiterhin im Editor.", doc.location()),
                    );
                    then(false);
                    return;
                }
                let changed = match (doc.stamp.get(), &p) {
                    (Some(a), Probe::Exists(b)) => a != *b,
                    (None, Probe::Exists(_)) => true, // unknown base (e.g. older session): better ask
                    _ => false,                       // file gone: saving recreates it
                };
                if changed {
                    let ed2 = ed.clone();
                    let g = guard.clone();
                    ed.choose_until(
                        crate::i18n::t("Datei wurde außerhalb geändert"),
                        &crate::tr!(
                            "„{}“ wurde verändert, seit Kladde++ sie geöffnet oder gespeichert hat – vielleicht von einem anderen Programm.\n\nÜberschreiben ersetzt diese fremden Änderungen. Neu laden holt sie in den Editor (Ihre Fassung bleibt mit Strg+Z erreichbar).",
                            doc.title()
                        ),
                        &[
                            ("cancel", crate::i18n::t("_Abbrechen"), None),
                            ("reload", crate::i18n::t("_Neu laden"), None),
                            ("overwrite", crate::i18n::t("_Überschreiben"), Some(adw::ResponseAppearance::Destructive)),
                        ],
                        guard,
                        move |r| match r.as_str() {
                            "overwrite" if !expired(&g) => ed2.write_inner(doc, target, false, g, then),
                            "reload" if !expired(&g) => {
                                let (ed3, d3) = (ed2.clone(), doc.clone());
                                ed2.load_into(&doc, target, Some(doc.encoding.get()), true, move |res| {
                                    if let Some(e) = res.err().filter(|e| e.as_str() != crate::safeopen::DECLINED) {
                                        ed3.show_error(crate::i18n::t("Neu laden fehlgeschlagen"), &format!("{}\n\n{e}", d3.location()));
                                    }
                                });
                                then(false);
                            }
                            _ => then(false),
                        },
                    );
                    return;
                }
            }
            if expired(&guard) {
                then(false);
                return;
            }
            // 3b. round 21: .editorconfig on save (when switched on) – only now, after
            // every question that could cancel the save; the rules of the target's folder
            let ec_on = ed.settings.borrow().editorconfig && ed.settings.borrow().editorconfig_on_save;
            let looked_up = if ec_on { crate::editorconfig_ui::save_rules_for(&doc, target.path().as_deref()).await } else { None };
            if ec_on && crate::editorconfig_ui::on_save(&doc, target.path().as_deref(), looked_up) {
                match doc.disk_bytes() {
                    Ok(b) => {
                        bytes = b;
                        edits_at_start = doc.edits.get();
                    }
                    Err(e) => {
                        ed.show_error(crate::i18n::t("Nicht gespeichert"), &e.to_string());
                        then(false);
                        return;
                    }
                }
            }
            // 4. write: temporary file → fsync → rename (GIO), permissions kept;
            // the symlink check runs in a worker thread, the write has a time limit
            let real = match resolve_symlink_async(&target).await {
                Ok(r) if expired(&guard) => {
                    // the call ended while the link was looked up: nothing is written
                    let _ = r;
                    then(false);
                    return;
                }
                Ok(r) => r,
                Err(e) => {
                    ed.show_error(
                        crate::i18n::t("Speichern fehlgeschlagen"),
                        &crate::tr!("{}\n\n{e}\n\nDie Datei auf der Festplatte ist unverändert; Ihr Text ist weiterhin im Editor.", doc.location()),
                    );
                    then(false);
                    return;
                }
            };
            // Paket F: the backup of the file as it is on disk, BEFORE it is
            // overwritten (Preferences → Dateien → Sicherung; off by default);
            // when it fails the person decides – never silently on
            let cfg = crate::backup::Config::from_settings(&ed.settings.borrow());
            if cfg.mode != 0 {
                if let Some(p) = real.path() {
                    let r = blocking(Duration::from_secs(20), move || crate::backup::make(&cfg, &p)).await;
                    let failed = match r {
                        Some(Ok(_)) => None,
                        Some(Err(e)) => Some(e),
                        None => Some(crate::i18n::t("Zeitüberschreitung beim Sichern").to_string()),
                    };
                    if let Some(e) = failed {
                        let (tx, rx) = async_channel::bounded::<String>(1);
                        ed.choose(
                            crate::i18n::t("Sicherung nicht möglich"),
                            &crate::tr!("Vor dem Speichern sollte „{}“ gesichert werden, das ging nicht:\n\n{e}\n\nOhne Sicherung speichern?", doc.location()),
                            &[("cancel", crate::i18n::t("_Abbrechen"), None), ("save", crate::i18n::t("_Ohne Sicherung speichern"), Some(adw::ResponseAppearance::Destructive))],
                            move |r| {
                                let _ = tx.send_blocking(r);
                            },
                        );
                        let answer = rx.recv().await.unwrap_or_default();
                        if answer != "save" || expired(&guard) {
                            then(false);
                            return;
                        }
                    }
                }
            }
            // round 20: extended attributes (ACLs, user.*) survive the replacement
            let xattrs = real.path().map(|p| crate::textio::read_xattrs(&p)).unwrap_or_default();
            // issue #11: the one safe write (never a half-written or empty file)
            let written = write_bytes(&real, bytes).await;
            match written {
                Ok(_) => {
                    if let Some(p) = real.path() {
                        crate::textio::write_xattrs(&p, &xattrs);
                    }
                    if let Probe::Exists(s) = probe(&real).await {
                        doc.stamp.set(Some(s));
                    }
                    // only "saved" when nobody typed while the file was written
                    if doc.edits.get() == edits_at_start {
                        doc.buffer.set_modified(false);
                        // round 20: the change history: these lines are saved now
                        doc.change_saved(doc.text());
                    }
                    doc.missing.set(false);
                    if matches!(doc.notice.get(), Notice::ChangedOnDisk | Notice::Missing | Notice::Lossy | Notice::MixedEol) {
                        doc.show_notice(Notice::None, "");
                    }
                    ed.update_tab(&doc);
                    ed.update_status();
                    let loc = doc.location();
                    ed.settings.borrow_mut().add_recent(&loc);
                    if !ed.screenshot_mode {
                        ed.settings.borrow().save();
                    }
                    ed.update_recent_menu();
                    ed.schedule_session_save();
                    then(true);
                }
                Err(f) => {
                    ed.save_failed(&doc, &f.text(&doc.location()));
                    then(false);
                }
            }
        });
    }

    /// A save failed: the error with the true state of the file on disk, and
    /// (issue #14) "Speichern unter …" right there – a read-only file, a full
    /// disk or a missing permission need another place.
    pub(crate) fn save_failed(self: &Rc<Self>, doc: &Rc<Document>, body: &str) {
        let (ed, d) = (self.clone(), doc.clone());
        self.choose(
            crate::i18n::t("Speichern fehlgeschlagen"),
            body,
            &[("ok", crate::i18n::t("_OK"), None), ("save-as", crate::i18n::t("Speichern _unter …"), Some(adw::ResponseAppearance::Suggested))],
            move |r| {
                if r == "save-as" {
                    ed.save_doc_as(&d, |_| {});
                }
            },
        );
    }

    /// Asks whether to save the given documents; `then(true)` when it's fine to go on.
    pub fn ask_save_then(self: &Rc<Self>, docs: Vec<Rc<Document>>, then: impl Fn(bool) + 'static) {
        // issue #13: a file deleted outside Kladde++ says so
        let names: Vec<String> = docs
            .iter()
            .map(|d| if d.missing.get() && !d.is_modified() { crate::tr!("• {} (Datei gelöscht oder verschoben)", d.title()) } else { format!("• {}", d.title()) })
            .collect();
        let heading = if docs.len() == 1 { crate::i18n::t("Änderungen speichern?") } else { crate::i18n::t("Alle Änderungen speichern?") };
        let body = crate::tr!("Ungespeicherte Änderungen gehen sonst verloren.\n\n{}", names.join("\n"));
        let ed = self.clone();
        let then: Rc<dyn Fn(bool)> = Rc::new(then);
        self.choose(
            heading,
            &body,
            &[
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("discard", crate::i18n::t("_Verwerfen"), Some(adw::ResponseAppearance::Destructive)),
                ("save", crate::i18n::t("_Speichern"), Some(adw::ResponseAppearance::Suggested)),
            ],
            move |r| match r.as_str() {
                "discard" => {
                    for d in &docs {
                        d.buffer.set_modified(false);
                    }
                    then(true)
                }
                "save" => ed.save_many(docs, then),
                _ => then(false),
            },
        );
    }

    fn save_many(self: &Rc<Self>, mut docs: Vec<Rc<Document>>, then: Rc<dyn Fn(bool)>) {
        if docs.is_empty() {
            then(true);
            return;
        }
        let d = docs.remove(0);
        let ed = self.clone();
        self.save_doc(&d, move |ok| {
            if ok {
                ed.save_many(docs, then);
            } else {
                then(false);
            }
        });
    }

    // ------------------------------------------------------------------
    // session
    // ------------------------------------------------------------------

    pub(crate) fn session_tab(&self, d: &Document, pinned: bool) -> Option<SessionTab> {
        // temporary comparison tabs ("(gespeichert)", "(HEAD)") never (round 18)
        if d.temp.get() {
            return None;
        }
        let file = d.file.try_borrow().ok()?.clone();
        // a placeholder never stores its (empty) buffer as "unsaved text"
        let unsaved = !d.placeholder.get() && (d.is_modified() || file.is_none() || d.missing.get());
        if file.is_none() && d.buffer.char_count() == 0 {
            return None;
        }
        let stamp = d.stamp.get();
        Some(SessionTab {
            path: file.as_ref().and_then(|f| f.path()).map(|p| p.display().to_string()),
            uri: file.as_ref().map(|f| f.uri().to_string()),
            text: if unsaved { Some(d.text()) } else { None },
            title: Some(d.untitled.clone()),
            language: d.language_id(),
            cursor: d.cursor_iter().offset(),
            encoding: d.encoding.get(),
            bom: d.bom.get(),
            eol: d.eol.get(),
            bookmarks: d.bookmark_lines(),
            disk_mtime: stamp.map(|s| s.mtime_us),
            disk_size: stamp.map(|s| s.size),
            lossy: d.lossy.get(),
            raw_bytes: d.raw_bytes.get(),
            pinned,
            folds: d.folded_headers(),
            hidden: d.hidden_blocks(),
            eol_marks: Vec::new(),
            raw_eol: true,
            view: 0,
            cloned: false,
            tab_colour: d.tab_colour.get(),
            readonly: d.user_readonly.get(),
        })
    }

    /// Collects the session; `None` while the tab list is being changed.
    pub fn build_session(&self) -> Option<Session> {
        let docs = self.docs.try_borrow().ok()?.clone();
        let mut session = Session::default();
        // both views: main pages are tabs (with their view), clone pages mark "cloned"
        let mut cloned: Vec<u32> = Vec::new();
        let mut selected_docs: [Option<u32>; 2] = [None, None];
        for (k, tv) in self.tab_views().iter().enumerate() {
            let selected = tv.selected_page().map(|p| p.child());
            for i in 0..tv.n_pages() {
                let page = tv.nth_page(i);
                let child = page.child();
                if let Some(d) = docs.iter().find(|d| d.clone_root().is_some_and(|c| c == child)) {
                    cloned.push(d.id);
                    if selected.as_ref() == Some(&child) {
                        selected_docs[k] = Some(d.id);
                    }
                    continue;
                }
                let Some(d) = docs.iter().find(|d| d.root.upcast_ref::<gtk::Widget>() == &child) else { continue };
                let Some(mut tab) = self.session_tab(d, page.is_pinned()) else { continue };
                tab.view = k as u8;
                tab.cloned = d.clone_attached();
                if selected.as_ref() == Some(&child) {
                    selected_docs[k] = Some(d.id);
                }
                session.tabs.push(tab);
            }
        }
        let _ = cloned;
        // which tab is selected in each view (by position in `tabs`)
        let order: Vec<u32> = (0..2)
            .flat_map(|k| {
                let tv = self.tab_views()[k].clone();
                (0..tv.n_pages()).filter_map(move |i| Some(tv.nth_page(i).child())).collect::<Vec<_>>()
            })
            .filter_map(|c| docs.iter().find(|d| d.root.upcast_ref::<gtk::Widget>() == &c).map(|d| d.id))
            .collect();
        let index_of = |id: Option<u32>| id.and_then(|id| order.iter().position(|x| *x == id));
        session.active = index_of(selected_docs[0]).unwrap_or(0);
        session.active2 = index_of(selected_docs[1]);
        session.active_pane = self.active_pane.get();
        {
            let s = self.settings.try_borrow().ok()?;
            session.split_vertical = Some(s.split_vertical);
            session.split_position = (s.split_position > 0).then_some(s.split_position);
        }
        session.closed = self.closed_tabs.try_borrow().ok()?.clone();
        session.folders = crate::workspace::roots().iter().map(|p| p.display().to_string()).collect();
        session.folder = self
            .folder
            .try_borrow()
            .ok()?
            .as_ref()
            .and_then(|f| f.path())
            .map(|p| p.display().to_string());
        Some(session)
    }

    /// What the regular save writes: with "Sitzung wiederherstellen" off only the folder.
    fn regular_session(&self) -> Option<Session> {
        if self.settings.borrow().restore_session {
            return self.build_session();
        }
        let mut s = Session::default();
        s.folder = self.folder.borrow().as_ref().and_then(|f| f.path()).map(|p| p.display().to_string());
        s.folders = crate::workspace::roots().iter().map(|p| p.display().to_string()).collect();
        Some(s)
    }

    /// Writes the session now, on this thread (closing, shutdown). Errors are returned.
    pub fn save_session_now(&self) -> Result<(), String> {
        // issue #40: the session of the restart after an update stays as written
        if self.screenshot_mode || self.restoring.get() || self.emergency_done.get() || self.nosession.get() || self.restarting.get() {
            return Ok(());
        }
        let session = self.regular_session().ok_or(crate::i18n::t("Die Tab-Liste wird gerade verändert"))?;
        let seq = crate::settings::next_session_seq();
        session.save_seq(seq).map_err(|e| e.to_string())?;
        self.session_dirty.set(false);
        Ok(())
    }

    /// Signal or crash: always the full session (marked as emergency), never
    /// while a session is being restored, and nothing afterwards overwrites it.
    pub fn emergency_save(&self) -> Result<(), String> {
        // -nosession / -multiInst: the session of the main Kladde++ is never touched,
        // not even after a signal or a crash
        if self.screenshot_mode || self.restoring.get() || self.nosession.get() {
            return Ok(());
        }
        let mut session = self.build_session().ok_or(crate::i18n::t("Die Tab-Liste war gerade gesperrt"))?;
        session.emergency = true;
        // newest sequence number: a background save still running can't overwrite it
        self.emergency_done.set(true);
        let seq = crate::settings::next_session_seq();
        session.save_seq(seq).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Writes the session in the background: collected here, serialized and
    /// written (fsync) in a worker thread.
    pub fn save_session_async(self: &Rc<Self>) {
        if self.screenshot_mode || self.restoring.get() || self.emergency_done.get() || self.nosession.get() {
            return;
        }
        if self.session_saving.get() {
            self.session_dirty.set(true); // the running save will be followed by another one
            return;
        }
        let Some(session) = self.regular_session() else {
            self.session_dirty.set(true);
            return;
        };
        self.session_saving.set(true);
        self.session_dirty.set(false);
        SESSION_TIMES.with(|t| t.set((t.get().0, Some(std::time::Instant::now()))));
        let ed = self.clone();
        let seq = crate::settings::next_session_seq();
        glib::spawn_future_local(async move {
            // with a time limit: a hanging disk must not block every later session save
            let result = blocking(Duration::from_secs(20), move || session.save_seq(seq).map(|_| ()).map_err(|e| e.to_string()))
                .await
                .unwrap_or_else(|| Err(crate::i18n::t("Zeitüberschreitung beim Sichern der Sitzung (20 s)").into()));
            ed.session_saving.set(false);
            match result {
                Ok(()) => {
                    ed.session_error_shown.set(false);
                    crate::fileio::debug_time("session written");
                }
                Err(e) => {
                    ed.session_dirty.set(true);
                    if !ed.session_error_shown.replace(true) {
                        ed.show_error(
                            crate::i18n::t("Sitzung konnte nicht gesichert werden"),
                            &crate::tr!("{e}\n\nUngespeicherte Tabs sind im Moment nur im Editor vorhanden. Bitte speichern Sie wichtige Dokumente."),
                        );
                    }
                }
            }
        });
    }

    /// Saves the session 3 seconds after the last change (and at least every 30 s, see `start_session_clock`).
    pub fn schedule_session_save(self: &Rc<Self>) {
        if self.screenshot_mode || self.restoring.get() || self.restarting.get() {
            return;
        }
        self.session_dirty.set(true);
        if let Some(id) = self.session_timer.borrow_mut().take() {
            id.remove();
        }
        let ed = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(SESSION_DELAY, move || {
            if let Some(ed) = ed.upgrade() {
                ed.session_timer.borrow_mut().take();
                ed.save_session_async();
            }
        });
        *self.session_timer.borrow_mut() = Some(id);
    }

    /// Fixed 30-second clock: saves when something changed, even while typing nonstop.
    pub fn start_session_clock(self: &Rc<Self>) {
        SESSION_TIMES.with(|t| t.set((Some(std::time::Instant::now()), t.get().1)));
        let ed = Rc::downgrade(self);
        glib::timeout_add_local(SESSION_INTERVAL, move || {
            let Some(ed) = ed.upgrade() else { return glib::ControlFlow::Break };
            if ed.session_dirty.get() {
                ed.save_session_async();
            }
            glib::ControlFlow::Continue
        });
    }

    pub fn restore_session(self: &Rc<Self>) {
        let loaded = Session::load();
        if let Some(w) = loaded.warning.clone() {
            let ed = self.clone();
            glib::idle_add_local_once(move || ed.show_error(crate::i18n::t("Sitzung"), &w));
        }
        let mut session = loaded.session;
        // round 27: the emergency copies of a Kladde++ that ended without a word
        // (killed, crashed) are newer than its session: they go into it, the
        // session is written at once, then the copies go
        let rescued = crate::rescue::orphans();
        if !rescued.is_empty() {
            let when = std::fs::metadata(crate::settings::config_dir().join("session.json")).and_then(|m| m.modified()).ok();
            let n = crate::rescue::merge(&mut session, &rescued, when);
            session.emergency = true;
            match session.save_seq(crate::settings::next_session_seq()) {
                Ok(_) => crate::rescue::drop_orphans(&rescued),
                Err(e) => eprintln!("kladde: emergency copies kept – the session could not be written: {e}"),
            }
            eprintln!("kladde: {n} unsaved tab(s) from the emergency copies");
        }
        // no file system check here (a dead mount would block the start);
        // the folder list loads asynchronously and simply stays empty when unreachable
        if session.folders.is_empty() {
            if let Some(f) = &session.folder {
                self.set_folder(&gio::File::for_path(f));
            }
        }
        for f in &session.folders {
            crate::workspace::add_root(self, std::path::Path::new(f));
        }
        // issue #40: after "Neu starten" (update) every tab comes back
        let restore_all = self.settings.borrow().restore_session || session.restart;
        if !restore_all {
            if !session.emergency {
                return;
            }
            // "Sitzung wiederherstellen" is off, but the program was ended without
            // asking (signal/crash): bring back the unsaved tabs anyway
            session.tabs.retain(|t| t.text.is_some());
            if session.tabs.is_empty() {
                return;
            }
            let ed = self.clone();
            glib::idle_add_local_once(move || {
                ed.show_error(
                    crate::i18n::t("Ungespeicherte Tabs gerettet"),
                    crate::i18n::t("Kladde++ wurde zuletzt ohne Rückfrage beendet. Die ungespeicherten Tabs wurden wiederhergestellt."),
                )
            });
        }
        *self.closed_tabs.borrow_mut() = session.closed.clone();
        self.restoring.set(true);
        let mut placed: Vec<(Rc<Document>, u8, bool)> = Vec::new();
        let mut docs = Vec::new();
        for t in &session.tabs {
            let file = t
                .uri
                .as_deref()
                .map(gio::File::for_uri)
                .or_else(|| t.path.as_deref().map(gio::File::for_path));
            let (enc, bom_from_variant) = t.encoding.split();
            let doc = match (&t.text, file) {
                // unsaved text is ALWAYS restored – even when its file is not reachable
                (Some(text), file) => {
                    let name = if file.is_none() { self.new_untitled_name() } else { String::new() };
                    let doc = self.add_document(self.make_doc(name));
                    doc.set_file(file.clone());
                    doc.set_initial_text(&t.restored_text(text));
                    doc.buffer.set_modified(true);
                    doc.encoding.set(enc);
                    doc.bom.set(t.bom || bom_from_variant);
                    doc.eol.set(t.eol);
                    doc.lossy.set(t.lossy);
                    doc.set_raw_bytes(t.raw_bytes);
                    if let (Some(m), Some(s)) = (t.disk_mtime, t.disk_size) {
                        doc.stamp.set(Some(Stamp { mtime_us: m, size: s }));
                    }
                    if let Some(f) = file {
                        let (ed, d) = (self.clone(), doc.clone());
                        glib::spawn_future_local(async move {
                            match probe(&f).await {
                                Probe::Missing => {
                                    d.missing.set(true);
                                    d.show_notice(
                                        Notice::Missing,
                                        &crate::tr!("„{}“ gibt es zurzeit nicht. Der ungespeicherte Text wurde aus der Sitzung wiederhergestellt; Speichern legt die Datei dort neu an.", d.location()),
                                    );
                                }
                                Probe::Unreachable(e) => {
                                    d.missing.set(true);
                                    d.show_notice(
                                        Notice::Missing,
                                        &crate::tr!("„{}“ ist zurzeit nicht erreichbar ({e}). Der ungespeicherte Text wurde aus der Sitzung wiederhergestellt.", d.location()),
                                    );
                                }
                                p @ Probe::Exists(_) => {
                                    if d.differs_from(&p) {
                                        d.show_notice(
                                            Notice::ChangedOnDisk,
                                            crate::i18n::t("Die Datei wurde seit der letzten Sitzung außerhalb von Kladde++ geändert. Ihr ungespeicherter Text ist erhalten; vor dem Speichern fragt Kladde++ nach."),
                                        );
                                    }
                                    ed.watch(&d);
                                }
                            }
                        });
                    } else if t.lossy {
                        doc.show_notice(Notice::Lossy, crate::i18n::t("Diese Datei wurde nicht verlustfrei gelesen; Speichern erst nach Rückfrage."));
                    }
                    self.finish_restored_tab(&doc, t);
                    doc
                }
                // saved files are read again; unreachable ones stay as a tab
                (None, Some(file)) => {
                    let doc = self.add_document(self.make_doc(String::new()));
                    doc.set_file(Some(file.clone()));
                    doc.placeholder.set(true);
                    doc.view.set_editable(false);
                    // "Erneut versuchen" reads with the encoding from the session
                    doc.encoding.set(t.encoding);
                    doc.bom.set(t.bom);
                    doc.eol.set(t.eol);
                    self.update_tab(&doc);
                    let (ed, d, t2) = (self.clone(), doc.clone(), t.clone());
                    self.load_into(&doc, file, Some(t.encoding), false, move |res| match res {
                        Ok(()) => {
                            d.lossy.set(d.lossy.get() || t2.lossy);
                            ed.watch(&d);
                            ed.finish_restored_tab(&d, &t2);
                        }
                        // every read error (EIO, host down, binary …): keep the tab as a placeholder
                        Err(e) => {
                            d.make_placeholder(&e);
                            ed.update_tab(&d);
                        }
                    });
                    if t.pinned {
                        if let Some(p) = self.page_for(&doc) {
                            if let Some(k) = self.view_of_page(&p) {
                                self.tab_views()[k].set_page_pinned(&p, true);
                            }
                        }
                    }
                    doc
                }
                (None, None) => continue,
            };
            self.update_tab(&doc);
            placed.push((doc.clone(), t.view, t.cloned));
            docs.push(doc);
        }
        // the two views: layout and divider first, then the tabs of the other view
        // move there and clones appear again
        if let Some(v) = session.split_vertical {
            self.set_split_vertical(v);
        }
        if let Some(p) = session.split_position.filter(|p| *p > 0) {
            self.settings.borrow_mut().split_position = p;
        }
        for (d, view, _) in &placed {
            if *view == 1 {
                if let Some(p) = self.page_for(d) {
                    self.tab_view.transfer_page(&p, &self.tab_view2, self.tab_view2.n_pages());
                }
            }
        }
        for (d, _, cloned) in &placed {
            if *cloned && !d.clone_attached() {
                self.toggle_clone_view(d);
            }
        }
        self.update_panes();
        self.restoring.set(false);
        if let Some(i) = session.active2 {
            if let Some(d) = docs.get(i) {
                self.set_active_pane(1);
                self.select_doc(d);
            }
        }
        self.set_active_pane(if session.active_pane == 1 && self.tab_view2.n_pages() > 0 { 1 } else { 0 });
        if let Some(d) = docs.get(session.active).or(docs.first()) {
            if session.active_pane != 1 {
                self.select_doc(d);
            }
            let d = d.clone();
            glib::idle_add_local_once(move || d.scroll_to_cursor());
        }
    }

    pub(crate) fn finish_restored_tab(&self, doc: &Rc<Document>, t: &SessionTab) {
        doc.tab_colour.set(t.tab_colour.min(5));
        if let Some(lang) = &t.language {
            let l = crate::udl::manager().language(lang);
            doc.set_language_checked(l.as_ref());
        }
        let it = doc.buffer.iter_at_offset(t.cursor);
        doc.buffer.place_cursor(&it);
        for b in &t.bookmarks {
            doc.toggle_bookmark(*b);
        }
        if !t.folds.is_empty() {
            doc.restore_folds(&t.folds);
        }
        crate::hidelines::restore(doc, &t.hidden);

        if t.readonly {
            doc.user_readonly.set(true);
            doc.sync_editable();
        }
        if t.pinned {
            if let Some(p) = self.page_for(doc) {
                if !p.is_pinned() {
                    if let Some(k) = self.view_of_page(&p) {
                        self.tab_views()[k].set_page_pinned(&p, true);
                    }
                }
            }
        }
        self.update_tab(doc);
    }

    // ------------------------------------------------------------------
    // closed tabs
    // ------------------------------------------------------------------

    /// Remembers a closed tab for "Zuletzt geschlossenen Tab öffnen" (Ctrl+Shift+T).
    pub fn remember_closed(&self, d: &Document) {
        let file = d.file.borrow().clone();
        if file.is_none() && d.buffer.char_count() == 0 {
            return;
        }
        let tab = SessionTab {
            uri: file.as_ref().map(|f| f.uri().to_string()),
            // text of a new document is kept, a saved file is read again from disk;
            // round 21: unsaved changes and a file that is gone (trash) keep their text too
            text: if file.is_none() || d.is_modified() || d.missing.get() { Some(d.text()) } else { None },
            title: Some(d.untitled.clone()),
            language: d.language_id(),
            cursor: d.cursor_iter().offset(),
            encoding: d.encoding.get(),
            bom: d.bom.get(),
            eol: d.eol.get(),
            raw_bytes: d.raw_bytes.get(),
            ..Default::default()
        };
        let unsaved = tab.text.is_some();
        push_closed(&mut self.closed_tabs.borrow_mut(), tab, unsaved);
    }

    pub fn reopen_closed_tab(self: &Rc<Self>) {
        let Some(t) = self.closed_tabs.borrow_mut().pop() else {
            self.toast(crate::i18n::t("Kein geschlossener Tab zum Wiederherstellen"));
            return;
        };
        match (&t.uri, &t.text) {
            // round 21: the text as it was (unsaved changes, or a file moved to the trash)
            (Some(uri), Some(text)) => {
                let d = self.new_document();
                d.set_initial_text(&t.restored_text(text));
                d.encoding.set(t.encoding);
                d.set_raw_bytes(t.raw_bytes);
                d.bom.set(t.bom);
                d.eol.set(t.eol);
                let f = gio::File::for_uri(uri);
                let gone = f.path().is_some_and(|p| std::fs::symlink_metadata(p).is_err());
                d.set_file(Some(f));
                d.missing.set(gone);
                d.buffer.set_modified(true);
                if let Some(l) = &t.language {
                    d.set_language_checked(crate::udl::manager().language(l).as_ref());
                }
                d.buffer.place_cursor(&d.buffer.iter_at_offset(t.cursor));
                self.update_tab(&d);
                if !gone {
                    self.watch(&d);
                }
            }
            (Some(uri), None) => {
                let cursor = t.cursor;
                self.open_file(gio::File::for_uri(uri), move |r| {
                    if let Ok(d) = r {
                        d.buffer.place_cursor(&d.buffer.iter_at_offset(cursor));
                        d.scroll_to_cursor();
                    }
                });
            }
            (None, Some(text)) => {
                let d = self.new_document();
                d.set_initial_text(&t.restored_text(text));
                d.buffer.set_modified(true);
                if let Some(l) = &t.language {
                    d.set_language_checked(crate::udl::manager().language(l).as_ref());
                }
                self.update_tab(&d);
            }
            _ => {}
        }
        self.schedule_session_save();
    }
}

/// Runs `f` on the main loop when the process receives `signum`
/// (GLib's g_unix_signal_add_full; the handler runs like any other GLib source).
pub fn on_unix_signal(signum: i32, f: impl Fn() + 'static) {
    type Handler = Box<dyn Fn()>;
    extern "C" {
        fn g_unix_signal_add_full(
            priority: i32,
            signum: i32,
            handler: Option<unsafe extern "C" fn(*mut std::ffi::c_void) -> i32>,
            user_data: *mut std::ffi::c_void,
            notify: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>,
        ) -> u32;
    }
    unsafe extern "C" fn trampoline(data: *mut std::ffi::c_void) -> i32 {
        // SAFETY: `data` is the Box<Handler> created below and lives until `destroy`.
        let f = unsafe { &*(data as *const Handler) };
        f();
        0 // G_SOURCE_REMOVE: handle the signal once
    }
    unsafe extern "C" fn destroy(data: *mut std::ffi::c_void) {
        // SAFETY: created by Box::into_raw below, freed exactly once by GLib.
        drop(unsafe { Box::from_raw(data as *mut Handler) });
    }
    let boxed: Box<Handler> = Box::new(Box::new(f));
    // SAFETY: valid function pointers; GLib owns `user_data` until `destroy`.
    unsafe {
        g_unix_signal_add_full(0, signum, Some(trampoline), Box::into_raw(boxed) as *mut _, Some(destroy));
    }
}

/// Round 23: the list of closed tabs ("Zuletzt geschlossenen Tab öffnen"). At
/// most 20 entries without own text; entries that hold text that is nowhere
/// else (unsaved changes, a file moved to the trash, a new document) are never
/// dropped – the trash dialog promises that the text comes back. The list is
/// part of the session, so it survives a restart too.
pub fn push_closed(list: &mut Vec<crate::settings::SessionTab>, tab: crate::settings::SessionTab, _unsaved: bool) {
    list.push(tab);
    let plain = list.iter().filter(|t| t.text.is_none()).count();
    if plain > 20 {
        if let Some(i) = list.iter().position(|t| t.text.is_none()) {
            list.remove(i);
        }
    }
}
