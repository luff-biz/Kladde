// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 13 "Ausführen" (debug builds,
//! KLADDE_SCREENSHOT_RUN13): print "kladde-r13: <name> PASS|FAIL …".
//! Nothing here opens a terminal or a browser on the person's desktop.

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r13: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn menu_actions(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(a) = m.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()) {
            out.push(a);
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                menu_actions(&sub, out);
            }
        }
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

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

fn palette_labels(ed: &Rc<Editor>) -> Vec<String> {
    crate::shortcuts::command_palette(ed);
    let mut l = Vec::new();
    if let Some(d) = ed.window.visible_dialog() {
        labels_below(d.upcast_ref(), &mut l);
    }
    close_dialogs(ed);
    l
}

fn host_alive(pattern: &str) -> bool {
    std::process::Command::new("pgrep")
        .args(["-f", &format!("^{}", pattern.replace('.', "\\."))])
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false)
}

fn output(ed: &Editor) -> String {
    let b = ed.run.view.buffer();
    b.text(&b.start_iter(), &b.end_iter(), false).to_string()
}

fn after(ms: u64, f: impl FnOnce() + 'static) {
    glib::timeout_add_local_once(Duration::from_millis(ms), f);
}

pub fn round13_checks(ed: &Rc<Editor>) {
    // ---- safety: OFF by default -----------------------------------------------------
    let off = !ed.settings.borrow().run_enabled;
    crate::shortcuts::apply(ed);
    let mut m = Vec::new();
    menu_actions(crate::menus::run_menu().upcast_ref(), &mut m);
    check("0-off-by-default-menu", off && m == vec!["win.run-enable".to_string()], format!("{m:?}"));
    let pal = palette_labels(ed);
    check("0-off-no-palette-entries", !pal.iter().any(|l| l == "Ausführen …" || l == "Im Terminal öffnen" || l == "Ausführen aktivieren …"), "");
    let f5 = ed.app.accels_for_action("win.run-dialog");
    let enabled = ed.actions.lookup_action("run-dialog").is_some_and(|a| a.is_enabled());
    check("0-off-no-key-no-action", f5.is_empty() && !enabled, format!("F5={f5:?} enabled={enabled}"));
    let browser = ed.actions.lookup_action("open-browser").is_some_and(|a| a.is_enabled());
    check("5-browser-without-run", browser, "");
    // MCP can't start anything or switch it on
    for cmd in ["run-dialog", "run-saved", "open-terminal", "run-enable", "run-manage"] {
        let r = ed.mcp_simple("run_command", &serde_json::json!({ "command": cmd }));
        check(&format!("0-mcp-refuses-{cmd}"), r.is_err() && ed.window.visible_dialog().is_none(), format!("{r:?}"));
    }
    close_dialogs(ed);
    check("0-mcp-did-not-switch-on", !ed.settings.borrow().run_enabled, "");

    // ---- switched on ------------------------------------------------------------------
    ed.settings.borrow_mut().run_enabled = true;
    crate::shortcuts::apply(ed);
    ed.update_action_states();
    let mut m = Vec::new();
    menu_actions(crate::menus::run_menu().upcast_ref(), &mut m);
    let f5 = ed.app.accels_for_action("win.run-dialog");
    check("1-on-menu-and-f5", m.contains(&"win.run-dialog".to_string()) && m.contains(&"win.open-terminal".to_string()) && f5.iter().any(|k| k == "F5"), format!("{m:?} {f5:?}"));
    let pal = palette_labels(ed);
    check("1-on-palette", pal.iter().any(|l| l == "Ausführen …"), "");

    // macros: never recorded, never played
    ed.recorder.borrow_mut().start();
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.run-panel", None);
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.run-panel", None);
    ed.recorder.borrow_mut().stop();
    let recorded = ed.recorder.borrow().steps().len();
    ed.recorder.borrow_mut().set_steps(vec![crate::macro_rec::Step::action("run-dialog")]);
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.macro-play", None);
    let opened = ed.window.visible_dialog().is_some();
    close_dialogs(ed);
    check("0-macros-never-run", recorded == 0 && !opened, format!("recorded={recorded} dialog_opened_by_macro={opened}"));

    // saved commands: key conflicts
    let save_key = crate::runui::check_accel(ed, "<Ctrl>s", None);
    let free = crate::runui::check_accel(ed, "<Ctrl><Alt>1", None);
    let plain = crate::runui::check_accel(ed, "a", None);
    let f5 = crate::runui::check_accel(ed, "F5", None);
    check("2-key-conflicts", save_key.is_err() && free.is_ok() && plain.is_err() && f5.is_err(), format!("{save_key:?} {free:?} {plain:?} {f5:?}"));

    // a file whose name would run commands if it went into the shell unquoted
    let dir = std::env::temp_dir().join(format!("kladde-r13-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let name = ["a b;r", "m -", "rf x$(id).txt"].concat();
    let file = dir.join(&name);
    let _ = std::fs::write(&file, "eins\nzwei\ndrei\n");
    let _ = std::fs::write(dir.join("canary"), "x");
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(&file), move |r| {
        let Ok(d) = r else {
            check("1-variables", false, "file not opened");
            return;
        };
        ed2.select_doc(&d);
        d.buffer.place_cursor(&d.iter_at(2, 3));
        {
            let mut s = ed2.settings.borrow_mut();
            s.run_commands = vec![crate::settings::SavedCommand {
                name: "Zeigen".into(),
                command: "printf '[%s]\\n' $(FILE_NAME) \"$(FULL_CURRENT_PATH)\" $(CURRENT_LINE):$(CURRENT_COLUMN) $(NAME_PART) $(EXT_PART); ls | wc -l; echo \"$(FILE_NAME):2:3: hier\"; exit 7".into(),
                accel: "<Ctrl><Alt>1".into(),
            }];
        }
        crate::shortcuts::apply(&ed2);
        let key = ed2.app.accels_for_action("win.run-saved(0)");
        check("2-saved-key", key.iter().any(|k| k == "<Control><Alt>1"), format!("{key:?}"));
        // started by the saved command's action (as its key or menu entry does)
        let _ = gtk::prelude::WidgetExt::activate_action(&ed2.window, "win.run-saved", Some(&0i32.to_variant()));
        let (ed3, d3, dir3, name3, file3) = (ed2.clone(), d.clone(), dir.clone(), name.clone(), file.clone());
        after(1500, move || {
            let out = output(&ed3);
            let want = format!(
                "[{name3}]\n[{}]\n[2:3]\n[{}]\n[.txt]\n2\n",
                file3.display(),
                name3.trim_end_matches(".txt")
            );
            check("1-variables-one-argument-each", out.contains(&want) && dir3.join("canary").exists(), format!("{out:?}"));
            let status = ed3.run.status.label().to_string();
            check("3-exit-code-and-time", status.contains("Exit-Code 7") && status.contains(" s"), status);
            // the "file:line:col" line is a link that opens the file there
            let line = format!("{name3}:2:3: hier");
            d3.buffer.place_cursor(&d3.buffer.start_iter());
            let ok = crate::runui::open_location(&ed3, &line);
            let (ed4, d4) = (ed3.clone(), d3.clone());
            after(300, move || {
                let c = d4.cursor_iter();
                check("3-click-location", ok && (c.line(), c.line_offset()) == (1, 2), format!("ok={ok} at {}:{}", c.line() + 1, c.line_offset() + 1));
                unsaved_and_stop(&ed4, &d4);
            });
        });
    });
}

/// "erst speichern?" and stopping a whole process group.
fn unsaved_and_stop(ed: &Rc<Editor>, d: &Rc<crate::document::Document>) {
    d.buffer.insert(&mut d.buffer.end_iter(), "neu\n");
    crate::runui::run(ed, "echo sollte-nicht-laufen", "test");
    let mut labels = Vec::new();
    if let Some(dl) = ed.window.visible_dialog() {
        labels_below(dl.upcast_ref(), &mut labels);
    }
    let started = ed.run.is_running() || output(ed).contains("sollte-nicht-laufen");
    check("2-unsaved-asks-first", labels.iter().any(|l| l == "Erst speichern?") && !started, format!("{labels:?}"));
    close_dialogs(ed);
    d.buffer.set_modified(false);
    // stop: the command and everything it started
    crate::runui::run(ed, &format!("{} & {}; wait", crate::runner::test_sleep(951), crate::runner::test_sleep(952)), "schlafen");
    let ed2 = ed.clone();
    after(800, move || {
        let before = host_alive(&crate::runner::test_sleep(951)) && host_alive(&crate::runner::test_sleep(952));
        let _ = gtk::prelude::WidgetExt::activate_action(&ed2.window, "win.run-stop", None);
        let ed3 = ed2.clone();
        after(1500, move || {
            let left = host_alive(&crate::runner::test_sleep(951)) || host_alive(&crate::runner::test_sleep(952));
            let status = ed3.run.status.label().to_string();
            check("3-stop-whole-group", before && !left && status.contains("Signal"), format!("before={before} left={left} {status}"));
            // output limit notice (5 MB): more than the limit is cut with one notice
            crate::runui::run(&ed3, "head -c 6000000 /dev/zero | tr '\\0' a; echo; echo fertig", "viel");
            let ed4 = ed3.clone();
            after(4000, move || {
                let out = output(&ed4);
                let n = out.matches("abgeschnitten").count();
                check("3-output-limit", n == 1 && out.len() < 5_300_000 && ed4.run.status.label().contains("Exit-Code 0"), format!("{} bytes, {n} notices", out.len()));
                // closing while a command runs: asks, and the stop leaves nothing behind
                crate::runui::run(&ed4, &crate::runner::test_sleep(953), "lang");
                let ed5 = ed4.clone();
                after(500, move || {
                    let may_close = crate::runui::confirm_close(&ed5, |_| {});
                    let mut labels = Vec::new();
                    if let Some(dl) = ed5.window.visible_dialog() {
                        labels_below(dl.upcast_ref(), &mut labels);
                    }
                    close_dialogs(&ed5);
                    ed5.run.stop_blocking(Duration::from_secs(2));
                    let left = host_alive(&crate::runner::test_sleep(953));
                    check("4-close-asks-and-stops", !may_close && labels.iter().any(|l| l == "Ein Befehl läuft noch") && !left, format!("{labels:?} left={left}"));
                    // one more that the app's shutdown has to stop (checked by the script afterwards)
                    crate::runui::run(&ed5, &crate::runner::test_sleep(954), "bis zum Ende");
                    eprintln!("kladde-r13: done");
                });
            });
        });
    });
}
