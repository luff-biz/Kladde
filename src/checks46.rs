// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 46 (Korrekturrunde AC: the GitHub issues #65 and #66, the
//! third audit). KLADDE_SCREENSHOT_ROUND46=<part>, tools/run-r46.sh inside
//! tools/isolated.sh. The size of the big file: KLADDE_R45_MB (4 MB by default).
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{get, go, put, run, try_get, Step as S, W};
use crate::checks41::{bar, close_dialogs, gap_ms, reset, watch_pauses};
use crate::checks45::{busy, dialog_heading, enabled, later, log, open_fresh, save_wait, take_log, what};
use crate::document::Document;
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r46: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn note(s: impl AsRef<str>) {
    eprintln!("kladde-r46: ({})", s.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
}

pub fn round46_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_secs(60), || {
        if DONE.with(|d| d.get()) {
            return glib::ControlFlow::Break;
        }
        crate::hold_screenshot(true);
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND46").unwrap_or_default();
    eprintln!("kladde-r46: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "probe" => probe(),
        "held65" => held65(),
        "multi65" => multi65(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r46: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

/// (a measurement, not a check: where the time of "multi-all" goes)
fn probe() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    open_fresh(&mut s, "r46-probe.txt".into());
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let b = &d.buffer;
        b.place_cursor(&b.start_iter());
        let t = Instant::now();
        let mut n = 0;
        let mut it = b.start_iter();
        while let Some((_, e)) = it.forward_search("Zeile", gtk::TextSearchFlags::TEXT_ONLY | gtk::TextSearchFlags::VISIBLE_ONLY, None) {
            n += 1;
            it = e;
        }
        let t_search = t.elapsed().as_millis();
        let t = Instant::now();
        let txt = d.text();
        let m = txt.matches("Zeile").count();
        let t_rust = t.elapsed().as_millis();
        let t = Instant::now();
        run(ed, "multi-all");
        note(format!("forward_search {n} in {t_search} ms; text + str::matches {m} in {t_rust} ms; multi-all {} ms", t.elapsed().as_millis()));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        run(ed, "undo");
        let b = &d.buffer;
        b.place_cursor(&b.start_iter());
        crate::multicursor::set_ranges(&d.view, &d, vec![crate::selection::Range::caret(0)], 0);
        let txt = d.text();
        let t = Instant::now();
        let mut list = Vec::new();
        let mut chars = 0i32;
        let mut last = 0usize;
        for (i, _) in txt.match_indices("Zeile") {
            chars += txt[last..i].chars().count() as i32;
            last = i;
            list.push(crate::selection::Range::new(chars, chars + 5));
        }
        let t_list = t.elapsed().as_millis();
        let t = Instant::now();
        let mut marks = Vec::new();
        for r in list.iter().take(20000) {
            marks.push(b.create_mark(None, &b.iter_at_offset(r.anchor), false));
            marks.push(b.create_mark(None, &b.iter_at_offset(r.cursor), false));
        }
        let t_marks = t.elapsed().as_millis();
        for m in &marks {
            b.delete_mark(m);
        }
        let t = Instant::now();
        let n = list.len();
        crate::multicursor::set_ranges(&d.view, &d, list, 0);
        note(format!("list of {n} in {t_list} ms; 40000 bare marks {t_marks} ms; set_ranges {} ms", t.elapsed().as_millis()));
        W::Ms(800)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let t = Instant::now();
        crate::checks45::user_type(&d, "X");
        note(format!("typing X with all cursors {} ms, chars {}", t.elapsed().as_millis(), d.buffer.char_count()));
        W::Ms(500)
    }));
    s
}

// ------------------------------------------------------------------ #65

/// The actions of issue #65 (besides those of #64): greyed while a job or a big
/// undo holds the current document.
const HELD65: &[&str] = &[
    "reopen-encoding", "save-copy-as", "macro-trim-save", "replace-all-docs", "indent", "unindent", "multi-all",
    "spaces-to-tabs-all", "undo-last-multi", "hex-view", "move-to-other-view",
];

fn not_greyed(ed: &Editor) -> Vec<String> {
    HELD65.iter().filter(|a| enabled(ed, a) != Some(false)).map(|a| a.to_string()).collect()
}

/// Tried anyway (as a shortcut would): each refused at once, the text unchanged.
fn try_all(ed: &Rc<Editor>, d: &Document) -> String {
    let c0 = d.buffer.char_count();
    let mut slow = vec![];
    let t0 = Instant::now();
    for a in HELD65 {
        let t = Instant::now();
        if *a == "reopen-encoding" {
            ed.actions.activate_action(a, Some(&"utf8".to_variant()));
        } else {
            run(ed, a);
        }
        let ms = t.elapsed().as_millis();
        if ms > 100 {
            slow.push(format!("{a} {ms} ms"));
        }
    }
    let q = dialog_heading(ed);
    close_dialogs(ed);
    format!("tried in {} ms, slow {slow:?}, chars changed {}, question {q:?}", t0.elapsed().as_millis(), d.buffer.char_count() != c0)
}

