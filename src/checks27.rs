// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 27 (Korrekturrunde I, audit of Paket G) in the
//! picture mode (debug builds, KLADDE_SCREENSHOT_ROUND27=<part>, inside
//! tools/isolated.sh). Every part runs in a process of its own (a part that
//! made the old Kladde++ abort or grow can't hide the others):
//! tags (1), export (4), exportbig (2, memory), tagsbig (5), clip (6),
//! nonprint (7), spell (8), bidi (9), results (10).

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r27: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r27");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn w(p: &Path, s: &[u8]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0)
}

fn pump() {
    while glib::MainContext::default().iteration(false) {}
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static PEAK: Cell<u64> = const { Cell::new(0) };
    static BASE: Cell<u64> = const { Cell::new(0) };
    static FLAG: Cell<u32> = const { Cell::new(0) };
    static MAXN: Cell<usize> = const { Cell::new(0) };
    static HL: Cell<u64> = const { Cell::new(0) };
    static GAPS: std::cell::RefCell<Vec<u128>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
    let r = rss_kb();
    PEAK.with(|p| p.set(r));
    BASE.with(|b| b.set(r));
}
/// The highest resident memory since `gap_reset` above the value then (MB).
fn peak_growth_mb() -> u64 {
    PEAK.with(|p| p.get()).saturating_sub(BASE.with(|b| b.get())) / 1024
}

fn lang(ed: &Rc<Editor>, d: &crate::document::Document, id: &str) {
    ed.set_language(Some(d), id);
}

fn end_of_line(d: &crate::document::Document, l: i32) -> gtk::TextIter {
    let mut it = d.buffer.iter_at_line(l).unwrap();
    if !it.ends_line() {
        it.forward_to_line_end();
    }
    it
}

/// A ">" typed on the keyboard: GTK's text view gets it from its input
/// method's "commit" (the same path as a real key press or an IME).
fn type_gt(d: &crate::document::Document) {
    crate::multicursor::emit_commit(&d.view, ">");
}

/// The revealed banners above a document's text (their titles).
fn banners(d: &crate::document::Document) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<gtk::Widget> = vec![d.root.clone().upcast()];
    while let Some(wd) = stack.pop() {
        if let Some(b) = wd.downcast_ref::<adw::Banner>() {
            if b.is_revealed() {
                out.push(b.title().to_string());
            }
        }
        let mut c = wd.first_child();
        while let Some(x) = c {
            c = x.next_sibling();
            stack.push(x);
        }
    }
    out
}

pub fn round27_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        let r = rss_kb();
        PEAK.with(|p| p.set(p.get().max(r)));
        if let Some(ed) = crate::fileio::the_editor() {
            let n = ed.results.entries.borrow().len();
            MAXN.with(|m| m.set(m.get().max(n)));
        }
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND27").unwrap_or_default();
    eprintln!("kladde-r27: part {part}");
    let s = match part.as_str() {
        "tags" => tags(),
        "tagsbig" => tagsbig(),
        "export" => export(),
        "exportbig" => exportbig(),
        "clip" => clip(),
        "nonprint" => nonprint(),
        "spell" => spell(),
        "bidi" => bidi(),
        "results" => results(),
        _ => VecDeque::new(),
    };
    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r27: done");
        crate::hold_screenshot(false);
    }));
}

