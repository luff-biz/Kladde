// SPDX-License-Identifier: GPL-3.0-or-later
//! "Zeilen ausblenden" like Notepad++'s Hide Lines (Alt+H, round 20): the
//! selected lines disappear (an invisible tag, the text itself stays and is
//! saved unchanged); a marker in the margin next to them shows them again
//! with one click; "Alle Zeilen einblenden" shows every block. The session
//! remembers the blocks. They share the "hidden lines" of folding
//! (`Document::is_line_hidden`), so every jump target (search, "Alle
//! finden", Gehe zu, bookmarks, function list, changes, MCP goto) shows them
//! again, a rectangle / column edit and the extra cursors skip them, and a
//! replacement inside them shows them (see `docreplace`).

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sourceview5::prelude::*;

use crate::document::Document;

impl Document {
    /// The hidden blocks as (first line, last line), sorted.
    pub fn hidden_blocks(&self) -> Vec<(i32, i32)> {
        let buf = &self.buffer;
        let mut v: Vec<(i32, i32)> = self
            .hidden_lines
            .borrow()
            .iter()
            .filter(|(s, e)| !s.is_deleted() && !e.is_deleted())
            .filter_map(|(s, e)| {
                let s = buf.iter_at_mark(s);
                let e = buf.iter_at_mark(e);
                if e.offset() <= s.offset() {
                    return None;
                }
                // a block at the end starts at the line break before it
                let first = if s.starts_line() { s.line() } else { s.line() + 1 };
                let last = if e.starts_line() { e.line() - 1 } else { e.line() };
                (last >= first).then_some((first, last))
            })
            .collect();
        v.sort_unstable();
        v
    }

    /// Hides lines `first..=last`. Err: what can't be hidden.
    pub fn hide_lines(&self, first: i32, last: i32) -> Result<(), &'static str> {
        let buf = &self.buffer;
        let n = buf.line_count();
        let (first, last) = (first.clamp(0, n - 1), last.clamp(0, n - 1));
        if first == 0 && last == n - 1 {
            return Err(crate::i18n::t("Mindestens eine Zeile muss sichtbar bleiben"));
        }
        let (s, e) = if last + 1 < n {
            (buf.iter_at_line(first).unwrap_or_else(|| buf.start_iter()), buf.iter_at_line(last + 1).unwrap_or_else(|| buf.end_iter()))
        } else {
            // the last lines: from the line break before them to the end
            let mut s = buf.iter_at_line(first - 1).unwrap_or_else(|| buf.start_iter());
            if !s.ends_line() {
                s.forward_to_line_end();
            }
            (s, buf.end_iter())
        };
        if e.offset() <= s.offset() {
            return Err(crate::i18n::t("Nichts zum Ausblenden"));
        }
        // text typed right before or after the block stays visible
        let sm = buf.create_mark(None, &s, false);
        let em = buf.create_mark(None, &e, true);
        self.hidden_lines.borrow_mut().push((sm, em));
        self.refresh_hidden_lines();
        Ok(())
    }

    /// Shows the block that contains `line` or whose marker is on `line`. True if one was shown.
    pub fn reveal_hidden_at(&self, line: i32) -> bool {
        let blocks = self.hidden_blocks();
        let hit = blocks.iter().find(|(f, l)| (line >= *f && line <= *l) || marker_line(*f, *l, self.buffer.line_count()) == line).copied();
        let Some((f, l)) = hit else { return false };
        self.remove_hidden_where(|a, b| a == f && b == l);
        true
    }

    /// Shows every block that has a line in `first..=last`.
    pub fn reveal_hidden_range(&self, first: i32, last: i32) -> bool {
        self.remove_hidden_where(|a, b| a <= last && b >= first)
    }

    pub fn show_all_lines(&self) -> usize {
        let n = self.hidden_blocks().len();
        self.remove_hidden_where(|_, _| true);
        n
    }

    fn remove_hidden_where(&self, pred: impl Fn(i32, i32) -> bool) -> bool {
        let buf = &self.buffer;
        let gone: Vec<(gtk::TextMark, gtk::TextMark)> = {
            let mut v = self.hidden_lines.borrow_mut();
            let (gone, keep): (Vec<_>, Vec<_>) = v.drain(..).partition(|(s, e)| {
                if s.is_deleted() || e.is_deleted() {
                    return true;
                }
                let si = buf.iter_at_mark(s);
                let ei = buf.iter_at_mark(e);
                if ei.offset() <= si.offset() {
                    return true;
                }
                let first = if si.starts_line() { si.line() } else { si.line() + 1 };
                let last = if ei.starts_line() { ei.line() - 1 } else { ei.line() };
                pred(first, last)
            });
            *v = keep;
            gone
        };
        for (s, e) in &gone {
            for m in [s, e] {
                if !m.is_deleted() {
                    buf.delete_mark(m);
                }
            }
        }
        if !gone.is_empty() {
            self.refresh_hidden_lines();
        }
        !gone.is_empty()
    }

    /// The hidden ranges as char offsets (for the shared invisible tag).
    pub fn hidden_line_ranges(&self) -> Vec<(i32, i32)> {
        let buf = &self.buffer;
        self.hidden_lines
            .borrow()
            .iter()
            .filter(|(s, e)| !s.is_deleted() && !e.is_deleted())
            .map(|(s, e)| (buf.iter_at_mark(s).offset(), buf.iter_at_mark(e).offset()))
            .filter(|(a, b)| b > a)
            .collect()
    }

    /// The line with the marker of block `first..=last` (the line above it, or below at the start).
    pub fn hidden_marker_line(&self, line: i32) -> bool {
        let n = self.buffer.line_count();
        self.hidden_blocks().iter().any(|(f, l)| marker_line(*f, *l, n) == line)
    }

    fn refresh_hidden_lines(&self) {
        self.apply_hidden_tags();
        for v in self.views() {
            sourceview5::prelude::ViewExt::gutter(&v, gtk::TextWindowType::Left).queue_draw();
        }
    }
}

