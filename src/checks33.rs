// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 33 (Korrekturrunde M, audit of Korrekturrunde L)
//! in the picture mode (debug builds, KLADDE_SCREENSHOT_ROUND33=<part>, inside
//! tools/isolated.sh): hexenc (N1), wsquit (N2), hexquit (N3), ro (N6),
//! hexsave (N9), hexbig (10), fold (12). The others: unit tests and
//! tools/check-*33.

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
    eprintln!("kladde-r33: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r33");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}
fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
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

fn drop_doc(ed: &Rc<Editor>, d: &Rc<crate::document::Document>) {
    d.buffer.set_modified(false);
    ed.close_doc(d);
}

/// The question on screen: heading and the ids of its answers.
fn question(ed: &Editor) -> Option<(String, Vec<String>)> {
    let a = ed.window.visible_dialog()?.downcast::<adw::AlertDialog>().ok()?;
    let mut ids = Vec::new();
    for id in ["cancel", "discard", "save", "save-as", "quit", "keep", "force", "reload", "overwrite", "utf8", "show"] {
        if a.has_response(id) {
            ids.push(id.to_string());
        }
    }
    Some((a.heading().unwrap_or_default().to_string(), ids))
}

/// Answers the question on screen.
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

pub fn round33_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND33").unwrap_or_default();
    eprintln!("kladde-r33: part {part}");
    let s = match part.as_str() {
        "hexenc" => hexenc(),
        "wsquit" => wsquit(),
        "hexquit" => hexquit(),
        "hexsave" => hexsave(),
        "ro" => ro(),
        "hexbig" => hexbig(),
        "fold" => fold(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r33: done");
            crate::hold_screenshot(false);
        }),
    );
}

#[allow(dead_code)]
fn open(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r33: open {key} ERR {e}"),
    });
}

// ------------------------------------------------------------------ N1
const TEXT: &str = "Grüße 😀 aus Köln\nZeile zwei\n";

/// Where the byte of the first character ("G") is in the bytes of `TEXT`.
fn first_char_byte(enc: Enc, bom: bool) -> usize {
    let b = match (enc, bom) {
        (Enc::Utf8, true) => 3,
        (Enc::Utf16Le | Enc::Utf16Be, true) => 2,
        _ => 0,
    };
    b + usize::from(enc == Enc::Utf16Be)
}

/// One encoding action on the document `d` (the menu, the line ending, the
/// switch to UTF-8 of saving).
fn do_action(ed: &Rc<Editor>, d: &Rc<crate::document::Document>, action: &str) {
    if let Some(id) = action.strip_prefix("menu:") {
        if let Some(a) = ed.actions.lookup_action("encoding") {
            a.change_state(&id.to_variant());
        }
    } else if let Some(id) = action.strip_prefix("eol:") {
        if let Some(a) = ed.actions.lookup_action("eol") {
            a.change_state(&id.to_variant());
        }
    } else if action == "utf8-of-saving" {
        // what „Als UTF-8 speichern“ does to the document (fileio)
        d.encoding.set(Enc::Utf8);
        d.bom.set(false);
    }
}

