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
        // (loading inserts exactly what the file holds)
        if !is_raw(b) || wd.upgrade().is_none_or(|d| d.raw_insert.get()) || !may_hold(text) {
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
                        *t.borrow_mut() = Some(visible(&text).into_owned());
                    }
                }
            }
            None
        });
        view.connect_local(sig, true, move |args| {
            if let Some(text) = taken.borrow_mut().take() {
                let v = args[0].get::<gtk::TextView>().ok()?;
                v.clipboard().set_text(&text);
            }
            None
        });
    }
}
