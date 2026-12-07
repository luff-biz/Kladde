// SPDX-License-Identifier: GPL-3.0-or-later
//! "Ausführen" in the window (Notepad++'s Run menu plus the essentials of
//! NppExec): the run dialog (F5), saved commands with shortcuts, the output
//! panel (live stdout/stderr, exit code, time, "Stoppen", clickable
//! "datei:zeile:spalte"), "Im Terminal öffnen" and "Im Browser öffnen".
//!
//! Safety rules (see README → Sicherheit): OFF by default and switched on only
//! in the preferences; while off the menu only offers "Ausführen aktivieren …"
//! and the palette shows none of it; a command only starts on an action of the
//! person; MCP and macros can't start, read or change anything here; on the
//! host only through `flatpak-spawn --host`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::document::Document;
use crate::editor::Editor;
use crate::runner::{self, Event, Where};
use crate::settings::SavedCommand;

/// The output panel below the tabs (like NppExec's console).
pub struct OutputPanel {
    pub paned: gtk::Paned,
    pub root: gtk::Box,
    pub view: gtk::TextView,
    pub title: gtk::Label,
    pub status: gtk::Label,
    pub stop: gtk::Button,
    /// the running (or last) command
    pub running: RefCell<Option<runner::Running>>,
    /// the command's folder (for relative "file:line" in the output)
    pub dir: RefCell<Option<PathBuf>>,
    /// increases with every run; late output of an older run is dropped
    pub generation: Cell<u64>,
    /// first line not checked for "file:line" yet
    checked_line: Cell<i32>,
    /// "Stoppen" was pressed for the running command
    pub stopping: Cell<bool>,
    /// the end of the command was shown (status, output): only then it no longer
    /// "runs" (round 18 – the state and the status line never disagree)
    pub ended: Cell<bool>,
    /// characters in the last (unfinished) line of the output
    line_len: Cell<usize>,
}

/// Longer output lines are broken in the panel.
const MAX_LINE: usize = 2000;

