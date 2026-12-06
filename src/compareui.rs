// SPDX-License-Identifier: GPL-3.0-or-later
//! "Vergleichen" (built in instead of a plugin): two documents side by side in
//! the two views, scrolled together. Added, removed and changed lines get a
//! line colour, changed words inside changed lines a stronger one, the gutter
//! a mark and the overview map shows the colours. Where one side has lines the
//! other lacks, the other side gets an empty gap of that height – only DRAWN
//! (a text tag with pixels above the next line), never text.
//!
//! The diff runs in a worker thread (a new comparison cancels the running
//! one); after changes it runs again (0.6 s later). Comparing never changes
//! text and never marks a document changed – only "Übernehmen" (one undo step)
//! does; "Vergleich beenden" removes every colour, mark and gap.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::compare::{self, Diff, Kind};
use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::Origin;

const TAG_ADD: &str = "kladde-cmp-add";
const TAG_DEL: &str = "kladde-cmp-del";
const TAG_CHG: &str = "kladde-cmp-chg";
const TAG_WORD: &str = "kladde-cmp-word";
const MARK_ADD: &str = "kladde-cmp-add";
const MARK_DEL: &str = "kladde-cmp-del";
const MARK_CHG: &str = "kladde-cmp-chg";

/// A drawn gap: before line `line` (or after it at the end) of `px` pixels.
#[derive(Clone, Copy, Debug)]
struct Gap {
    line: i32,
    px: i32,
    above: bool,
}

struct State {
    a: Rc<Document>,
    b: Rc<Document>,
    /// b is a temporary tab (saved version, git version): closed at the end
    temp_b: bool,
    diff: Option<Diff>,
    /// the change counters of both documents the diff was made from (round 18:
    /// navigation and "Übernehmen" never use a diff of an older text)
    diff_edits: (u64, u64),
    generation: u64,
    cancel: Arc<AtomicBool>,
    handlers: Vec<(Rc<Document>, glib::SignalHandlerId)>,
    timer: Option<glib::SourceId>,
    bar: gtk::Box,
    summary: gtk::Label,
    wrap_before: Vec<(sourceview5::View, gtk::WrapMode)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// gaps per editor view (pointer) for drawing
    static GAPS: RefCell<HashMap<usize, Vec<Gap>>> = RefCell::new(HashMap::new());
}

/// (checks) a comparison is shown
pub fn is_comparing_any() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

pub fn is_comparing(_ed: &Editor) -> bool {
    STATE.with(|s| s.borrow().is_some())
}

/// The two compared documents (left, right).
pub fn compared(_ed: &Editor) -> Option<(Rc<Document>, Rc<Document>)> {
    STATE.with(|s| s.borrow().as_ref().map(|st| (st.a.clone(), st.b.clone())))
}

/// The current diff (for checks and navigation).
/// A comparison is waiting or running (checks).
pub fn busy() -> bool {
    STATE.with(|s| s.borrow().as_ref().is_some_and(|st| st.timer.is_some() || st.summary.label() == "Vergleiche …"))
}

/// How many gaps are drawn in all views (checks).
pub fn gap_count() -> usize {
    GAPS.with(|g| g.borrow().values().map(|v| v.len()).sum())
}

/// The summary line of the comparison bar (checks).
pub fn summary_text() -> Option<String> {
    STATE.with(|s| s.borrow().as_ref().map(|st| st.summary.label().to_string()))
}

pub fn current_diff() -> Option<Diff> {
    STATE.with(|s| s.borrow().as_ref().and_then(|st| st.diff.clone()))
}

fn options(ed: &Editor) -> compare::Options {
    let s = ed.settings.borrow();
    compare::Options { ignore_space: s.compare_ignore_space, ignore_case: s.compare_ignore_case, ignore_eol: s.compare_ignore_eol }
}

fn tag(buf: &sourceview5::Buffer, name: &str, f: impl FnOnce() -> gtk::TextTag) -> gtk::TextTag {
    buf.tag_table().lookup(name).unwrap_or_else(|| {
        let t = f();
        buf.tag_table().add(&t);
        t
    })
}

