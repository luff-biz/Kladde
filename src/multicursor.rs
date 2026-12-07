// SPDX-License-Identifier: GPL-3.0-or-later
//! Multiple cursors and column (rectangular) selection, Notepad++ style.
//!
//! Every view keeps its own selection state (`ViewSel` in `KladdeView`):
//! the main cursor is GTK's cursor (insert/selection-bound marks, plus its
//! virtual space kept here), further cursors are marks owned by the view,
//! and a rectangle is its own selection type: anchor and cursor as a line
//! (a mark, so the rectangle follows inserted and deleted lines) and an x in
//! pixels. Columns therefore follow what is drawn, like Scintilla: tabs, wide
//! characters and emoji are as wide as they look, positions are always
//! grapheme boundaries, short lines get virtual space (filled with spaces only
//! when typing). With soft wrapping the x position counts in the first
//! display row of each buffer line; folded (hidden) lines are left out of a
//! rectangle, and further cursors in folded lines go away.
//!
//! Every change that doesn't come from this module ends the rectangle of the
//! view it happened in; when GTK moves the main cursor itself (Ctrl+A, go to
//! line, a click, F2 …) the further cursors end too.
//!
//! An edit at many cursors is ONE undo step and is applied from the back of
//! the text to the front (`blockops::plan`). After undo/redo the cursors of
//! that edit come back. Extra cursors and the rectangle are drawn by
//! `KladdeView::snapshot_layer` (not with tags).

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use sourceview5::prelude::*;

use crate::blockops::{self, CaretCtx, Edit, MultiOp};
use crate::document::Document;
use crate::editor::Editor;
use crate::kview::KladdeView;
use crate::macro_rec::{Op, Origin, Scope, Step};
use crate::selection::{Range, Ranges};

/// MIME type that marks a copied block (like Visual Studio / Notepad++).
pub const BLOCK_MIME: &str = "MSDEVColumnSelect";

/// A further cursor of a view.
pub struct Caret {
    pub anchor: gtk::TextMark,
    pub cursor: gtk::TextMark,
    pub vanchor: u32,
    pub vcursor: u32,
}

/// A rectangle: lines (marks at the line starts) and x positions in buffer
/// pixel coordinates.
#[derive(Clone)]
pub struct RectSel {
    pub anchor: gtk::TextMark,
    pub anchor_x: i32,
    pub cursor: gtk::TextMark,
    pub cursor_x: i32,
}

impl RectSel {
    fn lines(&self, buf: &gtk::TextBuffer) -> (i32, i32) {
        (buf.iter_at_mark(&self.anchor).line(), buf.iter_at_mark(&self.cursor).line())
    }
}

/// The selection state of one view.
#[derive(Default)]
pub struct ViewSel {
    pub extras: Vec<Caret>,
    pub rect: Option<RectSel>,
    /// virtual cells of the main cursor (anchor, cursor)
    pub primary_v: (u32, u32),
    /// the main cursor while another view of the same buffer has the focus
    pub saved: Option<(gtk::TextMark, gtk::TextMark)>,
}

/// Cursors of one multi edit (or macro run), for undo/redo.
pub struct UndoCarets {
    pub stamp: u64,
    pub before: (Vec<Range>, usize),
    pub after: (Vec<Range>, usize),
}

thread_local! {
    /// round 27: text typed at several cursors goes in right now (a key or an input method)
    static TYPING: Cell<bool> = const { Cell::new(false) };
    /// > 0 while this module changes the buffer or moves the cursor itself
    static BUSY: Cell<u32> = const { Cell::new(0) };
    /// the input-method context whose "commit" signal is being emitted right
    /// now (set by an emission hook BEFORE GTK inserts the text, cleared by a
    /// handler after it) – the one source of truth for "this change is a commit"
    static COMMITTING: Cell<usize> = const { Cell::new(0) };
    /// number of commits so far (did the input method commit during a key?)
    static COMMITS: Cell<u64> = const { Cell::new(0) };
    /// the commit's text was taken over (it goes to every cursor shortly);
    /// keys that waited for it run after that
    static DEFERRED: Cell<bool> = const { Cell::new(false) };
    /// the input method took a key and its commit hasn't come yet (dead key,
    /// IBus delivering later) – only used to keep the order of later keys
    static KEY_PENDING: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    /// that key was a dead key / compose key: a compose sequence is open
    static KEY_DEAD: Cell<bool> = const { Cell::new(false) };
    /// keys that came while such a commit was still due; they run after it
    static AFTER_COMMIT: std::cell::RefCell<Vec<Box<dyn FnOnce()>>> = std::cell::RefCell::new(Vec::new());
    /// the fallback timer for those keys (one at a time)
    static WAIT_TIMER: std::cell::RefCell<Option<glib::SourceId>> = const { std::cell::RefCell::new(None) };
}

/// How long a commit of the input method is waited for (key order only).
const IME_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The emission hook: remembers which input-method context commits.
unsafe extern "C" fn commit_hook(
    _hint: *mut glib::gobject_ffi::GSignalInvocationHint,
    n: std::os::raw::c_uint,
    params: *const glib::gobject_ffi::GValue,
    _data: glib::ffi::gpointer,
) -> glib::ffi::gboolean {
    if n >= 1 && !params.is_null() {
        // SAFETY: the first parameter of a signal emission is the instance
        let obj = unsafe { glib::gobject_ffi::g_value_get_object(params) };
        let was = COMMITTING.with(|c| c.replace(obj as usize));
        COMMITS.with(|c| c.set(c.get() + 1));
        if was == 0 {
            // a context nobody here watches (an entry): forget it soon
            glib::idle_add_local_once(commit_finished);
        }
    }
    glib::ffi::GTRUE
}

/// Installs the "commit" emission hook of GtkIMContext (once).
pub fn install_commit_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use glib::translate::IntoGlib;
        // SAFETY: plain GObject signal API with a static hook function
        unsafe {
            let ty = <gtk::IMContext as glib::prelude::StaticType>::static_type().into_glib();
            let id = glib::gobject_ffi::g_signal_lookup(c"commit".as_ptr(), ty);
            if id != 0 {
                glib::gobject_ffi::g_signal_add_emission_hook(id, 0, Some(commit_hook), std::ptr::null_mut(), None);
            }
        }
    });
}

/// The input-method context of a text view (GTK keeps it in the view's key
/// controller).
pub fn view_im_context(view: &sourceview5::View) -> Option<gtk::IMContext> {
    let controllers = view.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|i| controllers.item(i).and_downcast::<gtk::EventControllerKey>())
        .find_map(|k| k.im_context())
}

/// Watches the view's input method: after GTK has handled a commit the flag
/// goes, and keys that waited for it run (whatever path the commit took:
/// several cursors, one cursor, a change by Kladde++).
pub fn watch_commit(view: &sourceview5::View) {
    install_commit_hook();
    if let Some(ctx) = view_im_context(view) {
        // connected after GtkTextView's own handler, so it runs after it
        ctx.connect_commit(|_, _| {
            commit_finished();
            if !DEFERRED.with(|d| d.replace(false)) {
                ime_done();
            }
        });
    }
}

/// True while the view's own input method is committing text – a change of
/// the buffer now belongs to that commit (also its deletion of a selection or,
/// in overwrite mode, of the next character).
pub fn in_commit_of(view: &sourceview5::View) -> bool {
    let c = COMMITTING.with(|c| c.get());
    c != 0 && view_im_context(view).is_some_and(|ctx| ctx.as_ptr() as usize == c)
}

/// Round 27: runs `f` as typing (a key or an input method at several cursors).
fn typed<R>(f: impl FnOnce() -> R) -> R {
    let was = TYPING.with(|t| t.replace(true));
    let r = f();
    TYPING.with(|t| t.set(was));
    r
}

/// Whether text typed at several cursors goes in right now (tags.rs).
pub fn typing() -> bool {
    TYPING.with(|t| t.get())
}

/// The commit's text is taken over (inserted at every cursor shortly).
pub fn commit_deferred() {
    DEFERRED.with(|d| d.set(true));
}

/// The commit is over.
fn commit_finished() {
    COMMITTING.with(|c| c.set(0));
}

/// Text from the view's input method as it arrives without a key press (the
/// Wayland text-input protocol: the compositor composes "´ + e" itself) – for
/// the checks: emits "commit" on the view's own input-method context.
pub fn emit_commit(view: &sourceview5::View, text: &str) -> bool {
    match view_im_context(view) {
        Some(ctx) => {
            ctx.emit_by_name::<()>("commit", &[&text]);
            true
        }
        None => false,
    }
}

/// Lets the input method see a key first. True when it took the key; when it
/// committed nothing yet, the key waits for its commit (dead key, IBus).
fn ime_filter(view: &sourceview5::View, ev: &gdk::Event, key: gdk::Key) -> bool {
    let before = COMMITS.with(|c| c.get());
    if !view.im_context_filter_keypress(ev) {
        return false;
    }
    if COMMITS.with(|c| c.get()) == before {
        let dead = key.name().is_some_and(|n| n.starts_with("dead_")) || key == gdk::Key::Multi_key;
        ime_key_taken(dead);
    }
    true
}

/// The input method took a key without committing yet.
pub fn ime_key_taken(dead: bool) {
    KEY_PENDING.with(|c| c.set(Some(std::time::Instant::now() + IME_WAIT)));
    KEY_DEAD.with(|c| c.set(dead));
}

/// True while a key the input method took is still waiting for its commit.
pub fn ime_key_pending() -> bool {
    KEY_PENDING.with(|c| c.get().is_some_and(|t| std::time::Instant::now() < t))
}

/// The commit arrived (or no longer matters): keys that waited for it run
/// now, in order; the fallback timer goes.
pub fn ime_done() {
    KEY_PENDING.with(|c| c.set(None));
    KEY_DEAD.with(|c| c.set(false));
    if let Some(id) = WAIT_TIMER.with(|t| t.borrow_mut().take()) {
        remove_source(id);
    }
    // in order; keys that arrive while these run queue behind them
    loop {
        let next = AFTER_COMMIT.with(|q| {
            let mut q = q.borrow_mut();
            (!q.is_empty()).then(|| q.remove(0))
        });
        match next {
            Some(f) => f(),
            None => break,
        }
    }
}

/// For checks: the commit's time is up, but the waiting keys are still queued.
pub fn ime_forget_pending() {
    KEY_PENDING.with(|c| c.set(None));
}

/// Number of keys waiting for a commit (for checks).
pub fn waiting_keys() -> usize {
    AFTER_COMMIT.with(|q| q.borrow().len())
}

/// An arrow key after a dead key (an open compose sequence) ends that
/// sequence instead of waiting for it. True when it did.
pub fn cancel_compose(view: &sourceview5::View) -> bool {
    if !ime_key_pending() {
        return false;
    }
    let preedit = view_im_context(view).is_some_and(|ctx| !ctx.preedit_string().0.is_empty());
    if !(KEY_DEAD.with(|c| c.get()) || preedit) {
        return false; // a normal key whose commit is on its way: wait for it
    }
    view.reset_im_context();
    ime_done();
    true
}

/// Whether a fallback timer for waiting keys exists (for checks).
pub fn wait_timer_raw() -> Option<u32> {
    WAIT_TIMER.with(|t| t.borrow().as_ref().map(|id| id.as_raw()))
}