impl OutputPanel {
    pub fn new(content: &impl IsA<gtk::Widget>) -> OutputPanel {
        let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).hexpand(true).build();
        let status = gtk::Label::builder().xalign(1.0).css_classes(["dimmed", "numeric"]).build();
        status.set_accessible_role(gtk::AccessibleRole::Status);
        let stop = gtk::Button::builder().label(crate::i18n::t("_Stoppen")).use_underline(true).css_classes(["destructive-action"]).visible(false).build();
        stop.set_action_name(Some("win.run-stop"));
        let clear = gtk::Button::builder().icon_name("edit-clear-all-symbolic").tooltip_text(crate::i18n::t("Ausgabe leeren")).css_classes(["flat"]).build();
        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(crate::i18n::t("Ausgabe schließen"))
            .css_classes(["flat", "circular"])
            .action_name("win.run-panel")
            .build();
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.set_margin_start(12);
        head.set_margin_end(6);
        head.set_margin_top(4);
        head.set_margin_bottom(4);
        for w in [title.upcast_ref::<gtk::Widget>(), status.upcast_ref(), stop.upcast_ref(), clear.upcast_ref(), close.upcast_ref()] {
            head.append(w);
        }
        let view = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .left_margin(12)
            .right_margin(12)
            .top_margin(6)
            .bottom_margin(6)
            .build();
        view.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Ausgabe des Befehls"))]);
        let buf = view.buffer();
        buf.create_tag(Some("err"), &[("foreground", &"#e01b24")]);
        buf.create_tag(Some("info"), &[("style", &gtk::pango::Style::Italic), ("foreground", &"#9a9996")]);
        buf.create_tag(Some("link"), &[("underline", &gtk::pango::Underline::Single)]);
        let b2 = buf.clone();
        clear.connect_clicked(move |_| b2.set_text(""));
        let scroll = gtk::ScrolledWindow::builder().child(&view).vexpand(true).min_content_height(120).build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(&head);
        root.append(&scroll);
        root.set_visible(false);
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(content)
            .end_child(&root)
            .resize_start_child(true)
            .resize_end_child(false)
            .shrink_end_child(false)
            .vexpand(true)
            .build();
        OutputPanel {
            paned,
            root,
            view,
            title,
            status,
            stop,
            running: RefCell::new(None),
            dir: RefCell::new(None),
            generation: Cell::new(0),
            checked_line: Cell::new(0),
            stopping: Cell::new(false),
            ended: Cell::new(true),
            line_len: Cell::new(0),
        }
    }

    fn show(&self) {
        if !self.root.is_visible() {
            self.root.set_visible(true);
            let h = self.paned.height();
            if h > 300 {
                self.paned.set_position(h - h / 3);
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.borrow().is_some() && !self.ended.get()
    }

    /// Appends output; complete lines with "file:line" get underlined. Lines
    /// longer than `MAX_LINE` characters are broken (GTK would freeze for
    /// seconds laying out a megabyte-long line).
    pub fn append(&self, text: &str, tag: Option<&str>) {
        let mut col = self.line_len.get();
        let mut broken = String::with_capacity(text.len() + text.len() / MAX_LINE + 1);
        for c in text.chars() {
            if c == '\n' {
                col = 0;
            } else {
                if col >= MAX_LINE {
                    broken.push('\n');
                    col = 0;
                }
                col += 1;
            }
            broken.push(c);
        }
        self.line_len.set(col);
        let text = broken.as_str();
        let buf = self.view.buffer();
        let mut end = buf.end_iter();
        match tag {
            Some(t) => buf.insert_with_tags_by_name(&mut end, text, &[t]),
            None => buf.insert(&mut end, text),
        }
        let last = buf.line_count() - 1;
        let link = buf.tag_table().lookup("link");
        for l in self.checked_line.get()..last {
            let Some(s) = buf.iter_at_line(l) else { continue };
            let mut e = s;
            if !e.ends_line() {
                e.forward_to_line_end();
            }
            if runner::parse_location(&buf.text(&s, &e, false)).is_some() {
                if let Some(t) = &link {
                    buf.apply_tag(t, &s, &e);
                }
            }
        }
        self.checked_line.set(last.max(0));
        // stay at the end while new output comes
        let mark = buf.create_mark(None, &buf.end_iter(), false);
        self.view.scroll_mark_onscreen(&mark);
        buf.delete_mark(&mark);
    }

    fn clear(&self) {
        self.view.buffer().set_text("");
        self.checked_line.set(0);
        self.line_len.set(0);
    }

    /// TERM to the whole process group, KILL after `grace`; waits for the end.
    pub fn stop_blocking(&self, grace: Duration) -> bool {
        self.stopping.set(true);
        match self.running.borrow().as_ref() {
            Some(r) => r.stop(grace),
            None => true,
        }
    }
}

/// Whether "Ausführen" can be used: switched on by the person AND (inside
/// Flatpak) the permission granted by the person.
pub fn enabled(ed: &Editor) -> bool {
    ed.settings.borrow().run_enabled && runner::where_to_run().is_ok()
}

/// Switched on by the person (inside Flatpak the permission may still be missing).
pub fn wanted(ed: &Editor) -> bool {
    ed.settings.borrow().run_enabled
}

/// The values of $(FULL_CURRENT_PATH) & co. for a document.
pub fn variable_values(d: Option<&Document>) -> impl Fn(&str) -> String {
    let (path, word, line, col) = match d {
        Some(d) => {
            let (s, e) = crate::textops::selection_or_word(d);
            let word = if s.line() == e.line() { d.buffer.text(&s, &e, true).to_string() } else { String::new() };
            let c = d.cursor_iter();
            (d.path(), word, (c.line() + 1).to_string(), (c.line_offset() + 1).to_string())
        }
        None => (None, String::new(), String::new(), String::new()),
    };
    move |name: &str| {
        let p = path.as_deref();
        match name {
            "FULL_CURRENT_PATH" => p.map(|p| p.display().to_string()).unwrap_or_default(),
            "CURRENT_DIRECTORY" => p.and_then(|p| p.parent()).map(|d| d.display().to_string()).unwrap_or_default(),
            "FILE_NAME" => p.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            "NAME_PART" => p.and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            "EXT_PART" => p.and_then(|p| p.extension()).map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default(),
            "CURRENT_WORD" => word.clone(),
            "CURRENT_LINE" => line.clone(),
            "CURRENT_COLUMN" => col.clone(),
            _ => String::new(),
        }
    }
}

/// The folder a command runs in: the file's, else the home folder.
fn work_dir(d: Option<&Document>) -> PathBuf {
    d.and_then(|d| d.path()).and_then(|p| p.parent().map(|x| x.to_path_buf())).unwrap_or_else(glib::home_dir)
}

/// Runs a command line of the person (from the dialog, a saved command or its
/// key). Asks first when the document has unsaved changes.
pub fn run(ed: &Rc<Editor>, command: &str, title: &str) {
    if !enabled(ed) {
        enable_hint(ed);
        return;
    }
    let command = command.trim().to_string();
    if command.is_empty() {
        return;
    }
    if ed.run.is_running() {
        ed.toast(crate::i18n::t("Es läuft noch ein Befehl – erst stoppen"));
        return;
    }
    let at = match runner::where_to_run() {
        Ok(a) => a,
        Err(e) => {
            ed.show_error(crate::i18n::t("Ausführen nicht möglich"), &e);
            return;
        }
    };
    let title = title.to_string();
    let d = ed.current();
    if let Some(doc) = d.as_ref().filter(|d| d.is_modified()) {
        let (ed2, doc2) = (ed.clone(), doc.clone());
        ed.choose(
            crate::i18n::t("Erst speichern?"),
            &crate::tr!(
                "„{}“ hat ungespeicherte Änderungen. Der Befehl sieht die Datei so, wie sie gespeichert ist.{}",
                doc.title(),
                if doc.ai_changed.get() { crate::i18n::t("\n\nVon KI geändert – Inhalt vor dem Ausführen prüfen.") } else { "" }
            ),
            &[
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("anyway", crate::i18n::t("_Trotzdem ausführen"), None),
                ("save", crate::i18n::t("_Speichern"), Some(adw::ResponseAppearance::Suggested)),
            ],
            move |r| match r.as_str() {
                "save" => {
                    let (ed3, doc3) = (ed2.clone(), doc2.clone());
                    ed2.save_doc(&doc2, move |ok| {
                        if ok {
                            start(&ed3, Some(&doc3), &command, &title, at);
                        }
                    });
                }
                "anyway" => start(&ed2, Some(&doc2), &command, &title, at),
                _ => {}
            },
        );
        return;
    }
    start(ed, d.as_deref(), &command, &title, at);
}

/// Starts the command and shows its output.
pub fn start(ed: &Rc<Editor>, d: Option<&Document>, command: &str, title: &str, at: Where) {
    let (script, env) = runner::expand(command, variable_values(d));
    let dir = work_dir(d);
    let spec = runner::Spec { script, env, dir: Some(dir.clone()) };
    let panel = &ed.run;
    panel.clear();
    panel.show();
    panel.title.set_label(title);
    panel.title.set_tooltip_text(Some(command));
    panel.status.set_label(crate::i18n::t("läuft …"));
    *panel.dir.borrow_mut() = Some(dir.clone());
    let generation = panel.generation.get() + 1;
    panel.generation.set(generation);
    panel.append(&format!("$ {command}\n"), Some("info"));
    let (tx, rx) = async_channel::unbounded::<Event>();
    let r = runner::start(&spec, at, runner::OUTPUT_LIMIT, move |e| {
        let _ = tx.send_blocking(e);
    });
    match r {
        Ok(r) => {
            panel.ended.set(false);
            *panel.running.borrow_mut() = Some(r);
        }
        Err(e) => {
            panel.append(&crate::tr!("Konnte nicht starten: {e}\n"), Some("err"));
            panel.status.set_label(crate::i18n::t("Fehler"));
            return;
        }
    }
    panel.stop.set_visible(true);
    ed.update_action_states();
    let w = Rc::downgrade(ed);
    glib::spawn_future_local(async move {
        while let Ok(first) = rx.recv().await {
            let Some(ed) = w.upgrade() else { return };
            let p = &ed.run;
            if p.generation.get() != generation {
                return;
            }
            // everything that is there already goes in at once (one append per
            // stream run, at most ~1 MB per turn of the main loop)
            let mut batch = vec![first];
            let mut size = 0usize;
            while size < (256 << 10) {
                match rx.try_recv() {
                    Ok(e) => {
                        if let Event::Out(t) | Event::Err(t) = &e {
                            size += t.len();
                        }
                        batch.push(e);
                    }
                    Err(_) => break,
                }
            }
            let mut pending: Option<(bool, String)> = None;
            let flush = |pending: &mut Option<(bool, String)>| {
                if let Some((err, t)) = pending.take() {
                    p.append(&t, if err { Some("err") } else { None });
                }
            };
            for e in batch {
                let (is_err, t) = match e {
                    Event::Out(t) => (false, t),
                    Event::Err(t) => (true, t),
                    other => {
                        flush(&mut pending);
                        if handle_end(&ed, other) {
                            return;
                        }
                        continue;
                    }
                };
                match &mut pending {
                    Some((pe, pt)) if *pe == is_err => pt.push_str(&t),
                    _ => {
                        flush(&mut pending);
                        pending = Some((is_err, t));
                    }
                }
            }
            flush(&mut pending);
            // let the window draw and react between batches
            glib::timeout_future(Duration::from_millis(8)).await;
        }
    });
}

/// "Truncated" and "Exit" in the output panel; true: the command ended.
fn handle_end(ed: &Rc<Editor>, e: Event) -> bool {
    let p = &ed.run;
    match e {
        Event::Truncated => {
            p.append(
                &crate::tr!("\n[… Ausgabe nach {} MB abgeschnitten – der Befehl läuft weiter …]\n", runner::OUTPUT_LIMIT / 1024 / 1024),
                Some("info"),
            );
            false
        }
        Event::Exit { code, signal } => {
            {
                {
                    let secs = p.running.borrow().as_ref().map(|r| r.started.elapsed().as_secs_f64()).unwrap_or(0.0);
                    let how = exit_text(code, signal, p.stopping.replace(false));
                    let time = format!("{secs:.1} s").replace('.', ",");
                    p.append(&format!("\n— {how}, {time} —\n"), Some("info"));
                    p.status.set_label(&format!("{how} · {time}"));
                    p.stop.set_visible(false);
                    p.ended.set(true);
                    ed.update_action_states();
                }
            }
            true
        }
        _ => false,
    }
}

/// How a command ended, for the panel: after "Stoppen" (or a signal) always
/// "durch Signal beendet" – on the host the exit code of setsid/flatpak-spawn
/// would only be a number.
pub fn exit_text(code: Option<i32>, signal: Option<i32>, stopped: bool) -> String {
    match (stopped, signal, code) {
        (true, _, _) => crate::i18n::t("durch Signal beendet (gestoppt)").to_string(),
        (false, Some(s), _) => crate::tr!("durch Signal beendet ({})", signal_name(s)),
        (false, None, Some(c)) => format!("Exit-Code {c}"),
        _ => crate::i18n::t("beendet").to_string(),
    }
}

fn signal_name(s: i32) -> String {
    match s {
        libc::SIGTERM => "SIGTERM".into(),
        libc::SIGKILL => "SIGKILL".into(),
        libc::SIGINT => "SIGINT".into(),
        libc::SIGSEGV => "SIGSEGV".into(),
        libc::SIGABRT => "SIGABRT".into(),
        libc::SIGPIPE => "SIGPIPE".into(),
        other => format!("Signal {other}"),
    }
}

/// A click on "file:line:column" in the output opens the file there.
pub fn open_location(ed: &Rc<Editor>, line_text: &str) -> bool {
    let Some((path, line, col)) = runner::parse_location(line_text) else { return false };
    let full = runner::resolve(&path, ed.run.dir.borrow().as_deref());
    if !full.exists() {
        ed.toast(&crate::tr!("Datei nicht gefunden: {}", full.display()));
        return false;
    }
    // the same limits as opening: no devices, FIFOs, /proc, /sys, /dev; at most 16 MB
    let real = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
    let special = ["/proc", "/sys", "/dev"].iter().any(|p| real.starts_with(p) || full.starts_with(p));
    let meta = std::fs::metadata(&real);
    let refuse = if special || !meta.as_ref().is_ok_and(|m| m.is_file()) {
        Some(crate::i18n::t("keine normale Datei (Gerät, FIFO, /proc …)").to_string())
    } else if meta.as_ref().is_ok_and(|m| m.len() > crate::path_policy::MAX_OPEN_BYTES) {
        Some(crate::tr!("größer als {} MB", crate::path_policy::MAX_OPEN_BYTES / 1024 / 1024))
    } else {
        None
    };
    if let Some(why) = refuse {
        ed.toast(&crate::tr!("Nicht geöffnet: {} – {why}", full.display()));
        return false;
    }
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(&full), move |r| {
        if let Ok(d) = r {
            let it = d.iter_at(line as i32, col.unwrap_or(1) as i32);
            d.unfold_containing(it.line());
            d.buffer.place_cursor(&it);
            let d2 = d.clone();
            glib::idle_add_local_once(move || d2.scroll_to_cursor());
            ed2.select_doc(&d);
            d.view.grab_focus();
        }
    });
    true
}

