// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 21 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND21; run inside tools/isolated.sh). Teil 0: the GUI
//! side of the audit of Paket C; Paket E: menu bar, help, translations,
//! accessibility (checks21e.rs).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r21: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r21");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn w(p: &Path, s: &str) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

fn rd(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| format!("<{e}>"))
}

fn open(ed: &Rc<Editor>, p: &Path, key: &'static str) {
    ed.open_file(gio::File::for_path(p), move |r| {
        if let Ok(d) = r {
            put(key, &d);
        }
    });
}

fn append(d: &crate::document::Document, s: &str) {
    let mut e = d.buffer.end_iter();
    d.buffer.insert(&mut e, s);
}

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok()))
        .unwrap_or(0)
        / 1024
}

fn tree(ed: &Editor) -> Option<gtk::TreeListModel> {
    ed.folder_view.model().and_downcast::<gtk::SingleSelection>().and_then(|s| s.model()).and_downcast::<gtk::TreeListModel>()
}

fn heading(ed: &Editor) -> String {
    ed.window.visible_dialog().and_downcast::<adw::AlertDialog>().and_then(|a| a.heading()).map(|h| h.to_string()).unwrap_or_default()
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

thread_local! {
    static SAVED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub fn round21_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 0a: a .editorconfig bomb next to a file
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let b = dir().join("bombe");
        let mut text = String::from("root = true\n");
        while text.len() < 90 * 1024 {
            text.push_str(&format!("[{}]\nindent_size = 2\n", "{1..1000}".repeat(8)));
        }
        w(&b.join(".editorconfig"), &text);
        w(&b.join("x.txt"), "x\n");
        let mut text = String::from("root = true\n");
        let mut i = 0;
        while text.len() < 60 * 1024 {
            text.push_str(&format!("[{}y{i}]\nindent_size = 2\n", "{1..1000}".repeat(5)));
            i += 1;
        }
        w(&dir().join("bombe2/.editorconfig"), &text);
        w(&dir().join("bombe2/y.txt"), "y\n");
        crate::checks18::note_rss(rss_mb());
        open(ed, &b.join("x.txt"), "bomb");
        open(ed, &dir().join("bombe2/y.txt"), "bomb2");
        W::Until(Box::new(|| try_get("bomb").is_some_and(|_d| crate::editorconfig_ui::warned().iter().any(|w| w.contains("bombe"))) && try_get("bomb2").is_some()), 5000)
    }));
    s.push_back(Box::new(|_| W::Ms(800)));
    s.push_back(Box::new(|ed| {
        let d = get("bomb");
        let up = rss_mb().saturating_sub(crate::checks18::noted_rss());
        let warned = crate::editorconfig_ui::warned();
        check("0a-bomb-ignored-with-message", d.editorconfig.borrow().is_none() && warned.iter().any(|w| w.contains(&*crate::tr!("„{}“: .editorconfig ignoriert – größer als 64 KB", "").replace("“", "").replace("”", "").replace("„", "").chars().skip(2).collect::<String>())), format!("{warned:?}"));
        check("0a-bomb-memory", up < 50, format!("+{up} MB"));
        crate::checks19::close_all(ed);
        W::Ms(100)
    }));

    // ---- 0b: .editorconfig when saving – only when switched on, after the questions,
    // Markdown untouched, small edits, rules of the target folder for "Speichern unter"
    s.push_back(Box::new(|ed| {
        let ec = dir().join("ec");
        w(&ec.join(".editorconfig"), "root = true\n[*]\ntrim_trailing_whitespace = true\ninsert_final_newline = true\n");
        w(&ec.join("hart.md"), "Zeile eins  \nZeile zwei\nletzte  ");
        let big: String = (0..3000).map(|i| format!("zeile {i}   \n")).collect();
        w(&ec.join("big.txt"), &big);
        w(&ec.join("fremd.txt"), "fremd  \n");
        w(&ec.join("same.txt"), "unberührt  \n");
        w(&dir().join("anderswo/.editorconfig"), "root = true\n[*]\ninsert_final_newline = true\n");
        let off = !crate::settings::Settings::default().editorconfig_on_save;
        check("0b-on-save-off-by-default", off, "");
        ed.settings.borrow_mut().editorconfig_on_save = true;
        for (f, k) in [("hart.md", "md"), ("big.txt", "big"), ("fremd.txt", "fremd"), ("same.txt", "same")] {
            open(ed, &ec.join(f), k);
        }
        W::Until(Box::new(|| ["md", "big", "fremd", "same"].iter().all(|k| try_get(k).is_some_and(|d| d.editorconfig.borrow().is_some()))), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let big = get("big");
        let it = big.buffer.iter_at_line(2000).unwrap();
        big.buffer.place_cursor(&it);
        ed.select_doc(&big);
        run(ed, "bookmark-toggle");
        append(&big, "neu  ");
        let md = get("md");
        append(&md, "\nnoch eine  ");
        // the status bar names the rules
        ed.update_status();
        let shown = ed.st_ec.is_visible() && ed.st_ec.tooltip_text().is_some_and(|t| t.contains("trim_trailing_whitespace = true"));
        check("0b-status-bar-shows-editorconfig", shown, format!("{:?}", ed.st_ec.tooltip_text()));
        for k in ["md", "big", "same"] {
            ed.save_doc(&get(k), move |ok| {
                eprintln!("kladde-r21: (saved {k}: {ok})");
                SAVED.with(|c| c.set(c.get() + 1));
            });
        }
        // a file changed outside: the question comes first – cancelled, nothing changes
        let f = get("fremd");
        append(&f, "x  ");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        w(&dir().join("ec/fremd.txt"), "von außen\n");
        std::env::set_var("KLADDE_TEST_CHOOSE", "cancel");
        ed.save_doc(&f, |_| {});
        W::Until(Box::new(|| SAVED.with(|c| c.get()) >= 3), 8000)
    }));
    s.push_back(Box::new(|_| W::Ms(800)));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let ec = dir().join("ec");
        let md = rd(&ec.join("hart.md"));
        check("0b-markdown-hard-breaks-kept", md.starts_with("Zeile eins  \n") && md.ends_with("noch eine  \n"), format!("{md:?}"));
        let big = get("big");
        let bt = rd(&ec.join("big.txt"));
        check("0b-trimmed-and-final-newline", bt.starts_with("zeile 0\nzeile 1\n") && bt.ends_with("neu\n"), format!("{:?}", &bt[bt.len().saturating_sub(20)..]));
        let line = big.cursor_iter().line();
        let marks = big.buffer.source_marks_at_line(2000, Some("bookmark")).len();
        check("0b-cursor-and-bookmark-kept", line == 2000 && marks == 1, format!("cursor {line}, marks {marks}"));
        check("0b-unchanged-file-not-touched", rd(&ec.join("same.txt")) == "unberührt  \n", rd(&ec.join("same.txt")));
        let f = get("fremd");
        check("0b-applied-only-after-the-questions", f.text().ends_with("x  ") && rd(&ec.join("fremd.txt")) == "von außen\n", format!("{:?}", f.text()));
        // "Speichern unter" into another folder: that folder's rules (final line break, no trimming)
        let d = crate::checks18::doc(ed, "a  \nb", crate::textio::Eol::Lf);
        d.buffer.set_modified(true);
        put("sa", &d);
        ed.save_doc_to(&d, gio::File::for_path(dir().join("anderswo/neu.txt")), None, |_| {});
        W::Ms(1200)
    }));
    s.push_back(Box::new(|ed| {
        let t = rd(&dir().join("anderswo/neu.txt"));
        check("0b-save-as-uses-target-rules", t == "a  \nb\n", format!("{t:?}"));
        ed.settings.borrow_mut().editorconfig_on_save = false;
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- 0d: renaming through a root that is a link; the tab follows and is watched
    s.push_back(Box::new(|ed| {
        let b = dir().join("link");
        w(&b.join("real/t.txt"), "T\n");
        let _ = std::os::unix::fs::symlink(b.join("real"), b.join("linkroot"));
        crate::workspace::add_root(ed, &b.join("linkroot"));
        open(ed, &b.join("real/t.txt"), "t");
        W::Until(Box::new(|| try_get("t").is_some()), 3000)
    }));
    s.push_back(Box::new(|ed| {
        let b = dir().join("link");
        let d = get("t");
        append(&d, "UNGESPEICHERT\n");
        let x = crate::workspace::rename(ed, &b.join("linkroot/t.txt"), "t2.txt");
        check("0d-tab-follows-rename-through-link-root", x.is_ok() && d.path().is_some_and(|p| p.ends_with("t2.txt")) && d.is_modified(), format!("{x:?} {:?}", d.path()));
        let y = crate::workspace::rename(ed, &b.join("linkroot/t2.txt"), "t2.txt");
        let _ = y;
        w(&b.join("real/anderes.txt"), "A\n");
        let z = crate::workspace::rename(ed, &b.join("linkroot/t2.txt"), "anderes.txt");
        check("0d-never-over-existing", z.is_err() && rd(&b.join("real/anderes.txt")) == "A\n", format!("{z:?}"));
        ed.save_doc(&d, |_| {});
        W::Ms(1200)
    }));
    s.push_back(Box::new(|_| {
        let b = dir().join("link");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        w(&b.join("real/t2.txt"), "VON AUSSEN\n");
        W::Ms(2500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("t");
        check("0d-watched-after-rename", d.notice.get() == crate::document::Notice::ChangedOnDisk || d.text() == "VON AUSSEN\n", format!("notice {:?}", d.notice.get()));
        close_dialogs(ed);
        crate::checks19::close_all(ed);
        for r in crate::workspace::roots() {
            crate::workspace::remove_root(ed, &r);
        }
        W::Ms(200)
    }));

    // ---- 0e: the sidebar after a burst of outside changes
    s.push_back(Box::new(|ed| {
        let f = dir().join("sturm");
        let _ = std::fs::create_dir_all(&f);
        crate::workspace::add_root(ed, &f);
        ed.split.set_show_sidebar(true);
        if let Some(row) = tree(ed).and_then(|t| t.row(0)) {
            row.set_expanded(true);
        }
        let f2 = f.clone();
        std::thread::spawn(move || {
            for i in 0..400 {
                let p = f2.join(format!("tmp-{i:03}.txt"));
                let _ = std::fs::write(&p, "x");
                if i % 2 == 0 {
                    let _ = std::fs::remove_file(&p);
                }
            }
        });
        W::Ms(4000)
    }));
    s.push_back(Box::new(|ed| {
        let rows = tree(ed).map(|t| t.n_items()).unwrap_or(0);
        let on_disk = std::fs::read_dir(dir().join("sturm")).map(|r| r.count()).unwrap_or(0) as u32;
        check("0e-sidebar-follows-a-burst", rows == on_disk + 1 && crate::workspace::burst_reloads() > 0, format!("{rows} rows, {on_disk} files (+1 root), reloads {}", crate::workspace::burst_reloads()));
        for r in crate::workspace::roots() {
            crate::workspace::remove_root(ed, &r);
        }
        // ---- 0f: imported schemes with similar names stay apart; a second import asks
        let xml = "<NotepadPlus><GlobalStyles><WidgetStyle name=\"Default Style\" styleID=\"32\" fgColor=\"000000\" bgColor=\"FFFFFF\" /></GlobalStyles></NotepadPlus>";
        let a = crate::stylecfg::import_xml(ed, xml, "Dark+");
        let b = crate::stylecfg::import_xml(ed, xml, "Dark-");
        check("0f-distinct-ids", a.is_ok() && b.is_ok() && a != b, format!("{a:?} {b:?}"));
        std::env::set_var("KLADDE_DEBUG_LOG_DIALOGS", "1");
        std::env::set_var("KLADDE_TEST_CHOOSE", "both");
        crate::stylecfg::import_asking(ed, xml.to_string(), "Dark+".into());
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let both = crate::stylecfg::user_dir().join(format!("{}.xml", crate::stylecfg::import_id("Dark+ (2)"))).exists();
        let first = crate::stylecfg::user_dir().join(format!("{}.xml", crate::stylecfg::import_id("Dark+"))).exists();
        check("0f-second-import-asks-and-keeps-both", both && first, format!("first {first}, copy {both}"));
        // ---- 0g: spaces at the ends are asked about; control characters refused
        let g = dir().join("namen");
        let _ = std::fs::create_dir_all(&g);
        crate::workspace::add_root(ed, &g);
        std::env::set_var("KLADDE_TEST_CHOOSE", "keep");
        let g2 = g.clone();
        crate::workspace::with_checked_name(ed, " leer.txt ", move |ed, n| {
            let _ = crate::workspace::new_file(ed, &g2, &n);
        });
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let g = dir().join("namen");
        check("0g-spaces-asked-and-kept", g.join(" leer.txt ").exists(), format!("{:?}", std::fs::read_dir(&g).map(|r| r.flatten().map(|e| e.file_name()).collect::<Vec<_>>())));
        let bad = crate::workspace::new_file(ed, &g, "zeile\nzwei.txt");
        check("0g-control-characters-refused", bad.is_err() && !g.join("zeile\nzwei.txt").exists(), format!("{bad:?}"));
        crate::checks19::close_all(ed);
        for r in crate::workspace::roots() {
            crate::workspace::remove_root(ed, &r);
        }
        // ---- 0h: "In den Papierkorb" with unsaved changes – they come back
        let p = dir().join("papierkorb.txt");
        w(&p, "V\n");
        open(ed, &p, "v");
        W::Until(Box::new(|| try_get("v").is_some()), 3000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("v");
        append(&d, "UNGESPEICHERT\n");
        std::env::set_var("KLADDE_TEST_CHOOSE", "trash");
        *ed.menu_page.borrow_mut() = ed.page_for(&d);
        run(ed, "tab-trash");
        W::Ms(900)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let gone = !dir().join("papierkorb.txt").exists();
        run(ed, "reopen-closed");
        let back = ed.docs_in_tab_order().iter().any(|d| d.text() == "V\nUNGESPEICHERT\n" && d.is_modified());
        check("0h-trash-keeps-unsaved-text-for-reopen", gone && back, format!("trashed {gone}, back {back}"));
        crate::checks19::close_all(ed);
        let _ = heading(ed);
        W::Ms(200)
    }));

    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            eprintln!("kladde-r21: part0 done");
            crate::checks21e::run_all(ed);
        }),
    );
}

#[allow(dead_code)]
fn unused(_: &Rc<crate::document::Document>) {
    let _ = close_quietly;
}
