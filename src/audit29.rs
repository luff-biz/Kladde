// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H: unit tests across modules – the UDL editor's model (export in
//! Notepad++'s format and back, checks, renaming), the style configurator's
//! scheme XML (global colours, size). The modules' own tests: ctxmenu,
//! debuginfo, printing, jsontree, projects, hexview. GUI: checks29.rs.

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use crate::udl::{self, Delim, Style, Udl};

    fn tmp(n: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a29-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sample() -> Udl {
        let mut u = Udl { name: "Meine Sprache".into(), exts: vec!["mys".into(), "my2".into()], case_ignored: true, ..Default::default() };
        u.keywords[0] = vec!["if".into(), "else".into(), "end if".into()];
        u.keywords[7] = vec!["zz".into()];
        u.prefix[2] = true;
        u.line_comments = vec!["//".into(), "#".into()];
        u.line_comment_pos = 1;
        u.block_comments = vec![("/*".into(), "*/".into())];
        u.operators1 = vec!["+".into(), "-".into()];
        u.operators2 = vec!["and".into()];
        u.delimiters[0] = Delim { open: vec!["\"".into()], escape: vec!["\\".into()], close: vec!["\"".into()] };
        u.delimiters[3] = Delim { open: vec!["<<".into()], escape: vec![], close: vec![String::new()] };
        u.fold.open1 = vec!["{".into()];
        u.fold.close1 = vec!["}".into()];
        u.fold.open2 = vec!["begin".into()];
        u.fold.close2 = vec!["end".into()];
        u.fold.case_ignored = true;
        u.fold_comment_open = vec!["region".into()];
        u.fold_comment_close = vec!["endregion".into()];
        u.num_prefix = vec!["0x".into()];
        u.num_extras = vec!["A".into(), "B".into()];
        u.num_suffix = vec!["L".into()];
        u.num_range = vec![":".into()];
        u.styles.insert("keywords1".into(), Style { fg: Some("#0000ff".into()), bold: true, ..Default::default() });
        u.styles.insert("delimiters1".into(), Style { fg: Some("#808080".into()), bg: Some("#ffffcc".into()), italic: true, underline: true, ..Default::default() });
        u
    }

    // 1: the editor's definition goes out as Notepad++ XML and comes back the same
    #[test]
    fn udl_export_roundtrip() {
        let u = sample();
        let xml = udl::to_xml(&u);
        assert!(xml.contains("<UserLang name=\"Meine Sprache\" ext=\"mys my2\""), "{xml}");
        let back = udl::parse(&xml).unwrap().pop().unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back, u, "\n{xml}");
        // the generated GtkSourceView language is valid
        assert!(udl::validate(&u).is_ok());
    }

    // 1: invalid input is refused with a message, not written
    #[test]
    fn udl_checks_and_rename() {
        let mut u = sample();
        u.name = "  ".into();
        assert!(udl::validate(&u).is_err());
        let mut u = sample();
        u.keywords[1] = (0..120_000).map(|i| format!("w{i}")).collect();
        assert!(udl::validate(&u).unwrap_err().contains("Zu viele"));
        // store, rename (the id follows the name), the full definition comes back
        let d = tmp("udl");
        let id = udl::store_in(&d, &sample(), "test").unwrap();
        assert!(d.join(format!("{id}.udl.xml")).exists());
        let new = udl::rename_in(&d, &id, "Andere Sprache").unwrap();
        assert_ne!(new, id);
        assert!(!d.join(format!("{id}.lang")).exists() && d.join(format!("{new}.lang")).exists());
        let back = udl::load_full_in(&d, &new).unwrap();
        assert_eq!(back.name, "Andere Sprache");
        assert_eq!(back.keywords[0], sample().keywords[0]);
        // a name taken already
        let other = udl::store_in(&d, &Udl { name: "Dritte".into(), ..Default::default() }, "t").unwrap();
        assert!(udl::rename_in(&d, &other, "Andere Sprache").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    // 2: global colours and the size per style in the scheme
    #[test]
    fn scheme_with_global_colours_and_size() {
        let mut m = BTreeMap::new();
        m.insert("c:comment".to_string(), crate::stylecfg::Attr { fg: Some("#00aa00".into()), scale: Some(1.25), ..Default::default() });
        let ids = vec!["def:keyword".to_string(), "c:comment".to_string(), "selection".to_string(), "kladde:mark1".to_string()];
        let x = crate::stylecfg::scheme_xml_full("s-kladde-angepasst", "S", Some("s"), &m, &ids, Some("#111111"), None);
        assert!(x.contains("<style name=\"c:comment\" foreground=\"#00aa00\" scale=\"1.25\"/>"), "{x}");
        assert!(x.contains("<style name=\"def:keyword\" foreground=\"#111111\"/>"), "{x}");
        assert!(!x.contains("name=\"selection\"") && !x.contains("kladde:mark1"), "{x}");
        // (that GtkSourceView reads it is checked in checks29: it needs a display)
        let d = tmp("scheme");
        let _ = std::fs::remove_dir_all(&d);
    }
}
