// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 45 (Korrekturrunde AA: the GitHub issues #62–#64,
//! after the audit before 0.3.1). KLADDE_SCREENSHOT_ROUND45=<part>,
//! tools/run-r45.sh inside tools/isolated.sh. The size of the big file:
//! KLADDE_R45_MB (4 by default – the debug build under the 1.5 GB memory guard).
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
use crate::document::Document;
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r45: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub(crate) fn note(s: impl AsRef<str>) {
    eprintln!("kladde-r45: ({})", s.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
    pub(crate) static ORIG: RefCell<String> = const { RefCell::new(String::new()) };
    pub(crate) static CONV: RefCell<String> = const { RefCell::new(String::new()) };
    pub(crate) static REPL: RefCell<String> = const { RefCell::new(String::new()) };
    pub(crate) static FLAG_SAVE: Cell<i32> = const { Cell::new(-1) };
    pub(crate) static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static FLAG: Cell<i32> = const { Cell::new(-1) };
    /// what the reload attempt answered: -1 nothing yet, 0 refused, 1 done
    static RELOADED: Cell<i32> = const { Cell::new(-1) };
    static LOADING_SEEN: Cell<bool> = const { Cell::new(false) };
}

pub fn round45_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    // (the parts run longer than the 140 s one hold gives)
    glib::timeout_add_local(Duration::from_secs(60), || {
        if DONE.with(|d| d.get()) {
            return glib::ControlFlow::Break;
        }
        crate::hold_screenshot(true);
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND45").unwrap_or_default();
    eprintln!("kladde-r45: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "reload62" => reload62(),
        "savepoint63" => savepoint63(),
        "busy64" => busy64(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r45: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ helpers

pub(crate) fn mb() -> usize {
    std::env::var("KLADDE_R45_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(4)
}

pub(crate) fn log(s: impl AsRef<str>) {
    LOG.with(|l| l.borrow_mut().push(s.as_ref().to_string()));
}

pub(crate) fn take_log() -> String {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()).join(" | "))
}

pub(crate) fn busy() -> bool {
    try_get("big").is_some_and(|d| crate::docreplace::running(&d))
}

pub(crate) fn disk(d: &Document) -> Option<Vec<u8>> {
    d.file.borrow().as_ref().and_then(|f| f.path()).and_then(|p| std::fs::read(p).ok())
}

pub(crate) fn text_is_disk(d: &Document) -> bool {
    disk(d).is_some_and(|b| b == d.text().as_bytes())
}

/// The texts: the original (LF), converted to CRLF, "Zeile" replaced by "Z".
pub(crate) fn texts() {
    if !ORIG.with(|o| o.borrow().is_empty()) {
        return;
    }
    let mut v = String::new();
    let mut i = 0usize;
    while v.len() < mb() * 1024 * 1024 {
        v.push_str(&format!("Zeile {i:08} lorem ipsum dolor sit amet foo{} bar baz qux äöü\n", i % 97));
        i += 1;
    }
    CONV.with(|c| *c.borrow_mut() = v.replace('\n', "\r\n"));
    REPL.with(|c| *c.borrow_mut() = v.replace("Zeile", "Z"));
    ORIG.with(|o| *o.borrow_mut() = v);
}

pub(crate) fn what(d: &Document) -> String {
    let t = d.text();
    let w = if ORIG.with(|o| t == *o.borrow()) {
        "ORIG".to_string()
    } else if CONV.with(|o| t == *o.borrow()) {
        "CONV".to_string()
    } else if REPL.with(|o| t == *o.borrow()) {
        "REPL".to_string()
    } else {
        let crlf = t.matches("\r\n").count();
        let lf = t.matches('\n').count() - crlf;
        format!("MIXED(crlf {crlf}, lf-only {lf}, Zeile {}, Z0 {})", t.matches("Zeile").count(), t.matches("Z 0").count())
    };
    format!("{w}; eol {:?}; modified {}; text==disk {}", d.eol.get(), d.buffer.is_modified(), text_is_disk(d))
}

pub(crate) fn is(d: &Document, which: &RefCell<String>) -> bool {
    d.text() == *which.borrow()
}

pub(crate) fn enabled(ed: &Editor, name: &str) -> Option<bool> {
    ed.actions.lookup_action(name).map(|a| a.is_enabled())
}

pub(crate) fn later(ms: u64, f: impl FnOnce() + 'static) {
    glib::timeout_add_local_once(Duration::from_millis(ms), f);
}

pub(crate) fn save_wait(ed: &Rc<Editor>, d: &Rc<Document>) -> W {
    FLAG.with(|f| f.set(-1));
    ed.save_doc(d, |ok| FLAG.with(|f| f.set(ok as i32)));
    W::Until(Box::new(|| FLAG.with(|f| f.get()) >= 0), 120_000)
}

pub(crate) fn dialog_heading(ed: &Editor) -> Option<String> {
    ed.window.visible_dialog().map(|x| x.downcast_ref::<adw::AlertDialog>().and_then(|a| a.heading()).map(|h| h.to_string()).unwrap_or_else(|| x.title().to_string()))
}

/// As the person would: answers an open question with `id`.
pub(crate) fn answer(ed: &Editor, id: &str) -> String {
    match ed.window.visible_dialog() {
        Some(dl) => {
            let h = dialog_heading(ed);
            if let Some(a) = dl.downcast_ref::<adw::AlertDialog>() {
                a.emit_by_name::<()>("response", &[&id]);
            }
            dl.force_close();
            format!("answered {id} to {h:?}")
        }
        None => "no question".into(),
    }
}

/// A fresh "big": the original text in a file of its own, opened.
pub(crate) fn open_fresh(s: &mut VecDeque<S>, file: String) {
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        if let Some(d) = try_get("big") {
            if ed.doc_by_id(d.id).is_some() {
                crate::checks18::close_quietly(ed, &d);
            }
        }
        texts();
        let p = crate::checks18::dir().join(&file);
        ORIG.with(|o| std::fs::write(&p, o.borrow().as_bytes()).unwrap());
        ed.open_file(gio::File::for_path(&p), move |r| match r {
            Ok(d) => put("big", &d),
            Err(e) => eprintln!("kladde-r45: open ERR {e}"),
        });
        W::Until(Box::new(|| try_get("big").is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 100)), 180_000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        ed.select_doc(&get("big"));
        W::Ms(300)
    }));
}

/// The ways to load the file again (issue #62), tried while something runs.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Editor::load_into – the function every reload goes through (also the
    /// "reload" answer when saving finds the file changed)
    LoadInto,
    /// the menu's "Neu laden" (with its question when there are changes, answered "Neu laden")
    Action,
    /// the banner "geändert – Neu laden"
    Banner,
    /// "Überwachen" switched on
    Monitor,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Way::LoadInto => "loadinto",
            Way::Action => "action",
            Way::Banner => "banner",
            Way::Monitor => "monitor",
        }
    }
}

