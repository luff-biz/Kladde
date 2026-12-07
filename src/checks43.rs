// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 43 (Korrekturrunde Y: the GitHub issues #55–#60), built
//! on the module of the audit before 0.3.1. KLADDE_SCREENSHOT_ROUND43=<part>,
//! tools/run-r43.sh inside tools/isolated.sh.
#![allow(dead_code, unused_imports, unused_variables)]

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

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r43: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}
fn note(s: impl AsRef<str>) {
    eprintln!("kladde-r43: ({})", s.as_ref());
}

thread_local! {
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static TICK: Cell<Option<Instant>> = const { Cell::new(None) };
    static GAP: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static BASE: RefCell<String> = const { RefCell::new(String::new()) };
    static ORIG: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PATH: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SAVED: Cell<i32> = const { Cell::new(-1) };
}

fn watch_pauses() {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    TICK.with(|t| t.set(Some(Instant::now())));
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(last) = TICK.with(|t| t.replace(Some(now))) {
            GAP.with(|g| g.set(g.get().max(now - last)));
        }
        glib::ControlFlow::Continue
    });
}
fn reset() {
    TICK.with(|t| t.set(Some(Instant::now())));
    GAP.with(|g| g.set(Duration::ZERO));
    T0.with(|t| t.set(Some(Instant::now())));
}
fn gap_ms() -> u128 {
    GAP.with(|g| g.get().as_millis())
}
fn el() -> f64 {
    T0.with(|t| t.get().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0))
}
fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}
fn bar(ed: &Rc<Editor>, text: &str, regex: bool) {
    let st = &ed.search_settings;
    st.set_case_sensitive(true);
    st.set_at_word_boundaries(false);
    st.set_regex_enabled(regex);
    st.set_wrap_around(true);
    ed.actions.change_action_state("search-extended", &false.to_variant());
    ed.search_entry.set_text(text);
    ed.apply_search_text();
}
fn open(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) -> W {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r43: open {key} ERR {e}"),
    });
    W::Until(Box::new(move || try_get(key).is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 100)), 180_000)
}
/// lines of the audit; every `crlf_every`-th line CRLF (0: all LF)
fn make(name: &str, mb: usize, crlf_every: usize) -> std::path::PathBuf {
    let p = crate::checks18::dir().join(name);
    let mut v = Vec::new();
    let mut i = 0usize;
    while v.len() < mb * 1024 * 1024 {
        v.extend_from_slice(format!("Zeile {i:08} lorem ipsum dolor sit amet foo{} bar baz qux äöü", i % 97).as_bytes());
        v.extend_from_slice(if crlf_every > 0 && i % crlf_every == 0 { b"\r\n" } else { b"\n" });
        i += 1;
    }
    std::fs::write(&p, &v).unwrap();
    ORIG.with(|o| *o.borrow_mut() = v);
    PATH.with(|x| *x.borrow_mut() = Some(p.clone()));
    p
}
fn same_as_base(d: &crate::document::Document) -> bool {
    BASE.with(|b| d.text() == *b.borrow())
}
/// as typed: one user action, no origin (the insert-text handler sees it as typing)
fn user_type(d: &crate::document::Document, text: &str, at_end: bool) {
    let b = &d.buffer;
    if at_end {
        b.place_cursor(&b.end_iter());
    } else {
        b.place_cursor(&b.start_iter());
    }
    b.begin_user_action();
    b.insert_interactive_at_cursor(text, true);
    b.end_user_action();
}
fn undo(ed: &Rc<Editor>) -> f64 {
    let t = Instant::now();
    run(ed, "undo");
    t.elapsed().as_secs_f64()
}
fn redo(ed: &Rc<Editor>) -> f64 {
    let t = Instant::now();
    run(ed, "redo");
    t.elapsed().as_secs_f64()
}
/// (issue #60: as a question before closing sees it – a comparison with the saved
/// text that a big document makes in a worker thread is made at once)
fn state(d: &crate::document::Document) -> String {
    let _ = d.unsaved();
    format!("undo {} redo {} modified {} chars {}", d.buffer.can_undo(), d.buffer.can_redo(), d.buffer.is_modified(), d.buffer.char_count())
}

