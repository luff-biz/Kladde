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
use crate::checks45::{answer, busy, close_asks, dialog_heading, enabled, later, log, open_fresh, open_key, save_wait, set_encoding, small, sp, take_log, text_is_disk, type_undo, user_type, what, CONV, ORIG};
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
        "sp66" => sp66(),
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

/// The limit of "multi-all" in KLADDE_R45_MB MB: KLADDE_R46_MULTIMS (1500 ms by
/// default for the debug build and 4 MB; issue #68 took the faster PCRE path out
/// again because it found other places than in small documents).
fn multi_limit() -> u128 {
    std::env::var("KLADDE_R46_MULTIMS").ok().and_then(|v| v.parse().ok()).unwrap_or(1500)
}

/// Issues #65/#68: "Alle Vorkommen auswählen" in a big document: within the limit,
/// and the same places as before – every "Zeile", none in hidden lines.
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

// ------------------------------------------------------------------ #66

fn wait_settled() -> W {
    W::Ms(1500)
}

/// Issue #66: an encoding (or BOM, or line ending of a text without breaks)
/// changed and changed back without an undo is unchanged again; with a changed
/// text it stays changed. Also "Als UTF-8 speichern" whose writing fails: the
/// encoding belongs to the save point then too.
fn sp66() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    open_key(&mut s, "a", small("r46-sp-a.txt", "eins\nzwei\n"));
    s.push_back(Box::new(|ed| {
        let d = get("a");
        set_encoding(ed, "utf16le");
        let a0 = sp(&d);
        set_encoding(ed, "utf8");
        let a1 = sp(&d);
        let back = !d.buffer.is_modified() && !d.unsaved();
        set_encoding(ed, "utf8bom");
        set_encoding(ed, "utf8");
        let bom = !d.buffer.is_modified();
        user_type(&d, "F");
        set_encoding(ed, "utf16le");
        set_encoding(ed, "utf8");
        let typed = d.buffer.is_modified();
        run(ed, "undo");
        let undone = !d.buffer.is_modified();
        let (asks, open) = close_asks(ed, &d);
        check(
            "sp66-encoding-there-and-back",
            back && bom && typed && undone && !asks && !open,
            format!("UTF-16 LE [{a0}]; UTF-8 again [{a1}]; BOM on and off unchanged {bom}; F typed, there and back still changed {typed}; F undone unchanged {undone}; closing asks {asks}"),
        );
        W::Ms(200)
    }));
    open_key(&mut s, "c", small("r46-sp-c.txt", "abc"));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        ed.set_eol(&d, Eol::Cr);
        let c0 = sp(&d);
        ed.set_eol(&d, Eol::Lf);
        check("sp66-eol-without-breaks-there-and-back", !d.buffer.is_modified() && !d.unsaved(), format!("CR [{c0}]; LF again [{}]", sp(&d)));
        W::Ms(200)
    }));
    // a big document: the comparison in a worker thread
    open_fresh(&mut s, "r46-sp-big.txt".into());
    s.push_back(Box::new(|ed| {
        set_encoding(ed, "utf16le");
        set_encoding(ed, "utf8");
        wait_settled()
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let st = sp(&d);
        let (asks, _) = close_asks(ed, &d);
        check("sp66-big-encoding-there-and-back", !d.buffer.is_modified() && !asks, format!("after 1.5 s [{st}]; closing asks {asks}"));
        W::Ms(200)
    }));
    // "Als UTF-8 speichern" (the text does not fit into the file's encoding) and
    // writing fails: Ctrl+Z back to the saved text keeps the document changed
    s.push_back(Box::new(|ed| {
        let dir = crate::checks18::dir().join("r46ro");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("latin.txt");
        std::fs::write(&p, b"abc \xe4\xf6\xfc\n").unwrap();
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("l", &d)
            }
        });
        W::Until(Box::new(|| try_get("l").is_some_and(|d| !d.loading.get())), 30_000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("l");
        ed.select_doc(&d);
        log(format!("opened as {:?}", d.encoding.get()));
        user_type(&d, "Ж");
        // the folder and the file read only: writing fails
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::checks18::dir().join("r46ro");
        let _ = std::fs::set_permissions(dir.join("latin.txt"), std::fs::Permissions::from_mode(0o444));
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555));
        crate::checks45::FLAG_SAVE.with(|f| f.set(-1));
        ed.save_doc(&d, |ok| crate::checks45::FLAG_SAVE.with(|f| f.set(ok as i32)));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        log(format!("question {:?}: {}", dialog_heading(ed), answer(ed, "utf8")));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("l");
        log(format!("after writing: saved {}, question {:?}", crate::checks45::FLAG_SAVE.with(|f| f.get()), dialog_heading(ed)));
        close_dialogs(ed);
        run(ed, "undo");
        let st = sp(&d);
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::checks18::dir().join("r46ro");
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::set_permissions(dir.join("latin.txt"), std::fs::Permissions::from_mode(0o644));
        let lg = take_log();
        check(
            "sp66-utf8-answer-write-failed-undo-stays-changed",
            d.buffer.is_modified() && d.unsaved() && d.encoding.get() == crate::textio::Enc::Utf8 && lg.contains("saved 0"),
            format!("Ж undone [{st}]; log: {lg}"),
        );
        W::Ms(200)
    }));
    s
}