fn try_reload(ed: &Rc<Editor>, d: &Rc<Document>, way: Way) {
    RELOADED.with(|r| r.set(-1));
    LOADING_SEEN.with(|r| r.set(false));
    let t = Instant::now();
    match way {
        Way::LoadInto => {
            let f = d.file.borrow().clone().unwrap();
            ed.load_into(d, f, None, true, |r| {
                log(format!("load_into answered {:?}", r.as_ref().err()));
                RELOADED.with(|x| x.set(r.is_ok() as i32));
            });
        }
        Way::Action => {
            run(ed, "reload");
            log(answer(ed, "reload"));
        }
        Way::Banner => {
            d.show_notice(crate::document::Notice::ChangedOnDisk, "geändert");
            d.banner.emit_by_name::<()>("button-clicked", &[]);
            log(answer(ed, "reload"));
        }
        Way::Monitor => {
            crate::monitor::toggle(ed, d);
            log(format!("monitor toggled: monitoring {}; {}", d.monitoring.get(), answer(ed, "close")));
        }
    }
    LOADING_SEEN.with(|r| r.set(d.loading.get()));
    log(format!("the attempt took {} ms, loading started {}", t.elapsed().as_millis(), d.loading.get()));
}

// ------------------------------------------------------------------ #62

/// Issue #62: loading the file again while a background job (#61 conversion,
/// #34 "Alle ersetzen") or the undo of a big conversion runs is refused – the
/// job ends with its whole result, the reload neither mixes into it nor is
/// taken back silently; the actions are greyed while it runs (`reload`,
/// `tab-reload`) and back afterwards.
fn reload62() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        watch_pauses();
        W::Ms(100)
    }));
    let only = std::env::var("KLADDE_R45_ONLY").unwrap_or_default();
    let wanted = |n: &str| only.is_empty() || only.split(',').any(|o| o == n);
    for job in ["eol", "replace"] {
        for way in [Way::LoadInto, Way::Action, Way::Banner, Way::Monitor] {
            let name = format!("job-{job}-{}", way.name());
            if !wanted(&name) {
                continue;
            }
            open_fresh(&mut s, format!("r45-{name}.txt"));
            s.push_back(Box::new(move |ed| {
                let d = get("big");
                if job == "eol" {
                    ed.set_eol(&d, Eol::CrLf);
                } else {
                    ed.show_search(true);
                    ed.actions.change_action_state("search-in-selection", &false.to_variant());
                    bar(ed, "Zeile", false);
                    ed.replace_entry.set_text("Z");
                    ed.replace_all(false);
                }
                let (ed2, d2) = (ed.clone(), d.clone());
                later(150, move || {
                    log(format!("at 150 ms: running {}, reload enabled {:?}, tab-reload enabled {:?}", busy(), enabled(&ed2, "reload"), enabled(&ed2, "tab-reload")));
                    try_reload(&ed2, &d2, way);
                });
                W::Until(Box::new(|| !busy()), 600_000)
            }));
            s.push_back(Box::new(|_ed| W::Ms(2000)));
            s.push_back(Box::new(move |ed| {
                close_dialogs(ed);
                let d = get("big");
                let lg = take_log();
                let whole = if job == "eol" { CONV.with(|c| is(&d, c)) && d.eol.get() == Eol::CrLf } else { REPL.with(|c| is(&d, c)) };
                let disk_orig = disk(&d).is_some_and(|b| ORIG.with(|o| b == o.borrow().as_bytes()));
                let was_running = lg.contains("running true");
                let greyed = lg.contains("reload enabled Some(false), tab-reload enabled Some(false)");
                let refused = RELOADED.with(|r| r.get()) != 1 && !LOADING_SEEN.with(|r| r.get()) && !d.monitoring.get();
                let back = enabled(ed, "reload") == Some(true);
                check(
                    &name,
                    was_running && whole && disk_orig && refused && greyed && back && d.buffer.is_modified(),
                    format!("job ran at the attempt {was_running}; whole result {whole}; file untouched {disk_orig}; reload refused {refused}; greyed while running {greyed}; enabled after {back}; now {}; log: {lg}", what(&d)),
                );
                W::Ms(200)
            }));
        }
    }
    // the undo of a big conversion (one Ctrl+Z, the window keeps drawing)
    for way in [Way::LoadInto, Way::Action, Way::Banner] {
        let name = format!("undo-{}", way.name());
        if !wanted(&name) {
            continue;
        }
        open_fresh(&mut s, format!("r45-{name}.txt"));
        s.push_back(Box::new(|ed| {
            ed.set_eol(&get("big"), Eol::CrLf);
            W::Until(Box::new(|| !busy()), 600_000)
        }));
        s.push_back(Box::new(|ed| save_wait(ed, &get("big"))));
        s.push_back(Box::new(move |ed| {
            let d = get("big");
            if !CONV.with(|c| is(&d, c)) || d.buffer.is_modified() {
                log(format!("PRECONDITION: before the undo {}", what(&d)));
            }
            let (ed2, d2) = (ed.clone(), d.clone());
            later(40, move || {
                log(format!("at 40 ms: running {}", busy()));
                try_reload(&ed2, &d2, way);
            });
            reset();
            let t = Instant::now();
            run(ed, "undo");
            log(format!("undo returned after {} ms, longest pause {} ms", t.elapsed().as_millis(), gap_ms()));
            W::Ms(2000)
        }));
        s.push_back(Box::new(move |ed| {
            close_dialogs(ed);
            let d = get("big");
            let lg = take_log();
            let back = ORIG.with(|o| is(&d, o)) && d.eol.get() == Eol::Lf;
            let disk_conv = disk(&d).is_some_and(|b| CONV.with(|o| b == o.borrow().as_bytes()));
            let was_running = lg.contains("running true");
            let refused = RELOADED.with(|r| r.get()) != 1 && !LOADING_SEEN.with(|r| r.get());
            check(
                &name,
                was_running && back && disk_conv && refused && d.buffer.is_modified() && !lg.contains("PRECONDITION"),
                format!("undo ran at the attempt {was_running}; text the original {back}; file untouched {disk_conv}; reload refused {refused}; now {}; log: {lg}", what(&d)),
            );
            W::Ms(200)
        }));
    }
    s
}