/// Runs `f` now, or – while a key the input method took still waits for its
/// commit (IBus delivers it later) – right after that commit, so "abc⏎" never
/// becomes "ab⏎c". Without a commit within 300 ms after the LAST key the keys
/// run anyway (each new waiting key replaces the previous timer).
pub fn run_after_commit(f: impl FnOnce() + 'static) {
    // never past a key that is still waiting (also when the commit's time is up)
    if !ime_key_pending() && AFTER_COMMIT.with(|q| q.borrow().is_empty()) {
        f();
        return;
    }
    AFTER_COMMIT.with(|q| q.borrow_mut().push(Box::new(f)));
    if let Some(old) = WAIT_TIMER.with(|t| t.borrow_mut().take()) {
        remove_source(old);
    }
    let id = glib::timeout_add_local_once(std::time::Duration::from_millis(300), || {
        WAIT_TIMER.with(|t| t.borrow_mut().take());
        if AFTER_COMMIT.with(|q| !q.borrow().is_empty()) {
            ime_done();
        }
    });
    WAIT_TIMER.with(|t| *t.borrow_mut() = Some(id));
}

/// `run_after_commit` for a key of a tab: the waiting key holds only weak
/// references and is dropped when its tab/document is gone by then.
pub fn later(ed: &Rc<Editor>, d: &Rc<Document>, view: &sourceview5::View, f: impl FnOnce(&Rc<Editor>, &Rc<Document>, &sourceview5::View) + 'static) {
    let (we, wd, wv) = (Rc::downgrade(ed), Rc::downgrade(d), view.downgrade());
    run_after_commit(move || {
        let (Some(ed), Some(d), Some(view)) = (we.upgrade(), wd.upgrade(), wv.upgrade()) else { return };
        if ed.doc_by_id(d.id).is_none() || view.buffer() != *d.buffer.upcast_ref::<gtk::TextBuffer>() {
            return; // the tab was closed (or the second view let go of it) meanwhile
        }
        f(&ed, &d, &view);
    });
}

/// Removes a timeout only when it still exists (removing a finished one panics).
pub fn remove_source(id: glib::SourceId) {
    if glib::MainContext::default().find_source_by_id(&id).is_some() {
        id.remove();
    }
}

fn busy<R>(f: impl FnOnce() -> R) -> R {
    BUSY.with(|b| b.set(b.get() + 1));
    let r = f();
    BUSY.with(|b| b.set(b.get() - 1));
    r
}

fn is_busy() -> bool {
    BUSY.with(|b| b.get() > 0)
}

fn kv(view: &sourceview5::View) -> Option<&KladdeView> {
    view.downcast_ref::<KladdeView>()
}

/// True when the view has further cursors or a rectangle.
pub fn is_multi(view: &sourceview5::View) -> bool {
    kv(view).is_some_and(|k| {
        let s = k.sel().borrow();
        !s.extras.is_empty() || s.rect.is_some()
    })
}

pub fn has_rect(view: &sourceview5::View) -> bool {
    kv(view).is_some_and(|k| k.sel().borrow().rect.is_some())
}

fn delete_marks(buf: &gtk::TextBuffer, marks: &[&gtk::TextMark]) {
    for m in marks {
        if !m.is_deleted() {
            buf.delete_mark(*m);
        }
    }
}

fn drop_rect(view: &sourceview5::View) {
    let Some(k) = kv(view) else { return };
    let r = k.sel().borrow_mut().rect.take();
    if let Some(r) = r {
        delete_marks(&view.buffer(), &[&r.anchor, &r.cursor]);
    }
    k.queue_draw();
}

/// Back to one cursor (also removes the view's marks).
pub fn clear(view: &sourceview5::View) {
    let Some(k) = kv(view) else { return };
    let buf = view.buffer();
    let extras: Vec<Caret> = k.sel().borrow_mut().extras.drain(..).collect();
    for c in extras {
        delete_marks(&buf, &[&c.anchor, &c.cursor]);
    }
    k.sel().borrow_mut().primary_v = (0, 0);
    drop_rect(view);
}

/// The second view closes: all its marks go.
pub fn forget_view(view: &sourceview5::View) {
    clear(view);
    let Some(k) = kv(view) else { return };
    let saved = k.sel().borrow_mut().saved.take();
    if let Some((a, c)) = saved {
        delete_marks(&view.buffer(), &[&a, &c]);
    }
}

// ---------------------------------------------------------------------------
// geometry
// ---------------------------------------------------------------------------

/// Width of one cell (a digit / space of the monospace font) in pixels.
pub fn cell_width(view: &sourceview5::View) -> f64 {
    let m = view.pango_context().metrics(None, None);
    (m.approximate_digit_width() as f64 / gtk::pango::SCALE as f64).max(1.0)
}

