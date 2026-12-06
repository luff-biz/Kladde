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
        "seq47" => seq47(),
        "end48" => end48(),
        "cancel53" => cancel53(),
        "redo53" => redo53(),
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
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let main = gutter_width(&d.view);
        let second = d.clone_view_widget().map(|v| (gutter_width(&v), parts(&v)));
        let same = second.as_ref().is_some_and(|(w, _)| *w == main);
        check("51-second-view-has-the-same-margin", same, format!("main {main} px, second {:?}", second));
        // a comparison: its symbols in the same column, the margin keeps its width
        WIDTH.with(|c| c.set(main));
        let text = d.text().replacen("Zeile 3\"", "Zeile drei\"", 1);
        let other = doc(ed, &text, Eol::Lf);
        put("o", &other);
        crate::compareui::start(ed, &d, &other, false);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let before = WIDTH.with(|c| c.get());
        let during = gutter_width(&d.view);
        let icon = crate::compareui::mark_icon(&d, 2);
        run(ed, "compare-end");
        W::Until(
            Box::new(move || {
                let after = gutter_width(&get("g").view);
                check(
                    "51-comparison-symbols-in-the-same-column-same-width",
                    icon.is_some() && during == before && after == before,
                    format!("symbol on line 3 {icon:?}, margin {before} px before, {during} px while comparing, {after} px after"),
                );
                true
            }),
            2000,
        )
    }));
    s
}

thread_local! {
    static WIDTH: Cell<i32> = const { Cell::new(0) };
}

// ------------------------------------------------------------------ #47, #48 cancelled replacements

use crate::checks41::{bar, close_dialogs, el, gap_ms, make_file, open_big, reset, watch_pauses};

thread_local! {
    static BASE: RefCell<String> = const { RefCell::new(String::new()) };
    static START_GAP: Cell<u128> = const { Cell::new(0) };
}

fn same_as_base(d: &crate::document::Document) -> bool {
    BASE.with(|b| d.text() == *b.borrow())
}

/// A user step of its own: `text` at the start (or the end).
fn typed(d: &crate::document::Document, text: &str, at_end: bool) {
    d.buffer.begin_user_action();
    let mut it = if at_end { d.buffer.end_iter() } else { d.buffer.start_iter() };
    d.buffer.insert(&mut it, text);
    d.buffer.end_user_action();
}

/// "Alle ersetzen" (regex "Zeile (\d+)" → "L$1") until pieces of it are in, then "Abbrechen".
fn cancelled_replacement(s: &mut VecDeque<S>, tag: &'static str) {
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile (\\d+)", true);
        ed.replace_entry.set_text("L$1");
        reset();
        ed.replace_all(false);
        let ed = ed.clone();
        W::Until(
            Box::new(move || {
                let l = ed.search_info.label();
                let pct: u32 = std::env::var("R42_CANCEL_PCT").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
                let at = l.trim_end_matches(" %").rsplit(' ').next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                crate::docreplace::running(&get("big")) && l.ends_with('%') && at >= pct
            }),
            120_000,
        )
    }));
    s.push_back(Box::new(move |_ed| {
        START_GAP.with(|g| g.set(gap_ms()));
        eprintln!("kladde-r42: ({tag}: running after {:.2}s, longest pause so far {} ms)", el(), gap_ms());
        reset();
        crate::docreplace::cancel(&get("big"));
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 120_000)
    }));
    s.push_back(Box::new(move |_ed| {
        let d = get("big");
        eprintln!("kladde-r42: ({tag}: cancelled after {:.2}s, unchanged {}, can_redo {}, longest pause while cancelling {} ms)", el(), same_as_base(&d), d.buffer.can_redo(), gap_ms());
        W::Ms(200)
    }));
}

fn timed_undo(ed: &Rc<Editor>, redo: bool) -> f64 {
    let t = Instant::now();
    run(ed, if redo { "redo" } else { "undo" });
    t.elapsed().as_secs_f64()
}

