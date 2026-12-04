// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 18, Paket B (after part 0 of checks18.rs):
//! "In Dateien ersetzen", saved macros, the key mapper, named sessions –
//! the way the window does them (the safe core has its own unit tests).

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{check, close_quietly, dir, get, go, put, run, Step as S, W};
use crate::editor::Editor;
use crate::keymap::Owner;
use crate::macro_rec::Step;
use crate::searchcore::{FolderOptions, Mode, Query};

fn read(p: &std::path::Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn close_all(ed: &Rc<Editor>) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
    for d in ed.docs_in_tab_order() {
        close_quietly(ed, &d);
    }
}

pub fn run_all(ed: &Rc<Editor>) {
    let mut s: VecDeque<S> = VecDeque::new();
    let rif = dir().join("rif");

    // ---------------------------------------------------- 1. In Dateien ersetzen
    s.push_back(Box::new(|ed| {
        close_all(ed);
        let rif = dir().join("rif");
        let _ = std::fs::create_dir_all(rif.join("unter"));
        let _ = std::fs::write(rif.join("a.txt"), "alt eins\nalt zwei\n");
        let _ = std::fs::write(rif.join("b.txt"), "nur alt\n");
        let _ = std::fs::write(rif.join("c.md"), "alt");
        let _ = std::fs::write(rif.join("unter/d.txt"), "alt\r\nalt\r\n");
        let _ = std::fs::write(rif.join("offen.txt"), "alt im Tab\n");
        let ed2 = ed.clone();
        ed.open_file(gio::File::for_path(rif.join("offen.txt")), move |r| {
            if let Ok(d) = r {
                put("offen", &d);
                let _ = &ed2;
            }
        });
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let q = Query { text: "alt".into(), mode: Mode::Normal, case_sensitive: true, whole_word: false, dot_all: false };
        let opts = FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: crate::searchcore::parse_filters("*.txt") };
        crate::replaceui::preview(ed, dir().join("rif"), q, "neu".into(), opts);
        W::Until(Box::new(|| crate::replaceui::preview_plan().is_some_and(|p| !p.files.is_empty())), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let plan = crate::replaceui::preview_plan().unwrap_or_default();
        let mut labels: Vec<String> = plan.files.iter().map(|f| f.label.clone()).collect();
        labels.sort();
        let open_in_tab = plan.files.iter().any(|f| f.label == "offen.txt" && f.in_editor());
        check("B1-preview-lists-files", labels == ["a.txt", "b.txt", "offen.txt", "unter/d.txt"] && open_in_tab, format!("{labels:?}"));
        let unchanged = read(&dir().join("rif/a.txt")) == "alt eins\nalt zwei\n";
        check("B1-preview-writes-nothing", unchanged && ed.window.visible_dialog().is_some(), "");
        // one file off, one change off
        crate::replaceui::preview_select("b.txt", None, false);
        crate::replaceui::preview_select("a.txt", Some(1), false);
        crate::replaceui::preview_replace(ed);
        W::Until(Box::new(|| crate::replaceui::last_report().is_some()), 8000)
    }));
    {
        let rif = rif.clone();
        s.push_back(Box::new(move |ed| {
            let rep = crate::replaceui::last_report().unwrap_or_default();
            check("B1-chosen-changes-written", read(&rif.join("a.txt")) == "neu eins\nalt zwei\n" && std::fs::read(rif.join("unter/d.txt")).unwrap_or_default() == b"neu\r\nneu\r\n", format!("{:?}", read(&rif.join("a.txt"))));
            check("B1-deselected-file-stays", read(&rif.join("b.txt")) == "nur alt\n" && read(&rif.join("c.md")) == "alt", "");
            let d = get("offen");
            check(
                "B1-open-file-in-buffer-not-disk",
                d.text() == "neu im Tab\n" && d.is_modified() && read(&rif.join("offen.txt")) == "alt im Tab\n",
                format!("{:?}", d.text()),
            );
            d.buffer.undo();
            check("B1-buffer-one-undo-step", d.text() == "alt im Tab\n", format!("{:?}", d.text()));
            let info = ed.results.info.label().to_string();
            check("B1-result-in-panel", info.contains("Ersetzungen") && rep.backup.is_some(), &info);
            // undo of the whole action (asks first)
            std::env::set_var("KLADDE_TEST_CHOOSE", "undo");
            run(ed, "replace-in-files-undo");
            W::Until(Box::new(|| crate::replaceui::last_report().is_some_and(|r| r.backup.is_some() && r.changes == 0 && !r.written.is_empty())), 5000)
        }));
    }
    {
        let rif = rif.clone();
        s.push_back(Box::new(move |ed| {
            std::env::remove_var("KLADDE_TEST_CHOOSE");
            check("B1-undo-restores", read(&rif.join("a.txt")) == "alt eins\nalt zwei\n" && std::fs::read(rif.join("unter/d.txt")).unwrap_or_default() == b"alt\r\nalt\r\n", format!("{:?}", read(&rif.join("a.txt"))));
            let in_backup = crate::replacefiles::backup_root().starts_with(glib::user_data_dir());
            check("B1-backup-in-data-folder", in_backup, crate::replacefiles::backup_root().display().to_string());
            close_all(ed);
            W::Ms(200)
        }));
    }

    // ------------------------------------------------------------- 2. Makros
    s.push_back(Box::new(|ed| {
        let d = crate::checks18::doc(ed, "", crate::textio::Eol::Lf);
        put("m", &d);
        ed.recorder.borrow_mut().set_steps(vec![Step::insert("x"), Step::action("run-dialog")]);
        let i = crate::macros::save_current(ed, "Einfügen x");
        let saved = ed.settings.borrow().saved_macros.first().cloned();
        let steps = saved.as_ref().and_then(|m| crate::macros::steps_of(m).ok()).unwrap_or_default();
        check("B2-save-current-without-run-steps", i == Ok(0) && steps == vec![Step::insert("x")], format!("{i:?} {steps:?}"));
        let in_menu = crate::menus::macro_menu_has(0);
        check("B2-listed-in-menu", in_menu, "");
        // a key, checked like every key
        let taken = crate::keymapui::judge(ed, "<Ctrl>s", &Owner::Macro(0));
        check("B2-taken-key-refused", matches!(taken, crate::keymapui::Verdict::Taken(_, Owner::Action(ref a)) if a == "save"), format!("{taken:?}"));
        crate::keymapui::commit(ed, &Owner::Macro(0), "<Ctrl><Alt>m", false);
        let k = ed.app.accels_for_action("win.macro-saved(0)");
        check("B2-own-key", k.iter().any(|k| crate::keymap::canon(k) == crate::keymap::canon("<Ctrl><Alt>m")), format!("{k:?}"));
        ed.select_doc(&d);
        let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.macro-saved", Some(&0i32.to_variant()));
        check("B2-plays-saved", d.text() == "x", format!("{:?}", d.text()));
        crate::macros::repeat(ed, vec![Step::insert("y")], Some(5), |_, _| {});
        W::Until(Box::new(|| crate::macros::last_repeat().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("m");
        let r = crate::macros::last_repeat();
        check("B2-repeat-n-times", d.text() == "xyyyyy" && r == Some((5, crate::macros::Stop::Count)), format!("{:?} {r:?}", d.text()));
        // up to the end of the file
        let e = crate::checks18::doc(ed, "a\nb\nc\n", crate::textio::Eol::Lf);
        put("e", &e);
        ed.select_doc(&e);
        e.buffer.place_cursor(&e.buffer.start_iter());
        crate::macros::repeat(ed, vec![Step::key("home", false, false), Step::insert("> "), Step::key("down", false, false)], None, |_, _| {});
        W::Until(Box::new(|| crate::macros::last_repeat().is_some_and(|r| r.1 != crate::macros::Stop::Count)), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let e = get("e");
        let r = crate::macros::last_repeat();
        check("B2-repeat-until-end", e.text() == "> a\n> b\n> c\n" && r.map(|x| x.1) == Some(crate::macros::Stop::End), format!("{:?} {r:?}", e.text()));
        // a macro that changes nothing: it stops by itself
        e.buffer.place_cursor(&e.buffer.start_iter());
        crate::macros::repeat(ed, vec![Step::key("home", false, false)], None, |_, _| {});
        W::Until(Box::new(|| crate::macros::last_repeat().is_some_and(|r| r.1 == crate::macros::Stop::NoChange)), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let r = crate::macros::last_repeat();
        check("B2-no-endless-loop", r == Some((1, crate::macros::Stop::NoChange)), format!("{r:?}"));
        // manage: rename, export/import, delete
        let ok = crate::macros::rename(ed, 0, "Umbenannt").is_ok() && ed.settings.borrow().saved_macros[0].name == "Umbenannt";
        let file = crate::macros::export(&ed.settings.borrow().saved_macros);
        let imported = crate::macros::import_string(ed, &file);
        let names: Vec<String> = ed.settings.borrow().saved_macros.iter().map(|m| m.name.clone()).collect();
        let keys: Vec<String> = ed.settings.borrow().saved_macros.iter().map(|m| m.accel.clone()).collect();
        check(
            "B2-rename-export-import",
            ok && imported.as_ref().is_ok_and(|(n, _)| *n == 1) && names == ["Umbenannt", "Umbenannt 2"] && keys[1].is_empty(),
            format!("{names:?} {keys:?} {imported:?}"),
        );
        crate::macros::delete(ed, 1);
        crate::macros::delete(ed, 0);
        let gone = ed.settings.borrow().saved_macros.is_empty() && ed.app.accels_for_action("win.macro-saved(0)").is_empty() && !crate::menus::macro_menu_has(0);
        check("B2-delete", gone, "");
        close_all(ed);
        W::Ms(100)
    }));

    // --------------------------------------------------------- 3. Kürzel-Mapper
    s.push_back(Box::new(|ed| {
        let me = Owner::Action("find-in-files".into());
        crate::keymapui::commit(ed, &me, "<Ctrl><Alt>j", false);
        let k = ed.app.accels_for_action("win.find-in-files");
        check("B3-assign", k.iter().any(|k| crate::keymap::canon(k) == crate::keymap::canon("<Ctrl><Alt>j")) && k.len() == 1, format!("{k:?}"));
        let v = crate::keymapui::judge(ed, "<Ctrl>s", &me);
        check("B3-conflict-shown", matches!(v, crate::keymapui::Verdict::Taken(_, Owner::Action(ref a)) if a == "save"), format!("{v:?}"));
        crate::keymapui::commit(ed, &me, "<Ctrl>s", true);
        let save = ed.app.accels_for_action("win.save");
        let fif = ed.app.accels_for_action("win.find-in-files");
        check("B3-take-from-other", save.is_empty() && fif.iter().any(|k| crate::keymap::canon(k) == crate::keymap::canon("<Ctrl>s")), format!("save={save:?} fif={fif:?}"));
        let r = crate::keymapui::judge(ed, "<Ctrl>c", &me);
        let r2 = crate::keymapui::judge(ed, "<Alt>4", &me);
        let r3 = crate::keymapui::judge(ed, "F10", &me);
        check(
            "B3-reserved-refused",
            [&r, &r2, &r3].iter().all(|x| matches!(x, crate::keymapui::Verdict::Refused(_))),
            format!("{r:?} {r2:?} {r3:?}"),
        );
        check("B3-no-duplicates-with-own-layer", crate::keymap::duplicates(&ed.settings.borrow()).is_empty(), format!("{:?}", crate::keymap::duplicates(&ed.settings.borrow())));
        // export, reset, import
        let file = crate::keymap::export(&ed.settings.borrow());
        crate::keymap::reset(&mut ed.settings.borrow_mut(), &me);
        crate::keymap::reset(&mut ed.settings.borrow_mut(), &Owner::Action("save".into()));
        crate::keymapui::changed(ed);
        let back = ed.app.accels_for_action("win.save");
        check("B3-reset-to-profile", back.iter().any(|k| crate::keymap::canon(k) == crate::keymap::canon("<Ctrl>s")), format!("{back:?}"));
        let imp = crate::keymapui::import_keys(ed, &file);
        let fif = ed.app.accels_for_action("win.find-in-files");
        check("B3-import", imp.as_ref().is_ok_and(|p| p.is_empty()) && fif.iter().any(|k| crate::keymap::canon(k) == crate::keymap::canon("<Ctrl>s")), format!("{imp:?} {fif:?}"));
        // the menu shows the own key
        let menu_key = crate::menus::menu_key("find-in-files");
        check("B3-menu-shows-own-key", menu_key.as_deref().and_then(crate::keymap::canon) == crate::keymap::canon("<Ctrl>s"), format!("{menu_key:?}"));
        ed.settings.borrow_mut().custom_keys.clear();
        crate::keymapui::changed(ed);
        crate::dialogs::preferences_at(ed, Some("keys"));
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let page = ed.window.visible_dialog().and_downcast::<adw::PreferencesDialog>().and_then(|p| p.visible_page_name()).map(|s| s.to_string());
        check("B3-preferences-page", page.as_deref() == Some("keys"), format!("{page:?}"));
        close_all(ed);
        // ------------------------------------------------------ 4. Sitzungen
        let sd = dir().join("sess");
        let _ = std::fs::create_dir_all(&sd);
        let _ = std::fs::write(sd.join("eins.txt"), "eins\nzwei\ndrei\n");
        let _ = std::fs::write(sd.join("zwei.txt"), "zweite Datei\n");
        for (n, k) in [("eins.txt", "eins"), ("zwei.txt", "zwei")] {
            ed.open_file(gio::File::for_path(sd.join(n)), move |r| {
                if let Ok(d) = r {
                    put(k, &d);
                }
            });
        }
        W::Ms(700)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("eins"), get("zwei"));
        ed.select_doc(&b);
        ed.move_to_other_view();
        ed.select_doc(&a);
        ed.toggle_clone_view(&a);
        a.buffer.place_cursor(&a.buffer.iter_at_line(1).unwrap());
        a.toggle_bookmark(2);
        let mut e = a.buffer.end_iter();
        a.buffer.insert(&mut e, "UNGESPEICHERT");
        let p = dir().join("sess/arbeit.kladde-session");
        let msg = crate::namedsession::save_to(ed, &p);
        let json = read(&p);
        check(
            "B4-save-files-not-unsaved-text",
            msg.as_ref().is_ok_and(|m| m.contains("ungespeicherte")) && json.contains("eins.txt") && json.contains("zwei.txt") && !json.contains("UNGESPEICHERT"),
            format!("{msg:?}"),
        );
        // a session with a missing file; loading asks about the unsaved tab
        let mut s = crate::namedsession::parse(&json).unwrap();
        s.tabs.push(crate::namedsession::NamedTab { path: "/gibt/es/nicht.txt".into(), ..Default::default() });
        let _ = std::fs::write(&p, crate::namedsession::to_json(&s));
        std::env::set_var("KLADDE_TEST_CHOOSE", "discard");
        crate::namedsession::load_file(ed, gio::File::for_path(&p));
        W::Until(Box::new(|| crate::namedsession::last_load().is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let r = crate::namedsession::last_load();
        check("B4-load-reports-missing", r.as_ref().is_some_and(|(n, m)| *n == 2 && m.len() == 1 && m[0].contains("/gibt/es/nicht.txt")), format!("{r:?}"));
        let docs = ed.docs_in_tab_order();
        let a = docs.iter().find(|d| d.title() == "eins.txt").cloned();
        let b = docs.iter().find(|d| d.title() == "zwei.txt").cloned();
        let ok = match (&a, &b) {
            (Some(a), Some(b)) => {
                let view = |d: &Rc<crate::document::Document>| ed.page_for(d).and_then(|p| ed.view_of_page(&p));
                a.text() == "eins\nzwei\ndrei\n" && !a.is_modified() && a.clone_attached() && view(b) == Some(1) && a.cursor_iter().line() == 1 && a.bookmark_lines() == vec![2]
            }
            _ => false,
        };
        check("B4-load-restores-views-clone-cursor-bookmark", ok, format!("{:?}", docs.iter().map(|d| d.title()).collect::<Vec<_>>()));
        // a Notepad++ session.xml
        let sd = dir().join("sess");
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" ?><NotepadPlus><Session activeView="0"><mainView activeIndex="0"><File startPos="5" lang="Python" encoding="-1" userReadOnly="yes" filename="{}" /></mainView><subView activeIndex="0" /></Session></NotepadPlus>"#,
            sd.join("zwei.txt").display()
        );
        let p = sd.join("session.xml");
        let _ = std::fs::write(&p, xml);
        crate::namedsession::load_file(ed, gio::File::for_path(&p));
        W::Until(Box::new(|| crate::namedsession::last_load().is_some_and(|(n, m)| n == 1 && m.is_empty())), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let d = ed.current();
        let ok = d.as_ref().is_some_and(|d| d.title() == "zwei.txt" && d.language_id().as_deref() == Some("python3") && d.user_readonly.get() && d.cursor_iter().offset() == 5);
        check("B4-npp-session-xml", ok, format!("{:?}", d.map(|d| (d.title(), d.language_id(), d.user_readonly.get(), d.cursor_iter().offset()))));
        close_all(ed);
        W::Ms(100)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|_| {
            eprintln!("kladde-r18: done");
            crate::hold_screenshot(false);
        }),
    );
}