/// Clicks in the output panel.
pub fn setup(ed: &Rc<Editor>) {
    let click = gtk::GestureClick::new();
    click.set_button(gdk::BUTTON_PRIMARY);
    let w = Rc::downgrade(ed);
    click.connect_released(move |g, n, x, y| {
        let Some(ed) = w.upgrade() else { return };
        if n != 1 {
            return;
        }
        let view = &ed.run.view;
        let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(it) = view.iter_at_location(bx, by) else { return };
        let buf = view.buffer();
        if !buf.tag_table().lookup("link").is_some_and(|t| it.has_tag(&t)) {
            return;
        }
        let mut s = it;
        s.set_line_offset(0);
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        if open_location(&ed, &buf.text(&s, &e, false)) {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    ed.run.view.add_controller(click);
    // the pointer shows that a line can be clicked
    let motion = gtk::EventControllerMotion::new();
    let w = Rc::downgrade(ed);
    motion.connect_motion(move |_, x, y| {
        let Some(ed) = w.upgrade() else { return };
        let view = &ed.run.view;
        let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let on = view.iter_at_location(bx, by).is_some_and(|it| view.buffer().tag_table().lookup("link").is_some_and(|t| it.has_tag(&t)));
        view.set_cursor_from_name(Some(if on { "pointer" } else { "text" }));
    });
    ed.run.view.add_controller(motion);
}

/// Empties the history of the run dialog (it may hold secrets).
pub fn clear_history(ed: &Editor) {
    let mut s = ed.settings.borrow_mut();
    s.run_history.clear();
    if !ed.screenshot_mode {
        s.save();
    }
}

/// Remembers a command in the dialog's history (newest first, at most 30).
fn remember(ed: &Editor, command: &str) {
    let mut s = ed.settings.borrow_mut();
    s.run_history.retain(|c| c != command);
    s.run_history.insert(0, command.to_string());
    s.run_history.truncate(30);
    if !ed.screenshot_mode {
        s.save();
    }
}

/// "Ausführen …" (F5): a command line with history and the variables.
pub fn run_dialog(ed: &Rc<Editor>) {
    if !enabled(ed) {
        enable_hint(ed);
        return;
    }
    let history = ed.settings.borrow().run_history.clone();
    let entry = adw::EntryRow::builder().title(crate::i18n::t("Befehl")).text(history.first().map(String::as_str).unwrap_or("")).build();
    let group = adw::PreferencesGroup::builder()
        .description(crate::i18n::t("Läuft auf dem System (außerhalb der Sandbox) im Ordner der Datei. Variablen werden als je ein Argument eingesetzt."))
        .build();
    group.add(&entry);
    let vars = adw::PreferencesGroup::builder().title(crate::i18n::t("Variablen")).build();
    let values = variable_values(ed.current().as_deref());
    for v in runner::VARS {
        let shown = values(v);
        let row = adw::ActionRow::builder()
            .title(format!("$({v})"))
            .subtitle(glib::markup_escape_text(if shown.is_empty() { crate::i18n::t("–") } else { &shown }).as_str())
            .activatable(true)
            .build();
        row.add_css_class("property");
        let e = entry.clone();
        row.connect_activated(move |_| {
            let pos = e.position();
            let mut p = pos;
            e.insert_text(&format!("$({v})"), &mut p);
            e.set_position(p);
            e.grab_focus();
        });
        vars.add(&row);
    }
    let hist = adw::PreferencesGroup::builder().title(crate::i18n::t("Verlauf")).build();
    let clear = gtk::Button::builder().label(crate::i18n::t("Verlauf _löschen")).use_underline(true).css_classes(["flat"]).valign(gtk::Align::Center).build();
    hist.set_header_suffix(Some(&clear));
    let (w, h2) = (Rc::downgrade(ed), hist.clone());
    clear.connect_clicked(move |b| {
        if let Some(ed) = w.upgrade() {
            clear_history(&ed);
            h2.set_visible(false);
            b.set_sensitive(false);
            ed.toast(crate::i18n::t("Verlauf gelöscht"));
        }
    });
    for h in history.iter().take(10) {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(h).as_str()).activatable(true).build();
        let (e, h2) = (entry.clone(), h.clone());
        row.connect_activated(move |_| {
            e.set_text(&h2);
            e.grab_focus();
        });
        hist.add(&row);
    }
    let page = adw::PreferencesPage::new();
    page.add(&group);
    if !history.is_empty() {
        page.add(&hist);
    }
    page.add(&vars);
    let go = gtk::Button::builder().label(crate::i18n::t("A_usführen")).use_underline(true).css_classes(["suggested-action"]).build();
    let save = gtk::Button::builder().label(crate::i18n::t("_Speichern …")).use_underline(true).tooltip_text(crate::i18n::t("Als Befehl im Menü Ausführen speichern")).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    let cancel = gtk::Button::builder().label(crate::i18n::t("Abbrechen")).build();
    header.pack_start(&cancel);
    header.pack_end(&go);
    header.pack_end(&save);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Ausführen")).content_width(560).content_height(560).child(&tv).build();
    dialog.set_default_widget(Some(&go));
    let d2 = dialog.clone();
    cancel.connect_clicked(move |_| {
        d2.close();
    });
    let (w, e2, d3) = (Rc::downgrade(ed), entry.clone(), dialog.clone());
    let go_fn = Rc::new(move || {
        let Some(ed) = w.upgrade() else { return };
        let c = e2.text().to_string();
        if c.trim().is_empty() {
            return;
        }
        d3.close();
        remember(&ed, &c);
        run(&ed, &c, &c);
    });
    let g2 = go_fn.clone();
    go.connect_clicked(move |_| g2());
    let g3 = go_fn.clone();
    entry.connect_entry_activated(move |_| g3());
    let (w, e3, d4) = (Rc::downgrade(ed), entry.clone(), dialog.clone());
    save.connect_clicked(move |_| {
        let Some(ed) = w.upgrade() else { return };
        let c = e3.text().to_string();
        d4.close();
        edit_command(&ed, None, SavedCommand { name: String::new(), command: c, accel: String::new() });
    });
    dialog.present(Some(&ed.window));
    entry.grab_focus();
}

/// Keys GTK and the editor use themselves (text editing, clipboard, menus,
/// emoji, caret browsing, tabs, the rectangle, completion, overwrite …).
fn canon(k: &str) -> Option<String> {
    crate::keymap::canon(k)
}

/// The keys a saved command must not take: reserved keys, every key of the
/// profile with the person's own layer, other saved commands and macros
/// (`own` is the command being edited). Built-in commands always win.
pub fn shortcut_conflict(ed: &Editor, accel: &str, own: Option<usize>) -> Option<String> {
    let s = ed.settings.borrow();
    if let Some(why) = crate::keymap::reserved_why(&s, accel) {
        return Some(why);
    }
    let me = own.map(crate::keymap::Owner::Run);
    crate::keymap::holder(&s, accel, me.as_ref()).map(|o| o.describe(&s))
}

/// Checks the keys of the saved commands (at start, after a profile change, after
/// loading settings.json): a key with a conflict is dropped and reported.
pub fn validate_saved_accels(ed: &Editor) -> Vec<String> {
    let cmds = ed.settings.borrow().run_commands.clone();
    let mut kept: Vec<SavedCommand> = Vec::new();
    let mut dropped = Vec::new();
    for c in cmds {
        let mut c = c;
        if !c.accel.is_empty() {
            let bad = if canon(&c.accel).is_none() {
                Some(crate::i18n::t("kein gültiges Tastenkürzel").to_string())
            } else {
                // against everything else and the commands kept so far
                let mut s = ed.settings.borrow().clone();
                s.run_commands = kept.clone();
                crate::keymap::reserved_why(&s, &c.accel).or_else(|| crate::keymap::holder(&s, &c.accel, None).map(|o| o.describe(&s)))
            };
            if let Some(why) = bad {
                dropped.push(crate::tr!("„{}“: {} ({why})", c.name, c.accel));
                c.accel.clear();
            }
        }
        kept.push(c);
    }
    if !dropped.is_empty() {
        eprintln!("kladde: keys of saved commands dropped: {}", dropped.join("; "));
        let mut s = ed.settings.borrow_mut();
        s.run_commands = kept;
        if !ed.screenshot_mode {
            s.save();
        }
        drop(s);
        ed.toast(&crate::tr!("Tastenkürzel entfernt (schon vergeben): {}", dropped.join("; ")));
    }
    dropped
}

/// Checks a typed shortcut: empty is fine; Err with the reason otherwise.
pub fn check_accel(ed: &Editor, accel: &str, own: Option<usize>) -> Result<String, String> {
    let a = accel.trim();
    if a.is_empty() {
        return Ok(String::new());
    }
    let Some((key, mods)) = gtk::accelerator_parse(a) else {
        return Err(crate::tr!("„{a}“ ist kein Tastenkürzel (Beispiel: <Ctrl><Alt>1)"));
    };
    if mods.is_empty() && !key.name().is_some_and(|n| n.len() <= 3 && n.starts_with('F') && n[1..].parse::<u8>().is_ok()) {
        return Err(crate::i18n::t("Ohne Strg/Alt/Super nur Funktionstasten (F1–F12)").into());
    }
    if let Some(who) = shortcut_conflict(ed, a, own) {
        return Err(crate::tr!("{a} ist schon vergeben für {who}"));
    }
    Ok(gtk::accelerator_name(key, mods).to_string())
}

/// Adds or changes a saved command (`index` None: new).
pub fn edit_command(ed: &Rc<Editor>, index: Option<usize>, cmd: SavedCommand) {
    let name = adw::EntryRow::builder().title(crate::i18n::t("Name")).text(cmd.name.as_str()).build();
    let command = adw::EntryRow::builder().title(crate::i18n::t("Befehl")).text(cmd.command.as_str()).build();
    let accel = adw::EntryRow::builder().title(glib::markup_escape_text(crate::i18n::t("Tastenkürzel (z. B. <Ctrl><Alt>1, leer: keins)")).as_str()).text(cmd.accel.as_str()).build();
    let error = gtk::Label::builder().css_classes(["error"]).wrap(true).xalign(0.0).visible(false).build();
    let group = adw::PreferencesGroup::new();
    group.add(&name);
    group.add(&command);
    group.add(&accel);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&group);
    content.append(&error);
    let dialog = adw::AlertDialog::new(Some(if index.is_some() { crate::i18n::t("Befehl ändern") } else { crate::i18n::t("Befehl speichern") }), None);
    dialog.set_extra_child(Some(&content));
    dialog.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("save", crate::i18n::t("_Speichern"))]);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    dialog.set_prefer_wide_layout(true);
    let check = {
        let (w, name, command, accel, error, dialog) = (Rc::downgrade(ed), name.clone(), command.clone(), accel.clone(), error.clone(), dialog.clone());
        move || {
            let Some(ed) = w.upgrade() else { return };
            let problem = if name.text().trim().is_empty() {
                Some(crate::i18n::t("Bitte einen Namen eingeben").to_string())
            } else if command.text().trim().is_empty() {
                Some(crate::i18n::t("Bitte einen Befehl eingeben").to_string())
            } else {
                check_accel(&ed, &accel.text(), index).err()
            };
            error.set_visible(problem.is_some());
            error.set_label(problem.as_deref().unwrap_or(""));
            dialog.set_response_enabled("save", problem.is_none());
        }
    };
    for row in [&name, &command, &accel] {
        let c = check.clone();
        row.connect_changed(move |_| c());
    }
    check();
    let (w, n2, c2, a2) = (Rc::downgrade(ed), name.clone(), command.clone(), accel.clone());
    dialog.connect_response(Some("save"), move |_, _| {
        let Some(ed) = w.upgrade() else { return };
        let Ok(acc) = check_accel(&ed, &a2.text(), index) else { return };
        let c = SavedCommand { name: n2.text().trim().to_string(), command: c2.text().trim().to_string(), accel: acc };
        {
            let mut s = ed.settings.borrow_mut();
            match index {
                Some(i) if i < s.run_commands.len() => s.run_commands[i] = c,
                _ => s.run_commands.push(c),
            }
            if !ed.screenshot_mode {
                s.save();
            }
        }
        crate::shortcuts::apply(&ed);
    });
    dialog.present(Some(&ed.window));
}