fn line_tags(buf: &sourceview5::Buffer) -> [gtk::TextTag; 4] {
    let rgba = |r, g, b, a| gdk::RGBA::new(r, g, b, a);
    [
        tag(buf, TAG_ADD, || gtk::TextTag::builder().name(TAG_ADD).paragraph_background_rgba(&rgba(0.2, 0.72, 0.3, 0.22)).build()),
        tag(buf, TAG_DEL, || gtk::TextTag::builder().name(TAG_DEL).paragraph_background_rgba(&rgba(0.88, 0.2, 0.2, 0.22)).build()),
        tag(buf, TAG_CHG, || gtk::TextTag::builder().name(TAG_CHG).paragraph_background_rgba(&rgba(0.95, 0.66, 0.1, 0.20)).build()),
        tag(buf, TAG_WORD, || gtk::TextTag::builder().name(TAG_WORD).background_rgba(&rgba(0.95, 0.5, 0.0, 0.45)).build()),
    ]
}

fn gap_tag(buf: &sourceview5::Buffer, px: i32, above: bool) -> gtk::TextTag {
    let name = format!("kladde-cmp-gap{}-{px}", if above { "a" } else { "b" });
    tag(buf, &name, || {
        let b = gtk::TextTag::builder().name(&name);
        if above { b.pixels_above_lines(px).build() } else { b.pixels_below_lines(px).build() }
    })
}

fn line_iter(buf: &sourceview5::Buffer, l: usize) -> gtk::TextIter {
    buf.iter_at_line(l as i32).filter(|i| i.line() == l as i32).unwrap_or_else(|| buf.end_iter())
}

/// Every colour, mark and gap of the comparison goes (the text stays).
fn clear_decorations(d: &Document) {
    let buf = &d.buffer;
    let (s, e) = buf.bounds();
    let mut names: Vec<String> = Vec::new();
    buf.tag_table().foreach(|t| {
        if let Some(n) = t.name() {
            if n.starts_with("kladde-cmp-") {
                names.push(n.to_string());
            }
        }
    });
    for n in names {
        if let Some(t) = buf.tag_table().lookup(&n) {
            buf.remove_tag(&t, &s, &e);
        }
    }
    for c in [MARK_ADD, MARK_DEL, MARK_CHG] {
        buf.remove_source_marks(&s, &e, Some(c));
    }
    for v in d.views() {
        GAPS.with(|g| g.borrow_mut().remove(&(v.as_ptr() as usize)));
        v.queue_draw();
    }
}

fn mark_attributes(view: &sourceview5::View) {
    for (cat, icon, (r, g, b)) in [
        (MARK_ADD, "list-add-symbolic", (0.2, 0.72, 0.3)),
        (MARK_DEL, "list-remove-symbolic", (0.88, 0.2, 0.2)),
        (MARK_CHG, "document-edit-symbolic", (0.95, 0.66, 0.1)),
    ] {
        let m = sourceview5::MarkAttributes::new();
        m.set_icon_name(icon);
        m.set_background(&gdk::RGBA::new(r, g, b, 0.35));
        view.set_mark_attributes(cat, &m, 5);
    }
}

/// The height of one text row (font metrics; the layout may not be ready yet).
fn row_height(view: &sourceview5::View) -> i32 {
    let m = view.pango_context().metrics(None, None);
    let h = (m.height() as f64 / gtk::pango::SCALE as f64).ceil() as i32;
    let h = if h > 0 { h } else { view.line_yrange(&view.buffer().start_iter()).1 };
    h.max(8) + view.pixels_above_lines() + view.pixels_below_lines()
}