fn hexenc() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    let starts: [(Enc, bool, &str); 4] = [(Enc::Utf8, false, "UTF-8"), (Enc::Utf8, true, "UTF-8-BOM"), (Enc::Utf16Le, true, "UTF-16LE"), (Enc::Utf16Be, true, "UTF-16BE")];
    let actions = ["menu:utf8", "menu:utf8bom", "menu:utf16le", "menu:utf16be", "menu:cp1252", "eol:crlf", "utf8-of-saving"];
    for (enc, bom, name) in starts {
        for action in actions {
            s.push_back(Box::new(move |ed| {
                let d = doc(ed, TEXT, Eol::Lf);
                ed.select_doc(&d);
                d.encoding.set(enc);
                d.bom.set(bom);
                ed.sync_doc_action_states();
                let Some(h) = crate::hexview::open_doc(ed) else {
                    check(&format!("N1-{name}-{action}"), false, "no hex window");
                    return W::Ms(10);
                };
                let before = (d.encoding.get(), d.bom.get(), d.eol.get());
                do_action(ed, &d, action);
                let after = (d.encoding.get(), d.bom.get(), d.eol.get());
                if before == after {
                    // nothing changed (the same encoding again): the bytes stay right
                    h.set_cursor(first_char_byte(enc, bom));
                    h.put(b'g');
                    let r = crate::hexview::commit(ed, &h);
                    check(&format!("N1-{name}-{action}-same"), r.is_ok() && d.text() == TEXT.replacen('G', "g", 1), format!("{r:?} {:?}", d.text()));
                    hexes_close();
                    drop_doc(ed, &d);
                    return W::Ms(20);
                }
                // the bytes are of the old format now
                let banner = h.is_stale();
                h.set_cursor(first_char_byte(enc, bom));
                h.put(b'g');
                let text_before = d.text();
                let r = crate::hexview::commit(ed, &h);
                let refused = r.is_err() && d.text() == text_before;
                check(&format!("N1-{name}-{action}-marked-old"), banner, format!("{before:?} → {after:?}"));
                check(&format!("N1-{name}-{action}-not-applied"), refused, format!("{r:?} text {:?}", d.text()));
                // „Trotzdem übernehmen“: read in the format they were made in – no garbage
                crate::hexview::commit_with(ed, &h, crate::hexview::Allow { stale: true, ..Default::default() });
                let want = text_before.replace("\r\n", "\n").replacen('G', "g", 1);
                let got = d.text().replace("\r\n", "\n");
                check(&format!("N1-{name}-{action}-forced-right"), got == want && d.encoding.get() == after.0 && d.bom.get() == after.1, format!("{:?} enc {:?} bom {}", d.text(), d.encoding.get(), d.bom.get()));
                close_dialogs(ed);
                hexes_close();
                drop_doc(ed, &d);
                W::Ms(20)
            }));
        }
    }
    // reading again takes the new format
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "abc\n", Eol::Lf);
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        do_action(ed, &d, "menu:utf16le");
        h.reload(ed);
        let b = h.bytes.borrow().clone();
        check("N1-reload-takes-new-format", !h.is_stale() && b.starts_with(&[0xFF, 0xFE, b'a', 0]), format!("{:02x?}", &b[..b.len().min(6)]));
        h.set_cursor(2);
        h.put(b'x');
        let r = crate::hexview::commit(ed, &h);
        check("N1-commit-after-reload", r.is_ok() && d.text() == "xbc\n", format!("{r:?} {:?}", d.text()));
        hexes_close();
        drop_doc(ed, &d);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ N2