pub fn round43_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND43").unwrap_or_default();
    eprintln!("kladde-r43: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "undo" => undo_part(),
        "redoempty" => redoempty_part(),
        "modflag" => modflag_part(),
        "modflag2" => modflag2_part(),
        "modsmall" => modsmall_part(),
        "eol" => eol_part(),
        "find" => find_part(),
        "gutter" => gutter_part(),
        "persist" => persist_part(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r43: done");
            crate::hold_screenshot(false);
        }),
    );
}

/// Replace All "Zeile (\d+)" → "L$1" started; waits until `pct` % (or done when pct > 100)
fn start_replace(s: &mut VecDeque<S>, pct: u32) {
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
                if pct > 100 {
                    return !crate::docreplace::running(&get("big"));
                }
                let l = ed.search_info.label();
                let at = l.trim_end_matches(" %").rsplit(' ').next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                (crate::docreplace::running(&get("big")) && l.ends_with('%') && at >= pct) || !crate::docreplace::running(&get("big"))
            }),
            300_000,
        )
    }));
    if pct <= 100 {
        s.push_back(Box::new(move |ed| {
            let d = get("big");
            note(format!("at cancel {pct}: label {:?} running {}", ed.search_info.label(), crate::docreplace::running(&d)));
            reset();
            crate::docreplace::cancel(&d);
            W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 300_000)
        }));
        s.push_back(Box::new(move |_ed| {
            let d = get("big");
            check(&format!("cancel-{pct}-text-as-before"), same_as_base(&d), format!("{}; longest pause {} ms, over after {:.2}s", state(&d), gap_ms(), el()));
            W::Ms(300)
        }));
    }
}

fn save_and_compare(s: &mut VecDeque<S>, tag: &'static str, expect: fn(&[u8]) -> Vec<u8>) {
    s.push_back(Box::new(|ed| {
        let d = get("big");
        SAVED.with(|x| x.set(-1));
        ed.save_doc(&d, |ok| SAVED.with(|x| x.set(ok as i32)));
        W::Until(Box::new(|| SAVED.with(|x| x.get()) >= 0), 120_000)
    }));
    s.push_back(Box::new(move |_ed| {
        let d = get("big");
        let p = PATH.with(|x| x.borrow().clone()).unwrap();
        let disk = std::fs::read(&p).unwrap_or_default();
        let want = ORIG.with(|o| expect(&o.borrow()));
        let crlf = |v: &[u8]| v.windows(2).filter(|w| w == b"\r\n").count();
        let first_diff = disk.iter().zip(want.iter()).position(|(a, b)| a != b);
        check(
            &format!("{tag}-saved-file-as-expected"),
            disk == want,
            format!("saved {}, disk {} bytes / expected {} bytes, CRLF {} / {}, first difference at {:?}, {}", SAVED.with(|x| x.get()), disk.len(), want.len(), crlf(&disk), crlf(&want), first_diff, state(&d)),
        );
        W::Ms(200)
    }));
}

