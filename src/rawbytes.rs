// SPDX-License-Identifier: GPL-3.0-or-later
//! Issue #29: the placeholders of invalid bytes (issue #16) stay apart from
//! real text.
//!
//! A document opened as UTF-8 with a few invalid bytes holds each of them as
//! U+EF80–U+EFFF (`textio::raw_byte_char`); saving writes them back as their
//! byte. A real character of that range (a Nerd Font icon) would be saved as
//! a raw byte too. So in such a document:
//!
//! - characters of that range only come from the file itself: loading,
//!   undo/redo, and text the same edit step took out first (sorting, moving
//!   lines, changing case, replacing). Any other one – typed, pasted, dropped,
//!   from MCP or a macro – becomes U+FFFD (visible), and the notice says so;
//! - copying (clipboard, PRIMARY, Kladde++'s own copy commands) gives U+FFFD
//!   for them – another document never gets a placeholder;
//! - another encoding than UTF-8 can't hold them: changing it warns, and
//!   saving asks (the dialog of characters the encoding can't hold).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

const RAW: &str = "kladde-raw-bytes";

/// Marks the buffer of a document that holds invalid bytes of its file.
pub fn set_raw(buffer: &impl IsA<gtk::TextBuffer>, raw: bool) {
    // SAFETY: the key is only ever used with a bool
    unsafe { buffer.as_ref().set_data(RAW, raw) };
}

pub fn is_raw(buffer: &impl IsA<gtk::TextBuffer>) -> bool {
    // SAFETY: the key is only ever used with a bool
    unsafe { buffer.as_ref().data::<bool>(RAW).is_some_and(|p| *p.as_ref()) }
}

fn is_placeholder(c: char) -> bool {
    crate::textio::raw_byte_of(c).is_some()
}

/// Cheap first look: every placeholder starts with the UTF-8 byte 0xEE.
fn may_hold(text: &str) -> bool {
    text.as_bytes().contains(&0xEE) && text.chars().any(is_placeholder)
}

