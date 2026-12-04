// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 35 (Korrekturrunde N, audit of Paket I) in the
//! picture mode (debug builds, KLADDE_SCREENSHOT_ROUND35=<part>, inside
//! tools/isolated.sh): scheme (10: the chosen colour scheme is never cut off –
//! run with KLADDE_LANG=ru/ja/…), langpref (11: choosing the language in the
//! preferences stores it; tools/check-lang35.sh then starts Kladde++ again and
//! looks at the language it speaks).

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;

use crate::checks18::{go, run, Step as S, W};
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r35: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

/// The ComboRow of the open preferences whose title starts with `title`.
fn combo(ed: &Editor, title: &str) -> Option<adw::ComboRow> {
    let d = ed.window.visible_dialog()?;
    let mut found = None;
    crate::a11y::walk(d.upcast_ref(), &mut |w| {
        if let Some(r) = w.downcast_ref::<adw::ComboRow>() {
            if found.is_none() && r.title().starts_with(title) {
                found = Some(r.clone());
            }
        }
    });
    found
}

/// Labels inside `w` that GTK had to shorten.
fn cut(w: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    crate::a11y::walk(w, &mut |x| {
        if let Some(l) = x.downcast_ref::<gtk::Label>() {
            if l.is_mapped() && l.layout().is_ellipsized() {
                out.push(l.text().to_string());
            }
        }
    });
    out
}

pub fn round35_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND35").unwrap_or_default();
    eprintln!("kladde-r35: part {part}");
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        run(ed, "preferences");
        W::Ms(1000)
    }));
    match part.as_str() {
        "scheme" => s.push_back(Box::new(|ed| {
            match combo(ed, crate::i18n::t("Farbschema für Code")) {
                Some(r) => {
                    // the automatic entry (the longest name) is chosen
                    r.set_selected(0);
                    let shown = r.selected_item().and_downcast::<gtk::StringObject>().map(|o| o.string().to_string()).unwrap_or_default();
                    let c = cut(r.upcast_ref());
                    check("10-scheme-value-not-cut-off", !shown.is_empty() && c.is_empty() && r.subtitle().is_some_and(|t| t == shown), format!("{} shown {shown:?}, cut {c:?}", crate::i18n::language()));
                }
                None => check("10-scheme-value-not-cut-off", false, "no scheme row"),
            }
            W::Ms(300)
        })),
        "langpref" => s.push_back(Box::new(|ed| {
            match combo(ed, crate::i18n::t("Sprache der Oberfläche")) {
                Some(r) => {
                    let fr = crate::i18n::LANGUAGES.iter().position(|(c, _)| *c == "fr").map(|i| i as u32 + 1).unwrap_or(0);
                    r.set_selected(fr);
                    let set = ed.settings.borrow().ui_language.clone();
                    let path = crate::settings::config_dir().join("settings.json");
                    let disk = std::fs::read_to_string(&path).unwrap_or_default();
                    check("11-language-choice-stored", set == "fr" && disk.contains("\"ui_language\": \"fr\""), format!("setting {set:?}, settings.json has it {}", disk.contains("\"ui_language\": \"fr\"")));
                    // back to the system language and again (the choice can be undone)
                    r.set_selected(0);
                    let back = ed.settings.borrow().ui_language.clone();
                    check("11-system-language-again", back.is_empty(), format!("{back:?}"));
                    r.set_selected(fr);
                }
                None => check("11-language-choice-stored", false, "no language row"),
            }
            W::Ms(300)
        })),
        _ => {}
    }
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r35: done");
            crate::hold_screenshot(false);
        }),
    );
}
