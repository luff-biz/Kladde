// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 31 (Korrekturrunde L, audit of Paket H): unit tests.
//! cargo test --bin kladde-gtk audit31 -- --test-threads=1
#![cfg(test)]

use std::path::PathBuf;
use std::time::Instant;

/// 4: the debug info names no folders of the person – only fixed tokens of
/// the Flatpak permissions (the audit's example).
#[test]
fn l4_debuginfo_sandbox_hides_folders() {
    let info = "[Application]\nname=app.kladde.Kladde\nruntime=runtime/org.gnome.Platform/x86_64/50\n\n[Context]\nshared=network;ipc;\nfilesystems=home;xdg-documents/Kunde-Mueller:ro;home/Projekte/Geheim;!~/Privat;xdg-run/gnupg;/media/stick;xdg-download:rw;\npersistent=.geheim-ordner;\nsockets=wayland;fallback-x11;\n\n[Instance]\ninstance-path=/home/beispiel/.var/app/x\napp-path=/var/lib/flatpak/app/x\nflatpak-version=1.16\n\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n\n[Environment]\nSECRET_TOKEN=abc\n";
    let l = crate::debuginfo::sandbox_lines(info).join("\n");
    for secret in ["Kunde", "Mueller", "Projekte", "Geheim", "Privat", "gnupg", "geheim-ordner", "media", "stick", "beispiel", "SECRET", "abc"] {
        assert!(!l.contains(secret), "{secret} in:\n{l}");
    }
    // the fixed tokens stay readable
    for token in ["home", "xdg-documents/<Ordner>:ro", "xdg-download:rw", "network;ipc", "wayland;fallback-x11", "org.gnome.Platform/x86_64/50", "org.freedesktop.Flatpak: talk"] {
        assert!(l.contains(token), "{token} missing in:\n{l}");
    }
    // a path outside the home folder: no user name
    // (issue #18: a neutral example user, never a real name; the real user name is checked too)
    for user in ["beispiel", &gtk::glib::user_name().to_string_lossy().to_string()] {
        let p = PathBuf::from(format!("/tmp/app-1000/-home-{user}/x/config/kladde")); // N4-ok: only a name, nothing is written
        assert!(!crate::debuginfo::tilde(&p).contains(user), "{}", crate::debuginfo::tilde(&p));
    }
}

/// 5: the id of a customised scheme can't leave the style folder.
#[test]
fn l5_custom_id_is_clean() {
    for base in ["../../x", "a/b", "..", "x\0y", "/etc/passwd", "ok-scheme_2"] {
        let id = crate::stylecfg::custom_id(base);
        assert!(!id.contains('/') && !id.contains('\0') && !id.starts_with('.'), "{base} -> {id}");
    }
    // the ids of the schemes customised so far stay as they were (no move needed)
    assert_eq!(crate::stylecfg::custom_id("solarized-light"), "solarized-light-kladde-angepasst");
    assert_eq!(crate::stylecfg::custom_id("kladde-classic_dark"), "kladde-classic_dark-kladde-angepasst");
}

/// 6: fold words: a limit, and no work of characters × words.
#[test]
fn l6_fold_words_limit_and_speed() {
    use crate::udl::*;
    let mut u = Udl { name: "Falten".into(), ..Default::default() };
    u.fold.open1 = (0..1001).map(|i| format!("auf{i}")).collect();
    assert!(validate(&u).is_err(), "1001 fold words accepted");
    u.fold.open1.truncate(500);
    u.fold.close1 = (0..500).map(|i| format!("zu{i}")).collect();
    assert!(validate(&u).is_ok());
    // 4000 words (an old definition), 500 KB of text without them
    let f = FoldWords { open1: (0..2000).map(|i| format!("o{i}")).collect(), close1: (0..2000).map(|i| format!("c{i}")).collect(), open2: vec![], close2: vec![], case_ignored: true };
    let text = "x".repeat(500_000);
    let t = Instant::now();
    let r = word_regions(&text, &[], &f);
    let ms = t.elapsed().as_millis();
    assert!(r.is_empty() && ms < 500, "500 KB, 4000 words: {ms} ms");
    // the same answers as before for real text
    let f = FoldWords { open1: vec!["{".into(), "begin".into()], close1: vec!["}".into(), "end".into()], open2: vec!["if".into()], close2: vec!["fi".into()], case_ignored: false };
    let text = "begin\n x {\n  y\n }\nend\nif a\nb\nfi\nifx\nq\nfi\n";
    assert_eq!(word_regions(text, &[], &f), vec![(0, 4), (1, 3), (5, 7)]);
}

