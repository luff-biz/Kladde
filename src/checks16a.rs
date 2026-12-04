// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 16, Paket A (debug builds, after part 0 of
//! checks16.rs): two views, clones, synchronised scrolling, "Vergleichen".

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::compareui as cu;
use crate::document::Document;
use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r16: A-{name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn run(ed: &Rc<Editor>, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r16a");
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static DOCS: RefCell<HashMap<&'static str, Rc<Document>>> = RefCell::new(HashMap::new());
    static NOTE: RefCell<HashMap<&'static str, String>> = RefCell::new(HashMap::new());
}
fn put(k: &'static str, d: &Rc<Document>) {
    DOCS.with(|m| m.borrow_mut().insert(k, d.clone()));
}
fn get(k: &str) -> Rc<Document> {
    DOCS.with(|m| m.borrow().get(k).cloned()).unwrap_or_else(|| panic!("no doc {k}"))
}
fn note(k: &'static str, v: String) {
    NOTE.with(|m| m.borrow_mut().insert(k, v));
}
fn noted(k: &str) -> String {
    NOTE.with(|m| m.borrow().get(k).cloned()).unwrap_or_default()
}

enum W {
    Ms(u64),
    /// until `f` is true, at most so many ms (round 18: layout is finished in idle time)
    Until(Box<dyn Fn() -> bool>, u64),
    /// until the comparison is computed and shown
    Diff,
}
type Step = Box<dyn FnOnce(&Rc<Editor>) -> W>;

fn go(ed: Rc<Editor>, mut steps: VecDeque<Step>) {
    let Some(s) = steps.pop_front() else {
        eprintln!("kladde-r16: done");
        crate::hold_screenshot(false);
        return;
    };
    match s(&ed) {
        W::Ms(ms) => {
            glib::timeout_add_local_once(Duration::from_millis(ms), move || go(ed, steps));
        }
        W::Diff => wait_diff(ed, steps, Instant::now()),
        W::Until(f, ms) => wait_until(ed, steps, f, Instant::now() + Duration::from_millis(ms)),
    }
}

fn wait_until(ed: Rc<Editor>, steps: VecDeque<Step>, f: Box<dyn Fn() -> bool>, until: Instant) {
    glib::timeout_add_local_once(Duration::from_millis(30), move || {
        if f() || Instant::now() >= until {
            go(ed, steps);
        } else {
            wait_until(ed, steps, f, until);
        }
    });
}

/// The rows of "vier" (and "drei") on both sides line up (±1 pixel).
fn rows_aligned(l: &Document, r: &Document) -> bool {
    let row = |d: &Document, line: i32| d.view.line_yrange(&d.buffer.iter_at_line(line).unwrap()).0;
    (row(l, 3) - row(r, 4)).abs() <= 1 && (row(l, 2) - row(r, 2)).abs() <= 1
}

fn wait_diff(ed: Rc<Editor>, steps: VecDeque<Step>, since: Instant) {
    glib::timeout_add_local_once(Duration::from_millis(30), move || {
        if (cu::busy() || (cu::is_comparing(&ed) && cu::current_diff().is_none())) && since.elapsed() < Duration::from_secs(15) {
            wait_diff(ed, steps, since);
        } else {
            go(ed, steps);
        }
    });
}

fn doc(ed: &Rc<Editor>, text: &str, eol: crate::textio::Eol) -> Rc<Document> {
    let d = ed.new_document();
    d.set_initial_text(text);
    d.eol.set(eol);
    d
}

fn view_of(ed: &Editor, d: &Rc<Document>) -> Option<usize> {
    ed.page_for(d).and_then(|p| ed.view_of_page(&p))
}

fn tag_names_at(d: &Document, line: i32) -> Vec<String> {
    let Some(it) = d.buffer.iter_at_line(line) else { return vec![] };
    it.tags().iter().filter_map(|t| t.name().map(|n| n.to_string())).collect()
}

/// Any trace of a comparison left in a document (tags, marks).
fn traces(d: &Document) -> usize {
    let mut n = 0;
    let mut it = d.buffer.start_iter();
    loop {
        n += it.tags().iter().filter(|t| t.name().is_some_and(|n| n.starts_with("kladde-cmp-"))).count();
        if !it.forward_to_tag_toggle(None::<&gtk::TextTag>) {
            break;
        }
    }
    for l in 0..d.buffer.line_count() {
        for c in ["kladde-cmp-add", "kladde-cmp-del", "kladde-cmp-chg"] {
            n += d.buffer.source_marks_at_line(l, Some(c)).len();
        }
    }
    n
}

fn close_quietly(ed: &Rc<Editor>, d: &Rc<Document>) {
    d.buffer.set_modified(false);
    ed.close_doc(d);
}

pub fn run_all(ed: &Rc<Editor>) {
    use crate::textio::Eol;
    let mut s: VecDeque<Step> = VecDeque::new();

    // ------------------------------------------------------------ two views
    s.push_back(Box::new(|ed| {
        let a = doc(ed, "eins\nzwei\n", Eol::Lf);
        let b = doc(ed, "drei\nvier\n", Eol::Lf);
        put("a", &a);
        put("b", &b);
        check("other-view-hidden-at-start", !ed.pane_boxes[1].get_visible() && view_of(ed, &b) == Some(0), "");
        ed.select_doc(&b);
        run(ed, "move-to-other-view");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a"), get("b"));
        check(
            "move-to-other-view",
            view_of(ed, &b) == Some(1) && ed.pane_boxes[1].get_visible() && ed.pages_for(&b).len() == 1 && view_of(ed, &a) == Some(0),
            format!("b in {:?}", view_of(ed, &b)),
        );
        check(
            "active-view-marked",
            ed.active_pane.get() == 1 && ed.pane_boxes[1].has_css_class("kladde-pane-active") && !ed.pane_boxes[0].has_css_class("kladde-pane-active"),
            format!("active {}", ed.active_pane.get()),
        );
        // commands act on the active view's tab
        ed.select_doc(&b);
        b.buffer.place_cursor(&b.buffer.start_iter());
        run(ed, "duplicate-line");
        check("command-acts-on-active-view", b.text() == "drei\ndrei\nvier\n" && a.text() == "eins\nzwei\n", format!("{:?} {:?}", a.text(), b.text()));
        b.buffer.undo();
        run(ed, "switch-view");
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        check("switch-view", ed.active_pane.get() == 0 && ed.current().map(|c| c.id) == Some(a.id), format!("active {}", ed.active_pane.get()));
        // MCP list_views
        let v = ed.mcp_simple("list_views", &serde_json::json!({})).unwrap_or_default();
        let b = get("b");
        let ok = v["views"][1]["tabs"].as_array().is_some_and(|t| t.iter().any(|t| t["document_id"] == b.id)) && v["active_view"] == "main";
        check("mcp-list-views", ok, v.to_string());
        // clone into the other view
        ed.select_doc(&a);
        run(ed, "clone-view");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        let pages = ed.pages_for(&a);
        let views: Vec<_> = pages.iter().filter_map(|p| ed.view_of_page(p)).collect();
        check("clone-to-other-view", pages.len() == 2 && views.contains(&0) && views.contains(&1) && a.views().len() == 2, format!("{views:?}"));
        // changes appear in both (one buffer)
        let second = a.clone_view_widget().unwrap();
        let mut end = a.buffer.end_iter();
        a.buffer.insert(&mut end, "drei\n");
        check("clone-in-sync", second.buffer().text(&second.buffer().start_iter(), &second.buffer().end_iter(), true) == "eins\nzwei\ndrei\n", "");
        check("clone-modified", a.buffer.is_modified(), "");
        // closing the clone (modified document): no question, the document stays
        let clone_page = pages.iter().find(|p| ed.view_of_page(p) == Some(1)).unwrap().clone();
        ed.tab_view2.close_page(&clone_page);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        check(
            "close-clone-keeps-document",
            ed.window.visible_dialog().is_none() && ed.doc_by_id(a.id).is_some() && ed.pages_for(&a).len() == 1 && a.text() == "eins\nzwei\ndrei\n",
            format!("dialog {} pages {}", ed.window.visible_dialog().is_some(), ed.pages_for(&a).len()),
        );
        // clone again, then close the MAIN tab: the clone stays as the document's tab
        ed.select_doc(&a);
        ed.toggle_clone_view(&a);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        if let Some(main) = ed.pages_for(&a).into_iter().find(|p| ed.view_of_page(p) == Some(0)) {
            ed.tab_view.close_page(&main);
        }
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        check(
            "close-main-of-clone-keeps-document",
            ed.window.visible_dialog().is_none() && ed.doc_by_id(a.id).is_some() && ed.pages_for(&a).len() == 1 && a.text() == "eins\nzwei\ndrei\n",
            format!("dialog {} pages {}", ed.window.visible_dialog().is_some(), ed.pages_for(&a).len()),
        );
        // the last copy of a modified document: now the question comes
        if let Some(p) = ed.page_for(&a) {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].close_page(&p);
            }
        }
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        let asked = ed.window.visible_dialog();
        check("last-copy-asks", asked.is_some() && ed.doc_by_id(a.id).is_some(), "");
        if let Some(dl) = asked {
            dl.close();
        }
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let a = get("a");
        check("cancel-keeps-document", ed.doc_by_id(a.id).is_some() && ed.window.visible_dialog().is_none(), "");
        // tabs dragged between the views (AdwTabView transfers the page)
        if view_of(ed, &a) != Some(0) {
            let p = ed.page_for(&a).unwrap();
            let k = ed.view_of_page(&p).unwrap();
            let tvs = ed.tab_views();
            tvs[k].transfer_page(&p, tvs[1 - k], 0);
        }
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let b = get("b");
        let p = ed.page_for(&b).unwrap();
        ed.tab_view2.transfer_page(&p, &ed.tab_view, ed.tab_view.n_pages());
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a"), get("b"));
        check(
            "drag-to-main-and-empty-view-hides",
            view_of(ed, &b) == Some(0) && view_of(ed, &a) == Some(0) && ed.tab_view2.n_pages() == 0 && !ed.pane_boxes[1].get_visible() && ed.doc_by_id(b.id).is_some(),
            format!("pages2 {} visible {}", ed.tab_view2.n_pages(), ed.pane_boxes[1].get_visible()),
        );
        // one above the other, divider position remembered
        ed.select_doc(&b);
        run(ed, "move-to-other-view");
        run(ed, "split-vertical");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let vertical = ed.views_paned.orientation() == gtk::Orientation::Vertical && ed.settings.borrow().split_vertical;
        ed.views_paned.set_position(210);
        let pos = ed.settings.borrow().split_position;
        check("split-vertical-and-position", vertical && pos == 210, format!("vertical {vertical} position {pos}"));
        run(ed, "split-vertical");
        W::Ms(300)
    }));
    // ------------------------------------------------- synchronised scrolling
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("a"), get("b"));
        check("split-back-side-by-side", ed.views_paned.orientation() == gtk::Orientation::Horizontal, "");
        close_quietly(ed, &a);
        close_quietly(ed, &b);
        let long = "x".repeat(300);
        let ta: String = (0..400).map(|i| format!("links {i} {long}\n")).collect();
        let tb: String = (0..400).map(|i| format!("R{i} {long}\n")).collect();
        let l = doc(ed, &ta, Eol::Lf);
        let r = doc(ed, &tb, Eol::Lf);
        put("l", &l);
        put("r", &r);
        ed.select_doc(&r);
        ed.move_to_other_view();
        ed.select_doc(&l);
        for d in [&l, &r] {
            d.view.set_wrap_mode(gtk::WrapMode::None);
        }
        let _ = ed.actions.change_action_state("sync-vscroll", &true.to_variant());
        let _ = ed.actions.change_action_state("sync-hscroll", &true.to_variant());
        W::Ms(600)
    }));
    s.push_back(Box::new(|_ed| {
        let (l, r) = (get("l"), get("r"));
        let it = l.buffer.iter_at_line(150).unwrap();
        let (y, _) = l.view.line_yrange(&it);
        if let Some(a) = l.view.vadjustment() {
            a.set_value((y + l.view.top_margin()) as f64);
        }
        if let Some(a) = l.view.hadjustment() {
            a.set_value(120.0);
        }
        let _ = r;
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        let top = |v: &sourceview5::View| v.line_at_y(v.visible_rect().y()).0.line();
        let (tl, tr) = (top(&l.view), top(&r.view));
        check("sync-vscroll-by-line", ed.settings.borrow().sync_vscroll && tl == 150 && tr == 150, format!("left {tl} right {tr}"));
        let h = r.view.hadjustment().map(|a| a.value()).unwrap_or(-1.0);
        check("sync-hscroll", ed.settings.borrow().sync_hscroll && (h - 120.0).abs() < 1.0, format!("right h {h}"));
        let _ = ed.actions.change_action_state("sync-vscroll", &false.to_variant());
        let _ = ed.actions.change_action_state("sync-hscroll", &false.to_variant());
        // without the switch nothing follows
        let it = l.buffer.iter_at_line(20).unwrap();
        let (y, _) = l.view.line_yrange(&it);
        if let Some(a) = l.view.vadjustment() {
            a.set_value(y as f64);
        }
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        let top = |v: &sourceview5::View| v.line_at_y(v.visible_rect().y()).0.line();
        check("sync-off-independent", top(&r.view) == 150, format!("right {}", top(&r.view)));
        close_quietly(ed, &l);
        close_quietly(ed, &r);
        W::Ms(200)
    }));
    // ------------------------------------------------------------- compare
    s.push_back(Box::new(|ed| {
        let l = doc(ed, "eins\r\nzwei\r\ndrei\r\nvier\r\n", Eol::CrLf);
        let r = doc(ed, "eins\nZWEI\ndrei\nneu\nvier\n", Eol::Lf);
        put("l", &l);
        put("r", &r);
        ed.select_doc(&r);
        ed.move_to_other_view();
        ed.select_doc(&l);
        ed.set_active_pane(0);
        note("l-before", l.text());
        note("wrap", format!("{:?}", l.view.wrap_mode()));
        note("r-before", r.text());
        check("compare-actions-off-without-comparison", !ed.actions.is_action_enabled("compare-next") && !ed.actions.is_action_enabled("compare-end"), "");
        run(ed, "compare");
        W::Diff
    }));
    // GTK lays the lines out again in idle time: the gaps' heights count after that
    s.push_back(Box::new(|_| W::Until(Box::new(|| rows_aligned(&get("l"), &get("r"))), 3000)));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-counts", counts == Some((1, 0, 1)), format!("{counts:?}"));
        let summary = cu::summary_text().unwrap_or_default();
        check("compare-summary", summary.contains("1 hinzugefügt") && summary.contains("0 entfernt") && summary.contains("1 geändert"), &summary);
        check("compare-sides", cu::compared(ed).is_some_and(|(a, b)| a.id == l.id && b.id == r.id) && view_of(ed, &l) == Some(0) && view_of(ed, &r) == Some(1), "");
        check("compare-line-colours", tag_names_at(&l, 1).iter().any(|n| n == "kladde-cmp-chg") && tag_names_at(&r, 3).iter().any(|n| n == "kladde-cmp-add") && !tag_names_at(&l, 0).iter().any(|n| n.starts_with("kladde-cmp-")), format!("{:?} {:?}", tag_names_at(&l, 1), tag_names_at(&r, 3)));
        let word = r.buffer.iter_at_line(1).unwrap().tags().iter().any(|t| t.name().is_some_and(|n| n == "kladde-cmp-word"));
        check("compare-word-highlight", word, "");
        // the gap for "neu" sits below "drei" (line 2) on the left: the rows stay side by side
        let gap = tag_names_at(&l, 2).iter().any(|n| n.starts_with("kladde-cmp-gapb-"));
        let row = |d: &Document, line: i32| d.view.line_yrange(&d.buffer.iter_at_line(line).unwrap()).0;
        let aligned = rows_aligned(&l, &r);
        check("compare-gap-placeholder", gap && cu::gap_count() >= 1 && l.buffer.line_count() == 5, format!("{:?} gaps {}", tag_names_at(&l, 2), cu::gap_count()));
        check("compare-rows-aligned", aligned, format!("left vier {} right vier {} / left drei {} right drei {}", row(&l, 3), row(&r, 4), row(&l, 2), row(&r, 2)));
        check("compare-gutter-marks", !r.buffer.source_marks_at_line(3, Some("kladde-cmp-add")).is_empty() && !l.buffer.source_marks_at_line(1, Some("kladde-cmp-chg")).is_empty(), "");
        check("compare-overview-map-shows-it", l.map.buffer() == l.buffer.clone().upcast::<gtk::TextBuffer>(), "");
        check("compare-never-changes-text", l.text() == noted("l-before") && r.text() == noted("r-before") && !l.buffer.is_modified() && !r.buffer.is_modified(), "");
        check("compare-no-wrap", l.view.wrap_mode() == gtk::WrapMode::None && r.view.wrap_mode() == gtk::WrapMode::None, "");
        check("compare-actions-on", ed.actions.is_action_enabled("compare-next") && ed.actions.is_action_enabled("compare-end"), "");
        let v = ed.mcp_simple("list_views", &serde_json::json!({})).unwrap_or_default();
        check("mcp-list-views-comparison", v["comparison"]["left"] == l.id && v["comparison"]["right"] == r.id, v["comparison"].to_string());
        // navigation in the left document
        ed.select_doc(&l);
        l.buffer.place_cursor(&l.buffer.start_iter());
        let line = |d: &Document| d.cursor_iter().line();
        let mut got = Vec::new();
        for a in ["compare-next", "compare-next", "compare-first", "compare-last", "compare-previous"] {
            run(ed, a);
            got.push(line(&l));
        }
        check("compare-navigation", got == vec![1, 3, 1, 3, 1], format!("{got:?}"));
        // options: ignore case – ZWEI = zwei
        let _ = ed.actions.change_action_state("compare-ignore-case", &true.to_variant());
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-ignore-case", counts == Some((1, 0, 0)), format!("{counts:?}"));
        let _ = ed.actions.change_action_state("compare-ignore-case", &false.to_variant());
        // line endings count: CRLF against LF differs everywhere
        let _ = ed.actions.change_action_state("compare-ignore-eol", &false.to_variant());
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-eol-respected", counts.is_some_and(|c| c.2 >= 4), format!("{counts:?}"));
        let _ = ed.actions.change_action_state("compare-ignore-eol", &true.to_variant());
        let _ = ed.actions.change_action_state("compare-ignore-space", &true.to_variant());
        let r = get("r");
        // "auto after changes": a space more is ignored, a word is not
        let mut it = r.buffer.iter_at_line(0).unwrap();
        r.buffer.insert(&mut it, "  ");
        W::Ms(700)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|_ed| {
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-ignore-space-and-auto-refresh", counts == Some((1, 0, 1)) && get("r").text().starts_with("  eins"), format!("{counts:?}"));
        let r = get("r");
        let mut it = r.buffer.iter_at_line(0).unwrap();
        r.buffer.insert(&mut it, "neu ");
        W::Ms(700)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|ed| {
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-auto-refresh-after-edit", counts == Some((1, 0, 2)), format!("{counts:?}"));
        let _ = ed.actions.change_action_state("compare-ignore-space", &false.to_variant());
        let r = get("r");
        r.buffer.undo();
        r.buffer.undo();
        W::Ms(700)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        check("compare-undo-restores", r.text() == noted("r-before"), format!("{:?}", r.text()));
        r.buffer.set_modified(false);
        // end: everything goes, texts byte-identical, nothing marked changed
        let (bl, br) = (l.disk_bytes().unwrap_or_default(), r.disk_bytes().unwrap_or_default());
        run(ed, "compare-end");
        let ok = l.disk_bytes().unwrap_or_default() == bl && r.disk_bytes().unwrap_or_default() == br && l.text() == noted("l-before") && r.text() == noted("r-before");
        check("compare-end-byte-identical", ok && bl == b"eins\r\nzwei\r\ndrei\r\nvier\r\n", "");
        check("compare-end-not-modified", !l.buffer.is_modified() && !r.buffer.is_modified() && !l.title().starts_with('*'), "");
        check("compare-end-no-traces", traces(&l) == 0 && traces(&r) == 0 && cu::gap_count() == 0 && cu::summary_text().is_none() && !cu::is_comparing(ed), format!("{} {}", traces(&l), traces(&r)));
        check("compare-end-wrap-restored", format!("{:?}", l.view.wrap_mode()) == noted("wrap"), format!("{:?} before {}", l.view.wrap_mode(), noted("wrap")));
        // take over: from the right into the left (the added line), one undo step
        run(ed, "compare");
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let l = get("l");
        ed.select_doc(&l);
        l.buffer.place_cursor(&l.buffer.iter_at_line(3).unwrap());
        run(ed, "compare-take-left");
        check("take-left", l.disk_bytes().unwrap_or_default() == b"eins\r\nzwei\r\ndrei\r\nneu\r\nvier\r\n", format!("{:?}", l.text()));
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let l = get("l");
        let counts = cu::current_diff().map(|d| d.counts());
        check("take-left-diff-updated", counts == Some((0, 0, 1)), format!("{counts:?}"));
        l.buffer.undo();
        check("take-left-one-undo-step", l.text() == noted("l-before"), format!("{:?}", l.text()));
        let _ = ed;
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let (l, r) = (get("l"), get("r"));
        ed.select_doc(&l);
        l.buffer.place_cursor(&l.buffer.iter_at_line(1).unwrap());
        run(ed, "compare-take-right");
        check("take-right", r.disk_bytes().unwrap_or_default() == b"eins\nzwei\ndrei\nneu\nvier\n", format!("{:?}", r.text()));
        r.buffer.undo();
        check("take-right-one-undo-step", r.text() == noted("r-before"), format!("{:?}", r.text()));
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        // closing a compared document ends the comparison
        let r = get("r");
        close_quietly(ed, &r);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let l = get("l");
        check("close-ends-comparison", !cu::is_comparing(ed) && traces(&l) == 0, "");
        close_quietly(ed, &l);
        // with the saved version
        let p = dir().join("saved.txt");
        let _ = std::fs::write(&p, "alpha\nbeta\n");
        let ed2 = ed.clone();
        ed.open_file(gio::File::for_path(&p), move |r| {
            if let Ok(d) = r {
                put("s", &d);
                ed2.select_doc(&d);
                let mut e = d.buffer.end_iter();
                d.buffer.insert(&mut e, "gamma\n");
                run(&ed2, "compare-saved");
            }
        });
        W::Ms(900)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|ed| {
        let sdoc = get("s");
        let counts = cu::current_diff().map(|d| d.counts());
        let other = cu::compared(ed).map(|(_, b)| b);
        let ok = other.as_ref().is_some_and(|o| o.text() == "alpha\nbeta\n" && !o.can_edit() && view_of(ed, o) == Some(1));
        check("compare-saved-version", counts == Some((0, 1, 0)) && ok, format!("{counts:?}"));
        if let Some(o) = &other {
            put("tmp", o);
        }
        run(ed, "compare-end");
        let gone = ed.doc_by_id(get("tmp").id).is_none();
        check("compare-saved-temp-tab-closed", gone && ed.doc_by_id(sdoc.id).is_some() && sdoc.text() == "alpha\nbeta\ngamma\n", format!("gone {gone} s {:?} {:?}", ed.doc_by_id(sdoc.id).is_some(), sdoc.text()));
        close_quietly(ed, &sdoc);
        // with the last commit (git repository read with gix)
        let g = dir().join("repo");
        let _ = std::fs::create_dir_all(&g);
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(&g)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let _ = std::fs::write(g.join("g.txt"), "one\ntwo\nthree\n");
        let ok = git(&["init", "-q"]) && git(&["add", "g.txt"]) && git(&["commit", "-q", "-m", "x"]);
        note("git", ok.to_string());
        let _ = std::fs::write(g.join("g.txt"), "one\nTWO\nthree\n");
        if ok {
            let ed2 = ed.clone();
            ed.open_file(gio::File::for_path(g.join("g.txt")), move |r| {
                if let Ok(d) = r {
                    put("g", &d);
                    ed2.select_doc(&d);
                    run(&ed2, "compare-git");
                }
            });
        }
        W::Ms(1200)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|ed| {
        if noted("git") != "true" {
            eprintln!("kladde-r16: A-compare-git SKIP (no git program for the test repository)");
        } else {
            let counts = cu::current_diff().map(|d| d.counts());
            let head = cu::compared(ed).map(|(_, b)| b.text()).unwrap_or_default();
            check("compare-git-head", counts == Some((0, 0, 1)) && head == "one\ntwo\nthree\n", format!("{counts:?} {head:?}"));
            run(ed, "compare-end");
            close_quietly(ed, &get("g"));
        }
        // speed: 2 x 100 000 lines, the window keeps answering
        let ta: String = (0..100_000).map(|i| format!("Zeile {i} mit etwas Text darin\n")).collect();
        let tb: String = (0..100_000).map(|i| if i % 100 == 7 { format!("Zeile {i} mit anderem Text darin\n") } else { format!("Zeile {i} mit etwas Text darin\n") }).collect();
        let a = doc(ed, &ta, Eol::Lf);
        let b = doc(ed, &tb, Eol::Lf);
        put("big-a", &a);
        put("big-b", &b);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let (a, b) = (get("big-a"), get("big-b"));
        let t0 = Instant::now();
        cu::start(ed, &a, &b, false);
        // ticks every 20 ms: the longest pause shows how long the window hung
        let last = Rc::new(std::cell::Cell::new(Instant::now()));
        let worst = Rc::new(std::cell::Cell::new(Duration::ZERO));
        let (l2, w2) = (last.clone(), worst.clone());
        let ed2 = ed.clone();
        glib::timeout_add_local(Duration::from_millis(20), move || {
            let now = Instant::now();
            w2.set(w2.get().max(now - l2.get()));
            l2.set(now);
            if cu::busy() && t0.elapsed() < Duration::from_secs(20) {
                return glib::ControlFlow::Continue;
            }
            let took = t0.elapsed();
            let counts = cu::current_diff().map(|d| d.counts());
            check("compare-100k-lines-under-2s", took < Duration::from_secs(2) && counts == Some((0, 0, 1000)), format!("{} ms {counts:?}", took.as_millis()));
            check("compare-100k-window-responsive", w2.get() < Duration::from_millis(400), format!("longest pause {} ms", w2.get().as_millis()));
            let _ = &ed2;
            glib::ControlFlow::Break
        });
        W::Ms(100)
    }));
    s.push_back(Box::new(|_| W::Diff));
    s.push_back(Box::new(|_| W::Ms(300)));
    s.push_back(Box::new(|ed| {
        // a new comparison while one runs: the old one is cancelled, the newest wins
        cu::refresh(ed);
        cu::refresh(ed);
        W::Diff
    }));
    s.push_back(Box::new(|ed| {
        let counts = cu::current_diff().map(|d| d.counts());
        check("compare-restart-cancels-old", counts == Some((0, 0, 1000)) && !cu::busy(), format!("{counts:?}"));
        let (a, b) = (get("big-a"), get("big-b"));
        let before = (a.text() == b.text(), a.buffer.char_count(), b.buffer.char_count());
        run(ed, "compare-end");
        check("compare-100k-end-clean", traces(&a) == 0 && traces(&b) == 0 && (a.buffer.char_count(), b.buffer.char_count()) == (before.1, before.2), format!("traces {} {} chars {} {} before {before:?}", traces(&a), traces(&b), a.buffer.char_count(), b.buffer.char_count()));
        close_quietly(ed, &a);
        close_quietly(ed, &b);
        W::Ms(200)
    }));
    go(ed.clone(), s);
}