/// Issue #65: reopen with an encoding, save a copy, trim and save, replace in all
/// documents, indent, unindent, select all occurrences, spaces to tabs, undo the
/// last cursor, the hex view and moving to the other view are greyed while
/// "Alle ersetzen" or the undo of a big conversion runs – tried anyway they do
/// nothing at once – and enabled again afterwards.
fn held65() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        watch_pauses();
        W::Ms(100)
    }));
    open_fresh(&mut s, "r46-held-replace.txt".into());
    s.push_back(Box::new(|ed| {
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile", false);
        ed.replace_entry.set_text("Z");
        ed.replace_all(false);
        let ed2 = ed.clone();
        later(150, move || {
            let d = get("big");
            log(format!("replace at 150 ms: running {}, not greyed {:?}; {}", busy(), not_greyed(&ed2), try_all(&ed2, &d)));
        });
        W::Until(Box::new(|| !busy()), 600_000)
    }));
    s.push_back(Box::new(|ed| {
        let lg = take_log();
        let back: Vec<&&str> = HELD65.iter().filter(|a| enabled(ed, a) != Some(true)).collect();
        check("held65-during-replace-all", lg.contains("running true, not greyed []") && lg.contains("slow [], chars changed false, question None"), lg);
        check("held65-enabled-after-replace-all", back.is_empty(), format!("still greyed after: {back:?}"));
        W::Ms(300)
    }));
    open_fresh(&mut s, "r46-held-undo.txt".into());
    s.push_back(Box::new(|ed| {
        ed.set_eol(&get("big"), Eol::CrLf);
        W::Until(Box::new(|| !busy()), 600_000)
    }));
    s.push_back(Box::new(|ed| save_wait(ed, &get("big"))));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let ed2 = ed.clone();
        later(40, move || {
            let d = get("big");
            log(format!("undo at 40 ms: running {}, not greyed {:?}; {}", busy(), not_greyed(&ed2), try_all(&ed2, &d)));
        });
        run(ed, "undo");
        log(format!("after the undo: {}", what(&d)));
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let lg = take_log();
        let back: Vec<&&str> = HELD65.iter().filter(|a| enabled(ed, a) != Some(true)).collect();
        check("held65-during-big-undo", lg.contains("running true, not greyed []") && lg.contains("slow [], chars changed false, question None") && lg.contains("after the undo: ORIG"), lg);
        check("held65-enabled-after-big-undo", back.is_empty(), format!("still greyed after: {back:?}"));
        W::Ms(300)
    }));
    s
}

/// The limit of "multi-all" in KLADDE_R45_MB MB: KLADDE_R46_MULTIMS (450 ms by
/// default for the debug build and 4 MB; 3 s in 20 MB before issue #65).
fn multi_limit() -> u128 {
    std::env::var("KLADDE_R46_MULTIMS").ok().and_then(|v| v.parse().ok()).unwrap_or(450)
}

/// Issue #65: "Alle Vorkommen auswählen" in a big document: quick, and the same
/// places as before – every "Zeile", none in hidden lines.
fn multi65() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    open_fresh(&mut s, "r46-multi.txt".into());
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        // lines 11–20 hidden: their 10 places are left out
        let _ = d.hide_lines(10, 19);
        let b = &d.buffer;
        b.place_cursor(&b.start_iter());
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let t = Instant::now();
        run(ed, "multi-all");
        let ms = t.elapsed().as_millis();
        let (list, _) = crate::multicursor::ranges(&d.view, &d);
        let mut got: Vec<(i32, i32)> = list.iter().map(|r| (r.start(), r.end())).collect();
        got.sort();
        // the expected places: every "Zeile" (a whole word each), lines 11–20 left out
        let text = d.text();
        let mut want = vec![];
        let (mut chars, mut last, mut line) = (0i32, 0usize, 0i32);
        for (i, _) in text.match_indices("Zeile") {
            let between = &text[last..i];
            chars += between.chars().count() as i32;
            line += between.matches('\n').count() as i32;
            last = i;
            if !(10..=19).contains(&line) {
                want.push((chars, chars + 5));
            }
        }
        let same = got == want;
        check(
            "multi65-all-places-quickly",
            same && ms <= multi_limit(),
            format!("{} places selected in {ms} ms (limit {} ms); the same as expected {same} ({} expected)", got.len(), multi_limit(), want.len()),
        );
        W::Ms(500)
    }));
    s
}
