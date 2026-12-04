// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 18 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND18; run inside tools/isolated.sh). Part 0: the
//! control audit of Paket A (0a, 0b, 0c, 0f–0k) – each failed before its fix
//! (.tmp/before18-gui.txt). Paket B: checks18b.rs.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::compareui as cu;
use crate::document::Document;
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r18: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn run(ed: &Editor, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

pub fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r18");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// (checks) a remembered number, e.g. the memory before a step
pub fn note_rss(v: u64) {
    RSS.with(|r| r.set(v));
}
pub fn noted_rss() -> u64 {
    RSS.with(|r| r.get())
}

thread_local! {
    static RSS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static DOCS: RefCell<HashMap<&'static str, Rc<Document>>> = RefCell::new(HashMap::new());
}
pub fn put(k: &'static str, d: &Rc<Document>) {
    DOCS.with(|m| m.borrow_mut().insert(k, d.clone()));
}
pub fn try_get(k: &str) -> Option<Rc<Document>> {
    DOCS.with(|m| m.borrow().get(k).cloned())
}
pub fn get(k: &str) -> Rc<Document> {
    DOCS.with(|m| m.borrow().get(k).cloned()).unwrap_or_else(|| panic!("no doc {k}"))
}

pub enum W {
    Ms(u64),
    /// until the comparison is computed (or 15 s)
    Diff,
    /// until `f` is true (or the time is over)
    Until(Box<dyn Fn() -> bool>, u64),
}
pub type Step = Box<dyn FnOnce(&Rc<Editor>) -> W>;

pub fn go(ed: Rc<Editor>, mut steps: VecDeque<Step>, done: Box<dyn FnOnce(&Rc<Editor>)>) {
    let Some(s) = steps.pop_front() else {
        done(&ed);
        return;
    };
    match s(&ed) {
        W::Ms(ms) => {
            glib::timeout_add_local_once(Duration::from_millis(ms), move || go(ed, steps, done));
        }
        W::Diff => {
            let t = Instant::now();
            wait(ed, steps, done, Box::new(move || !(cu::busy() || (cu::is_comparing_any() && cu::current_diff().is_none())) || t.elapsed() > Duration::from_secs(15)));
        }
        W::Until(f, ms) => {
            let t = Instant::now();
            wait(ed, steps, done, Box::new(move || f() || t.elapsed() > Duration::from_millis(ms)));
        }
    }
}

fn wait(ed: Rc<Editor>, steps: VecDeque<Step>, done: Box<dyn FnOnce(&Rc<Editor>)>, ready: Box<dyn Fn() -> bool>) {
    glib::timeout_add_local_once(Duration::from_millis(30), move || {
        if ready() {
            go(ed, steps, done);
        } else {
            wait(ed, steps, done, ready);
        }
    });
}

pub fn doc(ed: &Rc<Editor>, text: &str, eol: Eol) -> Rc<Document> {
    let d = ed.new_document();
    d.set_initial_text(text);
    d.eol.set(eol);
    d
}

pub fn close_quietly(ed: &Rc<Editor>, d: &Rc<Document>) {
    d.buffer.set_modified(false);
    ed.close_doc(d);
}

fn cpu_seconds() -> f64 {
    // SAFETY: getrusage fills the struct
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) };
    let t = |v: libc::timeval| v.tv_sec as f64 + v.tv_usec as f64 / 1e6;
    t(u.ru_utime) + t(u.ru_stime)
}

const BIN: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0\x08\x02\0\0\0";

fn different(n: usize, tag: &str) -> String {
    (0..n).map(|i| format!("{tag} {i} {}\n", i * 7919 % 100_003)).collect()
}