fn wsquit() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        run(ed, "project-panel-1");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        use std::os::unix::fs::PermissionsExt;
        let d = dir().join("ro-ws");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755));
        let f = d.join("p.workspace");
        std::fs::write(&f, "<NotepadPlus><Project name=\"p\"/></NotepadPlus>").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o444)).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        if let Some(p) = panel(0) {
            p.borrow_mut().ws = vec![PNode::Project { name: "geaendert".into(), children: vec![] }];
            p.borrow_mut().file = Some(f.clone());
            p.borrow_mut().dirty = true;
        }
        ed.closing.set(false);
        let res = Rc::new(Cell::new(0u8));
        let r2 = res.clone();
        crate::projects::confirm_quit(ed, move |ok| r2.set(if ok { 1 } else { 2 }));
        let q = question(ed);
        let answers_ok = q.as_ref().is_some_and(|(_, ids)| ["cancel", "discard", "save-as"].iter().all(|a| ids.iter().any(|x| x == a)));
        check("N2-unwritable-project-asks", res.get() == 0 && answers_ok, format!("then={} question {q:?}", res.get()));
        // „Abbrechen“: nothing is lost, the program stays
        answer(ed, "cancel");
        check("N2-cancel-keeps", res.get() == 2 && panel(0).is_some_and(|p| p.borrow().dirty), format!("then={}", res.get()));
        close_dialogs(ed);
        // „Verwerfen und beenden“: quits
        let res = Rc::new(Cell::new(0u8));
        let r2 = res.clone();
        crate::projects::confirm_quit(ed, move |ok| r2.set(if ok { 1 } else { 2 }));
        answer(ed, "discard");
        check("N2-discard-quits", res.get() == 1, format!("then={}", res.get()));
        close_dialogs(ed);
        // „Speichern unter …“: into another file, then quits
        if let Some(p) = panel(0) {
            p.borrow_mut().dirty = true;
        }
        let other = dir().join("anders.workspace");
        let _ = std::fs::remove_file(&other);
        std::env::set_var("KLADDE_TEST_SAVE_AS", &other);
        let res = Rc::new(Cell::new(0u8));
        let r2 = res.clone();
        crate::projects::confirm_quit(ed, move |ok| r2.set(if ok { 1 } else { 2 }));
        answer(ed, "save-as");
        std::env::remove_var("KLADDE_TEST_SAVE_AS");
        let written = std::fs::read_to_string(&other).unwrap_or_default();
        check("N2-save-as-then-quits", res.get() == 1 && written.contains("geaendert"), format!("then={} file {:?}", res.get(), written.chars().take(80).collect::<String>()));
        close_dialogs(ed);
        let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755));
        if let Some(p) = panel(0) {
            p.borrow_mut().dirty = false;
            p.borrow_mut().file = None;
        }
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ N3
fn hexquit() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = dir().join("q.bin");
        std::fs::write(&p, [0u8, 1, 2, 3, 4, 5, 6, 7]).unwrap();
        let _ = crate::hexview::open_path(ed, &p);
        W::Until(Box::new(|| crate::hexview::last().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        let known = ed.app.windows().iter().any(|w| *w == h.window.clone().upcast::<gtk::Window>());
        check("N3-hex-window-belongs-to-the-application", known, format!("{} windows", ed.app.windows().len()));
        h.set_cursor(0);
        h.put(0xAB);
        check("N3-file-window-says-no-emergency-copy", h.modified.get() && crate::a11y::visible_texts(h.window.upcast_ref()).iter().any(|t| t.contains(crate::i18n::t("nicht notfallgesichert").trim())), "");
        // quitting asks
        let again = Rc::new(Cell::new(0u32));
        let a2 = again.clone();
        let go_on = ed.ask_before_close(move || a2.set(a2.get() + 1));
        let q = question(ed);
        check("N3-quit-asks-for-hex-bytes", !go_on && q.as_ref().is_some_and(|(_, ids)| ids.iter().any(|x| x == "save") && ids.iter().any(|x| x == "discard")), format!("go on {go_on}, {q:?}"));
        answer(ed, "cancel");
        check("N3-cancel-keeps-hex", again.get() == 0 && h.modified.get() && crate::hexview::last().is_some(), format!("again {}", again.get()));
        close_dialogs(ed);
        // „Speichern“: the file gets the bytes, then closing goes on
        let a3 = again.clone();
        let _ = ed.ask_before_close(move || a3.set(a3.get() + 1));
        answer(ed, "save");
        W::Until(Box::new(move || again.get() == 1), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let disk = std::fs::read(dir().join("q.bin")).unwrap_or_default();
        check("N3-save-writes-then-closes", disk.first() == Some(&0xAB) && crate::hexview::unsaved(None).is_empty(), format!("{:02x?}", disk));
        close_dialogs(ed);
        hexes_close();
        // a document's hex window: closing the tab asks
        let d = doc(ed, "Tab mit Hex\n", Eol::Lf);
        put("t", &d);
        ed.select_doc(&d);
        d.buffer.set_modified(false);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.put(b't');
        ed.close_doc(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("t");
        let q = question(ed);
        let open = ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d));
        check("N3-tab-close-asks-for-hex-bytes", open && q.is_some(), format!("{q:?}"));
        answer(ed, "cancel");
        let h = crate::hexview::last().unwrap();
        check("N3-tab-cancel-keeps", ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d)) && h.modified.get(), "");
        close_dialogs(ed);
        ed.close_doc(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        // „Speichern“ applies the bytes; the document then asks for itself
        answer(ed, "save");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("t");
        let q = question(ed);
        check("N3-tab-save-applies-then-document-asks", d.text() == "tab mit Hex\n" && q.is_some(), format!("{:?} {q:?}", d.text()));
        answer(ed, "discard");
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("t");
        check("N3-tab-closed-at-the-end", !ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d)), "");
        close_dialogs(ed);
        hexes_close();
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ N9, 13
fn hexsave() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let p = dir().join("s.bin");
        std::fs::write(&p, b"\x00\x01\x02\x03save-me").unwrap();
        let _ = std::fs::remove_file(dir().join("s-hard.bin"));
        std::fs::hard_link(&p, dir().join("s-hard.bin")).unwrap();
        let _ = crate::hexview::open_path(ed, &p);
        W::Until(Box::new(|| crate::hexview::last().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        use std::os::unix::fs::MetadataExt;
        let p = dir().join("s.bin");
        let ino0 = std::fs::metadata(&p).unwrap().ino();
        let h = crate::hexview::last().unwrap();
        h.set_cursor(0);
        h.put(0x41);
        // the button returns at once – the writing runs in the background
        let t = Instant::now();
        crate::hexview::commit_with(ed, &h, crate::hexview::Allow::default());
        let took = t.elapsed();
        let right_away = std::fs::read(&p).unwrap()[0];
        check("N9-save-runs-in-the-background", took < Duration::from_millis(100) && right_away == 0x00, format!("{took:?}, byte at once {right_away:02x}"));
        put_ino(ino0);
        W::Until(Box::new(move || std::fs::read(dir().join("s.bin")).map(|b| b[0] == 0x41).unwrap_or(false) && !crate::hexview::last().unwrap().modified.get()), 5000)
    }));
    s.push_back(Box::new(|_ed| {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(dir().join("s.bin")).unwrap();
        let partner = std::fs::read(dir().join("s-hard.bin")).unwrap();
        // (13) GIO writes a file with hard links in place: the inode stays, the partner sees it
        check("13-hard-link-keeps-inode", m.ino() == get_ino() && m.nlink() == 2 && partner[0] == 0x41, format!("ino same {} nlink {}", m.ino() == get_ino(), m.nlink()));
        W::Ms(10)
    }));
    // a failed backup asks („Ohne Sicherung speichern“)
    s.push_back(Box::new(|ed| {
        let blocker = dir().join("not-a-folder");
        std::fs::write(&blocker, b"x").unwrap();
        {
            let mut st = ed.settings.borrow_mut();
            st.backup_mode = 2;
            st.backup_dir = blocker.join("sub").display().to_string();
        }
        let h = crate::hexview::last().unwrap();
        h.set_cursor(1);
        h.put(0x42);
        crate::hexview::commit_with(ed, &h, crate::hexview::Allow::default());
        W::Until(Box::new(|| crate::hexview::last().is_some_and(|h| !h.is_saving())), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let q = question(ed);
        let disk = std::fs::read(dir().join("s.bin")).unwrap();
        check("N9-backup-failure-asks", q.as_ref().is_some_and(|(_, ids)| ids.iter().any(|x| x == "force")) && disk[1] == 0x01, format!("{q:?} byte {:02x}", disk[1]));
        answer(ed, "force");
        W::Until(Box::new(|| std::fs::read(dir().join("s.bin")).map(|b| b[1] == 0x42).unwrap_or(false)), 5000)
    }));
    s.push_back(Box::new(|ed| {
        check("N9-without-backup-saved", std::fs::read(dir().join("s.bin")).map(|b| b[1] == 0x42).unwrap_or(false), "");
        {
            let mut st = ed.settings.borrow_mut();
            st.backup_mode = 0;
            st.backup_dir = String::new();
        }
        close_dialogs(ed);
        // another program saves the file anew (atomically: a new inode)
        let p = dir().join("s.bin");
        std::fs::write(dir().join("s.tmp"), b"\x00\x01\x02\x03ANDERS").unwrap();
        std::fs::rename(dir().join("s.tmp"), &p).unwrap();
        let h = crate::hexview::last().unwrap();
        h.set_cursor(2);
        h.put(0x43);
        crate::hexview::commit_with(ed, &h, crate::hexview::Allow::default());
        W::Until(Box::new(|| crate::hexview::last().is_some_and(|h| !h.is_saving())), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let q = question(ed);
        let disk = std::fs::read(dir().join("s.bin")).unwrap();
        check("N9-replaced-file-offers-overwrite", q.as_ref().is_some_and(|(_, ids)| ids.iter().any(|x| x == "force") && ids.iter().any(|x| x == "reload")) && disk.ends_with(b"ANDERS"), format!("{q:?}"));
        answer(ed, "force");
        W::Until(Box::new(|| std::fs::read(dir().join("s.bin")).map(|b| b.get(2) == Some(&0x43)).unwrap_or(false)), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let disk = std::fs::read(dir().join("s.bin")).unwrap();
        check("N9-overwrite-written", disk.get(2) == Some(&0x43), format!("{:02x?}", &disk[..4]));
        close_dialogs(ed);
        hexes_close();
        W::Ms(10)
    }));
    s
}

thread_local! {
    static INO: Cell<u64> = const { Cell::new(0) };
}
fn put_ino(i: u64) {
    INO.with(|x| x.set(i));
}
fn get_ino() -> u64 {
    INO.with(|x| x.get())
}

// ------------------------------------------------------------------ N6 (run with -fullReadOnly)
fn walk(d: &std::path::Path) -> Vec<String> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(walk(&p));
            } else {
                v.push(p.display().to_string());
            }
        }
    }
    v
}

