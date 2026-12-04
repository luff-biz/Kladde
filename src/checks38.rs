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
        "primary" => primary(),
        "guess" => guess(),
        "raw" => raw(),
        "f1" => f1(),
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

// ------------------------------------------------------------------ #27 MCP and PRIMARY

const PTEXT: &str = "eins (touch ~/x) zwei\nzweite Zeile mit Text\ndritte {Klammer} Zeile\n";
const PSECRET: &str = "FREMD-r38-primary";

thread_local! {
    static PSEC: RefCell<Option<gtk::gdk::ContentProvider>> = const { RefCell::new(None) };
    static PREAD: RefCell<Option<String>> = const { RefCell::new(None) };
    static PBAD: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static PDONE: Cell<u32> = const { Cell::new(0) };
}

fn pclip() -> gtk::gdk::Clipboard {
    gtk::gdk::Display::default().unwrap().primary_clipboard()
}

/// PRIMARY holds a text of "another program" (a provider of its own)
fn foreign_primary() {
    let p = gtk::gdk::ContentProvider::for_value(&PSECRET.to_value());
    pclip().set_content(Some(&p)).ok();
    PSEC.with(|x| *x.borrow_mut() = Some(p));
}

fn primary_untouched() -> bool {
    let c = pclip().content();
    PSEC.with(|x| x.borrow().is_some() && c == *x.borrow())
}

fn read_primary() {
    PREAD.with(|r| *r.borrow_mut() = None);
    pclip().read_text_async(None::<&gio::Cancellable>, |r| {
        let t = r.ok().flatten().map(|s| s.to_string()).unwrap_or_else(|| "<none>".into());
        PREAD.with(|x| *x.borrow_mut() = Some(t));
    });
}

fn pread() -> Option<String> {
    PREAD.with(|r| r.borrow().clone())
}

