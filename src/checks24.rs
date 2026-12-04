// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of Paket F in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND24; run inside tools/isolated.sh with
//! KLADDE_TEST_NO_LAUNCH – nothing is handed to the desktop): links and "Bei
//! Auswahl" (1), "In Auswahl" (2), backup on save (3), sorting (4), the new
//! preferences (5), the new file commands (6) and edit commands (7), and that
//! every new command is in ACTIONS, the main menu and the menu bar.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r24: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r24");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn w(p: &Path, s: &str) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

thread_local! {
    static DONE: Cell<u32> = const { Cell::new(0) };
}

fn open(ed: &Rc<Editor>, p: &Path, key: &'static str) {
    ed.open_file(gio::File::for_path(p), move |r| {
        if let Ok(d) = r {
            put(key, &d);
        }
    });
}

fn has_tag(d: &crate::document::Document, name: &str, from: i32, to: i32) -> bool {
    let Some(t) = d.buffer.tag_table().lookup(name) else { return false };
    (from..to).all(|o| d.buffer.iter_at_offset(o).has_tag(&t))
}

fn tagged(d: &crate::document::Document, name: &str) -> Vec<(i32, i32)> {
    let Some(t) = d.buffer.tag_table().lookup(name) else { return Vec::new() };
    let mut out = Vec::new();
    let mut it = d.buffer.start_iter();
    loop {
        if it.starts_tag(Some(&t)) {
            let mut e = it;
            e.forward_to_tag_toggle(Some(&t));
            out.push((it.offset(), e.offset()));
            it = e;
            continue;
        }
        if !it.forward_to_tag_toggle(Some(&t)) {
            break;
        }
    }
    out
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.permissions().mode() & 0o777).unwrap_or(0)
}

