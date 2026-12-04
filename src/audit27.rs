// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 27 (Korrekturrunde I: the control audit of Paket G): unit tests
//! that failed before the fixes (.tmp/before27-unit.txt). Based on the
//! auditor's .tmp/auditg/auditg_unit.rs, with assertions. GUI parts:
//! checks27.rs, tools/check-rescue27.sh, tools/check-load22.sh.

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn tmp(n: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a27-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 1: a closing tag only for a ">" in markup – never in script, style, a
    // processing instruction, CDATA, a comment or an attribute value
    #[test]
    fn p1_closing_tag_only_in_markup() {
        for no in ["<script>if (a<b && x>", "<style>p<b>", "<?php if ($a<b>", "<x><![CDATA[ a<b>", "<!-- <b>", "<a title=\"<b>", "<script type=\"x\">\n var s = '<p>"] {
            assert_eq!(crate::tags::closing_tag_for(no, true), None, "{no:?}");
        }
        // after a closed script/style/comment it works again
        for (yes, want) in [("<script>x<y</script><p>", "</p>"), ("<style>a<b</style><div class=\"a\">", "</div>"), ("<!-- x --><p>", "</p>"), ("<?xml version=\"1.0\"?><r>", "</r>")] {
            assert_eq!(crate::tags::closing_tag_for(yes, true).as_deref(), Some(want), "{yes:?}");
        }
    }

    // 4: CR-only line endings become lines in HTML and RTF; NUL is no character reference
    #[test]
    fn p4_export_cr_line_ends() {
        use crate::export::*;
        let o = Opts { title: "t".into(), font: "Mono".into(), size_pt: 11.0, fg: "#000000".into(), bg: "#ffffff".into(), line_numbers: true, first_line: 1 };
        let segs = vec![("eins\rzwei\r\ndrei\r".to_string(), Style::default())];
        let h = html(&segs, &o, false);
        assert!(h.contains("eins\n") && h.contains("zwei\n") && h.contains(">3 </span>drei"), "{h}");
        let r = rtf(&segs, &o);
        assert_eq!(r.matches("\\par").count(), 3, "{r}");
        let h = html(&[("a\u{0}b".to_string(), Style::default())], &o, true);
        assert!(!h.contains("&#x0;"), "{h}");
    }

    // 5: tags of 546 KB of hostile XML: linear, within 200 ms
    #[test]
    fn p5_tags_and_outline_are_linear() {
        // round 28: not an absolute time (other tests and programs run at the
        // same time – it failed under load): the time for 4 times the text,
        // compared with the time for the text, each the best of three runs.
        // Linear: about 4; quadratic (as before round 27): about 16. Plus a
        // generous absolute bound against everything being slow.
        let best = |f: &dyn Fn()| (0..3).map(|_| {
            let s = Instant::now();
            f();
            s.elapsed()
        }).min().unwrap_or_default();
        let xml = |n: usize| "<a>".repeat(n) + &"</b>".repeat(n);
        let html = |n: usize| "<div>".repeat(n) + &"</p>".repeat(n);
        let big = xml(78_000);
        assert!(big.len() > 540_000);
        let (e, _) = crate::funclist::extract_tree("xml", &big, Some(Instant::now() + Duration::from_secs(5)));
        assert!(!e.is_empty());
        let work = |t: &str, h: bool| {
            let _ = crate::funclist::extract_tree(if h { "html" } else { "xml" }, t, None);
            let _ = crate::tags::enclosing(t, t.len() / 2, h);
            let _ = crate::tags::enclosing(t, t.len() - 3, h);
        };
        for (name, make, h) in [("xml", &xml as &dyn Fn(usize) -> String, false), ("html", &html, true)] {
            let (small, large) = (make(20_000), make(80_000));
            let t1 = best(&|| work(&small, h));
            let t4 = best(&|| work(&large, h));
            let ratio = t4.as_secs_f64() / t1.as_secs_f64().max(1e-6);
            assert!(ratio < 8.0 && t4 < Duration::from_secs(3), "{name}: 20 000 tags {t1:?}, 80 000 tags {t4:?} (ratio {ratio:.1}, linear about 4, quadratic about 16)");
        }
    }

    // 9: LRM/RLM/ALM alone are no warning; lines counted with CR endings too
    #[test]
    fn p9_bidi_warning() {
        assert_eq!(crate::document::bidi_controls("שלום\u{200f} abc\u{200e}\n\u{061c}"), None);
        assert_eq!(crate::document::bidi_controls("a\rb\r\u{202e}c"), Some((1, 3)));
        assert_eq!(crate::document::bidi_controls("a\r\nb\n\u{2067}c\u{2069}"), Some((2, 3)));
    }

    // 12: the backup folder: never into a link to a folder inside it
    #[test]
    fn p12_backup_folder_never_through_a_folder_link() {
        let d = tmp("bkdir");
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let f = src.join("f.txt");
        std::fs::write(&f, "INHALT").unwrap();
        let foreign = d.join("fremd");
        std::fs::create_dir_all(&foreign).unwrap();
        let bk = d.join("bk");
        std::fs::create_dir_all(&bk).unwrap();
        // the first folder of the mirrored path is a link to a foreign folder
        let first = f.components().find_map(|c| match c {
            std::path::Component::Normal(x) => Some(x.to_owned()),
            _ => None,
        });
        std::os::unix::fs::symlink(&foreign, bk.join(first.unwrap())).unwrap();
        let cfg = crate::backup::Config { mode: 2, dir: bk.clone(), keep: 1, days: 0 };
        // an old copy in the foreign folder at the place the cleanup would look
        let rel: PathBuf = f.parent().unwrap().components().skip(2).collect();
        let old_dir = foreign.join(&rel);
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::write(old_dir.join("f.txt.2020-01-01_000000.bak"), "ALT").unwrap();
        let r = crate::backup::make(&cfg, &f);
        let mut found = Vec::new();
        let mut stack = vec![foreign.clone()];
        while let Some(p) = stack.pop() {
            for e in std::fs::read_dir(&p).unwrap().flatten() {
                if e.file_type().unwrap().is_dir() {
                    stack.push(e.path());
                } else {
                    found.push(e.path());
                }
            }
        }
        assert!(r.is_err(), "the backup went through the link: {r:?}");
        assert_eq!(found, vec![old_dir.join("f.txt.2020-01-01_000000.bak")], "files in the foreign folder: {found:?}");
        // the simple backup's fallback folder ("einfach", when the file's folder is not writable)
        let _ = std::fs::remove_dir_all(&bk);
        std::fs::create_dir_all(&bk).unwrap();
        std::os::unix::fs::symlink(&foreign, bk.join("einfach")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o555)).unwrap();
        let r = crate::backup::make(&crate::backup::Config { mode: 1, ..cfg.clone() }, &f);
        std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o755)).unwrap();
        let in_foreign = std::fs::read_dir(&foreign).unwrap().count();
        assert!(r.is_err() && in_foreign == 1, "simple backup through the link: {r:?}, {in_foreign} entries in the foreign folder");
        let _ = std::fs::remove_dir_all(&d);
    }
}
