// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 40 (Runde T: #40 updates through the Flatpak portal,
//! #41 packages). The GUI checks: checks40.rs (tools/run-r40.sh).
#![cfg(test)]

/// The command line knows `--after-update` (the start after an update) and
/// `--paths` (issue #41).
#[test]
fn i40_command_line() {
    let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let c = crate::cmdline::parse(&a(&["--after-update"]), |_| false);
    assert!(c.after_update && !c.paths && c.errors.is_empty());
    let c = crate::cmdline::parse(&a(&["--paths"]), |_| false);
    assert!(c.paths && !c.after_update);
}

/// A session of an older Kladde++ has no restart mark; a written one keeps it.
#[test]
fn i40_session_restart_mark() {
    let s: crate::settings::Session = serde_json::from_str(r#"{"tabs":[],"active":0}"#).unwrap();
    assert!(!s.restart);
    let mut s2 = s.clone();
    s2.restart = true;
    let back: crate::settings::Session = serde_json::from_str(&serde_json::to_string(&s2).unwrap()).unwrap();
    assert!(back.restart);
}

/// `--after-update` waits until the old Kladde++ has given back the lock of
/// the configuration folder – and not longer.
#[test]
fn i40_waits_for_the_old_one() {
    let d = crate::testdir::root().join("a40-lock");
    std::fs::create_dir_all(&d).unwrap();
    let (l, f) = crate::instance::lock_file(&d);
    assert!(matches!(l, crate::instance::Lock::Taken));
    let held = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        drop(f);
    });
    let t = std::time::Instant::now();
    crate::updates::wait_for_the_old_one(&d);
    let waited = t.elapsed();
    held.join().unwrap();
    assert!(waited >= std::time::Duration::from_millis(350) && waited < std::time::Duration::from_secs(5), "{waited:?}");
    // a free lock: no waiting
    let t = std::time::Instant::now();
    crate::updates::wait_for_the_old_one(&d);
    assert!(t.elapsed() < std::time::Duration::from_millis(300));
}