/// #47/#53: mixed CRLF/LF 20 MB file; cancels at several points; undo/redo; full replacement; save.
fn undo_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let mb: usize = std::env::var("AX_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
        let p = make("ax-mixed.txt", mb, 3);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        BASE.with(|b| *b.borrow_mut() = d.text());
        let crlf = d.text().matches("\r\n").count();
        note(format!("opened: {} ; CRLF in buffer {crlf}, eol {:?}", state(&d), d.eol.get()));
        W::Ms(300)
    }));
    // (95, not 99: at 99 % the replacement was sometimes done before the cancel came)
    for pct in [1u32, 30, 70, 95] {
        start_replace(&mut s, pct);
    }
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let b0 = state(&d);
        let t = undo(ed);
        let a1 = same_as_base(&d);
        let b1 = state(&d);
        let t2 = redo(ed);
        let a2 = same_as_base(&d);
        check("after-4-cancels-undo-and-redo-change-nothing", a1 && a2 && !d.buffer.is_modified(), format!("before [{b0}]; after undo [{b1}] ({t:.2}s); after redo [{}] ({t2:.2}s)", state(&d)));
        W::Ms(300)
    }));
    save_and_compare(&mut s, "after-cancels", |o| o.to_vec());
    // X typed, a replacement to the end, undo, redo, Y typed after the redo
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        user_type(&d, "X", false);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(300)
    }));
    start_replace(&mut s, 200);
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let replaced = d.text().starts_with("XL00000000") && !d.text().contains("Zeile ");
        let st0 = state(&d);
        let t1 = undo(ed);
        let back = same_as_base(&d);
        let st1 = state(&d);
        let t2 = redo(ed);
        let again = d.text().starts_with("XL00000000") && !d.text().contains("Zeile ");
        check("done-replacement-one-undo-one-redo", replaced && back && again, format!("replaced {replaced} [{st0}] gap {} ms; undo back {back} ({t1:.2}s) [{st1}]; redo again {again} ({t2:.2}s) [{}]", gap_ms(), state(&d)));
        user_type(&d, "Y\n", true);
        let tt = d.text();
        note(format!("typed Y+newline at end, tail {:?}", &tt[tt.len().saturating_sub(12)..]));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        // undo until nothing is left; note each press
        let mut presses = Vec::new();
        for _ in 0..12 {
            if !d.buffer.can_undo() {
                break;
            }
            let before = d.text();
            let t = undo(ed);
            let after = d.text();
            let what = if after == before {
                "NOTHING".to_string()
            } else if before.ends_with("Y\n") && !after.ends_with("Y\n") {
                "Y".into()
            } else if !after.contains("Zeile ") {
                "?".into()
            } else if after.starts_with("XZeile") {
                "replacement".into()
            } else if before.starts_with('X') && !after.starts_with('X') {
                "X".into()
            } else {
                "other".into()
            };
            presses.push(format!("{what} {t:.2}s"));
            drop(before);
        }
        let ok = presses.len() == 3 && !presses.iter().any(|p| p.starts_with("NOTHING"));
        check("undo-all-every-press-a-real-step", ok, format!("presses {presses:?}; then [{}]", state(&d)));
        let mut rp = Vec::new();
        for _ in 0..12 {
            if !d.buffer.can_redo() {
                break;
            }
            let before = d.text();
            let t = redo(ed);
            rp.push(format!("{} {t:.2}s", if d.text() == before { "NOTHING" } else { "changed" }));
        }
        let ok = rp.len() == 3 && !rp.iter().any(|p| p.starts_with("NOTHING"));
        check("redo-all-every-press-a-real-step", ok, format!("presses {rp:?}; then [{}]", state(&d)));
        W::Ms(300)
    }));
    save_and_compare(&mut s, "after-replace-undo-redo", |o| {
        let t = String::from_utf8(o.to_vec()).unwrap();
        format!("X{}Y\n", t.replace("Zeile ", "L")).into_bytes()
    });
    s
}