pub fn round18_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<Step> = VecDeque::new();

    // ---- 0a: "Übernehmen" right after a change: never with the old diff
    s.push_back(Box::new(|ed| {
        let l = doc(ed, "1\n2\n3\n", Eol::Lf);
        let r = doc(ed, "1\nX\n3\n", Eol::Lf);
        put("l", &l);
        put("r", &r);
        cu::start(ed, &l, &r, false);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        let mut it = r.buffer.start_iter();
        r.buffer.insert(&mut it, "0\n");
        // at once (the 0.6 s refresh has not run): cursor on "X", take it to the left
        ed.select_doc(&r);
        r.buffer.place_cursor(&r.buffer.iter_at_line(2).unwrap());
        run(ed, "compare-take-left");
        check("0a-take-with-changed-text", l.text() == "1\nX\n3\n", format!("left {:?}", l.text()));
        W::Diff
    }));
    // ---- 0b: at the end of a file without a final line break
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        run(ed, "compare-end");
        close_quietly(ed, &l);
        close_quietly(ed, &r);
        let l = doc(ed, "a\nb", Eol::Lf);
        let r = doc(ed, "a\nb\nc\n", Eol::Lf);
        put("l", &l);
        put("r", &r);
        cu::start(ed, &l, &r, false);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let l = get("l");
        ed.select_doc(&l);
        l.buffer.place_cursor(&l.buffer.iter_at_line(1).unwrap());
        run(ed, "compare-take-left");
        check("0b-take-at-end-without-eol", l.text() == "a\nb\nc\n", format!("{:?}", l.text()));
        l.buffer.undo();
        check("0b-one-undo-step", l.text() == "a\nb", format!("{:?}", l.text()));
        W::Diff
    }));
    // ---- 0c: very different texts: a result or a message within 6 s; "Beenden" stops the work
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        run(ed, "compare-end");
        close_quietly(ed, &l);
        close_quietly(ed, &r);
        let a = doc(ed, &different(100_000, "links"), Eol::Lf);
        let b = doc(ed, &different(100_000, "rechts"), Eol::Lf);
        put("a", &a);
        put("b", &b);
        let t0 = Instant::now();
        cu::start(ed, &a, &b, false);
        W::Until(
            Box::new(move || {
                if !cu::busy() {
                    let took = t0.elapsed();
                    let summary = cu::summary_text().unwrap_or_default();
                    check("0c-different-texts-in-time", took < Duration::from_secs(6) && !summary.is_empty(), format!("{} ms: {summary}", took.as_millis()));
                    return true;
                }
                if t0.elapsed() > Duration::from_secs(8) {
                    check("0c-different-texts-in-time", false, "no result after 8 s");
                    return true;
                }
                false
            }),
            9000,
        )
    }));
    s.push_back(Box::new(|ed| {
        // a new comparison of the same pair, ended after 300 ms: no CPU work afterwards
        cu::refresh(ed);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        run(ed, "compare-end");
        // (the worker needs a moment to notice; then the next 1.5 s must be quiet)
        W::Ms(300)
    }));
    s.push_back(Box::new(|_| {
        let c0 = cpu_seconds();
        let t0 = Instant::now();
        W::Until(
            Box::new(move || {
                if t0.elapsed() >= Duration::from_millis(1500) {
                    let used = cpu_seconds() - c0;
                    check("0c-end-stops-the-worker", used < 0.5, format!("{used:.2} s CPU in 1.5 s after „Vergleich beenden“"));
                    return true;
                }
                false
            }),
            3000,
        )
    }));
    // ---- 0f: temporary comparison tabs never go into the session
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a"), get("b"));
        close_quietly(ed, &a);
        close_quietly(ed, &b);
        let p = dir().join("saved.txt");
        let _ = std::fs::write(&p, "alpha\n");
        let ed2 = ed.clone();
        ed.open_file(gio::File::for_path(&p), move |r| {
            if let Ok(d) = r {
                put("s", &d);
                ed2.select_doc(&d);
                let mut e = d.buffer.end_iter();
                d.buffer.insert(&mut e, "beta\n");
                run(&ed2, "compare-saved");
            }
        });
        W::Ms(900)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|ed| {
        let session = ed.build_session();
        let titles: Vec<String> = session.as_ref().map(|s| s.tabs.iter().map(|t| t.title.clone().unwrap_or_default()).collect()).unwrap_or_default();
        let temp_in = titles.iter().any(|t| t.contains("(gespeichert)"));
        check("0f-temp-tab-not-in-session", cu::is_comparing_any() && !temp_in, format!("{titles:?}"));
        run(ed, "compare-end");
        close_quietly(ed, &get("s"));
        W::Ms(200)
    }));
    // ---- 0g: a clone can't be dragged into its document's view; close_doc closes all tabs
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "geklont\n", Eol::Lf);
        put("c", &d);
        ed.select_doc(&d);
        ed.toggle_clone_view(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let clone = d.clone_root().unwrap();
        if let Some((k, p)) = ed.page_of_widget(&clone) {
            let tvs = ed.tab_views();
            tvs[k].transfer_page(&p, tvs[1 - k], 0);
        }
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        let views: Vec<Option<usize>> = ed.pages_for(&d).iter().map(|p| ed.view_of_page(p)).collect();
        check("0g-clone-not-in-same-view", views.len() == 2 && views[0] != views[1], format!("{views:?}"));
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("c");
        check("0g-close-doc-closes-all-tabs", ed.doc_by_id(d.id).is_none() && ed.pages_for(&d).is_empty(), format!("pages {}", ed.pages_for(&d).len()));
        // ---- 0h: MCP insert_text / replace_range / replace_all in a CRLF document
        let c = doc(ed, "ab\r\ncd", Eol::CrLf);
        put("crlf", &c);
        eprintln!("kladde-r18: 0h-begin");
        let r = ed.mcp_simple("insert_text", &serde_json::json!({ "document_id": c.id, "text": "x\ny", "line": 1, "column": 2 }));
        let end = r.as_ref().map(|v| v["end"].clone()).unwrap_or_default();
        check("0h-insert-crlf", c.text() == "ax\r\nyb\r\ncd" && end == serde_json::json!({ "line": 2, "column": 2 }), format!("{:?} end={end}", c.text()));
        let r = ed.mcp_simple("replace_range", &serde_json::json!({ "document_id": c.id, "text": "1\n2", "start_line": 3, "start_column": 1, "end_line": 3, "end_column": 3 }));
        let end = r.as_ref().map(|v| v["end"].clone()).unwrap_or_default();
        check("0h-replace-range-crlf", c.text() == "ax\r\nyb\r\n1\r\n2" && end == serde_json::json!({ "line": 4, "column": 2 }), format!("{:?} end={end}", c.text()));
        let r = ed.mcp_simple("replace_all", &serde_json::json!({ "document_id": c.id, "query": "yb", "replacement": "Y\nB" }));
        check("0h-replace-all-crlf", c.text() == "ax\r\nY\r\nB\r\n1\r\n2", format!("{:?} {r:?}", c.text()));
        eprintln!("kladde-r18: 0h-end");
        // ---- 0i: "Zeilenende → LF" also converts U+2029
        let u = doc(ed, "a\u{2029}b\r\nc", Eol::CrLf);
        u.convert_line_endings(Eol::Lf);
        check("0i-u2029-converted", u.text() == "a\nb\nc", format!("{:?}", u.text()));
        close_quietly(ed, &u);
        close_quietly(ed, &c);
        // ---- 0j: "Trotzdem öffnen" then saving: the question says clearly that the content is lost
        let p = dir().join("bild.bin");
        let _ = std::fs::write(&p, BIN);
        ed.open_lenient(gio::File::for_path(&p));
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let Some(d) = ed.current().filter(|d| d.title() == "bild.bin") else {
            check("0j-lenient-save-warns", false, "not opened");
            return W::Ms(10);
        };
        d.user_readonly.set(false);
        d.sync_editable();
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "x");
        put("bin", &d);
        ed.save_doc(&d, |_| {});
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let body = ed.window.visible_dialog().and_downcast::<adw::AlertDialog>().map(|a| a.body().to_string()).unwrap_or_default();
        let bytes = std::fs::read(dir().join("bild.bin")).unwrap_or_default();
        check(
            "0j-lenient-save-warns",
            body.contains("Trotzdem öffnen") && body.contains("geht") && body.contains("verloren") && bytes == BIN,
            body.chars().take(160).collect::<String>(),
        );
        while let Some(dl) = ed.window.visible_dialog() {
            dl.force_close();
        }
        if let Some(d) = ed.docs_in_tab_order().into_iter().find(|d| d.title() == "bild.bin") {
            close_quietly(ed, &d);
        }
        // ---- 0k: column mode right after loading (before the first frame of the new tab)
        let p = dir().join("spalten.txt");
        let _ = std::fs::write(&p, "abcdef\nabcdef\nabcdef\n");
        let ed2 = ed.clone();
        ed.open_file(gio::File::for_path(&p), move |r| {
            let Ok(d) = r else { return };
            put("cols", &d);
            ed2.select_doc(&d);
            d.buffer.place_cursor(&d.iter_at(1, 4));
            let v = d.active_view();
            crate::multicursor::rect_extend(&v, &d, "down", 2);
            crate::multicursor::type_char(&ed2, &v, &d, 'X');
        });
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("cols");
        check("0k-column-mode-right-after-loading", d.text() == "abcXdef\nabcXdef\nabcXdef\n", format!("{:?}", d.text()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            eprintln!("kladde-r18: part0 done");
            crate::checks18b::run_all(ed);
        }),
    );
}
