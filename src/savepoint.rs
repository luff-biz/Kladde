// SPDX-License-Identifier: GPL-3.0-or-later
//! Issue #60: "geändert" follows the save point in both directions.
//!
//! GTK's history forgets the save point at the first change after saving:
//! gtk_text_buffer_set_modified(TRUE) calls gtk_text_history_modified_changed,
//! which clears every mark it had (gtk 4.20, gtktexthistory.c). An undo past the
//! save point then showed the document unchanged although its text differed
//! from the file – closing asked nothing. (Also after undoing a saved "Alle
//! ersetzen".) Kladde++ notes a checksum of the text whenever the document
//! becomes unchanged by Kladde++ (loading, saving, reloading) and, after every
//! Ctrl+Z / Ctrl+Y, compares: changed exactly when the text is not the saved one.
//! A big document is read once per Ctrl+Z, its checksum made in a worker thread;
//! a question before closing decides at once (`settle_now`).
//!
//! Issue #63: what is saved is more than the text – the encoding, the BOM and,
//! for a text without a line break, the line ending setting. Those are not in
//! GTK's history; the first time one of them is changed by the person after a
//! save point (`before_property_change`) their values at the save point are
//! noted, and an undo that brings back the text keeps the document changed
//! while they differ.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

use crate::document::Document;

/// What else decides the bytes written (issue #63).
#[derive(Clone, Copy, PartialEq)]
struct Props {
    enc: crate::textio::Enc,
    bom: bool,
    eol: crate::textio::Eol,
}

impl Props {
    fn of(d: &Document) -> Props {
        Props { enc: d.encoding.get(), bom: d.bom.get(), eol: d.eol.get() }
    }
}

/// The checksum of a text and whether it has a line break at all.
type Look = ((usize, String), bool);

#[derive(Default)]
struct St {
    /// the checksum of the saved text (None: not known – never saved, or still
    /// being made)
    saved: Option<(usize, String)>,
    saved_token: u64,
    /// a comparison after an undo/redo waits for its answer (its token)
    pending: Option<u64>,
    /// the answer: (edit count it is for, checksum of the text then)
    current: Option<(u64, Look)>,
    /// the encoding, BOM and line ending at the save point – noted when the
    /// person first changes one of them after it (None: unchanged since)
    props: Option<Props>,
}

thread_local! {
    static STATE: RefCell<HashMap<u32, St>> = RefCell::new(HashMap::new());
    static TOKEN: Cell<u64> = const { Cell::new(0) };
    /// Kladde++'s own set_modified here – not a save point
    static INTERNAL: Cell<bool> = const { Cell::new(false) };
}

fn next_token() -> u64 {
    TOKEN.with(|t| {
        t.set(t.get() + 1);
        t.get()
    })
}

/// (GLib's MD5: C code, quick in every build – 8 MB took seconds with Rust's
/// hasher in the debug build)
fn checksum(text: &str) -> (usize, String) {
    (text.len(), glib::compute_checksum_for_data(glib::ChecksumType::Md5, text.as_bytes()).map(|g| g.to_string()).unwrap_or_default())
}

fn look(text: &str) -> Look {
    (checksum(text), text.as_bytes().iter().any(|b| matches!(b, b'\n' | b'\r')))
}

fn big(d: &Document) -> bool {
    d.buffer.char_count() >= crate::docreplace::BIG_TEXT
}

/// Watches `d`: the save point is noted whenever it becomes unchanged – not
/// while GTK undoes or redoes (its own marks set it then).
pub fn attach(d: &Rc<Document>) {
    let stepping = Rc::new(Cell::new(false));
    for sig in ["undo", "redo"] {
        let s2 = stepping.clone();
        d.buffer.connect_local(sig, false, move |_| {
            s2.set(true);
            None
        });
        let s2 = stepping.clone();
        d.buffer.connect_local(sig, true, move |_| {
            s2.set(false);
            None
        });
    }
    let w = Rc::downgrade(d);
    d.buffer.connect_modified_changed(move |b| {
        if b.is_modified() || stepping.get() || INTERNAL.with(|i| i.get()) {
            return;
        }
        if let Some(d) = w.upgrade() {
            note_saved(&d);
        }
    });
    note_saved(d);
}

/// The document's text is its file's now: its checksum (a big one's in a
/// worker thread).
fn note_saved(d: &Rc<Document>) {
    let token = next_token();
    if !big(d) {
        let sum = checksum(&d.text());
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let st = s.entry(d.id).or_default();
            st.saved = Some(sum);
            st.saved_token = token;
            st.props = None;
        });
        return;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.entry(d.id).or_default();
        st.saved = None;
        st.saved_token = token;
        st.props = None;
    });
    let text = d.text();
    let w = Rc::downgrade(d);
    glib::spawn_future_local(async move {
        let Ok(sum) = gtk::gio::spawn_blocking(move || checksum(&text)).await else { return };
        let Some(d) = w.upgrade() else { return };
        let ours = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let st = s.entry(d.id).or_default();
            if st.saved_token == token {
                st.saved = Some(sum);
                true
            } else {
                false
            }
        });
        if ours {
            apply(&d);
        }
    });
}

