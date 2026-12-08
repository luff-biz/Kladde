// SPDX-License-Identifier: GPL-3.0-or-later
//! Issue #71 "An Agent übergeben": the header button next to the search, its menu,
//! the question about unsaved changes, the start in a terminal – or, in the
//! Flatpak, the command line in the clipboard – and the preferences group.
//! The logic without GTK is agents.rs.
//!
//! The action is "run-agent": like every "run-" action it is never recorded in a
//! macro, never played and never reachable through MCP (runner::is_run_action).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::agents::{self, Agent};
use crate::document::Document;
use crate::editor::Editor;

/// One entry of the button's menu.
#[derive(Clone)]
pub struct Entry {
    /// the agent's id, or "custom"
    pub id: String,
    pub label: String,
    pub agent: Option<&'static Agent>,
    /// the program found (None in the Flatpak: only its name is known)
    pub program: Option<PathBuf>,
}

struct Ui {
    slot: gtk::Box,
    single: gtk::Button,
    menu: gtk::MenuButton,
}

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// the login shell's PATH: None = not asked yet, Some(None) = no answer
    static LOGIN_PATH: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    static ASKING: Cell<bool> = const { Cell::new(false) };
    /// the entries shown now (for the checks too)
    static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    /// the last command line / prompt put into the clipboard (checks)
    pub static LAST_COPIED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The widgets in the header bar (next to the search button); empty until
/// `install` fills them.
pub fn header_slot() -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let single = gtk::Button::builder().icon_name("document-send-symbolic").build();
    let menu = gtk::MenuButton::builder().icon_name("document-send-symbolic").build();
    slot.append(&single);
    slot.append(&menu);
    slot.set_visible(false);
    UI.with(|u| *u.borrow_mut() = Some(Ui { slot: slot.clone(), single, menu }));
    slot
}

/// The action and the first look for agents.
pub fn install(ed: &Rc<Editor>) {
    let a = gio::SimpleAction::new("run-agent", Some(glib::VariantTy::STRING));
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, v| {
        let (Some(ed), Some(id)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
        hand_over(&ed, &id);
    });
    ed.actions.add_action(&a);
    let w = Rc::downgrade(ed);
    UI.with(|u| {
        if let Some(ui) = u.borrow().as_ref() {
            // the menu is made again each time it opens (agents installed meanwhile)
            ui.menu.set_create_popup_func(move |mb| {
                if let Some(ed) = w.upgrade() {
                    refresh(&ed);
                    ask_login_shell(&ed);
                }
                let _ = mb;
            });
        }
    });
    refresh(ed);
    ask_login_shell(ed);
}

/// Issue #79: in a test run (every build) agents come only from the test's folders
/// (KLADDE_TEST_AGENT_DIRS; none when it is not set) – never /usr/bin/claude & co.
fn test_dirs() -> Option<Vec<PathBuf>> {
    if !crate::runner::is_test_run() {
        return None;
    }
    Some(std::env::var("KLADDE_TEST_AGENT_DIRS").map(|s| s.split(':').filter(|p| !p.is_empty()).map(PathBuf::from).collect()).unwrap_or_default())
}

/// Issue #79: in a test run the program must lie in one of the test's folders
/// (compared after resolving links); Err(why).
fn test_program_ok(program: Option<&std::path::Path>) -> Result<(), String> {
    let Some(dirs) = test_dirs() else { return Ok(()) };
    let Some(p) = program else { return Ok(()) };
    let real = std::fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let inside = dirs.iter().filter_map(|d| std::fs::canonicalize(d).ok()).any(|d| real.parent() == Some(d.as_path()));
    if inside {
        Ok(())
    } else {
        Err(format!("test run: {} is not in KLADDE_TEST_AGENT_DIRS – not started", real.display()))
    }
}