fn pdir() -> PathBuf {
    let d = crate::checks18::dir().join("r38-primary");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The document as the person left it: the text, "to" selected (inside the
/// round brackets), shown in the window.
fn preset(ed: &Rc<Editor>) {
    let d = get("p");
    if ed.current().map(|c| c.id) != Some(d.id) {
        ed.select_doc(&d);
    }
    if d.text() != PTEXT {
        d.set_initial_text(PTEXT);
    }
    d.buffer.select_range(&d.buffer.iter_at_offset(6), &d.buffer.iter_at_offset(8));
}

/// Issue #27: with a text of another program in PRIMARY, no MCP tool and no
/// command of run_command's allow-list changes PRIMARY (the window is shown,
/// so the views are realized); the person's own selection still goes to
/// PRIMARY, and an MCP selection afterwards leaves it there.
fn primary() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        ed.window.present();
        let dir = pdir();
        std::fs::write(dir.join("p.txt"), "aus der Datei (x)\n").unwrap();
        ed.settings.borrow_mut().mcp_folders = vec![dir.display().to_string()];
        let d = doc(ed, PTEXT, Eol::Lf);
        put("p", &d);
        let o = doc(ed, "anderes (Dokument)\n", Eol::Lf);
        put("o", &o);
        ed.select_doc(&d);
        // the document map is realized too
        d.map.set_visible(true);
        W::Ms(600)
    }));
    // the person's selection goes to PRIMARY (the normal desktop behaviour)
    s.push_back(Box::new(|_ed| {
        let d = get("p");
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.iter_at_offset(4));
        W::Ms(200)
    }));
    s.push_back(Box::new(|_ed| {
        read_primary();
        W::Until(Box::new(|| pread().is_some()), 3000)
    }));
    s.push_back(Box::new(|ed| {
        let t = pread().unwrap_or_default();
        check("27-own-selection-goes-to-primary", t == "eins", format!("{t:?}"));
        // MCP: caret into the brackets, then select-between-braces (the issue's case)
        let id = get("p").id as i64;
        ed.mcp_call_for_checks("goto_line", &serde_json::json!({ "document_id": id, "line": 1, "column": 8 }), |_| {});
        ed.mcp_call_for_checks("run_command", &serde_json::json!({ "command": "select-between-braces" }), |r| {
            eprintln!("kladde-r38: (select-between-braces: {:?})", r.map(|_| "ok"));
        });
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("p");
        let sel = d.buffer.selection_bounds().map(|(a, b)| d.buffer.text(&a, &b, true).to_string());
        eprintln!("kladde-r38: (MCP selected {sel:?})");
        read_primary();
        W::Until(Box::new(|| pread().is_some()), 3000)
    }));
    s.push_back(Box::new(|ed| {
        let t = pread().unwrap_or_default();
        check("27-mcp-selection-leaves-the-persons-primary", t == "eins", format!("{t:?}"));
        // every tool and every command of the allow-list, with another program's text in PRIMARY
        let id = get("p").id as i64;
        let oid = get("o").id as i64;
        let dir = pdir();
        use serde_json::json;
        let mut cases: Vec<Vec<(String, serde_json::Value)>> = vec![
            vec![("list_documents".into(), json!({}))],
            vec![("read_document".into(), json!({ "document_id": id }))],
            vec![("get_selection".into(), json!({}))],
            vec![("find".into(), json!({ "query": "to" }))],
            vec![("list_views".into(), json!({}))],
            vec![("compare_documents".into(), json!({ "document_id": id, "other_document_id": oid }))],
            vec![("list_languages".into(), json!({}))],
            vec![("insert_text".into(), json!({ "text": "(touch ~/x)" })), ("run_command".into(), json!({ "command": "select-between-braces" }))],
            vec![("insert_text".into(), json!({ "text": "(touch ~/x)" })), ("run_command".into(), json!({ "command": "select-find-next" }))],
            vec![("insert_text".into(), json!({ "text": "(touch ~/x)", "line": 2, "column": 3 }))],
            vec![("replace_range".into(), json!({ "text": "XY", "start_line": 1, "start_column": 1, "end_line": 1, "end_column": 5 }))],
            vec![("replace_selection".into(), json!({ "text": "(touch ~/y)" }))],
            vec![("replace_all".into(), json!({ "query": "Zeile", "replacement": "Z" }))],
            vec![("goto_line".into(), json!({ "line": 3, "column": 2 }))],
            vec![("activate_document".into(), json!({ "document_id": oid }))],
            vec![("set_language".into(), json!({ "language": "sh" }))],
            vec![("set_document_text".into(), json!({ "text": "neu (touch ~/x)\n" }))],
            vec![("new_document".into(), json!({ "text": "(touch ~/x)" })), ("run_command".into(), json!({ "command": "select-all" }))],
            vec![("list_shared_folders".into(), json!({}))],
            vec![("list_directory".into(), json!({ "path": dir.display().to_string() }))],
            vec![("open_file".into(), json!({ "path": dir.join("p.txt").display().to_string() }))],
            vec![("save_document".into(), json!({ "document_id": oid, "path": dir.join("o.txt").display().to_string() }))],
        ];
        for c in crate::mcp_tools::MCP_COMMANDS {
            cases.push(vec![("run_command".into(), json!({ "command": c }))]);
        }
        cases.push(vec![("close_document".into(), json!({ "document_id": oid, "discard_changes": true }))]);
        let total = cases.len();
        let mut steps: VecDeque<S> = VecDeque::new();
        for case in cases {
            let label = case.iter().map(|(n, a)| format!("{n} {}", a.get("command").and_then(|c| c.as_str()).unwrap_or(""))).collect::<Vec<_>>().join(" + ");
            let calls = case.len() as u32;
            steps.push_back(Box::new(move |ed| {
                close_dialogs(ed);
                preset(ed);
                W::Ms(40)
            }));
            steps.push_back(Box::new(move |ed| {
                foreign_primary();
                PDONE.with(|p| p.set(0));
                for (name, args) in &case {
                    ed.mcp_call_for_checks(name, args, |_| PDONE.with(|p| p.set(p.get() + 1)));
                }
                W::Until(Box::new(move || PDONE.with(|p| p.get()) >= calls), 5000)
            }));
            steps.push_back(Box::new(move |ed| {
                close_dialogs(ed);
                if !primary_untouched() {
                    PBAD.with(|b| b.borrow_mut().push(label.clone()));
                }
                W::Ms(5)
            }));
        }
        steps.push_back(Box::new(move |ed| {
            let bad = PBAD.with(|b| b.borrow().clone());
            check("27-no-mcp-call-touches-primary", bad.is_empty(), format!("{total} cases; changed by {bad:?}"));
            // the person selects again: PRIMARY follows (nothing stays blocked)
            preset(ed);
            let d = get("p");
            d.buffer.select_range(&d.buffer.iter_at_offset(5), &d.buffer.iter_at_offset(16));
            W::Ms(200)
        }));
        steps.push_back(Box::new(|_ed| {
            read_primary();
            W::Until(Box::new(|| pread().is_some()), 3000)
        }));
        steps.push_back(Box::new(|ed| {
            let t = pread().unwrap_or_default();
            check("27-own-selection-afterwards-goes-to-primary", t == "(touch ~/x)", format!("{t:?}"));
            get("p").map.set_visible(false);
            let all = ed.docs.borrow().clone();
            for x in all {
                x.buffer.set_modified(false);
                ed.close_doc(&x);
            }
            W::Ms(300)
        }));
        let ed2 = ed.clone();
        go(ed2, steps, Box::new(|_| PDONE.with(|p| p.set(999_999))));
        PDONE.with(|p| p.set(0));
        W::Until(Box::new(|| PDONE.with(|p| p.get()) == 999_999), 300_000)
    }));
    s
}

