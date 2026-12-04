// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 36 (Korrekturrunde O: the GitHub issues #1–#10) in
//! the picture mode (debug builds, KLADDE_SCREENSHOT_ROUND36=<part>, inside
//! tools/isolated.sh). One part per issue where the window is needed:
//! reload (#1), filerace (#2), race (#3), quit (#4), eol (#5), mcpclose (#6),
//! longline (#7), colours (#9: the html-script export comparison).
#![allow(dead_code, unused_imports)]

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::{Enc, Eol};

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r36: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r36");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static FLAG: Cell<u32> = const { Cell::new(0) };
}
fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
}
fn flag() -> u32 {
    FLAG.with(|f| f.get())
}
fn set_flag(v: u32) {
    FLAG.with(|f| f.set(v));
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

fn hexes_close() {
    for _ in 0..40 {
        let Some(h) = crate::hexview::last() else { break };
        h.modified.set(false);
        h.window.close();
        if crate::hexview::last().is_some_and(|x| Rc::ptr_eq(&x, &h)) {
            break;
        }
    }
}

/// The dialog on screen: heading, body and answer ids.
fn dialog(ed: &Editor) -> Option<(String, String, Vec<String>)> {
    let a = ed.window.visible_dialog()?.downcast::<adw::AlertDialog>().ok()?;
    let ids = ["cancel", "discard", "save", "save-as", "reload", "force", "keep", "ok", "overwrite", "hex", "normal", "restricted"].iter().filter(|id| a.has_response(id)).map(|s| s.to_string()).collect();
    Some((a.heading().unwrap_or_default().to_string(), a.body().to_string(), ids))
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

fn open(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r36: open {key} ERR {e}"),
    });
}

pub fn round36_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(5), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND36").unwrap_or_default();
    eprintln!("kladde-r36: part {part}");
    let s = match part.as_str() {
        "reload" => reload(),
        "filerace" => filerace(),
        "race" => race(),
        "quit" => quit(),
        "eol" => eol(),
        "mcpclose" => mcpclose(),
        "longline" => longline(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r36: done");
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ #1
fn reload() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = dir().join("r.txt");
        std::fs::write(&p, "Gr\u{fc}\u{df}e\n").unwrap();
        open(ed, "r", &p);
        W::Until(Box::new(|| try_get("r").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        ed.reload(&d, Some(Enc::Windows1252));
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        let dl = dialog(ed);
        check("1-reload-with-encoding-works", d.encoding.get() == Enc::Windows1252 && d.text() == "Gr\u{c3}\u{bc}\u{c3}\u{178}e\n" && dl.is_none(), format!("enc {:?} text {:?} dialog {dl:?}", d.encoding.get(), d.text()));
        close_dialogs(ed);
        ed.reload(&d, Some(Enc::Utf8));
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        check("1-reload-works", d.text() == "Gr\u{fc}\u{df}e\n" && dialog(ed).is_none(), format!("{:?} {:?}", d.text(), dialog(ed)));
        close_dialogs(ed);
        // changed on disk in place (the same inode)
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(dir().join("r.txt")).unwrap();
        f.write_all(b"EXTERN geaendert\n").unwrap();
        drop(f);
        W::Until(Box::new(|| get("r").notice.get() == crate::document::Notice::ChangedOnDisk), 6000)
    }));
    s.push_back(Box::new(|_ed| {
        // the banner's „Neu laden“
        let d = get("r");
        d.banner.emit_by_name::<()>("button-clicked", &[]);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        let dl = dialog(ed);
        check("1-changed-on-disk-same-inode-reloads", d.text() == "EXTERN geaendert\n" && dl.is_none(), format!("{:?} {dl:?}", d.text()));
        // no internal marker ever reaches the person
        let shown = crate::fileio::logged().join("\n");
        check("1-no-internal-marker-shown", !shown.contains('\u{1}'), format!("{} dialogs logged", crate::fileio::logged().len()));
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ #2
fn filerace() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = dir().join("big.bin");
        let v: Vec<u8> = (0..80 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&p, &v).unwrap();
        let _ = crate::hexview::open_path(ed, &p);
        W::Until(Box::new(|| crate::hexview::last().is_some()), 30000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        h.set_cursor(10);
        h.put(0xEE);
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        // typed while the file is written
        h.set_cursor(20);
        h.put(0xDD);
        W::Until(Box::new(|| flag() != 0), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        let disk = std::fs::read(dir().join("big.bin")).unwrap();
        let ok = disk[10] == 0xEE && h.modified.get() && !crate::hexview::unsaved(None).is_empty();
        check("2-typing-while-saving-stays-modified", ok, format!("disk[10]={:02x} disk[20]={:02x} hex modified {} unsaved {}", disk[10], disk[20], h.modified.get(), crate::hexview::unsaved(None).len()));
        close_dialogs(ed);
        // saving again writes the byte typed meanwhile
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        let disk = std::fs::read(dir().join("big.bin")).unwrap();
        check("2-saving-again-writes-it", disk[20] == 0xDD && !h.modified.get(), format!("disk[20]={:02x} modified {}", disk[20], h.modified.get()));
        close_dialogs(ed);
        hexes_close();
        let _ = std::fs::remove_file(dir().join("big.bin"));
        W::Ms(10)
    }));
    s
}

fn bigdoc(ed: &Rc<Editor>, key: &'static str) -> Rc<crate::document::Document> {
    let line = "0123456789 abcdefghij ÄÖÜ äöü ß 0123456789 abcdefghij klmnopqrstuvwxyz\n";
    let n = 30 * 1024 * 1024 / line.len();
    let d = doc(ed, &line.repeat(n), Eol::Lf);
    d.buffer.set_modified(false);
    put(key, &d);
    ed.select_doc(&d);
    d
}

/// A big „Übernehmen“ (changes far apart: in the background).
fn start_bg(ed: &Rc<Editor>, h: &Rc<crate::hexview::Hex>) {
    h.set_cursor(3);
    h.put(b'Y');
    h.set_cursor(15_000_000);
    h.put(b'W');
    set_flag(0);
    crate::hexview::commit_with_then(ed, h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
}

fn start(d: &crate::document::Document, n: i32) -> String {
    d.buffer.text(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(n), true).to_string()
}

// ------------------------------------------------------------------ #3
fn race() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        bigdoc(ed, "r1");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(5);
        h.put(b'A');
        h.set_cursor(20_000_000);
        h.put(b'B');
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        // while it runs: take the last change back and make another (the undo list keeps its length)
        let _ = h.undo();
        h.set_cursor(7);
        h.put(b'Z');
        W::Until(Box::new(|| flag() != 0), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r1");
        let h = crate::hexview::last().unwrap();
        let t = start(&d, 10);
        let hb = String::from_utf8_lossy(&h.bytes.borrow()[..10]).to_string();
        check("3-stale-background-result-not-marked-applied", t == hb || h.modified.get(), format!("doc {t:?} hex {hb:?} hex modified {}", h.modified.get()));
        close_dialogs(ed);
        // the next „Übernehmen“ brings the document and the bytes together
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r1");
        let h = crate::hexview::last().unwrap();
        let t = start(&d, 10);
        let hb = String::from_utf8_lossy(&h.bytes.borrow()[..10]).to_string();
        check("3-next-apply-takes-the-new-edit", t == hb && t.as_bytes()[7] == b'Z' && !h.modified.get(), format!("doc {t:?} hex {hb:?}"));
        close_dialogs(ed);
        hexes_close();
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(300)
    }));
    s
}

