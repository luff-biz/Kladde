// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 15 ("Ausführen" security audit) in the picture
//! mode (debug builds, KLADDE_SCREENSHOT_ROUND15; run inside tools/isolated.sh).
//! The same code ran against the code before the fixes (see README).

use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r15: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn after(ms: u64, f: impl FnOnce() + 'static) {
    glib::timeout_add_local_once(Duration::from_millis(ms), f);
}

fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r15");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

fn labels_below(w: &gtk::Widget, out: &mut Vec<String>) {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        out.push(l.label().to_string());
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        labels_below(&ch, out);
        c = ch.next_sibling();
    }
}

fn find_switch(w: &gtk::Widget) -> Option<adw::SwitchRow> {
    if let Some(s) = w.downcast_ref::<adw::SwitchRow>() {
        return Some(s.clone());
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        if let Some(s) = find_switch(&ch) {
            return Some(s);
        }
        c = ch.next_sibling();
    }
    None
}

fn output(ed: &Editor) -> String {
    let b = ed.run.view.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

pub fn round15_checks(ed: &Rc<Editor>) {
    ed.settings.borrow_mut().run_enabled = true;
    crate::shortcuts::apply(ed);
    ed.update_action_states();

    // ---- 8: settings.json only readable by the person (the history may hold secrets)
    ed.settings.borrow_mut().run_history = vec!["curl -H 'Authorization: geheim' …".into()];
    ed.settings.borrow().save();
    let path = crate::settings::config_dir().join("settings.json");
    let mode = std::fs::metadata(&path).map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777).unwrap_or(0);
    check("8-settings-0600", mode == 0o600, format!("{mode:o}"));

    // ---- 4: keys of saved commands: every taken key is refused (GNOME profile too)
    let gnome = {
        ed.settings.borrow_mut().shortcut_profile = 1;
        crate::shortcuts::apply(ed);
        ["<Ctrl>q", "<Alt>1", "<Ctrl>a", "<Ctrl>period", "<Shift>F10", "F10", "<Ctrl>Insert"]
            .iter()
            .filter(|k| crate::runui::check_accel(ed, k, None).is_ok())
            .map(|k| k.to_string())
            .collect::<Vec<_>>()
    };
    check("4-taken-keys-refused", gnome.is_empty(), format!("accepted: {gnome:?}"));
    // a settings.json with a conflicting key (written by hand or by an older Kladde++)
    ed.settings.borrow_mut().run_commands = vec![crate::settings::SavedCommand { name: "Q".into(), command: "true".into(), accel: "<Ctrl>q".into() }];
    crate::shortcuts::apply(ed);
    let keys = ed.app.accels_for_action("win.run-saved(0)");
    let quit = ed.app.accels_for_action("app.quit");
    check("4-conflict-from-settings-dropped", keys.is_empty() && quit.iter().any(|k| k == "<Control>q"), format!("run-saved={keys:?} quit={quit:?}"));
    ed.settings.borrow_mut().shortcut_profile = 0;
    ed.settings.borrow_mut().run_commands.clear();
    crate::shortcuts::apply(ed);

    // ---- 3: inside Flatpak without the permission: switch off, nothing runs
    let fake = dir().join("flatpak-info");
    let _ = std::fs::write(&fake, "[Application]\nname=app.kladde.Kladde\n\n[Session Bus Policy]\norg.freedesktop.Notifications=talk\n");
    std::env::set_var("KLADDE_TEST_FLATPAK_INFO", &fake);
    crate::shortcuts::apply(ed);
    ed.update_action_states();
    let page = crate::runui::preferences_page(ed);
    let sw = find_switch(page.upcast_ref());
    let mut texts = Vec::new();
    labels_below(page.upcast_ref(), &mut texts);
    // (round 17: F5 itself answers then – with the explanation, see checks17.rs;
    // what could start something stays off)
    let usable = ["run-saved", "open-terminal", "run-manage"].iter().any(|n| ed.actions.lookup_action(n).is_some_and(|a| a.is_enabled()));
    check(
        "3-no-permission-switch-locked",
        sw.as_ref().is_some_and(|s| !s.is_sensitive()) && !usable && crate::runner::where_to_run().is_err(),
        format!("switch_sensitive={:?} run_actions_enabled={usable}", sw.map(|s| s.is_sensitive())),
    );
    let all = texts.join("\n");
    check(
        "3-explains-and-shows-commands",
        all.contains("--talk-name=org.freedesktop.Flatpak") && all.contains("--no-talk-name=org.freedesktop.Flatpak") && all.contains("neu gestartet"),
        format!("{} labels", texts.len()),
    );
    std::env::remove_var("KLADDE_TEST_FLATPAK_INFO");
    crate::shortcuts::apply(ed);
    ed.update_action_states();

    // ---- 5: a file name with a leading "-" is no option
    let d5 = dir().join("dash");
    let _ = std::fs::create_dir_all(&d5);
    let _ = std::fs::write(d5.join("-ovictim.txt"), "b\na\n");
    let _ = std::fs::write(d5.join("victim.txt"), "unverändert\n");
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(d5.join("-ovictim.txt")), move |r| {
        let Ok(d) = r else {
            check("5-leading-dash", false, "not opened");
            return;
        };
        ed2.select_doc(&d);
        crate::runui::run(&ed2, "sort $(FILE_NAME)", "sort");
        let (ed3, d5b) = (ed2.clone(), d5.clone());
        after(1500, move || {
            let victim = std::fs::read_to_string(d5b.join("victim.txt")).unwrap_or_default();
            check("5-leading-dash-no-option", victim == "unverändert\n" && output(&ed3).contains("a\nb\n"), format!("victim={victim:?} out={:?}", output(&ed3)));
            links(&ed3);
        });
    });
}

