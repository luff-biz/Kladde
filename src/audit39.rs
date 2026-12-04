// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 39 (Korrekturrunde S, the GitHub issues #32–#38). The GUI
//! parts: checks39.rs; the owner check: tools/check-owner39.sh.
#![cfg(test)]

use crate::searchcore::{Mode, Query};
use crate::textio::Eol;

fn q(text: &str) -> Query {
    Query { text: text.into(), mode: Mode::Regex, case_sensitive: true, whole_word: false, dot_all: false }
}

/// Issue #33: the single replacement at a selection uses the engine of "Alle
/// ersetzen" – also in a CRLF text, with "^" (the text before the selection
/// counts) and with a line break in the replacement.
#[test]
fn i33_one_replacement_engine() {
    use crate::docreplace::{plan, replacement_for_match};
    let text = "x=1\r\ny=2\r\n";
    // the second match (chars 5..8: "y=2")
    assert_eq!(replacement_for_match(text, &q("(\\w)=(\\d)"), "$2=$1", Eol::CrLf, (5, 8)).unwrap().as_deref(), Some("2=y"));
    // "^" matches at the selection only because a line starts there
    assert_eq!(replacement_for_match(text, &q("^y"), "[$&]", Eol::CrLf, (5, 6)).unwrap().as_deref(), Some("[y]"));
    assert_eq!(replacement_for_match("ay", &q("^y"), "[$&]", Eol::Lf, (1, 2)).unwrap(), None);
    // not a match at all
    assert_eq!(replacement_for_match(text, &q("(\\w)=(\\d)"), "$2=$1", Eol::CrLf, (0, 2)).unwrap(), None);
    // the same as "Alle ersetzen" for every match
    let all = plan(text, &q("(\\w)=(\\d)"), "$2\\n$1", Eol::CrLf, None).unwrap();
    for (s, e, new) in &all {
        assert_eq!(replacement_for_match(text, &q("(\\w)=(\\d)"), "$2\\n$1", Eol::CrLf, (*s, *e)).unwrap().as_ref(), Some(new));
    }
    assert_eq!(all[0].2, "1\r\nx");
    // "In Dateien ersetzen" prepares the replacement the same way (a literal line break too)
    assert_eq!(crate::searchcore::replacement_text("a\nb", Mode::Regex, Eol::CrLf), crate::docreplace::doc_replacement("a\nb", Mode::Regex, Eol::CrLf));
    assert_eq!(crate::searchcore::replacement_text("a\nb", Mode::Regex, Eol::CrLf), "a\r\nb");
    // the position mapping of a CRLF text
    let c = crate::searchcore::Crlf::new(text);
    for o in [0usize, 3, 5, 8, 10] {
        assert_eq!(c.orig(c.norm(o)), o, "{o}");
    }
}

