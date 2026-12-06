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
        "restart44" => restart44(),
        "cancel45" => cancel45(),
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
pub(crate) fn watch_pauses() {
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

pub(crate) fn reset() {
    TICK.with(|t| t.set(Some(Instant::now())));
    GAP.with(|g| g.set(Duration::ZERO));
    T0.with(|t| t.set(Some(Instant::now())));
    RSS0.with(|r| r.set(rss_mb()));
}

pub(crate) fn gap_ms() -> u128 {
    GAP.with(|g| g.get().as_millis())
}

pub(crate) fn el() -> f64 {
    T0.with(|t| t.get().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0))
}

pub(crate) fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|p| p * 4096 / 1024 / 1024).unwrap_or(0)
}

fn grown() -> i64 {
    rss_mb() as i64 - RSS0.with(|r| r.get()) as i64
}

pub(crate) fn bar(ed: &Rc<Editor>, text: &str, regex: bool) {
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
pub(crate) fn make_file(name: &str, mb: usize) -> std::path::PathBuf {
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

pub(crate) fn open_big(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) -> W {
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

pub(crate) fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

// ------------------------------------------------------------------ #44

fn press_update() -> bool {
    match crate::updates::toast() {
        Some(t) => {
            t.emit_by_name::<()>("button-clicked", &[]);
            true
        }
        None => false,
    }
}

fn update_title() -> String {
    crate::updates::toast().and_then(|t| t.title()).map(|t| t.to_string()).unwrap_or_default()
}

/// The calls the mock portal saw (tools/mock-flatpak-portal.py, MOCK_PORTAL_LOG).
fn portal_calls() -> String {
    std::env::var("MOCK_PORTAL_LOG").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default()
}

fn spawned() -> bool {
    portal_calls().lines().any(|l| l.starts_with("Spawn"))
}

fn dialog_heading(ed: &Editor) -> String {
    ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()).and_then(|a| a.heading()).map(|h| h.to_string()).unwrap_or_default()
}

fn answer(ed: &Editor, id: &str) -> bool {
    match ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()) {
        Some(a) => {
            a.emit_by_name::<()>("response", &[&id]);
            a.force_close();
            true
        }
        None => false,
    }
}

/// Issue #44 (with tools/mock-flatpak-portal.py, scenario "restart44" of
/// tools/run-r40.sh): "Neu starten" after an update asks the questions of
/// ending the program first – an unsaved hex window; "Abbrechen" keeps the
/// program and offers the restart again. A running "Alle ersetzen" (50 MB) is
/// cancelled and finished before the session is written; then the portal
/// starts the new version (run-r40.sh checks the call and the session: no
/// half-replaced text).
fn restart44() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| W::Until(Box::new(|| crate::updates::state() == crate::updates::State::Available), 10_000)));
    s.push_back(Box::new(|_ed| {
        press_update();
        W::Until(Box::new(|| crate::updates::state() == crate::updates::State::Done), 10_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "Hallo Welt\n", Eol::Lf);
        put("h", &d);
        ed.select_doc(&d);
        run(ed, "hex-view");
        W::Ms(400)
    }));
    s.push_back(Box::new(|_ed| {
        let h = crate::hexview::last().unwrap();
        h.set_cursor(0);
        h.put(b'h');
        eprintln!("kladde-r41: (hex modified {}; pressing \"Neu starten\")", h.modified.get());
        press_update();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let head = dialog_heading(ed);
        let sp = spawned();
        check(
            "44-restart-asks-about-the-unsaved-hex-window-first",
            head == crate::i18n::t("Änderungen der Hex-Ansicht speichern?") && !sp,
            format!("dialog {head:?}, portal Spawn already {sp}, state {:?}", crate::updates::state()),
        );
        answer(ed, "cancel");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let st = crate::updates::state();
        let t = update_title();
        check(
            "44-cancel-keeps-the-program-and-offers-the-restart-again",
            st == crate::updates::State::Done && t == crate::i18n::t("Kladde++ wurde aktualisiert") && !spawned() && crate::hexview::unsaved(None).len() == 1,
            format!("{st:?} {t:?} spawned {}", spawned()),
        );
        let p = make_file("r41-restart.txt", 50);
        open_big(ed, "big", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile (\\d+)", true);
        ed.replace_entry.set_text("L$1");
        ed.replace_all(false);
        // until pieces of it are in the text
        let ed = ed.clone();
        W::Until(
            Box::new(move || {
                let l = ed.search_info.label();
                crate::docreplace::running(&get("big")) && l.ends_with('%') && !l.ends_with(" 0 %")
            }),
            120_000,
        )
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        eprintln!("kladde-r41: (replacing: {:?}, running {}; pressing \"Neu starten\", hex: \"Verwerfen\")", ed.search_info.label(), crate::docreplace::running(&d));
        press_update();
        let head = dialog_heading(ed);
        let answered = answer(ed, "discard");
        eprintln!("kladde-r41: (dialog {head:?} answered {answered}; running {})", crate::docreplace::running(&d));
        // the program ends after the portal's answer (run-r40.sh checks the rest)
        W::Ms(15_000)
    }));
    s.push_back(Box::new(|_ed| {
        check("44-restart-ends-this-run", false, format!("still running: {:?} spawned {}", crate::updates::state(), spawned()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ #45

/// A shown (mapped) label below `w` whose text contains `t`.
fn shown_label(w: &gtk::Widget, t: &str) -> bool {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        if l.is_mapped() && l.text().contains(t) {
            return true;
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if shown_label(&x, t) {
            return true;
        }
        c = x.next_sibling();
    }
    false
}

fn find_named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(f) = find_named(&x, name) {
            return Some(f);
        }
        c = x.next_sibling();
    }
    None
}

const BEFORE45: &str = "VORHER-45 ";

/// Issue #45: "Abbrechen" of a running "Alle ersetzen" (50 MB) is in sight
/// although another message without time limit came first (like the update
/// notice): the message of the replacement shows, and the search bar has the
/// button. After a cancel the step is dropped: the text and its "modified"
/// state are as before, redo brings nothing back, undo goes to the step before
/// the replacement (a small edit), redo to it again – and no further.
fn cancel45() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = make_file("r41-cancel.txt", 50);
        open_big(ed, "c", &p)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("c");
        ed.select_doc(&d);
        // a small step of its own before the replacement
        d.buffer.begin_user_action();
        d.buffer.insert(&mut d.buffer.start_iter(), BEFORE45);
        d.buffer.end_user_action();
        ORIG.with(|o| *o.borrow_mut() = d.text());
        // another message without time limit first
        ed.toasts.add_toast(adw::Toast::builder().title("ANDERE-MELDUNG-45").timeout(0).build());
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile (\\d+)", true);
        ed.replace_entry.set_text("L$1");
        ed.replace_all(false);
        let ed = ed.clone();
        W::Until(
            Box::new(move || {
                let l = ed.search_info.label();
                crate::docreplace::running(&get("c")) && l.ends_with('%') && !l.ends_with(" 0 %")
            }),
            120_000,
        )
    }));
    s.push_back(Box::new(|_ed| W::Ms(300)));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let toast_seen = shown_label(ed.toasts.upcast_ref(), "Ersetzen in");
        let button = find_named(ed.window.upcast_ref(), "kladde-replace-cancel");
        let button_seen = button.as_ref().is_some_and(|b| b.is_mapped());
        check(
            "45-cancel-in-sight-although-another-message-came-first",
            toast_seen && button_seen,
            format!("message of the replacement shown {toast_seen}, button in the search bar {button_seen}, running {}", crate::docreplace::running(&d)),
        );
        // cancel with the search bar's button (or the message's, without it)
        match button {
            Some(b) => {
                b.downcast::<gtk::Button>().unwrap().emit_clicked();
            }
            None => crate::docreplace::cancel(&d),
        }
        W::Until(Box::new(|| !crate::docreplace::running(&get("c"))), 120_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let same = back_ok("c");
        let modified = d.buffer.is_modified();
        let gone = find_named(ed.window.upcast_ref(), "kladde-replace-cancel").is_none();
        check("45-cancel-leaves-the-text", same && gone, format!("unchanged {same}, button gone {gone}, modified {modified}"));
        // redo: nothing comes back
        let t = Instant::now();
        run(ed, "redo");
        let after_redo = back_ok("c");
        check("45-redo-after-cancel-brings-nothing-back", after_redo, format!("unchanged after redo {after_redo} ({:.2}s)", t.elapsed().as_secs_f64()));
        // undo: the small step before goes (the empty step is passed over)
        let t = Instant::now();
        run(ed, "undo");
        let text = d.text();
        let undone = text.starts_with("Zeile 00000000") && !text.contains(BEFORE45);
        drop(text);
        let t1 = t.elapsed().as_secs_f64();
        run(ed, "redo");
        let redone = back_ok("c");
        run(ed, "redo");
        let still = back_ok("c");
        check(
            "45-undo-redo-pass-over-the-dropped-step",
            undone && redone && still,
            format!("undo removed the step before {undone} ({t1:.2}s), redo brought it back {redone}, a second redo changed nothing {still}"),
        );
        // a second cancel right after the first: two empty steps in a row
        ed.replace_all(false);
        let ed = ed.clone();
        W::Until(
            Box::new(move || {
                let l = ed.search_info.label();
                crate::docreplace::running(&get("c")) && l.ends_with('%') && !l.ends_with(" 0 %")
            }),
            120_000,
        )
    }));
    s.push_back(Box::new(|_ed| {
        crate::docreplace::cancel(&get("c"));
        W::Until(Box::new(|| !crate::docreplace::running(&get("c"))), 120_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let same = back_ok("c");
        run(ed, "undo");
        let text = d.text();
        let undone = text.starts_with("Zeile 00000000") && !text.contains(BEFORE45);
        drop(text);
        run(ed, "redo");
        let redone = back_ok("c");
        run(ed, "redo");
        let still = back_ok("c");
        check(
            "45-two-cancels-in-a-row-passed-over",
            same && undone && redone && still,
            format!("unchanged {same}, one undo removed the step before {undone}, redo brought it back {redone}, a second redo changed nothing {still}"),
        );
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r41-cancel.txt"));
        W::Ms(200)
    }));
    s
}
