// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 39 (Korrekturrunde S: the GitHub issues #32–#38) in
//! debug builds. `cli_hook` (KLADDE_CHECK_WRITE39, before GTK starts) is the
//! writer of tools/check-owner39.sh (#32); the GUI parts run in the picture
//! mode (KLADDE_SCREENSHOT_ROUND39=<part>, inside tools/isolated.sh).
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use sourceview5::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::macro_rec::Origin;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r39: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

/// Issue #32 (debug builds): KLADDE_CHECK_WRITE39=<kind> writes the file
/// KLADDE_CHECK_PATH the way Kladde++ writes the person's files and ends –
/// nothing else of Kladde++ starts:
/// - `rif`: "In Dateien ersetzen" of "alt" → "NEU" in that one file, with its
///   backup below KLADDE_CHECK_BACKUP;
/// - `rifundo`: the undo of the last replacement there;
/// - `export`: an HTML export of one line;
/// - `config`: a file the person names for a session, project, keys or macros.
pub fn cli_hook() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Ok(kind) = std::env::var("KLADDE_CHECK_WRITE39") else { return };
    let path = PathBuf::from(std::env::var_os("KLADDE_CHECK_PATH").unwrap_or_default());
    let backup = PathBuf::from(std::env::var_os("KLADDE_CHECK_BACKUP").unwrap_or_default());
    let out = match kind.as_str() {
        "rif" => {
            use crate::searchcore::{build_regex, FolderOptions, Mode, Query};
            let q = Query { text: "alt".into(), mode: Mode::Normal, case_sensitive: true, whole_word: false, dot_all: false };
            let what = crate::replacefiles::What { pattern: build_regex(&q).unwrap(), mode: Mode::Normal, replacement: "NEU".into() };
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let opts = FolderOptions { subfolders: false, hidden: false, gitignore: false, filters: vec![name] };
            let cancel = std::sync::atomic::AtomicBool::new(false);
            match crate::replacefiles::plan(path.parent().unwrap_or(Path::new(".")), &what, &opts, &Default::default(), &cancel) {
                Ok(plan) => {
                    let r = crate::replacefiles::apply(&plan, &backup, &cancel, &|_, _| {});
                    format!("rif written={} skipped={:?}", r.written.len(), r.skipped)
                }
                Err(e) => format!("rif plan error {e}"),
            }
        }
        "rifundo" => match crate::replacefiles::undo_last(&backup) {
            Ok(r) => format!("rifundo written={} skipped={:?}", r.written.len(), r.skipped),
            Err(e) => format!("rifundo error {e}"),
        },
        "export" => {
            let (tx, rx) = std::sync::mpsc::channel();
            let text = "EXPORT\n".to_string();
            let chunk = crate::export::Chunk { runs: vec![(text.len(), 0)], new_styles: vec![Default::default()], text };
            let _ = tx.send(chunk);
            drop(tx);
            let uri = gio::File::for_path(&path).uri().to_string();
            let r = crate::export::write_export(rx, &uri, false, Default::default(), 1, &std::sync::atomic::AtomicBool::new(false));
            format!("export {r:?}")
        }
        "config" => format!("config {:?}", crate::textio::atomic_write_config(&path, b"SESSION\n", false).map_err(|e| e.to_string())),
        k => format!("unknown kind {k}"),
    };
    println!("kladde-r39: {out}");
    std::process::exit(0);
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

