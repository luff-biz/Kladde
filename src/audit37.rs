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

/// Issue #16 (builds with v0.1.0 too): a UTF-8 file with one broken byte is
/// opened as UTF-8 (not as Windows-1252, which garbled every umlaut); a real
/// Windows-1252 file stays Windows-1252.
#[test]
fn i16_mostly_utf8_is_opened_as_utf8() {
    use crate::textio::{decode, Enc};
    let bad = b"Gr\xc3\xbc\xc3\x9fe aus K\xc3\xb6ln \xff und mehr \xe2\x82\xac\n";
    let d = decode(bad, None).unwrap();
    assert_eq!(d.enc, Enc::Utf8, "{:?}", d.text);
    assert!(d.text.starts_with("Grüße aus Köln "), "{:?}", d.text);
    assert!(!d.lossy);
    let cp = decode(b"Gr\xfc\xdfe aus K\xf6ln\n", None).unwrap();
    assert_eq!(cp.enc, Enc::Windows1252);
}

/// Issue #16: the broken bytes stay byte for byte – after an edit elsewhere,
/// with "Reload with encoding → UTF-8" too; a file whose text itself holds
/// U+EF80–U+EFFF is never read that way (they could not be told apart).
#[test]
fn i16_invalid_bytes_are_written_back_unchanged() {
    use crate::textio::{decode, encode_raw, Enc};
    let bad: &[u8] = b"Gr\xc3\xbc\xc3\x9fe aus K\xc3\xb6ln \xff und mehr \xe2\x82\xac\n";
    let d = decode(bad, None).unwrap();
    assert_eq!(d.raw_bytes, 1);
    assert_eq!(encode_raw(&d.text, d.enc, d.bom, true).unwrap(), bad);
    // typed text is UTF-8, the broken byte stays
    let t = d.text.replace("mehr", "mehr äöü");
    let out = encode_raw(&t, d.enc, d.bom, true).unwrap();
    assert!(out.windows(2).any(|w| w == b" \xff"), "{out:02x?}");
    assert!(std::str::from_utf8(&out).is_err());
    assert!(String::from_utf8_lossy(&out).contains("mehr äöü"));
    // chosen by the person: UTF-8 also with many broken bytes
    let latin: &[u8] = b"Gr\xfc\xdfe K\xf6ln \xe4\xf6\xfc\n";
    let r = decode(latin, Some(Enc::Utf8)).unwrap();
    assert!(r.raw_bytes > 0 && !r.lossy);
    assert_eq!(encode_raw(&r.text, r.enc, r.bom, true).unwrap(), latin);
    // a text with characters of the private range itself: the old way (no raw bytes)
    let mut pua = "Grüße \u{ef90} ".as_bytes().to_vec();
    pua.push(0xff);
    let p = decode(&pua, None).unwrap();
    assert_eq!(p.raw_bytes, 0);
}

/// Issue #18: no real user's home folder in the sources and tools – the
/// examples use neutral names. The name of the user running the tests (the
/// developer's own machine) must never appear after "/home/".
#[test]
fn i18_no_real_home_folders_in_the_code() {
    let me = gtk::glib::user_name().to_string_lossy().to_string();
    let neutral = ["x", "a", "b", "u", "beispiel", "user", "name", "ich", "nutzer", "runner"];
    let re = regex_lite_home();
    for dir in ["src", "tools"] {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
        for e in std::fs::read_dir(&base).unwrap().flatten() {
            let p = e.path();
            if !p.is_file() || !matches!(p.extension().and_then(|x| x.to_str()), Some("rs" | "sh" | "py")) {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            for (i, line) in text.lines().enumerate() {
                for name in re(line) {
                    let real = name == me && !neutral.contains(&name.as_str());
                    assert!(!real, "{}:{}: /home/{name}", p.display(), i + 1);
                }
            }
        }
    }
}

/// The names after "/home/" in a line (a small scanner – no regex crate needed).
fn regex_lite_home() -> impl Fn(&str) -> Vec<String> {
    |line: &str| {
        let mut out = Vec::new();
        let mut rest = line;
        while let Some(i) = rest.find("/home/") {
            rest = &rest[i + 6..];
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            if !name.is_empty() && name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
                out.push(name);
            }
        }
        out
    }
}