/// #47: empty step left on the redo side; the modified flag after undo/redo
fn redoempty_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make("ax-re.txt", 8, 0);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        user_type(&d, "X", false);
        BASE.with(|b| *b.borrow_mut() = d.text());
        SAVED.with(|x| x.set(-1));
        ed.save_doc(&d, |ok| SAVED.with(|x| x.set(ok as i32)));
        W::Until(Box::new(|| SAVED.with(|x| x.get()) >= 0), 60_000)
    }));
    // (a moment after saving, as a person needs one – issue #60: the checksum of
    // the saved text of a big document is made in a worker thread meanwhile)
    s.push_back(Box::new(|_ed| W::Ms(500)));
    s.push_back(Box::new(|_ed| {
        note(format!("saved with X: {}", state(&get("big"))));
        W::Ms(200)
    }));
    start_replace(&mut s, 50);
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let s0 = state(&d);
        let t1 = undo(ed);
        let x_gone = !d.text().starts_with('X');
        let s1 = state(&d);
        let t2 = redo(ed);
        let x_back = same_as_base(&d);
        let s2 = state(&d);
        let cur = d.cursor_iter().offset();
        let before = d.text();
        let t3 = redo(ed);
        let nothing = d.text() == before;
        let s3 = state(&d);
        check(
            "redo-side-no-empty-step-after-cancel",
            x_gone && x_back && !s2.contains("redo true"),
            format!("after cancel [{s0}]; undo X gone {x_gone} [{s1}]; redo X back {x_back} [{s2}] cursor {cur}; second redo changed nothing {nothing} [{s3}] cursor {}", d.cursor_iter().offset()),
        );
        check("modified-flag-after-redo-matches-disk", x_back && !s2.contains("modified true"), format!("text equals the saved file {x_back}, after redo [{s2}]"));
        W::Ms(200)
    }));
    s
}


/// the modified flag after save + undo across a replacement (with and without a cancelled one before)
fn modflag_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make("ax-mod.txt", 8, 0);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(200)
    }));
    if std::env::var("AX_WITH_CANCEL").is_ok() {
        start_replace(&mut s, 30);
    }
    start_replace(&mut s, 200);
    s.push_back(Box::new(|ed| {
        let d = get("big");
        note(format!("replaced: {}", state(&d)));
        SAVED.with(|x| x.set(-1));
        ed.save_doc(&d, |ok| SAVED.with(|x| x.set(ok as i32)));
        W::Until(Box::new(|| SAVED.with(|x| x.get()) >= 0), 60_000)
    }));
    // (a moment after saving, as a person needs one – issue #60: the checksum of
    // the saved text of a big document is made in a worker thread meanwhile)
    s.push_back(Box::new(|_ed| W::Ms(500)));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let p = PATH.with(|x| x.borrow().clone()).unwrap();
        let disk_is = |d: &crate::document::Document| std::fs::read_to_string(&p).map(|t| t == d.text()).unwrap_or(false);
        let mut log = vec![format!("saved: {} text==disk {}", state(&d), disk_is(&d))];
        let mut bad = 0;
        for i in 0..4 {
            if !d.buffer.can_undo() { break; }
            undo(ed);
            let same = disk_is(&d);
            if d.unsaved() == same { bad += 1; }
            log.push(format!("undo {}: {} text==disk {}", i + 1, state(&d), same));
        }
        for i in 0..4 {
            if !d.buffer.can_redo() { break; }
            redo(ed);
            let same = disk_is(&d);
            if d.unsaved() == same { bad += 1; }
            log.push(format!("redo {}: {} text==disk {}", i + 1, state(&d), same));
        }
        check("modified-flag-always-matches-disk", bad == 0, log.join(" | "));
        W::Ms(200)
    }));
    s
}