/// The login shell's PATH, once per run in a worker thread (not in the checks
/// of other rounds: their runs never start the person's shell).
fn ask_login_shell(ed: &Rc<Editor>) {
    // (issue #79: a test run never asks the person's shell – only a fake one)
    let test_shell = std::env::var_os("KLADDE_TEST_AGENT_SHELL");
    if crate::runner::in_flatpak() || (crate::runner::is_test_run() && test_shell.is_none()) || (ed.screenshot_mode && test_shell.is_none()) {
        return;
    }
    if LOGIN_PATH.with(|l| l.borrow().is_some()) || ASKING.with(|a| a.replace(true)) {
        return;
    }
    let shell = if crate::runner::is_test_run() { test_shell } else { std::env::var_os("SHELL") }.map(PathBuf::from);
    let w = Rc::downgrade(ed);
    glib::spawn_future_local(async move {
        let path = match shell {
            Some(sh) => gio::spawn_blocking(move || agents::login_shell_path(&sh, Duration::from_secs(3))).await.ok().flatten(),
            None => None,
        };
        LOGIN_PATH.with(|l| *l.borrow_mut() = Some(path));
        ASKING.with(|a| a.set(false));
        if let Some(ed) = w.upgrade() {
            refresh(&ed);
        }
    });
}

/// The entries now: every agent found (in the Flatpak every known one – the
/// host can't be looked at), then the own command when one is set.
pub fn entries(ed: &Editor) -> Vec<Entry> {
    let mut out = Vec::new();
    if crate::runner::in_flatpak() {
        for a in agents::AGENTS {
            out.push(Entry { id: a.id.into(), label: a.name.into(), agent: Some(a), program: None });
        }
    } else {
        let dirs = test_dirs().unwrap_or_else(|| {
            let login = LOGIN_PATH.with(|l| l.borrow().clone().flatten());
            agents::search_dirs(&glib::home_dir(), &std::env::var("PATH").unwrap_or_default(), login.as_deref())
        });
        for (a, p) in agents::find(&dirs) {
            out.push(Entry { id: a.id.into(), label: a.name.into(), agent: Some(a), program: Some(p) });
        }
    }
    let s = ed.settings.borrow();
    if !s.agent_command.trim().is_empty() {
        let label = if s.agent_command_name.trim().is_empty() { crate::i18n::t("Eigener Agent-Befehl").to_string() } else { s.agent_command_name.trim().to_string() };
        out.push(Entry { id: "custom".into(), label, agent: None, program: None });
    }
    out
}

#[allow(dead_code)] // (the checks of round 47)
pub fn current_entries() -> Vec<Entry> {
    ENTRIES.with(|e| e.borrow().clone())
}

/// (the checks of round 47) whether the button is there, a direct one or a
/// menu, and its tooltip
#[allow(dead_code)]
pub fn widget_state() -> (bool, bool, bool, String) {
    UI.with(|u| {
        u.borrow().as_ref().map(|ui| {
            let tip = if ui.single.is_visible() { ui.single.tooltip_text() } else { ui.menu.tooltip_text() };
            (ui.slot.is_visible(), ui.single.is_visible(), ui.menu.is_visible(), tip.map(|t| t.to_string()).unwrap_or_default())
        })
    })
    .unwrap_or_default()
}

/// Shows the button for the entries: none – no button; one – the button hands
/// over at once; several – a menu.
pub fn refresh(ed: &Editor) {
    let list = entries(ed);
    let flatpak = crate::runner::in_flatpak();
    let tip = |label: &str| {
        if flatpak {
            crate::tr!("Befehl für {} kopieren (im Flatpak kann Kladde++ keine Programme außerhalb der Sandbox starten)", label)
        } else {
            crate::tr!("An Agent übergeben: {}", label)
        }
    };
    UI.with(|u| {
        let u = u.borrow();
        let Some(ui) = u.as_ref() else { return };
        ui.slot.set_visible(!list.is_empty());
        ui.single.set_visible(list.len() == 1);
        ui.menu.set_visible(list.len() > 1);
        if let [one] = list.as_slice() {
            ui.single.set_action_target_value(Some(&one.id.to_variant()));
            ui.single.set_action_name(Some("win.run-agent"));
            ui.single.set_tooltip_text(Some(&tip(&one.label)));
        } else if list.len() > 1 {
            let model = gio::Menu::new();
            for e in &list {
                let item = gio::MenuItem::new(Some(&e.label), None);
                item.set_action_and_target_value(Some("win.run-agent"), Some(&e.id.to_variant()));
                model.append_item(&item);
            }
            ui.menu.set_menu_model(Some(&model));
            ui.menu.set_tooltip_text(Some(&if flatpak {
                crate::i18n::t("Befehl für einen Agenten kopieren (im Flatpak kann Kladde++ keine Programme außerhalb der Sandbox starten)").to_string()
            } else {
                crate::i18n::t("An Agent übergeben").to_string()
            }));
        }
    });
    ENTRIES.with(|e| *e.borrow_mut() = list);
}