/// Colours one side. `left`: lines `a` of the blocks belong to this document.
fn render_side(d: &Document, diff: &Diff, left: bool) {
    let buf = &d.buffer;
    let [add, del, chg, word] = line_tags(buf);
    // the colours of the scheme, where it has them (round 19)
    crate::stylecfg::apply_kladde_colours(buf);
    let lh = row_height(&d.view);
    let lines = buf.line_count().max(1) as usize;
    let mut gaps: Vec<Gap> = Vec::new();
    let mut marks_left = 20_000usize;
    for blk in &diff.blocks {
        let (mine, theirs) = if left { (&blk.a, &blk.b) } else { (&blk.b, &blk.a) };
        let t = match blk.kind {
            Kind::Changed => &chg,
            _ => del_or_add(left, &del, &add),
        };
        if !mine.is_empty() {
            // a changed block: the paired lines are "changed", the rest of the
            // longer side added (right) or removed (left)
            let paired = if blk.kind == Kind::Changed { mine.len().min(theirs.len()) } else { 0 };
            let split = mine.start + paired;
            if paired > 0 {
                buf.apply_tag(t, &line_iter(buf, mine.start), &line_iter(buf, split));
            }
            if split < mine.end {
                let rest = if blk.kind == Kind::Changed { del_or_add(left, &del, &add) } else { t };
                buf.apply_tag(rest, &line_iter(buf, split), &line_iter(buf, mine.end));
            }
            for l in mine.clone() {
                if marks_left == 0 {
                    break;
                }
                marks_left -= 1;
                let cat = if l < split {
                    MARK_CHG
                } else if left {
                    MARK_DEL
                } else {
                    MARK_ADD
                };
                buf.create_source_mark(None, cat, &line_iter(buf, l));
            }
        }
        // the other side has more lines here: an empty gap of that height
        if theirs.len() > mine.len() {
            let rows = (theirs.len() - mine.len()) as i32;
            let at = mine.start + mine.len();
            // below the line before (the line numbers stay with their lines);
            // above the first line only when the gap is at the very top
            if at == 0 {
                gaps.push(Gap { line: 0, px: rows * lh, above: true });
            } else {
                gaps.push(Gap { line: (at.min(lines) - 1) as i32, px: rows * lh, above: false });
            }
        }
    }
    for g in &gaps {
        let s = line_iter(buf, g.line as usize);
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        if e.offset() == s.offset() {
            e.forward_char();
        }
        buf.apply_tag(&gap_tag(buf, g.px, g.above), &s, &e);
    }
    for w in &diff.words {
        let (line, ranges) = if left { (w.line_a, &w.a) } else { (w.line_b, &w.b) };
        let start = line_iter(buf, line);
        for r in ranges {
            let mut s = start;
            s.forward_chars(r.start as i32);
            let mut e = start;
            e.forward_chars(r.end as i32);
            if s.line() == line as i32 {
                buf.apply_tag(&word, &s, &e);
            }
        }
    }
    for v in d.views() {
        GAPS.with(|g| g.borrow_mut().insert(v.as_ptr() as usize, gaps.clone()));
        v.queue_draw();
    }
}

fn del_or_add<'a>(left: bool, del: &'a gtk::TextTag, add: &'a gtk::TextTag) -> &'a gtk::TextTag {
    if left {
        del
    } else {
        add
    }
}

/// Draws the gaps (hatched) – called by KladdeView below the text.
pub fn draw_gaps(view: &sourceview5::View, snapshot: &gtk::Snapshot) {
    let gaps = GAPS.with(|g| g.borrow().get(&(view.as_ptr() as usize)).cloned());
    let Some(gaps) = gaps else { return };
    if gaps.is_empty() {
        return;
    }
    let buf = view.buffer();
    let vis = view.visible_rect();
    let w = vis.x() + vis.width();
    for g in gaps {
        let Some(it) = buf.iter_at_line(g.line) else { continue };
        let (y, h) = view.line_yrange(&it);
        let (top, height) = if g.above { (y, g.px) } else { (y + h - g.px, g.px) };
        if top + height < vis.y() || top > vis.y() + vis.height() {
            continue;
        }
        let rect = gtk::graphene::Rect::new(0.0, top as f32, w as f32, height as f32);
        let cr = snapshot.append_cairo(&rect);
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.10);
        cr.rectangle(0.0, top as f64, w as f64, height as f64);
        let _ = cr.fill();
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.28);
        cr.set_line_width(1.0);
        let mut x = -(height as f64);
        while x < w as f64 {
            cr.move_to(x, (top + height) as f64);
            cr.line_to(x + height as f64, top as f64);
            x += 10.0;
        }
        let _ = cr.stroke();
    }
}