/// The position at pixel `x` in buffer line `line` (nearest grapheme
/// boundary) and the virtual cells when `x` lies beyond the line's end,
/// searched by x in the line's first display row (no y lookup: heights of
/// lines GTK hasn't laid out yet are estimates, x positions are exact).
pub fn pos_at_x(view: &sourceview5::View, buf: &gtk::TextBuffer, line: i32, x: i32) -> (gtk::TextIter, u32) {
    let Some(start) = buf.iter_at_line(line) else { return (buf.end_iter(), 0) };
    let row = view.iter_location(&start).y();
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    let past = |o: i32| {
        let r = view.iter_location(&buf.iter_at_offset(o));
        r.y() != row || r.x() >= x
    };
    let (mut lo, mut hi) = (start.offset(), end.offset());
    if !past(hi) {
        let er = view.iter_location(&end);
        let v = ((x - er.x()) as f64 / cell_width(view)).round().max(0.0) as u32;
        return (end, v);
    }
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if past(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let mut it = buf.iter_at_offset(lo);
    if !it.is_cursor_position() {
        it.backward_cursor_position();
    }
    if it.offset() > start.offset() {
        let mut prev = it;
        prev.backward_cursor_position();
        let (px, ix) = (view.iter_location(&prev).x(), view.iter_location(&it).x());
        if view.iter_location(&it).y() != row || (x - px) < (ix - x) {
            it = prev;
        }
    }
    (it, 0)
}

/// Pixel x of a position plus virtual cells.
fn x_of(view: &sourceview5::View, it: &gtk::TextIter, v: u32) -> i32 {
    view.iter_location(it).x() + (v as f64 * cell_width(view)).round() as i32
}

/// The buffer line at a y position (buffer coordinates) – also when x lies
/// beyond the end of a short line.
fn line_at(view: &sourceview5::View, y: i32) -> i32 {
    view.line_at_y(y.max(0)).0.line()
}

/// The rows of a rectangle (hidden lines left out), each as a range with
/// virtual space, and the index of the cursor row. Empty when no row is left.
fn rect_ranges(view: &sourceview5::View, d: &Document, r: &RectSel) -> (Vec<Range>, usize) {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let (al, cl) = r.lines(&buf);
    let (top, bottom) = (al.min(cl), al.max(cl));
    let (left, right) = (r.anchor_x.min(r.cursor_x), r.anchor_x.max(r.cursor_x));
    let forward = r.cursor_x >= r.anchor_x;
    let mut out = Vec::new();
    let mut primary = 0;
    for line in top..=bottom.min(buf.line_count() - 1) {
        if d.is_line_hidden(line) {
            continue;
        }
        let (s, vs) = pos_at_x(view, &buf, line, left);
        let (e, ve) = pos_at_x(view, &buf, line, right);
        if line == cl {
            primary = out.len();
        }
        out.push(if forward {
            Range { anchor: s.offset(), cursor: e.offset(), vanchor: vs, vcursor: ve }
        } else {
            Range { anchor: e.offset(), cursor: s.offset(), vanchor: ve, vcursor: vs }
        });
    }
    (out, primary)
}

// ---------------------------------------------------------------------------
// reading and setting the cursors
// ---------------------------------------------------------------------------

/// All ranges of the view – the main cursor and further ones, or the
/// rectangle's rows – merged (duplicates and cursors inside or at the edge of
/// a selection melt) and the index of the main one. Never empty: an empty
/// rectangle (its rows deleted or folded) ends and GTK's cursor is used.
pub fn ranges(view: &sourceview5::View, d: &Document) -> (Vec<Range>, usize) {
    let buf = &d.buffer;
    let rect = kv(view).and_then(|k| k.sel().borrow().rect.clone());
    if let Some(r) = rect {
        let (rows, p) = rect_ranges(view, d, &r);
        if !rows.is_empty() {
            let p = p.min(rows.len() - 1);
            return Ranges::new(rows, p).into_parts();
        }
        drop_rect(view);
    }
    let ins = buf.iter_at_mark(&buf.get_insert()).offset();
    let bound = buf.iter_at_mark(&buf.selection_bound()).offset();
    let (va, vc) = kv(view).map(|k| k.sel().borrow().primary_v).unwrap_or((0, 0));
    let mut v = vec![Range { anchor: bound, cursor: ins, vanchor: if ins == bound { vc } else { va }, vcursor: vc }];
    if let Some(k) = kv(view) {
        // further cursors in folded lines go away
        let mut gone = Vec::new();
        for (i, c) in k.sel().borrow().extras.iter().enumerate() {
            if c.anchor.is_deleted() || c.cursor.is_deleted() {
                gone.push(i);
                continue;
            }
            let cur = buf.iter_at_mark(&c.cursor);
            if d.is_line_hidden(cur.line()) {
                gone.push(i);
                continue;
            }
            v.push(Range { anchor: buf.iter_at_mark(&c.anchor).offset(), cursor: cur.offset(), vanchor: c.vanchor, vcursor: c.vcursor });
        }
        if !gone.is_empty() {
            let removed: Vec<Caret> = {
                let mut s = k.sel().borrow_mut();
                gone.into_iter().rev().map(|i| s.extras.remove(i)).collect()
            };
            for c in removed {
                delete_marks(buf.upcast_ref(), &[&c.anchor, &c.cursor]);
            }
        }
    }
    Ranges::new(v, 0).into_parts()
}

/// Sets the view's cursors (merged; the main one becomes GTK's cursor and
/// keeps its virtual space).
pub fn set_ranges(view: &sourceview5::View, d: &Document, list: Vec<Range>, primary: usize) {
    let merged = Ranges::new(list, primary);
    let buf = &d.buffer;
    let p = merged.primary();
    busy(|| {
        let Some(k) = kv(view) else {
            buf.select_range(&buf.iter_at_offset(p.cursor), &buf.iter_at_offset(p.anchor));
            return;
        };
        drop_rect(view);
        let mut old: Vec<Caret> = k.sel().borrow_mut().extras.drain(..).collect();
        let mut fresh = Vec::new();
        for r in merged.iter().filter(|r| **r != p) {
            let (a, c) = (buf.iter_at_offset(r.anchor), buf.iter_at_offset(r.cursor));
            // marks are reused (creating 10 000 new ones on every key would be slow)
            let caret = match old.pop() {
                Some(m) if !m.anchor.is_deleted() && !m.cursor.is_deleted() => {
                    buf.move_mark(&m.anchor, &a);
                    buf.move_mark(&m.cursor, &c);
                    Caret { vanchor: r.vanchor, vcursor: r.vcursor, ..m }
                }
                _ => Caret {
                    anchor: buf.create_mark(None, &a, false),
                    cursor: buf.create_mark(None, &c, false),
                    vanchor: r.vanchor,
                    vcursor: r.vcursor,
                },
            };
            fresh.push(caret);
        }
        for c in old {
            delete_marks(buf.upcast_ref(), &[&c.anchor, &c.cursor]);
        }
        {
            let mut s = k.sel().borrow_mut();
            s.extras = fresh;
            s.primary_v = (p.vanchor, p.vcursor);
        }
        buf.select_range(&buf.iter_at_offset(p.cursor), &buf.iter_at_offset(p.anchor));
        k.restart_blink();
        k.queue_draw();
    });
}

/// Paket F: a rectangular selection between two positions (their visual
/// columns) – "Spaltenauswahl beginnen/beenden".
pub fn select_rect_between(view: &sourceview5::View, d: &Document, a: &gtk::TextIter, b: &gtk::TextIter) {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let tab = view.tab_width().max(1);
    let (ac, bc) = (crate::columns::column_of(&buf, a, tab), crate::columns::column_of(&buf, b, tab));
    set_rect(view, d, a.line(), x_at_col(view, &buf, a.line(), ac), b.line(), x_at_col(view, &buf, b.line(), bc));
}

fn set_rect(view: &sourceview5::View, d: &Document, anchor_line: i32, anchor_x: i32, cursor_line: i32, cursor_x: i32) {
    let Some(k) = kv(view) else { return };
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    busy(|| {
        let extras: Vec<Caret> = k.sel().borrow_mut().extras.drain(..).collect();
        for c in extras {
            delete_marks(&buf, &[&c.anchor, &c.cursor]);
        }
        k.sel().borrow_mut().primary_v = (0, 0);
        let at = |l: i32| buf.iter_at_line(l).unwrap_or_else(|| buf.end_iter());
        let existing = k.sel().borrow().rect.clone();
        let rect = match existing {
            Some(r) if !r.anchor.is_deleted() && !r.cursor.is_deleted() => {
                buf.move_mark(&r.anchor, &at(anchor_line));
                buf.move_mark(&r.cursor, &at(cursor_line));
                RectSel { anchor_x, cursor_x, ..r }
            }
            _ => RectSel {
                anchor: buf.create_mark(None, &at(anchor_line), false),
                anchor_x,
                cursor: buf.create_mark(None, &at(cursor_line), false),
                cursor_x,
            },
        };
        k.sel().borrow_mut().rect = Some(rect);
        // GTK's cursor sits at the rectangle's cursor (scrolling, status bar)
        let (it, _) = pos_at_x(view, &buf, cursor_line, cursor_x);
        buf.place_cursor(&it);
        view.scroll_to_iter(&mut it.clone(), 0.0, false, 0.0, 0.0);
        k.restart_blink();
        k.queue_draw();
    });
}

/// The cursors of the active view of a document (for MCP and searches).
pub fn all_ranges(d: &Document) -> (Vec<Range>, usize) {
    ranges(&d.active_view(), d)
}

/// Undo/redo history entry for cursors set by someone else (a macro run).
pub fn record_undo(d: &Document, before: (Vec<Range>, usize), after: (Vec<Range>, usize)) {
    d.multi_undo.borrow_mut().push(UndoCarets { stamp: d.edits.get(), before, after });
    d.multi_redo.borrow_mut().clear();
}

// ---------------------------------------------------------------------------
// editing at every cursor
// ---------------------------------------------------------------------------

/// `context` that also marks a cursor between an automatic pair "()" (for
/// Backspace with automatic brackets on).
fn context_pairs(d: &Document, r: Range, pairs: bool) -> CaretCtx {
    let it = d.buffer.iter_at_offset(r.cursor);
    let mut p = it;
    let prev_len = if p.backward_cursor_position() { (it.offset() - p.offset()) as usize } else { 0 };
    let mut n = it;
    let next_len = if n.forward_cursor_position() { (n.offset() - it.offset()) as usize } else { 0 };
    let mut pw = it;
    let prev_word_len = if pw.backward_visible_word_start() { (it.offset() - pw.offset()) as usize } else { prev_len };
    let mut nw = it;
    let next_word_len = if nw.forward_visible_word_end() { (nw.offset() - it.offset()) as usize } else { next_len };
    let pair_next = if pairs && r.is_empty() && r.vcursor == 0 && prev_len > 0 {
        let prev_c = d.buffer.iter_at_offset(r.cursor - prev_len as i32).char();
        if blockops::is_pair(prev_c, it.char()) { next_len } else { 0 }
    } else {
        0
    };
    CaretCtx { range: r, prev_len, next_len, prev_word_len, next_word_len, pair_next }
}

/// True when a bookmark, a mark (Ctrl+M) or a fold lies between two offsets
/// (a replacement of that span would move them).
fn marks_in_span(view: &sourceview5::View, d: &Document, lo: i32, hi: i32) -> bool {
    let buf = &d.buffer;
    if !d.folds.borrow().is_empty() {
        return true;
    }
    // further cursors, a rectangle or the kept main cursor of the other view
    let inside = |m: &gtk::TextMark| !m.is_deleted() && (lo..=hi).contains(&buf.iter_at_mark(m).offset());
    for other in d.views().iter().filter(|v| *v != view) {
        if let Some(k) = kv(other) {
            let s = k.sel().borrow();
            if s.extras.iter().any(|c| inside(&c.anchor) || inside(&c.cursor))
                || s.rect.as_ref().is_some_and(|r| inside(&r.anchor) || inside(&r.cursor))
                || s.saved.as_ref().is_some_and(|(a, c)| inside(a) || inside(c))
            {
                return true;
            }
        }
    }
    if d.bookmark_lines().iter().any(|l| {
        let o = buf.iter_at_line(*l).map(|i| i.offset()).unwrap_or(-1);
        o >= lo && o <= hi
    }) {
        return true;
    }
    for i in 1..=5 {
        if let Some(tag) = buf.tag_table().lookup(&format!("kladde-mark-{i}")) {
            let mut it = buf.iter_at_offset(lo);
            if it.has_tag(&tag) || (it.forward_to_tag_toggle(Some(&tag)) && it.offset() <= hi) {
                return true;
            }
        }
    }
    false
}

/// Applies `edits` as one replacement of their span.
fn replace_span(buf: &sourceview5::Buffer, edits: &[Edit]) {
    let Some(lo) = edits.iter().map(|e| e.pos).min() else { return };
    let hi = edits.iter().map(|e| e.pos + e.del).max().unwrap_or(lo);
    let mut s = buf.iter_at_offset(lo as i32);
    let mut e = buf.iter_at_offset(hi as i32);
    let old = buf.text(&s, &e, true).to_string();
    let rel: Vec<Edit> = edits.iter().map(|x| Edit { pos: x.pos - lo, del: x.del, ins: x.ins.clone() }).collect();
    let new = blockops::apply(&old, &rel);
    buf.delete(&mut s, &mut e);
    buf.insert(&mut s, &new);
}

/// Applies planned edits (sorted from the back) as ONE undo step and sets the
/// new cursors; the cursors before and after go into the undo history.
fn apply_plan(view: &sourceview5::View, d: &Document, before: (Vec<Range>, usize), edits: &[Edit], after: Vec<Range>) -> bool {
    let sel = Ranges::new(before.0.clone(), before.1);
    let primary = before.1;
    let span = edits.len() > blockops::SPAN_THRESHOLD && {
        let lo = edits.iter().map(|e| e.pos).min().unwrap_or(0) as i32;
        let hi = edits.iter().map(|e| e.pos + e.del).max().unwrap_or(0) as i32;
        blockops::use_span(edits.len(), marks_in_span(view, d, lo, hi))
    };
    let ok = busy(|| {
        d.edit_in(view, &sel, Origin::Command, |buf| {
            if span {
                replace_span(buf, edits);
                return;
            }
            for e in edits {
                if e.del == 0 && e.ins.is_empty() {
                    continue;
                }
                let mut s = buf.iter_at_offset(e.pos as i32);
                if e.del > 0 {
                    let mut end = buf.iter_at_offset((e.pos + e.del) as i32);
                    buf.delete(&mut s, &mut end);
                }
                if !e.ins.is_empty() {
                    buf.insert(&mut s, &e.ins);
                }
            }
        })
        .is_ok()
    });
    if !ok {
        return false;
    }
    set_ranges(view, d, after.clone(), primary.min(after.len().saturating_sub(1)));
    let mut h = d.multi_undo.borrow_mut();
    h.push(UndoCarets { stamp: d.edits.get(), before, after: (after, primary) });
    if h.len() > 200 {
        h.remove(0);
    }
    d.multi_redo.borrow_mut().clear();
    true
}

/// Text to insert with line breaks as in the buffer ("\n"), so that the
/// planned cursor positions match what GTK inserts.
fn normalized(text: &str) -> String {
    crate::textio::normalize_eol(text)
}

/// `op` at every cursor of the view.
pub fn edit_all(view: &sourceview5::View, d: &Document, op: &MultiOp) -> bool {
    edit_all_pairs(view, d, op, false)
}

/// `edit_all`; with `pairs` Backspace between an automatic pair removes both.
pub fn edit_all_pairs(view: &sourceview5::View, d: &Document, op: &MultiOp, pairs: bool) -> bool {
    // line breaks in inserted text: the document's ending (planned positions
    // count exactly what goes in)
    let nl = |t: &str| crate::textio::with_eol(&normalized(t), d.eol.get());
    let op = match op {
        MultiOp::Insert(t) => MultiOp::Insert(nl(t)),
        MultiOp::InsertEach(ts) => MultiOp::InsertEach(ts.iter().map(|t| nl(t)).collect()),
        MultiOp::Newline(ts) => MultiOp::Newline(ts.iter().map(|t| nl(t)).collect()),
        other => other.clone(),
    };
    let (list, primary) = ranges(view, d);
    // the plan works in position order (InsertEach texts follow it as well)
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|&i| (list[i].start(), list[i].end()));
    let ctx: Vec<CaretCtx> = order.iter().map(|&i| context_pairs(d, list[i], pairs)).collect();
    let (edits, new_sorted) = blockops::plan(&ctx, &op);
    let mut new = vec![Range::default(); list.len()];
    for (k, &i) in order.iter().enumerate() {
        new[i] = new_sorted[k];
    }
    apply_plan(view, d, (list, primary), &edits, new)
}

/// Undo/redo: the cursors of the multi edit that was taken back come back.
pub fn after_undo(view: &sourceview5::View, d: &Document, stamp_before: u64, redo: bool) {
    let (from, to) = if redo { (&d.multi_redo, &d.multi_undo) } else { (&d.multi_undo, &d.multi_redo) };
    let top = from.borrow().last().map(|u| u.stamp);
    if top != Some(stamp_before) {
        return;
    }
    let Some(mut u) = from.borrow_mut().pop() else { return };
    let (list, p) = if redo { u.after.clone() } else { u.before.clone() };
    let max = d.buffer.char_count();
    let list: Vec<Range> = list.into_iter().filter(|r| r.end() <= max).collect();
    if !list.is_empty() {
        let p = p.min(list.len() - 1);
        set_ranges(view, d, list, p);
    }
    u.stamp = d.edits.get();
    to.borrow_mut().push(u);
}

// ---------------------------------------------------------------------------
// moving every cursor
// ---------------------------------------------------------------------------

