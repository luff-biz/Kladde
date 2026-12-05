// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 41 (Korrekturrunde U: the GitHub issues #42–#46)
//! in debug builds. The GUI parts run in the picture mode
//! (KLADDE_SCREENSHOT_ROUND41=<part>, tools/run-r41.sh inside tools/isolated.sh).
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
    eprintln!("kladde-r41: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn round41_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND41").unwrap_or_default();
    eprintln!("kladde-r41: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "insel" => insel(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            while let Some(d) = ed.window.visible_dialog() {
                d.force_close();
            }
            eprintln!("kladde-r41: done");
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ helpers

thread_local! {
    static TICK: Cell<Option<Instant>> = const { Cell::new(None) };
    static GAP: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static RSS0: Cell<u64> = const { Cell::new(0) };
    static ORIG: RefCell<String> = const { RefCell::new(String::new()) };
    static SEEN_RUNNING: Cell<bool> = const { Cell::new(false) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

/// The longest pause of the main loop since `reset` (a 10 ms timer notes the gaps).
fn watch_pauses() {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    TICK.with(|t| t.set(Some(Instant::now())));
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(last) = TICK.with(|t| t.replace(Some(now))) {
            GAP.with(|g| g.set(g.get().max(now - last)));
            if now - last > Duration::from_millis(100) {
                eprintln!("kladde-r41: (pause {} ms ending at {:.2}s)", (now - last).as_millis(), el());
            }
        }
        glib::ControlFlow::Continue
    });
}

fn reset() {
    TICK.with(|t| t.set(Some(Instant::now())));
    GAP.with(|g| g.set(Duration::ZERO));
    T0.with(|t| t.set(Some(Instant::now())));
    RSS0.with(|r| r.set(rss_mb()));
}

fn gap_ms() -> u128 {
    GAP.with(|g| g.get().as_millis())
}

fn el() -> f64 {
    T0.with(|t| t.get().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0))
}

pub(crate) fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|p| p * 4096 / 1024 / 1024).unwrap_or(0)
}

fn grown() -> i64 {
    rss_mb() as i64 - RSS0.with(|r| r.get()) as i64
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

/// A file of about `mb` MB with the lines of the audit.
fn make_file(name: &str, mb: usize) -> std::path::PathBuf {
    let p = crate::checks18::dir().join(name);
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(&p).unwrap());
    let (mut n, mut i) = (0usize, 0usize);
    while n < mb * 1024 * 1024 {
        let l = format!("Zeile {i:08} lorem ipsum dolor sit amet foo{} bar baz qux äöü\n", i % 97);
        n += l.len();
        f.write_all(l.as_bytes()).unwrap();
        i += 1;
    }
    p
}

fn open_big(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) -> W {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r41: open {key} ERR {e}"),
    });
    W::Until(Box::new(move || try_get(key).is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 1000)), 180_000)
}

/// Select all, "In Auswahl" on, regex "Zeile (\d+)" → "L$1", Replace All.
fn start_insel(ed: &Rc<Editor>, key: &str) {
    let d = get(key);
    ed.select_doc(&d);
    ORIG.with(|o| *o.borrow_mut() = d.text());
    let t = Instant::now();
    d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
    let t1 = t.elapsed().as_millis();
    ed.show_search(true);
    let t2 = t.elapsed().as_millis();
    ed.actions.change_action_state("search-in-selection", &true.to_variant());
    let t3 = t.elapsed().as_millis();
    bar(ed, "Zeile (\\d+)", true);
    let t4 = t.elapsed().as_millis();
    ed.replace_entry.set_text("L$1");
    eprintln!("kladde-r41: (set-up ms: select {t1} bar {t2} in-selection {t3} search {t4} replacement {})", t.elapsed().as_millis());
}

/// The count of the search bar is there (as when a person clicks "Alle ersetzen").
fn counted(ed: &Rc<Editor>) -> W {
    let ed = ed.clone();
    let t = Instant::now();
    W::Until(Box::new(move || t.elapsed() > Duration::from_millis(300) && ed.search_info.label().chars().any(|c| c.is_ascii_digit())), 120_000)
}

