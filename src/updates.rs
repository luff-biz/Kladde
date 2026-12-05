// SPDX-License-Identifier: GPL-3.0-or-later
//! Issue #40: updates inside the app through the Flatpak portal.
//!
//! When Kladde++ runs as a Flatpak installed from a repository, the portal of
//! the system (`org.freedesktop.portal.Flatpak`: `CreateUpdateMonitor`,
//! signals `UpdateAvailable` and `Progress`, `Update`) says when a newer build
//! is there and installs it – Kladde++ itself has no network access and no
//! right to talk to Flatpak (the portal is open to every sandboxed app).
//!
//! - "Eine neue Version von Kladde++ ist verfügbar – Aktualisieren": a quiet
//!   message; closing it is "later" for this run.
//! - "Aktualisieren": the portal installs it, the message shows the progress;
//!   then "Neu starten": the whole session – also unsaved tabs – is written,
//!   the portal starts the new version (`Spawn`, latest version) and this one
//!   ends. Never on its own.
//! - Outside the Flatpak, without the portal, or installed from a bundle
//!   without a repository (the portal refuses): silent. A setting switches it off.
//! - No window action: MCP (`run_command`) and macros cannot reach it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

const PORTAL: &str = "org.freedesktop.portal.Flatpak";
const PATH: &str = "/org/freedesktop/portal/Flatpak";
const MONITOR: &str = "org.freedesktop.portal.Flatpak.UpdateMonitor";
/// Spawn: start the latest installed version of the app
const SPAWN_LATEST_VERSION: u32 = 2;

/// What the update message shows now (checks look at it).
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Available,
    /// "later": closed for this run
    Dismissed,
    Updating(u32),
    /// nothing to install (the portal had it already)
    UpToDate,
    Done,
    Failed(String),
    /// issue #44: "Neu starten" – the questions of ending the program are open
    Asking,
    Restarting,
}

struct Monitor {
    conn: gio::DBusConnection,
    path: String,
    /// (dropped: unsubscribed)
    subs: Vec<gio::SignalSubscription>,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State::Idle) };
    static TOAST: RefCell<Option<adw::Toast>> = const { RefCell::new(None) };
    static MON: RefCell<Option<Monitor>> = const { RefCell::new(None) };
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

pub fn state() -> State {
    STATE.with(|s| s.borrow().clone())
}

/// The message on screen (checks press its button like a person).
pub fn toast() -> Option<adw::Toast> {
    TOAST.with(|t| t.borrow().clone())
}

fn set_state(s: State) {
    STATE.with(|x| *x.borrow_mut() = s);
}

/// Runs as a Flatpak (the debug switch KLADDE_TEST_UPDATE_PORTAL stands for
/// it in the checks: the portal is a mock on the isolated bus).
fn in_flatpak() -> bool {
    let test = cfg!(debug_assertions) && std::env::var_os("KLADDE_TEST_UPDATE_PORTAL").is_some();
    test || (crate::runner::in_flatpak() && std::env::var("FLATPAK_ID").is_ok_and(|s| !s.is_empty()))
}

/// Starts watching for updates (once, after the window is shown). Silent
/// when it does not apply or the portal says no.
pub fn start(ed: &Rc<Editor>) {
    if STARTED.with(|s| s.replace(true)) || !ed.settings.borrow().update_notice || !in_flatpak() {
        return;
    }
    if cfg!(debug_assertions) && std::env::var_os("KLADDE_TEST_UPDATE_PORTAL").is_some() {
        eprintln!("kladde-updates: asking the portal");
    }
    let w = Rc::downgrade(ed);
    gio::bus_get(gio::BusType::Session, None::<&gio::Cancellable>, move |r| {
        let Ok(conn) = r else { return };
        let opts = glib::VariantDict::new(None);
        opts.insert("handle_token", "kladde");
        let w2 = w.clone();
        conn.clone().call(
            Some(PORTAL),
            PATH,
            PORTAL,
            "CreateUpdateMonitor",
            Some(&glib::Variant::tuple_from_iter([opts.end()])),
            Some(glib::VariantTy::new("(o)").unwrap()),
            gio::DBusCallFlags::NONE,
            10_000,
            None::<&gio::Cancellable>,
            move |r| {
                // no portal, no repository (a bundle), an old portal: silent
                // (the checks see why: debug builds with the mock portal)
                let v = match r {
                    Ok(v) => v,
                    Err(e) => {
                        if cfg!(debug_assertions) && std::env::var_os("KLADDE_TEST_UPDATE_PORTAL").is_some() {
                            eprintln!("kladde-updates: CreateUpdateMonitor: {e}");
                        }
                        return;
                    }
                };
                let Some(path) = v.child_value(0).str().map(str::to_string) else { return };
                watch(&conn, &path, w2);
            },
        );
    });
}