/// 10: a language survives export and import unchanged (the audit's sample).
#[test]
fn l10_udl_round_trip() {
    use crate::udl::*;
    let mut u = Udl { name: "Böse <&\"'> Sprache".into(), exts: vec!["x<y".into(), "a&b".into(), "q\"".into()], ..Default::default() };
    u.keywords[0] = vec!["if".into(), "<tag>".into(), "a&b".into(), "\"q\"".into(), "two words".into(), "say \"hi there\"".into(), "]]>".into(), "EOL".into(), "((x))".into(), "00".into(), "03abc".into()];
    u.keywords[1] = vec!["kw2".into()];
    u.line_comments = vec!["//".into(), "rem here".into(), "EOL".into()];
    u.block_comments = vec![("/*".into(), "*/".into()), ("{ ".into(), " }".into())];
    u.operators1 = vec!["<".into(), ">".into(), "&".into(), "\"".into()];
    u.delimiters[0] = Delim { open: vec!["\"".into()], escape: vec!["\\".into()], close: vec!["\"".into()] };
    u.delimiters[1] = Delim { open: vec!["<<".into()], escape: vec![], close: vec!["".into()] };
    u.delimiters[2] = Delim { open: vec!["begin text".into()], escape: vec![], close: vec!["end text".into()] };
    u.delimiters[7] = Delim { open: vec!["((".into()], escape: vec![], close: vec!["))".into()] };
    u.num_prefix = vec!["0x".into()];
    u.case_ignored = true;
    u.prefix[2] = true;
    let once = parse(&to_xml(&u)).unwrap().remove(0);
    let twice = parse(&to_xml(&once)).unwrap().remove(0);
    let diff = |a: &Udl, b: &Udl| {
        let mut d = Vec::new();
        if a.name != b.name { d.push(format!("name {:?}", b.name)); }
        if a.exts != b.exts { d.push(format!("exts {:?}", b.exts)); }
        if a.keywords != b.keywords { d.push(format!("keywords {:?}", b.keywords[0])); }
        if a.line_comments != b.line_comments { d.push(format!("line {:?}", b.line_comments)); }
        if a.block_comments != b.block_comments { d.push(format!("block {:?}", b.block_comments)); }
        if a.operators1 != b.operators1 { d.push(format!("ops {:?}", b.operators1)); }
        if a.delimiters != b.delimiters { d.push(format!("delims {:?}", b.delimiters)); }
        if a.num_prefix != b.num_prefix || a.case_ignored != b.case_ignored || a.prefix != b.prefix { d.push("settings".into()); }
        d
    };
    let d1 = diff(&u, &once);
    assert!(d1.is_empty(), "import of the export differs: {d1:#?}");
    let d2 = diff(&once, &twice);
    assert!(d2.is_empty(), "second round differs: {d2:#?}");
    // still Notepad++'s format: plain lists stay plain
    let x = to_xml(&Udl { name: "Einfach".into(), keywords: [vec!["if".into(), "else".into()], vec![], vec![], vec![], vec![], vec![], vec![], vec![]], ..Default::default() });
    assert!(x.contains(">if else</Keywords>"), "{x}");
}

/// 12: a file name that is no UTF-8 is kept when the workspace is saved.
#[test]
fn l12_workspace_non_utf8_name() {
    use crate::projects::*;
    use std::os::unix::ffi::OsStrExt;
    let b = std::path::Path::new("/home/x/ws");
    let raw = PathBuf::from(std::ffi::OsStr::from_bytes(b"/home/x/ws/caf\xe9.txt"));
    let raw2 = PathBuf::from(std::ffi::OsStr::from_bytes(b"/other/\xff\xfe dir/x.txt"));
    let ws = vec![PNode::Project { name: "p".into(), children: vec![PNode::File { path: raw.clone() }, PNode::File { path: raw2.clone() }, PNode::File { path: PathBuf::from("/home/x/ws/ä b.txt") }] }];
    let xml = to_xml(&ws, b);
    let back = parse(&xml, b).unwrap();
    assert_eq!(back, ws, "{xml}");
}

/// 3: the character of a byte – UTF-16 with a byte order mark, characters
/// outside the BMP (two units, one character).
#[test]
fn l3_char_of_byte_utf16_bom() {
    use crate::document::Enc;
    let le: Vec<u8> = [&[0xFF, 0xFE][..], &[b'a', 0, b'b', 0, b'c', 0]].concat();
    assert_eq!(crate::hexview::char_of_byte(&le, 4, Enc::Utf16Le), 1, "byte 4 is 'b' (after the BOM)");
    assert_eq!(crate::hexview::char_of_byte(&le, 2, Enc::Utf16Le), 0);
    let mut s: Vec<u8> = Vec::new();
    for u in "a😀b".encode_utf16() {
        s.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(crate::hexview::char_of_byte(&s, 6, Enc::Utf16Le), 2, "'b' is the third character");
    assert_eq!(crate::hexview::char_of_byte("aä€b".as_bytes(), 6, Enc::Utf8), 3);
}