/// the sequence of the undo part: three cancels, a replacement to the end, undo, redo, save, X, Y; undo to the bottom
fn modflag2_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make("ax-mod2.txt", 8, 3);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        BASE.with(|b| *b.borrow_mut() = d.text());
        W::Ms(200)
    }));
    let n: usize = std::env::var("AX_CANCELS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    for pct in [5u32, 30, 60].into_iter().take(n) {
        start_replace(&mut s, pct);
    }
    start_replace(&mut s, 200);
    s.push_back(Box::new(|ed| {
        let d = get("big");
        if std::env::var("AX_UNDO_REDO").is_ok() {
            undo(ed);
            redo(ed);
        }
        note(format!("before save: {}", state(&d)));
        SAVED.with(|x| x.set(-1));
        ed.save_doc(&d, |ok| SAVED.with(|x| x.set(ok as i32)));
        W::Until(Box::new(|| SAVED.with(|x| x.get()) >= 0), 60_000)
    }));
    // (a moment after saving, as a person needs one – issue #60: the checksum of
    // the saved text of a big document is made in a worker thread meanwhile)
    s.push_back(Box::new(|_ed| W::Ms(500)));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        user_type(&d, "X", false);
        user_type(&d, "Y\n", true);
        let p = PATH.with(|x| x.borrow().clone()).unwrap();
        let disk_is = |d: &crate::document::Document| std::fs::read_to_string(&p).map(|t| t == d.text()).unwrap_or(false);
        let mut log = vec![format!("after X, Y: {} text==disk {}", state(&d), disk_is(&d))];
        let mut bad = 0;
        for i in 0..8 {
            if !d.buffer.can_undo() { break; }
            let before = d.text();
            undo(ed);
            let same = disk_is(&d);
            if d.unsaved() == same { bad += 1; }
            log.push(format!("undo {}{}: {} text==disk {}", i + 1, if d.text() == before { " (NOTHING)" } else { "" }, state(&d), same));
        }
        check("modified-flag-matches-disk-down-to-the-bottom", bad == 0, log.join(" | "));
        W::Ms(200)
    }));
    s
}


/// the modified flag in a small file: A typed, saved, B typed, undo B, undo A
fn modsmall_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = crate::checks18::dir().join("ax-small.txt");
        std::fs::write(&p, "eins zwei drei vier\n".repeat(20)).unwrap();
        PATH.with(|x| *x.borrow_mut() = Some(p.clone()));
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        ed.select_doc(&d);
        d.buffer.place_cursor(&d.buffer.start_iter());
        d.buffer.begin_user_action();
        d.buffer.insert_interactive_at_cursor("A ", true);
        d.buffer.end_user_action();
        SAVED.with(|x| x.set(-1));
        ed.save_doc(&d, |ok| SAVED.with(|x| x.set(ok as i32)));
        W::Until(Box::new(|| SAVED.with(|x| x.get()) >= 0), 60_000)
    }));
    // (a moment after saving, as a person needs one – issue #60: the checksum of
    // the saved text of a big document is made in a worker thread meanwhile)
    s.push_back(Box::new(|_ed| W::Ms(500)));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        user_type(&d, "B\n", true);
        let p = PATH.with(|x| x.borrow().clone()).unwrap();
        let disk_is = |d: &crate::document::Document| std::fs::read_to_string(&p).map(|t| t == d.text()).unwrap_or(false);
        let mut log = vec![format!("after B: {} text==disk {}", state(&d), disk_is(&d))];
        let mut bad = 0;
        for i in 0..2 {
            undo(ed);
            let same = disk_is(&d);
            if d.unsaved() == same { bad += 1; }
            log.push(format!("undo {}: {} text==disk {} {:?}", i + 1, state(&d), same, d.text()));
        }
        check("small-modified-flag-matches-disk", bad == 0, log.join(" | "));
        W::Ms(200)
    }));
    s
}

