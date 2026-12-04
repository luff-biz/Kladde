// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 12 (debug builds, KLADDE_SCREENSHOT_ROUND12):
//! run in the picture mode and print "kladde-r12: <name> PASS|FAIL …".

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;
use crate::multicursor as mc;
use crate::selection::Range;
use crate::tools::{BookmarkOp, Hash};
use crate::tools_ui::Tool;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r12: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn run(ed: &Rc<Editor>, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

/// Every action named in a menu model (sections and submenus too).
fn menu_actions(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(a) = m.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()) {
            out.push(a);
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                menu_actions(&sub, out);
            }
        }
    }
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

fn labels_below(w: &gtk::Widget, out: &mut Vec<String>) {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        out.push(l.label().to_string());
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        labels_below(&ch, out);
        c = ch.next_sibling();
    }
}

pub fn round12_checks(ed: &Rc<Editor>) {
    let d = ed.new_document();
    let v = d.view.clone();
    v.grab_focus();

    // ---- 0: every command of the table is a real action, the new ones are in menus
    let missing: Vec<&str> =
        crate::shortcuts::ACTIONS.iter().map(|(a, _, _)| *a).filter(|a| ed.actions.lookup_action(a).is_none()).collect();
    check("0-all-actions-exist", missing.is_empty(), format!("{missing:?}"));
    let mut in_menu = Vec::new();
    menu_actions(crate::menus::main_menu(0).upcast_ref(), &mut in_menu);
    let wanted = [
        "json-format", "json-minify", "json-check", "xml-format", "xml-minify", "xml-check", "base64-encode", "base64-decode",
        "base64url-encode", "base64url-decode", "url-encode", "url-decode", "hex-encode", "hex-decode", "hash-md5", "hash-sha1",
        "hash-sha256", "hash-sha512", "hash-files", "mark-dialog", "mark-next", "mark-previous", "copy-marked", "unmark-1",
        "bookmark-cut", "bookmark-copy", "bookmark-delete", "bookmark-paste", "bookmark-delete-unmarked", "bookmark-invert",
        "monitor", "summary", "sentencecase", "invertcase", "randomcase", "trim-both", "eol-to-space", "remove-unneeded-blanks",
        "select-find-next", "select-find-previous", "select-between-braces", "copy-filename", "copy-directory", "toggle-readonly",
        "insert-date-long", "insert-date-custom", "search-dotall",
    ];
    let mut search_menu = Vec::new();
    menu_actions(crate::menus::search_options_menu().upcast_ref(), &mut search_menu);
    in_menu.extend(search_menu);
    let not_in_menu: Vec<&str> = wanted.iter().copied().filter(|a| !in_menu.contains(&format!("win.{a}"))).collect();
    check("0-new-commands-in-menus", not_in_menu.is_empty(), format!("{not_in_menu:?}"));
    let mut tab = Vec::new();
    menu_actions(crate::menus::tab_menu().upcast_ref(), &mut tab);
    check(
        "7-tab-menu",
        ["win.tab-copy-filename", "win.tab-copy-directory", "win.tab-toggle-readonly"].iter().all(|a| tab.contains(&a.to_string())),
        format!("{tab:?}"),
    );
    check("0-mark-dialog-key", crate::shortcuts::accels_for(0, "mark-dialog") == ["<Ctrl>m"], "Ctrl+M opens Markieren");

    // ---- 1: context menu
    let mut ctx = Vec::new();
    if let Some(m) = v.extra_menu() {
        menu_actions(&m, &mut ctx);
    }
    let want_ctx = ["win.mark-1", "win.unmark-5", "win.clear-marks", "win.toggle-comment", "win.block-comment", "win.uppercase", "win.lowercase", "win.find", "win.mark-dialog"];
    check("1-context-menu", want_ctx.iter().all(|a| ctx.contains(&a.to_string())), format!("{} entries", ctx.len()));

    // ---- 2: tools on the document / the selection, one undo step
    let src = "{\"b\":1,\"a\":[1,2]}";
    d.set_initial_text(src);
    crate::tools_ui::apply(ed, &d, Tool::JsonFormat);
    let formatted = d.text();
    run(ed, "undo");
    check(
        "2-json-format-one-undo",
        formatted == "{\n    \"b\": 1,\n    \"a\": [\n        1,\n        2\n    ]\n}" && d.text() == src,
        format!("{formatted:?} -> undo {:?}", d.text()),
    );
    d.set_initial_text("x\n<a><b>t</b></a>\ny");
    d.buffer.select_range(&d.buffer.iter_at_offset(2), &d.buffer.iter_at_offset(18));
    crate::tools_ui::apply(ed, &d, Tool::XmlFormat);
    check("2-xml-format-selection", d.text() == "x\n<a>\n    <b>t</b>\n</a>\ny", format!("{:?}", d.text()));
    d.set_initial_text("Grüße");
    crate::tools_ui::apply(ed, &d, Tool::Base64Encode);
    let b64 = d.text();
    crate::tools_ui::apply(ed, &d, Tool::Base64Decode);
    check("2-base64-roundtrip", b64 == "R3LDvMOfZQ==" && d.text() == "Grüße", format!("{b64} -> {:?}", d.text()));
    d.set_initial_text("//79");
    let changed = crate::tools_ui::apply(ed, &d, Tool::Base64Decode);
    close_dialogs(ed);
    check("2-decode-not-utf8-unchanged", !changed && d.text() == "//79", format!("{:?}", d.text()));
    d.set_initial_text("@@@");
    let changed = crate::tools_ui::apply(ed, &d, Tool::HexDecode);
    close_dialogs(ed);
    check("2-decode-invalid-unchanged", !changed && d.text() == "@@@", String::new());
    d.set_initial_text("x\n{\"a\" 1}");
    d.buffer.select_range(&d.buffer.iter_at_offset(2), &d.buffer.end_iter());
    let sel_text = "{\"a\" 1}";
    let e = crate::tools::json_check(sel_text).unwrap_err();
    let place = crate::tools_ui::error_place(&d, 2, sel_text, &e);
    check("2-json-error-place-in-document", place == (2, 6), format!("{place:?} {e}"));
    // (since round 16 the text holds its real line endings: a CRLF file has "\r\n")
    d.set_initial_text("Grüße\r\nzwei");
    d.encoding.set(crate::textio::Enc::Windows1252);
    d.eol.set(crate::textio::Eol::CrLf);
    let (bytes, _) = crate::tools_ui::hash_bytes(&d).unwrap();
    let want = crate::textio::encode("Grüße\r\nzwei", crate::textio::Enc::Windows1252, false).unwrap();
    check("2-hash-uses-document-encoding", bytes == want && Hash::Md5.of(&bytes) == Hash::Md5.of(&want), format!("{} bytes", bytes.len()));
    d.encoding.set(crate::textio::Enc::Utf8);
    d.eol.set(crate::textio::Eol::Lf);
    crate::tools_ui::hash_text(ed, &d, Hash::Sha256);
    let shown = ed.window.visible_dialog().is_some_and(|dl| {
        let mut l = Vec::new();
        labels_below(dl.upcast_ref(), &mut l);
        l.iter().any(|t| *t == Hash::Sha256.of("Grüße\r\nzwei".as_bytes()))
    });
    close_dialogs(ed);
    check("2-hash-dialog", shown, "");

    // ---- 3: encodings
    let mut enc_items = Vec::new();
    menu_actions(crate::menus::encoding_menu().upcast_ref(), &mut enc_items);
    let n = enc_items.iter().filter(|a| *a == "win.encoding").count();
    check("3-encoding-menu-all", n == crate::textio::Enc::all().len() && n >= 39, format!("{n} encodings"));
    let cp1251 = crate::textio::Enc::from_id("windows-1251").unwrap();
    d.set_initial_text("Привет\nab日");
    d.encoding.set(cp1251);
    let err = d.disk_bytes().unwrap_err();
    check("3-save-unmappable-position", (err.line, err.column, err.ch) == (2, 3, '日'), err.to_string());
    d.encoding.set(crate::textio::Enc::Utf8);

    // ---- 4: mark dialog, bookmarks, style marks
    d.set_initial_text("abba otto\nfoo\nbar");
    let q = crate::markui::MarkQuery {
        find: r"(\w)\1".into(),
        mode: crate::searchcore::Mode::Regex,
        bookmark: true,
        purge: true,
        ..Default::default()
    };
    let n = crate::markui::mark_all(&d, &q).unwrap_or(0);
    let bms = d.bookmark_lines();
    check("4-mark-regex-backref", n == 3 && bms == vec![0, 1] && d.marked_text() == "bb\ntt\noo\n", format!("n={n} bookmarks={bms:?} {:?}", d.marked_text()));
    d.buffer.place_cursor(&d.buffer.start_iter());
    run(ed, "mark-next");
    let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
    check("1-mark-next", sel == Some((1, 3)), format!("{sel:?}"));
    run(ed, "copy-marked");
    d.clear_find_marks();
    d.buffer.select_range(&d.buffer.iter_at_offset(10), &d.buffer.iter_at_offset(13));
    run(ed, "mark-2");
    let two = d.mark_ranges().len();
    run(ed, "unmark-2");
    check("1-unmark-style", two == 1 && d.mark_ranges().is_empty(), format!("{two}"));
    // recorded as ONE macro step
    ed.recorder.borrow_mut().start();
    ed.recorder.borrow_mut().begin_command(Some(crate::macro_rec::Step::new(q.op())));
    ed.recorder.borrow_mut().end_command();
    ed.recorder.borrow_mut().stop();
    let rec = ed.recorder.borrow().steps().to_vec();
    check("4-mark-is-macro-step", matches!(rec.as_slice(), [s] if crate::markui::MarkQuery::from_op(&s.op) == Some(q.clone())), format!("{} steps", rec.len()));
    d.set_initial_text("a\nb\nc\nd");
    d.clear_bookmarks();
    d.toggle_bookmark(1);
    d.toggle_bookmark(3);
    crate::markui::bookmark_command(ed, &d, BookmarkOp::Delete, "");
    let after_delete = d.text();
    run(ed, "undo");
    check("4-bookmark-delete-one-undo", after_delete == "a\nc" && d.text() == "a\nb\nc\nd", format!("{after_delete:?} -> {:?}", d.text()));
    d.clear_bookmarks();
    d.toggle_bookmark(1);
    d.toggle_bookmark(3);
    crate::markui::bookmark_command(ed, &d, BookmarkOp::DeleteUnmarked, "");
    check("4-delete-unmarked", d.text() == "b\nd" && d.bookmark_lines() == vec![0, 1], format!("{:?} {:?}", d.text(), d.bookmark_lines()));
    crate::markui::bookmark_command(ed, &d, BookmarkOp::Invert, "");
    check("4-bookmark-invert", d.bookmark_lines().is_empty(), format!("{:?}", d.bookmark_lines()));
    d.toggle_bookmark(0);
    crate::markui::bookmark_command(ed, &d, BookmarkOp::Paste, "X");
    check("4-bookmark-paste", d.text() == "X\nd", format!("{:?}", d.text()));
    // the document search with "." finding line breaks (same PCRE2 option)
    d.set_initial_text("x a\nb y");
    d.buffer.place_cursor(&d.buffer.start_iter());
    crate::actions::set_search_state(ed, "a.b", true, true, false, false, true);
    let found = ed.find(true, false);
    let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
    crate::actions::set_search_state(ed, "", false, false, false, false, false);
    check("4-dotall-in-document", found && sel == Some((2, 5)), format!("{sel:?}"));

    // ---- 5: Gehe zu with offsets
    // a CRLF text (the text holds "\r\n"): byte 5 and character 5 are "d", like line 2, column 2
    d.set_initial_text("ab\r\ncd");
    d.eol.set(crate::textio::Eol::CrLf);
    let by_byte = crate::actions_extra::goto_target(&d, "5", 2).map(|i| i.offset());
    let by_char = crate::actions_extra::goto_target(&d, "5", 1).map(|i| i.offset());
    let by_line = crate::actions_extra::goto_target(&d, "2:2", 0).map(|i| i.offset());
    d.eol.set(crate::textio::Eol::Lf);
    check("5-goto-offsets", by_byte == Some(5) && by_char == Some(5) && by_line == Some(5), format!("byte={by_byte:?} char={by_char:?} line={by_line:?}"));

    // ---- 7: smaller commands
    d.set_initial_text("hello WORLD. foo");
    d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
    run(ed, "sentencecase");
    let sentence = d.text();
    run(ed, "invertcase");
    check("7-case", sentence == "Hello world. Foo" && d.text() == "hELLO WORLD. fOO", format!("{sentence:?} {:?}", d.text()));
    d.set_initial_text("  a  \n\n\tb ");
    run(ed, "trim-both");
    let trimmed = d.text();
    d.set_initial_text("  a  \n\n\tb ");
    run(ed, "remove-unneeded-blanks");
    check("7-blanks", trimmed == "a\n\nb" && d.text() == "a b", format!("{trimmed:?} {:?}", d.text()));
    d.set_initial_text("f(a, [b, c])");
    d.buffer.place_cursor(&d.buffer.iter_at_offset(7));
    run(ed, "select-between-braces");
    let sel = d.buffer.selection_bounds().map(|(a, b)| d.buffer.text(&a, &b, true).to_string());
    check("7-select-between-braces", sel.as_deref() == Some("b, c"), format!("{sel:?}"));
    d.set_initial_text("foo bar foo");
    d.buffer.place_cursor(&d.buffer.iter_at_offset(1));
    run(ed, "select-find-next");
    let sel = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
    run(ed, "select-find-previous");
    let back = d.buffer.selection_bounds().map(|(a, b)| (a.offset(), b.offset()));
    check("7-select-find", sel == Some((8, 11)) && back == Some((0, 3)), format!("next={sel:?} prev={back:?}"));
    crate::actions::set_search_state(ed, "", false, false, false, false, false);
    d.set_initial_text("");
    run(ed, "insert-date-long");
    let long = d.text();
    d.set_initial_text("");
    ed.settings.borrow_mut().date_format = "[%Y]".into();
    run(ed, "insert-date-custom");
    check("7-dates", long.len() > 12 && d.text().starts_with("[20") && d.text().len() == 6, format!("{long:?} {:?}", d.text()));
    // read-only per tab: typing, commands and MCP refuse
    d.set_initial_text("fest");
    run(ed, "toggle-readonly");
    let by_edit = d.edit(crate::macro_rec::Origin::Command, |b| b.insert_at_cursor("x")).is_err();
    let by_mcp = ed.mcp_simple("set_document_text", &serde_json::json!({ "document_id": d.id, "text": "neu" }));
    let icon = ed.page_for(&d).and_then(|p| p.icon()).is_some();
    let typing = d.view.is_editable();
    run(ed, "toggle-readonly");
    check(
        "7-readonly",
        by_edit && by_mcp.as_ref().is_err_and(|e| e.contains("read-only")) && icon && !typing && d.text() == "fest" && d.can_edit(),
        format!("edit_refused={by_edit} mcp={by_mcp:?} icon={icon} typing={typing}"),
    );
    // summary
    d.set_initial_text("eins zwei\ndrei");
    let rows = crate::actions_extra::summary_rows(&d);
    let get = |k: &str| rows.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    check("7-summary", get("Zeilen") == "2" && get("Wörter") == "3" && get("Zeichen").starts_with("14") && get("Größe beim Speichern").starts_with("14 Bytes"), format!("{rows:?}"));
    // tabs in the command palette
    crate::shortcuts::command_palette(ed);
    let mut labels = Vec::new();
    if let Some(dl) = ed.window.visible_dialog() {
        labels_below(dl.upcast_ref(), &mut labels);
    }
    close_dialogs(ed);
    check("7-palette-has-tabs", labels.iter().any(|l| *l == d.title()) && labels.iter().any(|l| l.starts_with("Tab ·")), format!("{} labels", labels.len()));

    // ---- 8: overwrite mode (macro with one cursor, input method with several)
    d.set_initial_text("xyz");
    d.buffer.place_cursor(&d.buffer.start_iter());
    v.set_overwrite(true);
    ed.recorder.borrow_mut().start();
    mc::emit_commit(&v, "Q");
    ed.recorder.borrow_mut().stop();
    let typed = d.text();
    d.set_initial_text("xyz");
    d.buffer.place_cursor(&d.buffer.start_iter());
    v.set_overwrite(false);
    run(ed, "macro-play");
    check("8-overwrite-macro", typed == "Qyz" && d.text() == "Qyz", format!("typed={typed:?} played={:?} steps={:?}", d.text(), ed.recorder.borrow().steps().iter().map(|s| format!("{:?}", s.op)).collect::<Vec<_>>()));
    d.set_initial_text("abc\nabc");
    v.set_overwrite(true);
    mc::set_ranges(&v, &d, vec![Range::caret(0), Range::caret(4)], 0);
    mc::emit_commit(&v, "XY");
    // queue: a key never passes one that is still waiting
    let order = Rc::new(std::cell::RefCell::new(Vec::new()));
    mc::ime_key_taken(false);
    let o1 = order.clone();
    mc::run_after_commit(move || o1.borrow_mut().push(1));
    mc::ime_forget_pending();
    let o2 = order.clone();
    mc::run_after_commit(move || o2.borrow_mut().push(2));
    let waiting = mc::waiting_keys();
    mc::ime_done();
    check("8-queue-order", waiting == 2 && *order.borrow() == vec![1, 2], format!("waiting={waiting} order={:?}", order.borrow()));

    let (ed3, d3, v3) = (ed.clone(), d.clone(), v.clone());
    glib::timeout_add_local_once(Duration::from_millis(200), move || {
        check("8-multi-overwrite-ime-like-gtk", d3.text() == "XYbc\nXYbc", format!("{:?}", d3.text()));
        v3.set_overwrite(false);
        mc::clear(&v3);
        later_checks(&ed3);
    });
}