fn go_insel(ed: &Rc<Editor>, key: &str) {
    eprintln!("kladde-r41: (search info before: {:?})", ed.search_info.label());
    reset();
    ed.replace_all(false);
    SEEN_RUNNING.with(|s| s.set(crate::docreplace::running(&get(key))));
}

fn replaced_ok(key: &str) -> bool {
    let t = get(key).text();
    t.starts_with("L00000000 lorem") && !t.contains("Zeile ")
}

fn back_ok(key: &str) -> bool {
    ORIG.with(|o| get(key).text() == *o.borrow())
}

// ------------------------------------------------------------------ #43

/// Issue #43: "Alle ersetzen" with "In Auswahl" (the whole text selected,
/// regex "Zeile (\d+)" → "L$1"): 10 MB – its undo below 5 s and +300 MB, also
/// GTK's own undo/redo of the buffer; 50 MB – in the background (progress,
/// "Abbrechen"; the window answers: longest pause < 200 ms), below 5 s, its
/// undo below 5 s.
fn insel() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = make_file("r41-10mb.txt", 10);
        open_big(ed, "m10", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        start_insel(ed, "m10");
        counted(ed)
    }));
    s.push_back(Box::new(|ed| {
        go_insel(ed, "m10");
        W::Until(Box::new(|| !crate::docreplace::running(&get("m10"))), 300_000)
    }));
    s.push_back(Box::new(|ed| {
        let (t, g) = (el(), gap_ms());
        let bg = SEEN_RUNNING.with(|s| s.get());
        check(
            "43-in-selection-10mb-in-the-background",
            replaced_ok("m10") && bg && t < 5.0 && g < 200,
            format!("{t:.2}s longest pause {g} ms background={bg} correct={} rss={}", replaced_ok("m10"), rss_mb()),
        );
        reset();
        run(ed, "undo");
        let (t, m) = (el(), grown());
        check("43-undo-10mb-in-selection-under-5s-and-300mb", back_ok("m10") && t < 5.0 && m < 300, format!("{t:.2}s +{m} MB back={}", back_ok("m10")));
        // GTK's own way (Ctrl+Z of the text view goes there too)
        reset();
        get("m10").buffer.redo();
        let (t1, m1) = (el(), grown());
        let again = replaced_ok("m10");
        reset();
        get("m10").buffer.undo();
        let (t2, m2) = (el(), grown());
        check(
            "43-gtk-own-undo-redo-quiet",
            again && back_ok("m10") && t1 < 5.0 && t2 < 5.0 && m1 < 300 && m2 < 300,
            format!("redo {t1:.2}s +{m1} MB, undo {t2:.2}s +{m2} MB"),
        );
        let d = get("m10");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let p = make_file("r41-50mb.txt", 50);
        open_big(ed, "m50", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        start_insel(ed, "m50");
        counted(ed)
    }));
    s.push_back(Box::new(|ed| {
        go_insel(ed, "m50");
        W::Until(Box::new(|| !crate::docreplace::running(&get("m50"))), 600_000)
    }));
    s.push_back(Box::new(|ed| {
        let (t, g) = (el(), gap_ms());
        let bg = SEEN_RUNNING.with(|s| s.get());
        check(
            "43-in-selection-50mb-in-the-background-under-5s",
            replaced_ok("m50") && bg && t < 5.0 && g < 200,
            format!("{t:.2}s longest pause {g} ms background={bg} correct={} rss={}", replaced_ok("m50"), rss_mb()),
        );
        reset();
        run(ed, "undo");
        let (t, m) = (el(), grown());
        check("43-undo-50mb-in-selection-under-5s", back_ok("m50") && t < 5.0, format!("{t:.2}s +{m} MB"));
        let d = get("m50");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        for f in ["r41-10mb.txt", "r41-50mb.txt"] {
            let _ = std::fs::remove_file(crate::checks18::dir().join(f));
        }
        W::Ms(200)
    }));
    s
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}