/// Hands the current document to the entry `id`: saved first, then started.
pub fn hand_over(ed: &Rc<Editor>, id: &str) {
    let Some(d) = ed.current() else { return };
    let Some(entry) = entries(ed).into_iter().find(|e| e.id == id) else {
        ed.toast(crate::i18n::t("Dieser Agent ist nicht mehr da"));
        refresh(ed);
        return;
    };
    if let Some(b) = d.edit_block() {
        if b == crate::document::EditBlock::Replacing || b == crate::document::EditBlock::Loading {
            ed.toast(b.de());
            return;
        }
    }
    let ed2 = ed.clone();
    let d2 = d.clone();
    let go = move |ok: bool| {
        if ok {
            start(&ed2, &d2, entry);
        }
    };
    if d.file.borrow().is_none() {
        // a new document: "Speichern unter" first
        ed.save_doc_as(&d, go);
    } else if d.is_modified() {
        if ed.settings.borrow().agent_always_save {
            ed.save_doc(&d, go);
        } else {
            ask_save(ed, &d, go);
        }
    } else {
        go(true);
    }
}

/// "Änderungen vor der Übergabe speichern?" – „Speichern und übergeben“ (the
/// default), „Abbrechen“, and „Nicht mehr fragen, immer speichern“.
fn ask_save(ed: &Rc<Editor>, d: &Rc<Document>, then: impl FnOnce(bool) + 'static) {
    let dlg = adw::AlertDialog::new(
        Some(crate::i18n::t("Änderungen vor der Übergabe speichern?")),
        Some(&crate::tr!("Der Agent liest „{}“ von der Festplatte – ungespeicherte Änderungen sähe er nicht.", d.title())),
    );
    dlg.add_response("cancel", crate::i18n::t("_Abbrechen"));
    dlg.add_response("save", crate::i18n::t("_Speichern und übergeben"));
    dlg.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("save"));
    dlg.set_close_response("cancel");
    let always = gtk::CheckButton::with_label(crate::i18n::t("Nicht mehr fragen, immer speichern"));
    dlg.set_extra_child(Some(&always));
    crate::fileio::log_dialog(crate::i18n::t("Änderungen vor der Übergabe speichern?"), "");
    let then = RefCell::new(Some(then));
    let (w, dw) = (Rc::downgrade(ed), Rc::downgrade(d));
    dlg.connect_response(None, move |_, r| {
        let Some(f) = then.borrow_mut().take() else { return };
        let (Some(ed), Some(d)) = (w.upgrade(), dw.upgrade()) else { return };
        if r != "save" {
            f(false);
            return;
        }
        if always.is_active() {
            ed.settings.borrow_mut().agent_always_save = true;
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
        }
        ed.save_doc(&d, f);
    });
    dlg.present(Some(&ed.window));
}

/// The values of the placeholders for the own command.
fn values(d: &Document, project: PathBuf) -> impl Fn(&str) -> String {
    let base = crate::runui::variable_values(Some(d));
    move |name: &str| if name == "PROJECT_DIRECTORY" { project.display().to_string() } else { base(name) }
}

