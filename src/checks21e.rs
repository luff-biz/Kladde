// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 21, Paket E: the classic menu bar (made of the
//! main menu's own models, mnemonics, F10, hidden in full screen and the
//! distraction free mode), the help, accessible names of icon buttons, and –
//! in a run with KLADDE_LANG=en – that no German text is left visible.

use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{go, run, Step as S, W};
use crate::checks21::check;
use crate::editor::Editor;

fn actions_of(m: &gio::MenuModel) -> BTreeSet<String> {
    let mut v = Vec::new();
    crate::menubar::actions(m, &mut v);
    v.into_iter().collect()
}

fn popover_open(w: &gtk::Widget) -> bool {
    let mut open = false;
    crate::a11y::walk(w, &mut |x| {
        if x.is::<gtk::PopoverMenu>() && x.is_visible() {
            open = true;
        }
    });
    open
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

/// German left over in an English interface: umlauts, ß, German quotes, or a
/// text that is a German source text of the catalog.
fn german_left(texts: &[String]) -> Vec<String> {
    let cat = &crate::i18n::catalog().map;
    let mut out: Vec<String> = texts
        .iter()
        .filter(|t| {
            let t = t.trim();
            // (“ ” are English quotation marks too; „ only German)
            t.chars().any(|c| "äöüÄÖÜß„".contains(c)) || cat.get(t).is_some_and(|en| en != t) || GERMAN_WORD.with(|r| r.is_match(t))
        })
        .cloned()
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn run_all(ed: &Rc<Editor>) {
    let english = crate::i18n::language() == "en";
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 1. the classic menu bar
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        check("E1-menubar-off-by-default", !crate::settings::Settings::default().classic_menubar && !ed.menubar.is_visible(), "");
        ed.actions.change_action_state("classic-menubar", &true.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let bar = crate::menubar::model();
        let n = bar.n_items();
        let main = ed.main_menu_button.menu_model().map(|m| actions_of(&m)).unwrap_or_default();
        let in_bar = actions_of(bar.upcast_ref());
        let only_bar: Vec<&String> = in_bar.difference(&main).collect();
        let only_main: Vec<&String> = main.difference(&in_bar).collect();
        check("E1-menubar-shown-at-once", ed.menubar.is_visible() && n == 13, format!("visible {}, {n} menus", ed.menubar.is_visible()));
        check("E1-every-bar-action-is-in-the-main-menu", only_bar.is_empty(), format!("only in the bar: {only_bar:?}"));
        check("E1-every-main-menu-action-is-in-the-bar", only_main.is_empty(), format!("only in the main menu: {only_main:?}"));
        // the SAME menu objects (no second structure)
        let mut same = 0;
        for (i, (_, parts)) in crate::menubar::TOP.iter().enumerate() {
            let wrapper = bar.item_link(i as i32, "submenu");
            let reg = crate::menus::registered(parts[0].trim_start_matches('+'));
            // (item_link on an empty model reads past its end – only with items)
            let first = wrapper.filter(|w| w.n_items() > 0).and_then(|w| w.item_link(0, "section"));
            if let (Some(a), Some(b)) = (first, reg) {
                if a.as_ptr() as usize == b.upcast_ref::<gio::MenuModel>().as_ptr() as usize {
                    same += 1;
                }
            }
        }
        check("E1-made-of-the-same-menu-objects", same == crate::menubar::TOP.len(), format!("{same} of {}", crate::menubar::TOP.len()));
        // the keys are shown next to the entries
        let datei = crate::menus::registered("Datei");
        let mut with_key = 0;
        if let Some(d) = &datei {
            let mut stack: Vec<gio::MenuModel> = vec![d.clone().upcast()];
            while let Some(m) = stack.pop() {
                for i in 0..m.n_items() {
                    if m.item_attribute_value(i, "accel", None).is_some() {
                        with_key += 1;
                    }
                    for link in ["section", "submenu"] {
                        if let Some(x) = m.item_link(i, link) {
                            stack.push(x);
                        }
                    }
                }
            }
        }
        check("E1-keys-shown-in-the-entries", with_key >= 4, format!("{with_key} entries with a key in „Datei“"));
        let labels: Vec<String> = (0..n).filter_map(|i| bar.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>())).collect();
        let m = crate::menubar::mnemonics(&labels);
        let mut u = m.clone();
        u.sort();
        u.dedup();
        check("E1-mnemonics-unique", m.len() == labels.len() && u.len() == m.len(), format!("{labels:?}"));
        check("E1-f10-goes-to-the-bar", !ed.main_menu_button.is_primary(), "the main menu button gives F10 up while the bar is shown");
        crate::menubar::open_first(ed);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        check("E1-f10-opens-the-first-menu", popover_open(ed.menubar.upcast_ref()), "");
        crate::a11y::walk(ed.menubar.upcast_ref(), &mut |w| {
            if let Some(p) = w.downcast_ref::<gtk::PopoverMenu>() {
                p.popdown();
            }
        });
        ed.window.set_fullscreened(true);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let hidden = !ed.menubar.is_visible();
        ed.window.set_fullscreened(false);
        check("E1-hidden-in-full-screen", hidden, "");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let back = ed.menubar.is_visible();
        let d = crate::checks18::doc(ed, "x\n", crate::textio::Eol::Lf);
        crate::checks18::put("dfm", &d);
        run(ed, "distraction-free");
        check("E1-back-after-full-screen", back, "");
        W::Ms(700)
    }));
    s.push_back(Box::new(|ed| {
        // in the distraction free mode every top bar is hidden (the toolbar view)
        let mut shown = false;
        let mut w = ed.menubar.parent();
        while let Some(p) = w {
            if let Some(tv) = p.downcast_ref::<adw::ToolbarView>() {
                shown = tv.reveals_top_bars();
            }
            w = p.parent();
        }
        run(ed, "distraction-free");
        check("E1-hidden-in-distraction-free-mode", !shown, "");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        crate::checks18::close_quietly(ed, &crate::checks18::get("dfm"));
        // no Alt+letter of the bar is a shortcut (Alt+digits, Alt+arrows, Alt+drag stay)
        let labels: Vec<String> = crate::menubar::TOP.iter().map(|(l, _)| crate::i18n::t(l).to_string()).collect();
        let m = crate::menubar::mnemonics(&labels);
        let app = ed.window.application().map(|a| a.accels_for_action("win.titlecase").to_vec()).unwrap_or_default();
        let mut taken = Vec::new();
        if let Some(app) = ed.window.application() {
            for c in m.iter().filter(|c| c.is_alphanumeric()) {
                let accel = format!("<Alt>{c}");
                let acts = app.actions_for_accel(&accel);
                if !acts.is_empty() {
                    taken.push(format!("{accel} → {acts:?}"));
                }
            }
            for k in ["<Alt>1", "<Alt>Up", "<Alt>Down"] {
                let _ = app.actions_for_accel(k);
            }
        }
        let _ = app;
        check("E1-no-alt-collision", taken.is_empty() && !m.iter().any(|c| c.is_ascii_digit()), format!("{taken:?} letters {m:?}"));
        ed.actions.change_action_state("classic-menubar", &false.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        check("E1-off-again-at-once", !ed.menubar.is_visible() && ed.main_menu_button.is_primary(), "");
        // ---- 4. the help
        run(ed, "help");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let dlg = ed.window.visible_dialog();
        let title = dlg.as_ref().map(|d| d.title().to_string()).unwrap_or_default();
        let topics = crate::help::topic_titles();
        check("E4-help-opens", title == crate::i18n::t("Hilfe") && topics.len() == crate::help::TOPICS.len(), format!("{title:?} {} topics", topics.len()));
        let texts = dlg.as_ref().map(|d| crate::a11y::visible_texts(d.upcast_ref())).unwrap_or_default();
        check("E4-help-has-the-topics", [crate::i18n::t("Spaltenmodus und Mehrfach-Cursor"), crate::i18n::t("Vergleichen"), crate::i18n::t("Ersetzen in Dateien"), crate::i18n::t("Ausführen (Sicherheit)"), crate::i18n::t("KI-Schnittstelle (MCP)")].iter().all(|t| texts.iter().any(|x| x == t)), format!("{} texts", texts.len()));
        let focus_in = dlg.as_ref().is_some_and(|d| gtk::prelude::GtkWindowExt::focus(&ed.window).is_some_and(|f| f.is_ancestor(d)));
        check("E5-help-keyboard-focus-inside", focus_in, "");
        let unnamed = dlg.as_ref().map(|d| crate::a11y::unnamed_icon_buttons(d.upcast_ref())).unwrap_or_default();
        check("E5-help-icon-buttons-named", unnamed.is_empty(), format!("{unnamed:?}"));
        // round 23: a real check – the overview of each profile against the keys that work
        // (with no dialog open: while one is open the window's keys are switched off)
        close_dialogs(ed);
        let profile_before = ed.settings.borrow().shortcut_profile;
        let mut wrong = Vec::new();
        for p in [0u32, 1] {
            ed.settings.borrow_mut().shortcut_profile = p;
            crate::shortcuts::apply(ed);
            let _ = crate::shortcuts::shortcuts_dialog_model(ed, p, true);
            let (missing, extra) = crate::checks23::overview_mismatch(ed, p);
            wrong.extend(missing.into_iter().map(|m| format!("profile {p} not shown: {m}")));
            wrong.extend(extra.into_iter().map(|m| format!("profile {p} shown without effect: {m}")));
        }
        ed.settings.borrow_mut().shortcut_profile = profile_before;
        crate::shortcuts::apply(ed);
        check("E4-shortcuts-per-profile", wrong.is_empty(), format!("{wrong:?}"));
        close_dialogs(ed);
        // ---- 5. accessibility of the main window and the preferences
        let unnamed = crate::a11y::unnamed_icon_buttons(ed.window.upcast_ref());
        check("E5-main-window-icon-buttons-named", unnamed.is_empty(), format!("{unnamed:?}"));
        run(ed, "preferences");
        W::Ms(700)
    }));
    s.push_back(Box::new(|ed| {
        let dlg = ed.window.visible_dialog();
        let unnamed = dlg.as_ref().map(|d| crate::a11y::unnamed_icon_buttons(d.upcast_ref())).unwrap_or_default();
        check("E5-preferences-icon-buttons-named", unnamed.is_empty(), format!("{unnamed:?}"));
        put_texts("prefs", dlg.as_ref().map(|d| crate::a11y::visible_texts(d.upcast_ref())).unwrap_or_default());
        close_dialogs(ed);
        run(ed, "udl-dialog");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let dlg = ed.window.visible_dialog();
        let unnamed = dlg.as_ref().map(|d| crate::a11y::unnamed_icon_buttons(d.upcast_ref())).unwrap_or_default();
        check("E5-udl-dialog-icon-buttons-named", unnamed.is_empty(), format!("{unnamed:?}"));
        put_texts("udl", dlg.as_ref().map(|d| crate::a11y::visible_texts(d.upcast_ref())).unwrap_or_default());
        close_dialogs(ed);
        // a question dialog: Esc and Enter have a meaning
        ed.choose("Test", "Text", &[("cancel", crate::i18n::t("_Abbrechen"), None), ("ok", "_OK", Some(adw::ResponseAppearance::Suggested))], |_| {});
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let a = ed.window.visible_dialog().and_downcast::<adw::AlertDialog>();
        let ok = a.as_ref().is_some_and(|a| !a.close_response().is_empty() && a.default_response().is_some());
        check("E5-questions-have-esc-and-enter", ok, format!("{:?}", a.map(|a| (a.close_response().to_string(), a.default_response().map(|s| s.to_string())))));
        close_dialogs(ed);
        W::Ms(100)
    }));
    if english {
        // ---- 2. the English interface: the dialogs, one after the other
        for action in ["find-in-files", "mark-dialog", "column-editor", "macro-manage", "command-palette", "style-configurator", "windows-dialog", "summary", "hash-files", "mcp-info", "about", "shortcuts", "choose-language"] {
            s.push_back(Box::new(move |ed| {
                if action == "summary" || action == "column-editor" {
                    let d = crate::checks18::doc(ed, "eins\nzwei\n", crate::textio::Eol::Lf);
                    let _ = d;
                }
                run(ed, action);
                W::Ms(500)
            }));
            s.push_back(Box::new(move |ed| {
                if let Some(d) = ed.window.visible_dialog() {
                    let t = crate::a11y::visible_texts(d.upcast_ref());
                    eprintln!("kladde-r21: (looked at {action}: {} texts)", t.len());
                    put_texts(action, t);
                }
                // popovers and dialogs that are no AdwDialog (the palette)
                for w in gtk::Window::list_toplevels() {
                    if w != ed.window.clone().upcast::<gtk::Widget>() && w.is_visible() {
                        put_texts(action, crate::a11y::visible_texts(&w));
                        if let Some(win) = w.downcast_ref::<gtk::Window>() {
                            win.close();
                        }
                    }
                }
                close_dialogs(ed);
                W::Ms(200)
            }));
        }
        // ---- 2. the English interface: no German left in what is shown
        s.push_back(Box::new(|ed| {
            let mut texts = crate::a11y::visible_texts(ed.window.upcast_ref());
            if let Some(m) = ed.main_menu_button.menu_model() {
                crate::a11y::menu_labels(&m, &mut texts);
            }
            crate::a11y::menu_labels(crate::menubar::model().upcast_ref(), &mut texts);
            crate::a11y::menu_labels(crate::menus::tab_menu().upcast_ref(), &mut texts);
            crate::a11y::menu_labels(crate::menus::search_options_menu().upcast_ref(), &mut texts);
            texts.extend(take_texts());
            let left = german_left(&texts);
            for l in &left {
                eprintln!("kladde-r21: (german) {l:?}");
            }
            check("E2-english-interface-has-no-german", left.is_empty(), format!("{} texts looked at, {} German", texts.len(), left.len()));
            run(ed, "help");
            W::Ms(500)
        }));
        s.push_back(Box::new(|ed| {
            let texts = ed.window.visible_dialog().map(|d| crate::a11y::visible_texts(d.upcast_ref())).unwrap_or_default();
            let left = german_left(&texts);
            check("E2-english-help", left.is_empty() && texts.iter().any(|t| t == "Getting Started"), format!("{left:?}"));
            close_dialogs(ed);
            W::Ms(100)
        }));
    }
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            eprintln!("kladde-r21: done");
            // the picture: the classic menu bar shown
            ed.actions.change_action_state("classic-menubar", &true.to_variant());
            let d = crate::checks18::doc(ed, "Kladde++ mit klassischer Menüleiste\n", crate::textio::Eol::Lf);
            let _ = d;
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), || crate::hold_screenshot(false));
        }),
    );
}