/// Issue #19 (builds with v0.1.0 too): the refusals of the MCP path policy are
/// English whatever the interface language is.
#[test]
fn i19_path_policy_errors_are_english() {
    use crate::path_policy::{check, Kind};
    let folders = vec!["/var/tmp".to_string()];
    for raw in ["relativ/x.txt", "/var/tmp/../etc/passwd", "/var/tmp/.versteckt", "/proc/self/status", "/var/tmp/kladde-missing-37.txt"] {
        let e = check(raw, Kind::Open, &folders).err().unwrap_or_default();
        assert!(!e.is_empty(), "{raw} must be refused");
        assert!(e.is_ascii() && !["nicht", "Datei", "Pfad", "gesperrt", "Bitte"].iter().any(|w| e.contains(w)), "{raw}: {e}");
    }
}

/// Issue #19: texts the interface shares with MCP come in English inside
/// `i18n::english` – also with plural forms – and in the interface language
/// outside it.
#[test]
fn i19_english_override() {
    let inside = crate::i18n::english(|| crate::document::EditBlock::ReadOnly.de().to_string());
    assert_eq!(inside, "The document is read-only.");
    let n = 3;
    let pl = crate::i18n::english(|| {
        crate::trn!(
            n,
            "Als UTF-8 geöffnet, obwohl {} Byte kein gültiges UTF-8 ist (angezeigt als Kästchen mit EFxx). Es bleibt beim Speichern unverändert. Ist die Datei in einer anderen Kodierung, laden Sie sie damit neu.",
            "Als UTF-8 geöffnet, obwohl {} Bytes kein gültiges UTF-8 sind (angezeigt als Kästchen mit EFxx). Sie bleiben beim Speichern unverändert. Ist die Datei in einer anderen Kodierung, laden Sie sie damit neu.",
            n
        )
    });
    assert!(pl.starts_with("Opened as UTF-8 although 3 bytes are not valid UTF-8"), "{pl}");
    // outside: the language of the tests (German, or what KLADDE_LANG says)
    let outside = crate::document::EditBlock::ReadOnly.de();
    assert_eq!(outside, crate::i18n::t("Das Dokument ist schreibgeschützt."));
}

/// Issue #21: 26 interface languages; Arabic, Chinese (Traditional), Hungarian
/// and Greek are found from the locale and have complete catalogues – Arabic
/// with its six plural forms (zero, one, two, few, many, other).
#[test]
fn i21_new_languages_and_arabic_plurals() {
    use crate::i18n::*;
    assert_eq!(LANGUAGES.len(), 26);
    for (entry, want) in [("ar_EG.UTF-8", "ar"), ("zh_TW.UTF-8", "zh_TW"), ("zh_HK", "zh_TW"), ("zh_CN.UTF-8", "zh_CN"), ("hu_HU.UTF-8", "hu"), ("el_GR.UTF-8", "el")] {
        assert_eq!(supported(entry), Some(want), "{entry}");
    }
    let forms: Vec<usize> = [0u64, 1, 2, 3, 10, 11, 99, 100, 102, 103, 111].iter().map(|n| plural_index("ar", *n)).collect();
    assert_eq!(forms, vec![0, 1, 2, 3, 3, 4, 4, 5, 5, 3, 4]);
    let ar = built_in("ar").unwrap();
    assert!(ar.contains("nplurals=6;"));
    let pl = parse_po_plurals(ar);
    assert!(pl.len() >= 40 && pl.values().all(|f| f.len() == 6 && f.iter().all(|x| !x.is_empty())), "{} plural entries", pl.len());
    // every text of the four catalogues is translated
    for lang in ["ar", "zh_TW", "hu", "el"] {
        let po = built_in(lang).unwrap();
        let map: std::collections::HashMap<String, String> = parse_po(po).into_iter().filter(|(i, _)| !i.is_empty()).collect();
        let empty: Vec<&String> = map.iter().filter(|(_, s)| s.is_empty()).map(|(i, _)| i).take(3).collect();
        assert!(map.len() > 1900 && empty.is_empty(), "{lang}: {} texts, untranslated e.g. {empty:?}", map.len());
    }
    // Arabic is written right to left (the interface turns round, the text views don't)
    assert!(!is_rtl() || language() == "ar");
}
