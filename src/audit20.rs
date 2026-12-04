// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 20, part 0: unit tests for the control audit of Paket B (several
//! taken over from the auditor's scaffold auditb.rs, made into assertions).
//! Each failed before its fix (logs in .tmp/before20-*.txt; see README).

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use crate::replacefiles::*;
    use crate::searchcore::{build_regex, FolderOptions, Mode, Query};

    fn tmp(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a20-{name}-{}", std::process::id()));
        if d.exists() {
            let _ = std::process::Command::new("chmod").args(["-R", "u+w"]).arg(&d).status();
        }
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn what(text: &str, rep: &str, mode: Mode) -> What {
        let q = Query { text: text.into(), mode, case_sensitive: true, whole_word: false, dot_all: false };
        What { pattern: build_regex(&q).unwrap(), mode, replacement: rep.into() }
    }
    fn opts() -> FolderOptions {
        FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: vec![] }
    }
    fn pl(root: &Path, w: &What) -> Plan {
        plan(root, w, &opts(), &HashMap::new(), &AtomicBool::new(false)).unwrap()
    }
    fn ap(p: &Plan, bk: &Path) -> Report {
        apply(p, bk, &AtomicBool::new(false), &|_, _| {})
    }

    // 0a: a damaged settings.json is kept aside and never overwritten with defaults
    #[test]
    fn p0a_damaged_settings_are_not_overwritten() {
        let d = tmp("settings");
        std::fs::write(d.join("settings.json"), "{ \"saved_macros\": [ kaputt").unwrap();
        let loaded = crate::settings::load_settings_from(&d);
        assert!(loaded.warning.is_some(), "no message about the damaged file");
        let bad: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("settings.json.bad-")).collect();
        assert_eq!(bad.len(), 1, "no copy settings.json.bad-<time>");
        loaded.settings.save_to(&d);
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), "{ \"saved_macros\": [ kaputt", "overwritten without the person's consent");
        crate::settings::allow_settings_writes_in(&d);
        // generations like the session: the good file before a save becomes .1
        let g = tmp("settings-gen");
        let mut s = crate::settings::Settings { tab_width: 3, ..Default::default() };
        s.save_to(&g);
        s.tab_width = 5;
        s.save_to(&g);
        let one: crate::settings::Settings = serde_json::from_str(&std::fs::read_to_string(g.join("settings.json.1")).unwrap()).unwrap();
        assert_eq!(one.tab_width, 3);
    }

    // 0b: ^ $ \s in CRLF files never split CR from LF (PCRE2 NEWLINE_ANYCRLF)
    #[test]
    fn p0b_regex_in_crlf_files() {
        let cases: &[(&str, &[u8], &str, &str, &[u8])] = &[
            // (like N++: a greedy \s also takes the line end when "$" is the file's end – so a last line follows)
            ("trim_crlf", b"abc  \r\ndef\t\r\nghi", r"\s+$", "", b"abc\r\ndef\r\nghi"),
            ("dollar_crlf", b"a\r\nb\r\n", r"$", "X", b"aX\r\nbX\r\nX"),
            ("dotdollar_crlf", b"ab\r\ncd\r\n", r".$", "X", b"aX\r\ncX\r\n"),
            ("emptyline_crlf", b"a\r\n\r\nb\r\n", r"^\r?\n", "", b"a\r\nb\r\n"),
            ("backref", b"k=v\r\nx=y\r\n", r"(\w)=(\w)", r"\2=\1", b"v=k\r\ny=x\r\n"),
            ("dollar_ref", b"k=v\n", r"(\w)=(\w)", r"$2=$1", b"v=k\n"),
            ("multiline_crlf", b"begin\r\nmid\r\nend\r\n", r"begin\r?\nmid", r"B\nM", b"B\r\nM\r\nend\r\n"),
        ];
        let mut bad = Vec::new();
        for (name, content, pat, rep, want) in cases {
            let d = tmp(&format!("rx-{name}"));
            let bk = tmp(&format!("rx-{name}-bk"));
            std::fs::write(d.join("f.txt"), content).unwrap();
            ap(&pl(&d, &what(pat, rep, Mode::Regex)), &bk);
            let got = std::fs::read(d.join("f.txt")).unwrap();
            if got != *want {
                bad.push(format!("{name}: {:?}, want {:?}", String::from_utf8_lossy(&got), String::from_utf8_lossy(want)));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
        // the search ("Alle finden", In Dateien suchen) the same way
        let q = Query { text: r"\s+$".into(), mode: Mode::Regex, case_sensitive: true, whole_word: false, dot_all: false };
        let hits = crate::searchcore::search_text(&build_regex(&q).unwrap(), "abc  \r\ndef\r\nx", 10);
        assert_eq!(hits.iter().map(|h| h.length).collect::<Vec<_>>(), vec![2], "{hits:?}");
    }

    // 0b: the preview shows removed and added line breaks (CRLF as one symbol)
    #[test]
    fn p0b_preview_shows_line_breaks() {
        let d = tmp("prev");
        std::fs::write(d.join("f.txt"), b"eins\r\nzwei\r\n").unwrap();
        let p = pl(&d, &what(r"eins\r?\nzwei", "x", Mode::Regex));
        let c = &p.files[0].changes[0];
        assert_eq!((c.before.as_str(), c.after.as_str()), ("eins⏎zwei", "x"), "{c:?}");
        let p = pl(&d, &what("eins", r"a\nb", Mode::Regex));
        assert_eq!(p.files[0].changes[0].after, "a⏎b");
    }

    // 0c: undo never writes through a symbolic link put in the file's place
    #[test]
    fn p0c_undo_never_follows_a_link() {
        let d = tmp("undo-link");
        let bk = tmp("undo-link-bk");
        let out = tmp("undo-link-out");
        std::fs::write(d.join("d.txt"), "alt\n").unwrap();
        ap(&pl(&d, &what("alt", "neu", Mode::Normal)), &bk);
        std::fs::write(out.join("o.txt"), "neu\n").unwrap();
        std::fs::remove_file(d.join("d.txt")).unwrap();
        std::os::unix::fs::symlink(out.join("o.txt"), d.join("d.txt")).unwrap();
        let u = undo_last(&bk).unwrap();
        assert_eq!(std::fs::read_to_string(out.join("o.txt")).unwrap(), "neu\n", "undo wrote through the link to an outside file");
        assert!(u.skipped.iter().any(|(p, _)| p.ends_with("d.txt")), "{:?}", u.skipped);
        // atomic writing itself never replaces a link's target when asked not to follow
        let t = tmp("aw");
        std::fs::write(t.join("ziel"), "x").unwrap();
        std::os::unix::fs::symlink(t.join("ziel"), t.join("link")).unwrap();
        assert!(crate::textio::atomic_write_nofollow(&t.join("link"), b"y").is_err());
        assert_eq!(std::fs::read_to_string(t.join("ziel")).unwrap(), "x");
    }

    // 0e: planning is linear and can be cancelled inside one file
    #[test]
    fn p0e_plan_linear_and_cancel_inside_a_file() {
        let d = tmp("scale");
        std::fs::write(d.join("f.txt"), "x,y\n".repeat(40_000)).unwrap();
        let t = Instant::now();
        let p = pl(&d, &what("x", "z", Mode::Normal));
        assert_eq!(p.total(), 40_000);
        assert!(t.elapsed() < Duration::from_secs(3), "plan of 40 000 matches took {:?}", t.elapsed());
        let d2 = tmp("cancel");
        std::fs::write(d2.join("f.txt"), "x\n".repeat(90_000)).unwrap();
        let cancel = std::sync::Arc::new(AtomicBool::new(true));
        let t = Instant::now();
        let r = plan(&d2, &what("x", "z", Mode::Normal), &opts(), &HashMap::new(), &cancel).unwrap();
        assert!(r.cancelled && r.total() < 90_000 && t.elapsed() < Duration::from_millis(500), "cancelled {} total {} after {:?}", r.cancelled, r.total(), t.elapsed());
    }

    // 0f: a file with hard links is written in place (all names see it), group and xattr stay
    #[test]
    fn p0f_hard_links_and_metadata() {
        let d = tmp("hl");
        let bk = tmp("hl-bk");
        std::fs::write(d.join("a.txt"), "alt\n").unwrap();
        std::fs::hard_link(d.join("a.txt"), d.join("zweiter_name.dat")).unwrap();
        let ino = std::fs::metadata(d.join("a.txt")).unwrap().ino();
        let r = ap(&pl(&d, &what("alt", "neu", Mode::Normal)), &bk);
        assert_eq!(r.written.len(), 1, "{:?}", r.skipped);
        let m = std::fs::metadata(d.join("a.txt")).unwrap();
        assert_eq!((m.ino(), m.nlink()), (ino, 2), "the hard link was broken");
        assert_eq!(std::fs::read_to_string(d.join("zweiter_name.dat")).unwrap(), "neu\n");
        // a user xattr survives the atomic write
        let x = d.join("x.txt");
        std::fs::write(&x, "alt\n").unwrap();
        let set = std::process::Command::new("setfattr").args(["-n", "user.kladde", "-v", "1"]).arg(&x).status().is_ok_and(|s| s.success());
        ap(&pl(&d, &what("alt", "neu", Mode::Normal)), &bk);
        if set {
            let out = std::process::Command::new("getfattr").args(["-n", "user.kladde"]).arg(&x).output().unwrap();
            assert!(String::from_utf8_lossy(&out.stdout).contains("user.kladde"), "xattr lost");
        } else {
            eprintln!("setfattr not available or xattrs not supported: xattr part skipped");
        }
    }

    // 0g: manifest before the rename, non-UTF-8 names, rights changed since the preview, order
    #[test]
    fn p0g_manifest_names_rights_order() {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("names");
        let bk = tmp("names-bk");
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        std::fs::write(d.join(name), "alt\n").unwrap();
        let r = ap(&pl(&d, &what("alt", "neu", Mode::Normal)), &bk);
        assert_eq!(r.written.len(), 1);
        let dir = r.backup.clone().unwrap();
        let dname = dir.file_name().unwrap().to_string_lossy().to_string();
        assert!(dname.len() >= 21 && dname.as_bytes()[8] == b'T' && dname.contains('Z'), "backup folder not a sortable UTC time: {dname}");
        let u = undo_last(&bk).unwrap();
        assert_eq!(u.written.len(), 1, "undo of a non-UTF-8 name: {:?}", u.skipped);
        assert_eq!(std::fs::read_to_string(d.join(name)).unwrap(), "alt\n");
        // rights changed after the preview: skipped
        let d2 = tmp("rights");
        std::fs::write(d2.join("r.txt"), "alt\n").unwrap();
        let p = pl(&d2, &what("alt", "neu", Mode::Normal));
        std::fs::set_permissions(d2.join("r.txt"), std::fs::Permissions::from_mode(0o600)).unwrap();
        let r = ap(&p, &bk);
        assert!(r.skipped.iter().any(|(_, w)| w.contains("Rechte")), "{:?}", r.skipped);
        // the plan is sorted (same order everywhere)
        let d3 = tmp("order");
        for i in [5, 1, 9, 3, 7] {
            std::fs::write(d3.join(format!("f{i}.txt")), "alt\n").unwrap();
        }
        let labels: Vec<String> = pl(&d3, &what("alt", "neu", Mode::Normal)).files.iter().map(|f| f.label.clone()).collect();
        let mut sorted = labels.clone();
        sorted.sort();
        assert_eq!(labels, sorted);
        // our own left-over temporary files are cleaned up at the next replacement
        let d4 = tmp("orphans");
        std::fs::write(d4.join("o.txt"), "alt\n").unwrap();
        std::fs::write(d4.join(".o.txt.kladde-999999-0.tmp"), "half").unwrap();
        std::fs::write(d4.join(".fremd.tmp"), "foreign").unwrap();
        ap(&pl(&d4, &what("alt", "neu", Mode::Normal)), &bk);
        assert!(!d4.join(".o.txt.kladde-999999-0.tmp").exists(), "orphan of a dead process left");
        assert!(d4.join(".fremd.tmp").exists(), "a foreign file was removed");
    }

    // 0i: named sessions: control characters refused (no panic), limits, duplicates
    #[test]
    fn p0i_named_session_checks() {
        let r = std::panic::catch_unwind(|| crate::namedsession::parse(r#"{"kladde_session":1,"tabs":[{"path":"/tmp/a\u0000b"}]}"#));
        assert!(matches!(r, Ok(Err(_))), "NUL in a path must be refused without a panic: {r:?}");
        let many: Vec<String> = (0..600).map(|i| format!(r#"{{"path":"/tmp/f{i}.txt"}}"#)).collect();
        let r = crate::namedsession::parse(&format!(r#"{{"kladde_session":1,"tabs":[{}]}}"#, many.join(",")));
        assert!(r.is_err(), "more than 500 entries accepted");
        let s = crate::namedsession::parse(r#"{"kladde_session":1,"tabs":[{"path":"/tmp/a.txt"},{"path":"/tmp/a.txt"},{"path":"/tmp/b.txt"}]}"#).unwrap();
        assert_eq!(s.tabs.len(), 2, "duplicates kept");
    }
}