/// Starts comparing `a` (left, main view) with `b` (right, other view).
pub fn start(ed: &Rc<Editor>, a: &Rc<Document>, b: &Rc<Document>, temp_b: bool) {
    if a.id == b.id {
        ed.toast(crate::i18n::t("Ein Dokument kann nicht mit sich selbst verglichen werden"));
        return;
    }
    if is_comparing(ed) {
        end(ed);
    }
    // a left in the main view, b right in the other view
    place(ed, a, 0);
    place(ed, b, 1);
    let mut wrap_before = Vec::new();
    for d in [a, b] {
        for v in d.views() {
            wrap_before.push((v.clone(), v.wrap_mode()));
            // rows must match line by line: no soft wrapping while comparing
            v.set_wrap_mode(gtk::WrapMode::None);
            v.set_show_line_marks(true);
            mark_attributes(&v);
        }
    }
    let (bar, summary) = make_bar(ed);
    let mut handlers = Vec::new();
    for d in [a, b] {
        let w = Rc::downgrade(ed);
        let h = d.buffer.connect_changed(move |_| {
            if let Some(ed) = w.upgrade() {
                schedule_refresh(&ed);
            }
        });
        handlers.push((d.clone(), h));
    }
    STATE.with(|s| {
        *s.borrow_mut() = Some(State {
            a: a.clone(),
            b: b.clone(),
            temp_b,
            diff: None,
            diff_edits: (u64::MAX, u64::MAX),
            generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            handlers,
            timer: None,
            bar,
            summary,
            wrap_before,
        })
    });
    // issue #51: the symbols go into the bookmark column – shown also when the
    // setting has it off
    crate::folding::sync_marks_column(a);
    crate::folding::sync_marks_column(b);
    update_states(ed);
    refresh(ed);
}

/// Puts a document's page into view `k` (moves the main page when needed).
fn place(ed: &Rc<Editor>, d: &Rc<Document>, k: usize) {
    let pages = ed.pages_for(d);
    if let Some(p) = pages.iter().find(|p| ed.view_of_page(p) == Some(k)) {
        ed.tab_views()[k].set_selected_page(p);
        return;
    }
    if let Some(p) = ed.page_for(d) {
        if let Some(from) = ed.view_of_page(&p) {
            let tvs = ed.tab_views();
            tvs[from].transfer_page(&p, tvs[k], tvs[k].n_pages());
            tvs[k].set_selected_page(&p);
        }
    }
    ed.update_panes();
}

fn make_bar(ed: &Rc<Editor>) -> (gtk::Box, gtk::Label) {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("kladde-cmp-bar");
    let icon = gtk::Image::from_icon_name("view-dual-symbolic");
    // (ellipsized: a long summary must never make the window wider – round 18)
    let summary = gtk::Label::builder().label(crate::i18n::t("Vergleiche …")).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build();
    summary.set_accessible_role(gtk::AccessibleRole::Status);
    bar.append(&icon);
    bar.append(&summary);
    for (icon, tip, action) in [
        ("go-top-symbolic", crate::i18n::t("Erste Abweichung"), "win.compare-first"),
        ("go-up-symbolic", crate::i18n::t("Vorherige Abweichung"), "win.compare-previous"),
        ("go-down-symbolic", crate::i18n::t("Nächste Abweichung"), "win.compare-next"),
        ("go-bottom-symbolic", crate::i18n::t("Letzte Abweichung"), "win.compare-last"),
        ("go-previous-symbolic", crate::i18n::t("Abweichung nach links übernehmen"), "win.compare-take-left"),
        ("go-next-symbolic", crate::i18n::t("Abweichung nach rechts übernehmen"), "win.compare-take-right"),
        ("view-refresh-symbolic", crate::i18n::t("Vergleich aktualisieren"), "win.compare-refresh"),
    ] {
        let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).action_name(action).css_classes(["flat"]).build();
        b.update_property(&[gtk::accessible::Property::Label(tip)]);
        bar.append(&b);
    }
    let close = gtk::Button::builder().label(crate::i18n::t("Vergleich _beenden")).use_underline(true).action_name("win.compare-end").build();
    bar.append(&close);
    if let Some(content) = ed.search_revealer.parent().and_downcast::<gtk::Box>() {
        content.insert_child_after(&bar, Some(&ed.search_revealer));
    }
    (bar, summary)
}

fn schedule_refresh(ed: &Rc<Editor>) {
    let old = STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.timer.take()));
    if let Some(id) = old {
        crate::multicursor::remove_source(id);
    }
    let w = Rc::downgrade(ed);
    let id = glib::timeout_add_local_once(Duration::from_millis(600), move || {
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().as_mut() {
                st.timer = None;
            }
        });
        if let Some(ed) = w.upgrade() {
            refresh(&ed);
        }
    });
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.timer = Some(id);
        }
    });
}