/// "Befehle verwalten …": the saved commands, to change, delete or run.
pub fn manage_dialog(ed: &Rc<Editor>) {
    if !enabled(ed) {
        enable_hint(ed);
        return;
    }
    let group = adw::PreferencesGroup::builder().title(crate::i18n::t("Gespeicherte Befehle")).description(crate::i18n::t("Sie erscheinen im Menü Ausführen.")).build();
    let add = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text(crate::i18n::t("Befehl hinzufügen")).css_classes(["flat"]).build();
    group.set_header_suffix(Some(&add));
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Befehle verwalten")).content_width(560).content_height(480).child(&tv).build();
    let cmds = ed.settings.borrow().run_commands.clone();
    if cmds.is_empty() {
        group.add(&adw::ActionRow::builder().title(crate::i18n::t("Noch keine gespeicherten Befehle")).css_classes(["dimmed"]).build());
    }
    for (i, c) in cmds.iter().enumerate() {
        let sub = if c.accel.is_empty() { c.command.clone() } else { format!("{}   ({})", c.command, c.accel) };
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&c.name).as_str()).subtitle(glib::markup_escape_text(&sub).as_str()).build();
        let edit = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text(crate::i18n::t("Ändern")).valign(gtk::Align::Center).css_classes(["flat"]).build();
        let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(crate::i18n::t("Löschen")).valign(gtk::Align::Center).css_classes(["flat"]).build();
        row.add_suffix(&edit);
        row.add_suffix(&del);
        let (w, d, c2) = (Rc::downgrade(ed), dialog.clone(), c.clone());
        edit.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                d.close();
                edit_command(&ed, Some(i), c2.clone());
            }
        });
        let (w, d) = (Rc::downgrade(ed), dialog.clone());
        del.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                {
                    let mut s = ed.settings.borrow_mut();
                    if i < s.run_commands.len() {
                        s.run_commands.remove(i);
                    }
                    if !ed.screenshot_mode {
                        s.save();
                    }
                }
                crate::shortcuts::apply(&ed);
                d.close();
                manage_dialog(&ed);
            }
        });
        group.add(&row);
    }
    let (w, d) = (Rc::downgrade(ed), dialog.clone());
    add.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            d.close();
            edit_command(&ed, None, SavedCommand::default());
        }
    });
    dialog.present(Some(&ed.window));
}

