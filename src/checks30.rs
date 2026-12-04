// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 30 (Korrekturrunde K, audit of round J) in the
//! picture mode (debug builds, KLADDE_SCREENSHOT_ROUND30=<part>, inside
//! tools/isolated.sh): colours (2, 3: exported and copied colours = the
//! screen's), sortlock (5), exportcrash (6, with tools/check-export30.sh).
//! The lock of the configuration folder (1), the temporary leftovers (8):
//! tools/check-lock30.sh; the emergency copies' timing (4):
//! tools/check-rescue28.sh; config_target (9): audit30.

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r30: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r30");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static FLAG: Cell<u32> = const { Cell::new(0) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
    static ORIG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static SEEN: Cell<usize> = const { Cell::new(0) };
}
fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
    T0.with(|t| t.set(Some(Instant::now())));
}

/// What the screen shows: the document's own highlighting of the range (the
/// whole document or the selection) written like the export / the copy.
pub fn expected(ed: &Rc<Editor>, d: &crate::document::Document, selection: bool) -> String {
    use crate::export::*;
    let (a, b, first, lines) = range(d, !selection);
    let o = opts(ed, d, first);
    let mut w = Writer::new(false, o, lines);
    let mut body: Vec<u8> = Vec::new();
    let _ = w.begin(&mut body);
    let mut table = HashMap::new();
    let mut chunk = Chunk::default();
    read_into(&d.buffer, a, b, &[], &mut table, &mut chunk);
    for st in &chunk.new_styles {
        w.add_style(st);
    }
    let mut p = 0;
    for (len, k) in &chunk.runs {
        let _ = w.piece(&mut body, &chunk.text[p..p + len], *k);
        p += len;
    }
    let mut s = w.header(selection);
    s.push_str(&String::from_utf8_lossy(&body));
    s.push_str(w.footer(selection));
    s
}

/// (ROUND28) the screen's colours of the whole document into `p`.
pub fn write_expected(ed: &Rc<Editor>, d: &crate::document::Document, p: &Path) {
    let _ = std::fs::write(p, expected(ed, d, false));
}

/// Where two texts first differ (for the message of a check).
pub fn first_difference(a: &str, b: &str) -> String {
    if a == b {
        return "equal".into();
    }
    let i = a.bytes().zip(b.bytes()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
    let mut s = i.saturating_sub(80);
    while !a.is_char_boundary(s) || !b.is_char_boundary(s) {
        s -= 1;
    }
    let cut = |t: &str| t[s..].chars().take(200).collect::<String>();
    format!("first difference at byte {i} of {}/{}: screen {:?} | export {:?}", a.len(), b.len(), cut(a), cut(b))
}

pub fn round30_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND30").unwrap_or_default();
    eprintln!("kladde-r30: part {part}");
    let s = match part.as_str() {
        "colours" => colours(),
        "sortlock" => sortlock(),
        "sortdiscard" => sortdiscard(),
        "exportcrash" => exportcrash(),
        "stylelink" => stylelink(),
        _ => VecDeque::new(),
    };
    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r30: done");
        crate::hold_screenshot(false);
    }));
}