/// #53: the line ending follow after undo in big documents
fn eol_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        // (3 MB – over 2 million characters, the big-document way: the undo history
        // of converting 6 MB took about 1.5 GB in every version, the limit of the
        // memory guard)
        let p = make("ax-eol.txt", 3, 0);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        ed.set_eol(&d, Eol::CrLf);
        // (issue #61: a big document is converted in the background)
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 600_000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        note(format!("converted: eol {:?}, CRLF {}", d.eol.get(), d.text().matches("\r\n").count()));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let t = undo(ed);
        note(format!("undo {t:.2}s, eol right after {:?}", get("big").eol.get()));
        W::Ms(2500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        check("eol-follows-undo-after-a-pause", d.eol.get() == Eol::Lf, format!("eol {:?}, CRLF {}", d.eol.get(), d.text().matches("\r\n").count()));
        ed.set_eol(&d, Eol::CrLf);
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 600_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let t = undo(ed);
        let eol_now = d.eol.get();
        // Enter right after Ctrl+Z
        user_type(&d, "neu\n", true);
        let tail = d.text();
        let tail: String = tail.chars().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
        note(format!("undo {t:.2}s; eol right after undo {eol_now:?}; typed line ends {tail:?}"));
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let txt = d.text();
        let crlf = txt.matches("\r\n").count();
        check("eol-follows-undo-when-typing-at-once", d.eol.get() == Eol::Lf && crlf == 0, format!("eol 2.5 s later {:?}; CRLF in text {crlf}", d.eol.get()));
        user_type(&d, "zwei\n", true);
        let txt = d.text();
        check("eol-next-enter-is-lf", !txt.ends_with("\r\n"), format!("ends {:?}", txt.chars().rev().take(7).collect::<String>()));
        W::Ms(200)
    }));
    s
}

/// Issue #59: the longest pause allowed while searching – KLADDE_R43_MAXPAUSE
/// (ms), 200 by default (the debug build of the regression); 100 in the
/// optimised build.
fn max_pause() -> u128 {
    std::env::var("KLADDE_R43_MAXPAUSE").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
}

fn find_wait(ed: &Rc<Editor>) -> W {
    let ed = ed.clone();
    W::Until(Box::new(move || ed.search_info.label().contains(" von ")), 60_000)
}

/// #48: search in a big file near its end; "x von N"
fn find_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let mb: usize = std::env::var("AX_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(50);
        let p = make("ax-find.txt", mb, 2);
        open(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        d.buffer.place_cursor(&d.buffer.iter_at_offset(d.buffer.char_count() - 300));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        reset();
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile (\\d+)", true);
        find_wait(ed)
    }));
    let verify = |tag: &'static str| -> S {
        Box::new(move |ed: &Rc<Editor>| {
            let d = get("big");
            let g = gap_ms();
            let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset(), a.line()));
            let label = ed.search_info.label().to_string();
            let x: i64 = label.split(' ').next().and_then(|v| v.parse().ok()).unwrap_or(-1);
            let want = sel.map(|(_, _, l)| l as i64 + 1).unwrap_or(-2);
            let n = d.buffer.line_count() as i64 - 1;
            check(&format!("{tag}-label-is-the-place-of-the-match"), x == want && label.ends_with(&format!("von {n}")) && g < max_pause(), format!("label {label:?}, selection {sel:?} (line+1 = {want}), lines {n}, longest pause {g} ms, {:.2}s", el()));
            W::Ms(100)
        })
    };
    s.push_back(verify("near-end-forward"));
    s.push_back(Box::new(|ed| {
        reset();
        run(ed, "find-previous");
        find_wait(ed)
    }));
    s.push_back(verify("near-end-backward"));
    s.push_back(Box::new(|ed| {
        reset();
        run(ed, "find-next");
        run(ed, "find-next");
        find_wait(ed)
    }));
    s.push_back(verify("forward-twice"));
    // backward from near the start
    s.push_back(Box::new(|ed| {
        let d = get("big");
        d.buffer.place_cursor(&d.buffer.iter_at_line(5).unwrap());
        reset();
        run(ed, "find-previous");
        find_wait(ed)
    }));
    s.push_back(verify("near-start-backward"));
    // the wrap from the last match to the first
    s.push_back(Box::new(|ed| {
        let d = get("big");
        d.buffer.place_cursor(&d.buffer.end_iter());
        reset();
        run(ed, "find-next");
        find_wait(ed)
    }));
    s.push_back(verify("wrap-at-end"));
    // a text that is not there: the pause
    s.push_back(Box::new(|ed| {
        let d = get("big");
        d.buffer.place_cursor(&d.buffer.iter_at_offset(d.buffer.char_count() / 2));
        reset();
        bar(ed, "nirgendwo\\d", true);
        W::Ms(3000)
    }));
    s.push_back(Box::new(|ed| {
        check("59-not-found-while-typing-keeps-the-window-answering", gap_ms() < max_pause(), format!("longest pause {} ms, label {:?}, limit {} ms", gap_ms(), ed.search_info.label(), max_pause()));
        reset();
        run(ed, "find-next");
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        check("59-not-found-find-next-keeps-the-window-answering", gap_ms() < max_pause(), format!("longest pause {} ms, limit {} ms", gap_ms(), max_pause()));
        reset();
        run(ed, "find-previous");
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        check("59-not-found-find-previous-keeps-the-window-answering", gap_ms() < max_pause(), format!("longest pause {} ms, limit {} ms", gap_ms(), max_pause()));
        // \A and a lookbehind: from the start of a line in the middle
        let d = get("big");
        d.buffer.place_cursor(&d.buffer.iter_at_line(1000).unwrap());
        bar(ed, "\\AZeile", true);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let sel = d.buffer.selection_bounds().map(|(a, b)| (a.line(), a.offset(), b.offset()));
        check("anchor-A-only-at-the-start-of-the-text", sel.is_some_and(|(l, _, _)| l == 0), format!("\\AZeile from line 1000 selected {sel:?}, label {:?}", ed.search_info.label()));
        d.buffer.place_cursor(&d.buffer.iter_at_line(1000).unwrap());
        bar(ed, "(?<=\\n)Zeile 0000100", true);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let sel = d.buffer.selection_bounds().map(|(a, b)| (a.line(), a.offset(), b.offset()));
        check("lookbehind-at-the-cursor-line", sel.is_some_and(|(l, _, _)| l == 1000), format!("(?<=\\n)Zeile 0000100 from the start of line 1000 selected {sel:?}, label {:?}", ed.search_info.label()));
        W::Ms(100)
    }));
    s
}