fn marker_line(first: i32, last: i32, n: i32) -> i32 {
    if first > 0 {
        first - 1
    } else {
        (last + 1).min(n - 1)
    }
}

/// Alt+H: hides the selected lines (or the cursor's line).
pub fn hide_selection(ed: &Rc<crate::editor::Editor>) {
    let Some(d) = ed.current() else { return };
    let (s, e) = crate::selection::primary_iters(&d);
    let first = s.line();
    // a selection ending at the start of a line does not take that line
    let last = if e.starts_line() && e.line() > s.line() { e.line() - 1 } else { e.line() };
    crate::multicursor::clear(&d.active_view());
    match d.hide_lines(first, last) {
        Ok(()) => {
            // the cursor goes to the line after (or before) the block
            let n = d.buffer.line_count();
            let target = if last + 1 < n { last + 1 } else { (first - 1).max(0) };
            if let Some(it) = d.buffer.iter_at_line(target) {
                d.buffer.place_cursor(&it);
            }
            ed.toast(&crate::trn!(last - first + 1, "{} Zeile ausgeblendet – das Symbol am Rand blendet sie wieder ein", "{} Zeilen ausgeblendet – das Symbol am Rand blendet sie wieder ein", last - first + 1));
            ed.schedule_session_save();
        }
        Err(e) => ed.toast(e),
    }
}

/// The marker column: a "show" symbol next to each hidden block; a click shows it.
pub fn attach_marker(doc: &Rc<Document>, view: &sourceview5::View) {
    let r = crate::kview::new_pixbuf_renderer();
    r.set_width_request(16);
    let d = Rc::downgrade(doc);
    r.connect_query_data(move |r, _, line| {
        let Some(d) = d.upgrade() else { return };
        let on = !d.hidden_lines.borrow().is_empty() && d.hidden_marker_line(line as i32);
        r.set_icon_name(if on { Some("view-reveal-symbolic") } else { None });
    });
    let d = Rc::downgrade(doc);
    r.connect_query_activatable(move |_, iter, _| d.upgrade().is_some_and(|d| !d.hidden_lines.borrow().is_empty() && d.hidden_marker_line(iter.line())));
    let d = Rc::downgrade(doc);
    r.connect_activate(move |r, iter, _, button, _, _| {
        if button == 1 {
            if let Some(d) = d.upgrade() {
                d.reveal_hidden_at(iter.line());
                r.queue_draw();
            }
        }
    });
    sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left).insert(&r, 45);
}

/// The view moved into a hidden block (e.g. by a replacement): show it.
pub fn reveal_line(d: &Document, line: i32) {
    d.reveal_hidden_at(line);
}

/// After a replacement: blocks with a change in them are shown.
pub fn reveal_changed(d: &Document, changes: &[(i32, i32, String)]) {
    if d.hidden_lines.borrow().is_empty() || changes.is_empty() {
        return;
    }
    let buf = &d.buffer;
    let mut lines: Vec<i32> = changes.iter().map(|(s, _, _)| buf.iter_at_offset(*s).line()).collect();
    lines.dedup();
    for l in lines {
        if d.is_line_hidden(l) {
            d.reveal_hidden_at(l);
        }
    }
}

/// Restores the blocks of the session (after the text is there).
pub fn restore(d: &Rc<Document>, blocks: &[(i32, i32)]) {
    if blocks.is_empty() {
        return;
    }
    let (w, b) = (Rc::downgrade(d), blocks.to_vec());
    glib::idle_add_local_once(move || {
        if let Some(d) = w.upgrade() {
            for (f, l) in b.iter().rev() {
                let _ = d.hide_lines(*f, *l);
            }
        }
    });
}