// ------------------------------------------------------------------ #4
fn quit() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        bigdoc(ed, "q1");
        W::Ms(1500)
    }));
    // quitting while an „Übernehmen“ runs: „Speichern“ waits for it and goes on
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::open_doc(ed).unwrap();
        start_bg(ed, &h);
        let n = Rc::new(Cell::new(0u32));
        let n2 = n.clone();
        let go_on = ed.ask_before_close(move || n2.set(n2.get() + 1));
        let q = dialog(ed);
        answer(ed, "save");
        put_n(n);
        check("4-quit-during-apply-asks", !go_on && q.is_some(), format!("{q:?}"));
        W::Until(Box::new(|| get_n() > 0), 30000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("q1");
        check("4-save-waits-for-the-job-then-quits", get_n() == 1 && crate::hexview::unsaved(None).is_empty() && start(&d, 4) == "012Y", format!("went on {} times, unsaved {}, doc {:?}, dialog {:?}", get_n(), crate::hexview::unsaved(None).len(), start(&d, 4), dialog(ed)));
        close_dialogs(ed);
        hexes_close();
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        bigdoc(ed, "q2");
        W::Ms(1500)
    }));
    // closing the tab during the job, „Verwerfen“: the job writes nothing
    s.push_back(Box::new(|ed| {
        let d = get("q2");
        let h = crate::hexview::open_doc(ed).unwrap();
        start_bg(ed, &h);
        ed.close_doc(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        answer(ed, "discard");
        W::Ms(5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("q2");
        let open = ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d));
        check("4-discard-cancels-the-job", start(&d, 4) == "0123" && !d.buffer.is_modified(), format!("doc {:?} modified {} still open {open} dialog {:?}", start(&d, 4), d.buffer.is_modified(), dialog(ed)));
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

thread_local! {
    static N: std::cell::RefCell<Option<Rc<Cell<u32>>>> = const { std::cell::RefCell::new(None) };
}
fn put_n(n: Rc<Cell<u32>>) {
    N.with(|x| *x.borrow_mut() = Some(n));
}
fn get_n() -> u32 {
    N.with(|x| x.borrow().as_ref().map(|n| n.get()).unwrap_or(0))
}

// ------------------------------------------------------------------ #5
fn eol() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    // (the background path of big documents: unit test i5_… in hexview.rs)
    for &(big, target) in &[(false, "lf"), (false, "cr")] {
        s.push_back(Box::new(move |ed| {
            let line = "Zeile mit Text\r\n";
            let text = if big { line.repeat(3 * 1024 * 1024 / line.len()) } else { line.repeat(3) };
            let d = doc(ed, &text, Eol::CrLf);
            put("e", &d);
            ed.select_doc(&d);
            let h = crate::hexview::open_doc(ed).unwrap();
            if let Some(a) = ed.actions.lookup_action("eol") {
                a.change_state(&target.to_variant());
            }
            h.set_cursor(0);
            h.put(b'z');
            set_flag(0);
            crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow { stale: true, ..Default::default() }, |ok| set_flag(if ok { 1 } else { 2 }));
            W::Until(Box::new(|| flag() != 0), 60000)
        }));
        s.push_back(Box::new(move |ed| {
            let d = get("e");
            let t = d.text();
            let want = if target == "lf" { Eol::Lf } else { Eol::Cr };
            let breaks_ok = match want {
                Eol::Lf => !t.contains('\r'),
                _ => !t.contains('\n'),
            };
            check(&format!("5-apply-anyway-keeps-{target}{}", if big { "-big" } else { "" }), d.eol.get() == want && breaks_ok && t.starts_with("zeile"), format!("eol {:?}, CR in text {}, LF in text {}, start {:?}", d.eol.get(), t.contains('\r'), t.contains('\n'), &t[..t.len().min(8)]));
            close_dialogs(ed);
            hexes_close();
            d.buffer.set_modified(false);
            ed.close_doc(&d);
            W::Ms(300)
        }));
    }
    s
}

// ------------------------------------------------------------------ #6
thread_local! {
    static REPLY: std::cell::RefCell<Option<Result<serde_json::Value, String>>> = const { std::cell::RefCell::new(None) };
}
fn reply_of() -> Option<Result<serde_json::Value, String>> {
    REPLY.with(|r| r.borrow().clone())
}
fn call_close(ed: &Rc<Editor>, d: &crate::document::Document, discard: bool) {
    REPLY.with(|r| *r.borrow_mut() = None);
    ed.mcp_call_for_checks("close_document", &serde_json::json!({ "document_id": d.id, "discard_changes": discard }), |r| REPLY.with(|x| *x.borrow_mut() = Some(r)));
}

fn mcpclose() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    // A: unchanged document, its hex window has unsaved bytes; the person cancels
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().mcp_mode = 1;
        let d = doc(ed, "Hallo Welt\n", Eol::Lf);
        d.buffer.set_modified(false);
        put("a", &d);
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.put(b'h');
        call_close(ed, &d, false);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let pending = reply_of().is_none();
        let q = dialog(ed);
        check("6-close-waits-for-the-hex-question", pending && q.is_some(), format!("reply {:?} question {q:?}", reply_of()));
        answer(ed, "cancel");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("a");
        let open = ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d));
        check("6-cancelled-close-says-so", open && reply_of().is_some_and(|r| r.is_err()), format!("open {open} reply {:?}", reply_of()));
        close_dialogs(ed);
        hexes_close();
        // B: changed document, discard_changes agreed, then the hex question cancelled
        let d = doc(ed, "WICHTIG\n", Eol::Lf);
        d.buffer.set_modified(true);
        put("b", &d);
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.put(b'w');
        std::env::set_var("KLADDE_MCP_AUTO_CONFIRM", "allow");
        call_close(ed, &d, true);
        W::Ms(2500)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_MCP_AUTO_CONFIRM");
        answer(ed, "cancel");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("b");
        let open = ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d));
        check("6-modified-stays-set-when-not-closed", open && d.buffer.is_modified() && d.text().contains("WICHTIG") && reply_of().is_some_and(|r| r.is_err()), format!("open {open} modified {} reply {:?}", d.buffer.is_modified(), reply_of()));
        close_dialogs(ed);
        hexes_close();
        // C: nothing in the way: closed, and the answer says so
        let d = doc(ed, "x\n", Eol::Lf);
        d.buffer.set_modified(false);
        put("c", &d);
        call_close(ed, &d, false);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let open = ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d));
        check("6-plain-close-closes", !open && reply_of().is_some_and(|r| r.is_ok()), format!("open {open} reply {:?}", reply_of()));
        for k in ["a", "b"] {
            let d = get(k);
            d.buffer.set_modified(false);
            ed.close_doc(&d);
        }
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ #7
fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0) / 1024
}