fn watch(conn: &gio::DBusConnection, path: &str, w: std::rc::Weak<Editor>) {
    let mut subs = Vec::new();
    let w1 = w.clone();
    subs.push(conn.subscribe_to_signal(Some(PORTAL), Some(MONITOR), Some("UpdateAvailable"), Some(path), None, gio::DBusSignalFlags::NONE, move |sig| {
        if let Some(ed) = w1.upgrade() {
            available(&ed, &sig.parameters.child_value(0));
        }
    }));
    let w2 = w;
    subs.push(conn.subscribe_to_signal(Some(PORTAL), Some(MONITOR), Some("Progress"), Some(path), None, gio::DBusSignalFlags::NONE, move |sig| {
        if let Some(ed) = w2.upgrade() {
            progress(&ed, &sig.parameters.child_value(0));
        }
    }));
    MON.with(|m| *m.borrow_mut() = Some(Monitor { conn: conn.clone(), path: path.to_string(), subs }));
}

fn show(ed: &Editor, title: &str, button: Option<&str>, timeout: u32, on_button: Option<Box<dyn Fn()>>) -> adw::Toast {
    if let Some(old) = TOAST.with(|t| t.borrow_mut().take()) {
        old.dismiss();
    }
    let t = adw::Toast::builder().title(glib::markup_escape_text(title)).timeout(timeout).build();
    if let Some(b) = button {
        t.set_button_label(Some(b));
    }
    if let Some(f) = on_button {
        t.connect_button_clicked(move |_| f());
    }
    TOAST.with(|x| *x.borrow_mut() = Some(t.clone()));
    ed.toasts.add_toast(t.clone());
    t
}

/// `UpdateAvailable`: the offer (not again after "later" in this run).
fn available(ed: &Rc<Editor>, _info: &glib::Variant) {
    if matches!(state(), State::Dismissed | State::Updating(_) | State::Done | State::Restarting) || !ed.settings.borrow().update_notice {
        return;
    }
    if state() == State::Available && toast().is_some() {
        return;
    }
    set_state(State::Available);
    let w = Rc::downgrade(ed);
    let t = show(
        ed,
        crate::i18n::t("Eine neue Version von Kladde++ ist verfügbar"),
        Some(crate::i18n::t("_Aktualisieren")),
        0,
        Some(Box::new(move || {
            if let Some(ed) = w.upgrade() {
                update(&ed);
            }
        })),
    );
    // closed without "Aktualisieren": later – not again in this run
    t.connect_dismissed(|_| {
        if state() == State::Available {
            set_state(State::Dismissed);
        }
    });
}

/// "Aktualisieren": the portal installs the new version.
fn update(ed: &Rc<Editor>) {
    let Some((conn, path)) = MON.with(|m| m.borrow().as_ref().map(|m| (m.conn.clone(), m.path.clone()))) else { return };
    set_state(State::Updating(0));
    show(ed, crate::i18n::t("Kladde++ wird aktualisiert …"), None, 0, None);
    let opts = glib::VariantDict::new(None);
    let w = Rc::downgrade(ed);
    conn.call(
        Some(PORTAL),
        &path,
        MONITOR,
        "Update",
        Some(&glib::Variant::tuple_from_iter(["".to_variant(), opts.end()])),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        None::<&gio::Cancellable>,
        move |r| {
            if let (Err(e), Some(ed)) = (r, w.upgrade()) {
                failed(&ed, &e.message().to_string());
            }
        },
    );
}

/// `Progress`: status 0 running, 1 nothing to do, 2 done, 3 error.
fn progress(ed: &Rc<Editor>, info: &glib::Variant) {
    let d = glib::VariantDict::new(Some(info));
    let status = d.lookup::<u32>("status").ok().flatten().unwrap_or(0);
    let pct = d.lookup::<u32>("progress").ok().flatten().unwrap_or(0).min(100);
    match status {
        0 => {
            if matches!(state(), State::Updating(_)) {
                set_state(State::Updating(pct));
                if let Some(t) = toast() {
                    t.set_title(&glib::markup_escape_text(&crate::tr!("Kladde++ wird aktualisiert … {} %", pct)));
                }
            }
        }
        1 => {
            set_state(State::UpToDate);
            show(ed, crate::i18n::t("Kladde++ ist auf dem neuesten Stand"), None, 5, None);
        }
        2 => offer_restart(ed),
        _ => {
            let msg = d
                .lookup::<String>("error_message")
                .ok()
                .flatten()
                .or_else(|| d.lookup::<String>("error").ok().flatten())
                .unwrap_or_default();
            failed(ed, &msg);
        }
    }
}