fn start(ed: &Rc<Editor>, d: &Rc<Document>, entry: Entry) {
    let Some(file) = d.path() else {
        ed.toast(crate::i18n::t("Nur Dateien mit einem Pfad auf diesem Rechner (auch eingehängte Netzlaufwerke) lassen sich übergeben"));
        return;
    };
    let (w, dw) = (Rc::downgrade(ed), Rc::downgrade(d));
    glib::spawn_future_local(async move {
        // (a network folder may answer slowly: looked for in a worker thread)
        // issue #75: in the Flatpak a file from the document portal has a path
        // only the sandbox knows (/run/user/UID/doc/<id>/…) – the agent on the
        // host needs where it really is
        let flatpak = crate::runner::in_flatpak();
        let home = glib::home_dir();
        let f2 = file.clone();
        let found = crate::fileio::blocking(Duration::from_secs(5), move || {
            let host = if flatpak { crate::path_policy::portal_host_file(&f2).unwrap_or(f2) } else { f2 };
            let dir = agents::project_dir(&host, &home);
            (host, dir)
        })
        .await;
        let (file, dir) = found.unwrap_or_else(|| (file.clone(), file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("/"))));
        let (Some(ed), Some(d)) = (w.upgrade(), dw.upgrade()) else { return };
        let mcp = {
            let s = ed.settings.borrow();
            s.mcp_enabled.then(|| {
                let (cmd, args) = crate::mcp::mcp_command();
                agents::Mcp::new(&cmd, &args, crate::mcp::Access::from_mode(s.mcp_mode) != crate::mcp::Access::Read)
            })
        };
        // issue #81: folder and program go as bytes; a name the first message (or a
        // placeholder) would have to show as text must be UTF-8 – else no hand-over
        let not_text = |p: &std::path::Path| {
            ed.toast(&crate::tr!("„{}“ lässt sich nicht als Text an den Agenten übergeben: der Name ist kein gültiges UTF-8.", p.display()));
        };
        let rel_path = agents::relative(&file, &dir);
        let Some(rel) = rel_path.to_str().map(str::to_string) else {
            not_text(&rel_path);
            return;
        };
        if entry.agent.is_none() && (file.to_str().is_none() || dir.to_str().is_none()) {
            not_text(if file.to_str().is_none() { &file } else { &dir });
            return;
        }
        let (argv, prompt_for_clipboard) = match entry.agent {
            Some(a) => {
                let program = entry.program.as_ref().map(|p| p.as_os_str().to_os_string()).unwrap_or_else(|| a.programs[0].into());
                let prompt = agents::prompt(&rel, a.style, mcp.as_ref());
                let session = mcp.as_ref().filter(|_| agents::session_mcp(a.style));
                let v = agents::argv(a.style, &program, &dir, &prompt, session);
                (v, (a.style == agents::Style::Plain).then_some(prompt))
            }
            None => {
                let cmd = ed.settings.borrow().agent_command.clone();
                (agents::custom_argv(&cmd, values(&d, dir.clone())), None)
            }
        };
        if crate::runner::in_flatpak() {
            let Some(line) = agents::command_line(&dir, &argv) else {
                not_text(&dir);
                return;
            };
            copy(&ed, &line);
            if let Some(message) = prompt_for_clipboard {
                // issue #76: an agent without a prompt argument – the command is in
                // the clipboard, the first message one click later
                message_dialog(&ed, &entry.label, &line, message);
                return;
            }
            ed.toast(&crate::tr!(
                "Befehl für {} kopiert – im Terminal einfügen. Im Flatpak kann Kladde++ keine Programme außerhalb der Sandbox starten; RPM (COPR), Arch-Paket und AppImage starten den Agenten direkt.",
                entry.label
            ));
            return;
        }
        // safety net of the checks: an isolated test run never starts a terminal
        // (nor a real agent) unless the check gave its own fake terminal folder
        // (issue #72: in every build; the script checks the terminal it found too)
        if let Some(why) = crate::runner::test_launch_refused() {
            eprintln!("kladde-agent: {why}");
            return;
        }
        if crate::runner::is_test_run() && std::env::var_os("KLADDE_TEST_AGENT_PATH").is_none() {
            eprintln!("kladde-agent: check run without KLADDE_TEST_AGENT_PATH – nothing started");
            return;
        }
        if let Err(why) = test_program_ok(entry.program.as_deref()) {
            eprintln!("kladde-agent: {why}");
            return;
        }
        let v = agents::terminal_argv(&dir, &argv, crate::i18n::t("Der Agent wurde beendet – Eingabetaste schließt das Fenster."));
        let mut c = std::process::Command::new(&v[0]);
        // (issue #78: stderr holds only the script's own report – the terminals'
        // own stderr goes to /dev/null inside it)
        c.args(&v[1..]).current_dir(&dir).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        // issue #74: the agent runs with the PATH it was found with (the login
        // shell's: an npm agent under nvm needs its `node`), then the session's
        let login = LOGIN_PATH.with(|l| l.borrow().clone().flatten());
        let session = if crate::runner::is_test_run() {
            // (issue #79: the guard of the script sees every test run; a check gives
            // its own PATH of fakes)
            c.env("KLADDE_TEST_NO_LAUNCH", "1");
            std::env::var("KLADDE_TEST_AGENT_PATH").unwrap_or_default()
        } else {
            std::env::var("PATH").unwrap_or_default()
        };
        c.env("PATH", agents::merge_paths(login.as_deref(), &session));
        {
            use std::os::unix::process::CommandExt;
            // its own group: "Stoppen" of a command never reaches it
            c.process_group(0);
        }
        match c.spawn() {
            Ok(mut child) => {
                if let Some(p) = prompt_for_clipboard {
                    copy(&ed, &p);
                    ed.toast(&crate::tr!("{} startet im Terminal – die erste Nachricht ist in der Zwischenablage", entry.label));
                } else {
                    ed.toast(&crate::tr!("{} startet im Terminal", entry.label));
                }
                let w = Rc::downgrade(&ed);
                let stderr = child.stderr.take();
                glib::spawn_future_local(async move {
                    let (code, report) = gio::spawn_blocking(move || {
                        use std::io::Read;
                        let mut s = String::new();
                        if let Some(e) = stderr {
                            let _ = e.take(64 * 1024).read_to_string(&mut s);
                        }
                        (child.wait().ok().and_then(|s| s.code()), s)
                    })
                    .await
                    .unwrap_or((None, String::new()));
                    let Some(ed) = w.upgrade() else { return };
                    match code {
                        Some(127) => ed.show_error(
                            crate::i18n::t("Kein Terminal gefunden"),
                            crate::i18n::t("Gesucht: xdg-terminal-exec, Ptyxis, GNOME Console (kgx), GNOME Terminal, Konsole, xterm."),
                        ),
                        // issue #78: every terminal found failed
                        Some(125) => {
                            let names = report.lines().find_map(|l| l.strip_prefix("kladde-terminal-failed:")).unwrap_or("").trim().to_string();
                            ed.show_error(crate::i18n::t("Terminal konnte nicht starten"), &crate::tr!("Jedes gefundene Terminal ist gescheitert (Status): {}", names));
                        }
                        Some(0) | None => {}
                        Some(other) => eprintln!("kladde-agent: terminal script ended with {other}: {}", report.trim()),
                    }
                });
            }
            Err(e) => ed.show_error(crate::i18n::t("Agent nicht gestartet"), &e.to_string()),
        }
    });
}