/// `text` as it may leave a document with invalid bytes: placeholders → U+FFFD.
pub fn visible(text: &str) -> std::borrow::Cow<'_, str> {
    if may_hold(text) {
        std::borrow::Cow::Owned(text.chars().map(|c| if is_placeholder(c) { '\u{FFFD}' } else { c }).collect())
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// `visible` only when `buffer` is a document with invalid bytes.
pub fn visible_from<'a>(buffer: &impl IsA<gtk::TextBuffer>, text: &'a str) -> std::borrow::Cow<'a, str> {
    if is_raw(buffer) {
        visible(text)
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

thread_local! {
    /// issue #35: an insert of the document's own text (paste after cut/copy in
    /// the same document, an unchanged line written back) keeps its placeholders
    static TRUSTED: Cell<bool> = const { Cell::new(false) };
    /// issue #35: the last copy or cut out of a document with invalid bytes:
    /// its buffer, its text with the placeholders and what the clipboard got
    static LAST: RefCell<Option<(glib::WeakRef<gtk::TextBuffer>, String, gtk::gdk::ContentProvider)>> = const { RefCell::new(None) };
}

/// Runs `f` with inserts that may hold placeholders (the document's own text).
pub fn trusted<R>(f: impl FnOnce() -> R) -> R {
    let prev = TRUSTED.with(|t| t.replace(true));
    let r = f();
    TRUSTED.with(|t| t.set(prev));
    r
}

/// Issue #35: the edits that make the document's text (`old`, with
/// placeholders) say `new` (as read through MCP: U+FFFD for each invalid
/// byte) – line by line: a line that reads the same keeps its bytes, the
/// others are written as given. (char start, char end, new text) ascending.
pub fn write_back(old: &str, new: &str) -> Vec<(i32, i32, String)> {
    let split = |t: &str| -> Vec<String> { t.split_inclusive('\n').map(str::to_string).collect() };
    let old_lines = split(old);
    let shown: Vec<String> = old_lines.iter().map(|l| visible(l).into_owned()).collect();
    let new_lines = split(new);
    let mut starts = Vec::with_capacity(old_lines.len() + 1);
    let mut c = 0i32;
    for l in &old_lines {
        starts.push(c);
        c += l.chars().count() as i32;
    }
    starts.push(c);
    let ops = similar::capture_diff_slices(similar::Algorithm::Myers, &shown, &new_lines);
    let mut out: Vec<(i32, i32, String)> = Vec::new();
    for op in ops {
        let (tag, o, n) = op.as_tag_tuple();
        if tag == similar::DiffTag::Equal {
            continue;
        }
        let text: String = new_lines[n].concat();
        match out.last_mut() {
            Some(last) if last.1 == starts[o.start] => {
                last.1 = starts[o.end];
                last.2.push_str(&text);
            }
            _ => out.push((starts[o.start], starts[o.end], text)),
        }
    }
    out
}

#[derive(Default)]
struct State {
    /// placeholders the current edit step took out (they may go back in)
    pool: HashMap<char, usize>,
    in_action: bool,
    undoing: bool,
    /// our own insert of the replaced text
    reinserting: bool,
}

/// Watches the document's buffer; `replaced(n)` hears of n placeholders that
/// came from outside and were replaced.
pub fn attach(doc: &Rc<crate::document::Document>, replaced: impl Fn(usize) + 'static) {
    let st = Rc::new(RefCell::new(State::default()));
    let b = &doc.buffer;
    let s = st.clone();
    b.connect_begin_user_action(move |_| {
        let mut s = s.borrow_mut();
        s.pool.clear();
        s.in_action = true;
    });
    let s = st.clone();
    b.connect_end_user_action(move |_| {
        let mut s = s.borrow_mut();
        s.pool.clear();
        s.in_action = false;
    });
    // undo and redo put back what the document held ("undo"/"redo" run last:
    // a handler connected normally runs before GTK's, one connected after, after)
    for sig in ["undo", "redo"] {
        let s = st.clone();
        b.connect_local(sig, false, move |_| {
            s.borrow_mut().undoing = true;
            None
        });
        let s = st.clone();
        b.connect_local(sig, true, move |_| {
            s.borrow_mut().undoing = false;
            None
        });
    }
    let s = st.clone();
    b.connect_delete_range(move |b, start, end| {
        if !is_raw(b) || !s.borrow().in_action {
            return;
        }
        let t = b.text(start, end, true);
        if !may_hold(&t) {
            return;
        }
        let mut s = s.borrow_mut();
        for c in t.chars().filter(|c| is_placeholder(*c)) {
            *s.pool.entry(c).or_default() += 1;
        }
    });
    let s = st.clone();
    let wd = Rc::downgrade(doc);
    let replaced = Rc::new(replaced);
    let pending = Rc::new(Cell::new(0usize));
    b.connect_insert_text(move |b, iter, text| {
        // (loading inserts exactly what the file holds; issue #35: so does the
        // document's own text – paste after cut, unchanged lines written back)
        if !is_raw(b) || TRUSTED.with(|t| t.get()) || wd.upgrade().is_none_or(|d| d.raw_insert.get()) || !may_hold(text) {
            return;
        }
        let new: String = {
            let mut s = s.borrow_mut();
            if s.undoing || s.reinserting {
                return;
            }
            text.chars()
                .map(|c| {
                    if !is_placeholder(c) {
                        return c;
                    }
                    match s.pool.get_mut(&c) {
                        Some(n) if *n > 0 => {
                            *n -= 1;
                            c
                        }
                        _ => '\u{FFFD}',
                    }
                })
                .collect()
        };
        if new == text {
            return;
        }
        let n = new.chars().zip(text.chars()).filter(|(a, b)| a != b).count();
        b.stop_signal_emission_by_name("insert-text");
        s.borrow_mut().reinserting = true;
        b.insert(iter, &new);
        s.borrow_mut().reinserting = false;
        // the notice once the change is done (not inside GTK's signal)
        if pending.replace(pending.get() + n) == 0 {
            let (p, r) = (pending.clone(), replaced.clone());
            glib::idle_add_local_once(move || r(p.replace(0)));
        }
    });
}

/// Copy and cut in a view of a document with invalid bytes: the clipboard
/// gets U+FFFD for their placeholders (GTK copies the buffer's characters).
/// Issue #35: pasted into the SAME document (the clipboard still holds that
/// copy), the bytes come back – a cut and paste moves them.
pub fn attach_view(view: &sourceview5::View) {
    for sig in ["copy-clipboard", "cut-clipboard"] {
        let taken: Rc<RefCell<Option<String>>> = Rc::default();
        let t = taken.clone();
        view.connect_local(sig, false, move |args| {
            let v = args[0].get::<gtk::TextView>().ok()?;
            let b = v.buffer();
            if is_raw(&b) {
                if let Some((s, e)) = b.selection_bounds() {
                    let text = b.text(&s, &e, true);
                    if may_hold(&text) {
                        *t.borrow_mut() = Some(text.to_string());
                    }
                }
            }
            None
        });
        view.connect_local(sig, true, move |args| {
            if let Some(raw) = taken.borrow_mut().take() {
                let v = args[0].get::<gtk::TextView>().ok()?;
                let p = gtk::gdk::ContentProvider::for_value(&visible(&raw).into_owned().to_value());
                let _ = v.clipboard().set_content(Some(&p));
                LAST.with(|l| *l.borrow_mut() = Some((v.buffer().downgrade(), raw, p)));
            }
            None
        });
    }
    view.connect_local("paste-clipboard", false, |args| {
        let v = args[0].get::<sourceview5::View>().ok()?;
        let b = v.buffer();
        if !is_raw(&b) || !v.is_editable() || crate::multicursor::is_multi(&v) {
            return None;
        }
        let content = v.clipboard().content();
        let raw = LAST.with(|l| {
            l.borrow().as_ref().and_then(|(w, raw, p)| (w.upgrade().as_ref() == Some(&b) && content.as_ref() == Some(p)).then(|| raw.clone()))
        })?;
        v.stop_signal_emission_by_name("paste-clipboard");
        b.begin_user_action();
        b.delete_selection(true, true);
        trusted(|| b.insert_interactive_at_cursor(&raw, true));
        b.end_user_action();
        v.scroll_mark_onscreen(&b.get_insert());
        None
    });
}