// ------------------------------------------------------------------ #63

pub(crate) fn user_type(d: &Document, text: &str) {
    let b = &d.buffer;
    b.place_cursor(&b.end_iter());
    b.begin_user_action();
    b.insert_interactive_at_cursor(text, true);
    b.end_user_action();
}

pub(crate) fn small(name: &str, text: &str) -> std::path::PathBuf {
    let p = crate::checks18::dir().join(name);
    std::fs::write(&p, text).unwrap();
    p
}

pub(crate) fn open_key(s: &mut VecDeque<S>, key: &'static str, p: std::path::PathBuf) {
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        ed.open_file(gio::File::for_path(&p), move |r| match r {
            Ok(d) => put(key, &d),
            Err(e) => eprintln!("kladde-r45: open {key} ERR {e}"),
        });
        W::Until(Box::new(move || try_get(key).is_some_and(|d| !d.loading.get())), 180_000)
    }));
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        ed.select_doc(&get(key));
        W::Ms(200)
    }));
}

pub(crate) fn sp(d: &Document) -> String {
    format!(
        "modified {}, unsaved {}, encoding {:?}, BOM {}, eol {:?}, text==disk {}",
        d.buffer.is_modified(),
        d.unsaved(),
        d.encoding.get(),
        d.bom.get(),
        d.eol.get(),
        text_is_disk(d)
    )
}