fn next_visible_line(d: &Document, line: i32, dir: i32) -> Option<i32> {
    let mut l = line + dir;
    while l >= 0 && l < d.buffer.line_count() {
        if !d.is_line_hidden(l) {
            return Some(l);
        }
        l += dir;
    }
    None
}

/// Arrow keys, Home/End (Ctrl: by word / whole document) at every cursor.
pub fn move_all(view: &sourceview5::View, d: &Document, name: &str, shift: bool, ctrl: bool) {
    let (list, primary) = ranges(view, d);
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let moved: Vec<Range> = list
        .iter()
        .map(|r| {
            let mut it = buf.iter_at_offset(r.cursor);
            let collapse = !shift && !r.is_empty();
            match name {
                "left" if collapse => it = buf.iter_at_offset(r.start()),
                "right" if collapse => it = buf.iter_at_offset(r.end()),
                "left" => {
                    if ctrl {
                        it.backward_visible_word_start();
                    } else {
                        it.backward_cursor_position();
                    }
                }
                "right" => {
                    if ctrl {
                        it.forward_visible_word_end();
                    } else {
                        it.forward_cursor_position();
                    }
                }
                "up" | "down" => {
                    let x = x_of(view, &it, r.vcursor);
                    if let Some(l) = next_visible_line(d, it.line(), if name == "up" { -1 } else { 1 }) {
                        it = pos_at_x(view, &buf, l, x).0;
                    }
                }
                "home" if ctrl => it = buf.start_iter(),
                "end" if ctrl => it = buf.end_iter(),
                "home" => {
                    let mut first = it;
                    first.set_line_offset(0);
                    let start = first;
                    while !first.ends_line() && first.char().is_whitespace() {
                        first.forward_char();
                    }
                    it = if it.offset() == first.offset() { start } else { first };
                }
                "end" => {
                    if !it.ends_line() {
                        it.forward_to_line_end();
                    }
                }
                _ => {}
            }
            if shift {
                Range { anchor: r.anchor, cursor: it.offset(), vanchor: r.vanchor, vcursor: 0 }
            } else {
                Range::caret(it.offset())
            }
        })
        .collect();
    set_ranges(view, d, moved, primary);
    view.scroll_mark_onscreen(&d.buffer.get_insert());
}

// ---------------------------------------------------------------------------
// the rectangle by keyboard and mouse
// ---------------------------------------------------------------------------

/// Alt+Shift+arrow / page up / page down: grows the rectangle from the cursor.
pub fn rect_extend(view: &sourceview5::View, d: &Document, dir: &str, count: u32) {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let existing = kv(view).and_then(|k| k.sel().borrow().rect.clone());
    let (mut al, mut ax, mut cl, mut cx) = match existing {
        Some(r) => {
            let (a, c) = r.lines(&buf);
            (a, r.anchor_x, c, r.cursor_x)
        }
        None => {
            let it = buf.iter_at_mark(&buf.get_insert());
            let v = kv(view).map(|k| k.sel().borrow().primary_v.1).unwrap_or(0);
            let x = x_of(view, &it, v);
            (it.line(), x, it.line(), x)
        }
    };
    let cell = cell_width(view).round().max(1.0) as i32;
    let row_h = view.iter_location(&buf.iter_at_line(cl).unwrap_or_else(|| buf.end_iter())).height().max(1);
    let page = (view.visible_rect().height() / row_h).max(1);
    for _ in 0..count.max(1) {
        match dir {
            "left" | "right" => {
                let (it, v) = pos_at_x(view, &buf, cl, cx);
                if dir == "right" {
                    if v == 0 && !it.ends_line() {
                        let mut n = it;
                        n.forward_cursor_position();
                        cx = view.iter_location(&n).x();
                    } else {
                        cx += cell;
                    }
                } else if v > 0 {
                    cx -= cell;
                } else if !it.starts_line() {
                    let mut p = it;
                    p.backward_cursor_position();
                    cx = view.iter_location(&p).x();
                }
            }
            "up" => cl = next_visible_line(d, cl, -1).unwrap_or(cl),
            "down" => cl = next_visible_line(d, cl, 1).unwrap_or(cl),
            "pageup" | "pagedown" => {
                for _ in 0..page {
                    match next_visible_line(d, cl, if dir == "pageup" { -1 } else { 1 }) {
                        Some(l) => cl = l,
                        None => break,
                    }
                }
            }
            _ => {}
        }
    }
    // never left of the text area
    let min_x = view.iter_location(&buf.start_iter()).x();
    cx = cx.max(min_x);
    ax = ax.max(min_x);
    al = al.max(0);
    set_rect(view, d, al, ax, cl, cx);
}

/// Where a click at widget coordinates lands: on text (also in a wrapped
/// row) the nearest grapheme boundary there; right of a line's end that
/// line's end.
pub fn click_offset(view: &sourceview5::View, wx: f64, wy: f64) -> i32 {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, wx as i32, wy as i32);
    if let Some(hit) = view.iter_at_location(bx, by) {
        if let Some((mut it, trailing)) = view.iter_at_position(bx, by) {
            if trailing > 0 && !it.ends_line() {
                it.forward_cursor_position();
            }
            if it.line() == hit.line() {
                return it.offset();
            }
        }
        return hit.offset();
    }
    // right of the end of the clicked display row (also in a wrapped line):
    // the end of THAT row, not of the line's first row
    let left = view.iter_location(&view.buffer().start_iter()).x() + 1;
    if let Some((mut row, _)) = view.iter_at_position(left, by) {
        if row.line() == line_at(view, by) {
            view.forward_display_line_end(&mut row);
            return row.offset();
        }
    }
    pos_at_x(view, view.buffer().upcast_ref(), line_at(view, by), bx).0.offset()
}

/// While dragging at the window's edge: scrolls a step; false when nothing
/// moved (already at the start or end of the document, or not at an edge).
pub fn edge_scroll(view: &sourceview5::View, wx: f64, wy: f64) -> bool {
    let (w, h) = (view.width() as f64, view.height() as f64);
    let edge = 24.0;
    let mut moved = false;
    let step = |pos: f64, size: f64| if pos < edge { -(edge - pos).max(4.0) } else if pos > size - edge { (pos - (size - edge)).max(4.0) } else { 0.0 };
    for (adj, s) in [(view.vadjustment(), step(wy, h)), (view.hadjustment(), step(wx, w))] {
        let Some(adj) = adj else { continue };
        if s == 0.0 {
            continue;
        }
        let old = adj.value();
        let new = (old + s).clamp(adj.lower(), (adj.upper() - adj.page_size()).max(adj.lower()));
        if (new - old).abs() >= 0.5 {
            adj.set_value(new);
            moved = true;
        }
    }
    moved
}

/// Alt+drag starts at widget coordinates: the rectangle's anchor.
pub fn begin_rect_at(view: &sourceview5::View, d: &Document, wx: f64, wy: f64) {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, wx as i32, wy as i32);
    // the line from y alone: right of a short line's end is still that line
    let line = line_at(view, by);
    set_rect(view, d, line, bx.max(0), line, bx.max(0));
}

/// Alt+drag reaches widget coordinates: converted to the buffer NOW (the
/// view may have scrolled since the drag began).
pub fn drag_to(view: &sourceview5::View, d: &Document, wx: f64, wy: f64) {
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, wx as i32, wy as i32);
    let buf = view.buffer();
    let Some(r) = kv(view).and_then(|k| k.sel().borrow().rect.clone()) else { return };
    let (al, _) = r.lines(&buf);
    set_rect(view, d, al, r.anchor_x, line_at(view, by), bx.max(0));
}

/// Visual column (cells, with virtual space) of pixel x in a line – macros
/// record columns, not pixels, so they don't depend on the font size.
pub fn col_at_x(view: &sourceview5::View, buf: &gtk::TextBuffer, line: i32, x: i32) -> u32 {
    let (it, v) = pos_at_x(view, buf, line, x);
    crate::columns::column_of(buf, &it, view.tab_width().max(1)) + v
}

/// Pixel x of a visual column in a line (beyond the end: virtual space).
pub fn x_at_col(view: &sourceview5::View, buf: &gtk::TextBuffer, line: i32, col: u32) -> i32 {
    let tab = view.tab_width().max(1);
    let it = crate::columns::iter_at_column(buf, line, col, tab);
    let have = crate::columns::column_of(buf, &it, tab);
    let v = if it.ends_line() { col.saturating_sub(have) } else { 0 };
    x_of(view, &it, v)
}

#[derive(Default)]
struct DragState {
    sx: f64,
    sy: f64,
    dx: f64,
    dy: f64,
    on: bool,
    timer: Option<glib::SourceId>,
}

