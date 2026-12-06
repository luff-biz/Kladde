// SPDX-License-Identifier: GPL-3.0-or-later
//! Änderungsverlauf like Notepad++ 8.4+ (round 20): a narrow bar in the
//! margin shows for every line whether it was changed and not saved
//! (orange), changed and saved (green), changed and taken back to the saved
//! state (yellow-green) or back to the state when the file was opened (blue).
//! The states come from comparing line lists – the text when the file was
//! opened ("origin"), the last saved text, and the current text – so every
//! way of changing the text (typing, undo/redo, several cursors, column
//! mode, replace, compare's "übernehmen", macros, MCP) is covered the same
//! way. Recomputed in a worker thread shortly after a change; switched off
//! for very large documents. "Änderungsverlauf löschen" makes the current
//! text the new origin. "Ansicht → Änderungsverlauf" shows/hides the bar;
//! "Suchen → Nächste/Vorherige Änderung" jump between changed lines.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::document::Document;

/// The state of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum State {
    #[default]
    None = 0,
    /// changed, not saved
    Modified = 1,
    /// changed and saved
    Saved = 2,
    /// changed after saving, then taken back to the saved text
    RevertedToModified = 3,
    /// changed, then taken back to the text when the file was opened
    RevertedToOrigin = 4,
}

impl State {
    fn from_u8(v: u8) -> State {
        match v {
            1 => State::Modified,
            2 => State::Saved,
            3 => State::RevertedToModified,
            4 => State::RevertedToOrigin,
            _ => State::None,
        }
    }
    /// The colours of Notepad++'s change history.
    pub fn colour(self) -> Option<&'static str> {
        // (the defaults; the scheme may give others – see `colour_of`)
        match self {
            State::None => None,
            State::Modified => Some("#ff8000"),
            State::Saved => Some("#00a000"),
            State::RevertedToModified => Some("#a0c000"),
            State::RevertedToOrigin => Some("#40a0bf"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            State::None => crate::i18n::t("unverändert"),
            State::Modified => crate::i18n::t("geändert, nicht gespeichert"),
            State::Saved => crate::i18n::t("geändert und gespeichert"),
            State::RevertedToModified => crate::i18n::t("auf gespeicherten Stand zurückgenommen"),
            State::RevertedToOrigin => crate::i18n::t("auf Originalstand zurückgenommen"),
        }
    }
}

/// Bigger documents get no change history (the comparison would be slow).
pub const MAX_LINES: usize = 200_000;
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

/// What the comparison needs: origin, saved text and what was touched.
#[derive(Clone, Debug, Default)]
pub struct Base {
    pub origin: Arc<Vec<String>>,
    pub saved: Arc<Vec<String>>,
    /// saved line → origin line it is equal to (None: changed since opening)
    pub saved_to_origin: Arc<Vec<Option<usize>>>,
    /// origin lines that were part of a change once
    pub origin_touched: Arc<Vec<bool>>,
    /// saved lines that were part of a change since the last save
    pub saved_touched: Arc<Vec<bool>>,
}

pub fn lines(text: &str) -> Vec<String> {
    crate::textio::gtk_lines(text).split('\n').map(str::to_string).collect()
}

/// How long one comparison may take (in the worker thread).
const DIFF_TIME: std::time::Duration = std::time::Duration::from_secs(3);

/// Round 22: the line comparison. Lines become numbers; common start and end
/// are cut off; lines that occur exactly once on both sides are anchors
/// (Patience: the longest increasing chain of them), the pieces between them
/// are compared the same way, and only small pieces without anchors go to
/// Myers. Scattered changes in a big file are therefore found exactly and
/// fast. When the time runs out the answer is `None` – nothing is guessed
/// (the old way marked everything after the cut as changed).
fn ops(old: &[String], new: &[String]) -> Option<Vec<similar::DiffOp>> {
    let deadline = std::time::Instant::now() + DIFF_TIME;
    let mut ids: std::collections::HashMap<&str, u32> = std::collections::HashMap::with_capacity(old.len() + 16);
    let mut a: Vec<u32> = Vec::with_capacity(old.len());
    for s in old {
        let n = ids.len() as u32;
        a.push(*ids.entry(s.as_str()).or_insert(n));
    }
    let mut b: Vec<u32> = Vec::with_capacity(new.len());
    for s in new {
        let n = ids.len() as u32;
        b.push(*ids.entry(s.as_str()).or_insert(n));
    }
    let pairs = matching(&a, &b, deadline)?;
    Some(to_ops(&pairs, a.len(), b.len()))
}

