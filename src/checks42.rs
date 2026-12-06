// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 42 (Korrekturrunde W: the GitHub issues #47–#51)
//! in debug builds. The GUI parts run in the picture mode
//! (KLADDE_SCREENSHOT_ROUND42=<part>, tools/run-r42.sh inside tools/isolated.sh).
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r42: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn round42_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND42").unwrap_or_default();
    eprintln!("kladde-r42: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "gutter51" => gutter51(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            while let Some(d) = ed.window.visible_dialog() {
                d.force_close();
            }
            eprintln!("kladde-r42: done");
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ #51 the left margin

/// The renderers of the left gutter of `view`: (css classes, width, visible).
fn parts(view: &sourceview5::View) -> Vec<(String, i32, bool)> {
    let g = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let mut out = Vec::new();
    let mut c = g.first_child();
    while let Some(w) = c {
        let cls: Vec<String> = w.css_classes().iter().map(|s| s.to_string()).filter(|s| s.starts_with("kladde")).collect();
        out.push((format!("{}:{}", w.type_().name(), cls.join(",")), w.width(), w.is_visible()));
        c = w.next_sibling();
    }
    out
}

fn gutter_width(view: &sourceview5::View) -> i32 {
    sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left).width()
}

fn named(view: &sourceview5::View, class: &str) -> Option<gtk::Widget> {
    let g = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let mut c = g.first_child();
    while let Some(w) = c {
        if w.has_css_class(class) {
            return Some(w);
        }
        c = w.next_sibling();
    }
    None
}

thread_local! {
    static DIGITS_W: Cell<i32> = const { Cell::new(0) };
}

fn lines() -> usize {
    std::env::var("KLADDE_R42_LINES").ok().and_then(|v| v.parse().ok()).unwrap_or(156)
}

/// The width of the digits alone (the font of the line numbers).
fn digits_width(d: &crate::document::Document) -> i32 {
    let n = lines().to_string().len().max(2);
    d.line_numbers.borrow().as_ref().map(|r| sourceview5::prelude::GutterRendererTextExt::measure(r, &"0".repeat(n)).0).unwrap_or(0)
}

/// Issue #51: the left margin – line numbers with 4 px on each side, one 16 px
/// column for bookmarks and hidden-line markers, the 6 px change bar, the
/// 16 px fold column: at most 46 px besides the digits (before: 68 – 12 for
/// the numbers, 18 bookmarks, 16 an almost always empty column of hidden
/// lines); "Lesezeichenspalte" off: 30 px; the column comes back while lines
/// are hidden, its marker shows them, a click elsewhere sets a bookmark; the
/// second view (F8) has the same margin. KLADDE_R42_LINES lines (2, 3 or 5
/// digits), run at scale 1 and 2 (tools/run-r42.sh).
fn gutter51() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let n = lines();
        let text: String = (1..=n).map(|i| format!("<?php echo \"Zeile {i}\"; ?>\n")).collect();
        let d = doc(ed, text.trim_end_matches('\n'), Eol::Lf);
        put("g", &d);
        ed.select_doc(&d);
        if let Some(l) = sourceview5::LanguageManager::default().language("php") {
            d.buffer.set_language(Some(&l));
        }
        d.buffer.place_cursor(&d.buffer.start_iter());
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let scale = ed.window.scale_factor();
        let want_scale: i32 = std::env::var("KLADDE_R42_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let dw = digits_width(&d);
        DIGITS_W.with(|c| c.set(dw));
        let w = gutter_width(&d.view);
        let digits = lines().to_string().len();
        eprintln!("kladde-r42: (scale {scale}, {} lines, digits {dw} px, gutter {w} px, parts {:?})", lines(), parts(&d.view));
        check(
            &format!("51-gutter-{digits}-digits-scale-{want_scale}-at-most-46px-besides-the-digits"),
            scale == want_scale && w - dw <= 46 && w > dw,
            format!("gutter {w} px = digits {dw} + {} px (logical; {} device px at scale {scale})", w - dw, w * scale),
        );
        // "Lesezeichenspalte" off
        ed.actions.change_action_state("bookmark-margin", &false.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("g");
        let dw = DIGITS_W.with(|c| c.get());
        let w = gutter_width(&d.view);
        check("51-without-the-bookmark-column-at-most-30px-besides-the-digits", w - dw <= 30, format!("gutter {w} px = digits {dw} + {} px; parts {:?}", w - dw, parts(&d.view)));
        // hidden lines: the column comes back for their marker
        let _ = d.hide_lines(3, 5);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let marks = named(&d.view, "kladde-marks-column");
        let shown = marks.as_ref().is_some_and(|m| m.is_visible() && m.width() > 0);
        // its marker (the line above the block) shows the block
        let mut revealed = false;
        if let Some(m) = marks.as_ref().and_then(|m| m.clone().downcast::<sourceview5::GutterRenderer>().ok()) {
            let it = d.buffer.iter_at_line(2).unwrap();
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            revealed = d.hidden_blocks().is_empty();
        }
        check("51-hidden-lines-bring-the-column-back-and-its-marker-shows-them", shown && revealed, format!("column shown {shown}, block shown again {revealed}"));
        ed.actions.change_action_state("bookmark-margin", &true.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        // a click into the column sets a bookmark (and again removes it)
        let mut set = false;
        let mut gone = false;
        if let Some(m) = named(&d.view, "kladde-marks-column").and_then(|m| m.downcast::<sourceview5::GutterRenderer>().ok()) {
            let it = d.buffer.iter_at_line(7).unwrap();
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            set = d.bookmark_lines().contains(&7);
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            gone = !d.bookmark_lines().contains(&7);
        }
        check("51-click-in-the-column-toggles-a-bookmark", set && gone, format!("set {set}, removed again {gone}"));
        // a bookmark for the picture
        d.toggle_bookmark(1);
        // change history off: the bar leaves too
        ed.actions.change_action_state("change-history", &false.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let dw = DIGITS_W.with(|c| c.get());
        let w = gutter_width(&d.view);
        check("51-without-the-change-history-the-bar-leaves", w - dw <= 40, format!("gutter {w} px = digits {dw} + {} px", w - dw));
        ed.actions.change_action_state("change-history", &true.to_variant());
        run(ed, "clone-view");
        W::Ms(800)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("g");
        let main = gutter_width(&d.view);
        let second = d.clone_view_widget().map(|v| (gutter_width(&v), parts(&v)));
        let same = second.as_ref().is_some_and(|(w, _)| *w == main);
        check("51-second-view-has-the-same-margin", same, format!("main {main} px, second {:?}", second));
        W::Ms(300)
    }));
    s
}