/// After a Ctrl+Z / Ctrl+Y (and when a cancelled replacement is taken back):
/// changed exactly when the text is not the saved one.
pub fn after_undo(d: &Rc<Document>, snap: Option<std::sync::Arc<String>>) {
    if !big(d) {
        let sum = look(&d.text());
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let st = s.entry(d.id).or_default();
            st.pending = None;
            st.current = Some((d.edits.get(), sum));
        });
        apply(d);
        return;
    }
    let token = next_token();
    let gen = d.edits.get();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.entry(d.id).or_default();
        st.pending = Some(token);
        st.current = None;
    });
    let text = snap.unwrap_or_else(|| std::sync::Arc::new(d.text()));
    let w = Rc::downgrade(d);
    glib::spawn_future_local(async move {
        let Ok(sum) = gtk::gio::spawn_blocking(move || look(&text)).await else { return };
        let Some(d) = w.upgrade() else { return };
        let ours = STATE.with(|s| {
            let mut s = s.borrow_mut();
            let st = s.entry(d.id).or_default();
            if st.pending == Some(token) {
                st.pending = None;
                st.current = Some((gen, sum));
                true
            } else {
                false
            }
        });
        if ours {
            apply(&d);
        }
    });
}

/// Issue #61: the comparison after an undo starts a moment later – until then
/// a question before closing decides at once (`settle_now`).
pub fn mark_pending(d: &Document) {
    let token = next_token();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.entry(d.id).or_default();
        st.pending = Some(token);
        st.current = None;
    });
}

/// Issue #63: the person is about to change the encoding, the BOM or the line
/// ending without changing the text – their values at the save point are noted
/// (once: a later change compares with the same save point).
pub fn before_property_change(d: &Document) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let st = s.entry(d.id).or_default();
        if st.props.is_none() {
            st.props = Some(Props::of(d));
        }
    });
}

/// Issue #66: after such a change – when the encoding, the BOM and the line ending
/// are those of the save point again, the text decides (UTF-8 → UTF-16 → UTF-8
/// without a change of the text is unchanged again).
pub fn after_property_change(d: &Document) {
    let back = STATE.with(|s| s.borrow().get(&d.id).and_then(|st| st.props).is_some_and(|p| p == Props::of(d)));
    if back {
        if let Some(d) = crate::fileio::the_editor().and_then(|ed| ed.doc_by_id(d.id)) {
            after_undo(&d, None);
        }
    }
}

/// Compares when both checksums are there and the text did not change since.
fn apply(d: &Document) {
    let now = Props::of(d);
    let decided = STATE.with(|s| {
        let s = s.borrow();
        let st = s.get(&d.id)?;
        let (gen, (cur, breaks)) = st.current.as_ref()?;
        let saved = st.saved.as_ref()?;
        // (the line ending setting matters for the file only without line breaks:
        // with them the text itself holds them)
        let props_differ = st.props.is_some_and(|p| p.enc != now.enc || p.bom != now.bom || (!*breaks && p.eol != now.eol));
        (*gen == d.edits.get()).then_some(cur != saved || props_differ)
    });
    if let Some(modified) = decided {
        STATE.with(|s| {
            if let Some(st) = s.borrow_mut().get_mut(&d.id) {
                st.current = None;
            }
        });
        set(d, modified);
    }
}

/// Sets the state without making it a save point (a cancelled replacement
/// puts back the text – and the state – of its start).
pub fn set_quietly(d: &Document, modified: bool) {
    set(d, modified);
}

fn set(d: &Document, modified: bool) {
    if d.buffer.is_modified() != modified {
        INTERNAL.with(|i| i.set(true));
        d.buffer.set_modified(modified);
        INTERNAL.with(|i| i.set(false));
    }
}

/// Before a question about unsaved text: a comparison still on its way is made
/// now, from the whole text.
pub fn settle_now(d: &Document) {
    let (waiting, saved_known) = STATE.with(|s| s.borrow().get(&d.id).map(|st| (st.pending.is_some(), st.saved.is_some())).unwrap_or((false, false)));
    if !waiting {
        return;
    }
    let sum = look(&d.text());
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().get_mut(&d.id) {
            st.pending = None;
            st.current = Some((d.edits.get(), sum));
        }
    });
    if saved_known {
        apply(d);
    } else {
        // (the checksum of the saved text is still being made – a moment after
        // saving: changed, on the safe side, until its answer compares)
        set(d, true);
    }
}

/// The document is closed: its notes go.
pub fn forget(id: u32) {
    STATE.with(|s| s.borrow_mut().remove(&id));
}