pub fn round39_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND39").unwrap_or_default();
    eprintln!("kladde-r39: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "replace" => replace_ways(),
        "big" => big(),
        "raw35" => raw35(),
        "small36" => small36(),
        "mcp37" => mcp37(),
        "dotdot38" => dotdot38(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r39: done");
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ #33 one replacement expansion

const RTEXT: &str = "a=1\nb=2\n";
const RFIND: &str = "(\\w)=(\\d)";

thread_local! {
    static RES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn note(s: String) {
    RES.with(|r| r.borrow_mut().push(s));
}

fn reset(ed: &Rc<Editor>, rep: &str) -> Rc<crate::document::Document> {
    let d = get("r33");
    ed.select_doc(&d);
    d.set_initial_text(RTEXT);
    crate::actions::set_search_state(ed, RFIND, true, true, false, false, false);
    ed.replace_entry.set_text(rep);
    d.buffer.place_cursor(&d.buffer.start_iter());
    d
}

/// Issue #33: "$2=$1" and "[$&]" in regex mode give the same result in every
/// way of replacing – the single "Ersetzen" of the search bar, a macro step
/// "Ersetzen", "Alle ersetzen", MCP replace_all and "In Dateien ersetzen".
fn replace_ways() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, RTEXT, Eol::Lf);
        put("r33", &d);
        W::Ms(300)
    }));
    for (rep, one, all) in [("$2=$1", "1=a\nb=2\n", "1=a\n2=b\n"), ("[$&]", "[a=1]\nb=2\n", "[a=1]\n[b=2]\n"), ("\\2-\\1", "1-a\nb=2\n", "1-a\n2-b\n")] {
        s.push_back(Box::new(move |ed| {
            // the single "Ersetzen": first the match is selected, then replaced
            let d = reset(ed, rep);
            ed.find(true, false);
            ed.replace_one();
            let t = d.text();
            note(format!("{} replace-one {rep} {t:?}", if t == one { "ok" } else { "BAD" }));
            // a macro step "Ersetzen"
            let d = reset(ed, "");
            ed.find(true, false);
            let step = crate::macro_rec::Step::new(crate::macro_rec::Op::Replace {
                find: RFIND.into(),
                with: rep.into(),
                regex: true,
                case: true,
                word: false,
                extended: false,
                action: "replace-one".into(),
                dotall: false,
            });
            crate::actions::play_steps(ed, &[step]);
            let t = d.text();
            note(format!("{} macro-replace-one {rep} {t:?}", if t == one { "ok" } else { "BAD" }));
            // "Alle ersetzen"
            let d = reset(ed, rep);
            ed.replace_all(false);
            let t = d.text();
            note(format!("{} replace-all {rep} {t:?}", if t == all { "ok" } else { "BAD" }));
            // MCP
            let d = reset(ed, "");
            let id = d.id as i64;
            ed.mcp_call_for_checks("replace_all", &serde_json::json!({ "document_id": id, "query": RFIND, "replacement": rep, "regex": true, "case_sensitive": true }), |_| {});
            W::Ms(150)
        }));
        s.push_back(Box::new(move |_ed| {
            let t = get("r33").text();
            note(format!("{} mcp-replace-all {rep} {t:?}", if t == all { "ok" } else { "BAD" }));
            // "In Dateien ersetzen"
            use crate::searchcore::{build_regex, FolderOptions, Mode, Query};
            let dir = crate::checks18::dir().join("r39-replace");
            let _ = std::fs::create_dir_all(&dir);
            std::fs::write(dir.join("f.txt"), RTEXT).unwrap();
            let q = Query { text: RFIND.into(), mode: Mode::Regex, case_sensitive: true, whole_word: false, dot_all: false };
            let what = crate::replacefiles::What { pattern: build_regex(&q).unwrap(), mode: Mode::Regex, replacement: rep.into() };
            let opts = FolderOptions { subfolders: false, hidden: false, gitignore: false, filters: vec!["f.txt".into()] };
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let plan = crate::replacefiles::plan(&dir, &what, &opts, &Default::default(), &cancel).unwrap();
            crate::replacefiles::apply(&plan, &dir.join("backup"), &cancel, &|_, _| {});
            let t = std::fs::read_to_string(dir.join("f.txt")).unwrap_or_default();
            note(format!("{} in-files {rep} {t:?}", if t == all { "ok" } else { "BAD" }));
            W::Ms(10)
        }));
    }
    s.push_back(Box::new(|ed| {
        let res = RES.with(|r| r.borrow().clone());
        for r in &res {
            eprintln!("kladde-r39: ({r})");
        }
        let bad: Vec<&String> = res.iter().filter(|r| !r.starts_with("ok")).collect();
        check("33-every-way-expands-the-same", bad.is_empty() && res.len() == 15, format!("{} results, bad {bad:?}", res.len()));
        let d = get("r33");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #34 bulk replacements in 50 MB

thread_local! {
    static TICK: Cell<Option<Instant>> = const { Cell::new(None) };
    static GAP: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static ORIG: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The longest pause of the main loop since the last `reset_gap` (a 10 ms
/// timer notes every gap between its runs).
fn watch_pauses() {
    TICK.with(|t| t.set(Some(Instant::now())));
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(last) = TICK.with(|t| t.replace(Some(now))) {
            GAP.with(|g| g.set(g.get().max(now - last)));
        }
        glib::ControlFlow::Continue
    });
}

fn reset_gap() {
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

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok()).map(|p| p * 4096 / 1024 / 1024).unwrap_or(0)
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

fn label_has(ed: &Editor, n: &str) -> bool {
    ed.search_info.label().contains(n)
}

/// Issue #34 (release build): 50 MB, 783 726 lines. Counting in the search bar
/// does not block; "Alle ersetzen" with 8 080 matches takes < 3 s, with 783 726
/// regex matches < 30 s, each undo < 5 s, the window keeps running (longest
/// pause < 200 ms while a replacement runs), a cancel leaves the text as it
/// was.
fn big() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    // (the limits are those of the release build; the debug build keeps them too)
    let lim = move |name: &str, ok: bool, detail: String| check(name, ok, detail);
    let lim = Rc::new(lim);
    s.push_back(Box::new(|ed| {
        let p = crate::checks18::dir().join("r39-big.txt");
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&p).unwrap());
        let (mut n, mut i) = (0usize, 0usize);
        while n < 50 * 1024 * 1024 {
            let l = format!("Zeile {i:08} lorem ipsum dolor sit amet foo{} bar baz qux äöü\n", i % 97);
            n += l.len();
            f.write_all(l.as_bytes()).unwrap();
            i += 1;
        }
        drop(f);
        ORIG.with(|o| *o.borrow_mut() = std::fs::read_to_string(&p).unwrap());
        eprintln!("kladde-r39: (big file {n} bytes {i} lines)");
        watch_pauses();
        ed.open_file(gio::File::for_path(&p), move |r| match r {
            Ok(d) => put("big", &d),
            Err(e) => eprintln!("kladde-r39: open big ERR {e}"),
        });
        W::Until(Box::new(|| try_get("big").is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 1000)), 180_000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        ed.select_doc(&get("big"));
        ed.show_search(true);
        reset_gap();
        bar(ed, "foo42 ", false);
        W::Until(Box::new({
            let ed = ed.clone();
            move || label_has(&ed, "8080")
        }), 120_000)
    }));
    let l = lim.clone();
    s.push_back(Box::new(move |ed| {
        let (t, g) = (el(), gap_ms());
        l("34-count-in-the-background", label_has(ed, "8080") && g < 200, format!("{t:.2}s longest pause {g} ms label {:?}", ed.search_info.label()));
        get("big").buffer.place_cursor(&get("big").buffer.start_iter());
        ed.replace_entry.set_text("FOO42 ");
        reset_gap();
        ed.replace_all(false);
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 300_000)
    }));
    let l = lim.clone();
    s.push_back(Box::new(move |ed| {
        let (t, g) = (el(), gap_ms());
        let d = get("big");
        let text = d.text();
        let ok = text.matches("FOO42 ").count() == 8080 && !text.contains("foo42 ");
        l("34-replace-8080-under-3s", ok && t < 3.0 && g < 200, format!("{t:.2}s longest pause {g} ms correct={ok} rss={}MB", rss_mb()));
        reset_gap();
        run(ed, "undo");
        let t = el();
        let back = ORIG.with(|o| d.text() == *o.borrow());
        l("34-undo-8080-under-5s", back && t < 5.0, format!("{t:.2}s back={back} rss={}MB", rss_mb()));
        bar(ed, "Zeile (\\d+)", true);
        ed.replace_entry.set_text("L$1");
        reset_gap();
        ed.replace_all(false);
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 600_000)
    }));
    let l = lim.clone();
    s.push_back(Box::new(move |ed| {
        let (t, g) = (el(), gap_ms());
        let d = get("big");
        let text = d.text();
        let ok = text.starts_with("L00000000 lorem") && !text.contains("Zeile ");
        l("34-regex-783726-under-30s", ok && t < 30.0 && g < 200, format!("{t:.2}s longest pause {g} ms correct={ok} rss={}MB", rss_mb()));
        drop(text);
        reset_gap();
        run(ed, "undo");
        let t = el();
        let back = ORIG.with(|o| d.text() == *o.borrow());
        l("34-undo-783726-under-5s", back && t < 5.0, format!("{t:.2}s back={back} rss={}MB", rss_mb()));
        // a cancel: the text stays as it was
        reset_gap();
        ed.replace_all(false);
        W::Ms(400)
    }));
    let l = lim.clone();
    s.push_back(Box::new(move |_ed| {
        let d = get("big");
        let was_running = crate::docreplace::running(&d);
        crate::docreplace::cancel(&d);
        let _ = was_running;
        W::Until(Box::new(|| !crate::docreplace::running(&get("big"))), 60_000)
    }));
    let l2 = lim.clone();
    s.push_back(Box::new(move |ed| {
        let d = get("big");
        let same = ORIG.with(|o| d.text() == *o.borrow());
        let _ = &l;
        l2("34-cancel-leaves-the-text", same, format!("unchanged={same} modified={}", d.is_modified()));
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r39-big.txt"));
        W::Ms(300)
    }));
    s
}