/// Issues #47 and #48 (50 MB, the sequence of the audit): "X" typed, two
/// cancelled replacements, undo, redo, redo; a third replacement – the window
/// answers from its start on (longest pause < 200 ms; before 2.7 s); cancelled;
/// "Y" typed at the end. Then every undo is a real step: Y, then X – no empty
/// step in between that needs a Ctrl+Z of its own (and costs a second); redo
/// brings X and Y back, and nothing more.
fn seq47() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make_file("r42-big.txt", 50);
        open_big(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        typed(&d, "X", false);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(300)
    }));
    cancelled_replacement(&mut s, "c1");
    cancelled_replacement(&mut s, "c2");
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let t1 = timed_undo(ed, false);
        let x_gone = !d.text().starts_with('X');
        let t2 = timed_undo(ed, true);
        let x_back = same_as_base(&d);
        let t3 = timed_undo(ed, true);
        let still = same_as_base(&d);
        eprintln!("kladde-r42: (after undo/redo: selection {:?}, cursor {})", d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset())), d.cursor_iter().offset());
        // typing right after a redo: one undo takes only it back
        typed(&d, "Z", true);
        run(ed, "undo");
        let z_alone = d.text().starts_with('X') && !d.text().ends_with('Z');
        check("47-typing-right-after-a-redo-one-undo-takes-only-it", z_alone, format!("Z gone and X kept {z_alone}"));
        if !z_alone {
            run(ed, "redo");
        }
        check(
            "47-two-cancels-undo-redo",
            x_gone && x_back && still,
            format!("undo X gone {x_gone} ({t1:.2}s), redo X back {x_back} ({t2:.2}s), second redo changed nothing {still} ({t3:.2}s)"),
        );
        W::Ms(300)
    }));
    cancelled_replacement(&mut s, "c3");
    s.push_back(Box::new(|_ed| {
        let g = START_GAP.with(|g| g.get());
        check("48-third-replacement-starts-without-freezing", g < 200, format!("longest pause from „Alle ersetzen“ until it ran: {g} ms"));
        let d = get("big");
        typed(&d, "Y", true);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let t1 = timed_undo(ed, false);
        let txt = d.text();
        let y_gone = !txt.ends_with('Y') && txt.starts_with('X');
        drop(txt);
        let t2 = timed_undo(ed, false);
        let x_gone = !d.text().starts_with('X') && !d.text().ends_with('Y');
        check(
            "47-after-a-real-edit-every-undo-is-a-real-step",
            y_gone && x_gone && t1 < 0.5 && t2 < 2.0,
            format!("undo 1: Y gone, X there {y_gone} ({t1:.2}s); undo 2: X gone {x_gone} ({t2:.2}s)"),
        );
        let r1 = timed_undo(ed, true);
        let x_back = same_as_base(&d);
        let r2 = timed_undo(ed, true);
        let y_back = d.text().ends_with('Y') && d.text().starts_with('X');
        let before = d.text();
        let r3 = timed_undo(ed, true);
        let nothing = d.text() == before;
        check(
            "47-redo-brings-x-and-y-back-and-nothing-more",
            x_back && y_back && nothing,
            format!("redo X {x_back} ({r1:.2}s), redo Y {y_back} ({r2:.2}s), third redo changed nothing {nothing} ({r3:.2}s)"),
        );
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r42-big.txt"));
        W::Ms(200)
    }));
    s
}

/// Issue #48 (its cause): a fresh 50 MB file, the cursor near its end. Typing
/// the search (a regular expression) searched from the cursor with
/// GtkSourceView: 2.7 s for the window, and "x von N" 0.76 s more; then
/// "Alle ersetzen" (cancelled). The window answers all along (longest pause
/// < 200 ms), and the search bar shows the place of the match.
fn end48() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make_file("r42-big.txt", 50);
        open_big(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        d.buffer.place_cursor(&d.buffer.iter_at_offset(d.buffer.char_count() - 300));
        d.view.scroll_to_mark(&d.buffer.get_insert(), 0.0, false, 0.0, 0.0);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        reset();
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        // as typed: the search field's change searches from the cursor
        bar(ed, "Zeile (\\d+)", true);
        let ed = ed.clone();
        W::Until(Box::new(move || ed.search_info.label().contains(" von ")), 60_000)
    }));
    s.push_back(Box::new(|ed| {
        let g = gap_ms();
        let d = get("big");
        let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
        let label = ed.search_info.label();
        check(
            "48-search-from-a-cursor-near-the-end-without-freezing",
            g < 200 && sel.is_some_and(|(a, _)| a > d.buffer.char_count() - 400) && label.contains(" von "),
            format!("longest pause {g} ms, found {sel:?}, label {label:?} after {:.2}s", el()),
        );
        W::Ms(100)
    }));
    cancelled_replacement(&mut s, "e1");
    s.push_back(Box::new(|ed| {
        let g = START_GAP.with(|g| g.get());
        check("48-replacement-from-a-cursor-near-the-end-starts-without-freezing", g < 200, format!("longest pause from „Alle ersetzen“ until it ran: {g} ms"));
        let d = get("big");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r42-big.txt"));
        W::Ms(200)
    }));
    s
}

// ------------------------------------------------------------------ #53 cancelling without holding the window

thread_local! {
    static CANCEL_GAP: RefCell<Vec<(u32, u128, f64, bool)>> = const { RefCell::new(Vec::new()) };
}

/// The longest pause allowed while cancelling: KLADDE_R42_MAXPAUSE (ms), 200 by
/// default (the debug build of the regression); the optimised build is run with 100.
fn max_pause() -> u128 {
    std::env::var("KLADDE_R42_MAXPAUSE").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
}

