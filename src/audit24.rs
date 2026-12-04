// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket F: unit tests of the parts without a window (sorting, spaces → tabs,
//! settings, the command table). Links, backup, word characters and the
//! command line have their own tests in their modules; the window parts are
//! in checks24.rs (ROUND24) and tools/check-cli24.sh.

#[cfg(test)]
mod tests {
    use crate::lineops::{number_key, sort, sort_keyed, spaces_to_tabs_all, SortMode};

    fn v(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sorting_like_notepadpp() {
        let l = v(&["10", "9", "-3", "abc", "2"]);
        assert_eq!(sort(&l, SortMode::Integer), v(&["-3", "2", "9", "10", "abc"]));
        // descending: numbers descending, lines without one stay last
        assert_eq!(sort(&l, SortMode::IntegerDesc), v(&["10", "9", "2", "-3", "abc"]));
        let d = v(&["1,5", "1.000,25", "0,75"]);
        assert_eq!(sort(&d, SortMode::DecimalComma), v(&["0,75", "1,5", "1.000,25"]));
        let p = v(&["1.5", "1,000.25", "0.75"]);
        assert_eq!(sort(&p, SortMode::DecimalDot), v(&["0.75", "1.5", "1,000.25"]));
        assert_eq!(number_key("3,14 Pi", SortMode::DecimalComma), Some(3.14));
        assert_eq!(number_key("3.14", SortMode::Integer), Some(3.0));
        assert_eq!(number_key("x", SortMode::Integer), None);
        // locale: "ä" next to "a", not after "z" (code point order puts it last);
        // a test process has the C locale until it is set (GTK sets it in Kladde++)
        let w = v(&["zebra", "Äpfel", "apfel", "Birne"]);
        let lex = sort(&w, SortMode::Lex);
        assert_eq!(lex.last().map(String::as_str), Some("Äpfel"));
        let have = ["", "de_DE.UTF-8", "en_US.UTF-8", "en_GB.UTF-8"].iter().any(|l| {
            let c = std::ffi::CString::new(*l).unwrap();
            // SAFETY: setlocale with a valid C string; tests of this module don't read the locale in parallel
            let r = unsafe { libc::setlocale(libc::LC_COLLATE, c.as_ptr()) };
            !r.is_null() && {
                let name = unsafe { std::ffi::CStr::from_ptr(r) }.to_string_lossy().to_string();
                !name.starts_with('C') && name != "POSIX"
            }
        });
        if !have {
            eprintln!("no locale with collation rules here – the locale order is not checked");
            return;
        }
        let loc = sort(&w, SortMode::Locale);
        assert_eq!(loc.last().map(String::as_str), Some("zebra"), "{loc:?}");
        assert_eq!(sort(&w, SortMode::LocaleDesc).first().map(String::as_str), Some("zebra"));
    }

    #[test]
    fn sorting_by_a_column_key_moves_whole_lines() {
        let lines = v(&["x 30 a", "y 4 b", "z 200 c"]);
        let keys = v(&["30", "4", "200"]);
        assert_eq!(sort_keyed(&lines, &keys, SortMode::Integer), v(&["y 4 b", "x 30 a", "z 200 c"]));
        assert_eq!(sort_keyed(&lines, &keys, SortMode::Lex), v(&["z 200 c", "x 30 a", "y 4 b"]));
        // equal keys keep their order (stable)
        assert_eq!(sort_keyed(&v(&["b1", "a2", "b3"]), &v(&["k", "k", "a"]), SortMode::Lex), v(&["b3", "b1", "a2"]));
    }

    #[test]
    fn spaces_to_tabs_everywhere() {
        assert_eq!(spaces_to_tabs_all(&v(&["a       b", "        c", "ab  c", "x\t   y"]), 4), v(&["a\t\tb", "\t\tc", "ab\tc", "x\t   y"]));
    }

    #[test]
    fn settings_of_paket_f() {
        let s = crate::settings::Settings::default();
        assert_eq!((s.backup_mode, s.recent_max, s.caret_width, s.new_eol), (0, 10, 1, 0));
        assert!(s.clickable_links && s.smart_highlight && s.search_engine.starts_with("https://duckduckgo.com/"));
        let mut t = s.clone();
        t.recent_max = 99;
        t.caret_width = 0;
        t.backup_mode = 7;
        t.extra_edges = vec![0, 80, 5000];
        let fixed = t.clamp_ranges();
        assert_eq!((t.recent_max, t.caret_width, t.backup_mode, t.extra_edges.clone()), (30, 1, 2, vec![80]));
        assert!(fixed.contains(&"recent_max".to_string()) && fixed.contains(&"extra_edges".to_string()));
        let mut r = crate::settings::Settings { recent_max: 2, ..Default::default() };
        for i in 0..5 {
            r.add_recent(&format!("/f{i}"));
        }
        assert_eq!(r.recent, ["/f4", "/f3"]);
    }

    #[test]
    fn command_table_has_the_new_commands_once() {
        let names: Vec<&str> = crate::shortcuts::ACTIONS.iter().map(|(n, _, _)| *n).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "a command twice in ACTIONS");
        for n in ["save-copy-as", "open-all-recent", "rename-file", "trash-file", "open-selected-file", "open-containing-folder", "search-internet", "begin-end-select", "begin-end-select-column", "undo-last-multi", "indent", "unindent", "spaces-to-tabs-all", "tab-1", "tab-9", "macro-trim-save", "sort-lines-locale", "sort-lines-decimal-dot-desc"] {
            assert!(names.contains(&n), "{n} not in ACTIONS");
        }
    }
}