// ------------------------------------------------------------------ #35 invalid bytes outside their document

const RAW35: &[u8] = b"Gr\xc3\xbc\xc3\x9fe \xa0 Ende\nzweite Zeile\ndritte \xff Ende\n";

fn placeholders(t: &str) -> usize {
    t.chars().filter(|c| crate::textio::raw_byte_of(*c).is_some()).count()
}

thread_local! {
    static R35: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn bad35(s: String) {
    R35.with(|r| r.borrow_mut().push(s));
}

/// Issue #35: outside a document with invalid bytes they are U+FFFD, never
/// the placeholders – the lines of "Alle finden" and "In Dateien suchen" (and
/// their copy), MCP read_document/get_selection/find; MCP set_document_text
/// keeps the bytes of the lines it sends back unchanged; cut and paste in the
/// same document keeps the bytes.
fn raw35() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let dir = crate::checks18::dir().join("r39-raw35");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("raw.txt"), RAW35).unwrap();
        ed.open_file(gio::File::for_path(dir.join("raw.txt")), |r| match r {
            Ok(d) => put("r35", &d),
            Err(e) => eprintln!("kladde-r39: open ERR {e}"),
        });
        W::Until(Box::new(|| try_get("r35").is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r35");
        ed.select_doc(&d);
        eprintln!("kladde-r39: (raw={} placeholders={})", d.raw_bytes.get(), placeholders(&d.text()));
        crate::actions::set_search_state(ed, "Ende", false, true, false, false, false);
        ed.find_all(false);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| W::Until(Box::new({
        let ed = ed.clone();
        move || !ed.results.stop.is_visible()
    }), 20_000)));
    s.push_back(Box::new(|ed| {
        let lines = ed.results.copy_lines();
        if placeholders(&lines) > 0 || !lines.contains('\u{FFFD}') {
            bad35(format!("find-all copy {lines:?}"));
        }
        // "In Dateien suchen"
        let q = crate::searchcore::Query { text: "Ende".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, whole_word: false, dot_all: false };
        let re = crate::searchcore::build_regex(&q).unwrap();
        let opts = crate::searchcore::FolderOptions { subfolders: false, hidden: false, gitignore: false, filters: vec!["raw.txt".into()] };
        let mut texts = Vec::new();
        let _ = crate::searchcore::search_folder(&crate::checks18::dir().join("r39-raw35"), &re, &opts, &std::sync::atomic::AtomicBool::new(false), |fh| {
            texts.extend(fh.hits.iter().map(|h| h.line_text.clone()));
        });
        let all = texts.concat();
        if placeholders(&all) > 0 || !all.contains('\u{FFFD}') || texts.len() != 2 {
            bad35(format!("find-in-files {texts:?}"));
        }
        // MCP reads U+FFFD
        let id = get("r35").id as i64;
        ed.mcp_call_for_checks("read_document", &serde_json::json!({ "document_id": id }), |r| {
            let t = r.map(|v| v["text"].as_str().unwrap_or("").to_string()).unwrap_or_default();
            if placeholders(&t) > 0 || t.matches('\u{FFFD}').count() != 2 {
                bad35(format!("mcp read {t:?}"));
            }
        });
        let d = get("r35");
        d.buffer.select_range(&d.iter_at(1, 1), &d.iter_at(1, 13));
        ed.mcp_call_for_checks("get_selection", &serde_json::json!({ "document_id": id }), |r| {
            let t = r.map(|v| v["text"].as_str().unwrap_or("").to_string()).unwrap_or_default();
            if t != "Grüße \u{FFFD} Ende" {
                bad35(format!("mcp selection {t:?}"));
            }
        });
        ed.mcp_call_for_checks("find", &serde_json::json!({ "document_id": id, "query": "\u{FFFD}" }), |r| {
            let n = r.map(|v| v["count"].as_i64().unwrap_or(-1)).unwrap_or(-2);
            if n != 2 {
                bad35(format!("mcp find U+FFFD count {n}"));
            }
        });
        // read, change line 2, write back: lines 1 and 3 keep their bytes
        let back = "Grüße \u{FFFD} Ende\nZWEI\ndritte \u{FFFD} Ende\n";
        ed.mcp_call_for_checks("set_document_text", &serde_json::json!({ "document_id": id, "text": back }), |_| {});
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r35");
        let bytes = d.disk_bytes().ok();
        if bytes.as_deref() != Some(&b"Gr\xc3\xbc\xc3\x9fe \xa0 Ende\nZWEI\ndritte \xff Ende\n"[..]) {
            bad35(format!("mcp write-back {bytes:?}"));
        }
        // cut line 1 and paste it at the end: the byte A0 moves along
        d.buffer.select_range(&d.iter_at(1, 1), &d.iter_at(2, 1));
        ed.select_doc(&d);
        d.view.emit_cut_clipboard();
        d.buffer.place_cursor(&d.buffer.end_iter());
        W::Ms(200)
    }));
    s.push_back(Box::new(|_ed| {
        get("r35").view.emit_paste_clipboard();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r35");
        let bytes = d.disk_bytes().ok();
        if bytes.as_deref() != Some(&b"ZWEI\ndritte \xff Ende\nGr\xc3\xbc\xc3\x9fe \xa0 Ende\n"[..]) {
            bad35(format!("cut-paste same document {bytes:?} {:?}", d.text()));
        }
        // into another document: U+FFFD (issue #29 stays)
        let n = doc(ed, "", Eol::Lf);
        put("n35", &n);
        ed.select_doc(&n);
        n.view.emit_paste_clipboard();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let t = get("n35").text();
        if t != "Grüße \u{FFFD} Ende\n" {
            bad35(format!("paste into another document {t:?}"));
        }
        let bad = R35.with(|r| r.borrow().clone());
        check("35-invalid-bytes-are-fffd-outside-and-kept-inside", bad.is_empty(), format!("{bad:?}"));
        let all = ed.docs.borrow().clone();
        for x in all {
            x.buffer.set_modified(false);
            ed.close_doc(&x);
        }
        W::Ms(200)
    }));
    s
}