/// Compares again (in a worker thread; a running comparison is cancelled).
pub fn refresh(ed: &Rc<Editor>) {
    let Some((a, b, generation, cancel)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.as_mut()?;
        st.cancel.store(true, Ordering::Relaxed);
        st.cancel = Arc::new(AtomicBool::new(false));
        st.generation += 1;
        st.summary.set_label(crate::i18n::t("Vergleiche …"));
        Some((st.a.clone(), st.b.clone(), st.generation, st.cancel.clone()))
    }) else {
        return;
    };
    let (ta, tb, o) = (a.text(), b.text(), options(ed));
    let edits = (a.edits.get(), b.edits.get());
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let c2 = cancel.clone();
        // at most GUI_DEADLINE: then similar finishes with a coarser result (round 18)
        let deadline = std::time::Instant::now() + compare::GUI_DEADLINE;
        let r = compare::diff(&ta, &tb, o, &move || c2.load(Ordering::Relaxed), Some(deadline));
        let _ = tx.send_blocking((r, std::time::Instant::now() >= deadline));
    });
    let w = Rc::downgrade(ed);
    glib::spawn_future_local(async move {
        let Ok((r, coarse)) = rx.recv().await else { return };
        let Some(ed) = w.upgrade() else { return };
        let current = STATE.with(|s| s.borrow().as_ref().map(|st| st.generation)) == Some(generation);
        if !current {
            return; // a newer comparison runs
        }
        match r {
            Ok(Some(diff)) => show(&a, &b, diff, edits, coarse),
            Ok(None) => {}
            Err(e) => {
                ed.show_error(crate::i18n::t("Vergleichen nicht möglich"), &e);
                end(&ed);
            }
        }
    });
}

/// Shows a diff (colours, gaps, marks, summary) and remembers which texts it belongs to.
fn show(a: &Document, b: &Document, diff: Diff, edits: (u64, u64), coarse: bool) {
    clear_decorations(a);
    clear_decorations(b);
    render_side(a, &diff, true);
    render_side(b, &diff, false);
    let (add, del, chg) = diff.counts();
    let mut text = if diff.blocks.is_empty() {
        crate::i18n::t("Keine Unterschiede").to_string()
    } else {
        crate::tr!("{add} hinzugefügt · {del} entfernt · {chg} geändert ({} Abweichungen)", diff.blocks.len())
    };
    if coarse {
        text.push_str(crate::i18n::t(" – zu unterschiedlich für einen genauen Vergleich in 4 s: vereinfachtes Ergebnis"));
    }
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            let full = crate::tr!("„{}“ ↔ „{}“: {text}", st.a.title(), st.b.title());
            st.summary.set_tooltip_text(Some(&full));
            st.summary.set_label(&full);
            st.diff = Some(diff);
            st.diff_edits = edits;
        }
    });
}

/// The diff of the texts as they are NOW. After a change that the (delayed)
/// refresh has not seen yet, small texts are compared again at once; for big
/// ones the action waits for the refresh (with a hint) – never an old diff.
fn fresh_diff(ed: &Rc<Editor>) -> Option<Diff> {
    let (a, b, diff, edits) = STATE.with(|s| s.borrow().as_ref().map(|st| (st.a.clone(), st.b.clone(), st.diff.clone(), st.diff_edits)))?;
    let now = (a.edits.get(), b.edits.get());
    if let Some(d) = diff.filter(|_| edits == now) {
        return Some(d);
    }
    if a.buffer.line_count() + b.buffer.line_count() > 40_000 {
        ed.toast(crate::i18n::t("Der Vergleich wird gerade aktualisiert – bitte gleich noch einmal"));
        refresh(ed);
        return None;
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    match compare::diff(&a.text(), &b.text(), options(ed), &|| false, Some(deadline)) {
        Ok(Some(d)) => {
            show(&a, &b, d.clone(), now, std::time::Instant::now() >= deadline);
            Some(d)
        }
        _ => None,
    }
}

/// "Vergleich beenden": every colour, mark and gap goes; the texts are as before.
pub fn end(ed: &Rc<Editor>) {
    let Some(st) = STATE.with(|s| s.borrow_mut().take()) else { return };
    st.cancel.store(true, Ordering::Relaxed);
    if let Some(id) = st.timer {
        crate::multicursor::remove_source(id);
    }
    for (d, h) in st.handlers {
        d.buffer.disconnect(h);
    }
    clear_decorations(&st.a);
    clear_decorations(&st.b);
    for (v, w) in st.wrap_before {
        v.set_wrap_mode(w);
    }
    // issue #51: the column of the symbols as the setting wants it again
    crate::folding::sync_marks_column(&st.a);
    crate::folding::sync_marks_column(&st.b);
    if let Some(p) = st.bar.parent().and_downcast::<gtk::Box>() {
        p.remove(&st.bar);
    }
    update_states(ed);
    if st.temp_b {
        st.b.buffer.set_modified(false);
        ed.close_doc(&st.b);
    }
}

/// Issue #51: the symbol of the comparison on `line` of `d` (Kladde++'s
/// bookmark column shows it – GtkSourceView's own mark column stays hidden:
/// showing and hiding it changed the margin's width, and the text of a big
/// document was laid out again, half a second of work at the end of a
/// comparison of 100 000 lines).
pub fn mark_icon(d: &Document, line: i32) -> Option<&'static str> {
    if !comparing(d) {
        return None;
    }
    for (cat, icon) in [(MARK_CHG, "document-edit-symbolic"), (MARK_ADD, "list-add-symbolic"), (MARK_DEL, "list-remove-symbolic")] {
        if !d.buffer.source_marks_at_line(line, Some(cat)).is_empty() {
            return Some(icon);
        }
    }
    None
}

