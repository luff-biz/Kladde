// SPDX-License-Identifier: GPL-3.0-or-later
//! "Alle ersetzen" in an open document with the engine of "In Dateien
//! ersetzen" (round 20): the same PCRE2 options, a CRLF is one line end
//! ("$", "\s+$", "^\r?\n" never split it), a line break in the search ("\n",
//! literal or as escape) finds every line break, and a line break in the
//! replacement becomes exactly one line ending of the document. $1 and \1.
//! Used by the search bar (whole document and "In Auswahl") and by MCP; one
//! undo step.

use gtk::prelude::*;
use std::sync::atomic::AtomicBool;

use crate::document::Document;
use crate::macro_rec::Origin;
use crate::searchcore::{self, Mode, Query};
use crate::textio::Eol;

/// More matches are refused (the document stays unchanged).
pub const MAX: usize = 2_000_000;

/// The replacement text as it goes into a document with line ending `eol`:
/// literal line breaks (and, in regex mode, "\n" or "\r\n" escapes) become one
/// `eol` each; "Erweitert" escapes (\t, \x41 …) are resolved.
pub fn doc_replacement(r: &str, mode: Mode, eol: Eol) -> String {
    searchcore::replacement_text(r, mode, eol)
}

/// Issue #33: the replacement of the match that covers exactly the character
/// offsets `sel` – with the engine of "Alle ersetzen" ($1, $&, ${name}, \1 in
/// regex mode); None when `sel` is not a match. Used by the single "Ersetzen"
/// (search bar, macros).
pub fn replacement_for_match(text: &str, q: &Query, replacement: &str, eol: Eol, sel: (i32, i32)) -> Result<Option<String>, String> {
    if q.text.contains('\0') || replacement.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let rep = doc_replacement(replacement, q.mode, eol);
    if rep.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden.").into());
    }
    let byte = |c: i32| text.char_indices().nth(c.max(0) as usize).map(|x| x.0).unwrap_or(text.len());
    let (bs, be) = (byte(sel.0), byte(sel.1));
    let (found, _, _) = searchcore::replacements_from(&m, text, &rep, q.mode == Mode::Regex, bs, 1, &AtomicBool::new(false))?;
    Ok(found.into_iter().next().filter(|(s, e, _)| *s == bs && *e == be).map(|(_, _, new)| new))
}

/// The replacements of `q` in `text` as character offsets (start, end, new);
/// `range`: only matches inside these character offsets.
pub fn plan(text: &str, q: &Query, replacement: &str, eol: Eol, range: Option<(i32, i32)>) -> Result<Vec<(i32, i32, String)>, String> {
    if q.text.contains('\0') || replacement.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let rep = doc_replacement(replacement, q.mode, eol);
    if rep.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden.").into());
    }
    let (found, more, _) = searchcore::replacements_cancellable(&m, text, &rep, q.mode == Mode::Regex, MAX, &AtomicBool::new(false))?;
    if more {
        return Err(crate::tr!("Mehr als {MAX} Treffer – bitte die Suche eingrenzen. Nichts wurde geändert."));
    }
    let mut out = Vec::with_capacity(found.len());
    let (mut chars, mut at) = (0usize, 0usize);
    for (s, e, new) in found {
        chars += text[at..s].chars().count();
        let cs = chars;
        chars += text[s..e].chars().count();
        at = e;
        if range.is_none_or(|(a, b)| cs as i32 >= a && chars as i32 <= b) {
            out.push((cs as i32, chars as i32, new));
        }
    }
    Ok(out)
}

/// The next match of `q` after (or before) character offset `from`, as
/// character offsets; `wrap`: from the other end when there is none.
/// Also inside folded/hidden text (the search bar uses it then).
/// Paket F ("In Auswahl"): every match inside `range` (char offsets).
pub fn matches_in(text: &str, q: &Query, range: (i32, i32)) -> Result<Vec<(i32, i32)>, String> {
    Ok(plan(text, q, "", crate::textio::Eol::Lf, Some(range))?.into_iter().map(|(s, e, _)| (s, e)).collect())
}

/// Paket F: the next match inside `range` from `from` (wrapping inside the range).
pub fn next_match_in(text: &str, q: &Query, from: i32, forward: bool, range: (i32, i32)) -> Result<Option<(i32, i32)>, String> {
    let all = matches_in(text, q, range)?;
    let found = if forward {
        all.iter().find(|(s, e)| *s > from || (*s == from && e > s)).or(all.first())
    } else {
        all.iter().rev().find(|(s, e)| *e < from || (*e == from && e > s)).or(all.last())
    };
    Ok(found.copied())
}

pub fn next_match(text: &str, q: &Query, from: i32, forward: bool, wrap: bool) -> Result<Option<(i32, i32)>, String> {
    let all = plan(text, q, "", crate::textio::Eol::Lf, None)?;
    let found = if forward {
        all.iter().find(|(s, e, _)| *s > from || (*s == from && e > s)).or(if wrap { all.first() } else { None })
    } else {
        all.iter().rev().find(|(s, e, _)| *e < from || (*e == from && e > s) || (*s < from && s == e)).or(if wrap { all.last() } else { None })
    };
    Ok(found.map(|(s, e, _)| (*s, *e)))
}

