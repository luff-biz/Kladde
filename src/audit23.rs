// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 23 (Korrekturrunde G: the control audit of Paket E): tests that
//! failed before the fixes (.tmp/before23-unit.txt). Based on the auditor's
//! .tmp/auditE/audite_unit.rs, with assertions. GUI parts: checks23.rs.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use crate::textio::Eol;

    fn tmp(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a23-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 1: end_of_line of .editorconfig never changes the line ending of an existing file
    #[test]
    fn p1_editorconfig_eol_only_for_new_files() {
        use crate::editorconfig_ui::eol_on_open;
        // a file with LF lines in a folder that wants CRLF: stays LF, a hint
        assert_eq!(eol_on_open(true, Eol::Lf, Some(Eol::CrLf)), (Eol::Lf, Some(Eol::CrLf)));
        // the same ending: no hint
        assert_eq!(eol_on_open(true, Eol::CrLf, Some(Eol::CrLf)), (Eol::CrLf, None));
        // an empty / new file (no line break yet): the rule decides
        assert_eq!(eol_on_open(false, Eol::Lf, Some(Eol::CrLf)), (Eol::CrLf, None));
        assert_eq!(eol_on_open(true, Eol::Lf, None), (Eol::Lf, None));
    }

    fn rss_hwm_mb() -> u64 {
        std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0) / 1024
    }

    /// The heavy part runs in its own process (its peak memory is its own) with
    /// a hard memory limit as guard (Ollama runs on the computer).
    #[test]
    fn p2_editorconfig_search_has_a_total_budget() {
        let exe = std::env::current_exe().unwrap();
        let mut cmd = std::process::Command::new(exe);
        cmd.args(["--ignored", "--exact", "audit23::tests::p2_child_thirty_levels", "--test-threads=1", "--nocapture"]);
        // SAFETY: setrlimit in the child before exec
        unsafe {
            use std::os::unix::process::CommandExt;
            cmd.pre_exec(|| {
                let lim = libc::rlimit { rlim_cur: 3 << 30, rlim_max: 3 << 30 };
                libc::setrlimit(libc::RLIMIT_AS, &lim);
                Ok(())
            });
        }
        let out = cmd.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && text.contains("1 passed"), "{}", text.lines().filter(|l| l.contains("A23") || l.contains("panicked") || l.contains("assert")).collect::<Vec<_>>().join("\n"));
    }

    #[test]
    #[ignore]
    fn p2_child_thirty_levels() {
        // 30 folders, each with a 63 KB .editorconfig of costly patterns
        let mut text = String::new();
        let mut i = 0;
        while text.len() < 63_000 {
            text.push_str(&format!("[{{a{i},b,c,d,e,f,g,h}}{{**,*,?}}{{**,*,?}}{{**,*,?}}*?**?*]\nindent_size=2\n"));
            i += 1;
        }
        let d = tmp("ec30");
        let mut deep = d.clone();
        for k in 0..30 {
            std::fs::write(deep.join(".editorconfig"), &text).unwrap();
            deep = deep.join(format!("d{k}"));
            std::fs::create_dir_all(&deep).unwrap();
        }
        let before = rss_hwm_mb();
        let t = Instant::now();
        let p = crate::editorconfig::lookup(&deep.join("datei.txt"));
        let el = t.elapsed().as_secs_f64();
        let grown = rss_hwm_mb().saturating_sub(before);
        eprintln!("A23 30 levels: {el:.2} s, +{grown} MB, {} warnings: {:?}", p.warnings.len(), p.warnings.first());
        assert!(el < 1.0, "A23 took {el:.2} s");
        assert!(grown < 100, "A23 memory grew {grown} MB");
        assert!(p.warnings.iter().any(|w| w.contains("abgebrochen") || w.contains("stopped")), "A23 no message: {:?}", p.warnings);
        // the cache is limited by bytes
        assert!(crate::editorconfig::cache_bytes() <= 16 * 1024 * 1024, "A23 cache {} bytes", crate::editorconfig::cache_bytes());
        let _ = std::fs::remove_dir_all(&d);
    }

    // 3: settings: field by field also inside maps and lists, unknown fields kept, ranges clamped
    #[test]
    fn p3_settings_tolerant_inside_maps_keeps_unknown_and_clamps() {
        let d = tmp("settings");
        let mut v = serde_json::to_value(crate::settings::Settings::default()).unwrap();
        v["tab_width"] = serde_json::json!(-1);
        v["font"] = serde_json::json!("Keep Me 13");
        v["custom_keys"] = serde_json::json!({"save": ["<Ctrl>w"], "find": 5});
        v["lang_settings"] = serde_json::json!({"python": {"tab_width": 4}, "rust": {"tab_width": -2}});
        v["recent"] = serde_json::json!(["/a", "/b", 7]);
        v["zoom"] = serde_json::json!(99999);
        v["margin_column"] = serde_json::json!(4000000000u64);
        v["unknown_future_field"] = serde_json::json!({"x": 1});
        std::fs::write(d.join("settings.json"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
        let l = crate::settings::load_settings_from(&d);
        let s = &l.settings;
        assert_eq!(s.font, "Keep Me 13");
        assert_eq!(s.tab_width, 4);
        assert_eq!(s.custom_keys.get("save").map(|v| v.as_slice()), Some(&["<Ctrl>w".to_string()][..]));
        assert!(!s.custom_keys.contains_key("find"));
        assert!(s.lang_settings.contains_key("python"), "{:?}", s.lang_settings.keys().collect::<Vec<_>>());
        assert_eq!(s.recent, ["/a", "/b"]);
        assert!((-8..=40).contains(&s.zoom), "zoom {}", s.zoom);
        assert!((40..=200).contains(&s.margin_column), "margin {}", s.margin_column);
        s.save_to(&d);
        let after = std::fs::read_to_string(d.join("settings.json")).unwrap();
        assert!(after.contains("unknown_future_field"), "a field of a later version was dropped");
        assert!(after.contains("<Ctrl>w") && after.contains("python"));
        let _ = std::fs::remove_dir_all(&d);
    }

    // 5: no visible text without translation mark (static check of the source)
    #[test]
    fn p5_no_unmarked_visible_texts() {
        let out = std::process::Command::new("python3").arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/i18n_untranslated.py")).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{text}");
    }

    // 6: the whole LANGUAGE list counts
    #[test]
    fn p6_language_list_is_read_completely() {
        use crate::i18n::pick_language;
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        // (Paket I: 22 languages, issue #21: 26 – a language without a catalog is passed over)
        assert_eq!(pick_language(env(&[("LANGUAGE", "eo:de_DE"), ("LANG", "eo.UTF-8")])), "de");
        assert_eq!(pick_language(env(&[("LANGUAGE", "eo:en_GB:de_DE"), ("LANG", "de_DE.UTF-8")])), "en");
        assert_eq!(pick_language(env(&[("LANGUAGE", "eo"), ("LANG", "de_DE.UTF-8")])), "de");
        assert_eq!(pick_language(env(&[("LANGUAGE", "fr_FR:de_DE"), ("LANG", "fr_FR.UTF-8")])), "fr");
        assert_eq!(pick_language(env(&[("LANG", "pt_BR.UTF-8")])), "pt_BR");
        assert_eq!(pick_language(env(&[("LANG", "pt_PT.UTF-8")])), "pt");
        // issue #21: traditional Chinese for Taiwan (before: English)
        assert_eq!(pick_language(env(&[("LANG", "zh_TW.UTF-8")])), "zh_TW");
        assert_eq!(pick_language(env(&[("LANG", "nn_NO.UTF-8")])), "nb");
        assert_eq!(pick_language(env(&[("LANG", "de_AT.UTF-8")])), "de");
        assert_eq!(pick_language(env(&[("LANGUAGE", "de"), ("LC_ALL", "C")])), "en");
        assert_eq!(pick_language(env(&[])), "en");
    }

    // 9: the Alt+letter of every menu of the active language is reserved
    // (GTK parses the keys: run inside tools/isolated.sh with --ignored)
    #[test]
    #[ignore = "needs a display (GTK); run with --ignored"]
    fn p9_menu_mnemonics_are_reserved() {
        gtk::init().expect("a display for GTK");
        let mut s = crate::settings::Settings::default();
        for c in crate::menubar::mnemonic_letters() {
            let k = crate::menubar::mnemonic_accel(c);
            assert!(crate::keymap::reserved_why(&s, &k).is_some(), "{k} may be taken");
        }
        // a saved macro with such a key loses it
        s.saved_macros.push(crate::settings::SavedMacro { name: "m".into(), accel: crate::menubar::mnemonic_accel(crate::menubar::mnemonic_letters()[0]), steps: serde_json::Value::Null });
        let dropped = crate::keymap::repair(&mut s);
        assert!(s.saved_macros[0].accel.is_empty(), "{dropped:?}");
    }

    // 10: closed tabs with unsaved text are never cut off the list
    #[test]
    fn p10_closed_tabs_with_unsaved_text_are_kept() {
        let mut list = Vec::new();
        for i in 0..30 {
            crate::fileio::push_closed(&mut list, crate::settings::SessionTab { text: Some(format!("ungespeichert {i}")), uri: Some(format!("file:///x/{i}.txt")), ..Default::default() }, true);
        }
        for i in 0..30 {
            crate::fileio::push_closed(&mut list, crate::settings::SessionTab { uri: Some(format!("file:///y/{i}.txt")), ..Default::default() }, false);
        }
        let unsaved = list.iter().filter(|t| t.text.is_some()).count();
        assert_eq!(unsaved, 30, "the promise of the trash dialog");
        assert!(list.len() <= 30 + 20);
    }

    // 11: names with bidi control characters are refused
    #[test]
    fn p11_bidi_controls_in_names() {
        for n in ["\u{202e}gpj.exe", "a\u{202a}b.txt", "x\u{2066}y", "rechnung\u{2069}.pdf", "a\u{200f}b"] {
            assert!(matches!(crate::workspace::check_name(n), Err(crate::workspace::NameError::Invalid(_))), "{n:?} accepted");
        }
        assert!(crate::workspace::check_name("Grüße.txt").is_ok());
    }

    // 12: the write block of a damaged settings.json belongs to its folder (tests in parallel)
    #[test]
    fn p12_settings_write_block_is_per_folder() {
        let a = tmp("blockA");
        let b = tmp("blockB");
        std::fs::write(a.join("settings.json"), "{ kaputt").unwrap();
        let _ = crate::settings::load_settings_from(&a);
        let s = crate::settings::Settings::default();
        s.save_to(&b);
        assert!(b.join("settings.json").exists(), "another folder was blocked too");
        s.save_to(&a);
        assert_eq!(std::fs::read_to_string(a.join("settings.json")).unwrap(), "{ kaputt");
        crate::settings::allow_settings_writes_in(&a);
    }
}