/// The matched lines (old index, new index), increasing in both.
fn matching(a: &[u32], b: &[u32], deadline: std::time::Instant) -> Option<Vec<(usize, usize)>> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    // pieces still to compare: (a range, b range); done in order
    let mut todo: Vec<(usize, usize, usize, usize)> = vec![(0, a.len(), 0, b.len())];
    let mut steps = 0u32;
    while let Some((mut a0, mut a1, mut b0, mut b1)) = todo.pop() {
        steps += 1;
        if steps % 64 == 0 && std::time::Instant::now() > deadline {
            return None;
        }
        while a0 < a1 && b0 < b1 && a[a0] == b[b0] {
            out.push((a0, b0));
            a0 += 1;
            b0 += 1;
        }
        let mut tail = Vec::new();
        while a0 < a1 && b0 < b1 && a[a1 - 1] == b[b1 - 1] {
            a1 -= 1;
            b1 -= 1;
            tail.push((a1, b1));
        }
        if a0 < a1 && b0 < b1 {
            let anchors = unique_chain(&a[a0..a1], &b[b0..b1]);
            let (la, lb) = (a1 - a0, b1 - b0);
            // a big piece whose unique lines are nearly all in another order
            // (e.g. the lines reversed): all of it is changed
            let shuffled = la.min(lb) > 2000 && anchors.len() * 50 < la.min(lb) && !anchors.is_empty();
            if shuffled {
                // nothing matched in this piece
            } else if anchors.is_empty() {
                {
                    for op in similar::capture_diff_slices_deadline(similar::Algorithm::Myers, &a[a0..a1], &b[b0..b1], Some(deadline)) {
                        if let similar::DiffOp::Equal { old_index, new_index, len } = op {
                            for k in 0..len {
                                out.push((a0 + old_index + k, b0 + new_index + k));
                            }
                        }
                    }
                    if std::time::Instant::now() > deadline {
                        return None;
                    }
                }
            } else {
                // the pieces between the anchors, in order (stack: reversed)
                let mut pieces = Vec::new();
                let (mut pa, mut pb) = (a0, b0);
                for (i, j) in anchors {
                    pieces.push((pa, a0 + i, pb, b0 + j));
                    pieces.push((a0 + i, a0 + i + 1, b0 + j, b0 + j + 1));
                    pa = a0 + i + 1;
                    pb = b0 + j + 1;
                }
                pieces.push((pa, a1, pb, b1));
                // the suffix is pushed as its own piece after the others
                if !tail.is_empty() {
                    todo.push((a1, a1 + tail.len(), b1, b1 + tail.len()));
                }
                for p in pieces.into_iter().rev() {
                    todo.push(p);
                }
                continue;
            }
        }
        tail.reverse();
        out.extend(tail);
    }
    Some(out)
}

/// Lines once in `a` and once in `b`: the longest chain increasing in both.
fn unique_chain(a: &[u32], b: &[u32]) -> Vec<(usize, usize)> {
    let mut seen: std::collections::HashMap<u32, (u32, usize, u32, usize)> = std::collections::HashMap::new();
    for (i, x) in a.iter().enumerate() {
        let e = seen.entry(*x).or_insert((0, i, 0, 0));
        e.0 += 1;
    }
    for (j, x) in b.iter().enumerate() {
        if let Some(e) = seen.get_mut(x) {
            e.2 += 1;
            e.3 = j;
        }
    }
    let mut cand: Vec<(usize, usize)> = seen.values().filter(|e| e.0 == 1 && e.2 == 1).map(|e| (e.1, e.3)).collect();
    if cand.is_empty() {
        return cand;
    }
    cand.sort_unstable_by_key(|c| c.1);
    // longest increasing subsequence of the old positions (patience sorting)
    let mut tops: Vec<usize> = Vec::new(); // index into cand
    let mut prev: Vec<Option<usize>> = vec![None; cand.len()];
    for k in 0..cand.len() {
        let pos = tops.partition_point(|&t| cand[t].0 < cand[k].0);
        if pos > 0 {
            prev[k] = Some(tops[pos - 1]);
        }
        if pos == tops.len() {
            tops.push(k);
        } else {
            tops[pos] = k;
        }
    }
    let mut chain = Vec::new();
    let mut cur = tops.last().copied();
    while let Some(k) = cur {
        chain.push(cand[k]);
        cur = prev[k];
    }
    chain.reverse();
    chain
}