fn ro() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        let data = glib::user_data_dir();
        let before = walk(&data);
        let xml = "<NotepadPlus><AutoComplete language=\"Python\"><KeyWord name=\"rofunktion\"/></AutoComplete></NotepadPlus>";
        let r1 = crate::autocomplete::import_for("python", xml);
        // the import of the preferences stores in a worker thread
        let x2 = xml.to_string();
        let r2 = std::thread::spawn(move || crate::autocomplete::store_api("python", &x2)).join().unwrap_or(Err("thread".into()));
        let new: Vec<String> = walk(&data).into_iter().filter(|f| !before.contains(f)).collect();
        check("N6-autocomplete-not-stored-in-a-run-that-writes-nothing", r1.is_err() && r2.is_err() && new.is_empty(), format!("{r1:?} {r2:?} new {new:?}"));
        let msg = crate::fileio::config_writes_blocked().unwrap_or_default();
        check("N6-message-says-read-only-not-further-window", msg.contains("-fullReadOnly") && !msg.contains(crate::i18n::t("weiteres Fenster").trim()), msg);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 10 (and N9 with 100 MB)
fn hexbig() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let line = "0123456789 abcdefghij ÄÖÜ äöü ß 0123456789 abcdefghij klmnopqrstuvwxyz\n";
        let n = 100 * 1024 * 1024 / line.len();
        let d = doc(ed, &line.repeat(n), Eol::Lf);
        put("big", &d);
        ed.select_doc(&d);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let _ = crate::hexview::open_doc(ed);
        W::Ms(1500)
    }));
    // changes far apart: start and middle
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        h.set_cursor(3);
        h.put(b'Y');
        h.set_cursor(50_000_000);
        h.insert_byte(b'W');
        gap_reset();
        let t = Instant::now();
        let done = Rc::new(Cell::new(false));
        let d2 = done.clone();
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), move |_| d2.set(true));
        put_t(t, done);
        W::Until(Box::new(|| done_flag()), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let took = took();
        let ok = d.buffer.text(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(6), true) == "012Y45";
        check("10-far-apart-changes-ui-pause-under-200ms", gap() < 200 && ok, format!("longest pause {} ms, done in {took:?}, start right {ok}", gap()));
        let _ = ed;
        W::Ms(500)
    }));
    // „Trotzdem übernehmen“ of 100 MB: the document changed at the start, the bytes at 10
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.start_iter(), "!"));
        let h = crate::hexview::last().unwrap();
        h.set_cursor(10);
        h.put(b'V');
        gap_reset();
        let t = Instant::now();
        let done = Rc::new(Cell::new(false));
        let d2 = done.clone();
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow { stale: true, ..Default::default() }, move |_| d2.set(true));
        put_t(t, done);
        W::Until(Box::new(|| done_flag()), 60000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let took = took();
        let start = d.buffer.text(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(12), true).to_string();
        check("10-force-100mb-ui-pause-under-200ms", gap() < 200 && start == "012Y456789Va", format!("longest pause {} ms, done in {took:?}, start {start:?}", gap()));
        // one step of the document's undo takes it back
        d.buffer.undo();
        let back = d.buffer.text(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(3), true).to_string();
        check("10-force-is-one-undo-step", back == "!01", back);
        close_dialogs(ed);
        hexes_close();
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        // N9: a 100 MB file saved in the background
        let p = dir().join("big.bin");
        let v: Vec<u8> = (0..100 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&p, &v).unwrap();
        let _ = crate::hexview::open_path(ed, &p);
        W::Until(Box::new(|| crate::hexview::last().is_some()), 30000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        h.set_cursor(99 * 1024 * 1024);
        h.put(0xEE);
        gap_reset();
        let t = Instant::now();
        let done = Rc::new(Cell::new(false));
        let d2 = done.clone();
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), move |_| d2.set(true));
        put_t(t, done);
        W::Until(Box::new(|| done_flag()), 60000)
    }));
    s.push_back(Box::new(|_ed| {
        let ok = std::fs::read(dir().join("big.bin")).map(|b| b[99 * 1024 * 1024] == 0xEE).unwrap_or(false);
        check("N9-100mb-file-save-ui-pause-under-200ms", gap() < 200 && ok, format!("longest pause {} ms, done in {:?}, byte {ok}", gap(), took()));
        hexes_close();
        let _ = std::fs::remove_file(dir().join("big.bin"));
        W::Ms(10)
    }));
    s
}

