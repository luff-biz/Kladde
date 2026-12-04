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