fn long_file(name: &str, mb: usize) -> PathBuf {
    let p = dir().join(name);
    let mut t = String::from("kurze Zeile\n");
    while t.len() < mb * 1024 * 1024 {
        t.push_str("abcdefghij klmnopqrst uvwxyz 0123456789 ");
    }
    t.push_str("\nEnde\n");
    std::fs::write(&p, t).unwrap();
    p
}

fn longline() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().long_line_warn_kb = 1024;
        let p = long_file("lang1.txt", 3);
        open(ed, "l1", &p);
        W::Until(Box::new(|| crate::fileio::logged().iter().any(|l| l.contains("Sehr lange Zeile") || l.contains("Very long line"))), 10000)
    }));
    s.push_back(Box::new(|ed| {
        let q = dialog(ed);
        check("7-very-long-line-asks", q.as_ref().is_some_and(|(_, _, ids)| ["cancel", "hex", "normal", "restricted"].iter().all(|a| ids.iter().any(|x| x == a))), format!("{:?}", q.map(|q| q.2)));
        answer(ed, "restricted");
        W::Until(Box::new(|| try_get("l1").is_some()), 20000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("l1");
        let wraps = d.views().iter().any(|v| v.wrap_mode() != gtk::WrapMode::None);
        check("7-restricted-is-read-only-without-wrapping", d.edit_block().is_some() && !wraps && d.buffer.line_count() >= 3, format!("blocked {:?} wraps {wraps} lines {} rss {} MB", d.edit_block().map(|b| b.de()), d.buffer.line_count(), rss_mb()));
        // the preferences don't bring wrapping back
        ed.settings.borrow_mut().wrap = true;
        ed.apply_settings_to_all();
        let wraps = d.views().iter().any(|v| v.wrap_mode() != gtk::WrapMode::None);
        check("7-restricted-stays-without-wrapping", !wraps, "");
        ed.settings.borrow_mut().wrap = false;
        ed.apply_settings_to_all();
        // „Als Hex öffnen“: no text tab, a hex window of the file
        let p = long_file("lang2.txt", 3);
        open(ed, "l2", &p);
        W::Until(Box::new(|| crate::fileio::logged().iter().filter(|l| l.contains("Sehr lange Zeile") || l.contains("Very long line")).count() >= 2), 10000)
    }));
    s.push_back(Box::new(|ed| {
        answer(ed, "hex");
        W::Until(Box::new(|| crate::hexview::last().is_some()), 20000)
    }));
    s.push_back(Box::new(|ed| {
        let tab = try_get("l2").is_some();
        let hex = crate::hexview::last().is_some_and(|h| h.window.title().is_some_and(|t| t.contains("lang2.txt")));
        check("7-as-hex-opens-only-the-bytes", !tab && hex, format!("text tab {tab}, hex window {hex}"));
        hexes_close();
        // the limit 0: never asks
        ed.settings.borrow_mut().long_line_warn_kb = 0;
        let p = long_file("lang3.txt", 2);
        open(ed, "l3", &p);
        W::Until(Box::new(|| try_get("l3").is_some()), 20000)
    }));
    s.push_back(Box::new(|ed| {
        let n = crate::fileio::logged().iter().filter(|l| l.contains("Sehr lange Zeile") || l.contains("Very long line")).count();
        check("7-limit-0-never-asks", n == 2 && try_get("l3").is_some(), format!("{n} questions"));
        // a hex change far apart in a 2 MB line: only the bytes that differ go in
        let d = get("l3");
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(20);
        h.put(b'Q');
        h.set_cursor(1_500_000);
        h.put(b'R');
        put_rss(rss_mb());
        gap_reset();
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("l3");
        let more = rss_mb() as i64 - get_rss() as i64;
        let t = d.text();
        let ok = t.as_bytes().get(20 - 0) == Some(&b'Q') || t.contains('Q');
        check("7-long-line-hex-apply-memory", ok && more < 200, format!("applied {ok}, +{more} MB, longest pause {} ms", gap()));
        close_dialogs(ed);
        hexes_close();
        for k in ["l1", "l3"] {
            if let Some(d) = try_get(k) {
                d.buffer.set_modified(false);
                ed.close_doc(&d);
            }
        }
        W::Ms(10)
    }));
    s
}

thread_local! {
    static RSS0: Cell<u64> = const { Cell::new(0) };
}
fn put_rss(v: u64) {
    RSS0.with(|x| x.set(v));
}
fn get_rss() -> u64 {
    RSS0.with(|x| x.get())
}