/// Matched pairs → the operations (Equal runs; Insert/Delete/Replace between).
fn to_ops(pairs: &[(usize, usize)], na: usize, nb: usize) -> Vec<similar::DiffOp> {
    let mut v = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    let gap = |v: &mut Vec<similar::DiffOp>, i: usize, j: usize, ti: usize, tj: usize| {
        match (ti > i, tj > j) {
            (true, true) => v.push(similar::DiffOp::Replace { old_index: i, old_len: ti - i, new_index: j, new_len: tj - j }),
            (true, false) => v.push(similar::DiffOp::Delete { old_index: i, old_len: ti - i, new_index: j }),
            (false, true) => v.push(similar::DiffOp::Insert { old_index: i, new_index: j, new_len: tj - j }),
            (false, false) => {}
        }
    };
    let mut k = 0;
    while k < pairs.len() {
        let (pi, pj) = pairs[k];
        gap(&mut v, i, j, pi, pj);
        let mut len = 1;
        while k + len < pairs.len() && pairs[k + len] == (pi + len, pj + len) {
            len += 1;
        }
        v.push(similar::DiffOp::Equal { old_index: pi, new_index: pj, len });
        i = pi + len;
        j = pj + len;
        k += len;
    }
    gap(&mut v, i, j, na, nb);
    v
}

impl Base {
    /// A fresh start: `text` is origin and saved, nothing touched.
    pub fn new(text: &str) -> Base {
        let l = Arc::new(lines(text));
        let n = l.len();
        Base {
            origin: l.clone(),
            saved: l,
            saved_to_origin: Arc::new((0..n).map(Some).collect()),
            origin_touched: Arc::new(vec![false; n]),
            saved_touched: Arc::new(vec![false; n]),
        }
    }