// ------------------------------------------------------------------ #28 guessed encodings

fn gopen(ed: &Rc<Editor>, key: &'static str, p: &Path) {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r38: open {key} ERR {e}"),
    });
}

fn banner(d: &crate::document::Document) -> String {
    format!(
        "{:?} revealed={} button={:?}",
        d.notice.get(),
        d.banner.is_revealed(),
        d.banner.button_label().map(|s| s.to_string())
    )
}

/// Issue #28: three broken bytes next to a few umlauts open as UTF-8 (bytes
/// kept, notice); a guessed Windows-1252 file and a UTF-16 file without BOM
/// get a notice; its button reloads as UTF-8 with the bytes kept, and saving
/// writes the file back unchanged.
fn guess() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let dir = crate::checks18::dir().join("r38-guess");
        let _ = std::fs::create_dir_all(&dir);
        let mut a = "Grüße aus der Datei: ".as_bytes().to_vec();
        a.extend_from_slice(&[0xE4, b' ', 0xF6, b' ', 0xFC, b'\n']);
        std::fs::write(dir.join("drei.txt"), &a).unwrap();
        std::fs::write(dir.join("cp1252.txt"), b"M\xfcller ist gr\xf6\xdfer\n").unwrap();
        let u16: Vec<u8> = "Hallo Welt, UTF-16\n".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        std::fs::write(dir.join("utf16.txt"), &u16).unwrap();
        gopen(ed, "g3", &dir.join("drei.txt"));
        gopen(ed, "g1252", &dir.join("cp1252.txt"));
        gopen(ed, "g16", &dir.join("utf16.txt"));
        W::Until(Box::new(|| try_get("g3").is_some() && try_get("g1252").is_some() && try_get("g16").is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g3");
        check(
            "28-three-broken-bytes-and-umlauts-open-as-utf8",
            d.encoding.get() == crate::textio::Enc::Utf8 && d.raw_bytes.get() && d.text().starts_with("Grüße aus der Datei: ") && d.banner.is_revealed(),
            format!("{:?} raw={} {:?} {}", d.encoding.get(), d.raw_bytes.get(), d.text(), banner(&d)),
        );
        let d = get("g1252");
        let want = crate::i18n::t("Als UTF-8 neu laden (kaputte Bytes behalten)");
        let ok = d.text() == "Müller ist größer\n"
            && d.enc_guessed.get()
            && d.banner.is_revealed()
            && d.banner.button_label().is_some_and(|l| l == want)
            && d.banner.title().contains(d.encoding.get().label());
        check("28-guessed-legacy-encoding-has-a-notice", ok, format!("{:?} {:?} {} {:?}", d.encoding.get(), d.text(), banner(&d), d.banner.title()));
        let d = get("g16");
        check(
            "28-guessed-utf16-has-a-notice",
            d.enc_guessed.get() && d.banner.is_revealed() && d.text() == "Hallo Welt, UTF-16\n",
            format!("{:?} {:?} {}", d.encoding.get(), d.text(), banner(&d)),
        );
        // the button of the guessed one: reload as UTF-8, broken bytes kept
        let d = get("g1252");
        ed.select_doc(&d);
        d.banner.emit_by_name::<()>("button-clicked", &[]);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g1252");
        let bytes = d.disk_bytes().ok();
        let ok = d.encoding.get() == crate::textio::Enc::Utf8
            && d.raw_bytes.get()
            && !d.is_modified()
            && d.notice.get() == crate::document::Notice::RawBytes
            && bytes.as_deref() == Some(&b"M\xfcller ist gr\xf6\xdfer\n"[..]);
        check("28-reload-as-utf8-keeps-the-bytes", ok, format!("{:?} raw={} {} bytes={bytes:?}", d.encoding.get(), d.raw_bytes.get(), banner(&d)));
        let all = ed.docs.borrow().clone();
        for x in all {
            x.buffer.set_modified(false);
            ed.close_doc(&x);
        }
        W::Ms(300)
    }));
    s
}