/// The checks that need files and time (encoding guess, monitoring).
fn later_checks(ed: &Rc<Editor>) {
    let dir = std::env::temp_dir().join(format!("kladde-r12-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    // a Shift_JIS file without BOM: guessed, shown as "(erkannt)"
    let sj = crate::textio::Enc::from_id("Shift_JIS").unwrap();
    let jp = "日本語のテキストです。これはテストの文章で、文字コードの自動判別を確かめます。";
    let sj_path = dir.join("japanisch.txt");
    let _ = std::fs::write(&sj_path, crate::textio::encode(jp, sj, false).unwrap());
    let ed2 = ed.clone();
    let dir2 = dir.clone();
    ed.open_file(gio::File::for_path(&sj_path), move |r| {
        match r {
            Ok(d) => {
                ed2.select_doc(&d);
                ed2.update_status();
                let label = ed2.st_encoding.label().map(|l| l.to_string()).unwrap_or_default();
                check("3-guess-shift-jis", d.encoding.get() == sj && d.enc_guessed.get() && label.contains("(erkannt)") && d.text() == jp, label);
            }
            Err(e) => check("3-guess-shift-jis", false, e),
        }
        monitor_checks(&ed2, &dir2);
    });
}

/// Monitoring a growing and a rotated file.
fn monitor_checks(ed: &Rc<Editor>, dir: &std::path::Path) {
    let log = dir.join("tail.log");
    let _ = std::fs::write(&log, "one\n");
    let ed2 = ed.clone();
    let log2 = log.clone();
    ed.open_file(gio::File::for_path(&log), move |r| {
        let Ok(d) = r else {
            check("6-monitor", false, "not opened");
            return;
        };
        ed2.select_doc(&d);
        run(&ed2, "monitor");
        let icon = ed2.page_for(&d).and_then(|p| p.icon()).and_then(|i| gio::prelude::IconExt::to_string(&i)).map(|s| s.to_string()).unwrap_or_default();
        // copy the file name (tab menu command)
        run(&ed2, "copy-filename");
        // read right away: an unfocused window may lose the Wayland selection later
        ed2.window.clipboard().read_text_async(None::<&gio::Cancellable>, move |r| {
            let t = r.ok().flatten().map(|s| s.to_string()).unwrap_or_default();
            check("7-copy-filename", t == "tail.log", t);
        });
        let (ed3, d3, log3) = (ed2.clone(), d.clone(), log2.clone());
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log3) {
                let _ = f.write_all("two ü\n".as_bytes());
            }
            let (ed4, d4, log4) = (ed3.clone(), d3.clone(), log3.clone());
            glib::timeout_add_local_once(Duration::from_millis(1600), move || {
                let grown = d4.text();
                let ro = !d4.can_edit() && !d4.view.is_editable();
                let undo = d4.buffer.can_undo();
                check("6-monitor-append", grown == "one\ntwo ü\n" && ro && !undo && icon.contains("view-reveal"), format!("{grown:?} readonly={ro} undo={undo} icon={icon}"));
                // log rotation: shorter file → loaded again
                let _ = std::fs::write(&log4, "new\n");
                let (ed5, d5) = (ed4.clone(), d4.clone());
                glib::timeout_add_local_once(Duration::from_millis(1600), move || {
                    let rotated = d5.text();
                    let at_end = d5.cursor_iter().is_end();
                    run(&ed5, "monitor");
                    check("6-monitor-rotation", rotated == "new\n" && at_end && !d5.monitoring.get() && d5.can_edit(), format!("{rotated:?} at_end={at_end}"));
                    let _ = ed5;
                    eprintln!("kladde-r12: done");
                });
            });
        });
    });
}