// ------------------------------------------------------------------ 2, 3: colours of export and copy
fn samples() -> Vec<(&'static str, &'static str, String, i32, i32)> {
    let filler = |n: usize, p: &str| (0..n).map(|i| format!("{p} line {i} with words fn let if \"q\" 42\n")).collect::<String>();
    vec![
        // (name, language, text, first and last line of the selection)
        ("rust-blockcomment", "rust", format!("fn a() {{ let x = 1; }}\n/* start\n{}end */\nfn b() {{ let s = \"x\"; }}\n", filler(60, " *")), 10, 64),
        ("rust-raw-string", "rust", format!("fn a() {{}}\nlet r = r#\"multi\n{}line\"#;\nfn c() {{ let x = 1; }}\n", filler(60, "raw")), 10, 64),
        ("python-triple", "python3", format!("x = 1\n\"\"\"\n{}\"\"\"\ndef f():\n    return 's'  # c\n", filler(60, "doc")), 10, 64),
        ("c-ifzero", "c", format!("#if 0\n{}#endif\nint main(void) {{ /* c */ return 0; }}\n", filler(60, "dead")), 10, 62),
        ("sh-heredoc", "sh", format!("cat <<EOF\n{}EOF\necho \"hi\" # c\n", filler(60, "$x text")), 10, 62),
        ("xml-cdata", "xml", format!("<a><![CDATA[\n{}]]><b x=\"1\">t</b><!-- c --></a>\n", filler(60, "cdata")), 10, 62),
        ("html-script", "html", format!("<html><script>\n{}</script><p class=\"x\">t</p></html>\n", (0..60).map(|i| format!("var v{i} = \"s\"; /* x */\n")).collect::<String>()), 10, 62),
        ("rust-longline", "rust", format!("fn a() {{}}\nlet z = 1; /* {} \nstill in comment */ fn b() {{ let s = \"x\"; }}\nfn c() {{}}\n", "w".repeat(25_000)), 1, 3),
    ]
}

fn colours() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    for (name, lang, text, l0, l1) in samples() {
        s.push_back(Box::new(move |ed| {
            crate::checks19::close_all(ed);
            let d = doc(ed, &text, Eol::Lf);
            ed.set_language(Some(&d), lang);
            put("c", &d);
            ed.select_doc(&d);
            FLAG.with(|f| f.set(0));
            crate::export::export_to(ed, &d, &gio::File::for_path(dir().join(format!("{name}.html"))), false, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
            W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 60_000)
        }));
        s.push_back(Box::new(move |ed| {
            let d = get("c");
            let exp = expected(ed, &d, false);
            let got = std::fs::read_to_string(dir().join(format!("{name}.html"))).unwrap_or_default();
            check(&format!("2-export-colours-{name}"), exp == got, first_difference(&exp, &got));
            // a selection in the middle (inside the comment, string, heredoc …): "Als HTML kopieren"
            let (a, b) = (d.buffer.iter_at_line(l0).unwrap(), d.buffer.iter_at_line(l1).unwrap_or(d.buffer.end_iter()));
            d.buffer.select_range(&a, &b);
            crate::export::copy_as(ed, false);
            W::Ms(2500)
        }));
        s.push_back(Box::new(move |ed| {
            let d = get("c");
            let exp = expected(ed, &d, true);
            let got = crate::export::last_copy().map(|x| x.1).unwrap_or_default();
            check(&format!("2-copy-colours-of-a-selection-{name}"), exp == got, first_difference(&exp, &got));
            W::Ms(10)
        }));
    }
    s
}

// ------------------------------------------------------------------ 5: sorting holds the document
fn sort_text(n: usize) -> String {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut t = String::new();
    for i in 0..n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        t.push_str(&format!("w{:016x} Zeile {i} äöü\n", x));
    }
    t
}

fn sortlock() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, &sort_text(150_000), Eol::Lf);
        put("s", &d);
        ed.select_doc(&d);
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("s");
        ORIG.with(|o| *o.borrow_mut() = d.text());
        gap_reset();
        run(ed, "sort-lines");
        // what used to lift the lock: switching read-only, the monitor – both call sync_editable
        d.sync_editable();
        let editable = d.view.is_editable();
        let typed = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.start_iter(), "TIPP")).is_ok();
        check("5-sort-holds-the-document", !editable && !typed && d.edit_block().is_some(), format!("editable after sync_editable {editable}, typing went in {typed}"));
        W::Until(Box::new(|| try_get("s").is_some_and(|d| d.view.is_editable())), 20_000)
    }));
    s.push_back(Box::new(|_| W::Ms(300)));
    s.push_back(Box::new(|_| {
        let d = get("s");
        let first = d.line_text(0);
        let mut v: Vec<String> = ORIG.with(|o| o.borrow().lines().map(String::from).collect());
        v.sort();
        let ok = first == v[0] && d.buffer.line_count() >= 150_000;
        let ms = T0.with(|t| t.get().map(|t| t.elapsed().as_millis()).unwrap_or(0));
        check("5-sort-150000-lines-without-stall", ok && gap() < 200, format!("sorted {ok}, longest pause {} ms (all {ms} ms)", gap()));
        W::Ms(10)
    }));
    s
}

