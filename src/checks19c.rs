// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 19, Paket C (after part 0 of checks19.rs):
//! settings per language and .editorconfig, indentation guides / line ending
//! symbols, the style configurator, the workspace sidebar, the tab menu and the
//! document list – the way the window does them.

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, Step as S, W};
use crate::checks19::{check, close_all, dir};
use crate::editor::Editor;
use crate::textio::Eol;

fn read(p: &std::path::Path) -> Vec<u8> {
    std::fs::read(p).unwrap_or_default()
}

pub fn run_all(ed: &Rc<Editor>) {
    let mut s: VecDeque<S> = VecDeque::new();

    // ------------------------------------------------ 1. per language, .editorconfig
    s.push_back(Box::new(|ed| {
        close_all(ed);
        ed.settings.borrow_mut().tab_width = 4;
        ed.settings.borrow_mut().insert_spaces = false;
        let py = doc(ed, "def f():\n    pass\n", Eol::Lf);
        ed.set_language(Some(&py), "python3");
        let rs = doc(ed, "fn main() {}\n", Eol::Lf);
        ed.set_language(Some(&rs), "rust");
        put("py", &py);
        put("rs", &rs);
        crate::langsettings::set_language(
            ed,
            "python3",
            crate::langsettings::LangSettings { tab_width: Some(2), insert_spaces: Some(true), comment: Some("##".into()), margin: Some(0), ..Default::default() },
        );
        let ok = py.view.tab_width() == 2 && py.view.is_insert_spaces_instead_of_tabs() && rs.view.tab_width() == 4 && !rs.view.is_insert_spaces_instead_of_tabs();
        check("C1-language-settings-apply-at-once", ok, format!("py {} {} rs {}", py.view.tab_width(), py.view.is_insert_spaces_instead_of_tabs(), rs.view.tab_width()));
        ed.select_doc(&py);
        ed.update_status();
        let label = ed.st_indent.label().map(|l| l.to_string()).unwrap_or_default();
        check("C1-status-shows-source-language", label.contains("Python"), &label);
        py.buffer.place_cursor(&py.buffer.start_iter());
        crate::textops::comment(&py, crate::lineops::CommentMode::Toggle);
        check("C1-own-comment-characters", py.text().starts_with("##"), format!("{:?}", py.text()));
        crate::langsettings::set_language(ed, "python3", Default::default());
        check("C1-back-to-global", py.view.tab_width() == 4, format!("{}", py.view.tab_width()));
        close_quietly(ed, &py);
        close_quietly(ed, &rs);
        // .editorconfig
        let ec = dir().join("ec");
        let _ = std::fs::create_dir_all(&ec);
        let _ = std::fs::write(ec.join(".editorconfig"), "root = true\n[*.txt]\nindent_style = space\nindent_size = 3\nend_of_line = crlf\ntrim_trailing_whitespace = true\ninsert_final_newline = true\n");
        let _ = std::fs::write(ec.join("a.txt"), "x  \ny");
        let _ = std::fs::write(ec.join("b.txt"), "z  ");
        ed.open_file(gio::File::for_path(ec.join("a.txt")), |r| {
            if let Ok(d) = r {
                put("eca", &d);
            }
        });
        W::Until(Box::new(|| crate::checks18::try_get("eca").is_some_and(|d| d.editorconfig.borrow().is_some())), 4000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("eca");
        ed.select_doc(&d);
        ed.update_status();
        let label = ed.st_indent.label().map(|l| l.to_string()).unwrap_or_default();
        check(
            "C1-editorconfig-applied",
            // round 23: end_of_line only for new/empty files – a.txt has LF lines and keeps them
            d.view.tab_width() == 3 && d.view.is_insert_spaces_instead_of_tabs() && d.eol.get() == Eol::Lf && label.contains(".editorconfig"),
            format!("{} {} {:?} {label}", d.view.tab_width(), d.view.is_insert_spaces_instead_of_tabs(), d.eol.get()),
        );
        // (round 21: applying on save is off by default – switched on for this check)
        ed.settings.borrow_mut().editorconfig_on_save = true;
        d.buffer.set_modified(true);
        ed.save_doc(&d, |_| {});
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let got = read(&dir().join("ec/a.txt"));
        // (the final line break in the file's own ending – LF, round 23)
        check("C1-editorconfig-on-save", got == b"x\ny\n", format!("{:?}", String::from_utf8_lossy(&got)));
        close_quietly(ed, &get("eca"));
        // not allowed: the text stays as it is
        ed.settings.borrow_mut().editorconfig_on_save = false;
        ed.open_file(gio::File::for_path(dir().join("ec/b.txt")), |r| {
            if let Ok(d) = r {
                put("ecb", &d);
            }
        });
        W::Until(Box::new(|| crate::checks18::try_get("ecb").is_some_and(|d| d.editorconfig.borrow().is_some())), 4000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("ecb");
        d.buffer.set_modified(true);
        ed.save_doc(&d, |_| {});
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let got = read(&dir().join("ec/b.txt"));
        check("C1-editorconfig-on-save-switch-off", got == b"z  ", format!("{:?}", String::from_utf8_lossy(&got)));
        ed.settings.borrow_mut().editorconfig_on_save = true;
        close_all(ed);
        // ------------------------------------------- 2. guides, line endings, wrap
        let code = "fn a() {\n    if x {\n        y();\n\n        z();\n    }\n}\n";
        let d = doc(ed, code, Eol::Lf);
        put("g", &d);
        ed.select_doc(&d);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let segs: Vec<(i32, Vec<u32>)> = crate::viewdraw::guide_segments(&d.view).into_iter().map(|(l, c, _, _)| (l, c)).collect();
        let want = vec![(1, vec![0]), (2, vec![0, 4]), (3, vec![0, 4]), (4, vec![0, 4]), (5, vec![0])];
        check("C2-indent-guides", segs == want, format!("{segs:?}"));
        // the clone in the other view draws its own
        ed.toggle_clone_view(&d);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("g");
        let clone_segs = d.clone_view_widget().map(|v| crate::viewdraw::guide_segments(&v).len()).unwrap_or(0);
        check("C2-guides-in-both-views", clone_segs == 5, format!("{clone_segs}"));
        ed.toggle_clone_view(&d);
        close_quietly(ed, &d);
        // wrapped: the guides only in the first row
        let long = format!("fn a() {{\n    {}\n}}\n", "wort ".repeat(120));
        let w = doc(ed, &long, Eol::Lf);
        put("w", &w);
        ed.settings.borrow_mut().wrap = true;
        ed.configure_view(&w);
        ed.select_doc(&w);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let w = get("w");
        let segs = crate::viewdraw::guide_segments(&w.view);
        let line_h = w.view.line_yrange(&w.buffer.iter_at_line(1).unwrap()).1;
        let ok = segs.iter().find(|s| s.0 == 1).is_some_and(|s| s.3 < line_h && line_h > 0);
        check("C2-guides-with-wrap", ok, format!("{:?} line height {line_h}", segs.iter().map(|s| (s.0, s.3)).collect::<Vec<_>>()));
        ed.settings.borrow_mut().wrap = false;
        close_quietly(ed, &w);
        // folded lines have no guides
        let f = doc(ed, "fn a() {\n    if x {\n        y();\n    }\n}\nfn b() {}\n", Eol::Lf);
        ed.set_language(Some(&f), "rust");
        put("f", &f);
        ed.select_doc(&f);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|_ed| {
        let f = get("f");
        f.fold_all();
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let f = get("f");
        let lines: Vec<i32> = crate::viewdraw::guide_segments(&f.view).iter().map(|s| s.0).collect();
        check("C2-no-guides-in-folded-lines", !lines.contains(&2), format!("{lines:?}"));
        close_quietly(ed, &f);
        // line ending symbols
        let e = doc(ed, "a\r\nb\nc\rd\u{2029}e", Eol::Lf);
        put("e", &e);
        ed.select_doc(&e);
        ed.actions.change_action_state("show-eol", &true.to_variant());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let e = get("e");
        let sy = crate::viewdraw::eol_symbols(&e.view);
        check("C2-eol-symbols", sy == vec![(0, "CR LF"), (1, "LF"), (2, "CR"), (3, "PS")], format!("{sy:?}"));
        let types = e.view.space_drawer().types_for_locations(sourceview5::SpaceLocationFlags::INSIDE_TEXT);
        check("C2-eol-separate-from-spaces", !types.contains(sourceview5::SpaceTypeFlags::NEWLINE) && ed.settings.borrow().show_eol, format!("{types:?}"));
        ed.actions.change_action_state("show-eol", &false.to_variant());
        close_quietly(ed, &e);
        // ------------------------------------------------------- 3. colour scheme
        let d = doc(ed, "fn main() {}\n", Eol::Lf);
        ed.set_language(Some(&d), "rust");
        put("sc", &d);
        let base = crate::stylecfg::base_scheme(ed);
        let mut m = std::collections::BTreeMap::new();
        m.insert("def:keyword".to_string(), crate::stylecfg::Attr { fg: Some("#ff0000".into()), bold: Some(true), ..Default::default() });
        m.insert("kladde:mark1".to_string(), crate::stylecfg::Attr { bg: Some("#00ff00".into()), ..Default::default() });
        let r = crate::stylecfg::store(ed, &base, &m);
        let scheme = d.buffer.style_scheme();
        let id = scheme.as_ref().map(|s| s.id().to_string()).unwrap_or_default();
        let kw = scheme.as_ref().and_then(|s| crate::stylecfg::style_colour(s, "def:keyword", false)).map(|c| (c.red(), c.green(), c.blue()));
        let file = crate::stylecfg::user_dir().join(format!("{}.xml", crate::stylecfg::custom_id(&base)));
        check("C3-customised-scheme-applied", r.is_ok() && id == crate::stylecfg::custom_id(&base) && kw == Some((1.0, 0.0, 0.0)) && file.exists(), format!("{r:?} {id} {kw:?}"));
        let mark = d.buffer.tag_table().lookup("kladde-mark-1").and_then(|t| t.background_rgba()).map(|c| (c.red(), c.green(), c.blue()));
        check("C3-style-mark-colour-from-scheme", mark == Some((0.0, 1.0, 0.0)), format!("{mark:?}"));
        let name = scheme.as_ref().map(|s| s.name().to_string()).unwrap_or_default();
        check("C3-name-angepasst", name.ends_with("(angepasst)"), &name);
        // dark mode: the dark scheme is not customised by this
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("sc");
        let id = d.buffer.style_scheme().map(|s| s.id().to_string()).unwrap_or_default();
        let base_dark = crate::stylecfg::base_scheme(ed);
        check("C3-light-dark-separate", id == base_dark && !id.contains("angepasst"), format!("{id} (base {base_dark})"));
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("sc");
        let base = crate::stylecfg::base_scheme(ed);
        let _ = crate::stylecfg::store(ed, &base, &std::collections::BTreeMap::new());
        let id = d.buffer.style_scheme().map(|s| s.id().to_string()).unwrap_or_default();
        let file = crate::stylecfg::user_dir().join(format!("{}.xml", crate::stylecfg::custom_id(&base)));
        check("C3-reset", id == base && !file.exists(), &id);
        // import of a Notepad++ theme with the converter
        let xml = r#"<NotepadPlus><LexerStyles><LexerType name="rust" desc="Rust" ext=""><WordsStyle name="DEFAULT" styleID="0" fgColor="000000" bgColor="FFFFFF" fontStyle="0" /></LexerType></LexerStyles><GlobalStyles><WidgetStyle name="Default Style" styleID="32" fgColor="112233" bgColor="FFEEDD" fontStyle="0" /></GlobalStyles></NotepadPlus>"#;
        let r = crate::stylecfg::import_xml(ed, xml, "Mein Thema");
        let ok = r.as_ref().is_ok_and(|id| sourceview5::StyleSchemeManager::default().scheme(id).is_some());
        check("C3-import-notepadpp-theme", ok, format!("{r:?}"));
        close_quietly(ed, &d);
        // -------------------------------------------------------------- 4. workspace
        let r1 = dir().join("ws1");
        let r2 = dir().join("ws2");
        let out = dir().join("draussen");
        for p in [&r1, &r2, &out] {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::write(r1.join("a.txt"), "alt\n");
        let _ = std::fs::write(r2.join("c.rs"), "fn c() {}\n");
        let _ = std::fs::remove_file(r1.join("raus"));
        let _ = std::os::unix::fs::symlink(&out, r1.join("raus"));
        crate::workspace::add_root(ed, &r1);
        crate::workspace::add_root(ed, &r2);
        crate::workspace::add_root(ed, &r1);
        let n = crate::workspace::roots().len();
        let items = ed.folder_view.model().map(|m| m.n_items()).unwrap_or(0);
        check("C4-several-roots", n == 2 && items >= 2, format!("{n} roots, {items} rows"));
        let sess = ed.build_session().map(|s| s.folders.len()).unwrap_or(0);
        check("C4-roots-in-session", sess == 2, format!("{sess}"));
        let created = crate::workspace::new_file(ed, &r1, "neu.txt").is_ok() && crate::workspace::new_folder(&r1, "Unterordner").is_ok();
        let refused = crate::workspace::new_file(ed, &r1.join("raus"), "x.txt").is_err() && !out.join("x.txt").exists();
        check("C4-new-file-folder", created && r1.join("neu.txt").exists() && r1.join("Unterordner").is_dir(), "");
        check("C4-no-operation-through-a-link-out", refused && !crate::workspace::inside_roots(&r1.join("raus/y")), "");
        ed.open_file(gio::File::for_path(r1.join("a.txt")), |r| {
            if let Ok(d) = r {
                put("wsa", &d);
            }
        });
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let r1 = dir().join("ws1");
        let d = get("wsa");
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "UNGESPEICHERT");
        let r = crate::workspace::rename(ed, &r1.join("a.txt"), "b.txt");
        let ok = r.is_ok() && d.path() == Some(r1.join("b.txt")) && d.is_modified() && d.text() == "alt\nUNGESPEICHERT" && read(&r1.join("b.txt")) == b"alt\n" && !r1.join("a.txt").exists();
        check("C4-rename-tab-follows-unsaved-kept", ok, format!("{r:?} {:?}", d.path()));
        // to the trash – never deleted
        let t = crate::workspace::trash(&r1.join("neu.txt"));
        let trashed = glib_trash_has("neu.txt");
        check("C4-trash-not-delete", t.is_ok() && !r1.join("neu.txt").exists() && trashed, format!("{t:?} in trash {trashed}"));
        crate::workspace::remove_root(ed, &dir().join("ws2"));
        check("C4-remove-root", crate::workspace::roots().len() == 1, "");
        // ------------------------------------------------------------- 5. tab menu
        let m = crate::tabmenu::menu();
        let mut acts = Vec::new();
        collect(&m.upcast(), &mut acts);
        let need = [
            "win.tab-save", "win.tab-save-as", "win.tab-rename", "win.tab-trash", "win.tab-reload", "win.tab-toggle-readonly", "win.tab-copy-path",
            "win.tab-copy-filename", "win.tab-copy-directory", "win.tab-show-in-file-manager", "win.tab-move-to-other-view", "win.tab-clone-view",
            "win.tab-colour", "win.pin-tab", "win.tab-close", "win.tab-close-others", "win.close-left", "win.close-right", "win.close-unchanged",
            "win.reopen-closed",
        ];
        let missing: Vec<&&str> = need.iter().filter(|a| !acts.iter().any(|x| x == *a)).collect();
        let all_exist = need.iter().all(|a| ed.actions.lookup_action(a.trim_start_matches("win.")).is_some());
        check("C5-tab-menu-complete", missing.is_empty() && all_exist, format!("missing {missing:?}"));
        crate::tabmenu::set_colour(ed, &d, 3);
        let icon = ed.page_for(&d).and_then(|p| p.icon());
        let in_session = ed.build_session().map(|s| s.tabs.iter().any(|t| t.tab_colour == 3)).unwrap_or(false);
        check("C5-tab-colour", icon.is_some_and(|i| i.is::<gio::BytesIcon>()) && in_session, "");
        // rename from the tab: unsaved text stays
        let r = crate::tabmenu::rename(ed, &d, "c.txt");
        check("C5-tab-rename", r.is_ok() && d.path() == Some(r1.join("c.txt")) && d.is_modified(), format!("{r:?}"));
        // to the trash from the tab (asks; closes the tab)
        std::env::set_var("KLADDE_TEST_CHOOSE", "trash");
        *ed.menu_page.borrow_mut() = ed.page_for(&d);
        run(ed, "tab-trash");
        W::Ms(700)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let d = get("wsa");
        let gone = ed.doc_by_id(d.id).is_none() && !dir().join("ws1/c.txt").exists() && glib_trash_has("c.txt");
        check("C5-tab-trash-closes", gone, "");
        close_all(ed);
        // ---------------------------------------------------------- 6. document list
        let a = doc(ed, "eins\n", Eol::Lf);
        let b = doc(ed, "zwei\n", Eol::Lf);
        a.buffer.set_modified(true);
        put("la", &a);
        put("lb", &b);
        run(ed, "doc-list");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let page = ed.side_stack.visible_child_name().map(|s| s.to_string()).unwrap_or_default();
        check("C6-doc-list-in-sidebar", ed.split.shows_sidebar() && page == "documents", &page);
        let (view, sel, store) = crate::docpanel::list(ed);
        let n = store.n_items();
        check("C6-all-documents-listed", n as usize == ed.docs_in_tab_order().len() && view.columns().n_items() == 4, format!("{n}"));
        // several selected: close them
        sel.select_all();
        let chosen = crate::docpanel::selected(ed, &sel);
        for d in &chosen {
            d.buffer.set_modified(false);
        }
        crate::docpanel::close_docs(ed, &chosen);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("la"), get("lb"));
        check("C6-close-selected", ed.doc_by_id(a.id).is_none() && ed.doc_by_id(b.id).is_none(), "");
        run(ed, "windows-dialog");
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let title = ed.window.visible_dialog().map(|d| d.title().to_string()).unwrap_or_default();
        check("C6-windows-dialog", title == "Fenster", &title);
        close_all(ed);
        W::Ms(100)
    }));
    go(
        ed.clone(),
        s,
        Box::new(|_| {
            eprintln!("kladde-r19: done");
            crate::hold_screenshot(false);
        }),
    );
}

fn collect(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(a) = m.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()) {
            out.push(a);
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                collect(&sub, out);
            }
        }
    }
}

/// The trash of the isolated run holds a file of that name.
fn glib_trash_has(name: &str) -> bool {
    gtk::glib::user_data_dir().join("Trash/files").read_dir().is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with(name.trim_end_matches(".txt"))))
}
