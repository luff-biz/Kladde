// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 17 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND17; run inside tools/isolated.sh).
//! Point 5: "Ausführen" switched on but the Flatpak permission is missing –
//! F5 and the menu show the explanation of the preferences with a way there.

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r17: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn after(ms: u64, f: impl FnOnce() + 'static) {
    glib::timeout_add_local_once(Duration::from_millis(ms), f);
}

fn run(ed: &Editor, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

/// The body of the visible alert, or None.
fn alert_body(ed: &Editor) -> Option<String> {
    ed.window.visible_dialog().and_downcast::<adw::AlertDialog>().map(|a| a.body().to_string())
}

fn menu_actions(m: &gtk::gio::MenuModel, out: &mut Vec<String>) {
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

pub fn round17_checks(ed: &Rc<Editor>) {
    // inside Flatpak (simulated /.flatpak-info) WITHOUT the permission, switched on
    let fake = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r17-flatpak-info");
    let _ = std::fs::write(&fake, "[Application]\nname=app.kladde.Kladde\n\n[Session Bus Policy]\norg.freedesktop.Notifications=talk\n");
    std::env::set_var("KLADDE_TEST_FLATPAK_INFO", &fake);
    ed.settings.borrow_mut().run_enabled = true;
    crate::shortcuts::apply(ed);
    ed.update_action_states();
    let f5 = ed.app.accels_for_action("win.run-dialog");
    let usable = ed.actions.lookup_action("run-dialog").is_some_and(|a| a.is_enabled());
    check("5-f5-answers-without-permission", f5.iter().any(|k| k == "F5") && usable, format!("F5={f5:?} enabled={usable}"));
    let saved = ed.actions.lookup_action("run-saved").is_some_and(|a| a.is_enabled());
    check("5-nothing-can-run", !saved && crate::runner::where_to_run().is_err(), format!("run-saved enabled={saved}"));
    // F5 (its action): the explanation, the commands, a way to the preferences
    std::env::set_var("KLADDE_TEST_CHOOSE", "prefs");
    run(ed, "run-dialog");
    let body = alert_body(ed).unwrap_or_default();
    check(
        "5-f5-explains",
        body.contains(crate::runner::PERMISSION_GRANT) && body.contains("neu gestartet"),
        body.chars().take(120).collect::<String>(),
    );
    let ed2 = ed.clone();
    after(800, move || {
        let prefs = ed2.window.visible_dialog().and_downcast::<adw::PreferencesDialog>();
        let page = prefs.as_ref().and_then(|p| p.visible_page_name()).map(|s| s.to_string());
        check("5-f5-jumps-to-preferences", page.as_deref() == Some("run"), format!("{page:?}"));
        close_dialogs(&ed2);
        // the menu: its item shows the same explanation
        let mut acts = Vec::new();
        if let Some(m) = ed2.main_menu_button.menu_model() {
            menu_actions(&m, &mut acts);
        }
        let item = acts.iter().any(|a| a == "win.run-enable");
        run(&ed2, "run-enable");
        let body = alert_body(&ed2).unwrap_or_default();
        check("5-menu-explains", item && body.contains(crate::runner::PERMISSION_GRANT), format!("menu item={item} body={}", body.chars().take(80).collect::<String>()));
        let ed3 = ed2.clone();
        after(800, move || {
            let page = ed3.window.visible_dialog().and_downcast::<adw::PreferencesDialog>().and_then(|p| p.visible_page_name()).map(|s| s.to_string());
            check("5-menu-jumps-to-preferences", page.as_deref() == Some("run"), format!("{page:?}"));
            close_dialogs(&ed3);
            std::env::remove_var("KLADDE_TEST_CHOOSE");
            std::env::remove_var("KLADDE_TEST_FLATPAK_INFO");
            ed3.settings.borrow_mut().run_enabled = false;
            crate::shortcuts::apply(&ed3);
            ed3.update_action_states();
            eprintln!("kladde-r17: done");
        });
    });
}
