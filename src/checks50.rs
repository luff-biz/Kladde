// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 50 (Korrekturrunde AH: the GitHub issue #86 – a click on
//! the unsaved indicator of a tab saves). KLADDE_SCREENSHOT_ROUND50=<part>,
//! tools/run-r50.sh inside tools/isolated.sh. The click is AdwTabView's own signal
//! "indicator-activated" for the page.
#![allow(dead_code, unused_imports)]

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{get, go, put, try_get, Step as S, W};
use crate::checks41::close_dialogs;
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r50: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
}

pub fn round50_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND50").unwrap_or_default();
    eprintln!("kladde-r50: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "indicator86" => indicator86(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            for w in gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<gtk::Window>().ok()) {
                if w != *ed.window.upcast_ref::<gtk::Window>() && w.is_visible() {
                    w.close();
                }
            }
            eprintln!("kladde-r50: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

fn dir() -> std::path::PathBuf {
    crate::checks18::dir().join("r50")
}

fn open(s: &mut VecDeque<S>, key: &'static str, name: &'static str, text: &'static str) {
    s.push_back(Box::new(move |ed| {
        let p = dir().join(name);
        std::fs::create_dir_all(dir()).unwrap();
        std::fs::write(&p, text).unwrap();
        ed.open_file(gio::File::for_path(&p), move |r| {
            if let Ok(d) = r {
                put(key, &d)
            }
        });
        W::Until(Box::new(move || try_get(key).is_some_and(|d| !d.loading.get())), 30_000)
    }));
}

fn disk(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap_or_default()
}

fn type_at_end(d: &crate::document::Document, t: &str) {
    let b = &d.buffer;
    b.place_cursor(&b.end_iter());
    b.begin_user_action();
    b.insert_interactive_at_cursor(t, true);
    b.end_user_action();
}

/// The page of `d` (main page, or the clone page with `clone`) and its tab view.
fn page_of(ed: &Editor, d: &crate::document::Document, clone: bool) -> Option<(adw::TabView, adw::TabPage)> {
    let pages = ed.pages_for(d);
    let page = if clone { pages.get(1).cloned()? } else { pages.first().cloned()? };
    let tv = ed.tab_views().into_iter().find(|tv| (0..tv.n_pages()).any(|i| tv.nth_page(i) == page))?.clone();
    Some((tv, page))
}

fn click(ed: &Editor, d: &crate::document::Document, clone: bool) -> String {
    match page_of(ed, d, clone) {
        Some((tv, page)) => {
            let st = format!("activatable {}, tooltip {:?}", page.is_indicator_activatable(), page.indicator_tooltip().to_string());
            tv.emit_by_name::<()>("indicator-activated", &[&page]);
            st
        }
        None => "no page".into(),
    }
}

fn other_windows(ed: &Editor) -> Vec<String> {
    let main: gtk::Window = ed.window.clone().upcast();
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .filter(|w| *w != main && w.is_visible())
        .map(|w| w.title().map(|t| t.to_string()).unwrap_or_default())
        .collect()
}

/// Issue #86: a click on the indicator of a modified, not selected tab saves its
/// document (not the selected one) and the indicator goes; on a new document it
/// opens "Speichern unter"; on a placeholder it is not clickable and does
/// nothing; the indicator of a clone page saves too.
fn indicator86() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    open(&mut s, "a", "a.txt", "eins\n");
    open(&mut s, "b", "b.txt", "zwei\n");
    // 1: "a" changed but not selected, "b" changed and selected
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let (a, b) = (get("a"), get("b"));
        type_at_end(&a, "A");
        type_at_end(&b, "B");
        ed.select_doc(&b);
        crate::checks45::log(click(ed, &a, false));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a"), get("b"));
        let st = crate::checks45::take_log();
        let icon_gone = page_of(ed, &a, false).is_some_and(|(_, p)| p.indicator_icon().is_none());
        let still_b = ed.current().is_some_and(|c| c.id == b.id);
        check(
            "indicator86-click-saves-that-tab-only",
            disk("a.txt") == "eins\nA" && !a.buffer.is_modified() && icon_gone && disk("b.txt") == "zwei\n" && b.buffer.is_modified() && still_b && st.contains("activatable true"),
            format!("{st}; a on disk {:?}, a modified {}, indicator gone {icon_gone}; b on disk {:?}, b modified {}, b still selected {still_b}", disk("a.txt"), a.buffer.is_modified(), disk("b.txt"), b.buffer.is_modified()),
        );
        // 2: the clone page (F8) of "b"
        ed.toggle_clone_view(&b);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let b = get("b");
        crate::checks45::log(click(ed, &b, true));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let b = get("b");
        let st = crate::checks45::take_log();
        check("indicator86-clone-page-saves-too", disk("b.txt") == "zwei\nB" && !b.buffer.is_modified() && st.contains("activatable true"), format!("{st}; b on disk {:?}", disk("b.txt")));
        // 3: a placeholder (a file that could not be read)
        let p = ed.new_document();
        put("p", &p);
        p.set_file(Some(gio::File::for_path(dir().join("weg.txt"))));
        p.make_placeholder("nicht erreichbar");
        ed.update_tab(&p);
        crate::checks45::log(click(ed, &p, false));
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let st = crate::checks45::take_log();
        let wins = other_windows(ed);
        check("indicator86-placeholder-not-clickable", st.contains("activatable false") && wins.is_empty() && ed.window.visible_dialog().is_none() && !dir().join("weg.txt").exists(), format!("{st}; windows {wins:?}"));
        // 4: a new document: "Speichern unter"
        let n = ed.new_document();
        put("n", &n);
        type_at_end(&n, "neu");
        ed.update_tab(&n);
        crate::checks45::log(click(ed, &n, false));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let st = crate::checks45::take_log();
        let wins = other_windows(ed);
        check("indicator86-new-document-save-as", st.contains("activatable true") && wins.iter().any(|t| t == "Speichern unter"), format!("{st}; windows {wins:?}"));
        W::Ms(200)
    }));
    s
}
