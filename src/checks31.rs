// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 31 (Korrekturrunde L, audit of Paket H) in the
//! picture mode (debug builds, KLADDE_SCREENSHOT_ROUND31=<part>, inside
//! tools/isolated.sh): hexdoc (1, 3), hexfile (2), hexbig (11, 9), ws (9),
//! wsquit (9), misc (4, 5, 7, 8), fold (6). UDL round trip (10), workspace
//! names (12), ids: audit31. The name (Teil U): tools/check-name31.py,
//! tools/check-rename31.sh. Writing outside: tools/check-guard31.sh.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r31: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r31");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static N: Cell<usize> = const { Cell::new(0) };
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
    for _ in 0..20 {
        let Some(h) = crate::hexview::last() else { break };
        h.modified.set(false);
        h.window.close();
        if crate::hexview::last().is_some_and(|x| Rc::ptr_eq(&x, &h)) {
            break;
        }
    }
}

pub fn round31_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND31").unwrap_or_default();
    eprintln!("kladde-r31: part {part}");
    let s = match part.as_str() {
        "hexdoc" => hexdoc(),
        "hexfile" => hexfile(),
        "hexbig" => hexbig(),
        "ws" => ws(),
        "wsquit" => wsquit(),
        "misc" => misc(),
        "fold" => fold(),
        _ => VecDeque::new(),
    };
    go(ed.clone(), s, Box::new(|ed| {
        close_dialogs(ed);
        eprintln!("kladde-r31: done");
        crate::hold_screenshot(false);
    }));
}

fn open(ed: &Rc<Editor>, key: &'static str, p: &std::path::Path) {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r31: open {key} ERR {e}"),
    });
}

