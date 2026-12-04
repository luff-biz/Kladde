// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 38 (Korrekturrunde R, the GitHub issues #24–#31). The GUI
//! parts: checks38.rs; the owner check: tools/check-owner38.sh.
#![cfg(test)]

/// Issue #24: a file of our own (owner us, group ours) can be replaced
/// atomically; a file of another owner can't – it is written in place then.
#[test]
fn i24_owner_keepable() {
    let d = crate::testdir::root().join("a38-owner");
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("own.txt");
    std::fs::write(&f, b"x").unwrap();
    assert!(crate::textio::owner_keepable(&std::fs::metadata(&f).unwrap()));
    // /etc/passwd belongs to root (we are not root in the tests)
    if unsafe { libc::geteuid() } != 0 {
        assert!(!crate::textio::owner_keepable(&std::fs::metadata("/etc/passwd").unwrap()));
    }
    let _ = std::fs::remove_dir_all(&d);
}