thread_local! {
    /// common German words of Kladde++'s interface (an English text has none of them)
    static GERMAN_WORD: regex::Regex = regex::Regex::new(r"\b(der|die|das|und|nicht|mit|für|von|oder|ist|wird|eine?|keine?|Datei|Dateien|Ordner|Zeile|Zeilen|Funktionen|Dokumente|Liste|Speichern|Öffnen|Suchen|Ersetzen|Abbrechen|Einstellungen|Ansicht|Bearbeiten|Werkzeuge|Fenster|Hilfe|Sprache|Kodierung|Vergleichen|Ausführen|Schließen|Neu|Alle)\b").expect("regex");
    static TEXTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn put_texts(_k: &str, v: Vec<String>) {
    TEXTS.with(|t| t.borrow_mut().extend(v));
}

fn take_texts() -> Vec<String> {
    TEXTS.with(|t| std::mem::take(&mut *t.borrow_mut()))
}

/// KLADDE_SCREENSHOT_HIDPI (tools/check-hidpi21.sh, scale 2): Kladde++'s own
/// drawing layer at scale 2 – indentation guides, line end and wrap symbols,
/// a comparison with gaps, several cursors – and the window's scale.
pub fn hidpi_check(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        {
            let mut st = ed.settings.borrow_mut();
            st.show_indent_guides = true;
            st.show_eol = true;
            st.show_wrap_symbol = true;
            st.wrap = true;
        }
        ed.apply_settings_to_all();
        let text = "fn main() {\n    if true {\n        let x = 1;\n    }\n}\n// eine sehr lange Zeile, die am Fensterrand umgebrochen wird, damit das Umbruchsymbol zu sehen ist – und noch etwas mehr Text\n";
        let a = crate::checks18::doc(ed, text, crate::textio::Eol::Lf);
        ed.set_language(Some(&a), "rust");
        let b = crate::checks18::doc(ed, "fn main() {\n    if true {\n    }\n}\nneu\n", crate::textio::Eol::Lf);
        ed.set_language(Some(&b), "rust");
        crate::checks18::put("ha", &a);
        crate::checks18::put("hb", &b);
        crate::compareui::start(ed, &a, &b, false);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let a = crate::checks18::get("ha");
        let v = a.active_view();
        let r = |l: i32| {
            let o = a.buffer.iter_at_line(l).map(|i| i.offset() + 4).unwrap_or(0);
            crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 }
        };
        crate::multicursor::set_ranges(&v, &a, vec![r(1), r(2), r(3)], 0);
        let sf = ed.window.scale_factor();
        eprintln!("kladde-hidpi: window scale {sf}, gaps {}", crate::compareui::gap_count());
        if sf == 2 {
            eprintln!("kladde-hidpi: scale-2 PASS");
        } else {
            eprintln!("kladde-hidpi: scale-2 FAIL (scale {sf})");
        }
        W::Ms(800)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|_| {
            eprintln!("kladde-hidpi: done");
            crate::hold_screenshot(false);
        }),
    );
}