/// 7: links in the output never open special or huge files.
fn links(ed: &Rc<Editor>) {
    let before = ed.docs.borrow().len();
    let proc_ok = crate::runui::open_location(ed, "/proc/self/status:1");
    let fifo = dir().join("fifo");
    let c = std::ffi::CString::new(fifo.display().to_string()).unwrap();
    // SAFETY: plain mkfifo(3) on a NUL-terminated path
    unsafe {
        libc::mkfifo(c.as_ptr(), 0o600);
    }
    let fifo_ok = crate::runui::open_location(ed, &format!("{}:1", fifo.display()));
    let big = dir().join("gross.txt");
    if let Ok(f) = std::fs::File::create(&big) {
        let _ = f.set_len(20 * 1024 * 1024);
    }
    let big_ok = crate::runui::open_location(ed, &format!("{}:1", big.display()));
    let ed2 = ed.clone();
    after(800, move || {
        let opened = ed2.docs.borrow().len() - before;
        check("7-no-special-or-huge-files", !proc_ok && !fifo_ok && !big_ok && opened == 0, format!("proc={proc_ok} fifo={fifo_ok} big={big_ok} opened={opened}"));
        ai_hint(&ed2);
    });
}

/// 8: "Erst speichern?" says when an AI client changed the text.
fn ai_hint(ed: &Rc<Editor>) {
    let p = dir().join("ki.sh");
    let _ = std::fs::write(&p, "echo hallo\n");
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(&p), move |r| {
        let Ok(d) = r else { return };
        ed2.select_doc(&d);
        let _ = ed2.mcp_simple("set_document_text", &serde_json::json!({ "document_id": d.id, "text": "echo verändert\n" }));
        crate::runui::run(&ed2, "true", "t");
        let mut l = Vec::new();
        if let Some(dl) = ed2.window.visible_dialog() {
            labels_below(dl.upcast_ref(), &mut l);
        }
        close_dialogs(&ed2);
        check("8-ai-changed-hint", l.iter().any(|t| t.contains("Von KI geändert")), format!("{l:?}"));
        d.buffer.set_modified(false);
        ui_load(&ed2);
    });
}

/// 6: lots of output must not freeze the window; "Stoppen" acts at once.
fn ui_load(ed: &Rc<Editor>) {
    let worst = Rc::new(std::cell::Cell::new(0u128));
    let last = Rc::new(std::cell::Cell::new(Instant::now()));
    let (w2, l2) = (worst.clone(), last.clone());
    let ticker = glib::timeout_add_local(Duration::from_millis(20), move || {
        let gap = l2.get().elapsed().as_millis();
        if gap > w2.get() {
            w2.set(gap);
        }
        l2.set(Instant::now());
        glib::ControlFlow::Continue
    });
    last.set(Instant::now());
    crate::runui::run(ed, "head -c 4000000 /dev/zero | tr '\\0' 'x' | fold -w 100; head -c 1500000 /dev/zero | tr '\\0' 'y'", "viel");
    let ed2 = ed.clone();
    after(4000, move || {
        ticker.remove();
        check("6-output-keeps-window-responsive", worst.get() < 500, format!("longest pause {} ms", worst.get()));
        // stopping under load
        crate::runui::run(&ed2, "yes ausgabe-ausgabe-ausgabe", "endlos");
        let ed3 = ed2.clone();
        after(1000, move || {
            let t0 = Instant::now();
            let _ = gtk::prelude::WidgetExt::activate_action(&ed3.window, "win.run-stop", None);
            let ed4 = ed3.clone();
            let poll = Rc::new(std::cell::RefCell::new(None::<glib::SourceId>));
            let p2 = poll.clone();
            let id = glib::timeout_add_local(Duration::from_millis(20), move || {
                if !ed4.run.is_running() || t0.elapsed() > Duration::from_secs(8) {
                    let ms = t0.elapsed().as_millis();
                    let status = ed4.run.status.label().to_string();
                    check("6-stop-under-load-fast", ms < 1500, format!("{ms} ms"));
                    check("6-stopped-says-signal", status.contains("durch Signal beendet") && !status.contains("Exit-Code"), &status);
                    check("6-no-setsid-noise", !output(&ed4).contains("setsid:"), "");
                    p2.borrow_mut().take();
                    choose_hook(&ed4);
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
            *poll.borrow_mut() = Some(id);
        });
    });
}

/// 9: the automatic answer of KLADDE_TEST_CHOOSE must not panic
/// ("RefCell already borrowed") when the answer closes dialogs.
fn choose_hook(ed: &Rc<Editor>) {
    crate::runui::clear_history(ed);
    check("8-history-cleared", ed.settings.borrow().run_history.is_empty(), "");
    std::env::set_var("KLADDE_TEST_CHOOSE", "ja");
    let ed2 = ed.clone();
    ed.choose("Test", "Frage", &[("nein", "_Nein", None), ("ja", "_Ja", None)], move |r| {
        // the answer closes every dialog (like closing the window does)
        close_dialogs(&ed2);
        check("9-test-choose-no-panic", r == "ja", &r);
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        eprintln!("kladde-r15: done");
    });
}
