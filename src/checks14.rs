// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 14 (data-safety audit) in the picture mode
//! (debug builds, KLADDE_SCREENSHOT_ROUND14; run inside tools/isolated.sh).
//! KLADDE_R14_NUL=mcp|tool runs only the NUL check (it may end the process).

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::document::Document;
use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r14: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn after(ms: u64, f: impl FnOnce() + 'static) {
    glib::timeout_add_local_once(Duration::from_millis(ms), f);
}

fn run(ed: &Rc<Editor>, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r14");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn open(ed: &Rc<Editor>, path: &std::path::Path, then: impl FnOnce(Rc<Document>) + 'static) {
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(path), move |r| match r {
        Ok(d) => {
            ed2.select_doc(&d);
            then(d)
        }
        Err(e) => check("open", false, e),
    });
}

pub fn round14_checks(ed: &Rc<Editor>) {
    if let Ok(which) = std::env::var("KLADDE_R14_NUL") {
        nul_checks(ed, &which);
        return;
    }
    // ---- 13: read-only per tab is part of the session
    let d = ed.new_document();
    d.set_initial_text("fest");
    d.buffer.set_modified(true);
    run(ed, "toggle-readonly");
    let json = ed.build_session().map(|s| serde_json::to_string(&s).unwrap_or_default()).unwrap_or_default();
    check("13-readonly-in-session", json.contains("\"readonly\":true"), "");
    run(ed, "toggle-readonly");

    // ---- 8: bookmark lines
    d.set_initial_text("a\nb\nc");
    d.clear_bookmarks();
    d.toggle_bookmark(1);
    d.toggle_bookmark(2);
    crate::markui::bookmark_command(ed, &d, crate::tools::BookmarkOp::Delete, "");
    check("8-delete-last-two-lines", d.text() == "a", format!("{:?}", d.text()));
    d.set_initial_text("a\nb\nc");
    d.clear_bookmarks();
    d.toggle_bookmark(1);
    crate::markui::bookmark_command(ed, &d, crate::tools::BookmarkOp::Paste, "X\r\nY\rZ\r\n");
    check("8-paste-normalizes-crlf", d.text() == "a\nX\nY\nZ\nc", format!("{:?}", d.text()));
    d.set_initial_text("a\nb\nc");
    d.clear_bookmarks();
    d.toggle_bookmark(1);
    crate::markui::bookmark_command(ed, &d, crate::tools::BookmarkOp::Paste, "");
    check("8-empty-clipboard-changes-nothing", d.text() == "a\nb\nc", format!("{:?}", d.text()));

    // ---- 5: a file with mixed line endings and a lone CR is saved unchanged
    let mixed = dir().join("gemischt.txt");
    let original: &[u8] = b"a\r\nb\nc\rd\r\ne";
    let _ = std::fs::write(&mixed, original);
    let ed5 = ed.clone();
    let mixed2 = mixed.clone();
    open(ed, &mixed, move |d| {
        let marks: Vec<()> = Vec::new();
        d.buffer.insert(&mut d.buffer.end_iter(), "\nneu");
        let ed6 = ed5.clone();
        let m3 = mixed2.clone();
        let d2 = d.clone();
        ed5.save_doc(&d, move |ok| {
            let back = std::fs::read(&m3).unwrap_or_default();
            check("5-mixed-eol-saved-unchanged", ok && back == b"a\r\nb\nc\rd\r\ne\r\nneu", format!("ok={ok} {:?} marks={marks:?}", String::from_utf8_lossy(&back)));
            // the EOL command makes all endings the same
            ed6.set_eol(&d2, crate::textio::Eol::Lf);
            let all = d2.disk_bytes().map(|b| b == b"a\nb\nc\nd\ne\nneu").unwrap_or(false);
            check("5-eol-command-unifies", all, "");
            d2.buffer.set_modified(false);
        });
    });

    // ---- 4: unmappable characters in a GUESSED encoding: UTF-8 is not the suggestion
    let p = dir().join("geschaetzt.txt");
    let _ = std::fs::write(&p, crate::textio::encode("Grüße aus Köln", crate::textio::Enc::Windows1252, false).unwrap());
    let ed2 = ed.clone();
    open(ed, &p, move |d| {
        d.buffer.insert(&mut d.buffer.end_iter(), " 日本");
        let guessed = d.enc_guessed.get();
        ed2.save_doc(&d, |_| {});
        let dl = ed2.window.visible_dialog().and_downcast::<adw::AlertDialog>();
        let (utf8, reload, body) = dl
            .as_ref()
            .map(|a| (a.response_appearance("utf8"), a.has_response("reload"), a.body().to_string()))
            .unwrap_or((adw::ResponseAppearance::Default, false, String::new()));
        check(
            "4-guessed-encoding-dialog",
            guessed && utf8 != adw::ResponseAppearance::Suggested && reload && body.contains("nur geschätzt"),
            format!("guessed={guessed} utf8={utf8:?} reload={reload} {body:?}"),
        );
        while let Some(x) = ed2.window.visible_dialog() {
            x.force_close();
        }
        d.buffer.set_modified(false);
        monitor_checks(&ed2);
    });
}

