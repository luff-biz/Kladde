// SPDX-License-Identifier: GPL-3.0-or-later
//! The classic menu bar (round 21, Einstellungen → Darstellung → „Klassische
//! Menüleiste“, off by default): a GtkPopoverMenuBar below the header bar,
//! made of the SAME menu models as the main menu (`menus::registered`) – in
//! the order of Notepad++: Datei, Bearbeiten (with Zeilen and
//! Mehrfachauswahl), Suchen, Ansicht, Kodierung, Sprache, Einstellungen,
//! Werkzeuge, Vergleichen, Makro, Ausführen, Fenster, ?. Alt+letter opens a
//! menu (letters chosen so no shortcut of Kladde++ is taken), F10 opens the
//! first one while the bar is shown (otherwise F10 opens the main menu). The
//! main menu stays. Hidden in full screen and the distraction free mode.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;

/// (label with mnemonic, registered menus that make up the entry)
pub const TOP: &[(&str, &[&str])] = &[
    ("_Datei", &["Datei"]),
    ("_Bearbeiten", &["Bearbeiten", "+Zeilen", "+Mehrfachauswahl"]),
    ("_Suchen", &["Suchen"]),
    ("_Ansicht", &["Ansicht"]),
    ("_Kodierung", &["Kodierung"]),
    ("S_prache", &["Sprache"]),
    ("_Einstellungen", &["Einstellungen"]),
    ("_Werkzeuge", &["Werkzeuge"]),
    ("_Vergleichen", &["Vergleichen"]),
    ("_Makro", &["Makro"]),
    ("Ausführe_n", &["Ausführen"]),
    ("_Fenster", &["Fenster"]),
    ("_?", &["Hilfe"]),
];

/// The model of the bar (built from the menus of the main menu).
pub fn model() -> gio::Menu {
    let bar = gio::Menu::new();
    for (label, parts) in TOP {
        let m = gio::Menu::new();
        let mut subs = gio::Menu::new();
        for p in *parts {
            match p.strip_prefix('+') {
                // a whole menu as a submenu (Bearbeiten → Zeilen …)
                Some(name) => {
                    if let Some(sm) = crate::menus::registered(name) {
                        subs.append_submenu(Some(&crate::i18n::t_owned(name)), &sm);
                    }
                }
                None => {
                    if let Some(sm) = crate::menus::registered(p) {
                        m.append_section(None, &sm);
                    }
                }
            }
        }
        if subs.n_items() > 0 {
            m.append_section(None, &subs);
            subs = gio::Menu::new();
        }
        let _ = subs;
        let label = crate::i18n::t(label);
        bar.append_submenu(Some(&label), &m);
    }
    bar
}

/// Round 23: the Alt+letters of the bar in the language in use.
pub fn mnemonic_letters() -> Vec<char> {
    let labels: Vec<String> = TOP.iter().map(|(l, _)| crate::i18n::t(l).to_string()).collect();
    mnemonics(&labels)
}

/// The key of a mnemonic letter ("<Alt>d"; "?" is the key "question").
/// Paket I: a letter outside ASCII (Cyrillic in Russian and Ukrainian) is
/// written with its key name ("<Alt>Cyrillic_ef"), which GTK can parse.
pub fn mnemonic_accel(c: char) -> String {
    match c {
        '?' => "<Alt>question".to_string(),
        c if c.is_ascii_alphanumeric() => format!("<Alt>{c}"),
        // SAFETY: a gdk::Key is only a key value (u32); every u32 is a valid one
        c => match unsafe { <gdk::Key as glib::translate::FromGlib<u32>>::from_glib(gdk::unicode_to_keyval(c as u32)) }.name() {
            Some(n) => format!("<Alt>{n}"),
            None => format!("<Alt>{c}"),
        },
    }
}

/// The mnemonic letters of the bar's labels (lower case).
pub fn mnemonics(labels: &[String]) -> Vec<char> {
    labels.iter().filter_map(|l| l.split_once('_').and_then(|(_, r)| r.chars().next()).map(|c| c.to_lowercase().next().unwrap_or(c))).collect()
}

/// Shows/hides the bar after the setting and the window state; called after
/// the main menu was built again.
pub fn refresh(ed: &Editor) {
    let on = ed.settings.borrow().classic_menubar;
    if on {
        // round 23: only when the main menu was built again (or the bar is new)
        let outdated = crate::menus::bar_outdated();
        if outdated || ed.menubar.menu_model().is_none() {
            ed.menubar.set_menu_model(Some(&model()));
        }
    }
    apply_visibility(ed);
}

