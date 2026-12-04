// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 26 (Korrekturrunde H: the control audit of Paket F): tests that
//! failed before the fixes (.tmp/before26-unit.txt). Based on the auditor's
//! .tmp/auditF/auditf_unit.rs, with assertions. GUI parts: checks26.rs and
//! tools/check-cli26.sh.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use crate::lineops::{self, SortMode as M};

    fn tmp(n: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a26-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn mode(p: &Path) -> (u32, bool) {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::symlink_metadata(p).unwrap();
        (m.permissions().mode() & 0o777, m.file_type().is_symlink())
    }

    // 1: backups (and Kladde++'s other own files) never write through a symbolic link
    #[test]
    fn p1_no_write_through_symlinks() {
        let d = tmp("sym");
        let f = d.join("notiz.txt");
        std::fs::write(&f, "INHALT").unwrap();
        let victim = d.join("victim.cfg");
        std::fs::write(&victim, "VICTIM").unwrap();
        std::os::unix::fs::symlink(&victim, d.join("notiz.txt.bak")).unwrap();
        let cfg = crate::backup::Config { mode: 1, dir: d.join("bk"), keep: 3, days: 0 };
        let r = crate::backup::make(&cfg, &f);
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "VICTIM", "the target of the .bak link was overwritten ({r:?})");
        assert_eq!(mode(&d.join("notiz.txt.bak")), (0o600, false), "the .bak is not a private file of its own");
        assert_eq!(std::fs::read_to_string(d.join("notiz.txt.bak")).unwrap(), "INHALT");
        // a dangling link: replaced, nothing created at its target
        let g = d.join("g.txt");
        std::fs::write(&g, "G").unwrap();
        std::os::unix::fs::symlink(d.join("nowhere/x"), d.join("g.txt.bak")).unwrap();
        let _ = crate::backup::make(&cfg, &g);
        assert!(!d.join("nowhere").exists());
        // settings.json as a link into a folder others may write to: neither
        // followed nor replaced (round 28: the person's own safe link is followed –
        // audit28::p3; before round 28 every link was replaced by a file)
        let conf = d.join("conf");
        std::fs::create_dir_all(&conf).unwrap();
        let open = d.join("offen");
        std::fs::create_dir_all(&open).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        }
        std::fs::write(open.join("foreign.json"), "{\"foreign\": true}").unwrap();
        std::os::unix::fs::symlink(open.join("foreign.json"), conf.join("settings.json")).unwrap();
        crate::settings::Settings::default().save_to(&conf);
        assert_eq!(std::fs::read_to_string(open.join("foreign.json")).unwrap(), "{\"foreign\": true}", "settings were written through a link");
        assert!(mode(&conf.join("settings.json")).1, "the link was replaced");
        // the safe write itself
        std::os::unix::fs::symlink(&victim, d.join("own.json")).unwrap();
        crate::textio::atomic_write_private(&d.join("own.json"), b"OWN").unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "VICTIM");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 2: two verbose backups in the same second: two copies, nothing overwritten
    #[test]
    fn p2_verbose_backups_never_overwrite() {
        let d = tmp("verb");
        let f = d.join("v.txt");
        let cfg = crate::backup::Config { mode: 2, dir: d.join("bk"), keep: 10, days: 0 };
        let mut made = Vec::new();
        for i in 0..3 {
            std::fs::write(&f, format!("VERSION-{i}")).unwrap();
            made.push(crate::backup::make(&cfg, &f).unwrap().unwrap());
        }
        let dir = made[0].parent().unwrap().to_path_buf();
        let mut contents: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
        contents.sort();
        assert_eq!(contents, ["VERSION-0", "VERSION-1", "VERSION-2"], "{made:?}");
        assert!(made.iter().all(|p| crate::backup::is_own_copy("v.txt", &p.file_name().unwrap().to_string_lossy())));
        // keep=1: only the newest stays
        let c1 = crate::backup::Config { keep: 1, ..cfg };
        crate::backup::clean(&c1, &f, std::time::SystemTime::now());
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
        assert_eq!(left, ["VERSION-2"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    // 5: sorting is n log n (100 000 lines)
    #[test]
    fn p5_sorting_is_fast() {
        let n = 100_000;
        let old: Vec<(String, String)> = (0..n).map(|i| (format!("line {:08}", n - i), "\n".to_string())).collect();
        let mut new: Vec<String> = old.iter().map(|(c, _)| c.clone()).collect();
        new.sort();
        let t = Instant::now();
        let out = lineops::assign_line_ends(&old, &new, "\n");
        assert_eq!(out.len(), n);
        let a = t.elapsed();
        let olds: Vec<(String, String)> = (0..n).map(|i| ("same".to_string(), if i % 2 == 0 { "\r\n" } else { "\n" }.to_string())).collect();
        let news: Vec<String> = olds.iter().map(|(c, _)| c.clone()).collect();
        let t = Instant::now();
        let same = lineops::assign_line_ends(&olds, &news, "\n");
        let b = t.elapsed();
        // identical lines keep their own endings in their order
        assert_eq!(same[0].1, "\r\n");
        assert_eq!(same[1].1, "\n");
        let lines: Vec<String> = (0..n).map(|i| format!("r{i}")).collect();
        let keys: Vec<String> = (0..n).map(|_| "k".to_string()).collect();
        let t = Instant::now();
        let r = lineops::sort_keyed(&lines, &keys, M::Lex);
        let c = t.elapsed();
        assert_eq!(r, lines, "equal keys keep their order");
        // a different text of the same length: in order, each line once
        let partly: Vec<String> = (0..n).map(|i| if i % 3 == 0 { format!("neu {i}") } else { old[i].0.clone() }).collect();
        let t = Instant::now();
        let _ = lineops::assign_line_ends(&old[..n - 1], &partly, "\n");
        let e = t.elapsed();
        let limit = Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 500 });
        assert!(a < limit && b < limit && c < limit && e < limit, "assign {a:?}, identical {b:?}, keyed {c:?}, in order {e:?}");
    }

    // 6: links: mailto without attachments, invisible characters, hosts, length, punycode
    #[test]
    fn p6_link_rules() {
        use crate::links::{classify, find_urls, Link};
        let m = classify("mailto:a@b.de?attach=/home/x/.ssh/id_rsa&subject=Hallo&body=hi&attachment=x");
        assert_eq!(m, Link::Web("mailto:a@b.de?subject=Hallo&body=hi".into()));
        assert_eq!(classify("mailto:a@b.de?Attach=%2Fhome%2Fx"), Link::Web("mailto:a@b.de".into()));
        let t = "siehe https://a.de/\u{202E}gpj.exe und https://b.de/x\u{200B}y";
        let got: Vec<&str> = find_urls(t).into_iter().map(|(a, b)| &t[a..b]).collect();
        assert_eq!(got, ["https://a.de/", "https://b.de/x"]);
        for bad in ["https://a.de/\u{202E}x", "https://a.de/\u{FEFF}x", "https://a.de/\u{2066}x"] {
            assert!(matches!(classify(bad), Link::Refused(_)), "{bad:?}");
        }
        assert!(matches!(classify("file://server/share/x"), Link::Refused(_)));
        assert_eq!(classify("file://localhost/etc/hosts"), Link::File(PathBuf::from("/etc/hosts")));
        let long = format!("https://a.de/{}", "a".repeat(9000));
        assert!(matches!(classify(&long), Link::Refused(_)));
        assert!(crate::links::search_url(crate::links::DEFAULT_ENGINE, &"x ".repeat(5000)).is_none(), "a 10 KB search address");
        let shown = crate::links::display_url("https://аррӏе.com/pfad");
        assert!(shown.contains("xn--"), "{shown}");
        assert_eq!(crate::links::display_url("https://a.de/x"), "https://a.de/x");
    }

    // 7: -r: limits for folders and time, no symlink loops
    #[test]
    fn p7_recursive_limits() {
        let d = tmp("rec");
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("a/b/x.txt"), "").unwrap();
        std::os::unix::fs::symlink(&d, d.join("a/loop")).unwrap();
        std::os::unix::fs::symlink("/", d.join("a/root")).unwrap();
        for i in 0..300 {
            std::fs::create_dir_all(d.join(format!("m/{}/{i}", i / 20))).unwrap();
        }
        let r = crate::cmdline::expand_recursive_with(&format!("{}/*.txt", d.display()), Path::new("/"), 100, Duration::from_secs(5));
        assert!(r.more, "a limit of 100 folders was not kept");
        assert!(r.reason.is_some());
        let r = crate::cmdline::expand_recursive_with(&format!("{}/a/*.txt", d.display()), Path::new("/"), 10_000, Duration::from_secs(5));
        assert_eq!(r.files, vec![d.join("a/b/x.txt")], "links to folders are never followed");
        let r = crate::cmdline::expand_recursive_with(&format!("{}/*.nix", d.display()), Path::new("/"), 10_000, Duration::from_millis(0));
        assert!(r.more && r.reason.is_some(), "a time limit of 0 was not kept");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 8: command line: -titleAdd clean, -settingsDir checks, -p message
    #[test]
    fn p8_command_line_values() {
        let a = |x: &[&str]| crate::cmdline::parse(&x.iter().map(|s| s.to_string()).collect::<Vec<_>>(), |_| false);
        let c = a(&["-titleAdd=A\x1b[31mB\nC\u{202E}D\u{200F}E\u{FEFF}F"]);
        assert_eq!(c.title_add.as_deref(), Some("A[31mBCDEF"));
        let c = a(&["-settingsDir="]);
        assert!(c.settings_dir.is_none() && c.errors.iter().any(|e| e.contains("settingsDir")), "{:?}", c.errors);
        let home = std::env::var("HOME").unwrap_or_default();
        let c = a(&["-settingsDir=~/portabel"]);
        assert_eq!(c.settings_dir.as_deref(), Some(format!("{home}/portabel").as_str()));
        let c = a(&["-pabc"]);
        assert!(c.errors.iter().any(|e| e.contains("-p") && !e.contains("Unbekannte")), "{:?}", c.errors);
        let c = a(&["-p99999999999999999999"]);
        assert!(c.byte_pos.is_none() && c.errors.iter().any(|e| e.contains("-p")), "{:?}", c.errors);
    }

    // 10: the new sorting commands are recorded in macros
    #[test]
    fn p10_new_sorts_are_recordable() {
        for a in ["sort-lines-locale", "sort-lines-locale-desc", "sort-lines-integer", "sort-lines-integer-desc", "sort-lines-decimal-comma", "sort-lines-decimal-comma-desc", "sort-lines-decimal-dot", "sort-lines-decimal-dot-desc", "spaces-to-tabs-all"] {
            assert!(crate::editor::RECORDABLE.contains(&a), "{a}");
        }
    }
}
