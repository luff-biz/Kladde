// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 40 (Runde T: issue #40, updates through the
//! Flatpak portal) in debug builds. tools/run-r40.sh runs them in the picture
//! mode (KLADDE_SCREENSHOT_ROUND40=<part>) inside tools/isolated.sh, with
//! tools/mock-flatpak-portal.py standing in for the portal on the isolated bus.
#![allow(dead_code, unused_imports)]

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::checks18::{doc, get, go, put, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;
use crate::updates::State;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r40: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn round40_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND40").unwrap_or_default();
    eprintln!("kladde-r40: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "update" => update(),
        "after" => after(),
        "fail" => fail(),
        "later" => later(),
        "silent" => silent(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            while let Some(d) = ed.window.visible_dialog() {
                d.force_close();
            }
            eprintln!("kladde-r40: done");
            crate::hold_screenshot(false);
        }),
    );
}

fn press() -> bool {
    match crate::updates::toast() {
        Some(t) => {
            t.emit_by_name::<()>("button-clicked", &[]);
            true
        }
        None => false,
    }
}

fn title() -> String {
    crate::updates::toast().and_then(|t| t.title()).map(|t| t.to_string()).unwrap_or_default()
}

fn wait_state(want: fn(&State) -> bool, ms: u64) -> W {
    W::Until(Box::new(move || want(&crate::updates::state())), ms)
}

const TEXT: &str = "UNGESPEICHERT-40 – nur im Editor\n";

/// The way through: the notice comes, "Aktualisieren" shows the progress,
/// "Neu starten" writes the whole session (unsaved tab, "Sitzung
/// wiederherstellen" off) and asks the portal to start the latest version
/// (run-r40.sh checks the call and the second start). No action of the
/// window reaches it (MCP, macros).
fn update() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| wait_state(|s| *s == State::Available, 10_000)));
    s.push_back(Box::new(|ed| {
        check("40-notice-when-an-update-is-there", crate::updates::state() == State::Available && crate::updates::toast().is_some(), format!("{:?} {:?}", crate::updates::state(), title()));
        // MCP and macros: no action of the window updates or restarts
        let names: Vec<String> = ed.actions.list_actions().iter().map(|n| n.to_string()).collect();
        let reach: Vec<&String> = names.iter().filter(|n| n.contains("update") || n.contains("restart") || n.contains("aktualis")).collect();
        let mcp: Vec<&&str> = crate::mcp_tools::MCP_COMMANDS.iter().filter(|n| n.contains("update") || n.contains("restart")).collect();
        let refused = ed.mcp_simple("run_command", &serde_json::json!({ "command": "update-app" })).is_err();
        check("40-not-reachable-by-mcp-or-macros", reach.is_empty() && mcp.is_empty() && refused, format!("actions {reach:?} mcp {mcp:?} refused {refused}"));
        // an unsaved tab, the session option off
        ed.settings.borrow_mut().restore_session = false;
        let d = doc(ed, TEXT, Eol::Lf);
        d.buffer.set_modified(true);
        put("u40", &d);
        press();
        W::Ms(300)
    }));
    s.push_back(Box::new(|_ed| {
        let st = crate::updates::state();
        let t = title();
        eprintln!("kladde-r40: (while updating {st:?} {t:?})");
        check("40-update-shows-progress", matches!(st, State::Updating(_) | State::Done) && (t.contains('%') || st == State::Done), format!("{st:?} {t:?}"));
        wait_state(|s| *s == State::Done, 10_000)
    }));
    s.push_back(Box::new(|_ed| {
        check("40-restart-offered-never-on-its-own", crate::updates::state() == State::Done && title() == crate::i18n::t("Kladde++ wurde aktualisiert"), title());
        eprintln!("kladde-r40: restarting now");
        press();
        // the editor ends (run-r40.sh checks the rest)
        W::Ms(3000)
    }));
    s.push_back(Box::new(|_ed| {
        check("40-restart-ends-this-run", false, format!("still running: {:?}", crate::updates::state()));
        W::Ms(10)
    }));
    s
}

/// The second start (`--after-update`): every tab is back, also the unsaved
/// one, although "Sitzung wiederherstellen" is off.
fn after() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().restore_session = false;
        ed.restore_session();
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let texts: Vec<String> = ed.docs.borrow().iter().map(|d| d.text()).collect();
        check("40-session-survives-the-restart", texts.iter().any(|t| t == TEXT), format!("{} tabs", texts.len()));
        W::Ms(10)
    }));
    s
}

/// The portal fails while updating: a message says why.
fn fail() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| wait_state(|s| *s == State::Available, 10_000)));
    s.push_back(Box::new(|_ed| {
        press();
        wait_state(|s| matches!(s, State::Failed(_)), 10_000)
    }));
    s.push_back(Box::new(|_ed| {
        let t = title();
        check("40-failure-is-told", matches!(crate::updates::state(), State::Failed(_)) && t.contains("mock: the repository could not be reached"), format!("{:?} {t:?}", crate::updates::state()));
        W::Ms(10)
    }));
    s
}

/// "Later": closed, the notice does not come back in this run; switching the
/// setting off closes the monitor.
fn later() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| wait_state(|s| *s == State::Available, 10_000)));
    s.push_back(Box::new(|_ed| {
        if let Some(t) = crate::updates::toast() {
            t.dismiss();
        }
        // the mock says "UpdateAvailable" again after 3 s
        W::Ms(4000)
    }));
    s.push_back(Box::new(|ed| {
        check("40-later-not-again-in-this-run", crate::updates::state() == State::Dismissed, format!("{:?}", crate::updates::state()));
        ed.settings.borrow_mut().update_notice = false;
        crate::updates::settings_changed(ed);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        // switched off: a new start does not ask the portal at all (run-r40.sh counts the calls)
        crate::updates::start(ed);
        check("40-setting-off-is-quiet", crate::updates::state() == State::Idle && crate::updates::toast().is_none(), format!("{:?}", crate::updates::state()));
        W::Ms(500)
    }));
    s
}

/// Outside the Flatpak, or when the portal refuses (a bundle without a
/// repository): nothing at all – no notice, no message.
fn silent() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| W::Ms(4000)));
    s.push_back(Box::new(|ed| {
        check(
            "40-silent",
            crate::updates::state() == State::Idle && crate::updates::toast().is_none() && ed.window.visible_dialog().is_none(),
            format!("{:?}", crate::updates::state()),
        );
        W::Ms(10)
    }));
    s
}