// ------------------------------------------------------------------ 1, 3: hex of a document
fn hexdoc() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "Hallo Welt\n", Eol::Lf);
        put("a", &d);
        ed.select_doc(&d);
        run(ed, "hex-view");
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("a");
        // typed (or MCP) after the hex window took its bytes
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.start_iter(), "WICHTIG "));
        let h = crate::hexview::last().unwrap();
        h.set_cursor(0);
        h.put(b'h');
        let r = crate::hexview::commit(ed, &h);
        check("1-stale-hex-does-not-overwrite", d.text().contains("WICHTIG"), format!("commit {r:?}, text {:?}", d.text()));
        hexes_close();
        // one hex window per document
        let h1 = crate::hexview::open_doc(ed).unwrap();
        let h2 = crate::hexview::open_doc(ed).unwrap();
        check("1-one-hex-window-per-document", Rc::ptr_eq(&h1, &h2), "the second call shows the first window");
        hexes_close();
        // a change of one byte changes one character of the document (not all of it)
        let text: String = (0..2000).map(|i| format!("Zeile {i} mit Text\n")).collect();
        let d = doc(ed, &text, Eol::Lf);
        put("m", &d);
        ed.select_doc(&d);
        d.toggle_bookmark(1500);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.put(b'z');
        let deleted = Rc::new(Cell::new(0i32));
        let d2 = deleted.clone();
        let id = d.buffer.connect_delete_range(move |_, s, e| d2.set(d2.get() + e.offset() - s.offset()));
        let r = crate::hexview::commit(ed, &h);
        d.buffer.disconnect(id);
        let want = format!("z{}", &text[1..]);
        let ok = d.text() == want && deleted.get() <= 4 && d.bookmark_lines().contains(&1500);
        check("1-commit-changes-only-the-changed-bytes", ok, format!("{r:?}, {} characters deleted, text right {}, bookmark kept {}", deleted.get(), d.text() == want, d.bookmark_lines().contains(&1500)));
        hexes_close();
        W::Ms(200)
    }));
    // 3: UTF-16LE without BOM, BOM inserted in hex
    s.push_back(Box::new(|ed| {
        let p = dir().join("u16.txt");
        let units: Vec<u8> = "ab\r\ncd".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        std::fs::write(&p, &units).unwrap();
        open(ed, "b", &p);
        W::Until(Box::new(|| try_get("b").is_some()), 4000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("b");
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.insert_byte(0xFE);
        h.set_cursor(0);
        h.insert_byte(0xFF);
        let r = crate::hexview::commit(ed, &h);
        check("3-bom-inserted-in-hex-kept", d.bom.get() && d.text() == "ab\r\ncd", format!("{r:?}, bom {}, text {:?}", d.bom.get(), d.text()));
        hexes_close();
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let p = dir().join("bom8.txt");
        std::fs::write(&p, b"\xEF\xBB\xBFzeile1\nzeile2\n").unwrap();
        open(ed, "c", &p);
        W::Until(Box::new(|| try_get("c").is_some()), 4000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(0);
        h.delete_byte();
        h.delete_byte();
        h.delete_byte();
        let r = crate::hexview::commit(ed, &h);
        check("3-bom-removed-in-hex-kept", !d.bom.get() && d.text() == "zeile1\nzeile2\n", format!("{r:?}, bom {}, text {:?}", d.bom.get(), d.text()));
        hexes_close();
        W::Ms(100)
    }));
    // 2: the hex window's own undo; 1: marked old when the document changes, read again
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "abc\n", Eol::Lf);
        ed.select_doc(&d);
        let h = crate::hexview::open_doc(ed).unwrap();
        h.set_cursor(1);
        h.put(b'X');
        h.insert_byte(b'Y');
        let (u1, u2) = (h.undo(), h.undo());
        let back = *h.bytes.borrow() == b"abc\n" && !h.modified.get();
        let r1 = h.redo();
        let again = h.bytes.borrow().get(1) == Some(&b'X');
        check("2-hex-undo-and-redo", u1 && u2 && back && r1 && again, format!("undo {u1} {u2}, back {back}, redo {r1}, again {again}"));
        h.undo();
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.start_iter(), "Z"));
        let stale = h.is_stale();
        h.reload(ed);
        let fresh = *h.bytes.borrow() == b"Zabc\n" && !h.is_stale();
        check("1-hex-marked-old-and-read-again", stale && fresh, format!("marked {stale}, read again {fresh}"));
        hexes_close();
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ 2: hex of a file
fn hexfile() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    let bin: Vec<u8> = (0u8..=255).chain([0, 0, 0xff]).collect();
    let b2 = bin.clone();
    s.push_back(Box::new(move |ed| {
        let p = dir().join("x.bin");
        std::fs::write(&p, &b2).unwrap();
        std::os::unix::fs::symlink(&p, dir().join("x-link.bin")).unwrap();
        std::env::set_var("KLADDE_TEST_CHOOSE", "hex");
        ed.open_file(gio::File::for_path(dir().join("x-link.bin")), |_| {});
        W::Ms(1500)
    }));
    let b3 = bin.clone();
    s.push_back(Box::new(move |ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let Some(h) = crate::hexview::last() else {
            check("2-hex-file-opened", false, "no hex window");
            return W::Ms(10);
        };
        let p = dir().join("x.bin");
        // changed by another program while the hex window is open
        std::thread::sleep(Duration::from_millis(20));
        let mut ext = b3.clone();
        ext.extend_from_slice(b"EXTERN");
        std::fs::write(&p, &ext).unwrap();
        h.set_cursor(0);
        h.put(0xAA);
        let r = crate::hexview::commit(ed, &h);
        let disk = std::fs::read(&p).unwrap_or_default();
        check("2-external-change-not-overwritten", r.is_err() && disk.ends_with(b"EXTERN"), format!("{r:?}"));
        // read-only file: a message that says so
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o444)).unwrap();
        let r = crate::hexview::commit(ed, &h);
        let msg = r.as_ref().err().cloned().unwrap_or_default();
        check("2-read-only-file-clear-message", r.is_err() && (msg.contains("schreibgeschützt") || msg.contains("Schreibrecht")) && !msg.contains("Ebenen"), &msg);
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
        // deleted meanwhile: not silently made again
        let _ = std::fs::remove_file(&p);
        let r = crate::hexview::commit(ed, &h);
        check("2-deleted-file-not-recreated-silently", r.is_err() && !p.exists(), format!("{r:?}, exists {}", p.exists()));
        // the file replaced by a link to another file
        let other = dir().join("other.txt");
        std::fs::write(&other, b"other content").unwrap();
        std::os::unix::fs::symlink(&other, &p).unwrap();
        let r = crate::hexview::commit(ed, &h);
        check("2-file-swapped-for-a-link-refused", r.is_err() && std::fs::read(&other).unwrap_or_default() == b"other content", format!("{r:?}"));
        hexes_close();
        W::Ms(200)
    }));
    s
}