/// While "Ausführen" can't be used: the same explanation as the preferences
/// (without the Flatpak permission: why, the command to grant it, the restart)
/// and a button to the preferences page "Ausführen".
pub fn enable_hint(ed: &Rc<Editor>) {
    let (heading, body) = match runner::where_to_run() {
        Err(why) => (crate::i18n::t("„Ausführen“ braucht ein Recht"), why),
        Ok(_) => (
            crate::i18n::t("„Ausführen“ ist ausgeschaltet"),
            crate::i18n::t("„Ausführen“ startet Programme auf dem System. Es ist ab Werk aus und wird in den Einstellungen eingeschaltet.").to_string(),
        ),
    };
    let w = Rc::downgrade(ed);
    ed.choose(
        heading,
        &body,
        &[("close", crate::i18n::t("_Schließen"), None), ("prefs", crate::i18n::t("_Einstellungen öffnen"), Some(adw::ResponseAppearance::Suggested))],
        move |r| {
            if let (Some(ed), "prefs") = (w.upgrade(), r.as_str()) {
                crate::dialogs::preferences_at(&ed, Some("run"));
            }
        },
    );
}

/// "Im Terminal öffnen": the default terminal in the file's folder (on the host).
pub fn open_terminal(ed: &Rc<Editor>) {
    if !enabled(ed) {
        enable_hint(ed);
        return;
    }
    let at = match runner::where_to_run() {
        Ok(a) => a,
        Err(e) => {
            ed.show_error(crate::i18n::t("Terminal nicht möglich"), &e);
            return;
        }
    };
    let dir = work_dir(ed.current().as_deref());
    match runner::open_terminal(&dir, at) {
        Ok(child) => {
            // only to report "no terminal found"; the terminal itself stays open
            let (tx, rx) = async_channel::bounded::<Option<i32>>(1);
            let mut child = child;
            std::thread::spawn(move || {
                let st = child.wait();
                let _ = tx.send_blocking(st.ok().and_then(|s| s.code()));
            });
            let w = Rc::downgrade(ed);
            glib::spawn_future_local(async move {
                if let (Ok(Some(127)), Some(ed)) = (rx.recv().await, w.upgrade()) {
                    ed.show_error(crate::i18n::t("Kein Terminal gefunden"), crate::i18n::t("Weder xdg-terminal-exec noch Konsole (kgx), Ptyxis oder GNOME Terminal sind installiert."));
                }
            });
        }
        Err(e) => ed.show_error(crate::i18n::t("Terminal konnte nicht starten"), &e.to_string()),
    }
}

