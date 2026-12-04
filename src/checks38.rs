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