/// Mouse: Alt+drag makes a rectangle (scrolling at the edges, also over
/// several pages), Ctrl+click adds (or removes) a cursor (also right of a
/// line's end), a plain click goes back to one cursor. Also watches the
/// buffer: a change made elsewhere ends this view's rectangle (another view's
/// rectangle follows its line marks), GTK moving the main cursor itself ends
/// the further cursors. Returns the buffer handlers (the second view
/// disconnects them when it closes).
pub fn attach_mouse(ed: &Rc<Editor>, doc: &Rc<Document>, view: &sourceview5::View) -> Vec<glib::SignalHandlerId> {
    let click = gtk::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (w, dw, vw) = (Rc::downgrade(ed), Rc::downgrade(doc), view.downgrade());
    click.connect_pressed(move |g, n, x, y| {
        let (Some(ed), Some(d), Some(view)) = (w.upgrade(), dw.upgrade(), vw.upgrade()) else { return };
        let state = g.current_event_state();
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        if state.contains(gdk::ModifierType::ALT_MASK) {
            return; // Alt+drag: see below
        }
        if !ctrl || n != 1 || !ed.settings.borrow().multi_edit {
            if is_multi(&view) {
                clear(&view);
            }
            return;
        }
        let offset = click_offset(&view, x, y);
        let it = view.buffer().iter_at_offset(offset);
        g.set_state(gtk::EventSequenceState::Claimed);
        view.grab_focus();
        let step = Step { op: Op::AddCaret { line: it.line() + 1, column: it.line_offset() + 1 }, scope: Scope::AllCarets };
        ed.recorder.borrow_mut().begin_command(Some(step));
        toggle_caret(&view, &d, offset);
        ed.recorder.borrow_mut().end_command();
    });
    view.add_controller(click);

    let drag = gtk::GestureDrag::new();
    drag.set_button(1);
    drag.set_propagation_phase(gtk::PropagationPhase::Capture);
    let st = Rc::new(std::cell::RefCell::new(DragState::default()));
    let (dw, vw, s1) = (Rc::downgrade(doc), view.downgrade(), st.clone());
    drag.connect_drag_begin(move |g, x, y| {
        let (Some(d), Some(view)) = (dw.upgrade(), vw.upgrade()) else { return };
        if !g.current_event_state().contains(gdk::ModifierType::ALT_MASK) {
            s1.borrow_mut().on = false;
            return;
        }
        g.set_state(gtk::EventSequenceState::Claimed);
        view.grab_focus();
        // a timer of an earlier drag goes first
        let old = s1.borrow_mut().timer.take();
        if let Some(old) = old {
            remove_source(old);
        }
        *s1.borrow_mut() = DragState { sx: x, sy: y, dx: 0.0, dy: 0.0, on: true, timer: None };
        begin_rect_at(&view, &d, x, y);
        // at the edges the view scrolls on its own while the button is held
        let (dw2, vw2, s2) = (Rc::downgrade(&d), view.downgrade(), s1.clone());
        let id = glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
            let (Some(d), Some(view)) = (dw2.upgrade(), vw2.upgrade()) else { return glib::ControlFlow::Break };
            let (wx, wy, on) = {
                let s = s2.borrow();
                (s.sx + s.dx, s.sy + s.dy, s.on)
            };
            if !on {
                // finished: the id must not be removed again later
                s2.borrow_mut().timer.take();
                return glib::ControlFlow::Break;
            }
            // scrolling stops at the start / end of the document
            if edge_scroll(&view, wx, wy) {
                drag_to(&view, &d, wx, wy);
            }
            glib::ControlFlow::Continue
        });
        s1.borrow_mut().timer = Some(id);
    });
    let (dw, vw, s1) = (Rc::downgrade(doc), view.downgrade(), st.clone());
    drag.connect_drag_update(move |_, dx, dy| {
        let (Some(d), Some(view)) = (dw.upgrade(), vw.upgrade()) else { return };
        let (wx, wy) = {
            let mut s = s1.borrow_mut();
            if !s.on {
                return;
            }
            s.dx = dx;
            s.dy = dy;
            (s.sx + dx, s.sy + dy)
        };
        drag_to(&view, &d, wx, wy);
    });
    let (w, vw, s1) = (Rc::downgrade(ed), view.downgrade(), st);
    drag.connect_drag_end(move |_, _, _| {
        let (Some(ed), Some(view)) = (w.upgrade(), vw.upgrade()) else { return };
        let was_on = {
            let mut s = s1.borrow_mut();
            let timer = s.timer.take();
            if let Some(id) = timer {
                remove_source(id);
            }
            std::mem::replace(&mut s.on, false)
        };
        if !was_on {
            return;
        }
        // the rectangle drawn with the mouse is one macro step (lines and visual columns)
        let buf = view.buffer();
        if let Some(r) = kv(&view).and_then(|k| k.sel().borrow().rect.clone()) {
            let (al, cl) = r.lines(&buf);
            let op = Op::RectSet {
                anchor_line: al + 1,
                anchor_col: col_at_x(&view, &buf, al, r.anchor_x),
                cursor_line: cl + 1,
                cursor_col: col_at_x(&view, &buf, cl, r.cursor_x),
            };
            ed.recorder.borrow_mut().begin_command(Some(Step { op, scope: Scope::Rectangle }));
            ed.recorder.borrow_mut().end_command();
        }
    });
    view.add_controller(drag);
    // GtkSourceView's own "move lines" key binding: Kladde++'s command instead
    // (recorded in macros, refused for read-only documents, one cursor)
    view.connect_move_lines(|v, down| {
        v.stop_signal_emission_by_name("move-lines");
        let _ = gtk::prelude::WidgetExt::activate_action(v, if down { "win.move-line-down" } else { "win.move-line-up" }, None);
    });
    watch_buffer(doc, view)
}

/// The buffer handlers of a view: a deletion from the end of a line through
/// the end of a later line moves a rectangle row on; a change made elsewhere
/// ends the rectangle of the view it happens in (another view's rectangle
/// follows its line marks); GTK moving the main cursor itself ends the
/// further cursors and the main cursor's virtual space.
pub fn watch_buffer(doc: &Rc<Document>, view: &sourceview5::View) -> Vec<glib::SignalHandlerId> {
    let mut handlers = Vec::new();
    // a deletion from the end of a line through the end of a later line
    // takes a rectangle row with it: the row continues in the next line
    let pending: Rc<std::cell::RefCell<Vec<(gtk::TextMark, i32)>>> = Rc::default();
    let (vw, pend) = (view.downgrade(), pending.clone());
    handlers.push(doc.buffer.connect_delete_range(move |_, s, e| {
        let Some(view) = vw.upgrade() else { return };
        let Some(r) = kv(&view).and_then(|k| k.sel().borrow().rect.clone()) else { return };
        if !(s.ends_line() && e.ends_line() && e.line() > s.line()) {
            return;
        }
        for m in [&r.anchor, &r.cursor] {
            let buf = view.buffer();
            let o = buf.iter_at_mark(m).offset();
            if o > s.offset() && o <= e.offset() {
                pend.borrow_mut().push((m.clone(), s.offset() + 1));
            }
        }
    }));
    // a change made elsewhere ends the rectangle of the view it happens in
    let (dw, vw, pend) = (Rc::downgrade(doc), view.downgrade(), pending);
    handlers.push(doc.buffer.connect_changed(move |buf| {
        for (m, at) in pend.borrow_mut().drain(..) {
            if !m.is_deleted() && at <= buf.char_count() {
                buf.move_mark(&m, &buf.iter_at_offset(at));
            }
        }
        let (Some(d), Some(view)) = (dw.upgrade(), vw.upgrade()) else { return };
        if !is_busy() && has_rect(&view) && d.active_view() == view {
            drop_rect(&view);
        }
    }));
    // GTK moving the main cursor itself ends the further cursors and the main
    // cursor's virtual space
    let (dw, vw) = (Rc::downgrade(doc), view.downgrade());
    handlers.push(doc.buffer.connect_mark_set(move |buf, _, mark| {
        if is_busy() || mark != &buf.get_insert() {
            return;
        }
        let (Some(d), Some(view)) = (dw.upgrade(), vw.upgrade()) else { return };
        if d.active_view() != view {
            return;
        }
        if is_multi(&view) {
            clear(&view);
        } else if let Some(k) = kv(&view) {
            if k.sel().borrow().primary_v != (0, 0) {
                k.sel().borrow_mut().primary_v = (0, 0);
                k.queue_draw();
            }
        }
    }));
    handlers
}

/// Ctrl+click at `offset`: a new main cursor there, or – on an existing
/// cursor – that cursor goes away.
pub fn toggle_caret(view: &sourceview5::View, d: &Document, offset: i32) {
    let (mut list, primary) = ranges(view, d);
    if has_rect(view) {
        list = vec![list[primary.min(list.len() - 1)]];
    }
    if let Some(i) = list.iter().position(|r| r.is_empty() && r.cursor == offset) {
        if list.len() > 1 {
            list.remove(i);
            let p = list.len() - 1;
            set_ranges(view, d, list, p);
        }
        return;
    }
    list.push(Range::caret(offset));
    let p = list.len() - 1;
    set_ranges(view, d, list, p);
}

// ---------------------------------------------------------------------------
// Mehrfachauswahl: next / skip / all occurrences
// ---------------------------------------------------------------------------

fn word_at(d: &Document, at: i32) -> Option<(i32, i32)> {
    let mut s = d.buffer.iter_at_offset(at);
    let mut e = s;
    if !s.starts_word() && (s.inside_word() || s.ends_word()) {
        s.backward_word_start();
    }
    if !e.ends_word() && e.inside_word() {
        e.forward_word_end();
    }
    (e.offset() > s.offset()).then(|| (s.offset(), e.offset()))
}

fn search_flags(case: bool) -> gtk::TextSearchFlags {
    let mut flags = gtk::TextSearchFlags::TEXT_ONLY | gtk::TextSearchFlags::VISIBLE_ONLY;
    if !case {
        flags |= gtk::TextSearchFlags::CASE_INSENSITIVE;
    }
    flags
}

fn find_from(d: &Document, needle: &str, from: i32, case: bool, word: bool, taken: &[Range]) -> Option<(i32, i32)> {
    let buf = &d.buffer;
    let total = buf.char_count();
    for (start, limit) in [(from, None), (0, Some(from))] {
        let mut it = buf.iter_at_offset(start);
        let lim = limit.map(|l| buf.iter_at_offset(l));
        while let Some((s, e)) = it.forward_search(needle, search_flags(case), lim.as_ref()) {
            let ok_word = !word || (s.starts_word() && e.ends_word());
            let free = !taken.iter().any(|r| r.start() == s.offset() && r.end() == e.offset());
            if ok_word && free {
                return Some((s.offset(), e.offset()));
            }
            it = e;
            if e.offset() >= total {
                break;
            }
        }
    }
    None
}

/// "Nächstes Vorkommen hinzufügen" (`skip`: the current one is dropped).
/// Without a selection the word at the cursor is selected first.
pub fn add_next(view: &sourceview5::View, d: &Document, case: bool, word: bool, skip: bool) -> bool {
    let (mut list, primary) = ranges(view, d);
    let Some(p) = list.get(primary).copied() else { return false };
    if p.is_empty() {
        let Some((s, e)) = word_at(d, p.cursor) else { return false };
        list[primary] = Range::new(s, e);
        set_ranges(view, d, list, primary);
        return true;
    }
    let needle = d.buffer.text(&d.buffer.iter_at_offset(p.start()), &d.buffer.iter_at_offset(p.end()), true).to_string();
    let Some((s, e)) = find_from(d, &needle, p.end(), case, word, &list) else { return false };
    if skip && list.len() > 1 {
        list.remove(primary);
    } else if skip {
        list.clear();
    }
    list.push(Range::new(s, e));
    let n = list.len() - 1;
    set_ranges(view, d, list, n);
    view.scroll_mark_onscreen(&d.buffer.get_insert());
    true
}

/// "Alle Vorkommen": every occurrence of the selection (or of the word at the
/// cursor) becomes a selection. Returns how many.
pub fn select_all(view: &sourceview5::View, d: &Document, case: bool, word: bool) -> usize {
    let (list, primary) = ranges(view, d);
    let Some(p) = list.get(primary).copied() else { return 0 };
    let (ps, pe) = if p.is_empty() {
        match word_at(d, p.cursor) {
            Some(w) => w,
            None => return 0,
        }
    } else {
        (p.start(), p.end())
    };
    let buf = &d.buffer;
    let needle = buf.text(&buf.iter_at_offset(ps), &buf.iter_at_offset(pe), true).to_string();
    let mut found = Vec::new();
    let mut main = 0;
    // issue #65: in a big document GTK's iterator search with its word test per
    // match held the window seconds (20 MB) – the search of "Alle ersetzen" on the
    // text finds them; matches in hidden lines are left out as before
    if d.buffer.char_count() >= crate::docreplace::BIG_TEXT {
        let q = crate::searchcore::Query { text: needle, case_sensitive: case, whole_word: word, ..Default::default() };
        let text = d.text();
        let all = crate::docreplace::matches_in(&text, &q, (0, i32::MAX)).unwrap_or_default();
        drop(text);
        let hidden = d.has_hidden_lines();
        for (s, e) in all {
            if hidden && d.is_line_hidden(buf.iter_at_offset(s).line()) {
                continue;
            }
            if s == ps {
                main = found.len();
            }
            found.push(Range::new(s, e));
        }
        let n = found.len();
        if n > 0 {
            set_ranges(view, d, found, main);
        }
        return n;
    }
    let mut it = buf.start_iter();
    while let Some((s, e)) = it.forward_search(&needle, search_flags(case), None) {
        if !word || (s.starts_word() && e.ends_word()) {
            if s.offset() == ps {
                main = found.len();
            }
            found.push(Range::new(s.offset(), e.offset()));
        }
        if e.offset() == s.offset() {
            break;
        }
        it = e;
    }
    let n = found.len();
    if n > 0 {
        set_ranges(view, d, found, main);
    }
    n
}