// ------------------------------------------------------------------ 11, 9: hex of big things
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
    s.push_back(Box::new(|_| {
        let Some(h) = crate::hexview::last() else { return W::Ms(10) };
        let n = h.bytes.borrow().len();
        let t = Instant::now();
        for k in 0..10 {
            h.set_cursor(n - 1 - k * 1000);
        }
        let per = t.elapsed().as_millis() / 10;
        check("11-cursor-near-the-end-of-100mb", per < 50, format!("{per} ms per move"));
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let Some(h) = crate::hexview::last() else { return W::Ms(10) };
        h.set_cursor(5);
        h.put(b'X');
        gap_reset();
        let t = Instant::now();
        let r = crate::hexview::commit(ed, &h);
        let ms = t.elapsed().as_millis();
        let d = get("big");
        let ok = r.is_ok() && d.line_text(0).starts_with("01234X");
        check("11-commit-of-100mb-under-200ms", ok && ms < 200, format!("{:?} in {ms} ms", r.map_err(|e| e.chars().take(80).collect::<String>())));
        hexes_close();
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(1000)
    }));
    // 9: "Als Hex öffnen" of a big file does not stop the window
    s.push_back(Box::new(|ed| {
        let p = dir().join("big.bin");
        let chunk: Vec<u8> = (0..1024 * 1024).map(|i| (i % 251) as u8).collect();
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&p).unwrap();
            for _ in 0..300 {
                f.write_all(&chunk).unwrap();
            }
        }
        gap_reset();
        let t = Instant::now();
        let _ = crate::hexview::open_path(ed, &p);
        N.with(|n| n.set(t.elapsed().as_millis() as usize));
        W::Until(Box::new(|| crate::hexview::last().is_some_and(|h| h.bytes.borrow().len() == 300 * 1024 * 1024)), 20_000)
    }));
    s.push_back(Box::new(|_| {
        let call = N.with(|n| n.get());
        let opened = crate::hexview::last().is_some_and(|h| h.bytes.borrow().len() == 300 * 1024 * 1024);
        check("9-hex-of-a-300mb-file-not-in-the-window-thread", opened && call < 100 && gap() < 300, format!("opened {opened}, the call took {call} ms, longest pause {} ms", gap()));
        hexes_close();
        let _ = std::fs::remove_file(dir().join("big.bin"));
        W::Ms(300)
    }));
    s
}

/// Runs `action` ("project.new" …) of the first project panel.
fn project_action(ed: &Rc<Editor>, action: &str) -> bool {
    let Some(page) = ed.side_stack.child_by_name("project1") else { return false };
    let mut todo = vec![page];
    while let Some(w) = todo.pop() {
        if w.activate_action(action, None).is_ok() {
            return true;
        }
        let mut c = w.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            todo.push(x);
        }
    }
    false
}

