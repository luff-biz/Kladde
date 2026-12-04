// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests of round 36 (Korrekturrunde O, the GitHub issues). The GUI parts:
//! checks36.rs.
#![cfg(test)]

/// Issue #8: the comment codes 01 (continuation) and 02 (end of the line
/// comment) of a Notepad++ UDL file are read and written again.
#[test]
fn i8_udl_comment_codes_01_02_round_trip() {
    use crate::udl::*;
    let npp = "<NotepadPlus><UserLang name=\"N\"><KeywordLists><Keywords name=\"Comments\">00// 01\\ 02((EOL)) 03/* 04*/</Keywords></KeywordLists></UserLang></NotepadPlus>";
    let u = parse(npp).unwrap().remove(0);
    assert_eq!(u.line_comments, vec!["//".to_string()]);
    assert_eq!(u.line_comment_continue, vec!["\\".to_string()]);
    assert_eq!(u.line_comment_close, vec![String::new()]);
    let xml = to_xml(&u);
    assert!(xml.contains("00// 01\\ 02((EOL)) 03/* 04*/"), "{xml}");
    assert!(!xml.contains("kladdeExact"), "{xml}");
    let back = parse(&xml).unwrap().remove(0);
    assert_eq!((back.line_comment_continue.clone(), back.line_comment_close.clone()), (u.line_comment_continue.clone(), u.line_comment_close.clone()));
    // a close that is a sign: the generated language ends the comment there
    let mut c = u.clone();
    c.line_comment_close = vec!["%".into()];
    let lx = lang_xml(&c, "udl-n");
    assert!(lx.contains("line-comment-0") && lx.contains("%"), "{lx}");
    assert!(crate::xmlmini::parse(&lx).is_ok());
}

/// Issue #8 (written so that it also builds with the code before the fix): an
/// imported file with the codes 01 and 02 is exported with them.
#[test]
fn i8_export_keeps_codes_01_02() {
    let npp = "<NotepadPlus><UserLang name=\"N\"><KeywordLists><Keywords name=\"Comments\">00# 01\\ 02((EOL))</Keywords></KeywordLists></UserLang></NotepadPlus>";
    let u = crate::udl::parse(npp).unwrap().remove(0);
    let xml = crate::udl::to_xml(&u);
    assert!(xml.contains("00# 01\\ 02((EOL))"), "{xml}");
}

/// Issue #7: the longest line of a file's bytes (what the question at opening
/// is based on) – LF, CR and CRLF end a line.
#[test]
fn i7_longest_line() {
    use crate::fileio::longest_line;
    assert_eq!(longest_line(b""), 0);
    assert_eq!(longest_line(b"abc"), 3);
    assert_eq!(longest_line(b"a\nbbbb\r\ncc\rddddd"), 5);
    let big = "x".repeat(3 * 1024 * 1024) + "\nkurz\n";
    assert_eq!(longest_line(big.as_bytes()), 3 * 1024 * 1024);
    assert_eq!(crate::settings::Settings::default().long_line_warn_kb, 1024);
}
