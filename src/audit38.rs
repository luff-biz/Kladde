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

/// Issue #28: three broken bytes next to a few valid umlauts are UTF-8 with
/// kept bytes (not Windows-1252); one valid character next to many broken
/// bytes stays a guessed legacy encoding – both are announced as guesses.
#[test]
fn i28_threshold_and_guess() {
    // "Grüße" (valid UTF-8: ü, ß) + three Windows-1252 umlauts (E4 F6 FC)
    let mut b = "Grüße aus der Datei: ".as_bytes().to_vec();
    b.extend_from_slice(&[0xE4, b' ', 0xF6, b' ', 0xFC, b'\n']);
    let d = crate::textio::decode(&b, None).unwrap();
    assert_eq!((d.enc, d.raw_bytes, d.guessed), (crate::textio::Enc::Utf8, 3, true));
    assert_eq!(crate::textio::encode_raw(&d.text, d.enc, d.bom, true).unwrap(), b, "written back unchanged");
    // one valid character, six broken bytes: a legacy encoding, still a guess
    let mut c = "Grü: ".as_bytes().to_vec();
    c.extend_from_slice(&[0xE4, 0xF6, 0xFC, 0xC4, 0xD6, 0xDC, b'\n']);
    let d = crate::textio::decode(&c, None).unwrap();
    assert!(d.enc != crate::textio::Enc::Utf8 && d.guessed && d.raw_bytes == 0, "{:?}", d.enc);
}

/// Issue #31: F1 is „Über Kladde++“ in the Notepad++ profile (as in Notepad++)
/// and the help in the GNOME profile; the help page says so.
#[test]
fn i31_f1_by_profile() {
    assert_eq!(crate::shortcuts::accels_for(0, "about"), &["F1"]);
    assert!(!crate::shortcuts::accels_for(0, "help").contains(&"F1"));
    assert_eq!(crate::shortcuts::accels_for(1, "help"), &["F1"]);
    assert!(!crate::shortcuts::accels_for(1, "about").contains(&"F1"));
    let help = include_str!("help.rs");
    assert!(help.contains("F1 hängt vom Profil ab"), "the help page names the difference");
}