// ------------------------------------------------------------------ #36 small things

thread_local! {
    static R36: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn bad36(s: String) {
    R36.with(|r| r.borrow_mut().push(s));
}

/// Issue #36 (KLADDE_LANG=en): compare_documents names the mode in English;
/// "[" in the search bar is an invalid expression, not a cancelled search;
/// "In Dateien suchen" says its own limit (20 000); replace_range with the end
/// before the start is an error; the debug info's placeholder is translated.
fn small36() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "eins\nzwei\ndrei\n", Eol::Lf);
        put("d36", &d);
        ed.select_doc(&d);
        // 1. compare_documents with other_path, mode "edit open tabs"
        ed.settings.borrow_mut().mcp_mode = 1;
        ed.mcp_call_for_checks("compare_documents", &serde_json::json!({ "document_id": d.id as i64, "other_path": "/tmp/x.txt" }), |r| {
            let e = r.err().unwrap_or_default();
            if e.contains("Dateien") || !e.contains("open and save files") {
                bad36(format!("compare_documents error {e:?}"));
            }
        });
        // 4. replace_range: end before start
        ed.mcp_call_for_checks(
            "replace_range",
            &serde_json::json!({ "document_id": d.id as i64, "text": "X", "start_line": 3, "start_column": 1, "end_line": 1, "end_column": 1 }),
            |r| {
                if r.is_ok() {
                    bad36(format!("replace_range end before start accepted: {r:?}"));
                }
            },
        );
        // 2. "[" as a regular expression
        ed.show_search(false);
        crate::actions::set_search_state(ed, "[", true, true, false, false, false);
        ed.apply_search_text();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        ed.update_search_info();
        let l = ed.search_info.label().to_string();
        let invalid = crate::tr!("Ungültiger Ausdruck: {m}", m = "");
        if !l.starts_with(invalid.trim_end()) {
            bad36(format!("search bar label for \"[\": {l:?}"));
        }
        if get("d36").text() != "eins\nzwei\ndrei\n" {
            bad36(format!("replace_range changed the text: {:?}", get("d36").text()));
        }
        // 5. the debug info
        let t = crate::debuginfo::tilde(Path::new("/srv/kunde/akte"));
        if t != crate::i18n::t("<Ordner außerhalb von ~>") || t.contains("Ordner") {
            bad36(format!("debug info placeholder {t:?}"));
        }
        // 3. "In Dateien suchen" stops at its limit and says which
        let dir = crate::checks18::dir().join("r39-fif36");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("viele.txt"), "x\n".repeat(25_000)).unwrap();
        let q = crate::searchcore::Query { text: "x".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, whole_word: false, dot_all: false };
        let opts = crate::searchcore::FolderOptions { subfolders: false, hidden: false, gitignore: false, filters: vec!["viele.txt".into()] };
        ed.run_find_in_files(dir, q, opts);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| W::Until(Box::new({
        let ed = ed.clone();
        move || !ed.results.stop.is_visible()
    }), 30_000)));
    s.push_back(Box::new(|ed| {
        let l = ed.results.info.label().to_string();
        if !l.contains("20000") || l.contains("100") {
            bad36(format!("find in files summary {l:?}"));
        }
        let bad = R36.with(|r| r.borrow().clone());
        check("36-small-things", bad.is_empty(), format!("{bad:?}"));
        let d = get("d36");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #37 MCP limits

thread_local! {
    static R37: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static REPLY37: RefCell<Option<Result<serde_json::Value, String>>> = const { RefCell::new(None) };
}

fn bad37(s: String) {
    R37.with(|r| r.borrow_mut().push(s));
}

fn call37(ed: &Rc<Editor>, name: &str, args: serde_json::Value) {
    REPLY37.with(|r| *r.borrow_mut() = None);
    ed.mcp_call_for_checks(name, &args, |r| REPLY37.with(|x| *x.borrow_mut() = Some(r)));
}

fn reply37() -> Option<Result<serde_json::Value, String>> {
    REPLY37.with(|r| r.borrow().clone())
}

/// The heading of the dialog on screen; answers it with `id`.
fn answer37(ed: &Editor, id: &str) -> Option<String> {
    let a = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok())?;
    let h = a.heading().unwrap_or_default().to_string();
    a.emit_by_name::<()>("response", &[&id]);
    a.force_close();
    Some(h)
}

/// Issue #37: MCP find says when PCRE2 gives up (like replace_all); a text
/// with a line above the long-line limit (1024 KB) asks the person first
/// (set_document_text, insert_text) – declined, nothing changes; allowed, it
/// goes in.
fn mcp37() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().long_line_warn_kb = 1024;
        let d = doc(ed, &"x".repeat(1_000_000), Eol::Lf);
        put("d37", &d);
        ed.select_doc(&d);
        call37(ed, "find", serde_json::json!({ "document_id": d.id as i64, "query": "(x+x+)+y", "regex": true }));
        W::Until(Box::new(|| reply37().is_some()), 30_000)
    }));
    s.push_back(Box::new(|ed| {
        match reply37() {
            Some(Err(e)) if e.contains("too costly") => {}
            other => bad37(format!("find with a catastrophic expression: {:?}", other.map(|r| r.map(|v| v["count"].clone())))),
        }
        let id = get("d37").id as i64;
        call37(ed, "set_document_text", serde_json::json!({ "document_id": id, "text": "y".repeat(2_000_000) }));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let h = answer37(ed, "deny");
        if h.as_deref() != Some(crate::i18n::t("Sehr lange Zeile")) {
            bad37(format!("set_document_text of a 2 MB line: no question ({h:?}, reply {:?})", reply37().map(|r| r.is_ok())));
        }
        W::Until(Box::new(|| reply37().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let n = get("d37").buffer.char_count();
        if reply37().is_some_and(|r| r.is_ok()) || n != 1_000_000 {
            bad37(format!("declined set_document_text changed the text ({n} characters)"));
        }
        // the line it goes into counts: 1 MB + 300 KB
        let id = get("d37").id as i64;
        call37(ed, "insert_text", serde_json::json!({ "document_id": id, "text": "z".repeat(300_000), "line": 1, "column": 1 }));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let h = answer37(ed, "deny");
        if h.as_deref() != Some(crate::i18n::t("Sehr lange Zeile")) {
            bad37(format!("insert_text making a 1.3 MB line: no question ({h:?})"));
        }
        W::Until(Box::new(|| reply37().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let id = get("d37").id as i64;
        call37(ed, "set_document_text", serde_json::json!({ "document_id": id, "text": "w".repeat(1_200_000) }));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let h = answer37(ed, "allow");
        let _ = h;
        W::Until(Box::new(|| reply37().is_some()), 10_000)
    }));
    s.push_back(Box::new(|ed| {
        let n = get("d37").buffer.char_count();
        if n != 1_200_000 {
            bad37(format!("allowed set_document_text: {n} characters"));
        }
        let bad = R37.with(|r| r.borrow().clone());
        check("37-mcp-limits", bad.is_empty(), format!("{bad:?}"));
        let d = get("d37");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #38 ".." in the XDG folders

/// Issue #38 (tools/run-r39.sh with RUN_R39_DOTDOT=1: every XDG folder ends
/// in "/x/.."): the folders arrive without "..", and a customised colour
/// scheme can be saved (before: "invalid name of a colour scheme").
fn dotdot38() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let mut bad = Vec::new();
        let env: Vec<(String, String)> = ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"].iter().map(|v| (v.to_string(), std::env::var(v).unwrap_or_default())).collect();
        eprintln!("kladde-r39: (env {env:?})");
        if std::env::var("KLADDE_R39_DOTDOT_SET").is_err() {
            bad.push("not started with \"..\" in the XDG folders (RUN_R39_DOTDOT=1)".to_string());
        }
        for (v, val) in &env {
            if val.contains("/..") {
                bad.push(format!("{v} keeps \"..\": {val}"));
            }
        }
        if glib::user_data_dir().components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            bad.push(format!("user_data_dir {}", glib::user_data_dir().display()));
        }
        let mut styles = std::collections::BTreeMap::new();
        styles.insert("keyword".to_string(), crate::stylecfg::Attr { fg: Some("#0000ff".into()), ..Default::default() });
        match crate::stylecfg::store(ed, "classic", &styles) {
            Ok(()) => {}
            Err(e) => bad.push(format!("store a colour scheme: {e}")),
        }
        check("38-dotdot-in-xdg-folders", bad.is_empty(), format!("{bad:?}"));
        W::Ms(100)
    }));
    s
}
