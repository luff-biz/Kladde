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