fn failed(ed: &Editor, msg: &str) {
    set_state(State::Failed(msg.to_string()));
    show(ed, &crate::tr!("Aktualisierung fehlgeschlagen: {}", msg), None, 10, None);
}

/// "Neu starten": the whole session (unsaved tabs too) is written for the new
/// version, which the portal starts; then this one ends.
///
/// Issue #44: the same questions as when ending the program first (a running
/// command, unsaved hex windows and project panels; a running replacement is
/// cancelled and finished); answered with "Abbrechen", the offer comes back.
pub fn restart(ed: &Rc<Editor>) {
    if matches!(state(), State::Restarting) {
        return;
    }
    set_state(State::Asking);
    if let Some(t) = toast() {
        t.dismiss();
    }
    let (w, w2) = (Rc::downgrade(ed), Rc::downgrade(ed));
    let go_on = ed.ask_before_close_or(
        // a question answered: all of them again (like closing the window), the
        // rest may still ask – then the restart
        move || {
            if let Some(ed) = w.upgrade() {
                if state() == State::Asking {
                    restart(&ed);
                }
            }
        },
        // a question answered with "Abbrechen": "Neu starten" is offered again
        move || {
            if let Some(ed) = w2.upgrade() {
                if state() == State::Asking {
                    offer_restart(&ed);
                }
            }
        },
    );
    if go_on {
        restart_now(ed);
    }
}

/// "Kladde++ wurde aktualisiert" with "Neu starten".
fn offer_restart(ed: &Rc<Editor>) {
    set_state(State::Done);
    let w = Rc::downgrade(ed);
    show(
        ed,
        crate::i18n::t("Kladde++ wurde aktualisiert"),
        Some(crate::i18n::t("_Neu starten")),
        0,
        Some(Box::new(move || {
            if let Some(ed) = w.upgrade() {
                restart(&ed);
            }
        })),
    );
}

fn restart_now(ed: &Rc<Editor>) {
    set_state(State::Restarting);
    let Some(mut session) = ed.build_session() else {
        failed(ed, crate::i18n::t("Die Tab-Liste wird gerade verändert"));
        return;
    };
    session.restart = true;
    if let Err(e) = session.save_seq(crate::settings::next_session_seq()) {
        failed(ed, &e.to_string());
        return;
    }
    // the regular save at the end must not replace it (it would keep only the
    // folder when "Sitzung wiederherstellen" is off)
    ed.restarting.set(true);
    let Some(conn) = MON.with(|m| m.borrow().as_ref().map(|m| m.conn.clone())) else { return };
    let cwd = glib::home_dir();
    let argv: Vec<Vec<u8>> = ["kladde", "--after-update"].iter().map(|a| nul(a)).collect();
    let fds: std::collections::HashMap<u32, glib::variant::Handle> = std::collections::HashMap::new();
    let envs: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let args = glib::Variant::tuple_from_iter([
        nul(&cwd.to_string_lossy()).to_variant(),
        argv.to_variant(),
        fds.to_variant(),
        envs.to_variant(),
        SPAWN_LATEST_VERSION.to_variant(),
        glib::VariantDict::new(None).end(),
    ]);
    let w = Rc::downgrade(ed);
    conn.call(
        Some(PORTAL),
        PATH,
        PORTAL,
        "Spawn",
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        10_000,
        None::<&gio::Cancellable>,
        move |r| {
            let Some(ed) = w.upgrade() else { return };
            match r {
                Ok(_) => {
                    ed.closing.set(true);
                    ed.app.quit();
                }
                Err(e) => {
                    ed.restarting.set(false);
                    failed(&ed, &e.message().to_string());
                }
            }
        },
    );
}

/// A string as the bytes with a final NUL (the portal's `ay` paths and arguments).
fn nul(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// The settings switched the notice off: the message goes, the monitor rests.
pub fn settings_changed(ed: &Editor) {
    if !ed.settings.borrow().update_notice {
        if let Some(t) = TOAST.with(|t| t.borrow_mut().take()) {
            t.dismiss();
        }
        if let Some(m) = MON.with(|m| m.borrow_mut().take()) {
            drop(m.subs);
            let _ = m.conn.call_sync(Some(PORTAL), &m.path, MONITOR, "Close", None, None, gio::DBusCallFlags::NONE, 2000, None::<&gio::Cancellable>);
        }
        STARTED.with(|s| s.set(false));
        set_state(State::Idle);
    }
}

/// `--after-update`: the old Kladde++ is still ending – wait (at most 20 s)
/// until it has given back the lock of the configuration folder.
pub fn wait_for_the_old_one(dir: &std::path::Path) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < end {
        match crate::instance::lock_file(dir) {
            (crate::instance::Lock::Busy, _) => std::thread::sleep(std::time::Duration::from_millis(100)),
            _ => return,
        }
    }
}
