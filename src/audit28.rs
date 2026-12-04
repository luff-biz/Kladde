// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 28 (Korrekturrunde J: the final audit of rounds 26 and 27): unit
//! tests that failed before the fixes (.tmp/before28-unit.txt). Based on the
//! auditor's .tmp/auditJ/hi_unit.rs, with assertions. GUI parts: checks28.rs,
//! tools/check-inst28.sh, tools/check-rescue28.sh, tools/check-isolated28.sh.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    fn tmp(n: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a28-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 3: settings.json as a link of the person (dotfiles): the target is written, the link stays
    #[test]
    fn p3_settings_through_the_persons_link() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp("set");
        let repo = d.join("dotfiles");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::set_permissions(&repo, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(repo.join("settings.json"), "{}\n").unwrap();
        let cfg = d.join("cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        std::os::unix::fs::symlink(repo.join("settings.json"), cfg.join("settings.json")).unwrap();
        let mut s = crate::settings::load_settings_from(&cfg).settings;
        s.font = "AUDIT 13".into();
        s.save_to(&cfg);
        let m = std::fs::symlink_metadata(cfg.join("settings.json")).unwrap();
        assert!(m.file_type().is_symlink(), "the link was replaced by a file");
        assert!(std::fs::read_to_string(repo.join("settings.json")).unwrap().contains("AUDIT 13"), "the dotfile did not get the change");
        // a link into a folder others may write to: neither followed nor replaced
        let open = d.join("offen");
        std::fs::create_dir_all(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        std::fs::write(open.join("settings.json"), "{}\n").unwrap();
        let cfg2 = d.join("cfg2");
        std::fs::create_dir_all(&cfg2).unwrap();
        std::os::unix::fs::symlink(open.join("settings.json"), cfg2.join("settings.json")).unwrap();
        s.save_to(&cfg2);
        assert!(std::fs::symlink_metadata(cfg2.join("settings.json")).unwrap().file_type().is_symlink(), "the unsafe link was replaced");
        assert_eq!(std::fs::read_to_string(open.join("settings.json")).unwrap(), "{}\n", "written through an unsafe link");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 4: file names with ".bak" (and look-alikes of the stamp): copies recognised, counter in place
    #[test]
    fn p4_backup_names_with_bak_in_them() {
        // on a tmpfs (fsync costs nothing): many copies in the same millisecond – the counter is used
        let shm = crate::testdir::root();
        let d = if shm.is_dir() { shm.join(format!("kladde-a28-bkn-{}", std::process::id())) } else { tmp("bkn") };
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for name in ["x.bak.txt", "x.bak", ".bak", "log.2026-12-03_101500.123", "a-1.bak", "v.2026-12-03_101500.123-2.bak"] {
            let f = d.join(name);
            let cfg = crate::backup::Config { mode: 2, dir: d.join("bk"), keep: 2, days: 0 };
            for i in 0..30 {
                std::fs::write(&f, format!("v{i}\n")).unwrap();
                crate::backup::make(&cfg, &f).unwrap();
            }
            let folder = crate::backup::target(&cfg, &f, std::time::SystemTime::now(), true).unwrap().parent().unwrap().to_path_buf();
            let mine: Vec<String> = std::fs::read_dir(&folder)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with(name) && crate::backup::is_own_copy(name, n))
                .collect();
            let all = std::fs::read_dir(&folder).unwrap().count();
            assert!(mine.len() == 2 && all == 2, "{name}: recognised {mine:?}, files in the folder: {all}");
            // the newest copy is kept (made of v29)
            let newest = mine.iter().any(|n| std::fs::read_to_string(folder.join(n)).unwrap() == "v29\n");
            assert!(newest, "{name}: the newest copy is gone: {:?}", mine.iter().map(|n| (n.clone(), std::fs::read_to_string(folder.join(n)).unwrap())).collect::<Vec<_>>());
            let _ = std::fs::remove_dir_all(&folder);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    // 5: temporary files left by a crash during writing go (for runs that are gone)
    #[test]
    fn p5_rescue_leftovers_of_a_crash_go() {
        let d = tmp("resc");
        std::fs::write(d.join("1-1-1.json"), b"{\"text\": \"halb").unwrap();
        std::fs::write(d.join("1-1-2.json"), b"").unwrap();
        std::fs::write(d.join(".1-1-3.json.kladde-1-0.tmp"), b"{}").unwrap();
        std::fs::write(d.join("victim.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(d.join("victim.txt"), d.join("1-1-4.json")).unwrap();
        let good = crate::settings::SessionTab { title: Some("Neu 1".into()), text: Some("GUT".into()), ..Default::default() };
        std::fs::write(d.join("2-2-1.json"), serde_json::to_vec(&good).unwrap()).unwrap();
        let o = crate::rescue::orphans_in(&d);
        assert_eq!(o.iter().map(|(t, _)| t.text.clone().unwrap_or_default()).collect::<Vec<_>>(), vec!["GUT".to_string()]);
        assert!(!d.join(".1-1-3.json.kladde-1-0.tmp").exists(), "the temporary file of a crash is still there");
        assert_eq!(std::fs::read(d.join("victim.txt")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod merge28 {
    // 5: an emergency copy OLDER than the session never replaces the session's text
    #[test]
    fn p5_older_copy_keeps_the_newer_session_text() {
        let d = crate::testdir::root().join(format!("kladde-a28-merge-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let copy = d.join("9-9-1.json");
        std::fs::write(&copy, "{}").unwrap();
        let later = std::fs::metadata(&copy).unwrap().modified().unwrap() + std::time::Duration::from_secs(10);
        let mut s = crate::settings::Session::default();
        s.tabs.push(crate::settings::SessionTab { uri: Some("file:///a.txt".into()), text: Some("NEUER STAND".into()), ..Default::default() });
        let old = vec![(crate::settings::SessionTab { uri: Some("file:///a.txt".into()), text: Some("ALTER STAND".into()), ..Default::default() }, copy.clone())];
        crate::rescue::merge(&mut s, &old, Some(later));
        assert_eq!(s.tabs[0].text.as_deref(), Some("NEUER STAND"));
        // a newer copy wins
        crate::rescue::merge(&mut s, &old, Some(std::time::UNIX_EPOCH));
        assert_eq!(s.tabs[0].text.as_deref(), Some("ALTER STAND"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