thread_local! {
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static T1: Cell<Option<Duration>> = const { Cell::new(None) };
    static DONE: std::cell::RefCell<Option<Rc<Cell<bool>>>> = const { std::cell::RefCell::new(None) };
}
fn put_t(t: Instant, done: Rc<Cell<bool>>) {
    T0.with(|x| x.set(Some(t)));
    T1.with(|x| x.set(None));
    DONE.with(|x| *x.borrow_mut() = Some(done));
}
fn done_flag() -> bool {
    let d = DONE.with(|x| x.borrow().as_ref().is_some_and(|d| d.get()));
    if d && T1.with(|x| x.get()).is_none() {
        let t = T0.with(|x| x.get()).map(|t| t.elapsed());
        T1.with(|x| x.set(t));
    }
    d
}
fn took() -> Duration {
    T1.with(|x| x.get()).unwrap_or_default()
}

// ------------------------------------------------------------------ 12
fn fold() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        use crate::udl::*;
        let mut f = Udl { name: "Falten1000".into(), ..Default::default() };
        f.fold.open1 = (0..500).map(|i| format!("auf{i}")).collect();
        f.fold.close1 = (0..500).map(|i| format!("zu{i}")).collect();
        let id = store_in(&crate::udl::dir(), &f, "r33").unwrap();
        crate::udlui::refresh(ed, None);
        let mut text = String::new();
        let mut i = 0;
        while text.len() < 2 * 1024 * 1024 {
            text.push_str(&format!("auf{} zeile {i} text aaa bbb ccc auf{}\n  inhalt zu{} xyz\nzu{}\n", i % 500, (i * 7) % 500, (i * 7) % 500, i % 500));
            i += 1;
        }
        let d = doc(ed, &text, Eol::Lf);
        put("f", &d);
        ed.select_doc(&d);
        if let Some(l) = crate::udl::manager().language(&id) {
            d.set_language_checked(Some(&l));
        }
        W::Ms(5000)
    }));
    s.push_back(Box::new(|ed| {
        gap_reset();
        let t = Instant::now();
        let r = ed.mcp_simple("run_command", &serde_json::json!({ "command": "fold-all" }));
        let call = t.elapsed();
        put_call(call);
        check("12-mcp-fold-all-returns-fast", r.is_ok() && call < Duration::from_millis(200), format!("{:?} in {call:?}", r.map(|_| ())));
        W::Ms(4000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("f");
        let folded = d.is_folded(d.buffer.line_count() - 4) && d.is_folded(0);
        check("12-fold-all-ui-pause-under-200ms", gap() < 200 && folded, format!("longest pause {} ms, first and last block folded {folded}", gap()));
        d.buffer.set_modified(false);
        W::Ms(10)
    }));
    s
}

thread_local! {
    static CALL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}
fn put_call(d: Duration) {
    CALL.with(|x| x.set(d));
}