// ---------------------------------------------------------------------------
// clipboard
// ---------------------------------------------------------------------------

/// Copy (and cut) with several cursors: a rectangle as rows each ending in
/// "\n", marked as a block; several selections joined with "\n"; only empty
/// cursors: their whole lines. False: nothing special to do.
pub fn copy(view: &sourceview5::View, d: &Document, cut: bool) -> bool {
    if !is_multi(view) {
        return false;
    }
    let rect = has_rect(view);
    let (list, primary) = ranges(view, d);
    let buf = &d.buffer;
    let mut sorted = list.clone();
    sorted.sort_by_key(|r| r.start());
    if sorted.iter().all(|r| r.is_empty()) {
        // like Notepad++ without a selection: the whole lines
        let lines: Vec<(i32, String)> = sorted
            .iter()
            .map(|r| {
                let l = buf.iter_at_offset(r.cursor).line();
                (l, d.line_text(l))
            })
            .collect();
        set_clipboard(view, &blockops::whole_lines(&lines), false);
        if cut {
            let mut ls: Vec<i32> = lines.iter().map(|(l, _)| *l).collect();
            ls.dedup();
            let last = buf.line_count() - 1;
            let edits: Vec<Edit> = ls
                .iter()
                .rev()
                .map(|l| {
                    let s = buf.iter_at_line(*l).map(|i| i.offset()).unwrap_or(0);
                    let e = if *l < last { buf.iter_at_line(l + 1).map(|i| i.offset()).unwrap_or(s) } else { buf.char_count() };
                    Edit { pos: s as usize, del: (e - s) as usize, ins: String::new() }
                })
                .collect();
            let first = buf.iter_at_line(ls[0]).map(|i| i.offset()).unwrap_or(0);
            apply_plan(view, d, (list, primary), &edits, vec![Range::caret(first)]);
        }
        return true;
    }
    let parts: Vec<String> =
        sorted.iter().map(|r| buf.text(&buf.iter_at_offset(r.start()), &buf.iter_at_offset(r.end()), true).to_string()).collect();
    set_clipboard(view, &blockops::join_copy(&parts, rect), rect);
    if cut && sorted.iter().any(|r| !r.is_empty()) {
        edit_all(view, d, &MultiOp::Delete);
    }
    true
}

fn set_clipboard(view: &sourceview5::View, text: &str, block: bool) {
    // issue #29: placeholders of invalid bytes leave the document as U+FFFD
    let text = &*crate::rawbytes::visible_from(&view.buffer(), text);
    let bytes = glib::Bytes::from(text.as_bytes());
    let mut providers = vec![
        gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &bytes),
        gdk::ContentProvider::for_bytes("text/plain", &bytes),
    ];
    if block {
        providers.push(gdk::ContentProvider::for_bytes(BLOCK_MIME, &bytes));
    }
    let provider = gdk::ContentProvider::new_union(&providers);
    let _ = view.clipboard().set_content(Some(&provider));
    crate::cliphist::note_own(text);
}

/// Paste: a block (copied as a rectangle) goes in as a block; with several
/// cursors one line per cursor when the numbers match, else the whole text
/// at each. False: GTK's normal paste.
pub fn paste(ed: &Rc<Editor>, view: &sourceview5::View, d: &Rc<Document>) -> bool {
    let cb = view.clipboard();
    let block = cb.formats().contain_mime_type(BLOCK_MIME);
    if !block && !is_multi(view) {
        return false;
    }
    let (w, v, dw) = (Rc::downgrade(ed), view.clone(), Rc::downgrade(d));
    cb.read_text_async(None::<&gtk::gio::Cancellable>, move |r| {
        let (Some(ed), Some(d)) = (w.upgrade(), dw.upgrade()) else { return };
        if let Ok(Some(text)) = r {
            let step = Step { op: Op::MultiPaste { text: text.to_string(), block }, scope: Scope::AllCarets };
            ed.recorder.borrow_mut().begin_command(Some(step));
            paste_text(&v, &d, &text, block);
            ed.recorder.borrow_mut().end_command();
        }
    });
    true
}

/// Pastes text (block or plain). Into a rectangle both work the same way:
/// the marked content is replaced – row by row when the block has at most
/// as many lines as the rectangle (a plain text only when the numbers match),
/// else the whole text in every row.
pub fn paste_text(view: &sourceview5::View, d: &Document, text: &str, block: bool) {
    let text = normalized(text);
    let rows = blockops::block_rows(&text);
    if has_rect(view) {
        let (list, _) = ranges(view, d);
        if block && rows.len() > list.len() {
            paste_block(view, d, &text, true);
        } else if block || rows.len() == list.len() {
            let mut each = rows;
            each.resize(list.len(), String::new());
            edit_all(view, d, &MultiOp::InsertEach(each));
        } else {
            edit_all(view, d, &MultiOp::Insert(text));
        }
        return;
    }
    if block && !is_multi(view) {
        paste_block(view, d, &text, false);
        return;
    }
    let (list, _) = ranges(view, d);
    if list.len() > 1 && rows.len() == list.len() {
        edit_all(view, d, &MultiOp::InsertEach(rows));
    } else {
        edit_all(view, d, &MultiOp::Insert(text));
    }
}

/// Row i of the block into the i-th visible line from the cursor's line at
/// its x position (`replace`: a rectangle's content goes first, in the same
/// undo step). Missing lines are added at the end with spaces up to the
/// column (measured from the text's left edge).
fn paste_block(view: &sourceview5::View, d: &Document, text: &str, replace: bool) {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let (list, primary) = ranges(view, d);
    let rect = kv(view).and_then(|k| k.sel().borrow().rect.clone());
    let (first, x) = match &rect {
        Some(r) => {
            let (al, cl) = r.lines(&buf);
            (al.min(cl), r.anchor_x.min(r.cursor_x))
        }
        None => {
            let p = list[primary.min(list.len() - 1)];
            let it = buf.iter_at_offset(p.cursor);
            (it.line(), x_of(view, &it, p.vcursor))
        }
    };
    let rows = blockops::block_rows(text);
    let left = view.iter_location(&buf.start_iter()).x();
    let cells = ((x - left).max(0) as f64 / cell_width(view)).round() as usize;
    let before = (list.clone(), primary);
    let sel = Ranges::new(list.clone(), primary);
    let mut caret_after = 0;
    let ok = busy(|| {
        d.edit_in(view, &sel, Origin::Command, |sbuf| {
            if replace {
                let mut rs = list.clone();
                rs.sort_by_key(|r| std::cmp::Reverse(r.start()));
                for r in rs.iter().filter(|r| !r.is_empty()) {
                    sbuf.delete(&mut sbuf.iter_at_offset(r.start()), &mut sbuf.iter_at_offset(r.end()));
                }
            }
            // target lines: the visible ones from `first` (folded lines are skipped)
            let mut targets = Vec::new();
            let mut line = first;
            while targets.len() < rows.len() && line < buf.line_count() {
                if !d.is_line_hidden(line) {
                    targets.push(line);
                }
                line += 1;
            }
            let mut inserts: Vec<(i32, String)> = targets
                .iter()
                .zip(rows.iter())
                .map(|(l, row)| {
                    let (it, v) = pos_at_x(view, &buf, *l, x);
                    (it.offset(), format!("{}{row}", " ".repeat(v as usize)))
                })
                .collect();
            if let Some((pos, ins)) = inserts.first() {
                caret_after = *pos + ins.chars().count() as i32;
            }
            inserts.sort_by_key(|(p, _)| std::cmp::Reverse(*p));
            for (pos, ins) in &inserts {
                sbuf.insert(&mut sbuf.iter_at_offset(*pos), ins);
            }
            // the rest as new lines at the end
            let tail: String = rows[targets.len()..].iter().map(|r| format!("\n{}{r}", " ".repeat(cells))).collect();
            if !tail.is_empty() {
                if targets.is_empty() {
                    caret_after = sbuf.char_count() + 1 + cells as i32 + rows[0].chars().count() as i32;
                }
                sbuf.insert(&mut sbuf.end_iter(), &tail);
            }
        })
        .is_ok()
    });
    if ok {
        let after = vec![Range::caret(caret_after)];
        set_ranges(view, d, after.clone(), 0);
        record_undo(d, before, (after, 0));
    }
}

// ---------------------------------------------------------------------------
// column editor
// ---------------------------------------------------------------------------

/// What the column editor inserts.
pub enum ColumnContent {
    Text(String),
    Numbers { start: i64, step: i64, repeat: u32, base: u32, leading: blockops::Leading },
}

/// Inserts at the rectangle's left edge in every row, or – without a
/// rectangle – from the cursor's line to the end of the document at the
/// cursor's x position (including its virtual space; short lines get spaces).
pub fn column_insert(view: &sourceview5::View, d: &Document, what: &ColumnContent) -> bool {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let (list, primary) = ranges(view, d);
    let rect = kv(view).and_then(|k| k.sel().borrow().rect.clone());
    let (lines, x): (Vec<i32>, i32) = match rect {
        Some(r) => {
            let (al, cl) = r.lines(&buf);
            let (t, b) = (al.min(cl), al.max(cl));
            ((t..=b).filter(|l| !d.is_line_hidden(*l)).collect(), r.anchor_x.min(r.cursor_x))
        }
        None => {
            let p = list[primary.min(list.len() - 1)];
            let it = buf.iter_at_offset(p.cursor);
            ((it.line()..buf.line_count()).filter(|l| !d.is_line_hidden(*l)).collect(), x_of(view, &it, p.vcursor))
        }
    };
    let texts: Vec<String> = match what {
        ColumnContent::Text(t) => vec![normalized(t); lines.len()],
        ColumnContent::Numbers { start, step, repeat, base, leading } => {
            blockops::number_series(lines.len(), *start, *step, *repeat as usize, *base, *leading)
        }
    };
    let carets: Vec<Range> = lines
        .iter()
        .map(|l| {
            let (it, v) = pos_at_x(view, &buf, *l, x);
            Range { anchor: it.offset(), cursor: it.offset(), vanchor: v, vcursor: v }
        })
        .collect();
    if carets.is_empty() {
        return false;
    }
    set_ranges(view, d, carets, 0);
    edit_all(view, d, &MultiOp::InsertEach(texts))
}

// ---------------------------------------------------------------------------
// keys
// ---------------------------------------------------------------------------

