// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 14: tests for the findings of the data-safety audit of round 12.
//! Each one failed before its fix (see README → Round 14).

#[cfg(test)]
mod tests {
    use crate::textio::{decode, encode, Enc};

    fn cp1252(s: &str) -> Vec<u8> {
        encode(s, Enc::Windows1252, false).unwrap()
    }

    // 4: short texts without a clear hint are windows-1252, not ISO-8859-2/1250/Big5
    #[test]
    fn p4_short_texts_are_windows_1252() {
        for t in ["«Zitat»", "©2024 Müller", "Nr. ² ³", "µm", "Grüße", "café crème"] {
            let d = decode(&cp1252(t), None).unwrap();
            assert_eq!((d.enc, d.text.as_str()), (Enc::Windows1252, t), "{t}");
        }
    }

    // 5: mixed line endings and lone CR stay as they are when saving
    #[test]
    fn p5_mixed_line_endings_survive_a_save() {
        let original = b"a\r\nb\nc\rd\r\ne";
        let d = decode(original, None).unwrap();
        // (since round 16 the text keeps every line's own ending)
        let bytes = crate::textio::encode(&d.text, d.enc, d.bom).unwrap();
        assert_eq!(bytes, original);
    }

    // 5: binary data without NUL bytes is recognised
    #[test]
    fn p5_random_bytes_without_nul_are_binary() {
        let mut x: u32 = 12345;
        let bytes: Vec<u8> = (0..2000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                ((x % 255) + 1) as u8
            })
            .collect();
        assert!(!bytes.contains(&0));
        assert!(decode(&bytes, None).is_err(), "2000 random bytes must not open as text");
        // text with tabs, form feeds and ANSI colours is still text
        assert!(decode(b"col\tumn\x0c\n\x1b[31mred\x1b[0m\n", None).is_ok());
    }

    // 6: "match limit exceeded" is reported, never swallowed (and no panic)
    #[test]
    fn p6_match_limit_is_reported() {
        use crate::searchcore::{build_regex, search_text_cancellable, Mode, Query};
        let q = Query { text: "(a+)+b".into(), mode: Mode::Regex, ..Default::default() };
        let text = format!("{}c aab", "a".repeat(40));
        let r = search_text_cancellable(&build_regex(&q).unwrap().matcher(), &text, 100, &std::sync::atomic::AtomicBool::new(false));
        let err = r.expect_err("the search must say that it stopped");
        assert!(err.contains("zu aufwendig"), "{err}");
    }

    // 7: "a:12:3" opens "a:12" at line 3 when only "a:12" exists; names with colons stay names
    #[test]
    fn p7_longest_existing_file_wins() {
        let exists = |p: &str| p == "a:12" || p == "log:2024.txt";
        let c = crate::cmdline::parse(&["a:12:3".into(), "log:2024.txt".into(), "log:2024.txt:5".into()], exists);
        assert_eq!((c.files[0].path.as_str(), c.files[0].line, c.files[0].column), ("a:12", Some(3), None));
        assert_eq!((c.files[1].path.as_str(), c.files[1].line), ("log:2024.txt", None));
        assert_eq!((c.files[2].path.as_str(), c.files[2].line), ("log:2024.txt", Some(5)));
    }

    // 9: whitespace under xml:space="preserve" and whitespace-only content stay
    #[test]
    fn p9_xml_preserves_significant_whitespace() {
        let src = "<w:p xmlns:w=\"u\"><w:r><w:t xml:space=\"preserve\"> </w:t></w:r><w:t> </w:t></w:p>";
        let min = crate::tools::xml_minify(src).unwrap();
        assert_eq!(min, src);
        let fmt = crate::tools::xml_format(src, "  ").unwrap();
        assert!(fmt.contains("<w:t xml:space=\"preserve\"> </w:t>") && fmt.contains("<w:t> </w:t>"), "{fmt}");
        let pre = "<a xml:space=\"preserve\">\n  <b/>\n</a>";
        assert_eq!(crate::tools::xml_format(pre, "    ").unwrap(), pre, "preserve keeps the layout of children too");
        // a DOCTYPE with an internal subset and an apostrophe in a comment
        let dt = "<!DOCTYPE r [\n<!-- it's here -->\n<!ENTITY e \"x\">\n]>\n<r>&e;</r>";
        assert!(crate::tools::xml_check(dt).is_ok(), "{:?}", crate::tools::xml_check(dt));
        assert!(crate::tools::xml_check("<!-- it's ok --><r/>").is_ok());
    }

    // 11: byte sequences that would come back different when saving count as lossy
    #[test]
    fn p11_ambiguous_bytes_are_lossy() {
        for (name, bytes) in [("GBK", &b"x\xa2\xe3y"[..]), ("GBK", &b"\xa3\xa0"[..]), ("Shift_JIS", &b"\xed\x40"[..]), ("EUC-JP", &b"\x8f\xa2\xb7"[..])] {
            let enc = Enc::from_id(name).unwrap();
            let d = decode(bytes, Some(enc)).unwrap();
            let back = encode(&d.text, enc, false).map(|b| b == bytes).unwrap_or(false);
            assert!(back || d.lossy, "{name} {bytes:02x?}: would be written back differently but is not marked");
        }
        // plain text in those encodings stays lossless
        let enc = Enc::from_id("Shift_JIS").unwrap();
        assert!(!decode(&encode("日本語", enc, false).unwrap(), Some(enc)).unwrap().lossy);
    }

    // 12: Notepad++ keys
    #[test]
    fn p12_notepadpp_keys() {
        use crate::shortcuts::accels_for;
        assert_eq!(accels_for(0, "sentencecase"), ["<Ctrl><Alt>u"]);
        assert_eq!(accels_for(0, "sentencecase-blend"), ["<Ctrl><Alt><Shift>u"]);
        assert_eq!(accels_for(0, "uppercase"), ["<Ctrl><Shift>u"]);
        assert_eq!(accels_for(0, "macro-play"), ["<Ctrl><Shift>p"]);
        assert!(!accels_for(0, "command-palette").contains(&"<Ctrl><Shift>p"));
        assert!(accels_for(0, "randomcase").is_empty(), "Ctrl+Alt+R is RTL in Notepad++");
        assert_eq!(accels_for(1, "command-palette"), ["<Ctrl><Shift>p"]);
    }

    // 12: "Erweitert": \r\n finds line breaks (the buffer holds \n)
    #[test]
    fn p12_extended_crlf_finds_line_breaks() {
        use crate::searchcore::{build_regex, search_text, Mode, Query};
        let q = Query { text: r"a\r\nb".into(), mode: Mode::Extended, ..Default::default() };
        assert_eq!(search_text(&build_regex(&q).unwrap(), "a\nb", 10).len(), 1);
        assert_eq!(crate::searchcore::unescape_search(r"x\r\ny\rz"), "x\ny\nz");
    }
}
