// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 37 (Korrekturrunde P, the GitHub issues #11–#21). The GUI
//! parts: checks37.rs.
#![cfg(test)]

use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let d = crate::testdir::root().join(format!("a37-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Issue #11: a write into a file with hard links that breaks off in the
/// middle (full disk) puts the old content back – both names see it, and
/// the error says "unchanged" (not `left_damaged`).
#[test]
fn i11_in_place_failure_restores_the_old_content() {
    use crate::textio::*;
    let d = folder("inplace");
    let (a, b) = (d.join("a.txt"), d.join("b.txt"));
    std::fs::write(&a, b"alter Inhalt\n").unwrap();
    std::fs::hard_link(&a, &b).unwrap();
    FAIL_IN_PLACE_AFTER.with(|c| c.set(Some(5)));
    let r = save_bytes(&a, b"ein viel laengerer neuer Inhalt\n");
    FAIL_IN_PLACE_AFTER.with(|c| c.set(None));
    let e = r.expect_err("the simulated full disk must fail");
    assert!(!left_damaged(&e), "{e}");
    assert_eq!(std::fs::read(&a).unwrap(), b"alter Inhalt\n");
    assert_eq!(std::fs::read(&b).unwrap(), b"alter Inhalt\n");
    // and a normal save afterwards writes in place (both names see it)
    save_bytes(&a, b"neu\n").unwrap();
    assert_eq!(std::fs::read(&b).unwrap(), b"neu\n");
    let _ = std::fs::remove_dir_all(&d);
}

/// Issue #11: when the old content can't be put back either, the error says
/// so (`left_damaged`) – the message never claims "unchanged".
#[test]
fn i11_in_place_failure_without_restore_is_reported_as_damaged() {
    use crate::textio::*;
    let d = folder("damaged");
    let (a, b) = (d.join("a.txt"), d.join("b.txt"));
    std::fs::write(&a, b"alter Inhalt\n").unwrap();
    std::fs::hard_link(&a, &b).unwrap();
    FAIL_IN_PLACE_AFTER.with(|c| c.set(Some(3)));
    FAIL_RESTORE.with(|c| c.set(true));
    let r = save_bytes(&a, b"neuer Inhalt, laenger\n");
    FAIL_IN_PLACE_AFTER.with(|c| c.set(None));
    FAIL_RESTORE.with(|c| c.set(false));
    let e = r.expect_err("must fail");
    assert!(left_damaged(&e), "{e}");
    let f = crate::fileio::WriteFailure { message: e.to_string(), unchanged: Some(!left_damaged(&e)) };
    let text = f.text("a.txt");
    assert!(!text.contains("unverändert"), "{text}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Issue #11: a writable file in a folder without write permission is
/// written in place (no temporary file possible there); a normal file
/// atomically (a new inode, the permissions kept).
#[test]
fn i11_save_bytes_read_only_folder_and_permissions() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let d = folder("rodir");
    let sub = d.join("ro");
    std::fs::create_dir(&sub).unwrap();
    let f = sub.join("f.txt");
    std::fs::write(&f, b"alt").unwrap();
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o555)).unwrap();
    let r = crate::textio::save_bytes(&f, b"neu im schreibgeschuetzten Ordner");
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
    r.unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), b"neu im schreibgeschuetzten Ordner");
    let n = d.join("n.txt");
    std::fs::write(&n, b"alt").unwrap();
    std::fs::set_permissions(&n, std::fs::Permissions::from_mode(0o640)).unwrap();
    let ino = std::fs::metadata(&n).unwrap().ino();
    crate::textio::save_bytes(&n, b"neu").unwrap();
    let m = std::fs::metadata(&n).unwrap();
    assert_eq!((m.mode() & 0o777, std::fs::read(&n).unwrap()), (0o640, b"neu".to_vec()));
    assert_ne!(m.ino(), ino, "a normal file is replaced atomically");
    let _ = std::fs::remove_dir_all(&d);
}

/// Issue #12: MCP's run_command has a list of its own, and no command in it
/// reads or writes the clipboard (the GUI check ROUND37 "clipboard" tries
/// every command of the window). Each listed command is one a macro may
/// record too (nothing beyond editing), or folding/undo.
#[test]
fn i12_mcp_commands_have_no_clipboard_command() {
    use crate::mcp_tools::{CLIPBOARD_COMMANDS, MCP_COMMANDS};
    for c in CLIPBOARD_COMMANDS {
        assert!(!MCP_COMMANDS.contains(c), "{c} must not be reachable through MCP");
    }
    for c in MCP_COMMANDS {
        assert!(crate::editor::RECORDABLE.contains(c) || ["fold-all", "unfold-all", "undo", "redo"].contains(c), "{c}");
    }
    // a command whose code reads or writes the clipboard is in CLIPBOARD_COMMANDS
    for (file, src) in [("actions.rs", include_str!("actions.rs")), ("actions_extra.rs", include_str!("actions_extra.rs"))] {
        for part in src.split("act(ed, \"").skip(1) {
            let name = part.split('"').next().unwrap_or_default();
            let body: String = part.lines().take(12).collect::<Vec<_>>().join("\n");
            let body = body.split("act(ed, ").next().unwrap_or_default();
            if body.contains("clipboard") || body.contains("delete_lines(d, true)") {
                assert!(!MCP_COMMANDS.contains(&name), "{file}: {name} touches the clipboard");
            }
        }
    }
}

/// Issue #14: a file without write permission is never replaced – not even by
/// a rename in a writable folder; the file stays as it was.
#[test]
fn i14_save_bytes_refuses_a_write_protected_file() {
    use std::os::unix::fs::PermissionsExt;
    let d = folder("ro");
    let f = d.join("ro.txt");
    std::fs::write(&f, b"geschuetzt").unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o444)).unwrap();
    let e = crate::textio::save_bytes(&f, b"neu").expect_err("must refuse");
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(!crate::textio::left_damaged(&e));
    assert_eq!(std::fs::read(&f).unwrap(), b"geschuetzt");
    assert!(!crate::textio::file_writable(&f));
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _ = std::fs::remove_dir_all(&d);
}

/// Issue #15: "$&" in a regex replacement is the whole match (Notepad++/Boost),
/// "$$&" stays a literal "$&".
#[test]
fn i15_dollar_ampersand_is_the_whole_match() {
    use crate::searchcore::dollar_refs;
    assert_eq!(dollar_refs("<$&>"), "<\\0>");
    assert_eq!(dollar_refs("$&-$1-$0"), "\\0-\\1-\\0");
    assert_eq!(dollar_refs("$$&"), "$&");
    // the expansion with GRegex: "a1b22" with \d+ → "a<1>b<22>"
    let re = gtk::glib::Regex::new("\\d+", gtk::glib::RegexCompileFlags::empty(), gtk::glib::RegexMatchFlags::empty()).unwrap().unwrap();
    let out = re.replace("a1b22", 0, &dollar_refs("<$&>"), gtk::glib::RegexMatchFlags::empty()).unwrap();
    assert_eq!(out.as_str(), "a<1>b<22>");
}