// ------------------------------------------------------------------ #29 placeholders of invalid bytes

const RAWFILE: &[u8] = b"Gr\xc3\xbc\xc3\x9fe \xa0 Ende\nzweite Zeile\n";

thread_local! {
    static RCLIP: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn read_rclip(ed: &Editor) {
    RCLIP.with(|c| *c.borrow_mut() = None);
    ed.window.clipboard().read_text_async(None::<&gio::Cancellable>, |r| {
        let t = r.ok().flatten().map(|s| s.to_string()).unwrap_or_else(|| "<none>".into());
        RCLIP.with(|c| *c.borrow_mut() = Some(t));
    });
}

fn rclip() -> Option<String> {
    RCLIP.with(|c| c.borrow().clone())
}

/// like typing: GTK's own interactive insert at the cursor (no origin)
fn type_like(d: &crate::document::Document, text: &str) {
    d.buffer.begin_user_action();
    d.buffer.insert_interactive_at_cursor(text, true);
    d.buffer.end_user_action();
}

/// Issue #29: in a document with a kept invalid byte (A0), a typed U+EFA0 (a
/// Nerd Font icon) is not saved as the byte A0 but becomes U+FFFD; moving a
/// line and undo keep the real byte; copying gives U+FFFD (also pasted into
/// another document); another encoding refuses to save instead of writing
/// U+EFA0; in a normal document U+EFA0 stays itself.
fn raw() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let dir = crate::checks18::dir().join("r38-raw");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("raw.txt"), RAWFILE).unwrap();
        gopen(ed, "r", &dir.join("raw.txt"));
        W::Until(Box::new(|| try_get("r").is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        ed.select_doc(&d);
        eprintln!("kladde-r38: (opened {:?} raw={} {:?})", d.encoding.get(), d.raw_bytes.get(), d.text());
        // typed at the end of line 1: the icon U+EFA0
        let it = d.iter_at(1, 13);
        d.buffer.place_cursor(&it);
        type_like(&d, "\u{EFA0}");
        let bytes = d.disk_bytes().ok();
        let want: &[u8] = b"Gr\xc3\xbc\xc3\x9fe \xa0 Ende\xef\xbf\xbd\nzweite Zeile\n";
        check("29-typed-icon-is-not-saved-as-a-raw-byte", bytes.as_deref() == Some(want), format!("{:?} bytes={bytes:?}", d.text()));
        // pasted from another program: the same
        ed.window.clipboard().set_text("[\u{EFA0}]");
        W::Ms(100)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("r");
        d.buffer.place_cursor(&d.buffer.end_iter());
        d.view.emit_paste_clipboard();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        let t = d.text();
        check("29-pasted-icon-is-not-saved-as-a-raw-byte", t.ends_with("[\u{FFFD}]") && t.matches('\u{EFA0}').count() == 1, format!("{t:?}"));
        // back to the file, then: moving a line and undo keep the real byte
        d.set_initial_text(&crate::textio::decode(RAWFILE, None).unwrap().text);
        crate::checks18::run(ed, "move-line-down");
        let moved = d.disk_bytes().ok();
        let want: &[u8] = b"zweite Zeile\nGr\xc3\xbc\xc3\x9fe \xa0 Ende\n";
        let ok_move = moved.as_deref() == Some(want);
        d.buffer.undo();
        let undone = d.disk_bytes().ok();
        check("29-moving-and-undo-keep-the-byte", ok_move && undone.as_deref() == Some(RAWFILE), format!("moved={moved:?} undone={undone:?}"));
        // copy the line with the byte
        d.buffer.select_range(&d.iter_at(1, 1), &d.iter_at(1, 13));
        d.view.emit_copy_clipboard();
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        read_rclip(ed);
        W::Until(Box::new(|| rclip().is_some()), 3000)
    }));
    s.push_back(Box::new(|ed| {
        let c = rclip().unwrap_or_default();
        check("29-copy-gives-fffd", c == "Grüße \u{FFFD} Ende", format!("{c:?}"));
        let n = doc(ed, "", Eol::Lf);
        put("n", &n);
        ed.select_doc(&n);
        n.view.emit_paste_clipboard();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let n = get("n");
        let bytes = n.disk_bytes().ok();
        check("29-pasted-into-another-document-visibly", bytes.as_deref() == Some("Grüße \u{FFFD} Ende".as_bytes()), format!("{:?}", n.text()));
        // a real icon in a normal document stays itself
        n.set_initial_text("");
        type_like(&n, "\u{EFA0}");
        check("29-icon-in-a-normal-document-stays", n.disk_bytes().ok().as_deref() == Some("\u{EFA0}".as_bytes()), format!("{:?}", n.text()));
        // another encoding: saving can't hold the byte – an error, not U+EFA0
        let d = get("r");
        ed.select_doc(&d);
        let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.encoding", Some(&"utf16le".to_variant()));
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("r");
        let r = d.disk_bytes();
        check(
            "29-other-encoding-refuses-the-byte",
            d.encoding.get() == crate::textio::Enc::Utf16Le && r.as_ref().is_err_and(|e| e.ch == '\u{EFA0}' && e.line == 1),
            format!("{:?} {:?}", d.encoding.get(), r.as_ref().map(|b| b.len()).map_err(|e| e.to_string())),
        );
        let all = ed.docs.borrow().clone();
        for x in all {
            x.buffer.set_modified(false);
            ed.close_doc(&x);
        }
        W::Ms(300)
    }));
    s
}