/// "Alle ersetzen" until `pct` % is done, then "Abbrechen"; notes the longest
/// pause from the cancel until it is over.
fn cancel_at(s: &mut VecDeque<S>, pct: u32) {
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile (\\d+)", true);
        ed.replace_entry.set_text("L$1");
        ed.replace_all(false);
        let ed = ed.clone();
        W::Until(
            Box::new(move || {
                let l = ed.search_info.label();
                let at = l.trim_end_matches(" %").rsplit(' ').next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                crate::docreplace::running(&get("big")) && l.ends_with('%') && at >= pct
            }),
            120_000,
        )
    }));
    s.push_back(Box::new(|_ed| {
        reset();
        crate::docreplace::cancel(&get("big"));
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 120_000)
    }));
    s.push_back(Box::new(move |_ed| {
        let d = get("big");
        CANCEL_GAP.with(|c| c.borrow_mut().push((pct, gap_ms(), el(), same_as_base(&d))));
        W::Ms(200)
    }));
}

/// Issue #53 (50 MB): a cancel at 50 % and at 95 % of "Alle ersetzen" holds
/// the window at most 100 ms in the optimised build (200 ms in the debug build;
/// before: one undo of everything, 0.74 s and 1.24 s in the debug build). The
/// text is as before, redo brings nothing back, one undo goes to the step
/// before (#47 stays fixed). A replacement that is done is still one step:
/// one undo takes it back, one redo brings it again.
fn cancel53() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make_file("r42-big.txt", 50);
        open_big(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        typed(&d, "X", false);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(300)
    }));
    cancel_at(&mut s, 50);
    cancel_at(&mut s, 95);
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let gaps = CANCEL_GAP.with(|c| c.borrow().clone());
        let limit = max_pause();
        let ok = gaps.len() == 2 && gaps.iter().all(|(_, g, _, same)| *g < limit && *same);
        check(
            "53-cancel-at-50-and-95-percent-keeps-the-window-drawing",
            ok,
            format!("{}; limit {limit} ms", gaps.iter().map(|(p, g, t, same)| format!("at {p} %: longest pause {g} ms, over after {t:.2}s, text as before {same}")).collect::<Vec<_>>().join("; ")),
        );
        let redo_nothing = {
            let t = timed_undo(ed, true);
            let _ = t;
            same_as_base(&d)
        };
        let t = timed_undo(ed, false);
        let x_gone = !d.text().starts_with('X');
        let t2 = timed_undo(ed, true);
        let x_back = same_as_base(&d);
        check(
            "53-after-cancels-redo-nothing-undo-the-step-before",
            redo_nothing && x_gone && x_back,
            format!("redo changed nothing {redo_nothing}; one undo took X back {x_gone} ({t:.2}s); redo brought X again {x_back} ({t2:.2}s)"),
        );
        // a replacement that is done
        ed.replace_all(false);
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 300_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let replaced = d.text().starts_with("XL00000000") && !d.text().contains("Zeile ");
        let t1 = timed_undo(ed, false);
        let back = same_as_base(&d);
        let t2 = timed_undo(ed, true);
        let again = d.text().starts_with("XL00000000") && !d.text().contains("Zeile ");
        let t3 = timed_undo(ed, false);
        let back2 = same_as_base(&d);
        check(
            "53-a-done-replacement-is-one-step",
            replaced && back && again && back2,
            format!("replaced {replaced}; one undo: as before {back} ({t1:.2}s); one redo: replaced {again} ({t2:.2}s); one undo again {back2} ({t3:.2}s)"),
        );
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r42-big.txt"));
        W::Ms(200)
    }));
    s
}

/// Issue #53, second part: after a redo GTK's history put the next user action
/// into the redone step. Typing over a selection (a step with a deletion and an
/// insertion), undo, redo, then a typed character: one undo must take back only
/// the character.
fn redo53() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "eins zwei drei\n", Eol::Lf);
        put("r", &d);
        ed.select_doc(&d);
        let b = &d.buffer;
        // typed over "zwei" (as GtkTextView does it: one user action)
        b.begin_user_action();
        let mut st = b.iter_at_offset(5);
        let mut en = b.iter_at_offset(9);
        b.delete(&mut st, &mut en);
        b.insert(&mut b.iter_at_offset(5), "ZWEI");
        b.end_user_action();
        run(ed, "undo");
        let undone = d.text() == "eins zwei drei\n";
        run(ed, "redo");
        let redone = d.text() == "eins ZWEI drei\n";
        typed(&d, "Q", true);
        run(ed, "undo");
        let t = d.text();
        check("53-typing-after-a-redo-is-a-step-of-its-own", undone && redone && t == "eins ZWEI drei\n", format!("undo {undone}, redo {redone}, after Q and one undo {t:?}"));
        // the same with a key of the second kind: Backspace after a redo
        b.place_cursor(&b.iter_at_offset(9));
        run(ed, "undo");
        run(ed, "redo");
        b.begin_user_action();
        let mut st = b.iter_at_offset(8);
        let mut en = b.iter_at_offset(9);
        b.delete(&mut st, &mut en);
        b.end_user_action();
        run(ed, "undo");
        let t = d.text();
        check("53-deleting-after-a-redo-is-a-step-of-its-own", t == "eins ZWEI drei\n", format!("after Backspace and one undo {t:?}"));
        d.buffer.set_modified(false);
        W::Ms(100)
    }));
    s
}