/// Issue #51: whether `d` is in the running comparison.
pub fn comparing(d: &Document) -> bool {
    STATE.with(|s| s.borrow().as_ref().is_some_and(|st| st.a.id == d.id || st.b.id == d.id))
}

/// A compared document was closed: the comparison ends.
pub fn document_closed(ed: &Rc<Editor>, d: &Rc<Document>) {
    let involved = STATE.with(|s| s.borrow().as_ref().is_some_and(|st| st.a.id == d.id || st.b.id == d.id));
    if involved {
        end(ed);
    }
}

/// The side of the active view: (document, is left).
fn active_side(ed: &Editor) -> Option<(Rc<Document>, bool)> {
    let (a, b) = compared(ed)?;
    let cur = ed.current()?;
    if cur.id == a.id {
        Some((a, true))
    } else if cur.id == b.id {
        Some((b, false))
    } else {
        Some((a, true))
    }
}

/// First line of every block on one side.
fn block_starts(diff: &Diff, left: bool) -> Vec<usize> {
    diff.blocks.iter().map(|b| if left { b.a.start } else { b.b.start }).collect()
}

/// Navigation: "first", "last", "next", "previous".
pub fn navigate(ed: &Rc<Editor>, how: &str) -> bool {
    let (Some((d, left)), Some(diff)) = (active_side(ed), fresh_diff(ed)) else { return false };
    let starts = block_starts(&diff, left);
    if starts.is_empty() {
        ed.toast(crate::i18n::t("Keine Abweichungen"));
        return false;
    }
    let cur = d.cursor_iter().line() as usize;
    let target = match how {
        "first" => starts.first().copied(),
        "last" => starts.last().copied(),
        "next" => starts.iter().copied().find(|s| *s > cur),
        _ => starts.iter().rev().copied().find(|s| *s < cur),
    };
    let Some(line) = target else {
        ed.toast(if how == "next" { crate::i18n::t("Keine weitere Abweichung") } else { crate::i18n::t("Keine vorherige Abweichung") });
        return false;
    };
    let it = line_iter(&d.buffer, line);
    d.buffer.place_cursor(&it);
    let v = d.active_view();
    v.scroll_to_mark(&d.buffer.get_insert(), 0.0, true, 0.0, 0.3);
    true
}

/// The block at (or after) the cursor of the active side.
fn block_at_cursor(ed: &Editor, diff: &Diff) -> Option<compare::Block> {
    let (d, left) = active_side(ed)?;
    let cur = d.cursor_iter().line() as usize;
    diff.blocks
        .iter()
        .find(|b| {
            let r = if left { &b.a } else { &b.b };
            (r.start <= cur && cur < r.end) || (r.is_empty() && r.start == cur)
        })
        .or_else(|| diff.blocks.iter().find(|b| (if left { b.a.start } else { b.b.start }) >= cur))
        .cloned()
}