/// 5: read-only switched on while it sorts: the result is put aside – with a note.
fn sortdiscard() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d2 = doc(ed, &sort_text(150_000), Eol::Lf);
        put("r", &d2);
        ed.select_doc(&d2);
        ORIG.with(|o| *o.borrow_mut() = d2.text());
        SEEN.with(|n| n.set(crate::fileio::logged().len()));
        run(ed, "sort-lines");
        d2.user_readonly.set(true);
        d2.sync_editable();
        W::Ms(5000)
    }));
    s.push_back(Box::new(|_| {
        let d = get("r");
        let same = ORIG.with(|o| *o.borrow() == d.text());
        // (only what was said after this sort began)
        let new: Vec<String> = crate::fileio::logged().into_iter().skip(SEEN.with(|n| n.get())).collect();
        let said = new.iter().any(|l| l.contains("Sortieren") && (l.contains("verworfen") || l.contains("abgebrochen")));
        check("5-sort-put-aside-with-a-note", same && said, format!("text unchanged {same}, note {said}: {new:?}"));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 6: a crash while the export writes
fn exportcrash() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let unit = "fn f(x: u32) -> u32 { let s = \"str\"; x + 1 } // c\n";
        let d = doc(ed, &unit.repeat(3_000_000 / unit.len()), Eol::Lf);
        ed.set_language(Some(&d), "rust");
        ed.select_doc(&d);
        let target = dir().join("crash");
        let _ = std::fs::create_dir_all(&target);
        eprintln!("kladde-r30: (export target folder {})", target.display());
        // (KLADDE_DEBUG_EXPORT_CRASH: the writer ends the process after its first block)
        crate::export::export_to(ed, &d, &gio::File::for_path(target.join("neu.html")), false, |_| {});
        W::Ms(60_000)
    }));
    s
}

// ------------------------------------------------------------------ 9: style files through the person's own link
fn stylelink() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        // the person keeps the scheme in a folder of their own (dotfiles): a link in Kladde++'s folder
        let own = dir().join("dotfiles");
        let _ = std::fs::create_dir_all(&own);
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700));
        }
        let target = own.join("mein-schema.xml");
        let _ = std::fs::write(&target, "<old/>");
        // (round 31: a copy never takes the name of an existing file – the
        // customisation of a scheme is the file that is written again)
        let id = crate::stylecfg::custom_id("kladde-classic");
        let link = crate::stylecfg::user_dir().join(format!("{id}.xml"));
        let _ = std::fs::create_dir_all(crate::stylecfg::user_dir());
        let _ = std::fs::remove_file(&link);
        let _ = std::os::unix::fs::symlink(&target, &link);
        let mut st = std::collections::BTreeMap::new();
        st.insert("text".to_string(), crate::stylecfg::Attr { fg: Some("#123456".into()), ..Default::default() });
        let r = crate::stylecfg::store(ed, "kladde-classic", &st);
        let still_link = std::fs::symlink_metadata(&link).is_ok_and(|m| m.file_type().is_symlink());
        let written = std::fs::read_to_string(&target).unwrap_or_default().contains(&id);
        check("9-style-file-through-the-persons-link", r.is_ok() && still_link && written, format!("{r:?}, link kept {still_link}, its target written {written}"));
        W::Ms(10)
    }));
    s
}