/// The input pipeline's stage for several cursors and rectangles (see
/// `Editor::attach_view_controllers`). True: the key was handled.
pub fn stage(
    ed: &Rc<Editor>,
    d: &Rc<Document>,
    view: &sourceview5::View,
    key: gdk::Key,
    state: gdk::ModifierType,
    event: Option<&gdk::Event>,
) -> bool {
    use gdk::ModifierType as M;
    let shift = state.contains(M::SHIFT_MASK);
    let ctrl = state.contains(M::CONTROL_MASK);
    let alt = state.contains(M::ALT_MASK);
    let lower = key.to_lower();
    if alt && shift && !ctrl {
        let dir = match key {
            gdk::Key::Left | gdk::Key::KP_Left => Some("left"),
            gdk::Key::Right | gdk::Key::KP_Right => Some("right"),
            gdk::Key::Up | gdk::Key::KP_Up => Some("up"),
            gdk::Key::Down | gdk::Key::KP_Down => Some("down"),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => Some("pageup"),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => Some("pagedown"),
            _ => None,
        };
        if let Some(dir) = dir {
            run(ed, Op::RectExtend { dir: dir.into(), count: 1 }, || rect_extend(view, d, dir, 1));
            return true;
        }
    }
    let paste_key = (ctrl && !alt && !shift && lower == gdk::Key::v) || (shift && !ctrl && key == gdk::Key::Insert);
    if paste_key && d.can_edit() && paste(ed, view, d) {
        return true;
    }
    if !is_multi(view) {
        return false;
    }
    let copy_key = (ctrl && !alt && !shift && lower == gdk::Key::c) || (ctrl && key == gdk::Key::Insert);
    let cut_key = (ctrl && !alt && !shift && lower == gdk::Key::x) || (shift && !ctrl && key == gdk::Key::Delete);
    if copy_key {
        copy(view, d, false);
        return true;
    }
    if cut_key && d.can_edit() {
        run(ed, Op::MultiKey { name: "cut".into(), shift: false, ctrl: false }, || {
            copy(view, d, true);
        });
        return true;
    }
    match key {
        gdk::Key::Escape => {
            run(ed, Op::ClearCarets, || clear(view));
            return true;
        }
        gdk::Key::Left | gdk::Key::Right | gdk::Key::Up | gdk::Key::Down | gdk::Key::Home | gdk::Key::End if !alt => {
            let name = match key {
                gdk::Key::Left => "left",
                gdk::Key::Right => "right",
                gdk::Key::Up => "up",
                gdk::Key::Down => "down",
                gdk::Key::Home => "home",
                _ => "end",
            };
            if has_rect(view) && !shift {
                // arrows on a rectangle: back to its cursor (like Notepad++), then GTK moves
                let (list, p) = ranges(view, d);
                match list.get(p) {
                    Some(r) => set_ranges(view, d, vec![Range::caret(r.cursor)], 0),
                    None => clear(view),
                }
                clear(view);
                return false;
            }
            // after a dead key the arrow ends the compose sequence (no waiting)
            cancel_compose(view);
            later(ed, d, view, move |ed, d, view| run_key(ed, name, shift, ctrl, || move_all(view, d, name, shift, ctrl)));
            return true;
        }
        _ => {}
    }
    if !d.can_edit() || alt || state.contains(M::SUPER_MASK) {
        return false;
    }
    // the input method first, also for Backspace/Delete/Return/arrows (a dead
    // key + Backspace ends the compose sequence); keys that come while its
    // commit is still due wait for it (IBus delivers it later)
    let editing = matches!(
        key,
        gdk::Key::BackSpace | gdk::Key::Delete | gdk::Key::KP_Delete | gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Tab | gdk::Key::ISO_Left_Tab
    );
    if editing && !ctrl {
        if let Some(ev) = event {
            if ime_filter(view, ev, key) {
                return true;
            }
        }
    }
    match key {
        gdk::Key::BackSpace => {
            let pairs = ed.settings.borrow().auto_close;
            later(ed, d, view, move |ed, d, view| {
                run_key(ed, "backspace", false, ctrl, || {
                    edit_all_pairs(view, d, if ctrl { &MultiOp::BackspaceWord } else { &MultiOp::Backspace }, pairs);
                });
            });
            return true;
        }
        gdk::Key::Delete | gdk::Key::KP_Delete => {
            later(ed, d, view, move |ed, d, view| {
                run_key(ed, "delete", false, ctrl, || {
                    edit_all(view, d, if ctrl { &MultiOp::DeleteWord } else { &MultiOp::Delete });
                });
            });
            return true;
        }
        _ => {}
    }
    if ctrl {
        return false;
    }
    match key {
        gdk::Key::Return | gdk::Key::KP_Enter => {
            later(ed, d, view, |ed, d, view| run_key(ed, "return", false, false, || newline_all(view, d)));
            true
        }
        gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::KP_Tab => {
            later(ed, d, view, move |ed, d, view| run_key(ed, if shift { "unindent" } else { "tab" }, false, false, || indent_all(view, d, shift)));
            true
        }
        _ => {
            let printable = key.to_unicode().is_some_and(|c| !c.is_control()) || key.name().is_some_and(|n| n.starts_with("dead_"));
            if !printable {
                return false;
            }
            // the input method first (also GTK's own compose with dead keys):
            // when it takes the key, its finished text is caught where it
            // enters the buffer and inserted at every cursor (`commit_from_input`)
            if let Some(ev) = event {
                if ime_filter(view, ev, key) {
                    return true;
                }
            }
            match key.to_unicode() {
                Some(c) if !c.is_control() => {
                    // after keys that still wait for a commit, in order
                    later(ed, d, view, move |ed, d, view| run(ed, Op::MultiInsert { text: c.to_string() }, || typed(|| type_char(ed, view, d, c))));
                    true
                }
                _ => false,
            }
        }
    }
}

fn run(ed: &Rc<Editor>, op: Op, f: impl FnOnce()) {
    ed.recorder.borrow_mut().begin_command(Some(Step { op, scope: Scope::AllCarets }));
    f();
    ed.recorder.borrow_mut().end_command();
}

fn run_key(ed: &Rc<Editor>, name: &str, shift: bool, ctrl: bool, f: impl FnOnce()) {
    run(ed, Op::MultiKey { name: name.into(), shift, ctrl }, f);
}

/// A typed character at every cursor, with automatic brackets per cursor:
/// an opening bracket or quote goes around selections (or makes a pair at
/// empty cursors); a closing one in front of the same steps over it.
pub fn type_char(ed: &Editor, view: &sourceview5::View, d: &Document, c: char) {
    if view.overwrites() {
        overwrite_all(view, d, &c.to_string());
        return;
    }
    let pairs = blockops::PAIRS;
    let open = pairs.iter().find(|(o, _)| *o == c).copied();
    let is_close = pairs.iter().any(|(_, cl)| *cl == c);
    if ed.settings.borrow().auto_close && (open.is_some() || is_close) {
        let (list, _) = ranges(view, d);
        let mut sorted = list.clone();
        sorted.sort_by_key(|r| (r.start(), r.end()));
        if let (Some((o, cl)), true) = (open, sorted.iter().all(|r| !r.is_empty())) {
            // around every selection
            edit_all(view, d, &MultiOp::Wrap(o, cl));
            return;
        }
        // per cursor, the rules of one cursor: step over a closing one in front
        // of the same; a pair only where `auto_pair_ok` allows it
        let items: Vec<(String, usize)> = sorted
            .iter()
            .map(|r| {
                let it = d.buffer.iter_at_offset(r.cursor);
                let next = if r.vcursor > 0 { '\0' } else { it.char() };
                let mut p = it;
                let prev = if p.backward_char() { p.char() } else { '\0' };
                if !r.is_empty() {
                    let sel: String = d.buffer.text(&d.buffer.iter_at_offset(r.start()), &d.buffer.iter_at_offset(r.end()), true).into();
                    return match open {
                        Some((o, cl)) => (format!("{o}{sel}{cl}"), sel.chars().count() + 2),
                        None => (c.to_string(), 1),
                    };
                }
                if is_close && next == c && r.vcursor == 0 {
                    return (String::new(), 1);
                }
                match open {
                    Some((o, cl)) if blockops::auto_pair_ok(prev, next, o, cl) => (format!("{o}{cl}"), 1),
                    _ => (c.to_string(), 1),
                }
            })
            .collect();
        edit_all(view, d, &MultiOp::InsertAt(items));
        return;
    }
    edit_all(view, d, &MultiOp::Insert(c.to_string()));
}

/// Text from an input method or a dead key (stopped where it entered the
/// buffer at the main cursor): inserted at every cursor / rectangle row.
pub fn commit_text(ed: &Editor, view: &sourceview5::View, d: &Document, text: &str) {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c != '\n' => type_char(ed, view, d, c),
        _ if view.overwrites() && !text.contains('\n') => {
            overwrite_all(view, d, text);
        }
        _ => {
            edit_all(view, d, &MultiOp::Insert(text.to_string()));
        }
    }
}

/// Overwrite mode (Insert key) at every cursor: like GTK with one cursor,
/// the text replaces ONE character after each empty cursor (also when an
/// input method commits several), never the line end; a selection is
/// replaced as a whole.
fn overwrite_all(view: &sourceview5::View, d: &Document, text: &str) {
    let (list, _) = ranges(view, d);
    let mut sorted = list;
    sorted.sort_by_key(|r| (r.start(), r.end()));
    let k = 1;
    let counts: Vec<usize> = sorted
        .iter()
        .map(|r| {
            if !r.is_empty() || r.vcursor > 0 {
                return 0;
            }
            let it = d.buffer.iter_at_offset(r.cursor);
            let mut e = it;
            for _ in 0..k {
                if e.ends_line() || !e.forward_cursor_position() {
                    break;
                }
            }
            (e.offset() - it.offset()) as usize
        })
        .collect();
    edit_all(view, d, &MultiOp::Overwrite(text.to_string(), counts));
}

/// Text an input method or a dead key wanted to insert at the main cursor
/// while there are several cursors: one recorded step at every cursor.
pub fn commit_from_input(ed: &Rc<Editor>, view: &sourceview5::View, d: &Document, text: &str) {
    run(ed, Op::MultiInsert { text: text.to_string() }, || typed(|| commit_text(ed, view, d, text)));
    // keys typed after it (Return, Backspace …) run now, in order
    ime_done();
}

/// Return at every cursor, keeping each line's indentation.
fn newline_all(view: &sourceview5::View, d: &Document) {
    let (list, _) = ranges(view, d);
    let mut sorted = list;
    sorted.sort_by_key(|r| (r.start(), r.end()));
    let auto_indent = view.is_auto_indent();
    let texts: Vec<String> = sorted
        .iter()
        .map(|r| {
            if !auto_indent {
                return "\n".to_string();
            }
            let it = d.buffer.iter_at_offset(r.start());
            let mut ls = it;
            ls.set_line_offset(0);
            format!("\n{}", blockops::indent_of(&d.buffer.slice(&ls, &it, true)))
        })
        .collect();
    edit_all(view, d, &MultiOp::Newline(texts));
}

