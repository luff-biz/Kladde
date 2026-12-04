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
