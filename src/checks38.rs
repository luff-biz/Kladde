// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 38 (Korrekturrunde R: the GitHub issues #24–#31) in
//! debug builds. `cli_hook` (KLADDE_CHECK_SAVE_BYTES, before GTK starts) is the
//! save of tools/check-owner38.sh (#24); the GUI parts run in the picture mode
//! (KLADDE_SCREENSHOT_ROUND38=<part>, inside tools/isolated.sh).
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::macro_rec::Origin;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r38: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

/// Issue #24 (debug builds): KLADDE_CHECK_SAVE_BYTES=<file> saves
/// KLADDE_CHECK_SAVE_SIZE bytes ("NEU-" repeated) with the save routine of
/// documents and ends – nothing else of Kladde++ starts.
pub fn cli_hook() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some(p) = std::env::var_os("KLADDE_CHECK_SAVE_BYTES") else { return };
    let n: usize = std::env::var("KLADDE_CHECK_SAVE_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let bytes: Vec<u8> = "NEU-".bytes().cycle().take(n).collect();
    // write-check(debug): the file the check script names, in its own namespace
    let r = crate::textio::save_bytes(Path::new(&p), &bytes);
    match r {
        Ok(()) => println!("kladde-r38: saved Ok"),
        Err(e) => println!("kladde-r38: saved Err damaged={} {e}", crate::textio::left_damaged(&e)),
    }
    std::process::exit(0);
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

pub fn round38_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND38").unwrap_or_default();
    eprintln!("kladde-r38: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "labels" => labels(),
        "macro" => macro_search(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r38: done");
            crate::hold_screenshot(false);
        }),
    );
}

/// The labels of the answers of the dialog on screen ("id=label").
fn answers(ed: &Editor) -> Vec<String> {
    let Some(a) = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()) else { return vec![] };
    ["cancel", "discard", "save", "deny", "allow"].iter().filter(|id| a.has_response(id)).map(|id| format!("{id}={}", a.response_label(id))).collect()
}

// ------------------------------------------------------------------ #25 labels in English

thread_local! {
    static REPLY: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Issue #25 (KLADDE_LANG=en): the save question and the MCP confirmation show
/// English labels – no German literal reaches them.
fn labels() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "text\n", Eol::Lf);
        put("l", &d);
        let _ = d.edit(Origin::Command, |b| b.insert(&mut b.end_iter(), "x"));
        ed.close_doc(&d);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let a = answers(ed);
        check("25-save-question-english", crate::i18n::language() == "en" && a.iter().any(|x| x == "discard=_Discard") && !a.iter().any(|x| x.contains("Verwerfen")), format!("{a:?}"));
        close_dialogs(ed);
        // MCP: close_document with discard_changes asks the person
        let d = get("l");
        ed.mcp_call_for_checks("close_document", &serde_json::json!({ "document_id": d.id, "discard_changes": true }), |r| {
            REPLY.with(|x| *x.borrow_mut() = Some(format!("{r:?}")));
        });
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let a = answers(ed);
        let heading = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()).and_then(|a| a.heading()).map(|h| h.to_string());
        check(
            "25-mcp-confirmation-english",
            a.iter().any(|x| x == "deny=De_ny") && a.iter().any(|x| x == "allow=_Discard") && !a.iter().any(|x| x.contains("Ablehnen") || x.contains("Verwerfen")),
            format!("{heading:?} {a:?}"),
        );
        if let Some(d) = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()) {
            d.emit_by_name::<()>("response", &[&"deny"]);
            d.force_close();
        }
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let d = get("l");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ real keys (mutter RemoteDesktop)
// (after the auditor's probe module: real Wayland key events on the isolated bus;
// needs KLADDE_CHECK_KEYS=1 so that the picture window takes them)

thread_local! {
    static RDS: RefCell<Option<(gio::DBusConnection, String)>> = const { RefCell::new(None) };
}

fn rd() -> Option<(gio::DBusConnection, String)> {
    if let Some(x) = RDS.with(|r| r.borrow().clone()) {
        return Some(x);
    }
    let c = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    let v = c
        .call_sync(Some("org.gnome.Mutter.RemoteDesktop"), "/org/gnome/Mutter/RemoteDesktop", "org.gnome.Mutter.RemoteDesktop", "CreateSession", None, None, gio::DBusCallFlags::NONE, 3000, None::<&gio::Cancellable>)
        .map_err(|e| eprintln!("kladde-r38: (RemoteDesktop CreateSession: {e})"))
        .ok()?;
    let p = v.child_value(0).str()?.to_string();
    c.call_sync(Some("org.gnome.Mutter.RemoteDesktop"), &p, "org.gnome.Mutter.RemoteDesktop.Session", "Start", None, None, gio::DBusCallFlags::NONE, 3000, None::<&gio::Cancellable>)
        .map_err(|e| eprintln!("kladde-r38: (RemoteDesktop Start: {e})"))
        .ok()?;
    RDS.with(|r| *r.borrow_mut() = Some((c.clone(), p.clone())));
    Some((c, p))
}