// ------------------------------------------------------------------ 1 tags
fn tags() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        ed.settings.borrow_mut().auto_close_tags = true;
        let d = doc(ed, "<p\n", Eol::Lf);
        lang(ed, &d, "html");
        put("u", &d);
        ed.select_doc(&d);
        d.buffer.place_cursor(&end_of_line(&d, 0));
        type_gt(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("u");
        let typed = d.text();
        let mut seq = Vec::new();
        for a in ["undo", "undo", "redo", "redo"] {
            run(ed, a);
            pump();
            std::thread::sleep(Duration::from_millis(30));
            pump();
            seq.push(d.text());
        }
        check("1-typed-gt-closes", typed == "<p></p>\n", format!("{typed:?}"));
        // (GTK keeps the typed ">" and its closing tag as one step)
        let ok = seq.iter().all(|t| ["<p\n", "<p>\n", "<p></p>\n"].contains(&t.as_str())) && seq[1] == "<p\n" && seq[3] == "<p></p>\n";
        check("1-undo-redo-of-typing-restores", ok, format!("{seq:?}"));
        // the ">" of an existing element deleted and brought back by undo/redo
        let e = doc(ed, "<p>Text</p>\n", Eol::Lf);
        lang(ed, &e, "html");
        put("e", &e);
        ed.select_doc(&e);
        let (mut a, mut b) = (e.buffer.iter_at_offset(2), e.buffer.iter_at_offset(3));
        e.buffer.begin_user_action();
        e.buffer.delete_interactive(&mut a, &mut b, true);
        e.buffer.end_user_action();
        let mut seq2 = vec![e.text()];
        for a in ["undo", "redo", "undo"] {
            run(ed, a);
            pump();
            seq2.push(e.text());
        }
        let want2 = ["<pText</p>\n", "<p>Text</p>\n", "<pText</p>\n", "<p>Text</p>\n"];
        check("1-undo-redo-never-closes", seq2 == want2, format!("{seq2:?}"));
        // paste of ">"
        let p = doc(ed, "<div\n", Eol::Lf);
        lang(ed, &p, "html");
        put("p", &p);
        ed.select_doc(&p);
        p.buffer.place_cursor(&end_of_line(&p, 0));
        ed.window.clipboard().set_text(">");
        W::Ms(200)
    }));
    s.push_back(Box::new(|_| {
        let p = get("p");
        p.view.emit_paste_clipboard();
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let p = get("p");
        check("1-paste-never-closes", p.text() == "<div>\n", format!("{:?}", p.text()));
        // clipboard history
        let h = doc(ed, "<span\n", Eol::Lf);
        lang(ed, &h, "html");
        put("h", &h);
        ed.select_doc(&h);
        h.buffer.place_cursor(&end_of_line(&h, 0));
        crate::cliphist::clear();
        crate::cliphist::add(">");
        crate::cliphist::insert(ed, 0);
        pump();
        // an insert by a program (no key, no input method)
        let n = doc(ed, "<em\n", Eol::Lf);
        lang(ed, &n, "html");
        put("n", &n);
        n.buffer.place_cursor(&end_of_line(&n, 0));
        n.buffer.begin_user_action();
        n.buffer.insert_interactive_at_cursor(">", true);
        n.buffer.end_user_action();
        pump();
        // "Alle ersetzen" with ">"
        let r = doc(ed, "<b§\n<i§\n", Eol::Lf);
        lang(ed, &r, "html");
        put("r", &r);
        let q = crate::searchcore::Query { text: "§".into(), mode: crate::searchcore::Mode::Normal, ..Default::default() };
        let _ = crate::docreplace::replace_all(&r, &q, ">", None, crate::macro_rec::Origin::Command);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        check("1-history-insert-never-closes", get("h").text() == "<span>\n", format!("{:?}", get("h").text()));
        check("1-program-insert-never-closes", get("n").text() == "<em>\n", format!("{:?}", get("n").text()));
        check("1-replace-all-never-closes", get("r").text() == "<b>\n<i>\n", format!("{:?}", get("r").text()));
        // MCP undo/redo of a deleted ">"
        let m = doc(ed, "<ul>x</ul>\n", Eol::Lf);
        lang(ed, &m, "html");
        put("m", &m);
        ed.select_doc(&m);
        let (mut a, mut b) = (m.buffer.iter_at_offset(3), m.buffer.iter_at_offset(4));
        m.buffer.begin_user_action();
        m.buffer.delete_interactive(&mut a, &mut b, true);
        m.buffer.end_user_action();
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let m = get("m");
        let mut seq = vec![m.text()];
        for a in ["undo", "redo", "undo"] {
            let _ = ed.mcp_simple("run_command", &serde_json::json!({ "command": a }));
            pump();
            seq.push(m.text());
        }
        let want = ["<ulx</ul>\n", "<ul>x</ul>\n", "<ulx</ul>\n", "<ul>x</ul>\n"];
        check("1-mcp-undo-redo-never-closes", seq == want, format!("{seq:?}"));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        // two documents in the same turn of the main loop
        let a = doc(ed, "<i\n", Eol::Lf);
        let b = doc(ed, "<em\n", Eol::Lf);
        lang(ed, &a, "html");
        lang(ed, &b, "html");
        put("a", &a);
        put("b", &b);
        a.buffer.place_cursor(&end_of_line(&a, 0));
        b.buffer.place_cursor(&end_of_line(&b, 0));
        type_gt(&a);
        type_gt(&b);
        // script, style, PI, CDATA, comment, attribute value
        let mut docs = Vec::new();
        for (k, t, l) in [
            ("sc", "<script>\nif (i<n && x\n</script>\n", 1),
            ("st", "<style>\np<b\n</style>\n", 1),
            ("pi", "<?php if ($a<b\n", 0),
            ("cd", "<x><![CDATA[ a<b\n", 0),
            ("cm", "<!-- <b\n", 0),
            ("at", "<a title=\"<b\n", 0),
        ] {
            let d = doc(ed, t, Eol::Lf);
            lang(ed, &d, "html");
            d.buffer.place_cursor(&end_of_line(&d, l));
            type_gt(&d);
            pump();
            put(k, &d);
            docs.push(k);
        }
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a").text(), get("b").text());
        check("1-two-documents-at-once", a == "<i></i>\n" && b == "<em></em>\n", format!("{a:?} {b:?}"));
        let want = [
            ("sc", "<script>\nif (i<n && x>\n</script>\n"),
            ("st", "<style>\np<b>\n</style>\n"),
            ("pi", "<?php if ($a<b>\n"),
            ("cd", "<x><![CDATA[ a<b>\n"),
            ("cm", "<!-- <b>\n"),
            ("at", "<a title=\"<b>\n"),
        ];
        let bad: Vec<String> = want.iter().filter(|(k, t)| get(k).text() != *t).map(|(k, _)| format!("{k}: {:?}", get(k).text())).collect();
        check("1-only-in-markup", bad.is_empty(), format!("{bad:?}"));
        // several cursors still get their closing tags
        let m = doc(ed, "<p\n<li\n", Eol::Lf);
        lang(ed, &m, "html");
        ed.select_doc(&m);
        let v = m.active_view();
        let r = |o: i32| crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 };
        let (e0, e1) = (end_of_line(&m, 0).offset(), end_of_line(&m, 1).offset());
        crate::multicursor::set_ranges(&v, &m, vec![r(e0), r(e1)], 1);
        crate::multicursor::commit_from_input(ed, &v, &m, ">");
        put("mc", &m);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let m = get("mc");
        check("1-several-cursors-typed", m.text() == "<p></p>\n<li></li>\n", format!("{:?}", m.text()));
        crate::multicursor::clear(&m.active_view());
        ed.settings.borrow_mut().auto_close_tags = false;
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 5 tags in big documents
fn tagsbig() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        // 546 KB: 78 000 open <a> and as many closing </b> (no partner anywhere)
        let n = 78_000;
        // (round 28: a line break every 100 tags – GtkSourceView gives up on
        // one line of 546 KB with a CRITICAL, and checks fail on those now)
        let open: String = (0..n / 100).map(|_| "<a>".repeat(100) + "\n").collect();
        let close: String = (0..n / 100).map(|_| "</b>".repeat(100) + "\n").collect();
        let t = open + &close;
        let d = doc(ed, &t, Eol::Lf);
        lang(ed, &d, "xml");
        put("x", &d);
        ed.select_doc(&d);
        // 16 000 closing tags before the cursor, 60 000 opening ones in the window
        d.buffer.place_cursor(&d.buffer.iter_at_offset((3 * n + n / 100 + 4 * 16_000 + 160) as i32 + 2));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        gap_reset();
        let t = Instant::now();
        run(ed, "tag-goto-match");
        let a = t.elapsed().as_millis();
        let t = Instant::now();
        run(ed, "tag-select-content");
        let b = t.elapsed().as_millis();
        FLAG.with(|f| f.set((a.max(b)) as u32));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let call = FLAG.with(|f| f.get());
        check("5-tag-commands-546kb-without-stall", call < 200 && gap() < 250, format!("longest call {call} ms, longest pause {} ms", gap()));
        // the function list of the same document
        let d = get("x");
        let text = d.text();
        let t = Instant::now();
        let (e, cut) = crate::funclist::extract_tree("xml", &text, Some(Instant::now() + Duration::from_millis(150)));
        let ms = t.elapsed().as_millis();
        check("5-function-list-546kb", ms < 200, format!("{} entries, cut {cut}, {ms} ms", e.len()));
        let _ = ed;
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 4 export: targets, links, CR
fn export() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let b = dir().join("ex");
        w(&b.join("self.html"), b"<p>ORIGINAL</p>\n");
        w(&b.join("offen.txt"), b"OFFEN\n");
        w(&b.join("ziel_fremd.txt"), b"FREMDE DATEI\n");
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(b.join("ziel_fremd.txt"), std::fs::Permissions::from_mode(0o600));
        let _ = std::fs::remove_file(b.join("link.html"));
        let _ = std::os::unix::fs::symlink(b.join("ziel_fremd.txt"), b.join("link.html"));
        w(&b.join("priv.html"), b"alt\n");
        let _ = std::fs::set_permissions(b.join("priv.html"), std::fs::Permissions::from_mode(0o600));
        for (f, k) in [("self.html", "self"), ("offen.txt", "offen")] {
            ed.open_file(gio::File::for_path(b.join(f)), move |r| {
                if let Ok(d) = r {
                    put(k, &d);
                }
            });
        }
        W::Until(Box::new(|| try_get("self").is_some() && try_get("offen").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("self");
        ed.select_doc(&d);
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(dir().join("ex/self.html")), false, |ok| FLAG.with(|f| f.set(f.get() + if ok { 1 } else { 100 })));
        crate::export::export_to(ed, &d, &gio::File::for_path(dir().join("ex/offen.txt")), false, |ok| FLAG.with(|f| f.set(f.get() + if ok { 1 } else { 100 })));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) >= 101 || FLAG.with(|f| f.get()) == 2), 8000)
    }));
    s.push_back(Box::new(|_| W::Ms(1500)));
    s.push_back(Box::new(|ed| {
        let b = dir().join("ex");
        let own = std::fs::read_to_string(b.join("self.html")).unwrap_or_default();
        let open = std::fs::read_to_string(b.join("offen.txt")).unwrap_or_default();
        check("4-export-onto-own-file-refused", own == "<p>ORIGINAL</p>\n", format!("{own:?}"));
        check("4-export-onto-open-file-refused", open == "OFFEN\n", format!("{open:?}"));
        let d = get("self");
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(b.join("link.html")), true, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 8000)
    }));
    s.push_back(Box::new(|ed| {
        use std::os::unix::fs::PermissionsExt;
        let b = dir().join("ex");
        let still_link = std::fs::symlink_metadata(b.join("link.html")).is_ok_and(|m| m.file_type().is_symlink());
        let target = std::fs::read_to_string(b.join("ziel_fremd.txt")).unwrap_or_default();
        let mode = std::fs::metadata(b.join("ziel_fremd.txt")).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
        check("4-export-through-link-like-saving", still_link && target.starts_with("{\\rtf1") && mode == 0o600, format!("link {still_link}, target {:?}, mode {mode:o}", target.chars().take(20).collect::<String>()));
        let d = get("self");
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(b.join("priv.html")), false, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 8000)
    }));
    s.push_back(Box::new(|ed| {
        use std::os::unix::fs::PermissionsExt;
        let b = dir().join("ex");
        let mode = std::fs::metadata(b.join("priv.html")).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
        let body = std::fs::read_to_string(b.join("priv.html")).unwrap_or_default();
        check("4-export-keeps-permissions", mode == 0o600 && body.contains("ORIGINAL"), format!("mode {mode:o}"));
        // a document with CR line endings only
        let d = doc(ed, "eins\rzwei\rdrei\r", Eol::Cr);
        put("cr", &d);
        ed.select_doc(&d);
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(b.join("cr.html")), false, |_| FLAG.with(|f| f.set(f.get() + 1)));
        crate::export::export_to(ed, &d, &gio::File::for_path(b.join("cr.rtf")), true, |_| FLAG.with(|f| f.set(f.get() + 1)));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) >= 2), 8000)
    }));
    s.push_back(Box::new(|_| {
        let b = dir().join("ex");
        let h = std::fs::read_to_string(b.join("cr.html")).unwrap_or_default();
        let r = std::fs::read_to_string(b.join("cr.rtf")).unwrap_or_default();
        let pre = h.split("<pre").nth(1).unwrap_or("").split("</pre>").next().unwrap_or("");
        let ok = pre.contains("eins\nzwei\ndrei") && r.matches("\\par").count() >= 3;
        check("4-cr-only-line-ends", ok, format!("html {:?}, rtf \\par {}", pre.chars().rev().take(40).collect::<String>().chars().rev().collect::<String>(), r.matches("\\par").count()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 2 export memory and pauses
fn exportbig() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        // 11 MB of Rust
        let text: String = (0..170_000).map(|i| format!("fn f{i}(x: u32) -> u32 {{ let s = \"str\"; x + {i} }} // c\n")).collect();
        let p = dir().join("big.rs");
        w(&p, text.as_bytes());
        eprintln!("kladde-r27: (file {} MB)", text.len() / 1_000_000);
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("big", &d);
            }
        });
        W::Until(Box::new(|| try_get("big").is_some()), 60_000)
    }));
    s.push_back(Box::new(|_| W::Ms(2000)));
    {
        // first GtkSourceView's own highlighting of the whole document (the
        // colours the export reads; it stays): measured on its own, so the
        // export's own memory is seen (before round 27: about +460 MB on top)
        s.push_back(Box::new(|_| {
            let d = get("big");
            gap_reset();
            let n = d.buffer.char_count();
            let mut a = 0;
            while a < n {
                let b = (a + 200_000).min(n);
                d.buffer.ensure_highlight(&d.buffer.iter_at_offset(a), &d.buffer.iter_at_offset(b));
                a = b;
            }
            W::Ms(1000)
        }));
        s.push_back(Box::new(|_| {
            HL.with(|h| h.set(peak_growth_mb()));
            eprintln!("kladde-r27: (highlighting the whole document alone: peak +{} MB)", peak_growth_mb());
            W::Ms(10)
        }));
    }
    s.push_back(Box::new(|ed| {
        let d = get("big");
        ed.select_doc(&d);
        gap_reset();
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(dir().join("big.html")), false, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 280_000)
    }));
    s.push_back(Box::new(|ed| {
        let size = std::fs::metadata(dir().join("big.html")).map(|m| m.len() / 1_000_000).unwrap_or(0);
        let grow = peak_growth_mb();
        check("2-export-11mb-memory", FLAG.with(|f| f.get()) == 1 && grow < 300 && size > 10, format!("result {}, the export's own peak +{grow} MB (the highlighting before it +{} MB; resident now {} MB), file {size} MB, longest pause {} ms", FLAG.with(|f| f.get()), HL.with(|h| h.get()), rss_kb() / 1024, gap()));
        let _ = std::fs::remove_file(dir().join("big.html"));
        close_quietly(ed, &get("big"));
        // one line of 1 MB
        let one = doc(ed, &"a+b; ".repeat(200_000), Eol::Lf);
        lang(ed, &one, "c");
        put("one", &one);
        ed.select_doc(&one);
        W::Ms(3000)
    }));
    s.push_back(Box::new(|ed| {
        let one = get("one");
        gap_reset();
        FLAG.with(|f| f.set(0));
        crate::export::export_to(ed, &one, &gio::File::for_path(dir().join("one.rtf")), true, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 200_000)
    }));
    s.push_back(Box::new(|_| {
        check("2-export-1mb-line-without-stall", FLAG.with(|f| f.get()) == 1 && gap() < 100, format!("longest pause {} ms, peak +{} MB", gap(), peak_growth_mb()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 6 clipboard history
fn clip() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        crate::cliphist::clear();
        // a password manager's copy (KeePassXC, KDE: x-kde-passwordManagerHint=secret)
        let providers = [
            gdk::ContentProvider::for_bytes("x-kde-passwordManagerHint", &glib::Bytes::from_static(b"secret")),
            gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &glib::Bytes::from_static(b"GEHEIMPW-123")),
            gdk::ContentProvider::for_value(&"GEHEIMPW-123".to_value()),
        ];
        let _ = ed.window.clipboard().set_content(Some(&gdk::ContentProvider::new_union(&providers)));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let e = crate::cliphist::entries();
        check("6-password-manager-copy-not-kept", !e.iter().any(|x| x.contains("GEHEIMPW")), format!("{e:?}"));
        // 300 MB copied – first without the history (what GTK and the
        // compositor's clipboard manager cost alone), then with it
        crate::cliphist::pause(true);
        let huge = "a".repeat(300 * 1024 * 1024);
        ed.window.clipboard().set_text(&huge);
        drop(huge);
        gap_reset();
        W::Ms(3000)
    }));
    s.push_back(Box::new(|ed| {
        HL.with(|h| h.set(peak_growth_mb()));
        crate::cliphist::pause(false);
        let huge = "b".repeat(300 * 1024 * 1024);
        ed.window.clipboard().set_text(&huge);
        drop(huge);
        gap_reset();
        W::Ms(3000)
    }));
    s.push_back(Box::new(|ed| {
        let (grow, alone) = (peak_growth_mb(), HL.with(|h| h.get()));
        let n = crate::cliphist::entries().len();
        let how = crate::cliphist::last_read();
        check("6-300mb-copy-not-read-by-the-history", grow < alone + 64 && n == 0 && how == "own", format!("peak +{grow} MB with the history, +{alone} MB without it; entries {n}; the history: {how:?}"));
        // reading as for another program's text: stops after 1 MB
        ed.window.clipboard().set_text(&"c".repeat(5 * 1024 * 1024));
        crate::cliphist::read_now(&ed.window.clipboard());
        W::Ms(2000)
    }));
    s.push_back(Box::new(|_| {
        let how = crate::cliphist::last_read();
        check("6-reading-stops-after-1mb", how == "too big" && crate::cliphist::entries().is_empty(), format!("{how:?}"));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 7 symbols of invisible characters
fn nonprint() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        ed.settings.borrow_mut().show_nonprint = true;
        ed.apply_settings_to_all();
        let mut t = String::new();
        t.push_str(&"\u{200b}".repeat(6000));
        t.push('\n');
        t.push_str("x = \"ok\u{202e}\";\n");
        let d = doc(ed, &t, Eol::Lf);
        put("b", &d);
        ed.select_doc(&d);
        d.view.set_wrap_mode(gtk::WrapMode::None);
        d.buffer.place_cursor(&d.buffer.start_iter());
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        let d = get("b");
        let v = crate::viewdraw::nonprint_symbols(&d.view);
        let rlo = v.iter().any(|x| x.2 == "RLO");
        let line0 = v.iter().filter(|x| x.0 == 0).count();
        check("7-rlo-drawn-after-a-long-line", rlo && line0 < 1000, format!("symbols {}, line 0 {line0}, RLO {rlo}", v.len()));
        d.view.set_wrap_mode(gtk::WrapMode::Char);
        d.buffer.place_cursor(&d.buffer.iter_at_line(1).unwrap());
        d.view.scroll_to_mark(&d.buffer.get_insert(), 0.0, true, 0.0, 0.9);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("b");
        let v = crate::viewdraw::nonprint_symbols(&d.view);
        let rlo = v.iter().any(|x| x.2 == "RLO");
        check("7-rlo-drawn-with-wrapping", rlo, format!("symbols {}, RLO {rlo}", v.len()));
        close_quietly(ed, &d);
        // scrolling through 100 000 lines full of such characters
        let text: String = (0..100_000).map(|i| format!("z{i}\u{1}a\u{1b}b\u{200b}c\u{7f}d\u{85}e\u{feff}f\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\u{8}\n")).collect();
        let d = doc(ed, &text, Eol::Lf);
        put("np", &d);
        ed.select_doc(&d);
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        let d = get("np");
        gap_reset();
        for k in 0..30 {
            let (wd, l) = (Rc::downgrade(&d), k * 3000);
            glib::timeout_add_local_once(Duration::from_millis(60 * k as u64), move || {
                if let Some(d) = wd.upgrade() {
                    d.buffer.place_cursor(&d.buffer.iter_at_line(l).unwrap());
                    d.view.scroll_to_mark(&d.buffer.get_insert(), 0.0, true, 0.0, 0.5);
                }
            });
        }
        W::Ms(2600)
    }));
    s.push_back(Box::new(|_| {
        check("7-scrolling-with-symbols", gap() < 200, format!("longest pause {} ms", gap()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 8 spelling
fn spell() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        ed.settings.borrow_mut().spell_language = "de_DE".into();
        let d = doc(ed, "Ein Xqzwrtk hier.\n\nZweitfehlr\n", Eol::Lf);
        lang(ed, &d, "markdown");
        put("s", &d);
        ed.select_doc(&d);
        run(ed, "spell-check");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|_| {
        let d = get("s");
        if !crate::spelling::available() {
            check("8-spelling", true, "libspelling not found here – nothing to check");
            return W::Ms(10);
        }
        // the cursor on an empty line (keyboard, no right click), then the
        // menu's "Ignorieren" / "Hinzufügen" – the old Kladde++ ended here (abort in libspelling)
        d.buffer.place_cursor(&d.buffer.iter_at_line(1).unwrap());
        W::Ms(400)
    }));
    s.push_back(Box::new(|_| {
        let d = get("s");
        if !crate::spelling::available() {
            return W::Ms(10);
        }
        let before = d.text();
        let st = crate::spelling::menu_state(&d);
        let _ = d.view.activate_action("spelling.ignore", None);
        let _ = d.view.activate_action("spelling.add", None);
        pump();
        check("8-no-word-no-ignore-add", d.text() == before && st.as_ref().is_some_and(|s| !s.0 && !s.1), format!("survived; state (add, ignore) {st:?}"));
        // the cursor moves onto "Xqzwrtk" by keyboard: the menu follows it
        d.buffer.place_cursor(&d.buffer.iter_at_offset(6));
        W::Ms(400)
    }));
    s.push_back(Box::new(|_| {
        let d = get("s");
        if !crate::spelling::available() {
            return W::Ms(10);
        }
        let st = crate::spelling::menu_state(&d);
        check("8-menu-follows-the-keyboard-cursor", st.as_ref().is_some_and(|s| s.0 && s.1 && s.2 == "Xqzwrtk"), format!("{st:?}, marked {:?}, actions {:?}", crate::spelling::errors(&d), crate::spelling::action_names(&d)));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 9 bidi banner
fn bidi() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let b = dir().join("bidi");
        // Hebrew text with an RLM (normal) – no warning
        w(&b.join("rlm.txt"), "שלום\u{200f} abc\nzwei\n".as_bytes());
        // mixed line endings AND an RLO – both notices
        w(&b.join("lossy.txt"), "a\u{202e}\r\nb\nc\n".as_bytes());
        for (k, n) in [("rlm", "rlm.txt"), ("l", "lossy.txt")] {
            ed.open_file(gio::File::for_path(b.join(n)), move |r| {
                if let Ok(d) = r {
                    put(k, &d);
                }
            });
        }
        W::Until(Box::new(|| try_get("rlm").is_some() && try_get("l").is_some()), 10_000)
    }));
    s.push_back(Box::new(|_| W::Ms(800)));
    s.push_back(Box::new(|ed| {
        let is_bidi = |t: &String| t.contains("Trojan Source");
        let r = banners(&get("rlm"));
        check("9-rlm-alone-no-warning", !r.iter().any(is_bidi), format!("{r:?}"));
        let l = banners(&get("l"));
        check("9-bidi-and-encoding-notice-both", l.iter().any(is_bidi) && l.len() >= 2, format!("{l:?}"));
        // pasted into a clean document
        let c = doc(ed, "sauber\n", Eol::Lf);
        put("c", &c);
        ed.select_doc(&c);
        c.buffer.place_cursor(&c.buffer.end_iter());
        ed.window.clipboard().set_text("x\u{202e}y");
        W::Ms(300)
    }));
    s.push_back(Box::new(|_| {
        get("c").view.emit_paste_clipboard();
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        let c = get("c");
        let t = banners(&c);
        check("9-bidi-after-paste", t.iter().any(|x| x.contains("Trojan Source")) && c.text().contains('\u{202e}'), format!("{t:?}"));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 10 results window
fn results() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let big: String = (0..150_000).map(|i| format!("treffer treffer {i} {}\n", "y".repeat(40))).collect();
        let b = doc(ed, &big, Eol::Lf);
        put("rb", &b);
        ed.select_doc(&b);
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        gap_reset();
        MAXN.with(|m| m.set(0));
        ed.search_entry.set_text("treffer");
        ed.apply_search_text();
        ed.find_all(false);
        W::Until(Box::new(|| crate::fileio::the_editor().is_some_and(|ed| ed.results.searches.borrow().last().is_some_and(|g| !g.summary.is_empty()))), 60_000)
    }));
    s.push_back(Box::new(|ed| {
        let n = ed.results.entries.borrow().len();
        GAPS.with(|g| g.borrow_mut().push(gap()));
        check("10-100000-matches-without-stall", n == crate::findui::MAX_RESULTS && gap() < 200, format!("{n} kept, longest pause {} ms", gap()));
        gap_reset();
        ed.find_all(false);
        W::Until(Box::new(|| crate::fileio::the_editor().is_some_and(|ed| ed.results.searches.borrow().len() >= 2 && ed.results.searches.borrow().last().is_some_and(|g| !g.summary.is_empty()))), 60_000)
    }));
    s.push_back(Box::new(|ed| {
        GAPS.with(|g| g.borrow_mut().push(gap()));
        gap_reset();
        ed.find_all(false);
        W::Until(Box::new(|| crate::fileio::the_editor().is_some_and(|ed| ed.results.searches.borrow().len() >= 2 && ed.results.searches.borrow().last().is_some_and(|g| !g.summary.is_empty() && g.summary.contains("100")) && ed.results.entries.borrow().len() >= 200_000)), 60_000)
    }));
    s.push_back(Box::new(|ed| {
        GAPS.with(|g| g.borrow_mut().push(gap()));
        let gaps = GAPS.with(|g| g.borrow().clone());
        check("10-every-search-without-stall", gaps.iter().all(|g| *g < 200), format!("longest pauses of the three searches {gaps:?} ms"));
        let most = MAXN.with(|m| m.get()).max(ed.results.entries.borrow().len());
        check("10-hard-limit-of-kept-matches", most <= crate::findui::MAX_KEPT, format!("most kept at any time {most} (limit {})", crate::findui::MAX_KEPT));
        W::Ms(10)
    }));
    s
}