/// 2 and 10: monitoring.
fn monitor_checks(ed: &Rc<Editor>) {
    let p = dir().join("config.ini");
    let _ = std::fs::write(&p, "a=1\n");
    let ed2 = ed.clone();
    let p2 = p.clone();
    open(ed, &p, move |d| {
        run(&ed2, "monitor");
        after(600, move || {
            // T7: replaced by rename (new inode), bigger than before
            let tmp = p2.with_extension("tmp");
            let _ = std::fs::write(&tmp, "b=2\nc=3\n");
            let _ = std::fs::rename(&tmp, &p2);
            let (ed3, d3, p3) = (ed2.clone(), d.clone(), p2.clone());
            after(2500, move || {
                check("2-T7-rename-reloads", d3.text() == "b=2\nc=3\n", format!("{:?}", d3.text()));
                // T3: shortened and rewritten bigger in place (same inode)
                let _ = std::fs::write(&p3, "XXXXXXXXXX\nmore\n");
                let (ed4, d4, p4) = (ed3.clone(), d3.clone(), p3.clone());
                after(2500, move || {
                    check("2-T3-rewrite-reloads", d4.text() == "XXXXXXXXXX\nmore\n", format!("{:?}", d4.text()));
                    // 10: a NUL in the appended part
                    {
                        use std::io::Write;
                        let mut f = std::fs::OpenOptions::new().append(true).open(&p4).unwrap();
                        let _ = f.write_all(b"n\0l\n");
                    }
                    let (ed5, d5, p5) = (ed4.clone(), d4.clone(), p4.clone());
                    after(2500, move || {
                        {
                            use std::io::Write;
                            let mut f = std::fs::OpenOptions::new().append(true).open(&p5).unwrap();
                            let _ = f.write_all(b"danach\r\n");
                        }
                        let (ed6, d6, p6) = (ed5.clone(), d5.clone(), p5.clone());
                        after(2500, move || {
                            let t = d6.text();
                            check("10-nul-does-not-block", t.contains("danach") && t.contains('n') && !t.contains('\0'), format!("{t:?}"));
                            let bytes = d6.disk_bytes().map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
                            check("10-appended-eol-kept", bytes.contains("danach\r\n"), format!("{bytes:?}"));
                            // 2: after monitoring stops, a held-back CR means the stamp is not "everything"
                            let _ = std::fs::write(&p6, "ende\r");
                            let (ed7, d7, p7) = (ed6.clone(), d6.clone(), p6.clone());
                            after(2500, move || {
                                let shown = d7.text();
                                run(&ed7, "monitor");
                                let file = gio::File::for_path(&p7);
                                let d8 = d7.clone();
                                glib::spawn_future_local(async move {
                                    let probe = crate::document::probe(&file).await;
                                    let differs = d8.differs_from(&probe);
                                    check("10-last-cr-shown", shown == "ende\r", format!("{shown:?}"));
                                    check("2-stamp-matches-content-after-stop", shown == "ende\r" || differs, format!("shown={shown:?} differs={differs}"));
                                    held_back_stamp(&ed7, &p7);
                                });
                            });
                        });
                    });
                });
            });
        });
    });
}

/// 2: half a character held back at the end; after "Überwachen aus" the
/// file differs from the tab (saving warns like for a file changed by others).
fn held_back_stamp(ed: &Rc<Editor>, p: &std::path::Path) {
    let _ = std::fs::write(p, b"abc\xc3");
    let Some(d) = ed.current() else { return };
    run(ed, "monitor");
    let (ed2, p2) = (ed.clone(), p.to_path_buf());
    after(2500, move || {
        let shown = d.text();
        run(&ed2, "monitor");
        let file = gio::File::for_path(&p2);
        glib::spawn_future_local(async move {
            let probe = crate::document::probe(&file).await;
            let differs = d.differs_from(&probe);
            check("2-held-back-bytes-differ-after-stop", shown == "abc" && differs, format!("shown={shown:?} differs={differs}"));
            search_limit(&ed2);
        });
    });
}

/// 6: PCRE2 gives up – the search bar and "Alle finden" say so.
fn search_limit(ed: &Rc<Editor>) {
    let d = ed.new_document();
    d.set_initial_text(&format!("{}c aab\n", "a".repeat(40)));
    d.buffer.place_cursor(&d.buffer.start_iter());
    crate::actions::set_search_state(ed, "(a+)+b", true, true, false, false, false);
    ed.find(true, false);
    ed.update_search_info();
    let bar = ed.search_info.label().to_string();
    ed.find_all(false);
    let ed2 = ed.clone();
    after(1500, move || {
        let all = ed2.results.info.label().to_string();
        check("6-search-bar-says-too-complex", bar.contains("zu aufwendig"), &bar);
        check("6-find-all-says-too-complex", all.contains("zu aufwendig") && all.contains("Zeile"), &all);
        crate::actions::set_search_state(&ed2, "", false, false, false, false, false);
        eprintln!("kladde-r14: done");
    });
}

/// 3: NUL never reaches the buffer (tools, MCP); the text stays.
fn nul_checks(ed: &Rc<Editor>, which: &str) {
    let d = ed.new_document();
    if which == "mcp" {
        d.set_initial_text("bleibt");
        let r = ed.mcp_simple("set_document_text", &serde_json::json!({ "document_id": d.id, "text": "a\u{0}b" }));
        check("3-mcp-nul-refused", r.is_err() && d.text() == "bleibt", format!("{r:?} {:?}", d.text()));
    } else {
        d.set_initial_text("x 00 y");
        d.buffer.select_range(&d.buffer.iter_at_offset(2), &d.buffer.iter_at_offset(4));
        let changed = crate::tools_ui::apply(ed, &d, crate::tools_ui::Tool::HexDecode);
        while let Some(x) = ed.window.visible_dialog() {
            x.force_close();
        }
        check("3-tool-nul-refused", !changed && d.text() == "x 00 y", format!("{:?}", d.text()));
    }
    eprintln!("kladde-r14: done");
}