/// Issue #76 (Flatpak, an agent that takes no first message as an argument): the
/// command is in the clipboard already; this dialog shows it and copies the first
/// message when the person is ready for it.
fn message_dialog(ed: &Rc<Editor>, label: &str, line: &str, message: String) {
    let dlg = adw::AlertDialog::new(
        Some(crate::i18n::t("Befehl kopiert")),
        Some(&crate::tr!(
            "Den Befehl für {} im Terminal einfügen und ausführen, dann hier die erste Nachricht kopieren und im Agenten einfügen. (Im Flatpak kann Kladde++ keine Programme außerhalb der Sandbox starten; RPM (COPR), Arch-Paket und AppImage starten den Agenten direkt.)\n\n{}",
            label,
            line
        )),
    );
    dlg.set_body_use_markup(false);
    dlg.add_response("close", crate::i18n::t("_Schließen"));
    dlg.add_response("message", crate::i18n::t("_Nachricht kopieren"));
    dlg.set_response_appearance("message", adw::ResponseAppearance::Suggested);
    dlg.set_default_response(Some("message"));
    dlg.set_close_response("close");
    crate::fileio::log_dialog(crate::i18n::t("Befehl kopiert"), line);
    let w = Rc::downgrade(ed);
    dlg.connect_response(None, move |_, r| {
        if let (Some(ed), "message") = (w.upgrade(), r) {
            copy(&ed, &message);
            ed.toast(crate::i18n::t("Erste Nachricht kopiert – im Agenten einfügen"));
        }
    });
    dlg.present(Some(&ed.window));
}