// ------------------------------------------------------------------ 9: project panels
fn ws() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        run(ed, "project-panel-1");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        // a big workspace: loading it does not stop the window
        let one = "<File name=\"a.txt\"/>";
        let x = format!("<NotepadPlus><Project name=\"gross\">{}</Project></NotepadPlus>", one.repeat(7 * 1024 * 1024 / one.len()));
        let p = dir().join("gross.workspace");
        std::fs::write(&p, &x).unwrap();
        gap_reset();
        let t = Instant::now();
        let _ = load(ed, 0, &p);
        N.with(|n| n.set(t.elapsed().as_millis() as usize));
        W::Until(Box::new(|| panel(0).is_some_and(|p| p.borrow().file.is_some())), 20_000)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        let call = N.with(|n| n.get());
        let loaded = panel(0).is_some_and(|p| p.borrow().ws.len() == 1);
        check("9-workspace-load-not-in-the-window-thread", loaded && call < 100 && gap() < 300, format!("loaded {loaded}, the call took {call} ms, longest pause {} ms", gap()));
        // "Neuer Arbeitsbereich" with unsaved changes asks (answer: cancel)
        // (the big workspace is at the node limit: a small one with a change)
        if let Some(p) = panel(0) {
            p.borrow_mut().ws = vec![PNode::Project { name: "ungespeichert".into(), children: vec![] }];
            p.borrow_mut().dirty = true;
        }
        std::env::set_var("KLADDE_TEST_CHOOSE", "cancel");
        let found = project_action(ed, "project.new");
        eprintln!("kladde-r31: (project.new found {found})");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let kept = panel(0).is_some_and(|p| p.borrow().ws.iter().any(|n| n.name() == "ungespeichert"));
        let asked = crate::fileio::logged().iter().any(|l| l.contains("Arbeitsbereich"));
        check("9-new-asks-before-dropping-unsaved-project", kept && asked, format!("project kept {kept}, asked {asked}"));
        close_dialogs(ed);
        W::Ms(100)
    }));
    s
}

