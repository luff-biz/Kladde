// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 22 (correction round after Paket E: the control audit of Paket D):
//! tests that failed before the fixes (.tmp/before22-unit.txt). Based on the
//! auditor's .tmp/auditD/auditd.rs, with assertions. GUI parts: checks22.rs.

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;
    use std::time::Instant;

    use crate::replacefiles::*;
    use crate::searchcore::{build_regex, FolderOptions, Mode, Query};

    fn tmp(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a22-{name}-{}", std::process::id()));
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
    fn pl(root: &Path, w: &What) -> Plan {
        let o = FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: vec![] };
        plan(root, w, &o, &HashMap::new(), &AtomicBool::new(false)).unwrap()
    }

    // 2: the XML reader and the coded lists are linear
    #[test]
    fn p2_import_parsing_is_linear() {
        let xml = format!("<NotepadPlus><UserLang name=\"x\"><KeywordLists><Keywords name=\"Keywords1\">{}</Keywords></KeywordLists></UserLang></NotepadPlus>", "&".repeat(1024 * 1024 - 200));
        let t = Instant::now();
        let r = crate::udl::parse(&xml);
        assert!(r.is_ok(), "{:?}", r.err());
        assert!(t.elapsed().as_secs_f64() < 1.0, "1 MiB of '&': {:.2} s", t.elapsed().as_secs_f64());
        let s: String = (0..34_000).map(|i| format!("00a{i} ")).collect(); // ~340 KiB
        let xml = format!("<UserLang name=\"y\"><KeywordLists><Keywords name=\"Delimiters\">{s}</Keywords></KeywordLists></UserLang>");
        let t = Instant::now();
        let r = crate::udl::parse(&xml);
        assert!(r.is_ok());
        assert!(t.elapsed().as_secs_f64() < 1.0, "340 KiB delimiter list: {:.2} s", t.elapsed().as_secs_f64());
        // a size limit of 2 MB for imports
        let big = format!("<UserLang name=\"z\">{}</UserLang>", " ".repeat(2 * 1024 * 1024 + 10));
        assert!(crate::udl::parse(&big).is_err(), "more than 2 MB accepted");
    }

    // 3: big keyword lists: every regular expression compiles; a cut is reported
    #[test]
    fn p3_big_keyword_lists_compile() {
        let kws: String = (0..100_000).map(|i| format!("kw{i} ")).collect();
        let xml = format!("<UserLang name=\"Viele\" ext=\"viel\"><KeywordLists><Keywords name=\"Keywords1\">{kws}</Keywords><Keywords name=\"Keywords2\">{kws}</Keywords></KeywordLists></UserLang>");
        let u = crate::udl::parse(&xml).unwrap();
        let kept = u[0].keywords[0].len();
        assert!(kept == 100_000 || u[0].warnings.iter().any(|w| w.contains("gekürzt")), "silently cut to {kept}");
        let l = crate::udl::lang_xml(&u[0], "udl-viele");
        let root = crate::xmlmini::parse(&l).unwrap();
        let mut ms = Vec::new();
        root.descendants("match", &mut ms);
        let mut bad = Vec::new();
        for m in &ms {
            if let Err(e) = gtk::glib::Regex::new(&m.text, gtk::glib::RegexCompileFlags::empty(), gtk::glib::RegexMatchFlags::empty()) {
                bad.push(format!("{} KiB: {}", m.text.len() / 1024, e.message()));
            }
        }
        assert!(bad.is_empty(), "{} of {} do not compile: {:?}", bad.len(), ms.len(), bad.iter().take(2).collect::<Vec<_>>());
        // the check after the import names problems
        assert!(crate::udl::check_regexes(&l).is_empty());
        assert!(!crate::udl::check_regexes("<language><definitions><context><match>(a</match></context></definitions></language>").is_empty());
    }

    // 4: 5000 scattered changes in 100 000 lines are exactly 5000 marks; saved: all green
    #[test]
    fn p4_change_history_exact_and_fast() {
        use crate::changehist::*;
        let orig: String = (0..100_000).map(|i| format!("zeile {i} mit etwas text\n")).collect();
        let b = Base::new(&orig);
        let mut cur = lines(&orig);
        // the 100 000 lines (the empty piece after the last line break is not one of them)
        for k in (0..100_000).step_by(20) {
            cur[k] = format!("geändert {k}");
        }
        let t = Instant::now();
        let (st, b2) = b.states(&cur);
        let dt = t.elapsed().as_secs_f64();
        let modified = st.iter().filter(|s| **s == State::Modified).count();
        assert_eq!(modified, 5000, "{dt:.2} s");
        let b3 = b2.saved_as(&cur.join("\n"));
        let (st, _) = b3.states(&cur);
        assert_eq!(st.iter().filter(|s| **s == State::Saved).count(), 5000);
        assert_eq!(st.iter().filter(|s| **s == State::Modified).count(), 0);
        // a text too different to compare in time: nothing is marked wrongly
        let rev: Vec<String> = cur.iter().rev().cloned().collect();
        let (st, _) = b3.states(&rev);
        let marked = st.iter().filter(|s| **s != State::None).count();
        assert!(marked == 0 || marked >= rev.len() - 2, "{marked} of {} marked (a partial guess)", rev.len());
    }

    // 5: "\s+$" takes the last line break of every file: the plan says so
    #[test]
    fn p5_preview_names_lost_final_line_breaks() {
        let d = tmp("eol");
        std::fs::write(d.join("lf.txt"), "zeile eins\nzeile zwei\n").unwrap();
        std::fs::write(d.join("crlf.txt"), "zeile eins\r\nzeile zwei\r\n").unwrap();
        std::fs::write(d.join("noeol.txt"), "a  \nb").unwrap();
        let p = pl(&d, &what("\\s+$", "", Mode::Regex));
        assert_eq!(p.lose_final_eol, 2, "{:?}", p.files.iter().map(|f| &f.label).collect::<Vec<_>>());
        let p = pl(&d, &what("[ \\t]+$", "", Mode::Regex));
        assert_eq!(p.lose_final_eol, 0);
    }

    // 6: a hard-linked file whose in-place write was cut off: undo restores it
    #[test]
    fn p6_cut_in_place_write_is_undone() {
        let d = tmp("hl");
        let out = tmp("hlout");
        let bk = tmp("hlbk");
        let orig = "alt ".repeat(10_000);
        std::fs::write(d.join("h.txt"), &orig).unwrap();
        std::fs::hard_link(d.join("h.txt"), out.join("h2.txt")).unwrap();
        let r = apply(&pl(&d, &what("alt", "neu", Mode::Normal)), &bk, &AtomicBool::new(false), &|_, _| {});
        assert_eq!(r.written.len(), 1);
        // the state of a crash in the middle of the write: half the file, no "Done"
        let full = std::fs::read(d.join("h.txt")).unwrap();
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().write(true).open(d.join("h.txt")).unwrap();
            f.set_len(0).unwrap();
            f.write_all(&full[..full.len() / 2]).unwrap();
        }
        let man = bk.read_dir().unwrap().flatten().next().unwrap().path().join("manifest.jsonl");
        let t = std::fs::read_to_string(&man).unwrap();
        // (the scaffold looked for "Done"; the manifest writes the kind in small letters)
        assert!(t.contains("\"kind\":\"done\""), "{t}");
        let kept: Vec<&str> = t.lines().filter(|l| !l.contains("\"kind\":\"done\"")).collect();
        std::fs::write(&man, kept.join("\n") + "\n").unwrap();
        let u = undo_last(&bk).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("h.txt")).unwrap(), orig, "not restored: {:?}", u.skipped);
        assert_eq!(std::fs::read_to_string(out.join("h2.txt")).unwrap(), orig, "the other name");
    }

    // 8: path completion: the prefix before the limit, folders behind links get "/"
    #[test]
    fn p8_path_completion_prefix_and_links() {
        let d = tmp("pc");
        // Korrekturrunde N (Teil 0): the 25 000 files go right after this test – also when it fails
        let _gone = crate::testdir::Gone(d.clone());
        let big = d.join("gross");
        std::fs::create_dir_all(&big).unwrap();
        for i in 0..25_000 {
            std::fs::write(big.join(format!("f{i:06}")), "").unwrap();
        }
        std::fs::write(big.join("zz_gesucht.txt"), "").unwrap();
        let r = crate::autocomplete::path_entries("gross/zz", Some(&d), None, 300);
        assert!(r.iter().any(|e| e.1 == "zz_gesucht.txt"), "{r:?}");
        std::os::unix::fs::symlink(&big, d.join("zeiger")).unwrap();
        let r = crate::autocomplete::path_entries("zei", Some(&d), None, 300);
        assert_eq!(r.first().map(|e| e.1.as_str()), Some("zeiger/"), "{r:?}");
    }

    // 9: with writes blocked (damaged settings.json) the changes of the session go to a separate file
    #[test]
    fn p9_blocked_settings_go_to_a_separate_file() {
        let d = tmp("set22");
        let orig = "{ \"run_commands\": [ kaputt";
        std::fs::write(d.join("settings.json"), orig).unwrap();
        let l = crate::settings::load_settings_from(&d);
        let mut s = l.settings;
        s.font = "Neu 12".into();
        s.save_to(&d);
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), orig);
        let sep = d.join(crate::settings::SESSION_COPY);
        assert!(std::fs::read_to_string(&sep).is_ok_and(|t| t.contains("Neu 12")), "the changes of the session were dropped");
        // round 23: the block belongs to this folder only (other tests run in parallel)
        crate::settings::allow_settings_writes_in(&d);
    }

    // 9: one bad entry of a list drops only that entry, not the whole list
    #[test]
    fn p9_bad_single_entries_are_dropped_one_by_one() {
        let d = tmp("set22b");
        let t = r#"{ "font": "Mono 13", "run_commands": [ {"name": "a", "command": "echo a", "accel": ""}, {"name": 5, "command": "x"}, {"name": "c", "command": "echo c", "accel": ""} ] }"#;
        std::fs::write(d.join("settings.json"), t).unwrap();
        let l = crate::settings::load_settings_from(&d);
        assert_eq!(l.settings.font, "Mono 13");
        let names: Vec<&str> = l.settings.run_commands.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["a", "c"], "{:?}", l.warning);
    }
}
