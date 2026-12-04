// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 18, part 0: unit tests for the control audit of Paket A. Each failed
//! before its fix (logs in .tmp/before18-*.txt; see README → Round 18).

#[cfg(test)]
mod tests {
    use crate::compare::{self, diff, take_block, Options};
    use std::time::{Duration, Instant};

    /// The block of `a`/`b` (ignoring line endings) that `pick` chooses, taken into `to`.
    fn take(target: &str, source: &str, into_left: bool, nl: Option<&str>) -> String {
        let (l, r) = if into_left { (target, source) } else { (source, target) };
        let d = diff(l, r, Options { ignore_eol: true, ..Default::default() }, &|| false, None).unwrap().unwrap();
        let blk = d.blocks.first().expect("one difference").clone();
        let (tr, sr) = if into_left { (blk.a, blk.b) } else { (blk.b, blk.a) };
        take_block(target, source, tr, sr, nl)
    }

    // 0b: the edges of "Übernehmen" – a table
    #[test]
    fn p0b_take_at_the_edges() {
        let cases: &[(&str, &str, &str, &str)] = &[
            // (name, target, source, expected target afterwards)
            ("append at end without EOL", "a\nb", "a\nb\nc\n", "a\nb\nc\n"),
            ("only the last line break differs (add it)", "a\nb", "a\nb\n", "a\nb\n"),
            ("only the last line break differs (remove it)", "a\nb\n", "a\nb", "a\nb"),
            ("remove the last line: no extra EOL", "a\nb\nc", "a\nb", "a\nb"),
            ("remove the last line with EOL", "a\nb\nc\n", "a\nb\n", "a\nb\n"),
            ("change the first line", "x\nb\n", "a\nb\n", "a\nb\n"),
            ("insert before the first line", "b\n", "a\nb\n", "a\nb\n"),
            ("change the last line without EOL", "a\nx", "a\nb", "a\nb"),
            ("into an empty document", "", "x\ny\n", "x\ny\n"),
            ("everything removed", "x\ny\n", "", ""),
            ("middle insert", "a\nc\n", "a\nb\nc\n", "a\nb\nc\n"),
        ];
        let mut bad = Vec::new();
        for (name, t, s, want) in cases {
            let got = take(t, s, true, Some("\n"));
            if got != *want {
                bad.push(format!("{name}: {t:?} ← {s:?} gave {got:?}, want {want:?}"));
            }
        }
        // CRLF target, LF source: the target's line breaks
        let got = take("a\r\nb", "a\nb\nc\n", true, Some("\r\n"));
        if got != "a\r\nb\r\nc\r\n" {
            bad.push(format!("CRLF: gave {got:?}"));
        }
        // mixed: lines outside the block keep their own endings
        let got = take("a\rb\r\nx\n", "a\nb\ny\n", true, Some("\n"));
        if got != "a\rb\r\ny\n" {
            bad.push(format!("mixed: gave {got:?}"));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    fn different(n: usize, tag: &str) -> String {
        (0..n).map(|i| format!("{tag} {i} {}\n", i * 7919 % 100_003)).collect()
    }

    // 0c: a running diff stops at once when it is cancelled (also inside the computation)
    #[test]
    fn p0c_cancel_stops_inside_the_computation() {
        let (a, b) = (different(100_000, "links"), different(100_000, "rechts"));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let c2 = cancel.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = diff(&a, &b, Options::default(), &move || c2.load(std::sync::atomic::Ordering::Relaxed), None);
            let _ = tx.send(r.map(|d| d.is_none()));
        });
        std::thread::sleep(Duration::from_millis(400));
        let t = Instant::now();
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = rx.recv_timeout(Duration::from_millis(1500));
        assert_eq!(r, Ok(Ok(true)), "the diff did not stop within 1.5 s after the cancel ({:?})", t.elapsed());
    }