thread_local! {
    static REVEALED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// (checks) how often an edit showed a hidden block before changing it.
pub fn revealed_by_edits() -> u64 {
    REVEALED.with(|r| r.get())
}

impl Document {
    /// Round 22: an edit at `so..eo` (an insertion: `so == eo`, `insert`)
    /// that would change hidden text – or join a hidden first line with the
    /// line before it – shows the block first (like Notepad++: hidden lines
    /// are never changed while hidden). True when something was shown.
    fn reveal_touched(&self, so: i32, eo: i32, insert: bool) -> bool {
        if self.hidden_lines.borrow().is_empty() {
            return false;
        }
        let buf = &self.buffer;
        let hit = |a: i32, b: i32| {
            if insert {
                so > a && so < b
            } else {
                // overlapping, or taking the line break right before the block
                (so < b && eo > a) || (eo == a && so < a && buf.iter_at_offset(a).starts_line())
            }
        };
        let gone: Vec<(gtk::TextMark, gtk::TextMark)> = {
            let mut v = self.hidden_lines.borrow_mut();
            let (gone, keep): (Vec<_>, Vec<_>) = v.drain(..).partition(|(sm, em)| {
                !sm.is_deleted() && !em.is_deleted() && hit(buf.iter_at_mark(sm).offset(), buf.iter_at_mark(em).offset())
            });
            *v = keep;
            gone
        };
        if gone.is_empty() {
            return false;
        }
        for (s, e) in &gone {
            for m in [s, e] {
                if !m.is_deleted() {
                    buf.delete_mark(m);
                }
            }
        }
        self.refresh_hidden_lines();
        REVEALED.with(|r| r.set(r.get() + 1));
        true
    }
}

/// Round 22: the guard of hidden lines – runs before every deletion and
/// insertion of the buffer (keys, several cursors, line commands, macros,
/// MCP alike) and shows a block the change would touch. Connected through
/// GLib directly: showing the block changes tags, and GTK asks a handler that
/// does so to make the iterators of the signal valid again – which needs the
/// signal's own iterators (gtk-rs hands out copies).
pub fn attach_guard(doc: &Rc<Document>) {
    use gtk::glib::translate::ToGlibPtr;
    unsafe extern "C" fn destroy(data: glib::ffi::gpointer, _: *mut glib::gobject_ffi::GClosure) {
        // SAFETY: the Box made below, freed once when the handler goes
        drop(unsafe { Box::from_raw(data as *mut std::rc::Weak<Document>) });
    }
    unsafe extern "C" fn on_delete(buf: *mut gtk::ffi::GtkTextBuffer, s: *mut gtk::ffi::GtkTextIter, e: *mut gtk::ffi::GtkTextIter, data: glib::ffi::gpointer) {
        // SAFETY: GTK passes valid iterators of `buf`; `data` is our Weak
        unsafe {
            let w = &*(data as *const std::rc::Weak<Document>);
            let Some(d) = w.upgrade() else { return };
            let (so, eo) = (gtk::ffi::gtk_text_iter_get_offset(s), gtk::ffi::gtk_text_iter_get_offset(e));
            if d.reveal_touched(so, eo, false) {
                gtk::ffi::gtk_text_buffer_get_iter_at_offset(buf, s, so);
                gtk::ffi::gtk_text_buffer_get_iter_at_offset(buf, e, eo);
            }
        }
    }
    unsafe extern "C" fn on_insert(buf: *mut gtk::ffi::GtkTextBuffer, it: *mut gtk::ffi::GtkTextIter, _text: *const std::ffi::c_char, _len: std::ffi::c_int, data: glib::ffi::gpointer) {
        // SAFETY: as above
        unsafe {
            let w = &*(data as *const std::rc::Weak<Document>);
            let Some(d) = w.upgrade() else { return };
            let o = gtk::ffi::gtk_text_iter_get_offset(it);
            if d.reveal_touched(o, o, true) {
                gtk::ffi::gtk_text_buffer_get_iter_at_offset(buf, it, o);
            }
        }
    }
    let obj: *mut glib::gobject_ffi::GObject = doc.buffer.upcast_ref::<glib::Object>().to_glib_none().0;
    // SAFETY: the handlers match the signals' signatures; the data lives until disconnected
    unsafe {
        let cb_delete: unsafe extern "C" fn(*mut gtk::ffi::GtkTextBuffer, *mut gtk::ffi::GtkTextIter, *mut gtk::ffi::GtkTextIter, glib::ffi::gpointer) = on_delete;
        glib::gobject_ffi::g_signal_connect_data(
            obj,
            c"delete-range".as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(cb_delete as *const ())),
            Box::into_raw(Box::new(Rc::downgrade(doc))) as glib::ffi::gpointer,
            Some(destroy),
            0,
        );
        let cb_insert: unsafe extern "C" fn(*mut gtk::ffi::GtkTextBuffer, *mut gtk::ffi::GtkTextIter, *const std::ffi::c_char, std::ffi::c_int, glib::ffi::gpointer) = on_insert;
        glib::gobject_ffi::g_signal_connect_data(
            obj,
            c"insert-text".as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(cb_insert as *const ())),
            Box::into_raw(Box::new(Rc::downgrade(doc))) as glib::ffi::gpointer,
            Some(destroy),
            0,
        );
    }
}
