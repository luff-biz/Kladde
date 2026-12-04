// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 28 (Korrekturrunde J, final audit of rounds 26
//! and 27) in the picture mode (debug builds, KLADDE_SCREENSHOT_ROUND28=<part>,
//! inside tools/isolated.sh): exportline / exportbig (2), spelladd (8),
//! sortlocale (7), prefs (6). The instance profile (1), the emergency copies
//! of big documents (5) and the leftovers of isolated.sh (11) are checked by
//! tools/check-inst28.sh, tools/check-rescue28.sh and tools/check-isolated28.sh.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r28: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r28");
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

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static PEAK: Cell<u64> = const { Cell::new(0) };
    static BASE: Cell<u64> = const { Cell::new(0) };
    static FLAG: Cell<u32> = const { Cell::new(0) };
    static T0: Cell<Option<Instant>> = const { Cell::new(None) };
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
    T0.with(|t| t.set(Some(Instant::now())));
}
fn grow_mb() -> u64 {
    PEAK.with(|p| p.get()).saturating_sub(BASE.with(|b| b.get())) / 1024
}
fn secs() -> f64 {
    T0.with(|t| t.get().map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0))
}

pub fn round28_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        let r = rss_kb();
        PEAK.with(|p| p.set(p.get().max(r)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND28").unwrap_or_default();
    eprintln!("kladde-r28: part {part}");
    let s = match part.as_str() {
        "exportline" => exportline(),
        "exportbig" => exportbig(),
        "spelladd" => spelladd(),
        "sortlocale" => sortlocale(),
        "prefs" => prefs(),
        _ => VecDeque::new(),
    };
    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r28: done");
        crate::hold_screenshot(false);
    }));
}

/// The export of `d` to `name`; the result goes to FLAG (1 ok, 2 not).
fn export(ed: &Rc<Editor>, d: &Rc<crate::document::Document>, name: &str, rtf: bool) {
    FLAG.with(|f| f.set(0));
    crate::export::export_to(ed, d, &gio::File::for_path(dir().join(name)), rtf, |ok| FLAG.with(|f| f.set(if ok { 1 } else { 2 })));
}