/// Issue #34: blocks of neighbouring changes give the same text as the single
/// changes, and never cover a mark or tagged text between two changes.
#[test]
fn i34_blocks_are_the_same_text() {
    use crate::docreplace::coalesce;
    fn apply(text: &str, changes: &[(i32, i32, String)]) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut at = 0usize;
        for (s, e, new) in changes {
            out.extend(&chars[at..*s as usize]);
            out.push_str(new);
            at = *e as usize;
        }
        out.extend(&chars[at..]);
        out
    }
    // a small random generator (no crate): xorshift
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n.max(1)
    };
    for round in 0..300 {
        let len = 1 + rnd(3000) as usize;
        let text: String = (0..len).map(|_| ['a', 'ä', '\n', 'x', '€', ' '][rnd(6) as usize]).collect();
        let n = text.chars().count() as i32;
        let mut changes = Vec::new();
        let mut p = 0i32;
        while p < n {
            p += rnd(40) as i32;
            if p > n {
                break;
            }
            let e = (p + rnd(4) as i32).min(n);
            changes.push((p, e, ["", "Z", "ÖÖ", "\n"][rnd(4) as usize].to_string()));
            p = e + 1;
        }
        let barriers: Vec<i32> = (0..rnd(5)).map(|_| rnd(n as u64 + 1) as i32).collect();
        let prot: Vec<(i32, i32)> = (0..rnd(4)).map(|_| {
            let s = rnd(n as u64 + 1) as i32;
            (s, (s + rnd(50) as i32).min(n))
        }).collect();
        let blocks = coalesce(&text, &changes, &barriers, &prot);
        assert_eq!(apply(&text, &blocks), apply(&text, &changes), "round {round}");
        assert!(blocks.len() <= changes.len());
        // inside a block: no mark and no tagged text between two of its changes
        for (bs, be, _) in &blocks {
            let inner: Vec<&(i32, i32, String)> = changes.iter().filter(|(s, e, _)| s >= bs && e <= be).collect();
            for w in inner.windows(2) {
                let (gap_s, gap_e) = (w[0].1, w[1].0);
                assert!(!barriers.iter().any(|p| *p >= gap_s && *p <= gap_e), "round {round}: mark in a block");
                assert!(!prot.iter().any(|(s, e)| *s < gap_e && *e > gap_s), "round {round}: tagged text in a block");
            }
        }
    }
}

/// Issue #35: written back as read (U+FFFD for invalid bytes), the lines that
/// read the same keep their bytes; changed lines are taken as given.
#[test]
fn i35_write_back_keeps_unchanged_lines() {
    use crate::rawbytes::write_back;
    use crate::textio::raw_byte_char;
    let old = format!("a {} b\nzwei\nc {} d\nvier\n", raw_byte_char(0xA0), raw_byte_char(0xFF));
    let apply = |edits: &[(i32, i32, String)]| {
        let chars: Vec<char> = old.chars().collect();
        let mut out = String::new();
        let mut at = 0usize;
        for (s, e, n) in edits {
            out.extend(&chars[at..*s as usize]);
            out.push_str(n);
            at = *e as usize;
        }
        out.extend(&chars[at..]);
        out
    };
    // nothing changed: nothing to do
    assert!(write_back(&old, "a \u{FFFD} b\nzwei\nc \u{FFFD} d\nvier\n").is_empty());
    // one line changed: the others keep their bytes
    let e = write_back(&old, "a \u{FFFD} b\nZWEI\nc \u{FFFD} d\nvier\n");
    assert_eq!(apply(&e), format!("a {} b\nZWEI\nc {} d\nvier\n", raw_byte_char(0xA0), raw_byte_char(0xFF)));
    // a line with a broken byte changed: it gets U+FFFD as sent
    let e = write_back(&old, "a \u{FFFD} B\nzwei\nc \u{FFFD} d\nvier\nfünf");
    assert_eq!(apply(&e), format!("a \u{FFFD} B\nzwei\nc {} d\nvier\nfünf", raw_byte_char(0xFF)));
}

/// Issue #38: "." and ".." in a base folder are resolved; a path without them
/// stays as it is; the colour scheme name is checked, not the style folder.
#[test]
fn i38_normalized_base_paths() {
    use crate::textio::{lexical, normalized_base};
    use std::path::Path;
    assert_eq!(lexical(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
    assert_eq!(normalized_base(Path::new("/a/b/c")), None);
    assert_eq!(normalized_base(Path::new("relative/../x")), None);
    // a folder that does not exist: lexically
    assert_eq!(normalized_base(Path::new("/nonexistent-kladde/x/../y")).as_deref(), Some(Path::new("/nonexistent-kladde/y")));
    // an existing one: through the file system
    let d = crate::testdir::root().join("a39/x");
    std::fs::create_dir_all(&d).unwrap();
    let dotted = d.join("..").join("x");
    assert_eq!(normalized_base(&dotted), std::fs::canonicalize(&d).ok());
    assert!(crate::stylecfg::scheme_file("../x").is_err() && crate::stylecfg::scheme_file("kladde-user-ok").is_ok());
}