fn rdcall(m: &str, v: glib::Variant) {
    if let Some((c, p)) = rd() {
        if let Err(e) = c.call_sync(Some("org.gnome.Mutter.RemoteDesktop"), &p, "org.gnome.Mutter.RemoteDesktop.Session", m, Some(&v), None, gio::DBusCallFlags::NONE, 3000, None::<&gio::Cancellable>) {
            eprintln!("kladde-r38: (RemoteDesktop {m}: {e})");
        }
    }
}

fn ks(k: u32, down: bool) {
    rdcall("NotifyKeyboardKeysym", (k, down).to_variant());
}

/// a click into the window (it gets the focus)
fn focus_click() {
    rdcall("NotifyPointerMotionRelative", (-5000.0f64, -5000.0f64).to_variant());
    rdcall("NotifyPointerMotionRelative", (700.0f64, 300.0f64).to_variant());
    rdcall("NotifyPointerButton", (0x110i32, true).to_variant());
    rdcall("NotifyPointerButton", (0x110i32, false).to_variant());
}

fn sym(name: &str) -> u32 {
    match name {
        "ctrl" => 0xffe3,
        "shift" => 0xffe1,
        "alt" => 0xffe9,
        "home" => 0xff50,
        "end" => 0xff57,
        "down" => 0xff54,
        "up" => 0xff52,
        "ret" => 0xff0d,
        "esc" => 0xff1b,
        "bs" => 0xff08,
        n => n.chars().next().map(|c| c as u32).unwrap_or(0x20),
    }
}

/// "ctrl+shift+r": modifiers down, the key, all up
fn chord(spec: &str) {
    let syms: Vec<u32> = spec.split('+').map(sym).collect();
    for s in &syms {
        ks(*s, true);
    }
    for s in syms.iter().rev() {
        ks(*s, false);
    }
}

fn keys(seq: &[&str]) {
    for k in seq {
        chord(k);
    }
}

fn typ(text: &str) {
    for c in text.chars() {
        let k = if c == '\n' { 0xff0d } else { c as u32 };
        ks(k, true);
        ks(k, false);
    }
}

fn caret(d: &crate::document::Document) -> (i32, i32) {
    let it = d.buffer.iter_at_mark(&d.buffer.get_insert());
    (it.line(), it.line_offset())
}

// ------------------------------------------------------------------ #26 macro with a search step

const LINES: &str = "a=1\nb=2\nc=3\nd=4\ne=5\n";

/// Issue #26 (KLADDE_CHECK_KEYS=1): a macro recorded with real keys – find "=",
/// type "->", Home, Down – played twice with Ctrl+Shift+P replaces b and c
/// (none skipped), and "until the end of the file" the rest, without inserting
/// "->" where there is no match.
fn macro_search() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, LINES, Eol::Lf);
        put("m", &d);
        ed.select_doc(&d);
        ed.window.present();
        focus_click();
        W::Ms(600)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("m");
        d.view.grab_focus();
        d.buffer.place_cursor(&d.buffer.start_iter());
        // warm-up: the first key may be taken for the focus
        typ("w");
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        keys(&["bs"]);
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        eprintln!("kladde-r38: (warm-up text {:?})", get("m").text());
        keys(&["ctrl+shift+r", "ctrl+f"]);
        W::Ms(400)
    }));
    s.push_back(Box::new(|_ed| {
        typ("=");
        keys(&["ret", "esc"]);
        W::Ms(400)
    }));
    s.push_back(Box::new(|_ed| {
        typ("->");
        keys(&["home", "down", "ctrl+shift+r"]);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let t = get("m").text();
        check("26-recorded-with-real-keys", t == "a->1\nb=2\nc=3\nd=4\ne=5\n" && !ed.recorder.borrow().steps().is_empty(), format!("{t:?} {} steps", ed.recorder.borrow().steps().len()));
        keys(&["ctrl+shift+p"]);
        W::Ms(900)
    }));
    s.push_back(Box::new(|_ed| {
        eprintln!("kladde-r38: (after 1st play {:?} caret {:?})", get("m").text(), caret(&get("m")));
        keys(&["ctrl+shift+p"]);
        W::Ms(900)
    }));
    s.push_back(Box::new(|ed| {
        let t = get("m").text();
        check("26-played-twice-nothing-skipped", t == "a->1\nb->2\nc->3\nd=4\ne=5\n", format!("{t:?} caret {:?}", caret(&get("m"))));
        // another text in the search field (no match): playback must set "=" without searching
        ed.search_entry.set_text("zz");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let steps = ed.recorder.borrow().steps().to_vec();
        crate::macros::repeat(ed, steps, None, |n, st| eprintln!("kladde-r38: (until the end: {n} runs, {st:?})"));
        W::Ms(3000)
    }));
    s.push_back(Box::new(|ed| {
        let t = get("m").text();
        check("26-until-the-end-of-the-file-like-notepad", t == "a->1\nb->2\nc->3\nd->4\ne->5\n", format!("{t:?}"));
        // the guard is not left standing: typing in the search field still searches
        get("m").buffer.place_cursor(&get("m").buffer.start_iter());
        ed.search_entry.set_text("c->");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("m");
        let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
        check("26-search-field-still-searches-afterwards", sel == Some((10, 13)), format!("{sel:?}"));
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}
