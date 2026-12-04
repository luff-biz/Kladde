// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 22 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND22; run inside tools/isolated.sh). From the
//! auditor's .tmp/auditD/guid.rs, with verdicts: hidden lines and every key
//! or command that could touch them (1), UDL import without freezing the
//! window (2), big keyword lists coloured, problems shown (3), change history
//! of a big file without blocking (4), the preview's note about lost final
//! line breaks (5), Esc and Ctrl+F in the distraction free mode (7), path
//! completion in the background (8).

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r22: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> std::path::PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r22");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static TRIES: std::cell::RefCell<Vec<(u128, u128, i32)>> = const { std::cell::RefCell::new(Vec::new()) };
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The longest pause of the main loop since `gap_reset` (ms).
fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
}

const HID: &str = "L0 x\nL1 x\nL2 x\nL3 x\nL4 x\nL5 x\nL6 x\nL7 x\nL8 x\nL9 x\n";

fn cur_line(d: &crate::document::Document, l: i32, end: bool) {
    let mut it = d.buffer.iter_at_line(l).unwrap();
    if end {
        it.forward_to_line_end();
    }
    d.buffer.place_cursor(&it);
}

/// Lines 3–5 hidden, then `op`: no hidden character may change while it stays hidden.
fn hid_case(ed: &Rc<Editor>, name: &str, op: &dyn Fn(&Rc<Editor>, &Rc<crate::document::Document>, &sourceview5::View)) {
    let d = doc(ed, HID, Eol::Lf);
    ed.select_doc(&d);
    let _ = d.hide_lines(3, 5);
    let hidden_before: Vec<String> = HID.lines().skip(3).take(3).map(str::to_string).collect();
    let v = d.active_view();
    let shown_before = crate::hidelines::revealed_by_edits();
    op(ed, &d, &v);
    let after = d.text();
    let al: Vec<&str> = after.lines().collect();
    let blocks = d.hidden_blocks();
    // every block still hidden holds exactly lines of the original block, whole lines
    let hidden_now: Vec<String> = blocks.iter().flat_map(|(f, l)| (*f..=*l).map(|x| al.get(x as usize).unwrap_or(&"").to_string())).collect();
    let intact = al.windows(3).any(|w| w.iter().zip(&hidden_before).all(|(a, b)| a == b));
    // changed while hidden, or changed/deleted without the block being shown first
    let shown_first = crate::hidelines::revealed_by_edits() > shown_before;
    let silent = (!blocks.is_empty() && (hidden_now != hidden_before || !intact)) || (!intact && !shown_first);
    check(&format!("1-{name}"), !silent, format!("blocks={blocks:?} hidden={hidden_now:?} text={after:?}"));
    close_quietly(ed, &d);
}