/// 9: quitting with an unsaved project panel asks (answer: cancel – the window stays).
fn wsquit() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        run(ed, "project-panel-1");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        if let Some(p) = panel(0) {
            add(&mut p.borrow_mut().ws, &[], PNode::Project { name: "ungespeichert".into(), children: vec![] });
            p.borrow_mut().dirty = true;
        }
        std::env::set_var("KLADDE_TEST_CHOOSE", "cancel");
        // (the picture mode closes without questions – this check plays a normal window)
        ed.closing.set(false);
        crate::projects::confirm_quit_for_checks(ed);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let asked = crate::fileio::logged().iter().any(|l| l.contains("Arbeitsbereich"));
        let kept = crate::projects::panel(0).is_some_and(|p| p.borrow().dirty);
        check("9-quit-asks-for-unsaved-project", asked && kept, format!("asked {asked}, still unsaved in the panel {kept}"));
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 4, 5, 7, 8
fn misc() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        // 4: the debug info: no user name, no computer name
        let t = crate::debuginfo::text(ed);
        let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim().to_string();
        let user = glib::user_name().to_string_lossy().to_string();
        let hits: Vec<&str> = [host.as_str(), user.as_str()].into_iter().filter(|v| v.len() > 2 && t.contains(*v)).collect();
        check("4-debug-info-without-user-and-computer-name", hits.is_empty(), format!("found {hits:?}"));
        // 5: a scheme whose id climbs out of the folder
        let ud = crate::stylecfg::user_dir();
        let _ = std::fs::create_dir_all(&ud);
        std::fs::write(ud.join("evil.xml"), "<?xml version=\"1.0\"?><style-scheme id=\"../../../r31-ausbruch\" name=\"Evil\" version=\"1.0\"><style name=\"text\" foreground=\"#ff0000\"/></style-scheme>").unwrap();
        let sm = sourceview5::StyleSchemeManager::default();
        sm.force_rescan();
        ed.settings.borrow_mut().scheme = "../../../r31-ausbruch".into();
        let base = crate::stylecfg::base_scheme(ed);
        let mut st = BTreeMap::new();
        st.insert("text".to_string(), crate::stylecfg::Attr { fg: Some("#123456".into()), ..Default::default() });
        let r = crate::stylecfg::store(ed, &base, &st);
        let outside = ud.join("../../../r31-ausbruch-kladde-angepasst.xml");
        check("5-customised-scheme-stays-in-the-style-folder", !outside.exists(), format!("base {base}, {r:?}, outside {}", outside.exists()));
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_file(ud.join("evil.xml"));
        sm.force_rescan();
        ed.settings.borrow_mut().scheme = String::new();
        ed.apply_scheme();
        // 8: "Als eigenes Schema kopieren" twice with names of the same letters
        let base = crate::stylecfg::base_scheme(ed);
        let r1 = crate::stylecfg::copy_scheme(ed, &base, "Mein Schema");
        let f = crate::stylecfg::user_dir().join("kladde-user-mein-schema.xml");
        let _ = std::fs::write(&f, std::fs::read_to_string(&f).unwrap_or_default().replace("</style-scheme>", "<!-- MEINE ARBEIT --></style-scheme>"));
        let r2 = crate::stylecfg::copy_scheme(ed, &base, "mein schema!");
        let kept = std::fs::read_to_string(&f).unwrap_or_default().contains("MEINE ARBEIT");
        check("8-copy-scheme-never-overwrites-another", kept && r1.is_ok() && r2.is_ok() && r1 != r2, format!("{r1:?} {r2:?}, first copy kept {kept}"));
        // 7: a further instance writes no languages or schemes of the main one
        crate::instance::set_further(true);
        let u = crate::udl::Udl { name: "Nebenfenster".into(), ..Default::default() };
        let r3 = crate::udl::store_in(&crate::udl::dir(), &u, "r31");
        let r4 = crate::stylecfg::copy_scheme(ed, &base, "Nebenfenster");
        let r5 = crate::udl::remove_in(&crate::udl::dir(), "udl-nebenfenster");
        crate::instance::set_further(false);
        let written = crate::udl::dir().join("udl-nebenfenster.lang").exists() || crate::stylecfg::user_dir().join("kladde-user-nebenfenster.xml").exists();
        check("7-further-instance-writes-no-udl-or-style-files", r3.is_err() && r4.is_err() && !written, format!("udl {r3:?}, style {r4:?}, remove {r5:?}, written {written}"));
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ 6: fold words
fn fold() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        use crate::udl::*;
        let mut f = Udl { name: "Falten31".into(), ..Default::default() };
        f.fold.open1 = (0..500).map(|i| format!("auf{i}")).collect();
        f.fold.close1 = (0..500).map(|i| format!("zu{i}")).collect();
        let v = validate(&f);
        let id = store_in(&crate::udl::dir(), &f, "r31").unwrap_or_default();
        crate::udlui::refresh(ed, None);
        let mut text: String = (0..55_000).map(|i| format!("zeile {i} mit etwas text ohne\n")).collect();
        text.push_str("auf7\nx\nzu7\n");
        let d = doc(ed, &text, Eol::Lf);
        put("f", &d);
        ed.select_doc(&d);
        if let Some(l) = crate::udl::manager().language(&id) {
            d.set_language_checked(Some(&l));
        }
        eprintln!("kladde-r31: (fold words 1000, validate {v:?}, {} KB, language {:?})", text.len() / 1024, d.language_id());
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("f");
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.start_iter(), "x"));
        gap_reset();
        run(ed, "fold-all");
        W::Ms(3000)
    }));
    s.push_back(Box::new(|_| {
        let d = get("f");
        let folded = d.is_folded(d.buffer.line_count() - 4);
        check("6-fold-all-2mb-1000-words-no-stall", gap() < 200 && folded, format!("longest pause {} ms, the block folded {folded}", gap()));
        W::Ms(10)
    }));
    s
}