    /// The states of the lines of `current`, and the base with what this
    /// comparison found touched (kept for later comparisons).
    pub fn states(&self, current: &[String]) -> (Vec<State>, Base) {
        let mut out = vec![State::None; current.len()];
        let mut saved_touched = (*self.saved_touched).clone();
        let mut origin_touched = (*self.origin_touched).clone();
        let touch = |j: usize, st: &mut Vec<bool>, ot: &mut Vec<bool>| {
            if let Some(t) = st.get_mut(j) {
                *t = true;
            }
            if let Some(Some(i)) = self.saved_to_origin.get(j) {
                if let Some(t) = ot.get_mut(*i) {
                    *t = true;
                }
            }
        };
        // current lines equal to a line of the origin (for "reverted to origin")
        let mut cur_to_origin: Vec<Option<usize>> = vec![None; current.len()];
        if !Arc::ptr_eq(&self.origin, &self.saved) {
            for op in ops(&self.origin, current).unwrap_or_default() {
                if let similar::DiffOp::Equal { old_index, new_index, len } = op {
                    for k in 0..len {
                        cur_to_origin[new_index + k] = Some(old_index + k);
                    }
                }
            }
        }
        let mut equal: Vec<(usize, usize)> = Vec::new(); // (current line, saved line)
        // round 22: no answer in time – nothing is marked (rather than wrongly)
        let Some(saved_ops) = ops(&self.saved, current) else { return (out, self.clone()) };
        for op in saved_ops {
            match op {
                similar::DiffOp::Equal { old_index, new_index, len } => {
                    for k in 0..len {
                        equal.push((new_index + k, old_index + k));
                    }
                }
                similar::DiffOp::Insert { new_index, new_len, old_index } => {
                    for k in new_index..new_index + new_len {
                        out[k] = State::Modified;
                    }
                    // a line split/joined next to it counts as touched too
                    let _ = old_index;
                }
                similar::DiffOp::Delete { old_index, old_len, new_index } => {
                    for j in old_index..old_index + old_len {
                        touch(j, &mut saved_touched, &mut origin_touched);
                    }
                    // the place of the deletion: the line after it (or the last line)
                    let at = new_index.min(current.len().saturating_sub(1));
                    if let Some(s) = out.get_mut(at) {
                        *s = State::Modified;
                    }
                }
                similar::DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                    for j in old_index..old_index + old_len {
                        touch(j, &mut saved_touched, &mut origin_touched);
                    }
                    for k in new_index..new_index + new_len {
                        out[k] = State::Modified;
                    }
                }
            }
        }
        // a changed line that is the original text again (undo after saving)
        for (k, s) in out.iter_mut().enumerate() {
            if *s == State::Modified {
                if let Some(i) = cur_to_origin[k] {
                    if origin_touched.get(i).copied().unwrap_or(false) {
                        *s = State::RevertedToOrigin;
                    }
                }
            }
        }
        for (k, j) in equal {
            if out[k] != State::None {
                continue;
            }
            out[k] = match self.saved_to_origin.get(j).copied().flatten() {
                Some(i) if origin_touched.get(i).copied().unwrap_or(false) => State::RevertedToOrigin,
                Some(_) => State::None,
                None if saved_touched.get(j).copied().unwrap_or(false) => State::RevertedToModified,
                None => State::Saved,
            };
        }
        let base = Base { saved_touched: Arc::new(saved_touched), origin_touched: Arc::new(origin_touched), ..self.clone() };
        (out, base)
    }

    /// After saving `text`: it is the new saved text.
    pub fn saved_as(&self, text: &str) -> Base {
        let l = lines(text);
        let mut map = vec![None; l.len()];
        for op in ops(&self.origin, &l).unwrap_or_default() {
            if let similar::DiffOp::Equal { old_index, new_index, len } = op {
                for k in 0..len {
                    map[new_index + k] = Some(old_index + k);
                }
            }
        }
        let n = l.len();
        Base { saved: Arc::new(l), saved_to_origin: Arc::new(map), saved_touched: Arc::new(vec![false; n]), ..self.clone() }
    }
}

/// Per document.
#[derive(Default)]
pub struct DocHistory {
    pub base: RefCell<Base>,
    pub states: RefCell<Rc<Vec<u8>>>,
    /// `Document::edits` the states belong to
    pub gen: Cell<u64>,
    pub job: Cell<u64>,
    /// round 22: counts changes of the base (opened, saved); a result computed
    /// with an older base is not taken over
    pub base_gen: Cell<u64>,
    timer: RefCell<Option<glib::SourceId>>,
    pub off: Cell<bool>,
}

thread_local! {
    static SHOW: Cell<bool> = const { Cell::new(true) };
}

/// "Ansicht → Änderungsverlauf".
pub fn set_shown(on: bool) {
    SHOW.with(|s| s.set(on));
}
pub fn shown() -> bool {
    SHOW.with(|s| s.get())
}

impl Document {
    /// The state of line `l` (None while switched off).
    pub fn change_state(&self, l: i32) -> State {
        if self.ch.off.get() || l < 0 {
            return State::None;
        }
        self.ch.states.borrow().get(l as usize).map(|v| State::from_u8(*v)).unwrap_or(State::None)
    }

    /// The text is new (opened, reloaded): it is the origin.
    pub fn change_reset(&self) {
        let text = self.text();
        let off = text.len() > MAX_BYTES || self.buffer.line_count() as usize > MAX_LINES;
        self.ch.off.set(off);
        *self.ch.base.borrow_mut() = if off { Base::default() } else { Base::new(&text) };
        *self.ch.states.borrow_mut() = Rc::new(Vec::new());
        self.ch.gen.set(self.edits.get());
        self.ch.job.set(self.ch.job.get() + 1);
        self.ch.base_gen.set(self.ch.base_gen.get() + 1);
        self.redraw_change_bars();
    }