/// "Übernehmen": the difference at the cursor from the other side into this
/// one (`to_left`: into the left document), ONE undo step. The new text comes
/// from `compare::take_block` (line breaks at the end of the file right; the
/// taken lines get the target's line ending unless line endings are compared);
/// only the part that really changes is replaced.
pub fn take(ed: &Rc<Editor>, to_left: bool) -> bool {
    let Some(diff) = fresh_diff(ed) else { return false };
    let (Some((a, b)), Some(blk)) = (compared(ed), block_at_cursor(ed, &diff)) else { return false };
    let (target, src_doc, tr, sr) = if to_left { (a, b, blk.a.clone(), blk.b.clone()) } else { (b, a, blk.b.clone(), blk.a.clone()) };
    let old = target.text();
    let nl = options(ed).ignore_eol.then(|| target.nl());
    let new = compare::take_block(&old, &src_doc.text(), tr, sr, nl);
    if new == old {
        return false;
    }
    // the changed middle (in characters): common start and end stay
    let (oc, nc): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let pre = oc.iter().zip(&nc).take_while(|(x, y)| x == y).count();
    let max_suf = oc.len().min(nc.len()) - pre;
    let suf = oc.iter().rev().zip(nc.iter().rev()).take(max_suf).take_while(|(x, y)| x == y).count();
    let insert: String = nc[pre..nc.len() - suf].iter().collect();
    let (so, eo) = (pre as i32, (oc.len() - suf) as i32);
    let done = target.edit(Origin::Command, |buf| {
        let mut s = buf.iter_at_offset(so);
        let mut e = buf.iter_at_offset(eo);
        buf.delete(&mut s, &mut e);
        let mut s = buf.iter_at_offset(so);
        buf.insert(&mut s, &insert);
    });
    if let Err(b) = done {
        ed.toast(b.de());
        return false;
    }
    refresh(ed);
    true
}

/// Starts a comparison of the current tab with the other view's tab (or asks).
pub fn compare_views(ed: &Rc<Editor>) {
    let Some(cur) = ed.current() else { return };
    let other = 1 - ed.active_pane.get();
    let other_doc = ed.tab_views()[other].selected_page().and_then(|p| ed.doc_for_page(&p)).filter(|d| d.id != cur.id);
    match other_doc {
        Some(o) => {
            let (l, r) = if ed.active_pane.get() == 0 { (cur, o) } else { (o, cur) };
            start(ed, &l, &r, false);
        }
        None => choose_and_compare(ed),
    }
}

/// "Vergleichen mit …": a list of the other tabs.
pub fn choose_and_compare(ed: &Rc<Editor>) {
    let Some(cur) = ed.current() else { return };
    let others: Vec<Rc<Document>> = ed.docs_in_tab_order().into_iter().filter(|d| d.id != cur.id).collect();
    if others.is_empty() {
        ed.toast(crate::i18n::t("Kein weiterer Tab zum Vergleichen"));
        return;
    }
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    for d in &others {
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&d.title()).as_str())
            .subtitle(glib::markup_escape_text(&d.folder().unwrap_or_else(|| crate::i18n::t("nicht gespeichert").into())).as_str())
            .activatable(true)
            .build();
        row.set_widget_name(&d.id.to_string());
        list.append(&row);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&gtk::Label::builder().label(crate::tr!("„{}“ vergleichen mit:", cur.title())).xalign(0.0).wrap(true).build());
    content.append(&list);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&gtk::ScrolledWindow::builder().child(&content).propagate_natural_height(true).hscrollbar_policy(gtk::PolicyType::Never).build()));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Vergleichen mit")).content_width(420).child(&tv).build();
    let (w, dl) = (Rc::downgrade(ed), dialog.clone());
    list.connect_row_activated(move |_, row| {
        let Some(ed) = w.upgrade() else { return };
        let id: u32 = row.widget_name().parse().unwrap_or(0);
        dl.close();
        if let Some(o) = ed.doc_by_id(id) {
            start(&ed, &cur, &o, false);
        }
    });
    dialog.present(Some(&ed.window));
}

/// A read-only tab with `text` (saved / committed version) to compare with.
fn temp_doc(ed: &Rc<Editor>, of: &Document, label: &str, text: &str) -> Rc<Document> {
    let d = ed.add_document(ed.make_doc(format!("{} ({label})", of.title())));
    d.set_initial_text(text);
    d.encoding.set(of.encoding.get());
    d.eol.set(of.eol.get());
    d.buffer.set_language(of.buffer.language().as_ref());
    d.user_readonly.set(true);
    // never in the session or the emergency save (round 18)
    d.temp.set(true);
    d.sync_editable();
    ed.update_tab(&d);
    d
}

