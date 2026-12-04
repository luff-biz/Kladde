// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 19 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND19; run inside tools/isolated.sh). Part 0 (0a, 0e)
//! failed before the fixes (.tmp/before19-gui.txt); Paket C: checks19c.rs.
//! The open limits are made small with KLADDE_TEST_OPEN_BUDGET /
//! KLADDE_TEST_ASK_BYTES (debug builds only), so no big memory is needed.

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::checks18::{close_quietly, go, put, get, Step as S, W};

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r19: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}
use crate::editor::Editor;

/// The work folder of the checks – inside the data folder (round 21: on the
/// same file system as the trash, never a tmpfs of its own).
pub fn dir() -> std::path::PathBuf {
    let d = gtk::glib::user_data_dir().join("kladde-checks").join("r19");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn heading(ed: &Editor) -> String {
    ed.window.visible_dialog().and_downcast::<adw::AlertDialog>().and_then(|a| a.heading()).map(|h| h.to_string()).unwrap_or_default()
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

pub fn close_all(ed: &Rc<Editor>) {
    close_dialogs(ed);
    for d in ed.docs_in_tab_order() {
        close_quietly(ed, &d);
    }
}

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok()))
        .unwrap_or(0)
        / 1024
}

pub fn round19_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();
    // ---- 0a: a total budget over all open and loading documents
    s.push_back(Box::new(|ed| {
        close_all(ed);
        std::env::set_var("KLADDE_TEST_OPEN_BUDGET", (3 * 1024 * 1024).to_string());
        let line = "Zeile mit Text für das Budget\n".repeat(40_000); // 1.2 MB
        for i in 0..3 {
            let _ = std::fs::write(dir().join(format!("b{i}.txt")), &line);
        }
        ed.open_given(vec![gio::File::for_path(dir().join("b0.txt")), gio::File::for_path(dir().join("b1.txt"))], false);
        W::Ms(900)
    }));
    s.push_back(Box::new(|ed| {
        ed.open_given(vec![gio::File::for_path(dir().join("b2.txt"))], false);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let h = heading(ed);
        // (the third tab waits for the answer: it is there, but nothing was read into it)
        let loaded = ed.docs_in_tab_order().iter().filter(|d| d.title().starts_with('b') && d.buffer.char_count() > 0).count();
        check("0a-total-budget-asks", h.contains("Noch eine Datei") && loaded == 2, format!("dialog {h:?}, {loaded} loaded"));
        close_all(ed);
        std::env::remove_var("KLADDE_TEST_OPEN_BUDGET");
        // the same file under another name (hard link): only the open tab
        let a = dir().join("a.txt");
        let _ = std::fs::write(&a, "einmal\n");
        let _ = std::fs::remove_file(dir().join("b.txt"));
        let _ = std::fs::hard_link(&a, dir().join("b.txt"));
        ed.open_given(vec![gio::File::for_path(&a)], false);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        ed.open_given(vec![gio::File::for_path(dir().join("b.txt"))], false);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let docs: Vec<String> = ed.docs_in_tab_order().iter().filter(|d| d.text() == "einmal\n").map(|d| d.title()).collect();
        check("0a-hard-link-one-tab", docs.len() == 1 && ed.current().is_some_and(|c| c.title() == "a.txt"), format!("{docs:?}"));
        close_all(ed);
        // many files at once (D-Bus Open of 25 files): a question first
        let files: Vec<gio::File> = (0..25)
            .map(|i| {
                let p = dir().join(format!("v{i:02}.txt"));
                let _ = std::fs::write(&p, "v\n");
                gio::File::for_path(p)
            })
            .collect();
        ed.open_given(files, false);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let h = heading(ed);
        let open = ed.docs_in_tab_order().iter().filter(|d| d.title().starts_with('v')).count();
        check("0a-many-files-ask", h.contains("25 Dateien") && open == 0, format!("dialog {h:?}, {open} open"));
        close_all(ed);
        // ---- 0e: "Trotzdem öffnen" with the limits of opening (U+FFFD needs 3 bytes per byte)
        std::env::set_var("KLADDE_TEST_ASK_BYTES", (4 * 1024 * 1024).to_string());
        let p = dir().join("binär.dat");
        let f = std::fs::File::create(&p).unwrap();
        f.set_len(2 * 1024 * 1024).unwrap();
        ed.open_lenient(gio::File::for_path(&p));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let h = heading(ed);
        let open = ed.docs_in_tab_order().iter().any(|d| d.title() == "binär.dat");
        check("0e-lenient-asks-like-opening", h.contains("Große Datei") && !open, format!("dialog {h:?}, open {open}"));
        close_all(ed);
        std::env::remove_var("KLADDE_TEST_ASK_BYTES");
        // ---- 0a: memory of one document (measured, reported)
        let p = dir().join("gross.txt");
        let line = "0123456789 abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ\n";
        let _ = std::fs::write(&p, line.repeat(60 * 1024 * 1024 / line.len()));
        crate::checks18::note_rss(rss_mb());
        let ed2 = ed.clone();
        ed.open_file(gio::File::for_path(&p), move |r| {
            if let Ok(d) = r {
                put("gross", &d);
                let _ = &ed2;
            }
        });
        W::Ms(6000)
    }));
    s.push_back(Box::new(|ed| {
        let before = crate::checks18::noted_rss();
        let now = rss_mb();
        let d = get("gross");
        eprintln!("kladde-r19: measure 0a-memory-60MB-document rss before {before} MB, with the document {now} MB (+{} MB)", now.saturating_sub(before));
        check("0a-memory-per-document", now.saturating_sub(before) < 420, format!("+{} MB for 60 MB of text", now.saturating_sub(before)));
        close_quietly(ed, &d);
        let _ = std::fs::remove_file(dir().join("gross.txt"));
        W::Ms(300)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            eprintln!("kladde-r19: part0 done");
            crate::checks19c::run_all(ed);
        }),
    );
}