/// "Im Browser öffnen": an http(s) address at the cursor in the browser,
/// otherwise the file with its default program (an HTML file: the browser) –
/// through the desktop's portal; needs no "Ausführen".
pub fn open_browser(ed: &Rc<Editor>, d: Option<Rc<Document>>) {
    let Some(d) = d.or_else(|| ed.current()) else { return };
    let url = {
        let (s, e) = match d.buffer.selection_bounds() {
            Some(r) => r,
            None => {
                let c = d.cursor_iter();
                let mut s = c;
                s.set_line_offset(0);
                let mut e = c;
                if !e.ends_line() {
                    e.forward_to_line_end();
                }
                (s, e)
            }
        };
        let line = d.buffer.text(&s, &e, true).to_string();
        let idx = (d.cursor_iter().offset() - s.offset()).max(0) as usize;
        runner::url_at(&line, idx).or_else(|| runner::url_at(&line, 0))
    };
    let window = ed.window.clone();
    if let Some(u) = url {
        gtk::UriLauncher::new(&u).launch(Some(&window), None::<&gio::Cancellable>, |_| {});
        return;
    }
    let Some(file) = d.file.borrow().clone() else {
        ed.toast(crate::i18n::t("Keine Adresse am Cursor und das Dokument ist nicht gespeichert"));
        return;
    };
    if d.is_modified() {
        ed.toast(crate::i18n::t("Hinweis: geöffnet wird die gespeicherte Fassung"));
    }
    gtk::FileLauncher::new(Some(&file)).launch(Some(&window), None::<&gio::Cancellable>, |_| {});
}