    /// The current text was saved. Round 22: at once every "changed" line
    /// turns "saved" (the text on disk is the current text); the exact
    /// comparison runs in a worker thread – saving waits for nothing.
    pub fn change_saved(self: &Rc<Self>, text: String) {
        if self.ch.off.get() {
            return;
        }
        {
            let mut st = self.ch.states.borrow_mut();
            let v: Vec<u8> = st.iter().map(|s| if *s == State::Modified as u8 || *s == State::RevertedToModified as u8 { State::Saved as u8 } else { *s }).collect();
            *st = Rc::new(v);
        }
        self.redraw_change_bars();
        if let Some(id) = self.ch.timer.borrow_mut().take() {
            id.remove();
        }
        let job = self.ch.job.get() + 1;
        self.ch.job.set(job);
        let bg = self.ch.base_gen.get() + 1;
        self.ch.base_gen.set(bg);
        self.ch.gen.set(u64::MAX);
        let gen = self.edits.get();
        let base = self.ch.base.borrow().clone();
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = gtk::gio::spawn_blocking(move || {
                let b = base.saved_as(&text);
                let cur = lines(&text);
                let (st, b2) = b.states(&cur);
                (st, b2)
            })
            .await;
            let (Some(d), Ok((st, b))) = (w.upgrade(), r) else { return };
            if d.ch.base_gen.get() != bg {
                return;
            }
            // the new saved text is the base from now on, whatever came meanwhile
            *d.ch.base.borrow_mut() = b;
            if d.ch.job.get() == job && d.edits.get() == gen {
                *d.ch.states.borrow_mut() = Rc::new(st.into_iter().map(|s| s as u8).collect());
                d.ch.gen.set(gen);
                d.redraw_change_bars();
            } else {
                d.schedule_changes();
            }
        });
    }

    /// Synchronously (checks, jumping to changes).
    pub fn recompute_changes_now(&self) {
        if self.ch.off.get() {
            return;
        }
        let cur = lines(&self.text());
        let (st, b) = self.ch.base.borrow().states(&cur);
        *self.ch.base.borrow_mut() = b;
        *self.ch.states.borrow_mut() = Rc::new(st.into_iter().map(|s| s as u8).collect());
        self.ch.gen.set(self.edits.get());
        self.redraw_change_bars();
    }

    /// 0.25 s after the last change, in a worker thread.
    pub fn schedule_changes(self: &Rc<Self>) {
        if self.ch.off.get() {
            return;
        }
        if let Some(id) = self.ch.timer.borrow_mut().take() {
            id.remove();
        }
        let w = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            let Some(d) = w.upgrade() else { return };
            d.ch.timer.borrow_mut().take();
            if d.buffer.line_count() as usize > MAX_LINES || d.buffer.char_count() as usize > MAX_BYTES {
                d.ch.off.set(true);
                d.redraw_change_bars();
                return;
            }
            d.compute_changes_async(|_| {});
        });
        *self.ch.timer.borrow_mut() = Some(id);
    }

    /// Round 22: the comparison in a worker thread; `then` runs in the
    /// window's thread with `true` when the states are those of the current text.
    pub fn compute_changes_async(self: &Rc<Self>, then: impl FnOnce(bool) + 'static) {
        {
            let d = self;
            let job = d.ch.job.get() + 1;
            d.ch.job.set(job);
            let gen = d.edits.get();
            let bg = d.ch.base_gen.get();
            let base = d.ch.base.borrow().clone();
            let text = d.text();
            let w = Rc::downgrade(d);
            glib::spawn_future_local(async move {
                let r = gtk::gio::spawn_blocking(move || {
                    let cur = lines(&text);
                    base.states(&cur)
                })
                .await;
                let (Some(d), Ok((st, b))) = (w.upgrade(), r) else { return then(false) };
                // a newer job of the same text and base gives the same answer:
                // only the text and the base decide (round 22)
                let _ = job;
                if d.edits.get() != gen || d.ch.base_gen.get() != bg {
                    return then(false);
                }
                // only the "touched" marks are taken over (origin/saved may have changed meanwhile – no: same job)
                *d.ch.base.borrow_mut() = b;
                *d.ch.states.borrow_mut() = Rc::new(st.into_iter().map(|s| s as u8).collect());
                d.ch.gen.set(gen);
                d.redraw_change_bars();
                then(true);
            });
        }
    }

    /// Round 22: jumping to a change without waiting in the window's thread –
    /// when the states are old, they are computed in the worker first.
    pub fn next_change_async(self: &Rc<Self>, from: i32, forward: bool, then: impl FnOnce(Option<i32>) + 'static) {
        if self.ch.gen.get() == self.edits.get() {
            return then(self.next_change_in_states(from, forward));
        }
        self.next_change_retry(from, forward, 3, Box::new(then));
    }

    fn next_change_retry(self: &Rc<Self>, from: i32, forward: bool, tries: u32, then: Box<dyn FnOnce(Option<i32>)>) {
        let w = Rc::downgrade(self);
        self.compute_changes_async(move |fresh| {
            let Some(d) = w.upgrade() else { return };
            // the text changed meanwhile: once more with the new text
            if !fresh && tries > 0 && d.ch.gen.get() != d.edits.get() {
                return d.next_change_retry(from, forward, tries - 1, then);
            }
            then(d.next_change_in_states(from, forward));
        });
    }

    fn redraw_change_bars(&self) {
        for v in self.views() {
            let g = sourceview5::prelude::ViewExt::gutter(&v, gtk::TextWindowType::Left);
            g.queue_draw();
        }
    }

    /// The next (or previous) changed line after/before line `from` (wraps).
    pub fn next_change(&self, from: i32, forward: bool) -> Option<i32> {
        if self.ch.gen.get() != self.edits.get() {
            self.recompute_changes_now();
        }
        self.next_change_in_states(from, forward)
    }

    fn next_change_in_states(&self, from: i32, forward: bool) -> Option<i32> {
        let st = self.ch.states.borrow().clone();
        let n = st.len() as i32;
        if n == 0 {
            return None;
        }
        // the start of each block of changed lines
        let starts: Vec<i32> = (0..n).filter(|&l| st[l as usize] != 0 && (l == 0 || st[l as usize - 1] == 0 || st[l as usize - 1] != st[l as usize])).collect();
        if starts.is_empty() {
            return None;
        }
        if forward {
            starts.iter().copied().find(|&l| l > from).or(starts.first().copied())
        } else {
            starts.iter().rev().copied().find(|&l| l < from).or(starts.last().copied())
        }
    }
}