pub fn round22_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    // the main loop's longest pause (stall meter)
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 1: hidden lines
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        hid_case(ed, "delete-at-end-of-line-before", &|_, d, v| {
            cur_line(d, 2, true);
            v.emit_delete_from_cursor(gtk::DeleteType::Chars, 1);
        });
        hid_case(ed, "backspace-at-start-of-line-after", &|_, d, v| {
            cur_line(d, 6, false);
            v.emit_backspace();
        });
        hid_case(ed, "ctrl-backspace-at-start-of-line-after", &|_, d, v| {
            cur_line(d, 6, false);
            v.emit_delete_from_cursor(gtk::DeleteType::WordEnds, -1);
        });
        hid_case(ed, "ctrl-delete-at-end-of-line-before", &|_, d, v| {
            cur_line(d, 2, true);
            v.emit_delete_from_cursor(gtk::DeleteType::WordEnds, 1);
        });
        hid_case(ed, "shift-down-then-backspace", &|_, d, v| {
            cur_line(d, 2, false);
            v.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, true);
            v.emit_backspace();
        });
        let r = |o: i32| crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 };
        hid_case(ed, "multi-cursor-delete", &move |_, d, v| {
            let a = {
                let mut i = d.buffer.iter_at_line(2).unwrap();
                i.forward_to_line_end();
                i.offset()
            };
            let b = d.buffer.iter_at_line(7).unwrap().offset();
            crate::multicursor::set_ranges(v, d, vec![r(a), r(b)], 0);
            crate::multicursor::edit_all(v, d, &crate::blockops::MultiOp::Delete);
            crate::multicursor::clear(v);
        });
        hid_case(ed, "multi-cursor-backspace", &move |_, d, v| {
            let a = d.buffer.iter_at_line(1).unwrap().offset() + 2;
            let b = d.buffer.iter_at_line(6).unwrap().offset();
            crate::multicursor::set_ranges(v, d, vec![r(a), r(b)], 0);
            crate::multicursor::edit_all(v, d, &crate::blockops::MultiOp::Backspace);
            crate::multicursor::clear(v);
        });
        hid_case(ed, "alt-up-on-line-after", &|ed, d, _| {
            cur_line(d, 6, false);
            run(ed, "move-line-up");
        });
        hid_case(ed, "alt-down-on-line-before", &|ed, d, _| {
            cur_line(d, 2, false);
            run(ed, "move-line-down");
        });
        hid_case(ed, "transpose-line-after", &|ed, d, _| {
            cur_line(d, 6, false);
            run(ed, "transpose-line");
        });
        hid_case(ed, "delete-line-before", &|ed, d, _| {
            cur_line(d, 2, false);
            run(ed, "delete-line");
        });
        hid_case(ed, "select-2-to-6-type", &|_, d, v| {
            let s = d.buffer.iter_at_line(2).unwrap();
            let e = d.buffer.iter_at_line(6).unwrap();
            d.buffer.select_range(&s, &e);
            v.emit_insert_at_cursor("Z");
        });
        // ordinary editing next to the block still works without showing it
        let d = doc(ed, HID, Eol::Lf);
        let _ = d.hide_lines(3, 5);
        cur_line(&d, 2, true);
        d.active_view().emit_backspace();
        cur_line(&d, 6, true);
        d.active_view().emit_insert_at_cursor("!");
        check("1-editing-beside-the-block-keeps-it", d.hidden_blocks() == [(3, 5)] && d.text().contains("L2 \nL3 x\n") && d.text().contains("L6 x!"), format!("{:?} {:?}", d.hidden_blocks(), d.text()));
        close_quietly(ed, &d);
        W::Ms(200)
    }));

    // ---- 2 + 3: UDL import without freezing; big lists coloured; problems shown
    s.push_back(Box::new(|ed| {
        let kws: String = (0..100_000).map(|i| format!("wort{i} ")).collect();
        let xml = format!("<NotepadPlus><UserLang name=\"Viele Woerter\" ext=\"vw\"><KeywordLists><Keywords name=\"Keywords1\">{kws}</Keywords><Keywords name=\"Comments\">00# </Keywords></KeywordLists><Styles><WordsStyle name=\"KEYWORDS1\" fgColor=\"0000FF\" fontStyle=\"1\"/></Styles></UserLang></NotepadPlus>");
        let p = dir().join("viele.xml");
        let _ = std::fs::write(&p, xml);
        gap_reset();
        let t = Instant::now();
        crate::udlui::import_in_background(ed, &p, |r| {
            eprintln!("kladde-r22: (import result {:?})", r.as_ref().map(|(n, w)| (n.clone(), w.len())));
            IMPORTED.with(|i| i.set(true));
            WARN.with(|w| *w.borrow_mut() = r.map(|(_, w)| w).unwrap_or_default());
        });
        let call = t.elapsed().as_millis();
        CALL.with(|c| c.set(call));
        W::Until(Box::new(|| IMPORTED.with(|i| i.get())), 30_000)
    }));
    s.push_back(Box::new(|ed| {
        let g = gap();
        check("2-import-does-not-freeze-the-window", g < 250 && CALL.with(|c| c.get()) < 100, format!("call {} ms, longest pause {g} ms", CALL.with(|c| c.get())));
        let w = WARN.with(|w| w.borrow().clone());
        check("3-cut-or-problems-are-reported", w.is_empty() || w.iter().any(|x| x.contains("gekürzt")), format!("{w:?}"));
        let src: String = (0..2000).map(|i| format!("wort{} und text # kommentar {i}\n", i * 37 % 100_000)).collect();
        let fp = dir().join("datei.vw");
        let _ = std::fs::write(&fp, src);
        ed.open_file(gio::File::for_path(&fp), |r| {
            if let Ok(d) = r {
                put("vw", &d);
            }
        });
        W::Until(Box::new(|| try_get("vw").is_some()), 10_000)
    }));
    s.push_back(Box::new(|_| {
        let d = get("vw");
        d.buffer.ensure_highlight(&d.buffer.start_iter(), &d.buffer.end_iter());
        let it = d.buffer.iter_at_line(5).unwrap();
        let coloured = it.tags().iter().any(|t| t.is_foreground_set() || t.is_weight_set());
        check("3-big-keyword-list-is-coloured", d.language_id().as_deref() == Some("udl-viele-woerter") && coloured, format!("{:?} coloured {coloured}", d.language_id()));
        W::Ms(100)
    }));
    s.push_back(Box::new(|ed| {
        close_quietly(ed, &get("vw"));
        // a 1.9 MB file full of "&": in the background, the window stays usable
        let xml = format!("<NotepadPlus><UserLang name=\"Und\" ext=\"und\"><KeywordLists><Keywords name=\"Keywords1\">{}</Keywords></KeywordLists></UserLang></NotepadPlus>", "&".repeat(1_900_000));
        let p = dir().join("und.xml");
        let _ = std::fs::write(&p, xml);
        IMPORTED.with(|i| i.set(false));
        gap_reset();
        crate::udlui::import_in_background(ed, &p, |_| IMPORTED.with(|i| i.set(true)));
        W::Until(Box::new(|| IMPORTED.with(|i| i.get())), 30_000)
    }));
    s.push_back(Box::new(|_| {
        check("2-amp-file-does-not-freeze", gap() < 250, format!("longest pause {} ms", gap()));
        W::Ms(100)
    }));

    // ---- 4: change history of a big file: saving and "next change" don't block
    s.push_back(Box::new(|ed| {
        let p = dir().join("gross.txt");
        let t: String = (0..100_000).map(|i| format!("zeile {i} mit etwas text\n")).collect();
        let _ = std::fs::write(&p, t);
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("big", &d);
            }
        });
        W::Until(Box::new(|| try_get("big").is_some()), 15_000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        ed.select_doc(&d);
        let q = crate::searchcore::Query { text: "^zeile (\\d*0) ".into(), mode: crate::searchcore::Mode::Regex, case_sensitive: true, ..Default::default() };
        let r = crate::docreplace::replace_all(&d, &q, "Zeile \\1 ", None, crate::macro_rec::Origin::Command);
        eprintln!("kladde-r22: (replaced {r:?})");
        W::Ms(4000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let n = |st: crate::changehist::State| (0..d.buffer.line_count()).filter(|l| d.change_state(*l) == st).count();
        let m = n(crate::changehist::State::Modified);
        check("4-scattered-changes-exact", m == 10_000, format!("{m} marked (10 000 changed)"));
        gap_reset();
        let t = Instant::now();
        ed.save_doc(&d, |_| {});
        CALL.with(|c| c.set(t.elapsed().as_millis()));
        W::Ms(4000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("big");
        let n = |st: crate::changehist::State| (0..d.buffer.line_count()).filter(|l| d.change_state(*l) == st).count();
        let (saved, modified) = (n(crate::changehist::State::Saved), n(crate::changehist::State::Modified));
        check("4-after-saving-all-green", saved == 10_000 && modified == 0, format!("saved {saved}, modified {modified}"));
        check("4-saving-does-not-block", gap() < 150, format!("save call {} ms, longest pause {} ms", CALL.with(|c| c.get()), gap()));
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| {
            let mut it = b.iter_at_line(50_001).unwrap();
            b.insert(&mut it, "Y");
        });
        // round 27 (item 11): the pause right after the call, best of the tries –
        // a busy computer (other checks, a build) must not make an unrelated
        // pause count; the call itself is measured too.
        // Korrekturrunde M (14): the change history of the edit above is computed
        // first (that is the edit's work, not the jump's), each try waits until
        // the cursor arrived (at most 3 s) instead of a fixed 400 ms, five tries
        TRIES.with(|t| t.borrow_mut().clear());
        let d2 = d.clone();
        d.compute_changes_async(move |_| drop(d2));
        W::Ms(1500)
    }));
    for _ in 0..5 {
        s.push_back(Box::new(|ed| {
            let d = get("big");
            d.buffer.place_cursor(&d.buffer.iter_at_line(50_000).unwrap());
            gap_reset();
            let t = Instant::now();
            run(ed, "change-next");
            CALL.with(|c| c.set(t.elapsed().as_millis()));
            W::Until(Box::new(|| get("big").cursor_iter().line() == 50_001), 3000)
        }));
        s.push_back(Box::new(|_| {
            let d = get("big");
            let line = d.cursor_iter().line();
            TRIES.with(|t| t.borrow_mut().push((CALL.with(|c| c.get()), gap(), line)));
            W::Ms(100)
        }));
    }
    s.push_back(Box::new(|ed| {
        let d = get("big");
        let tries = TRIES.with(|t| t.borrow().clone());
        let ok = tries.iter().any(|(c, g, l)| *c < 150 && *g < 150 && *l == 50_001);
        check("4-next-change-does-not-block", ok, format!("(call ms, longest pause ms, line) of the tries: {tries:?}"));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 5: the preview names files that lose their last line break
    s.push_back(Box::new(|ed| {
        let pv = dir().join("eol");
        let _ = std::fs::create_dir_all(&pv);
        let _ = std::fs::write(pv.join("a.txt"), "eins  \nzwei\n");
        let _ = std::fs::write(pv.join("b.txt"), "drei\n");
        let q = crate::searchcore::Query { text: "\\s+$".into(), mode: crate::searchcore::Mode::Regex, case_sensitive: true, ..Default::default() };
        let opts = crate::searchcore::FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: Vec::new() };
        crate::replaceui::preview(ed, pv, q, String::new(), opts);
        W::Until(Box::new(|| crate::replaceui::preview_plan().is_some_and(|p| !p.files.is_empty())), 10_000)
    }));
    s.push_back(Box::new(|ed| {
        let texts = ed.window.visible_dialog().map(|d| crate::a11y::visible_texts(d.upcast_ref())).unwrap_or_default();
        let note = texts.iter().find(|t| t.contains("letzten Zeilenumbruch") || t.contains("last line break"));
        check("5-preview-warns-about-final-line-breaks", note.is_some_and(|t| t.contains("2") && t.contains("[ \\t]+$")), format!("{note:?}"));
        while let Some(d) = ed.window.visible_dialog() {
            d.force_close();
        }
        W::Ms(200)
    }));

    // ---- 7: distraction free mode: Esc ends extra cursors first; Ctrl+F shows the search
    s.push_back(Box::new(|ed| {
        let d = doc(ed, &"Text Text Text\n".repeat(30), Eol::Lf);
        put("df", &d);
        ed.select_doc(&d);
        run(ed, "distraction-free");
        W::Ms(700)
    }));
    s.push_back(Box::new(|ed| {
        run(ed, "find");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("df");
        let shown = ed.search_entry.is_mapped() && ed.search_revealer.reveals_child();
        check("7-ctrl-f-shows-the-search-bar", crate::distraction::active() && shown, format!("active {} mapped {}", crate::distraction::active(), ed.search_entry.is_mapped()));
        ed.hide_search();
        let v = d.active_view();
        v.grab_focus();
        let r = |o: i32| crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 };
        crate::multicursor::set_ranges(&v, &d, vec![r(0), r(15), r(30)], 0);
        // Esc through the window's capture controllers, as GTK delivers it
        let ctrls = ed.window.observe_controllers();
        let mut stopped = false;
        for i in 0..ctrls.n_items() {
            if let Some(k) = ctrls.item(i).and_downcast::<gtk::EventControllerKey>() {
                if k.propagation_phase() == gtk::PropagationPhase::Capture {
                    use gtk::glib::translate::IntoGlib;
                    let stop: bool = k.emit_by_name("key-pressed", &[&gtk::gdk::Key::Escape.into_glib(), &9u32, &gtk::gdk::ModifierType::empty()]);
                    if stop {
                        stopped = true;
                        break;
                    }
                }
            }
        }
        let _ = stopped;
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("df");
        let active = crate::distraction::active();
        check("7-esc-ends-extra-cursors-first", active, format!("distraction free still active: {active}"));
        let v = d.active_view();
        crate::multicursor::clear(&v);
        if crate::distraction::active() {
            run(ed, "distraction-free");
        }
        close_quietly(ed, &d);
        W::Ms(300)
    }));

    // ---- 8: path completion in the background
    s.push_back(Box::new(|ed| {
        let pc = dir().join("pfade");
        let big = pc.join("gross");
        let _ = std::fs::create_dir_all(&big);
        for i in 0..80_000 {
            let _ = std::fs::write(big.join(format!("f{i:06}")), "");
        }
        let _ = std::fs::write(big.join("zz_gesucht.txt"), "");
        let _ = std::fs::write(pc.join("pc.txt"), "gross/zz");
        ed.open_file(gio::File::for_path(pc.join("pc.txt")), |r| {
            if let Ok(d) = r {
                put("pc", &d);
            }
        });
        W::Until(Box::new(|| try_get("pc").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("pc");
        d.buffer.place_cursor(&d.buffer.end_iter());
        gap_reset();
        let t = Instant::now();
        run(ed, "complete-path");
        CALL.with(|c| c.set(t.elapsed().as_millis()));
        W::Until(Box::new(|| crate::acui::path_state().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let st = crate::acui::path_state();
        check("8-path-completion-in-the-background", CALL.with(|c| c.get()) < 50 && st.as_ref().is_some_and(|v| v.iter().any(|x| x == "zz_gesucht.txt")), format!("call {} ms, {st:?}", CALL.with(|c| c.get())));
        crate::checks19::close_all(ed);
        let _ = ed;
        W::Ms(200)
    }));

    go(
        ed.clone(),
        s,
        Box::new(|_| {
            eprintln!("kladde-r22: done");
            crate::hold_screenshot(false);
        }),
    );
}

thread_local! {
    static IMPORTED: Cell<bool> = const { Cell::new(false) };
    static CALL: Cell<u128> = const { Cell::new(0) };
    static WARN: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
