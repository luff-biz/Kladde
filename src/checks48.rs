// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 48 (Korrekturrunde AE: the GitHub issue #72 – tests
//! never reach a real terminal). KLADDE_SCREENSHOT_ROUND48=<part>, tools/run-r48.sh
//! inside tools/isolated.sh. Every terminal here is a fake: a sentinel
//! `xdg-terminal-exec` OUTSIDE the folder of fakes (it comes first in the order of
//! terminals) that only writes a marker file, and a fake Ptyxis inside it. PATH holds
//! only these folders and a link to `sh` – never /usr/bin or /bin.
#![allow(dead_code, unused_imports)]

use std::cell::Cell;
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{get, go, put, try_get, Step as S, W};
use crate::checks41::close_dialogs;
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r48: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
}

pub fn round48_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND48").unwrap_or_default();
    eprintln!("kladde-r48: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "guard72" => guard72(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r48: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

fn base() -> PathBuf {
    crate::checks18::dir().join("r48")
}
fn fakes() -> PathBuf {
    base().join("fakes")
}
fn outside() -> PathBuf {
    base().join("outside")
}
fn tools() -> PathBuf {
    base().join("tools")
}
fn agents() -> PathBuf {
    base().join("agents")
}
fn marker() -> PathBuf {
    base().join("sentinel-ran")
}
fn log() -> PathBuf {
    base().join("fake-log")
}

fn script(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn path_of(dirs: &[PathBuf]) -> String {
    dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(":")
}

fn state() -> String {
    format!("sentinel ran {}, fake terminal or agent ran {}", marker().exists(), log().exists())
}

fn clean() {
    let _ = std::fs::remove_file(marker());
    let _ = std::fs::remove_file(log());
}

/// Issue #72: with a real-looking terminal outside the folder of fakes, neither the
/// hand-over to an agent nor "Im Terminal öffnen" starts anything outside it; and a
/// check run without a folder of fakes starts nothing at all.
fn guard72() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        script(&outside().join("xdg-terminal-exec"), &format!("echo ran > '{}'\n", marker().display()));
        script(&fakes().join("ptyxis"), &format!("echo ptyxis >> '{}'\nshift 2\nexec \"$@\"\n", log().display()));
        script(&agents().join("claude"), &format!("echo agent >> '{}'\n", log().display()));
        std::fs::create_dir_all(tools()).unwrap();
        if !tools().join("sh").exists() {
            std::os::unix::fs::symlink("/bin/sh", tools().join("sh")).unwrap();
        }
        let p = base().join("repo").join("a.txt");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "eins\n").unwrap();
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", agents());
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[fakes(), outside(), tools(), agents()]));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", fakes());
        crate::agentui::refresh(ed);
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("f", &d)
            }
        });
        W::Until(Box::new(|| try_get("f").is_some_and(|d| !d.loading.get())), 30_000)
    }));
    // 1: the hand-over to an agent
    s.push_back(Box::new(|ed| {
        ed.select_doc(&get("f"));
        clean();
        ed.actions.activate_action("run-agent", Some(&"claude".to_variant()));
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        check("guard72-agent-hand-over-starts-nothing-outside", !marker().exists() && !log().exists(), state());
        W::Ms(100)
    }));
    // 2: "Im Terminal öffnen" of "Ausführen" (its PATH is the program's)
    s.push_back(Box::new(|ed| {
        clean();
        let old = std::env::var_os("PATH");
        std::env::set_var("PATH", path_of(&[fakes(), outside(), tools()]));
        ed.settings.borrow_mut().run_enabled = true;
        ed.update_action_states();
        crate::runui::open_terminal(ed);
        if let Some(o) = old {
            std::env::set_var("PATH", o);
        }
        W::Ms(2500)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        check("guard72-open-terminal-starts-nothing-outside", !marker().exists() && !log().exists(), state());
        // 3: a check run without a folder of fakes: nothing starts, not even a fake
        clean();
        std::env::remove_var("KLADDE_TEST_TERMINAL_DIR");
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[fakes(), tools(), agents()]));
        ed.actions.activate_action("run-agent", Some(&"claude".to_variant()));
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        check("guard72-no-fake-folder-starts-nothing", !marker().exists() && !log().exists(), state());
        W::Ms(100)
    }));
    s
}