/// "Mit gespeicherter Version vergleichen".
pub fn compare_saved(ed: &Rc<Editor>) {
    let Some(cur) = ed.current() else { return };
    let Some(file) = cur.file.borrow().clone() else {
        ed.toast(crate::i18n::t("Das Dokument wurde noch nie gespeichert"));
        return;
    };
    let ed2 = ed.clone();
    glib::spawn_future_local(async move {
        let bytes = match crate::safeopen::inspect(&file).await {
            Err(r) => Err(r.message()),
            Ok(_) => crate::safeopen::read_capped(&file, compare::MAX_BYTES as u64, std::time::Duration::from_secs(60)).await,
        };
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => {
                ed2.show_error(crate::i18n::t("Vergleichen nicht möglich"), &crate::tr!("Die gespeicherte Datei ließ sich nicht lesen.\n\n{e}"));
                return;
            }
        };
        match crate::textio::decode(&bytes, Some(cur.encoding.get())) {
            Ok(dec) => {
                let t = temp_doc(&ed2, &cur, crate::i18n::t("gespeichert"), &dec.text);
                start(&ed2, &cur, &t, true);
            }
            Err(e) => ed2.show_error(crate::i18n::t("Vergleichen nicht möglich"), &e.to_string()),
        }
    });
}

/// "Mit letztem Commit vergleichen" (git, read with gix – no program started).
pub fn compare_git(ed: &Rc<Editor>) {
    let Some(cur) = ed.current() else { return };
    let Some(path) = cur.path() else {
        ed.toast(crate::i18n::t("Das Dokument ist keine lokale Datei"));
        return;
    };
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(compare::git_head_version(&path));
    });
    let ed2 = ed.clone();
    glib::spawn_future_local(async move {
        let Ok(r) = rx.recv().await else { return };
        match r.and_then(|bytes| crate::textio::decode(&bytes, Some(cur.encoding.get())).map_err(|e| e.to_string())) {
            Ok(dec) => {
                let t = temp_doc(&ed2, &cur, "HEAD", &dec.text);
                start(&ed2, &cur, &t, true);
            }
            Err(e) => ed2.show_error(crate::i18n::t("Vergleichen mit git nicht möglich"), &e),
        }
    });
}

/// The actions of "Vergleichen".
pub fn install(ed: &Rc<Editor>) {
    let act = |name: &'static str, f: fn(&Rc<Editor>)| {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, _| {
            if let Some(ed) = w.upgrade() {
                f(&ed);
            }
        });
        ed.actions.add_action(&a);
    };
    act("compare", compare_views);
    act("compare-with", choose_and_compare);
    act("compare-saved", compare_saved);
    act("compare-git", compare_git);
    act("compare-end", end);
    act("compare-refresh", refresh);
    act("compare-next", |ed| {
        navigate(ed, "next");
    });
    act("compare-previous", |ed| {
        navigate(ed, "previous");
    });
    act("compare-first", |ed| {
        navigate(ed, "first");
    });
    act("compare-last", |ed| {
        navigate(ed, "last");
    });
    act("compare-take-left", |ed| {
        take(ed, true);
    });
    act("compare-take-right", |ed| {
        take(ed, false);
    });
    for (name, get, set) in [
        ("compare-ignore-space", (|s: &crate::settings::Settings| s.compare_ignore_space) as fn(&crate::settings::Settings) -> bool, (|s: &mut crate::settings::Settings, v| s.compare_ignore_space = v) as fn(&mut crate::settings::Settings, bool)),
        ("compare-ignore-case", |s| s.compare_ignore_case, |s, v| s.compare_ignore_case = v),
        ("compare-ignore-eol", |s| s.compare_ignore_eol, |s, v| s.compare_ignore_eol = v),
    ] {
        let a = gio::SimpleAction::new_stateful(name, None, &get(&ed.settings.borrow()).to_variant());
        let w = Rc::downgrade(ed);
        a.connect_change_state(move |a, v| {
            let (Some(ed), Some(on)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
            a.set_state(&on.to_variant());
            set(&mut ed.settings.borrow_mut(), on);
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            refresh(&ed);
        });
        ed.actions.add_action(&a);
    }
}

/// Whether the "Vergleichen" actions that need a comparison can run.
pub fn update_states(ed: &Editor) {
    let on = is_comparing(ed);
    for name in ["compare-end", "compare-refresh", "compare-next", "compare-previous", "compare-first", "compare-last", "compare-take-left", "compare-take-right"] {
        if let Some(a) = ed.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            a.set_enabled(on);
        }
    }
}