/// A row with a command in monospace and a "Kopieren" button.
fn command_row(ed: &Rc<Editor>, what: &str, command: &'static str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(command).subtitle(what).title_selectable(true).build();
    row.add_css_class("monospace");
    let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(crate::i18n::t("Befehl kopieren")).valign(gtk::Align::Center).css_classes(["flat"]).build();
    let w = Rc::downgrade(ed);
    copy.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            crate::cliphist::copy_text(&ed.window, command);
            ed.toast(crate::i18n::t("Befehl kopiert"));
        }
    });
    row.add_suffix(&copy);
    row
}

/// The preferences page "Ausführen": the switch – usable only with the Flatpak
/// permission – and, inside Flatpak, why the permission is not given by default,
/// the commands to grant and to take it back, and whether it is there now.
pub fn preferences_page(ed: &Rc<Editor>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Ausführen")).name("run").icon_name("utilities-terminal-symbolic").build();
    let permission = runner::where_to_run();
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Ausführen"))
        .description(crate::i18n::t(
            crate::i18n::t("Eingeschaltet kann Kladde++ Programme außerhalb seiner Sandbox auf diesem Rechner starten – mit Ihren Rechten. Nur Sie selbst lösen das aus (Menü, Tastenkürzel, Knopf); KI-Assistenten (MCP) und Makros können es nie."),
        ))
        .build();
    let row = adw::SwitchRow::builder()
        .title(crate::i18n::t("Ausführen aktivieren"))
        .subtitle(if permission.is_ok() { crate::i18n::t("Menü Ausführen, F5, gespeicherte Befehle, Im Terminal öffnen") } else { crate::i18n::t("Erst das Recht unten freigeben und Kladde++ neu starten") })
        .active(ed.settings.borrow().run_enabled && permission.is_ok())
        .sensitive(permission.is_ok())
        .build();
    let w = Rc::downgrade(ed);
    row.connect_active_notify(move |r| {
        let Some(ed) = w.upgrade() else { return };
        if runner::where_to_run().is_err() {
            return;
        }
        ed.settings.borrow_mut().run_enabled = r.is_active();
        if !ed.screenshot_mode {
            ed.settings.borrow().save();
        }
        crate::shortcuts::apply(&ed);
        ed.update_action_states();
    });
    group.add(&row);
    page.add(&group);
    page.add(&crate::agentui::preferences_group(ed));
    if runner::in_flatpak() {
        let perm = adw::PreferencesGroup::builder().title(crate::i18n::t("Recht für Programme außerhalb der Sandbox")).description(crate::i18n::t(runner::PERMISSION_WHY)).build();
        let status = adw::ActionRow::builder()
            .title(if permission.is_ok() { crate::i18n::t("Das Recht ist freigegeben") } else { crate::i18n::t("Das Recht ist nicht freigegeben") })
            .subtitle(crate::i18n::t(runner::PERMISSION_RESTART))
            .build();
        status.add_prefix(&gtk::Image::from_icon_name(if permission.is_ok() { "emblem-ok-symbolic" } else { "dialog-information-symbolic" }));
        perm.add(&status);
        perm.add(&command_row(ed, crate::i18n::t("Freigeben (im Terminal ausführen)"), runner::PERMISSION_GRANT));
        perm.add(&command_row(ed, crate::i18n::t("Zurücknehmen"), runner::PERMISSION_REVOKE));
        page.add(&perm);
    }
    page
}

