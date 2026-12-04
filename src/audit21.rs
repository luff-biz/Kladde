// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 21, Teil 0 (control audit of Paket C): tests that failed before the
//! fixes (.tmp/before21-unit.txt). GUI parts: checks21.rs.

/// Test builds count the bytes each thread holds (the memory checks of a
/// test are not disturbed by the other tests running at the same time).
#[cfg(test)]
pub mod mem {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static HELD: Cell<isize> = const { Cell::new(0) };
        static PEAK: Cell<isize> = const { Cell::new(0) };
    }
    pub struct Counting;
    // SAFETY: forwards to the system allocator; only counts
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                let _ = HELD.try_with(|h| {
                    h.set(h.get() + l.size() as isize);
                    let _ = PEAK.try_with(|m| m.set(m.get().max(h.get())));
                });
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) };
            let _ = HELD.try_with(|h| h.set(h.get() - l.size() as isize));
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, n) };
            if !q.is_null() {
                let _ = HELD.try_with(|h| {
                    h.set(h.get() + n as isize - l.size() as isize);
                    let _ = PEAK.try_with(|m| m.set(m.get().max(h.get())));
                });
            }
            q
        }
    }
    #[global_allocator]
    static A: Counting = Counting;

    /// Starts a measurement: the peak becomes the current amount.
    pub fn start() -> isize {
        let h = HELD.with(|h| h.get());
        PEAK.with(|m| m.set(h));
        h
    }
    /// The highest amount (MB) this thread held above `start` since then.
    pub fn peak_mb(start: isize) -> isize {
        (PEAK.with(|m| m.get()) - start) / (1024 * 1024)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    fn tmp(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a21-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 0a: a 90 KB .editorconfig full of number ranges is ignored quickly
    #[test]
    fn p0a_editorconfig_bomb_is_ignored() {
        let d = tmp("ecbomb");
        let mut s = String::from("root = true\n");
        while s.len() < 90 * 1024 {
            s.push_str(&format!("[{}]\nindent_size = 2\n", "{1..1000}".repeat(8)));
        }
        std::fs::write(d.join(".editorconfig"), &s).unwrap();
        std::fs::write(d.join("x.txt"), "x\n").unwrap();
        let (m0, t) = (super::mem::start(), Instant::now());
        let p = crate::editorconfig::lookup(&d.join("x.txt"));
        let (dt, dm) = (t.elapsed().as_secs_f64(), super::mem::peak_mb(m0));
        assert!(dt < 1.0, "{dt:.2} s");
        assert!(dm < 50, "+{dm} MB");
        assert!(p.indent_size.is_none(), "the bomb was used");
        assert!(p.warnings.iter().any(|w| w.contains(".editorconfig ignoriert")), "{:?}", p.warnings);
    }

    // 0a: below the size limit: ranges are checked as numbers, never written out
    #[test]
    fn p0a_ranges_are_numbers_and_limits_hold() {
        let m = |p: &str, path: &str| crate::editorconfig::glob_regex(p).is_some_and(|r| r.is_match(path));
        assert!(m("v{1..100000}.txt", "v99999.txt") && !m("v{1..100000}.txt", "v100001.txt"));
        assert!(m("n{-3..3}", "n-2") && !m("n{-3..3}", "n4"));
        assert!(m("v{1..3}.txt", "v2.txt") && !m("v{1..3}.txt", "v4.txt"));
        assert!(crate::editorconfig::glob_regex(&"a".repeat(10_000)).is_none(), "very long pattern accepted");
        let d = tmp("ecsmall");
        let mut s = String::from("root = true\n");
        // distinct patterns (the same one is translated only once)
        let mut i = 0;
        while s.len() < 60 * 1024 {
            s.push_str(&format!("[{}x{i}]\nindent_size = 3\n", "{1..1000}".repeat(5)));
            i += 1;
        }
        std::fs::write(d.join(".editorconfig"), &s).unwrap();
        std::fs::write(d.join("x.txt"), "x\n").unwrap();
        let (m0, t) = (super::mem::start(), Instant::now());
        let _ = crate::editorconfig::lookup(&d.join("x.txt"));
        let (dt, dm) = (t.elapsed().as_secs_f64(), super::mem::peak_mb(m0));
        assert!(dt < 1.0 && dm < 50, "{dt:.2} s, +{dm} MB");
    }

    // 0b: off by default; minimal edits; Markdown keeps its hard line breaks
    #[test]
    fn p0b_on_save_off_by_default_and_minimal() {
        assert!(!crate::settings::Settings::default().editorconfig_on_save, "on by default");
        let e = crate::editorconfig_ui::save_edits("a  \nb\nc  ", true, true, "\n", false);
        assert_eq!(e, vec![(1, 3, String::new()), (7, 9, String::new()), (9, 9, "\n".to_string())]);
        assert!(crate::editorconfig_ui::save_edits("Zeile  \nweiter\n", true, false, "\n", true).is_empty(), "Markdown trimmed");
        // no mixed endings: the final line break is the document's
        let e = crate::editorconfig_ui::save_edits("a\r\nb", false, true, "\r\n", false);
        assert_eq!(e, vec![(4, 4, "\r\n".to_string())]);
    }

    // 0c: one invalid value does not reset everything
    #[test]
    fn p0c_one_bad_field_keeps_the_rest() {
        let d = tmp("settings21");
        std::fs::write(d.join("settings.json"), r#"{"tab_width": -1, "font": "Kladde++ Mono 13", "wrap": true, "date_format": "%d.%m."}"#).unwrap();
        let l = crate::settings::load_settings_from(&d);
        let def = crate::settings::Settings::default();
        assert_eq!(l.settings.font, "Kladde++ Mono 13", "valid fields were dropped");
        assert!(l.settings.wrap && l.settings.date_format == "%d.%m.");
        assert_eq!(l.settings.tab_width, def.tab_width);
        assert!(l.warning.as_deref().is_some_and(|w| w.contains("tab_width")), "{:?}", l.warning);
        assert!(std::fs::read_dir(&d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("settings.json.bad-")));
        crate::settings::allow_settings_writes_in(&d);
    }

    // 0d: renaming never overwrites; tabs are matched through links
    #[test]
    fn p0d_rename_no_replace_and_link_roots() {
        let d = tmp("rename21");
        std::fs::write(d.join("a.txt"), "A").unwrap();
        std::fs::write(d.join("b.txt"), "B").unwrap();
        let r = crate::workspace::rename_noreplace(&d.join("a.txt"), &d.join("b.txt"));
        assert!(r.is_err(), "overwrote");
        assert_eq!((std::fs::read_to_string(d.join("a.txt")).unwrap(), std::fs::read_to_string(d.join("b.txt")).unwrap()), ("A".into(), "B".into()));
        assert!(crate::workspace::rename_noreplace(&d.join("a.txt"), &d.join("c.txt")).is_ok() && d.join("c.txt").exists());
        std::fs::create_dir_all(d.join("real/sub")).unwrap();
        std::fs::write(d.join("real/t.txt"), "T").unwrap();
        std::fs::write(d.join("real/sub/x.txt"), "X").unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("linkroot")).unwrap();
        assert_eq!(crate::workspace::relative_to(&d.join("real/t.txt"), &d.join("linkroot/t.txt")), Some(PathBuf::new()));
        assert_eq!(crate::workspace::relative_to(&d.join("real/sub/x.txt"), &d.join("linkroot/sub")), Some(PathBuf::from("x.txt")));
        assert_eq!(crate::workspace::relative_to(&d.join("real/t.txt"), &d.join("linkroot/sub")), None);
        let _ = Path::new("");
    }

    // 0f: imported schemes get distinct ids
    #[test]
    fn p0f_import_ids_distinct() {
        assert_ne!(crate::stylecfg::import_id("Dark+"), crate::stylecfg::import_id("Dark-"));
        assert_ne!(crate::stylecfg::import_id("Ä"), crate::stylecfg::import_id("Ö"));
    }

    // 0g: control characters refused; spaces at the ends are asked about
    #[test]
    fn p0g_names() {
        use crate::workspace::{check_name, NameError};
        assert!(matches!(check_name("zeile\numbruch.txt"), Err(NameError::Invalid(_))));
        assert!(matches!(check_name("esc\u{1b}[31mrot.txt"), Err(NameError::Invalid(_))));
        assert!(matches!(check_name(" leer vorn.txt "), Err(NameError::Spaces(_))));
        assert!(matches!(check_name(".."), Err(NameError::Invalid(_))));
        assert_eq!(check_name("gut.txt").ok().as_deref(), Some("gut.txt"));
    }
}