/// Replaces every match of `q` in `d` (inside `range` if given) as one undo
/// step. Ok(number of replacements).
pub fn replace_all(d: &Document, q: &Query, replacement: &str, range: Option<(i32, i32)>, origin: Origin) -> Result<usize, String> {
    let changes = plan(&d.text(), q, replacement, d.eol.get(), range)?;
    if changes.is_empty() {
        return Ok(0);
    }
    let n = changes.len();
    // a change inside hidden lines shows them (round 20)
    crate::hidelines::reveal_changed(d, &changes);
    d.edit(origin, |buf| {
        for (s, e, new) in changes.iter().rev() {
            let mut a = buf.iter_at_offset(*s);
            let mut b = buf.iter_at_offset(*e);
            if s != e {
                buf.delete(&mut a, &mut b);
            }
            if !new.is_empty() {
                buf.insert(&mut a, new);
            }
        }
    })
    .map_err(|b| b.de().to_string())?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, eol: Eol, q: &str, mode: Mode, rep: &str) -> String {
        let q = Query { text: q.into(), mode, case_sensitive: true, whole_word: false, dot_all: false };
        let mut t = text.to_string();
        let changes = plan(text, &q, rep, eol, None).unwrap();
        // apply from the end (character offsets)
        for (s, e, new) in changes.iter().rev() {
            let bs = t.char_indices().nth(*s as usize).map(|x| x.0).unwrap_or(t.len());
            let be = t.char_indices().nth(*e as usize).map(|x| x.0).unwrap_or(t.len());
            t.replace_range(bs..be, new);
        }
        t
    }

    // 0h: literal/regex × LF/CRLF × line break in search/replacement
    #[test]
    fn mcp_matrix() {
        use Mode::{Normal as N, Regex as R};
        let cases: &[(&str, &str, Eol, &str, Mode, &str, &str)] = &[
            ("lf_rx_b_nl", "a\nb\n", Eol::Lf, "b", R, r"x\ny", "a\nx\ny\n"),
            ("crlf_rx_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", R, r"x\ny", "a\r\nx\r\ny\r\n"),
            ("crlf_rx_nl_nl", "a\r\nb\r\n", Eol::CrLf, r"\n", R, r"\n", "a\r\nb\r\n"),
            ("crlf_rx_crnl_nl", "a\r\nb\r\n", Eol::CrLf, r"\r\n", R, r"\n", "a\r\nb\r\n"),
            ("crlf_rx_crnl_crnl", "a\r\nb\r\n", Eol::CrLf, r"\r\n", R, r"\r\n", "a\r\nb\r\n"),
            ("crlf_lit_crlf_nl", "a\r\nb\r\n", Eol::CrLf, "\r\n", N, "\n", "a\r\nb\r\n"),
            ("crlf_lit_nl_x", "a\r\nb\r\n", Eol::CrLf, "\n", N, "X", "aXbX"),
            ("crlf_lit_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", N, "x\ny", "a\r\nx\r\ny\r\n"),
            ("lf_lit_nl_x", "a\nb\n", Eol::Lf, "\n", N, "X", "aXbX"),
            ("lf_rx_nl_x", "a\nb\n", Eol::Lf, r"\n", R, "X", "aXbX"),
            ("crlf_rx_nl_x", "a\r\nb\r\n", Eol::CrLf, r"\n", R, "X", "aXbX"),
            ("crlf_rx_dollar_nl", "a\r\nb\r\n", Eol::CrLf, "b$", R, r"b\n", "a\r\nb\r\n\r\n"),
            ("crlf_rx_dollar", "ab\r\ncd\r\n", Eol::CrLf, ".$", R, "X", "aX\r\ncX\r\n"),
            ("crlf_rx_emptyline", "a\r\n\r\nb\r\n", Eol::CrLf, r"^\r?\n", R, "", "a\r\nb\r\n"),
            ("cr_rx_b_nl", "a\rb\rc", Eol::Cr, "b", R, r"x\ny", "a\rx\ry\rc"),
            ("cr_rx_dollar", "a\rb\rc", Eol::Cr, "$", R, "!", "a!\rb!\rc!"),
            ("lf_rx_dollar_ref", "k=v\n", Eol::Lf, r"(\w)=(\w)", R, "$2=$1", "v=k\n"),
            ("crlf_rx_backslash_ref", "k=v\r\n", Eol::CrLf, r"(\w)=(\w)", R, r"\2\n\1", "v\r\nk\r\n"),
            ("crlf_rx_literal_backslash_n", "a\r\n", Eol::CrLf, "a", R, r"\\n", "\\n\r\n"),
        ];
        let mut bad = Vec::new();
        for (name, text, eol, q, mode, rep, want) in cases {
            let got = run(text, *eol, q, *mode, rep);
            if got != *want {
                bad.push(format!("{name}: {got:?}, want {want:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn range_and_limits() {
        let q = Query { text: "a".into(), mode: Mode::Normal, case_sensitive: true, ..Default::default() };
        // only inside characters 2..5
        let c = plan("aaaaaaa", &q, "b", Eol::Lf, Some((2, 5))).unwrap();
        assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), vec![2, 3, 4]);
        // multi-byte characters: character offsets
        let c = plan("äöa", &q, "b", Eol::Lf, None).unwrap();
        assert_eq!(c[0].0, 2);
        assert!(plan("x", &Query { text: "a\0".into(), ..q.clone() }, "", Eol::Lf, None).is_err());
    }
}
