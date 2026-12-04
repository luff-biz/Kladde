// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 33 (Korrekturrunde M). The GUI parts: checks33.rs.
#![cfg(test)]

/// 11: a UDL written by Kladde++ comes back the same without the private
/// "kladdeExact" attribute – values with blanks, quotes and "((" are coded the
/// way Notepad++ writes them.
#[test]
fn m11_udl_export_in_notepad_plus_plus_coding() {
    use crate::udl::*;
    let mut u = Udl { name: "T".into(), ..Default::default() };
    u.keywords[0] = vec!["if".into(), "\"q\"".into(), "two words".into(), "say \"hi there\"".into(), "((x))".into(), "00".into(), "03abc".into()];
    u.line_comments = vec!["//".into(), "rem here".into()];
    u.block_comments = vec![("/*".into(), "*/".into()), ("{ ".into(), " }".into())];
    u.delimiters[0] = Delim { open: vec!["\"".into()], escape: vec!["\\".into()], close: vec!["\"".into()] };
    u.delimiters[1] = Delim { open: vec!["<<".into()], escape: vec![], close: vec!["".into()] };
    u.delimiters[2] = Delim { open: vec!["begin text".into()], escape: vec![], close: vec!["end text".into()] };
    u.delimiters[7] = Delim { open: vec!["((".into()], escape: vec![], close: vec!["))".into()] };
    let xml = to_xml(&u);
    assert!(!xml.contains("kladdeExact"), "no private attribute needed:\n{xml}");
    let b = parse(&xml).unwrap().remove(0);
    assert_eq!(b.keywords[0], u.keywords[0]);
    assert_eq!((b.line_comments.clone(), b.block_comments.clone()), (u.line_comments.clone(), u.block_comments.clone()));
    for k in [0, 1, 2, 7] {
        assert_eq!(b.delimiters[k], u.delimiters[k], "delimiter {k}");
    }
    // the coding itself (as Notepad++ writes it)
    assert!(xml.contains(r#"00// 00&quot;rem here&quot;"#) || xml.contains(r#"00// 00"rem here""#), "{xml}");
    assert!(xml.contains("05((EOL))"), "{xml}");
    assert!(xml.contains("00&quot; 01\\ 02&quot;") || xml.contains("00\" 01\\ 02\""), "the string delimiter as Notepad++ writes it:\n{xml}");
    // Notepad++'s own files: repeated codes, groups, quoted words
    let npp = "<NotepadPlus><UserLang name=\"N\"><KeywordLists><Keywords name=\"Comments\">00# 00\"REM X\" 03/* 04*/</Keywords><Keywords name=\"Keywords1\">a \"b c\" d</Keywords><Keywords name=\"Delimiters\">00\" 01\\ 02((EOL \"))</Keywords></KeywordLists></UserLang></NotepadPlus>";
    let n = parse(npp).unwrap().remove(0);
    assert_eq!(n.line_comments, vec!["#".to_string(), "REM X".to_string()]);
    assert_eq!(n.keywords[0], vec!["a".to_string(), "b c".to_string(), "d".to_string()]);
    assert_eq!(n.delimiters[0].close, vec!["".to_string(), "\"".to_string()]);
}

/// (the N8 test without the new helper, for the code before round 33)
#[test]
fn n8_before_outside_home_and_bus_names() {
    let mut bad = Vec::new();
    for p in ["/srv/Kunde-Mueller/config", "/media/stick/Geheim"] {
        let t = crate::debuginfo::tilde(std::path::Path::new(p));
        if t.contains("Kunde") || t.contains("Geheim") {
            bad.push(t);
        }
    }
    let l = crate::debuginfo::sandbox_lines("[Session Bus Policy]\norg.mpris.MediaPlayer2.Kunde-Mueller=own\n").join("\n");
    if l.contains("Kunde") {
        bad.push(l);
    }
    assert!(bad.is_empty(), "{bad:?}");
}