/// Tab / Shift+Tab with several cursors: (un)indent the lines of
/// selections, or insert indentation at empty cursors.
fn indent_all(view: &sourceview5::View, d: &Document, out: bool) {
    let (list, primary) = ranges(view, d);
    let buf = &d.buffer;
    let tab = view.tab_width().max(1);
    let spaces = view.is_insert_spaces_instead_of_tabs();
    if !out && list.iter().all(|r| r.is_empty()) {
        let mut sorted = list.clone();
        sorted.sort_by_key(|r| r.start());
        let texts: Vec<String> = sorted
            .iter()
            .map(|r| {
                if spaces {
                    let col = crate::columns::column_of(buf.upcast_ref(), &buf.iter_at_offset(r.cursor), tab) + r.vcursor;
                    " ".repeat((tab - col % tab) as usize)
                } else {
                    "\t".into()
                }
            })
            .collect();
        edit_all(view, d, &MultiOp::InsertEach(texts));
        return;
    }
    let mut lines: Vec<i32> = Vec::new();
    for r in &list {
        let (a, b) = (buf.iter_at_offset(r.start()), buf.iter_at_offset(r.end()));
        let last = if b.starts_line() && b.line() > a.line() { b.line() - 1 } else { b.line() };
        lines.extend(a.line()..=last);
    }
    lines.sort_unstable();
    lines.dedup();
    let unit = if spaces { " ".repeat(tab as usize) } else { "\t".to_string() };
    let mut edits = Vec::new();
    for l in lines.iter().rev() {
        let Some(s) = buf.iter_at_line(*l) else { continue };
        if out {
            let mut e = s;
            let mut n = 0;
            while n < tab && !e.ends_line() && (e.char() == ' ' || (e.char() == '\t' && n == 0)) {
                let was_tab = e.char() == '\t';
                e.forward_char();
                n += 1;
                if was_tab {
                    break;
                }
            }
            if n > 0 {
                edits.push(Edit { pos: s.offset() as usize, del: (e.offset() - s.offset()) as usize, ins: String::new() });
            }
        } else {
            edits.push(Edit { pos: s.offset() as usize, del: 0, ins: unit.clone() });
        }
    }
    let sel = Ranges::new(list.clone(), primary);
    busy(|| {
        let _ = d.edit_in(view, &sel, Origin::Command, |buf| {
            for e in &edits {
                let mut s = buf.iter_at_offset(e.pos as i32);
                if e.del > 0 {
                    buf.delete(&mut s, &mut buf.iter_at_offset((e.pos + e.del) as i32));
                }
                if !e.ins.is_empty() {
                    buf.insert(&mut s, &e.ins);
                }
            }
        });
    });
    if let Some(k) = kv(view) {
        k.queue_draw();
    }
}

// ---------------------------------------------------------------------------
// macro playback
// ---------------------------------------------------------------------------

/// Plays one multi-cursor step; false: not such a step.
pub fn play(ed: &Editor, d: &Document, view: &sourceview5::View, op: &Op) -> bool {
    match op {
        Op::MultiInsert { text } => {
            if crate::textops::check_insertable(text).is_ok() {
                commit_text(ed, view, d, text)
            }
        }
        Op::MultiKey { name, shift, ctrl } => match name.as_str() {
            "backspace" => {
                let pairs = ed.settings.borrow().auto_close;
                edit_all_pairs(view, d, if *ctrl { &MultiOp::BackspaceWord } else { &MultiOp::Backspace }, pairs);
            }
            "delete" => {
                edit_all(view, d, if *ctrl { &MultiOp::DeleteWord } else { &MultiOp::Delete });
            }
            "return" => newline_all(view, d),
            "tab" => indent_all(view, d, false),
            "unindent" => indent_all(view, d, true),
            "cut" => {
                copy(view, d, true);
            }
            other => move_all(view, d, other, *shift, *ctrl),
        },
        Op::RectExtend { dir, count } => rect_extend(view, d, dir, *count),
        Op::RectSet { anchor_line, anchor_col, cursor_line, cursor_col } => {
            let last = d.buffer.line_count() - 1;
            let (al, cl) = ((anchor_line - 1).clamp(0, last), (cursor_line - 1).clamp(0, last));
            let buf: gtk::TextBuffer = d.buffer.clone().upcast();
            set_rect(view, d, al, x_at_col(view, &buf, al, *anchor_col), cl, x_at_col(view, &buf, cl, *cursor_col));
        }
        Op::AddCaret { line, column } => {
            let it = d.iter_at(*line, *column);
            toggle_caret(view, d, it.offset());
        }
        Op::ClearCarets => clear(view),
        Op::AddNext { case, word } => {
            add_next(view, d, *case, *word, false);
        }
        Op::SkipNext { case, word } => {
            add_next(view, d, *case, *word, true);
        }
        Op::SelectAll { case, word } => {
            select_all(view, d, *case, *word);
        }
        Op::MultiPaste { text, block } => paste_text(view, d, text, *block),
        Op::ColumnInsert { text, start, step, repeat, base, leading } => {
            let what = match text {
                Some(t) => ColumnContent::Text(t.clone()),
                None => ColumnContent::Numbers { start: *start, step: *step, repeat: *repeat, base: *base, leading: leading_from(leading) },
            };
            column_insert(view, d, &what);
        }
        _ => return false,
    }
    true
}

pub fn leading_from(s: &str) -> blockops::Leading {
    match s {
        "zeros" => blockops::Leading::Zeros,
        "spaces" => blockops::Leading::Spaces,
        _ => blockops::Leading::None,
    }
}

// ---------------------------------------------------------------------------
// drawing (called from KladdeView::snapshot_layer)
// ---------------------------------------------------------------------------

fn scheme_color(view: &sourceview5::View, style: &str, prop: &str) -> Option<gdk::RGBA> {
    let buf = view.buffer().downcast::<sourceview5::Buffer>().ok()?;
    let st = buf.style_scheme()?.style(style)?;
    let s: Option<String> = st.property(prop);
    gdk::RGBA::parse(s?.as_str()).ok()
}

/// Extra cursors, their selections and the rectangle – only what is visible.
pub fn draw(view: &sourceview5::View, snapshot: &gtk::Snapshot, carets_on: bool) {
    let Some(k) = kv(view) else { return };
    let s = k.sel().borrow();
    if s.extras.is_empty() && s.rect.is_none() && s.primary_v.1 == 0 {
        return;
    }
    let buf = view.buffer();
    let vis = view.visible_rect();
    // the main cursor in virtual space (GTK draws it at the line's end)
    if s.rect.is_none() && s.primary_v.1 > 0 && carets_on {
        let it = buf.iter_at_mark(&buf.get_insert());
        let loc = view.iter_location(&it);
        let x = loc.x() as f64 + s.primary_v.1 as f64 * cell_width(view);
        let c = scheme_color(view, "cursor", "foreground").unwrap_or_else(|| view.color());
        snapshot.append_color(&c, &gtk::graphene::Rect::new(x as f32, loc.y() as f32, 1.5, loc.height().max(1) as f32));
    }
    let mut sel_color = scheme_color(view, "selection", "background").unwrap_or(gdk::RGBA::new(0.21, 0.52, 0.89, 1.0));
    sel_color.set_alpha(0.4);
    let caret_color = scheme_color(view, "cursor", "foreground").unwrap_or_else(|| view.color());
    let cell = cell_width(view);
    let fill = |c: &gdk::RGBA, x: f32, y: f32, w: f32, h: f32| {
        snapshot.append_color(c, &gtk::graphene::Rect::new(x, y, w, h));
    };
    // visible lines from y alone (a position right of a short line has no iter)
    let first_vis = line_at(view, vis.y());
    let last_vis = line_at(view, vis.y() + vis.height());
    if let Some(r) = &s.rect {
        let (al, cl) = r.lines(&buf);
        let (top, bottom) = (al.min(cl), al.max(cl));
        let (left, right) = (r.anchor_x.min(r.cursor_x), r.anchor_x.max(r.cursor_x));
        for line in first_vis.max(top)..=last_vis.min(bottom) {
            let Some(it) = buf.iter_at_line(line) else { continue };
            let loc = view.iter_location(&it);
            if loc.height() == 0 {
                continue; // folded
            }
            if right > left {
                fill(&sel_color, left as f32, loc.y() as f32, (right - left) as f32, loc.height() as f32);
            }
            if carets_on {
                fill(&caret_color, r.cursor_x as f32, loc.y() as f32, 1.5, loc.height() as f32);
            }
        }
        return;
    }
    let top = buf.iter_at_line(first_vis).map(|i| i.offset()).unwrap_or(0);
    let bottom = buf
        .iter_at_line(last_vis)
        .map(|mut i| {
            if !i.ends_line() {
                i.forward_to_line_end();
            }
            i.offset()
        })
        .unwrap_or(i32::MAX);
    let off = |m: &gtk::TextMark| if m.is_deleted() { 0 } else { buf.iter_at_mark(m).offset() };
    let from = s.extras.partition_point(|c| off(&c.cursor).max(off(&c.anchor)) < top);
    for c in &s.extras[from..] {
        if c.cursor.is_deleted() || c.anchor.is_deleted() {
            continue;
        }
        let (a, b) = (buf.iter_at_mark(&c.anchor), buf.iter_at_mark(&c.cursor));
        if a.offset().min(b.offset()) > bottom {
            break;
        }
        let (s_it, e_it) = if a.offset() <= b.offset() { (a, b) } else { (b, a) };
        if s_it.offset() != e_it.offset() {
            let mut it = s_it;
            loop {
                let mut line_end = it;
                if !line_end.ends_line() {
                    line_end.forward_to_line_end();
                }
                let stop = if line_end.offset() > e_it.offset() { e_it } else { line_end };
                let (l1, l2) = (view.iter_location(&it), view.iter_location(&stop));
                if l1.y() == l2.y() {
                    fill(&sel_color, l1.x() as f32, l1.y() as f32, (l2.x() - l1.x()).max(2) as f32, l1.height() as f32);
                } else {
                    let (y, h) = view.line_yrange(&it);
                    fill(&sel_color, l1.x() as f32, y as f32, (vis.x() + vis.width() - l1.x()).max(2) as f32, h as f32);
                }
                if stop.offset() >= e_it.offset() || !it.forward_line() {
                    break;
                }
            }
        }
        if carets_on {
            let loc = view.iter_location(&b);
            let x = loc.x() as f64 + c.vcursor as f64 * cell;
            fill(&caret_color, x as f32, loc.y() as f32, 1.5, loc.height().max(1) as f32);
        }
    }
}

// ---------------------------------------------------------------------------
// focus: each view keeps its own main cursor
// ---------------------------------------------------------------------------

/// Called when a view loses the focus: its main cursor is kept.
pub fn save_primary(view: &sourceview5::View) {
    let Some(k) = kv(view) else { return };
    let buf = view.buffer();
    let ins = buf.iter_at_mark(&buf.get_insert());
    let bound = buf.iter_at_mark(&buf.selection_bound());
    let existing = k.sel().borrow().saved.clone();
    match existing {
        Some((a, c)) if !a.is_deleted() && !c.is_deleted() => {
            buf.move_mark(&a, &bound);
            buf.move_mark(&c, &ins);
        }
        _ => k.sel().borrow_mut().saved = Some((buf.create_mark(None, &bound, false), buf.create_mark(None, &ins, false))),
    }
    k.stop_blink();
}

/// Called when a view gets the focus: its own main cursor comes back
/// (GTK shares one cursor between all views of a buffer).
pub fn restore_primary(view: &sourceview5::View) {
    let Some(k) = kv(view) else { return };
    let buf = view.buffer();
    let saved = k.sel().borrow().saved.clone();
    if let Some((a, c)) = saved {
        if !a.is_deleted() && !c.is_deleted() {
            busy(|| buf.select_range(&buf.iter_at_mark(&c), &buf.iter_at_mark(&a)));
        }
    }
    k.restart_blink();
}

/// (checks, round 20) the lines a column selection from `first` to `last` covers.
pub fn column_lines_for_check(view: &sourceview5::View, d: &Document, first: i32, last: i32) -> Vec<i32> {
    set_rect(view, d, first, 0, last, 0);
    let (r, _) = ranges(view, d);
    let v = r.iter().map(|x| d.buffer.iter_at_offset(x.cursor).line()).collect();
    clear(view);
    v
}