/// Asks before closing while a command runs; true: closing may go on now.
/// `then(true)` after "Stoppen und beenden" (issue #44: the caller goes on – the
/// window closes, or the restart after an update), `then(false)` after "Abbrechen".
pub fn confirm_close(ed: &Rc<Editor>, then: impl FnOnce(bool) + 'static) -> bool {
    if !ed.run.is_running() {
        return true;
    }
    let ed2 = ed.clone();
    let then = std::cell::Cell::new(Some(then));
    ed.choose(
        crate::i18n::t("Ein Befehl läuft noch"),
        crate::i18n::t("Beim Beenden wird er gestoppt (mit allen Programmen, die er gestartet hat)."),
        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("stop", crate::i18n::t("_Stoppen und beenden"), Some(adw::ResponseAppearance::Destructive))],
        move |r| {
            let stop = r == "stop";
            if stop {
                ed2.run.stop_blocking(Duration::from_secs(2));
            }
            if let Some(f) = then.take() {
                f(stop);
            }
        },
    );
    false
}

/// The actions of "Ausführen" (and "Im Browser öffnen").
pub fn install(ed: &Rc<Editor>) {
    let plain = |name: &'static str, f: fn(&Rc<Editor>)| {
        // not through `act`: never a macro step
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, _| {
            if let Some(ed) = w.upgrade() {
                f(&ed);
            }
        });
        ed.actions.add_action(&a);
    };
    plain("run-dialog", run_dialog);
    plain("run-manage", manage_dialog);
    plain("run-enable", enable_hint);
    plain("open-terminal", open_terminal);
    plain("run-stop", |ed| {
        // at once (not in a low-priority idle that output can starve), and the
        // waiting for the end happens in a worker thread
        let stopper = ed.run.running.borrow().as_ref().filter(|r| !r.is_done()).map(|r| r.stopper());
        if let Some(s) = stopper {
            ed.run.stopping.set(true);
            ed.run.status.set_label(crate::i18n::t("wird gestoppt …"));
            std::thread::spawn(move || {
                s.stop(Duration::from_secs(2));
            });
        }
    });
    plain("run-panel", |ed| {
        let r = &ed.run.root;
        r.set_visible(!r.is_visible());
    });
    plain("open-browser", |ed| open_browser(ed, None));
    plain("tab-open-browser", |ed| {
        let page = ed.menu_page.borrow().clone();
        let d = page.and_then(|p| ed.doc_for_page(&p));
        open_browser(ed, d);
    });
    let a = gio::SimpleAction::new("run-saved", Some(glib::VariantTy::INT32));
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, v| {
        let (Some(ed), Some(i)) = (w.upgrade(), v.and_then(|v| v.get::<i32>())) else { return };
        let c = ed.settings.borrow().run_commands.get(i.max(0) as usize).cloned();
        if let Some(c) = c {
            run(&ed, &c.command, &c.name);
        }
    });
    ed.actions.add_action(&a);
    setup(ed);
}

/// Which "Ausführen" actions can be used now.
pub fn update_states(ed: &Editor) {
    let on = enabled(ed);
    for name in ["run-dialog", "run-manage", "open-terminal", "run-saved", "run-panel"] {
        if let Some(a) = ed.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            // switched on without the permission: F5 shows the explanation (enable_hint)
            a.set_enabled(on || (name == "run-dialog" && wanted(ed)));
        }
    }
    if let Some(a) = ed.actions.lookup_action("run-stop").and_downcast::<gio::SimpleAction>() {
        a.set_enabled(ed.run.is_running());
    }
}

/// The shortcuts of the saved commands (window-wide; only while switched on).
pub fn set_accels(ed: &Editor, on: bool) {
    for i in 0..100 {
        ed.app.set_accels_for_action(&format!("win.run-saved({i})"), &[]);
    }
    if !on || !enabled(ed) {
        return;
    }
    for (i, c) in ed.settings.borrow().run_commands.iter().enumerate() {
        if !c.accel.is_empty() && i < 100 {
            ed.app.set_accels_for_action(&format!("win.run-saved({i})"), &[c.accel.as_str()]);
        }
    }
}
