// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 44 (Korrekturrunde Z: the GitHub issue #61).
//! KLADDE_SCREENSHOT_ROUND44=<part>, tools/run-r44.sh inside tools/isolated.sh.
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{get, go, put, run, try_get, Step as S, W};
use crate::checks41::{el, gap_ms, reset, rss_mb, watch_pauses};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r44: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn round44_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND44").unwrap_or_default();
    eprintln!("kladde-r44: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "eol61" => eol61(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            while let Some(d) = ed.window.visible_dialog() {
                d.force_close();
            }
            eprintln!("kladde-r44: done");
            crate::hold_screenshot(false);
        }),
    );
}

thread_local! {
    static ORIG: RefCell<String> = const { RefCell::new(String::new()) };
    static CONV: RefCell<String> = const { RefCell::new(String::new()) };
    static RSS0: Cell<u64> = const { Cell::new(0) };
}

/// The longest pause allowed: KLADDE_R44_MAXPAUSE (ms) – 200 by default (the
/// debug build of the regression), 100 in the release build (profile releasechk).
fn max_pause() -> u128 {
    std::env::var("KLADDE_R44_MAXPAUSE").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
}

fn mb() -> usize {
    std::env::var("KLADDE_R44_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(3)
}

fn running() -> bool {
    try_get("big").is_some_and(|d| crate::docreplace::running(&d))
}

/// Issue #61: "Zeilenende umwandeln" LF → CRLF of a KLADDE_R44_MB MB file, then
/// undo, redo, undo: each keeps the window drawing (longest pause below the
/// limit), the text is byte for byte the converted one or the original one,
/// the memory grows within bounds; after the undo the line ending is LF again
/// and the document unchanged (#55, #60).
fn eol61() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        watch_pauses();
        let p = crate::checks18::dir().join("r44-eol.txt");
        let mut v = String::new();
        let mut i = 0usize;
        while v.len() < mb() * 1024 * 1024 {
            v.push_str(&format!("Zeile {i:08} lorem ipsum dolor sit amet foo{} bar baz qux äöü\n", i % 97));
            i += 1;
        }
        std::fs::write(&p, &v).unwrap();
        CONV.with(|c| *c.borrow_mut() = v.replace('\n', "\r\n"));
        ORIG.with(|o| *o.borrow_mut() = v);
        ed.open_file(gio::File::for_path(&p), move |r| match r {
            Ok(d) => put("big", &d),
            Err(e) => eprintln!("kladde-r44: open ERR {e}"),
        });
        W::Until(Box::new(|| try_get("big").is_some_and(|d| !d.loading.get() && d.buffer.char_count() > 1000)), 180_000)
    }));
    s.push_back(Box::new(|ed| {
        while let Some(dl) = ed.window.visible_dialog() {
            dl.force_close();
        }
        let d = get("big");
        ed.select_doc(&d);
        W::Ms(1000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        RSS0.with(|r| r.set(rss_mb()));
        reset();
        ed.set_eol(&d, Eol::CrLf);
        W::Until(Box::new(|| !running()), 600_000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let (t, g) = (el(), gap_ms());
        let same = CONV.with(|c| d.text() == *c.borrow());
        check("61-convert-keeps-the-window-drawing", same && g < max_pause() && d.eol.get() == Eol::CrLf, format!("{} MB: converted right {same}, eol {:?}, {t:.2}s, longest pause {g} ms (limit {} ms), rss {} MB", mb(), d.eol.get(), max_pause(), rss_mb()));
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        reset();
        run(ed, "undo");
        W::Until(Box::new(|| !running()), 600_000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let (t, g) = (el(), gap_ms());
        let back = ORIG.with(|o| d.text() == *o.borrow());
        check("61-undo-keeps-the-window-drawing", back && g < max_pause(), format!("original byte for byte {back}, {t:.2}s, longest pause {g} ms (limit {} ms), rss {} MB", max_pause(), rss_mb()));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let unsaved = d.unsaved();
        check("61-after-undo-line-ending-and-state-follow", d.eol.get() == Eol::Lf && !unsaved, format!("eol {:?}, changed {unsaved} (#55, #60)", d.eol.get()));
        reset();
        run(ed, "redo");
        W::Until(Box::new(|| !running()), 600_000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let (t, g) = (el(), gap_ms());
        let again = CONV.with(|c| d.text() == *c.borrow());
        check("61-redo-keeps-the-window-drawing", again && g < max_pause(), format!("converted byte for byte {again}, {t:.2}s, longest pause {g} ms (limit {} ms)", max_pause()));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let crlf = d.eol.get() == Eol::CrLf && d.unsaved();
        reset();
        run(ed, "undo");
        let back = ORIG.with(|o| d.text() == *o.borrow());
        let grown = rss_mb() as i64 - RSS0.with(|r| r.get()) as i64;
        // (the history keeps the converted blocks: about the file's size twice)
        let limit = (mb() as i64) * 12 + 150;
        check(
            "61-undo-again-and-memory",
            crlf && back && grown < limit,
            format!("after redo eol CRLF and changed {crlf}; undo again original {back}; memory +{grown} MB since before the conversion (limit {limit} MB)"),
        );
        d.buffer.set_modified(false);
        let _ = std::fs::remove_file(crate::checks18::dir().join("r44-eol.txt"));
        W::Ms(200)
    }));
    s
}