pub(crate) fn set_encoding(ed: &Editor, id: &str) {
    ed.actions.change_action_state("encoding", &id.to_variant());
}

/// Typed and taken back: the text is the saved one again.
pub(crate) fn type_undo(ed: &Editor, d: &Document) {
    user_type(d, "F");
    run(ed, "undo");
}

/// Closing asks (and the tab stays) exactly when `asks`.
pub(crate) fn close_asks(ed: &Rc<Editor>, d: &Rc<Document>) -> (bool, bool) {
    ed.select_doc(d);
    ed.close_current_page();
    let dlg = ed.window.visible_dialog().is_some();
    close_dialogs(ed);
    (dlg, ed.doc_by_id(d.id).is_some())
}

/// Issue #63: the save point covers the encoding, the BOM and – for a text
/// without line breaks – the line ending setting: typing and Ctrl+Z after such
/// a change leave the document changed (and closing asks); changed back, or
/// saved, it is unchanged again.
fn savepoint63() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    // A: the encoding (the issue's case A)
    open_key(&mut s, "a", small("r45-sp-a.txt", "eins\nzwei\n"));
    s.push_back(Box::new(|ed| {
        let d = get("a");
        set_encoding(ed, "utf16le");
        let a0 = sp(&d);
        type_undo(ed, &d);
        let a1 = sp(&d);
        let kept = d.buffer.is_modified() && d.unsaved();
        set_encoding(ed, "utf8");
        type_undo(ed, &d);
        let a2 = sp(&d);
        let back = !d.buffer.is_modified() && text_is_disk(&d);
        set_encoding(ed, "utf16le");
        type_undo(ed, &d);
        let (asks, open) = close_asks(ed, &d);
        check(
            "sp63-encoding-survives-undo",
            kept && back && asks && open,
            format!("UTF-16 LE chosen [{a0}]; F + Ctrl+Z [{a1}]; UTF-8 again, F + Ctrl+Z [{a2}]; UTF-16 LE again, F + Ctrl+Z, closing asks {asks}, tab open {open}"),
        );
        W::Ms(200)
    }));
    // B: the BOM
    open_key(&mut s, "b", small("r45-sp-b.txt", "eins\nzwei\n"));
    s.push_back(Box::new(|ed| {
        let d = get("b");
        set_encoding(ed, "utf8bom");
        let b0 = sp(&d);
        type_undo(ed, &d);
        check("sp63-bom-survives-undo", d.buffer.is_modified() && d.unsaved() && d.bom.get(), format!("UTF-8 with BOM chosen [{b0}]; F + Ctrl+Z [{}]", sp(&d)));
        W::Ms(200)
    }));
    // C: the line ending of a text without line breaks (the issue's case B)
    open_key(&mut s, "c", small("r45-sp-c.txt", "abc"));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        ed.set_eol(&d, Eol::Cr);
        let c0 = sp(&d);
        type_undo(ed, &d);
        let c1 = sp(&d);
        let kept = d.buffer.is_modified() && d.unsaved() && d.eol.get() == Eol::Cr;
        ed.set_eol(&d, Eol::Lf);
        type_undo(ed, &d);
        let back = !d.buffer.is_modified() && d.eol.get() == Eol::Lf;
        check("sp63-eol-without-breaks-survives-undo", kept && back, format!("CR chosen [{c0}]; F + Ctrl+Z [{c1}]; LF again, F + Ctrl+Z [{}]", sp(&d)));
        W::Ms(200)
    }));
    // D: saved in the new encoding – then that is the save point
    open_key(&mut s, "d", small("r45-sp-d.txt", "eins\nzwei\n"));
    s.push_back(Box::new(|ed| {
        let d = get("d");
        set_encoding(ed, "utf16le");
        save_wait(ed, &d)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("d");
        type_undo(ed, &d);
        let utf16 = disk(&d).is_some_and(|b| b.starts_with(&[0xFF, 0xFE]));
        check("sp63-saved-encoding-is-the-save-point", !d.buffer.is_modified() && !d.unsaved() && utf16, format!("saved as UTF-16 LE {utf16}; F + Ctrl+Z [{}]", sp(&d)));
        W::Ms(200)
    }));
    // E: a conversion of a text with line breaks, undone – unchanged (#55/#60 stay)
    open_key(&mut s, "e", small("r45-sp-e.txt", "eins\nzwei\n"));
    s.push_back(Box::new(|ed| {
        let d = get("e");
        ed.set_eol(&d, Eol::CrLf);
        let e0 = sp(&d);
        run(ed, "undo");
        check("sp63-converted-and-undone-unchanged", !d.buffer.is_modified() && d.eol.get() == Eol::Lf && text_is_disk(&d), format!("CRLF [{e0}]; Ctrl+Z [{}]", sp(&d)));
        W::Ms(200)
    }));
    // F: a big document (the comparison in a worker thread)
    s.push_back(Box::new(|ed| {
        texts();
        let p = crate::checks18::dir().join("r45-sp-big.txt");
        ORIG.with(|o| std::fs::write(&p, o.borrow().as_bytes()).unwrap());
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("big", &d)
            }
        });
        W::Until(Box::new(|| try_get("big").is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 100)), 180_000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        ed.select_doc(&d);
        set_encoding(ed, "utf16le");
        type_undo(ed, &d);
        log(format!("big: F + Ctrl+Z, at once unsaved {}", d.unsaved()));
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let st = sp(&d);
        let (asks, open) = close_asks(ed, &d);
        check("sp63-big-encoding-survives-undo", d.buffer.is_modified() && asks && open && take_log().contains("unsaved true"), format!("after 2 s [{st}]; closing asks {asks}, tab open {open}"));
        W::Ms(200)
    }));
    s
}

