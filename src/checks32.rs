// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of Paket I (round 32) in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND32=1 together with KLADDE_LANG=<lang>, inside
//! tools/isolated.sh; tools/regress.sh runs it once for every language of
//! po/LINGUAS). In the language of the run: the catalog is the one asked for,
//! the classic menu bar has unique mnemonics whose Alt keys GTK can parse and
//! nobody may take, and the main menu, the menu bar, the preferences, 15
//! dialogs and the help show no German source text that has a translation
//! (texts left untranslated) and no button whose label is cut off ("…").
//! The picture shows the preferences in the language (.tmp/r_LANG32_<lang>.png).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::checks18::{go, run, Step as S, W};
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r32: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

thread_local! {
    static TEXTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static CUT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

/// Texts shown in German although the catalog of the language has another
/// text for them (the German msgid itself is the source text).
pub fn untranslated(texts: &[String]) -> Vec<String> {
    let c = crate::i18n::catalog();
    if c.lang == "de" {
        return Vec::new();
    }
    let mut v: Vec<String> = texts.iter().filter(|t| c.map.get(t.as_str()).is_some_and(|tr| tr != *t)).cloned().collect();
    v.sort();
    v.dedup();
    v
}

/// Labels inside buttons that GTK had to shorten (ellipsized) – a text that does
/// not fit a fixed width.
fn cut_buttons(root: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    crate::a11y::walk(root, &mut |w| {
        if let Some(l) = w.downcast_ref::<gtk::Label>() {
            if l.is_mapped() && l.layout().is_ellipsized() && w.ancestor(gtk::Button::static_type()).is_some() {
                out.push(l.text().to_string());
            }
        }
    });
    out
}

fn look_at(what: &str, root: &gtk::Widget) {
    let t = crate::a11y::visible_texts(root);
    let c = cut_buttons(root);
    for x in untranslated(&t) {
        eprintln!("kladde-r32: (untranslated in {what}) {x:?}");
    }
    eprintln!("kladde-r32: (looked at {what}: {} texts, {} cut)", t.len(), c.len());
    for x in &c {
        eprintln!("kladde-r32: (cut in {what}) {x:?}");
    }
    TEXTS.with(|v| v.borrow_mut().extend(t));
    CUT.with(|v| v.borrow_mut().extend(c.into_iter().map(|x| format!("{what}: {x}"))));
}

pub fn round32_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let want = std::env::var("KLADDE_LANG").ok().and_then(|l| crate::i18n::supported(&l)).unwrap_or("?");
        let lang = crate::i18n::language();
        let file = crate::i18n::t("_Datei");
        check("I1-catalog-of-the-language", lang == want && (lang == "de" || file != "_Datei"), format!("{lang} (asked {want}), „_Datei“ → {file:?}"));
        ed.actions.change_action_state("classic-menubar", &true.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let labels: Vec<String> = crate::menubar::TOP.iter().map(|(l, _)| crate::i18n::t(l).to_string()).collect();
        let m = crate::menubar::mnemonics(&labels);
        let mut u = m.clone();
        u.sort();
        u.dedup();
        check("I2-menubar-mnemonics-unique", m.len() == labels.len() && u.len() == m.len(), format!("{labels:?} → {m:?}"));
        let settings = ed.settings.borrow().clone();
        let mut bad = Vec::new();
        for c in &m {
            let k = crate::menubar::mnemonic_accel(*c);
            let parsed = gtk::accelerator_parse(&k).is_some_and(|(key, mods)| key != gtk::gdk::Key::VoidSymbol && mods.contains(gtk::gdk::ModifierType::ALT_MASK));
            if !parsed || crate::keymap::reserved_why(&settings, &k).is_none() {
                bad.push(format!("{c} → {k} (parsed {parsed})"));
            }
        }
        check("I2-menubar-alt-keys-parse-and-are-reserved", bad.is_empty(), format!("{bad:?}"));
        let mut texts = Vec::new();
        crate::a11y::menu_labels(crate::menubar::model().upcast_ref(), &mut texts);
        if let Some(mm) = ed.main_menu_button.menu_model() {
            crate::a11y::menu_labels(&mm, &mut texts);
        }
        crate::a11y::menu_labels(crate::menus::tab_menu().upcast_ref(), &mut texts);
        crate::a11y::menu_labels(crate::menus::search_options_menu().upcast_ref(), &mut texts);
        for x in untranslated(&texts) {
            eprintln!("kladde-r32: (untranslated in the menus) {x:?}");
        }
        texts.extend(crate::a11y::visible_texts(ed.window.upcast_ref()));
        for x in untranslated(&crate::a11y::visible_texts(ed.window.upcast_ref())) {
            eprintln!("kladde-r32: (untranslated in the main window) {x:?}");
        }
        TEXTS.with(|v| v.borrow_mut().extend(texts));
        crate::menubar::open_first(ed);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        crate::a11y::walk(ed.menubar.upcast_ref(), &mut |w| {
            if let Some(p) = w.downcast_ref::<gtk::PopoverMenu>() {
                if p.is_visible() {
                    look_at("first menu", p.upcast_ref());
                }
                p.popdown();
            }
        });
        ed.actions.change_action_state("classic-menubar", &false.to_variant());
        run(ed, "preferences");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        if let Some(d) = ed.window.visible_dialog() {
            look_at("preferences", d.upcast_ref());
        }
        check("I3-preferences-open", ed.window.visible_dialog().is_some(), "");
        close_dialogs(ed);
        W::Ms(200)
    }));
    for action in ["find-in-files", "mark-dialog", "column-editor", "macro-manage", "command-palette", "style-configurator", "windows-dialog", "summary", "hash-files", "mcp-info", "about", "shortcuts", "choose-language", "udl-dialog", "help"] {
        s.push_back(Box::new(move |ed| {
            if action == "summary" || action == "column-editor" {
                let _ = crate::checks18::doc(ed, "eins\nzwei\n", crate::textio::Eol::Lf);
            }
            run(ed, action);
            W::Ms(600)
        }));
        s.push_back(Box::new(move |ed| {
            if let Some(d) = ed.window.visible_dialog() {
                look_at(action, d.upcast_ref());
            }
            for w in gtk::Window::list_toplevels() {
                if w != ed.window.clone().upcast::<gtk::Widget>() && w.is_visible() {
                    look_at(action, &w);
                    if let Some(win) = w.downcast_ref::<gtk::Window>() {
                        win.close();
                    }
                }
            }
            close_dialogs(ed);
            W::Ms(200)
        }));
    }
    // a question with the usual answers
    s.push_back(Box::new(|ed| {
        ed.choose(crate::i18n::t("Änderungen speichern?"), "", &[("cancel", crate::i18n::t("_Abbrechen"), None), ("discard", crate::i18n::t("_Verwerfen"), None), ("save", crate::i18n::t("_Speichern"), Some(adw::ResponseAppearance::Suggested))], |_| {});
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        if let Some(d) = ed.window.visible_dialog() {
            look_at("question", d.upcast_ref());
        }
        close_dialogs(ed);
        let texts = TEXTS.with(|v| std::mem::take(&mut *v.borrow_mut()));
        let left = untranslated(&texts);
        for l in &left {
            eprintln!("kladde-r32: (untranslated) {l:?}");
        }
        check("I4-no-untranslated-text", left.is_empty(), format!("{} texts looked at, {} untranslated", texts.len(), left.len()));
        let cut = CUT.with(|v| std::mem::take(&mut *v.borrow_mut()));
        check("I5-no-cut-off-button", cut.is_empty(), format!("{cut:?}"));
        run(ed, "preferences");
        W::Ms(800)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|_ed| {
            eprintln!("kladde-r32: done");
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), || crate::hold_screenshot(false));
        }),
    );
}