// ---------------------------------------------------------------------------
// the margin bar
// ---------------------------------------------------------------------------

mod imp {
    use super::*;
    use gtk::subclass::prelude::*;
    use sourceview5::subclass::prelude::*;

    #[derive(Default)]
    pub struct ChangeBar {
        pub doc: RefCell<std::rc::Weak<Document>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ChangeBar {
        const NAME: &'static str = "KladdeChangeBar";
        type Type = super::ChangeBar;
        type ParentType = sourceview5::GutterRenderer;
    }
    impl ObjectImpl for ChangeBar {}
    impl WidgetImpl for ChangeBar {}
    impl GutterRendererImpl for ChangeBar {
        fn snapshot_line(&self, snapshot: &gtk::Snapshot, lines: &sourceview5::GutterLines, line: u32) {
            if !super::shown() {
                return;
            }
            let Some(d) = self.doc.borrow().upgrade() else { return };
            let Some(c) = super::colour_of(d.change_state(line as i32)) else { return };
            let (y, h) = lines.line_yrange(line, sourceview5::GutterRendererAlignmentMode::Cell);
            let w = self.obj().width() as f32;
            snapshot.append_color(&c, &gtk::graphene::Rect::new((w - 4.0).max(0.0) - 1.0, y as f32, 4.0, h as f32));
        }
    }
}

glib::wrapper! {
    pub struct ChangeBar(ObjectSubclass<imp::ChangeBar>)
        @extends sourceview5::GutterRenderer, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

pub const BAR_CLASS: &str = "kladde-change-bar";

/// The bar for `view` of `doc` (both views of a document get one).
pub fn attach_bar(doc: &Rc<Document>, view: &sourceview5::View) {
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    let r: ChangeBar = glib::Object::new();
    *r.imp().doc.borrow_mut() = Rc::downgrade(doc);
    r.set_width_request(6);
    // issue #51: hidden with the setting off (the gutter gets narrower)
    r.add_css_class(BAR_CLASS);
    r.set_visible(shown());
    r.set_tooltip_text(Some(crate::i18n::t("Änderungsverlauf: orange geändert, grün gespeichert, gelbgrün auf Gespeichertes zurückgenommen, blau auf Original zurückgenommen")));
    sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left).insert(&r, 40);
}

/// Keeps the history of `doc` up to date (main view: also its bar).
pub fn attach(doc: &Rc<Document>) {
    doc.change_reset();
    attach_bar(doc, &doc.view);
    let w = Rc::downgrade(doc);
    doc.buffer.connect_changed(move |_| {
        if let Some(d) = w.upgrade() {
            if !d.bulk.get() {
                d.schedule_changes();
            }
        }
    });
    let w = Rc::downgrade(doc);
    doc.after_bulk.borrow_mut().push(Box::new(move || {
        if let Some(d) = w.upgrade() {
            d.schedule_changes();
        }
    }));
}

thread_local! {
    /// Paket H: the change history's colours from the colour scheme
    /// (kladde:change-*), None: the defaults
    static COLOURS: std::cell::Cell<[Option<gdk::RGBA>; 4]> = const { std::cell::Cell::new([None, None, None, None]) };
}

/// Paket H: the colours of the scheme (modified, saved, reverted to modified, reverted to the origin).
pub fn set_colours(c: [Option<gdk::RGBA>; 4]) {
    COLOURS.with(|x| x.set(c));
}

/// The colour of a state: the scheme's, else the default.
pub fn colour_of(s: State) -> Option<gdk::RGBA> {
    let i = match s {
        State::None => return None,
        State::Modified => 0,
        State::Saved => 1,
        State::RevertedToModified => 2,
        State::RevertedToOrigin => 3,
    };
    COLOURS.with(|x| x.get()[i]).or_else(|| s.colour().and_then(|c| gdk::RGBA::parse(c).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(t: &str) -> Vec<String> {
        lines(t)
    }
    fn st(v: &[State]) -> String {
        v.iter().map(|s| (*s as u8).to_string()).collect()
    }

    #[test]
    fn modified_saved_and_reverted() {
        let b = Base::new("a\nb\nc\nd");
        // nothing changed
        assert_eq!(st(&b.states(&l("a\nb\nc\nd")).0), "0000");
        // line b changed, line x inserted after d
        let (s, b2) = b.states(&l("a\nB\nc\nd\nx"));
        assert_eq!(st(&s), "01001");
        // taken back (undo): b is "reverted to origin"
        let (s, b3) = b2.states(&l("a\nb\nc\nd"));
        assert_eq!(st(&s), "0400");
        // saved with B: green
        let b4 = b3.saved_as("a\nB\nc\nd");
        let (s, b5) = b4.states(&l("a\nB\nc\nd"));
        assert_eq!(st(&s), "0200");
        // changed again after saving, then back to the saved text
        let (s, b6) = b5.states(&l("a\nBB\nc\nd"));
        assert_eq!(st(&s), "0100");
        let (s, b7) = b6.states(&l("a\nB\nc\nd"));
        assert_eq!(st(&s), "0300");
        // undo after saving, back to the text as opened: "reverted to origin"
        let (s, _) = b7.states(&l("a\nb\nc\nd"));
        assert_eq!(st(&s), "0400");
        // a deleted line marks the place where it was
        let (s, _) = Base::new("a\nb\nc").states(&l("a\nc"));
        assert_eq!(st(&s), "01");
    }

    #[test]
    fn crlf_is_the_same_text() {
        let b = Base::new("a\r\nb\r\n");
        assert_eq!(st(&b.states(&l("a\r\nb\r\n")).0), "000");
        assert_eq!(st(&b.states(&l("a\r\nx\r\n")).0), "010");
    }

    #[test]
    fn many_lines_quickly() {
        let text: String = (0..50_000).map(|i| format!("Zeile {i}\n")).collect();
        let b = Base::new(&text);
        let mut cur = l(&text);
        cur[25_000] = "geändert".into();
        cur.insert(40_000, "neu".into());
        let t = std::time::Instant::now();
        let (s, _) = b.states(&cur);
        assert!(t.elapsed().as_secs_f64() < 2.0);
        assert_eq!(s.iter().filter(|x| **x == State::Modified).count(), 2);
    }
}