fn copy(ed: &Editor, text: &str) {
    crate::cliphist::copy_text(&ed.window, text);
    LAST_COPIED.with(|l| *l.borrow_mut() = text.to_string());
}

/// The group on the preferences page "Ausführen".
pub fn preferences_group(ed: &Rc<Editor>) -> adw::PreferencesGroup {
    let found: Vec<String> = entries(ed).into_iter().filter(|e| e.agent.is_some()).map(|e| e.label).collect();
    let flatpak = crate::runner::in_flatpak();
    let mut desc = crate::i18n::t("Der Knopf neben der Suche übergibt die aktuelle Datei an einen Coding-Agenten auf diesem Rechner: im Terminal, im Projektordner der Datei (Git-Wurzel, sonst ihr Ordner), mit einer kurzen ersten Nachricht. Ist der MCP-Server von Kladde++ eingeschaltet, kann der Agent das offene Dokument direkt bearbeiten – Claude Code, Codex und Qwen Code bekommen ihn für diese Sitzung, den anderen nennt die erste Nachricht den Befehl.").to_string();
    if flatpak {
        desc.push_str("\n\n");
        desc.push_str(crate::i18n::t("Im Flatpak kann Kladde++ keine Programme außerhalb der Sandbox sehen oder starten: Der Knopf kopiert dann die fertige Befehlszeile in die Zwischenablage. Das RPM (COPR), das Arch-Paket und das AppImage starten den Agenten direkt."));
    } else if found.is_empty() {
        desc.push_str("\n\n");
        desc.push_str(crate::i18n::t("Gefunden: keiner."));
    } else {
        desc.push_str("\n\n");
        desc.push_str(&crate::tr!("Gefunden: {}", found.join(", ")));
    }
    let group = adw::PreferencesGroup::builder().title(crate::i18n::t("An Agent übergeben")).description(desc).build();
    let name = adw::EntryRow::builder().title(crate::i18n::t("Name des eigenen Agenten")).text(ed.settings.borrow().agent_command_name.as_str()).build();
    let cmd = adw::EntryRow::builder().title(crate::i18n::t("Eigener Agent-Befehl")).text(ed.settings.borrow().agent_command.as_str()).build();
    let hint = adw::ActionRow::builder()
        .subtitle(crate::i18n::t("Platzhalter wie bei „Ausführen“: $(FULL_CURRENT_PATH), $(CURRENT_DIRECTORY), $(PROJECT_DIRECTORY), $(FILE_NAME), $(NAME_PART), $(CURRENT_LINE) … – jeder wird ein Argument, nie Shell-Code."))
        .build();
    let always = adw::SwitchRow::builder().title(crate::i18n::t("Vor der Übergabe immer speichern")).active(ed.settings.borrow().agent_always_save).build();
    let w = Rc::downgrade(ed);
    let store = move |f: &dyn Fn(&mut crate::settings::Settings)| {
        if let Some(ed) = w.upgrade() {
            f(&mut ed.settings.borrow_mut());
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            refresh(&ed);
        }
    };
    let s1 = store.clone();
    name.connect_changed(move |e| {
        let t = e.text().to_string();
        s1(&move |s| s.agent_command_name = t.clone());
    });
    let s2 = store.clone();
    cmd.connect_changed(move |e| {
        let t = e.text().to_string();
        s2(&move |s| s.agent_command = t.clone());
    });
    always.connect_active_notify(move |r| {
        let on = r.is_active();
        store(&move |s| s.agent_always_save = on);
    });
    group.add(&name);
    group.add(&cmd);
    group.add(&hint);
    group.add(&always);
    group
}

// ---------------------------------------------------------------- the picture

/// The project file of the picture (issue #85): a small command line tool.
const DEMO_MAIN: &str = r#"//! weather-cli – today's forecast for a city, from a local cache or the network.