pub fn round24_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 0: every new command in ACTIONS, main menu and menu bar
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let new = [
            "save-copy-as", "open-all-recent", "rename-file", "trash-file", "open-selected-file", "open-containing-folder", "search-internet", "begin-end-select",
            "begin-end-select-column", "undo-last-multi", "indent", "unindent", "sort-lines-locale", "sort-lines-locale-desc", "sort-lines-integer", "sort-lines-integer-desc",
            "sort-lines-decimal-comma", "sort-lines-decimal-comma-desc", "sort-lines-decimal-dot", "sort-lines-decimal-dot-desc", "spaces-to-tabs-all", "tab-1", "tab-5", "tab-9",
            "macro-trim-save", "fold-level-3", "unfold-level-8",
        ];
        let mut main = Vec::new();
        if let Some(m) = ed.main_menu_button.menu_model() {
            crate::menubar::actions(&m, &mut main);
        }
        let mut bar = Vec::new();
        crate::menubar::actions(crate::menubar::model().upcast_ref(), &mut bar);
        let missing: Vec<&str> = new
            .iter()
            .filter(|a| {
                let w = format!("win.{a}");
                !(crate::shortcuts::ACTIONS.iter().any(|(n, _, _)| n == *a) || a.starts_with("fold-level") || a.starts_with("unfold-level"))
                    || !main.iter().any(|m| *m == w)
                    || !bar.iter().any(|m| *m == w)
                    || ed.actions.lookup_action(a).is_none()
            })
            .copied()
            .collect();
        check("0-new-commands-in-actions-menus-and-bar", missing.is_empty(), format!("{missing:?}"));
        // the context menu of the text has "Bei Auswahl"
        let mut ctx = Vec::new();
        crate::menubar::actions(crate::markui::context_menu().upcast_ref(), &mut ctx);
        check("0-context-menu-on-selection", ["win.open-selected-file", "win.open-containing-folder", "win.search-internet"].iter().all(|a| ctx.iter().any(|c| c == a)), format!("{ctx:?}"));
        W::Ms(100)
    }));

    // ---- 1: links and "Bei Auswahl"
    s.push_back(Box::new(|ed| {
        let base = dir().join("links");
        w(&base.join("sub/ziel.txt"), "Ziel\n");
        // (a file:// address is URL-encoded – the test folder has blanks in its path)
        let uri = gio::File::for_path(base.join("sub/ziel.txt")).uri().to_string();
        w(&base.join("a.txt"), &format!("Siehe https://example.org/x_(1). und javascript:alert(1)\nsub/ziel.txt\n{uri}\n"));
        ed.settings.borrow_mut().clickable_links = true;
        open(ed, &base.join("a.txt"), "la");
        W::Until(Box::new(|| try_get("la").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("la");
        ed.select_doc(&d);
        crate::links::refresh(&d, true);
        let tags = tagged(&d, "kladde-link");
        let texts: Vec<String> = tags.iter().map(|(a, b)| d.buffer.text(&d.buffer.iter_at_offset(*a), &d.buffer.iter_at_offset(*b), true).to_string()).collect();
        check("1-links-underlined", texts.len() == 2 && texts[0] == "https://example.org/x_(1)" && texts[1].starts_with("file:///"), format!("{texts:?}"));
        // opening: the web address goes to the desktop (here: only noted), file:// opens a tab
        let before = ed.docs_in_tab_order().len();
        crate::links::open_link(ed, &texts[0]);
        crate::links::open_link(ed, "javascript:alert(1)");
        crate::links::open_link(ed, "smb://server/x");
        let l = crate::links::launched();
        check("1-only-safe-schemes-reach-the-desktop", l == vec!["https://example.org/x_(1)".to_string()], format!("{l:?}"));
        if let Some(f) = texts.get(1) {
            crate::links::open_link(ed, f);
        }
        DONE.with(|c| c.set(before as u32));
        W::Until(Box::new(|| false), 600)
    }));
    s.push_back(Box::new(|ed| {
        let n = ed.docs_in_tab_order().len() as u32;
        let file_tab = ed.current().is_some_and(|d| d.title() == "ziel.txt");
        check("1-file-link-opens-in-kladde", n == DONE.with(|c| c.get()) + 1 && file_tab, format!("{n} tabs, current {:?}", ed.current().map(|d| d.title())));
        if let Some(d) = ed.current().filter(|d| d.title() == "ziel.txt") {
            close_quietly(ed, &d);
        }
        // "Datei öffnen" with the cursor on a relative path (line 2)
        let d = get("la");
        ed.select_doc(&d);
        d.buffer.place_cursor(&d.buffer.iter_at_line_offset(1, 4).unwrap());
        run(ed, "open-selected-file");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let ok = ed.current().is_some_and(|d| d.title() == "ziel.txt");
        check("1-open-selected-file-relative", ok, format!("{:?}", ed.current().map(|d| d.title())));
        if ok {
            if let Some(d) = ed.current() {
                close_quietly(ed, &d);
            }
        }
        let d = get("la");
        ed.select_doc(&d);
        // the internet search: the selection, URL-encoded, with the default engine
        let t = doc(ed, "Grüße & mehr", Eol::Lf);
        t.buffer.select_range(&t.buffer.start_iter(), &t.buffer.end_iter());
        run(ed, "search-internet");
        let l = crate::links::launched();
        check("1-search-internet-encoded", l.last().is_some_and(|u| u == "https://duckduckgo.com/?q=Gr%C3%BC%C3%9Fe+%26+mehr"), format!("{:?}", l.last()));
        close_quietly(ed, &t);
        ed.select_doc(&d);
        d.buffer.place_cursor(&d.buffer.iter_at_line_offset(1, 4).unwrap());
        run(ed, "open-containing-folder");
        let l = crate::links::launched();
        check("1-containing-folder-of-the-path", l.last().is_some_and(|u| u.starts_with("folder:") && u.ends_with("sub/ziel.txt")), format!("{:?}", l.last()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 2: "In Auswahl" for searching, counting, finding all and marking
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "a x a\nb a b a\na c a\n", Eol::Lf);
        put("is", &d);
        ed.select_doc(&d);
        // line 2 selected, then the option
        d.buffer.select_range(&d.buffer.iter_at_line(1).unwrap(), &d.buffer.iter_at_line(2).unwrap());
        ed.actions.change_action_state("search-in-selection", &true.to_variant());
        ed.search_entry.set_text("a");
        ed.apply_search_text();
        d.buffer.place_cursor(&d.buffer.iter_at_line(1).unwrap());
        let mut hits = Vec::new();
        for _ in 0..3 {
            ed.find(true, false);
            hits.push(d.buffer.selection_bounds().map(|(s, _)| s.offset()).unwrap_or(-1));
        }
        // line 2 starts at offset 6: "b a b a" – the a's at 8 and 12, then wrapped back to 8
        check("2-find-next-stays-in-the-range-and-wraps", hits == vec![8, 12, 8], format!("{hits:?}"));
        ed.find(false, false);
        let back = d.buffer.selection_bounds().map(|(s, _)| s.offset()).unwrap_or(-1);
        check("2-find-previous-in-the-range", back == 12, format!("{back}"));
        ed.update_search_info();
        let info = ed.search_info.label().to_string();
        check("2-count-in-the-range", info.contains("von 2") || info.contains("of 2"), &info);
        check("2-range-stays-visible", has_tag(&d, "kladde-search-range", 6, 13), "");
        d.buffer.select_range(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(1));
        let n = d.mark_all(1);
        check("2-mark-only-in-the-range", n == 2, format!("{n}"));
        ed.find_all(false);
        W::Until(Box::new(|| false), 1200)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("is");
        let rows = ed.results.entries.borrow().len();
        let info = ed.results.info.label().to_string();
        check("2-find-all-in-the-range", info.contains("2 Treffer") || info.contains("2 match"), format!("{info} ({rows} rows)"));
        ed.actions.change_action_state("search-in-selection", &false.to_variant());
        check("2-switching-off-removes-the-range", !has_tag(&d, "kladde-search-range", 6, 7), "");
        ed.search_entry.set_text("");
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 3: backup on save
    s.push_back(Box::new(|ed| {
        let b = dir().join("bk");
        w(&b.join("datei.txt"), "alt\n");
        {
            let mut st = ed.settings.borrow_mut();
            st.backup_mode = 1;
        }
        open(ed, &b.join("datei.txt"), "bk");
        W::Until(Box::new(|| try_get("bk").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("bk");
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "neu\n");
        DONE.with(|c| c.set(0));
        ed.save_doc(&d, |_| DONE.with(|c| c.set(1)));
        W::Until(Box::new(|| DONE.with(|c| c.get()) == 1), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let b = dir().join("bk");
        let bak = b.join("datei.txt.bak");
        check("3-simple-backup-next-to-the-file", std::fs::read_to_string(&bak).ok().as_deref() == Some("alt\n") && mode(&bak) == 0o600, format!("{:?} mode {:o}", std::fs::read_to_string(&bak).ok(), mode(&bak)));
        // verbose: in the backup folder, the path mirrored, with a time stamp
        let root = dir().join("bkroot");
        {
            let mut st = ed.settings.borrow_mut();
            st.backup_mode = 2;
            st.backup_dir = root.display().to_string();
        }
        let d = get("bk");
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "noch\n");
        DONE.with(|c| c.set(0));
        ed.save_doc(&d, |_| DONE.with(|c| c.set(1)));
        W::Until(Box::new(|| DONE.with(|c| c.get()) == 1), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let file = dir().join("bk/datei.txt");
        let root = dir().join("bkroot");
        let mirrored: PathBuf = root.join(file.parent().unwrap().strip_prefix("/").unwrap());
        let copies: Vec<String> = std::fs::read_dir(&mirrored).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        let ok = copies.iter().any(|c| crate::backup::is_own_copy("datei.txt", c) && std::fs::read_to_string(mirrored.join(c)).ok().as_deref() == Some("alt\nneu\n"));
        check("3-verbose-backup-mirrored-with-time", ok, format!("{copies:?}"));
        // the backup can't be written: the person is asked; "Abbrechen" leaves the file
        ed.settings.borrow_mut().backup_dir = "/proc/kladde-kein-ordner".into();
        std::env::set_var("KLADDE_TEST_CHOOSE", "cancel");
        let d = get("bk");
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "drei\n");
        DONE.with(|c| c.set(0));
        ed.save_doc(&d, |ok| DONE.with(|c| c.set(if ok { 2 } else { 1 })));
        W::Until(Box::new(|| DONE.with(|c| c.get()) != 0), 5000)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let disk = std::fs::read_to_string(dir().join("bk/datei.txt")).unwrap_or_default();
        check("3-failed-backup-asks-and-cancel-keeps-the-file", DONE.with(|c| c.get()) == 1 && disk == "alt\nneu\nnoch\n", format!("saved {} disk {disk:?}", DONE.with(|c| c.get())));
        {
            let mut st = ed.settings.borrow_mut();
            st.backup_mode = 0;
            st.backup_dir.clear();
        }
        check("3-off-by-default", crate::settings::Settings::default().backup_mode == 0, "");
        close_quietly(ed, &get("bk"));
        W::Ms(100)
    }));

    // ---- 4: sorting by the columns of a rectangle, mixed line endings, one undo step
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "x 30 a\r\ny 4 b\nz 200 c\r\n", Eol::Lf);
        ed.select_doc(&d);
        let v = d.active_view();
        // the rectangle over the numbers (columns 2..5)
        crate::multicursor::select_rect_between(&v, &d, &d.buffer.iter_at_line_offset(0, 2).unwrap(), &d.buffer.iter_at_line_offset(2, 5).unwrap());
        let before = d.text();
        run(ed, "sort-lines-integer");
        let after = d.text();
        check("4-rectangle-key-whole-lines-mixed-eol-kept", after == "y 4 b\nx 30 a\r\nz 200 c\r\n", format!("{after:?}"));
        d.buffer.undo();
        check("4-one-undo-step", d.text() == before, format!("{:?}", d.text()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 5: preferences
    s.push_back(Box::new(|ed| {
        {
            let mut st = ed.settings.borrow_mut();
            st.new_eol = 1;
            st.new_encoding = "ISO-8859-15".into();
            st.new_language = "python3".into();
        }
        let d = ed.new_document();
        let ok = d.eol.get() == Eol::CrLf && d.encoding.get().label().contains("8859-15") && d.language_id().as_deref() == Some("python3");
        check("5-new-document-defaults", ok, format!("{:?} {} {:?}", d.eol.get(), d.encoding.get().label(), d.language_id()));
        close_quietly(ed, &d);
        {
            let mut st = ed.settings.borrow_mut();
            st.new_eol = 0;
            st.new_encoding = "UTF-8".into();
            st.new_language.clear();
            st.dir_mode = 1;
            st.dir_fixed = dir().display().to_string();
        }
        let f = crate::prefs24::dialog_folder(ed).and_then(|f| f.path());
        check("5-fixed-default-folder", f.as_deref() == Some(dir().as_path()), format!("{f:?}"));
        {
            let mut st = ed.settings.borrow_mut();
            st.dir_mode = 0;
            st.recent_max = 3;
            st.recent.clear();
            for i in 0..6 {
                st.add_recent(&format!("/x/datei_{i}.txt"));
            }
            st.recent_full_path = true;
        }
        ed.update_recent_menu();
        let n = ed.settings.borrow().recent.len();
        let first = ed.recent_menu.item_link(0, "section").and_then(|s| s.item_attribute_value(0, "label", None)).and_then(|v| v.get::<String>());
        check("5-recent-length-and-full-path", n == 3 && first.as_deref() == Some("/x/datei__5.txt"), format!("{n} {first:?}"));
        {
            let mut st = ed.settings.borrow_mut();
            st.recent_max = 10;
            st.recent_full_path = false;
            st.recent.clear();
        }
        // word characters: Ctrl+→ over "foo-bar" in one step
        ed.settings.borrow_mut().word_chars = "-".into();
        ed.apply_settings_to_all();
        let d = doc(ed, "foo-bar baz", Eol::Lf);
        ed.select_doc(&d);
        let v = d.active_view();
        v.grab_focus();
        d.buffer.place_cursor(&d.buffer.start_iter());
        let ctrls = v.observe_controllers();
        for i in 0..ctrls.n_items() {
            if let Some(k) = ctrls.item(i).and_downcast::<gtk::EventControllerKey>() {
                if k.propagation_phase() == gtk::PropagationPhase::Capture {
                    use gtk::glib::translate::IntoGlib;
                    let stop: bool = k.emit_by_name("key-pressed", &[&gtk::gdk::Key::Right.into_glib(), &114u32, &gtk::gdk::ModifierType::CONTROL_MASK]);
                    if stop {
                        break;
                    }
                }
            }
        }
        let at = d.cursor_iter().offset();
        check("5-word-characters-ctrl-right", at == 8, format!("{at}"));
        // smart highlighting with the word characters, and switched off
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.iter_at_offset(7));
        d.smart_highlight();
        let on = !tagged(&d, "kladde-smart").is_empty();
        ed.settings.borrow_mut().smart_highlight = false;
        ed.apply_settings_to_all();
        d.smart_highlight();
        let off = tagged(&d, "kladde-smart").is_empty();
        check("5-smart-highlight-word-characters-and-switch", on && off, format!("on {on} off {off}"));
        {
            let mut st = ed.settings.borrow_mut();
            st.smart_highlight = true;
            st.word_chars.clear();
            st.scroll_past_end = true;
            st.show_margin = true;
            st.extra_edges = vec![100, 120];
            st.caret_width = 3;
        }
        ed.apply_settings_to_all();
        put("pf", &d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("pf");
        let v = d.active_view();
        let page = v.vadjustment().map(|a| a.page_size()).unwrap_or(0.0);
        check("5-scroll-past-end", v.bottom_margin() > 120 || page < 300.0, format!("margin {} page {page}", v.bottom_margin()));
        let ratio: f64 = gtk::Settings::default().map(|s| s.property::<f64>("gtk-cursor-aspect-ratio")).unwrap_or(0.0);
        check("5-caret-width", ratio > 0.05, format!("{ratio}"));
        check("5-several-edges-parsed", crate::viewdraw::parse_edges("120, 80 80 0 x 2000") == vec![80, 120], "");
        {
            let mut st = ed.settings.borrow_mut();
            st.scroll_past_end = false;
            st.show_margin = false;
            st.extra_edges.clear();
            st.caret_width = 1;
        }
        ed.apply_settings_to_all();
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 6: file commands
    s.push_back(Box::new(|ed| {
        let f = dir().join("datei6.txt");
        w(&f, "eins  \nzwei\t\n");
        open(ed, &f, "f6");
        W::Until(Box::new(|| try_get("f6").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("f6");
        ed.select_doc(&d);
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "drei");
        crate::actions24::write_copy(ed, &d, &gio::File::for_path(dir().join("kopie6.txt")));
        W::Until(Box::new(|| dir().join("kopie6.txt").exists()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("f6");
        let copy = std::fs::read_to_string(dir().join("kopie6.txt")).unwrap_or_default();
        check("6-save-copy-as-keeps-the-tab", copy == "eins  \nzwei\t\ndrei" && d.is_modified() && d.path() == Some(dir().join("datei6.txt")), format!("{copy:?} modified {} {:?}", d.is_modified(), d.path()));
        DONE.with(|c| c.set(0));
        run(ed, "macro-trim-save");
        W::Until(Box::new(|| std::fs::read_to_string(dir().join("datei6.txt")).is_ok_and(|t| t.ends_with("drei"))), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let disk = std::fs::read_to_string(dir().join("datei6.txt")).unwrap_or_default();
        check("6-shipped-macro-trims-and-saves", disk == "eins\nzwei\ndrei", format!("{disk:?}"));
        close_quietly(ed, &get("f6"));
        ed.settings.borrow_mut().recent = vec![dir().join("datei6.txt").display().to_string(), dir().join("kopie6.txt").display().to_string(), "/gibt/es/nicht.txt".into()];
        let before = ed.docs_in_tab_order().len();
        DONE.with(|c| c.set(before as u32));
        run(ed, "open-all-recent");
        W::Until(Box::new(|| false), 800)
    }));
    s.push_back(Box::new(|ed| {
        let titles: Vec<String> = ed.docs_in_tab_order().iter().map(|d| d.title()).collect();
        check("6-open-all-recent", titles.iter().any(|t| t == "datei6.txt") && titles.iter().any(|t| t == "kopie6.txt"), format!("{titles:?}"));
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- 7: edit commands (the view is drawn first: rectangles are measured in pixels)
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "abcdef\nghijkl\nmnopqr\n", Eol::Lf);
        ed.select_doc(&d);
        put("e7", &d);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("e7");
        d.buffer.place_cursor(&d.buffer.iter_at_offset(1));
        run(ed, "begin-end-select");
        d.buffer.place_cursor(&d.buffer.iter_at_offset(10));
        run(ed, "begin-end-select");
        let sel = d.buffer.selection_bounds().map(|(s, e)| (s.offset(), e.offset()));
        check("7-begin-end-select", sel == Some((1, 10)), format!("{sel:?}"));
        // as a column: lines 0..2, columns 1..3
        d.buffer.place_cursor(&d.buffer.iter_at_offset(1));
        run(ed, "begin-end-select-column");
        d.buffer.place_cursor(&d.buffer.iter_at_line_offset(2, 3).unwrap());
        run(ed, "begin-end-select-column");
        let v = d.active_view();
        let (rs, _) = crate::multicursor::ranges(&v, &d);
        let texts: Vec<String> = rs.iter().map(|r| d.buffer.text(&d.buffer.iter_at_offset(r.anchor.min(r.cursor)), &d.buffer.iter_at_offset(r.anchor.max(r.cursor)), true).to_string()).collect();
        check("7-begin-end-select-column", texts == ["bc", "hi", "no"], format!("{texts:?}"));
        run(ed, "undo-last-multi");
        let (rs2, _) = crate::multicursor::ranges(&v, &d);
        check("7-undo-last-multi-selection", rs2.len() == 2, format!("{}", rs2.len()));
        crate::multicursor::clear(&v);
        close_quietly(ed, &d);
        // spaces → tabs (all), indent / outdent
        let t = doc(ed, "a       b\n        c\n", Eol::Lf);
        ed.select_doc(&t);
        t.view.set_tab_width(4);
        t.buffer.select_range(&t.buffer.start_iter(), &t.buffer.end_iter());
        run(ed, "spaces-to-tabs-all");
        check("7-spaces-to-tabs-all", t.text() == "a\t\tb\n\t\tc\n", format!("{:?}", t.text()));
        t.view.set_insert_spaces_instead_of_tabs(false);
        t.buffer.place_cursor(&t.buffer.start_iter());
        run(ed, "indent");
        let ind = t.text();
        run(ed, "unindent");
        check("7-indent-and-outdent", ind.starts_with("\ta") && t.text().starts_with("a\t"), format!("{ind:?} → {:?}", t.text()));
        close_quietly(ed, &t);
        // tab 1–9
        let a = doc(ed, "1", Eol::Lf);
        let b = doc(ed, "2", Eol::Lf);
        let c = doc(ed, "3", Eol::Lf);
        let pos = |ed: &Rc<Editor>| ed.tab_view.selected_page().map(|p| ed.tab_view.page_position(&p)).unwrap_or(-1);
        let n = ed.tab_view.n_pages();
        run(ed, "tab-1");
        let first = pos(ed) == 0;
        run(ed, "tab-9");
        let last = pos(ed) == n - 1;
        run(ed, "tab-2");
        let second = pos(ed) == 1;
        check("7-tab-1-to-9", first && last && second, format!("{first} {last} {second}"));
        for d in [a, b, c] {
            close_quietly(ed, &d);
        }
        W::Ms(100)
    }));

    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r24: done");
        crate::hold_screenshot(false);
    }));
}