// ------------------------------------------------------------------ #31 F1 by profile

fn dialog_kind(ed: &Editor) -> String {
    match ed.window.visible_dialog() {
        Some(d) if d.is::<adw::AboutDialog>() => "about".into(),
        Some(d) => format!("dialog {:?}", d.title()),
        None => "none".into(),
    }
}

fn set_profile(ed: &Rc<Editor>, id: u32) {
    ed.settings.borrow_mut().shortcut_profile = id;
    crate::shortcuts::apply(ed);
}

/// Issue #31 (KLADDE_CHECK_KEYS=1, real keys): F1 opens „Über Kladde++“ in the
/// Notepad++ profile and the help in the GNOME profile.
fn f1() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "F1\n", Eol::Lf);
        put("f", &d);
        ed.select_doc(&d);
        set_profile(ed, 0);
        ed.window.present();
        focus_click();
        W::Ms(600)
    }));
    s.push_back(Box::new(|_ed| {
        get("f").view.grab_focus();
        // warm-up: the first key may be taken for the focus
        keys(&["shift"]);
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        ks(0xffbe, true);
        ks(0xffbe, false);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let k = dialog_kind(ed);
        check("31-f1-in-the-notepad-profile-is-about", k == "about", &k);
        close_dialogs(ed);
        set_profile(ed, 1);
        get("f").view.grab_focus();
        W::Ms(400)
    }));
    s.push_back(Box::new(|_ed| {
        ks(0xffbe, true);
        ks(0xffbe, false);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let k = dialog_kind(ed);
        let want = format!("dialog {:?}", crate::i18n::t("Hilfe"));
        check("31-f1-in-the-gnome-profile-is-help", k == want, &k);
        close_dialogs(ed);
        set_profile(ed, 0);
        let d = get("f");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(200)
    }));
    s
}