use std::collections::HashMap;
use std::time::Duration;

mod cache;
mod forecast;

use forecast::{Forecast, Units};

/// How long a cached forecast stays valid.
const MAX_AGE: Duration = Duration::from_secs(30 * 60);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let city = args.first().map(String::as_str).unwrap_or("Berlin");
    let units = if args.iter().any(|a| a == "--imperial") { Units::Imperial } else { Units::Metric };

    let mut cache = cache::open().unwrap_or_default();
    let forecast = match cache.get(city, MAX_AGE) {
        Some(f) => f,
        None => {
            let f = forecast::fetch(city, units).expect("no forecast");
            cache.put(city, &f);
            f
        }
    };
    print_table(city, &forecast);
}

fn print_table(city: &str, f: &Forecast) {
    let mut by_hour: HashMap<u8, f32> = HashMap::new();
    for (hour, temp) in &f.hours {
        by_hour.insert(*hour, *temp);
    }
    println!("{city}: {} – {:.0}°", f.summary, f.now);
    for hour in (6..=22).step_by(4) {
        if let Some(t) = by_hour.get(&hour) {
            println!("  {hour:>2}:00  {t:>5.1}°");
        }
    }
}
"#;

/// Issue #85 (debug builds, `KLADDE_SCREENSHOT_AGENTS`, only inside
/// tools/isolated.sh): the scene of the picture – the classic menu bar (this run
/// only: settings are never saved in the picture mode), a project with a Git
/// folder in the run's own home (the title shows "~/Projects/…"), agents as small
/// scripts in the run's folder that do nothing (they are never started), the own
/// command, and the agent menu opened once the file is shown.
pub fn screenshot_scene(ed: &Rc<Editor>) {
    let Some(base) = std::env::var_os("KLADDE_ISOLATED").map(PathBuf::from) else {
        eprintln!("kladde: the agent picture is made only inside tools/isolated.sh");
        return;
    };
    let agents = base.join("agents");
    let _ = std::fs::create_dir_all(&agents);
    for name in ["claude", "codex", "opencode", "qwen", "codewhale"] {
        let p = agents.join(name);
        let _ = std::fs::write(&p, "#!/bin/sh\nexit 0\n");
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
    }
    std::env::set_var("KLADDE_TEST_AGENT_DIRS", &agents);
    let project = glib::home_dir().join("Projects").join("weather-cli");
    let _ = std::fs::create_dir_all(project.join(".git"));
    let _ = std::fs::create_dir_all(project.join("src"));
    let _ = std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"weather-cli\"\nversion = \"0.2.0\"\nedition = \"2021\"\n");
    let main_rs = project.join("src").join("main.rs");
    let _ = std::fs::write(&main_rs, DEMO_MAIN);
    {
        let mut s = ed.settings.borrow_mut();
        s.classic_menubar = true;
        s.agent_command = "aider --file $(FULL_CURRENT_PATH)".into();
        s.agent_command_name = String::new();
    }
    crate::menubar::refresh(ed);
    crate::hold_screenshot(true);
    let w = Rc::downgrade(ed);
    ed.open_file(gio::File::for_path(&main_rs), move |r| {
        let (Some(ed), Ok(d)) = (w.upgrade(), r) else { return };
        ed.select_doc(&d);
        let it = d.iter_at(21, 9);
        d.buffer.place_cursor(&it);
        refresh(&ed);
        let w2 = Rc::downgrade(&ed);
        glib::timeout_add_local_once(Duration::from_millis(600), move || {
            let Some(_ed) = w2.upgrade() else { return };
            UI.with(|u| {
                if let Some(ui) = u.borrow().as_ref() {
                    ui.menu.popup();
                }
            });
            glib::timeout_add_local_once(Duration::from_millis(800), || crate::hold_screenshot(false));
        });
    });
}

/// (the picture, issue #85) the open agent menu – drawn into the picture at its
/// place, as the window's picture alone has no popovers.
pub fn screenshot_popover() -> Option<gtk::Popover> {
    UI.with(|u| u.borrow().as_ref().and_then(|ui| ui.menu.popover()).filter(|p| p.is_visible()))
}