// ------------------------------------------------------------------ 2: a line of 4 MB
fn exportline() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        // 4 MB of C in ONE line, in a tab in the background (its view shows nothing)
        let big = doc(ed, &"a+b; x=1; ".repeat(400_000), Eol::Lf);
        ed.set_language(Some(&big), "c");
        put("big", &big);
        let small = doc(ed, "vorne\n", Eol::Lf);
        ed.select_doc(&small);
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        let b = get("big");
        eprintln!("kladde-r28: (export starts {}; highlighting of the document: {})", glib::DateTime::now_local().and_then(|t| t.format("%H:%M:%S%.3f")).map(|s| s.to_string()).unwrap_or_default(), sourceview5::prelude::BufferExt::is_highlight_syntax(&b.buffer));
        gap_reset();
        let t = Instant::now();
        if std::env::var_os("KLADDE_R28_NO_EXPORT").is_some() {
            // (measurement: the same time without an export)
            FLAG.with(|f| f.set(0));
            glib::timeout_add_local_once(Duration::from_millis(1500), || FLAG.with(|f| f.set(3)));
        } else {
            export(ed, &get("big"), "line.rtf", true);
        }
        eprintln!("kladde-r28: (export_to returned after {} ms)", t.elapsed().as_millis());
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 280_000)
    }));
    s.push_back(Box::new(|ed| {
        let size = std::fs::metadata(dir().join("line.rtf")).map(|m| m.len() / 1_000_000).unwrap_or(0);
        check(
            "2-export-4mb-line",
            FLAG.with(|f| f.get()) == 1 && grow_mb() < 300 && gap() < 100 && size >= 4,
            format!("result {}, peak +{} MB, longest pause {} ms, {:.1} s, file {size} MB", FLAG.with(|f| f.get()), grow_mb(), gap(), secs()),
        );
        // round 30 (audit of round J, item 3): the colour path itself – a line of
        // 30 000 characters (exported with colours, through the colour buffer)
        // inside a block comment; the lines after it keep the screen's colours
        let text = format!("fn a() {{}}\nlet z = 1; /* {} \nstill in comment */ fn b() {{ let s = \"x\"; }}\n// c\nfn c() {{}}\n", "w".repeat(30_000));
        let d = crate::checks18::doc(ed, &text, Eol::Lf);
        put("col", &d);
        W::Ms(10)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("col");
        ed.set_language(Some(&d), "rust");
        ed.select_doc(&d);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("col");
        crate::checks30::write_expected(ed, &d, &dir().join("col-expected.html"));
        export(ed, &d, "col.html", false);
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 60_000)
    }));
    s.push_back(Box::new(|_| {
        let exp = std::fs::read_to_string(dir().join("col-expected.html")).unwrap_or_default();
        let got = std::fs::read_to_string(dir().join("col.html")).unwrap_or_default();
        check("2-export-colours-after-a-long-line", !exp.is_empty() && exp == got, crate::checks30::first_difference(&exp, &got));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 2: 10 MB of Rust, as it is opened
fn exportbig() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let text: String = (0..160_000).map(|i| format!("fn f{i}(x: u32) -> u32 {{ let s = \"str\"; x + {i} }} // c\n")).collect();
        let p = dir().join("big.rs");
        w(&p, text.as_bytes());
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("big", &d);
            }
        });
        W::Until(Box::new(|| try_get("big").is_some()), 60_000)
    }));
    s.push_back(Box::new(|_| W::Ms(2000)));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        ed.select_doc(&d);
        gap_reset();
        export(ed, &d, "big.html", false);
        W::Until(Box::new(|| FLAG.with(|f| f.get()) != 0), 280_000)
    }));
    s.push_back(Box::new(|_| {
        let html = std::fs::read_to_string(dir().join("big.html")).unwrap_or_default();
        // colours made it in (the keyword "fn" has a colour of its own)
        let coloured = html.matches("<span style=\"color:").count() > 100_000;
        check(
            "2-export-10mb-rust-as-opened",
            FLAG.with(|f| f.get()) == 1 && grow_mb() < 300 && gap() < 100 && coloured,
            format!("result {}, peak +{} MB, longest pause {} ms, {:.1} s, file {} MB, coloured {coloured}", FLAG.with(|f| f.get()), grow_mb(), gap(), secs(), html.len() / 1_000_000),
        );
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 8: "Zum Wörterbuch hinzufügen" and links
fn spelladd() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        if !crate::spelling::available() {
            check("8-spelling", true, "libspelling not found here – nothing to check");
            return W::Ms(10);
        }
        // the personal dictionary is a link into a folder everybody may write to
        let open = dir().join("offen");
        w(&open.join("woerter.dic"), b"ORIGINAL\n");
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777));
        let ench = glib::user_config_dir().join("enchant");
        let _ = std::fs::create_dir_all(&ench);
        let _ = std::fs::remove_file(ench.join("de_DE.dic"));
        let _ = std::os::unix::fs::symlink(open.join("woerter.dic"), ench.join("de_DE.dic"));
        ed.settings.borrow_mut().spell_language = "de_DE".into();
        let d = doc(ed, "Ein Xqzwrtk hier.\n", Eol::Lf);
        ed.set_language(Some(&d), "markdown");
        put("s", &d);
        ed.select_doc(&d);
        run(ed, "spell-check");
        W::Ms(1200)
    }));
    s.push_back(Box::new(|_| {
        let Some(d) = try_get("s") else { return W::Ms(10) };
        d.buffer.place_cursor(&d.buffer.iter_at_offset(6));
        W::Ms(500)
    }));
    s.push_back(Box::new(|_| {
        let Some(d) = try_get("s") else { return W::Ms(10) };
        let _ = d.view.activate_action("spelling.add", None);
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        if try_get("s").is_none() {
            return W::Ms(10);
        }
        let open = std::fs::read_to_string(dir().join("offen/woerter.dic")).unwrap_or_default();
        let still_link = std::fs::symlink_metadata(glib::user_config_dir().join("enchant/de_DE.dic")).is_ok_and(|m| m.file_type().is_symlink());
        check("8-add-refused-through-unsafe-link", open == "ORIGINAL\n" && still_link, format!("target {open:?}, link kept {still_link}"));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 7: sorting by the locale
fn sortlocale() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let words = ["Äpfel", "apfel", "Zebra", "über", "Ober", "ähnlich", "Masse", "Maße", "éclair", "Eclair"];
        let text: String = (0..100_000).map(|i| format!("{} {:06}\n", words[(i * 7) % words.len()], (i * 7919) % 100_000)).collect();
        let d = doc(ed, &text, Eol::Lf);
        put("so", &d);
        ed.select_doc(&d);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("so");
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
        gap_reset();
        run(ed, "sort-lines-locale");
        W::Until(Box::new(|| try_get("so").is_some_and(|d| d.line_text(0).starts_with("ähnlich") || d.line_text(0).starts_with("Äpfel") || d.line_text(0).starts_with("apfel"))), 20_000)
    }));
    s.push_back(Box::new(|_| W::Ms(500)));
    s.push_back(Box::new(|_| {
        let d = get("so");
        let first = d.line_text(0);
        let n = d.buffer.line_count();
        check("7-locale-sort-100000-without-stall", gap() < 200 && n == 100_001, format!("longest pause {} ms, {:.2} s, first {first:?}, lines {n}", gap(), secs()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 6: the preferences draw their texts
fn prefs() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        // every row of the preferences: its title and subtitle show text (a markup
        // error leaves the label empty – GTK only warns on the terminal)
        run(ed, "preferences");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let mut bad = Vec::new();
        let mut rows = 0;
        for w in gtk::Window::list_toplevels() {
            let mut stack: Vec<gtk::Widget> = vec![w.clone()];
            while let Some(x) = stack.pop() {
                if let Some(r) = x.downcast_ref::<adw::ActionRow>() {
                    rows += 1;
                    let sub = r.subtitle().map(|s| s.to_string()).unwrap_or_default();
                    if !sub.is_empty() && r.uses_markup() && gtk::pango::parse_markup(&sub, '\0').is_err() {
                        bad.push(sub.chars().take(60).collect::<String>());
                    }
                    let t = r.title().to_string();
                    if !t.is_empty() && r.uses_markup() && gtk::pango::parse_markup(&t, '\0').is_err() {
                        bad.push(t.chars().take(60).collect::<String>());
                    }
                }
                let mut c = x.first_child();
                while let Some(k) = c {
                    c = k.next_sibling();
                    stack.push(k);
                }
            }
        }
        check("6-preference-texts-are-valid-markup", bad.is_empty() && rows > 20, format!("{rows} rows, broken: {bad:?}"));
        let _ = ed;
        W::Ms(10)
    }));
    s
}