/// #51: bookmark + hidden lines + comparison in one line, clicks
fn gutter_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let text: String = (1..=40).map(|i| format!("Zeile {i}\n")).collect();
        let d = doc(ed, &text, Eol::Lf);
        put("g", &d);
        ed.select_doc(&d);
        // bookmark on line 4 (index 3) and 10 (index 9)
        d.toggle_bookmark(3);
        d.toggle_bookmark(9);
        // lines 5..7 hidden: marker on line index 3
        let _ = d.hide_lines(4, 6);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        // issue #57: the marker of the hidden block with the bookmark's badge on it
        let m3 = crate::folding::marks_for_line(&d, 3);
        let col = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| w.width());
        check("57-bookmark-on-the-marker-line-is-visible", m3 == (Some("view-reveal-symbolic"), true) && col == Some(16), format!("line 4 (bookmark, marker line of the hidden block): symbol and badge {m3:?}, column {col:?} px"));
        // comparison: line 10 changed (bookmarked)
        let t2 = d.text().replacen("Zeile 10\n", "Zeile zehn\n", 1);
        let o = doc(ed, &t2, Eol::Lf);
        put("o", &o);
        crate::compareui::start(ed, &d, &o, false);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let m9 = crate::folding::marks_for_line(&d, 9);
        check("57-bookmark-on-a-compared-line-is-visible", m9 == (Some("document-edit-symbolic"), true), format!("line 10 (bookmark, changed in the comparison): symbol and badge {m9:?}"));
        // click on the compared line: bookmark toggled but the symbol stays the same
        if let Some(m) = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).into_iter().next().and_then(|m| m.downcast::<sourceview5::GutterRenderer>().ok()) {
            let it = d.buffer.iter_at_line(9).unwrap();
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            let after = crate::folding::marks_for_line(&d, 9);
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            let again = crate::folding::marks_for_line(&d, 9);
            check("57-click-on-a-compared-line-changes-what-shows", after == (Some("document-edit-symbolic"), false) && again == (Some("document-edit-symbolic"), true), format!("after a click {after:?}, after a second {again:?}"));
            // click on the marker line (bookmark + hidden block)
            let it = d.buffer.iter_at_line(3).unwrap();
            sourceview5::prelude::GutterRendererExt::activate(&m, &it, &gtk::gdk::Rectangle::new(0, 0, 16, 16), 1, gtk::gdk::ModifierType::empty(), 1);
            let shown = d.hidden_blocks().is_empty();
            let bm = d.bookmark_lines().contains(&3);
            check("click-on-marker-line-reveals-and-keeps-bookmark", shown && bm, format!("block shown {shown}, bookmark kept {bm}"));
            let _ = d.hide_lines(4, 6);
        }
        // the setting off while comparing, then the comparison ends
        ed.actions.change_action_state("bookmark-margin", &false.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let col = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| w.is_visible());
        note(format!("setting off while comparing + hidden lines: column visible {col:?}"));
        run(ed, "compare-end");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let col = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| w.is_visible());
        check("after-compare-end-column-stays-for-hidden-lines", col == Some(true), format!("column visible {col:?}, hidden blocks {:?}", d.hidden_blocks()));
        run(ed, "show-all-lines");
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let col = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| w.is_visible());
        let w = sourceview5::prelude::ViewExt::gutter(&d.view, gtk::TextWindowType::Left).width();
        check("no-hidden-lines-setting-off-column-gone", col == Some(false), format!("column visible {col:?}, gutter {w} px"));
        // F8 with the setting off, then hidden lines: second view gets the column too
        run(ed, "clone-view");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let _ = d.hide_lines(20, 22);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let main = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| (w.is_visible(), w.width()));
        let second = d.clone_view_widget().and_then(|v| crate::folding::gutter_parts(&v, crate::folding::MARKS_CLASS).first().map(|w| (w.is_visible(), w.width())));
        let gw = d.clone_view_widget().map(|v| sourceview5::prelude::ViewExt::gutter(&v, gtk::TextWindowType::Left).width());
        check("second-view-column-follows-hidden-lines", main.is_some_and(|m| m.0) && second.is_some_and(|m| m.0), format!("main {main:?}, second {second:?}, second gutter {gw:?} px, main gutter {} px", sourceview5::prelude::ViewExt::gutter(&d.view, gtk::TextWindowType::Left).width()));
        ed.actions.change_action_state("bookmark-margin", &true.to_variant());
        // picture: bookmark + hidden + compare
        let _ = d.hide_lines(4, 6);
        let o = get("o");
        crate::compareui::start(ed, &d, &o, false);
        W::Diff
    }));
    s
}