// ------------------------------------------------------------------ #64

/// The actions greyed while "Alle ersetzen" or the undo of a big conversion runs.
const HELD: &[&str] = &[
    "undo", "redo", "save", "save-as", "reload", "tab-reload", "eol", "encoding", "replace-all", "duplicate-line", "sort-lines", "macro-play", "clone-view",
];

thread_local! {
    static STATES: RefCell<Vec<(String, Vec<String>)>> = const { RefCell::new(Vec::new()) };
}

fn not_greyed(ed: &Editor) -> Vec<String> {
    HELD.iter().filter(|a| enabled(ed, a) != Some(false)).map(|a| a.to_string()).collect()
}

/// Issue #64: while the undo of a big conversion runs, the same actions are
/// greyed as during "Alle ersetzen" and enabled again afterwards; what is
/// tried anyway is refused at once (no pause over 100 ms) and changes nothing
/// – no line ending or encoding set without a conversion, no question.
fn busy64() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        watch_pauses();
        W::Ms(100)
    }));
    // during "Alle ersetzen": what is greyed there
    open_fresh(&mut s, "r45-busy-replace.txt".into());
    s.push_back(Box::new(|ed| {
        ed.show_search(true);
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        bar(ed, "Zeile", false);
        ed.replace_entry.set_text("Z");
        ed.replace_all(false);
        let ed2 = ed.clone();
        later(150, move || {
            let n = not_greyed(&ed2);
            log(format!("replace all at 150 ms: running {}, not greyed {n:?}", busy()));
        });
        W::Until(Box::new(|| !busy()), 600_000)
    }));
    s.push_back(Box::new(|_ed| W::Ms(500)));
    // the undo of a conversion
    open_fresh(&mut s, "r45-busy.txt".into());
    s.push_back(Box::new(|ed| {
        ed.set_eol(&get("big"), Eol::CrLf);
        W::Until(Box::new(|| !busy()), 600_000)
    }));
    s.push_back(Box::new(|ed| save_wait(ed, &get("big"))));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        if !CONV.with(|c| is(&d, c)) || d.buffer.is_modified() {
            log(format!("PRECONDITION: before the undo {}", what(&d)));
        }
        let (ed2, d2) = (ed.clone(), d.clone());
        later(40, move || {
            let n = not_greyed(&ed2);
            log(format!("undo at 40 ms: running {}, not greyed {n:?}", busy()));
            let mut slow = vec![];
            let t0 = Instant::now();
            let mut tryit = |what: &str, f: &dyn Fn()| {
                let t = Instant::now();
                f();
                let ms = t.elapsed().as_millis();
                if ms > 100 {
                    slow.push(format!("{what} {ms} ms"));
                }
            };
            for a in ["duplicate-line", "insert-date", "delete-line", "uppercase", "sort-lines", "trim-trailing", "clone-view", "save", "replace-all", "reload", "undo", "redo", "macro-play"] {
                tryit(a, &|| run(&ed2, a));
            }
            tryit("set_eol(CR)", &|| ed2.set_eol(&d2, Eol::Cr));
            tryit("encoding UTF-16 LE", &|| set_encoding(&ed2, "utf16le"));
            log(format!(
                "refused attempts {} ms in all, slow {slow:?}; eol {:?} encoding {:?} clone {} question {:?}",
                t0.elapsed().as_millis(),
                d2.eol.get(),
                d2.encoding.get(),
                d2.clone_view_widget().is_some(),
                dialog_heading(&ed2)
            ));
            close_dialogs(&ed2);
        });
        reset();
        let t = Instant::now();
        run(ed, "undo");
        log(format!("undo returned after {} ms, longest pause {} ms", t.elapsed().as_millis(), gap_ms()));
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("big");
        let lg = take_log();
        let replace_list = lg.split("replace all at 150 ms: running true, not greyed ").nth(1).and_then(|r| r.split(" | ").next()).unwrap_or("?").to_string();
        let undo_list = lg.split("undo at 40 ms: running true, not greyed ").nth(1).and_then(|r| r.split(" | ").next()).unwrap_or("?").to_string();
        check("busy64-greyed-during-replace-all", replace_list == "[]", format!("not greyed while replacing: {replace_list}"));
        check("busy64-greyed-during-big-undo", undo_list == "[]" && !lg.contains("PRECONDITION"), format!("not greyed during the undo: {undo_list}; log: {lg}"));
        let refused = lg.contains("slow []") && lg.contains("eol CrLf encoding Utf8 clone false question None");
        check("busy64-refused-at-once-changing-nothing", refused, format!("{}", lg.split(" | ").find(|l| l.starts_with("refused")).unwrap_or("?")));
        let back: Vec<String> = HELD.iter().filter(|a| !matches!(**a, "undo")).filter(|a| enabled(ed, a) != Some(true)).map(|a| a.to_string()).collect();
        let whole = ORIG.with(|o| is(&d, o)) && d.eol.get() == Eol::Lf && d.buffer.is_modified();
        check("busy64-enabled-again-after", back.is_empty() && whole, format!("still greyed {back:?}; now {}", what(&d)));
        W::Ms(200)
    }));
    s
}