    // 0c: with the GUI's deadline 2 × 100 000 completely different lines give a result in time
    #[test]
    fn p0c_deadline_gives_a_result_in_time() {
        let (a, b) = (different(100_000, "links"), different(100_000, "rechts"));
        let t = Instant::now();
        let r = diff(&a, &b, Options::default(), &|| false, Some(Instant::now() + compare::GUI_DEADLINE));
        let took = t.elapsed();
        assert!(took < Duration::from_secs(6), "took {took:?}");
        let d = r.unwrap().unwrap();
        assert_eq!(d.counts().2, 100_000, "{:?}", d.counts());
    }

    // 0d: keys like ComparePlus in both profiles
    #[test]
    fn p0d_compare_keys_like_compareplus() {
        for id in [0, 1] {
            let k = |a: &str| crate::shortcuts::accels_for(id, a).to_vec();
            assert_eq!(k("compare-previous"), vec!["<Alt>Page_Up"], "profile {id}");
            assert_eq!(k("compare-next"), vec!["<Alt>Page_Down"], "profile {id}");
            assert_eq!(k("compare-first"), vec!["<Ctrl><Alt>Page_Up"], "profile {id}");
            assert_eq!(k("compare-last"), vec!["<Ctrl><Alt>Page_Down"], "profile {id}");
            assert_eq!(k("compare-saved"), vec!["<Ctrl><Alt>d"], "profile {id}");
            assert_eq!(k("compare-git"), vec!["<Ctrl><Alt>g"], "profile {id}");
        }
    }

    fn git(dir: &std::path::Path, args: &[&str]) -> bool {
        std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .output()
            .is_ok_and(|o| o.status.success())
    }

    // 0e: the blob size is checked before it is unpacked; a symbolic link is named as such
    #[test]
    fn p0e_git_size_and_symlink() {
        let dir = crate::testdir::root().join(format!("kladde-a18-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if !git(&dir, &["init", "-q"]) {
            eprintln!("git not available: test skipped");
            return;
        }
        std::fs::write(dir.join("big.txt"), "x".repeat(5000)).unwrap();
        std::os::unix::fs::symlink("big.txt", dir.join("link.txt")).unwrap();
        assert!(git(&dir, &["add", "big.txt", "link.txt"]) && git(&dir, &["commit", "-q", "-m", "x"]));
        let r = compare::git_head_version_max(&dir.join("big.txt"), 1000);
        assert!(r.as_ref().is_err_and(|e| e.contains("zu groß")), "{:?}", r.as_ref().map(|v| v.len()));
        assert_eq!(compare::git_head_version_max(&dir.join("big.txt"), 10_000).map(|v| v.len()), Ok(5000));
        // link.txt (in the work tree a link to big.txt) is a link in the commit too
        let r = compare::git_head_version_max(&dir.join("link.txt"), 10_000);
        assert!(r.as_ref().is_err_and(|e| e.contains("symbolischer Link")), "{:?}", r.map(|v| String::from_utf8_lossy(&v).to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Paket B 1: "In Dateien ersetzen" is never reachable through MCP
    #[test]
    fn b1_no_mcp_tool_replaces_in_files() {
        for access in [crate::mcp::Access::Read, crate::mcp::Access::Edit, crate::mcp::Access::Files] {
            let names = crate::mcp::tool_names_for(access);
            assert!(!names.iter().any(|n| n.contains("in_files") || n.contains("replace_files") || n.contains("macro") || n.contains("session")), "{names:?}");
        }
    }

    // 0j: UTF-16 without BOM is recognised (not "binary")
    #[test]
    fn p0j_utf16_without_bom() {
        let text = "Hallo Welt – Grüße\r\nzweite Zeile\r\n";
        let le: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let be: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        for (bytes, enc) in [(le, crate::textio::Enc::Utf16Le), (be, crate::textio::Enc::Utf16Be)] {
            let d = crate::textio::decode(&bytes, None);
            let d = d.unwrap_or_else(|e| panic!("{enc:?}: {e}"));
            assert_eq!((d.text.as_str(), d.enc, d.bom), (text, enc, false));
        }
        // real binary data stays binary
        assert!(crate::textio::decode(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0", None).is_err());
        // (the MCP self-test's tiny binary file: one zero byte is no UTF-16)
        assert!(crate::textio::decode(b"PNG\x00\x01\x02", None).is_err());
    }
}