/// #51: the setting survives a restart (settings.json in the run's own config folder)
fn persist_part() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        ed.actions.change_action_state("bookmark-margin", &false.to_variant());
        let v = ed.settings.borrow().show_bookmark_margin;
        ed.settings.borrow().save();
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let dir = glib::user_config_dir().join("kladde");
        let txt = std::fs::read_to_string(dir.join("settings.json")).unwrap_or_default();
        let has = txt.contains("\"show_bookmark_margin\": false") || txt.contains("\"show_bookmark_margin\":false");
        let back = crate::settings::Settings::load();
        check("setting-written-and-read-back", has && !back.show_bookmark_margin, format!("in settings.json {has}, loaded {}", back.show_bookmark_margin));
        // a fresh editor state from these settings: action state and the column of a new tab
        *ed.settings.borrow_mut() = back;
        ed.apply_settings_to_all();
        let d = ed.new_document();
        ed.select_doc(&d);
        put("p", &d);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("p");
        let col = crate::folding::gutter_parts(&d.view, crate::folding::MARKS_CLASS).first().map(|w| w.is_visible());
        let st = ed.actions.lookup_action("bookmark-margin").and_then(|a| a.state()).and_then(|v| v.get::<bool>());
        check("restart-state-menu-and-column", col == Some(false) && st == Some(false), format!("column {col:?}, action state {st:?}"));
        W::Ms(100)
    }));
    s
}