pub fn apply_visibility(ed: &Editor) {
    let on = ed.settings.borrow().classic_menubar;
    let show = on && !ed.window.is_fullscreen();
    ed.menubar.set_visible(show);
    // F10: the bar while it is shown, else the main menu
    ed.main_menu_button.set_primary(!show);
}

/// F10 while the bar is shown: opens its first menu.
pub fn open_first(ed: &Editor) -> bool {
    if !ed.menubar.is_visible() {
        return false;
    }
    match ed.menubar.first_child() {
        Some(item) => {
            item.grab_focus();
            item.activate();
            true
        }
        None => false,
    }
}

/// The key handling of the bar (F10) and following full screen.
pub fn install(ed: &Rc<Editor>) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = Rc::downgrade(ed);
    keys.connect_key_pressed(move |_, key, _, state| {
        if key == gdk::Key::F10 && !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK) {
            if let Some(ed) = w.upgrade() {
                if open_first(&ed) {
                    return glib::Propagation::Stop;
                }
            }
        }
        glib::Propagation::Proceed
    });
    ed.window.add_controller(keys);
    // every dialog: icon buttons get an accessible name (a11y.rs)
    ed.window.connect_visible_dialog_notify(|w| {
        if let Some(d) = w.visible_dialog() {
            glib::idle_add_local_once(move || {
                crate::a11y::name_icon_buttons(d.upcast_ref());
            });
        }
    });
    let w = Rc::downgrade(ed);
    ed.window.connect_fullscreened_notify(move |_| {
        if let Some(ed) = w.upgrade() {
            apply_visibility(&ed);
        }
    });
    refresh(ed);
}

/// Every action in a menu model (recursively), for the checks.
pub fn actions(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(a) = m.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()) {
            let target = m.item_attribute_value(i, "target", None).map(|t| t.print(false).to_string()).unwrap_or_default();
            out.push(format!("{a}{target}"));
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                actions(&sub, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Paket I: in every language of po/LINGUAS the letters of the bar are
    // unique and none is the Alt+letter of a shortcut of either profile
    #[test]
    fn mnemonics_are_unique_and_free_in_every_language() {
        for (lang, _) in crate::i18n::LANGUAGES {
            let cat: std::collections::HashMap<String, String> = crate::i18n::parse_po(crate::i18n::built_in(lang).expect("a built-in catalog")).into_iter().collect();
            let labels: Vec<String> = super::TOP.iter().map(|(l, _)| cat.get(*l).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| l.to_string())).collect();
            let m = super::mnemonics(&labels);
            assert_eq!(m.len(), labels.len(), "{lang}: a label without a mnemonic: {labels:?}");
            let mut u = m.clone();
            u.sort();
            u.dedup();
            assert_eq!(u.len(), m.len(), "{lang}: a letter twice: {labels:?}");
            for profile in [0u32, 1] {
                for (action, _, _) in crate::shortcuts::ACTIONS {
                    for k in crate::shortcuts::accels_for(profile, action) {
                        if let Some(rest) = k.strip_prefix("<Alt>") {
                            if rest.chars().count() == 1 {
                                let c = rest.chars().next().unwrap().to_ascii_lowercase();
                                assert!(!m.contains(&c), "{lang}: Alt+{c} is the shortcut of {action}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mnemonics_are_unique_and_free() {
        let labels: Vec<String> = super::TOP.iter().map(|(l, _)| l.to_string()).collect();
        let m = super::mnemonics(&labels);
        assert_eq!(m.len(), labels.len());
        let mut u = m.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), m.len(), "a letter twice: {m:?}");
        // no Alt+letter shortcut of either profile is taken
        for profile in [0u32, 1] {
            for (action, _, _) in crate::shortcuts::ACTIONS {
                for k in crate::shortcuts::accels_for(profile, action) {
                    if let Some(rest) = k.strip_prefix("<Alt>") {
                        if rest.chars().count() == 1 {
                            let c = rest.chars().next().unwrap().to_ascii_lowercase();
                            assert!(!m.contains(&c), "Alt+{c} is the shortcut of {action}");
                        }
                    }
                }
            }
        }
    }
}
