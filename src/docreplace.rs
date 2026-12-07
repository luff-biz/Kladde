// SPDX-License-Identifier: GPL-3.0-or-later
//! "Alle ersetzen" in an open document with the engine of "In Dateien
//! ersetzen" (round 20): the same PCRE2 options, a CRLF is one line end
//! ("$", "\s+$", "^\r?\n" never split it), a line break in the search ("\n",
//! literal or as escape) finds every line break, and a line break in the
//! replacement becomes exactly one line ending of the document. $1 and \1.
//! Used by the search bar (whole document and "In Auswahl") and by MCP; one
//! undo step.

use gtk::glib;
use gtk::prelude::*;
use sourceview5::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use crate::document::Document;
use gtk::gio;
use crate::macro_rec::Origin;
use crate::searchcore::{self, Mode, Query};
use crate::textio::Eol;

/// More matches are refused (the document stays unchanged).
pub const MAX: usize = 2_000_000;

/// The replacement text as it goes into a document with line ending `eol`:
/// literal line breaks (and, in regex mode, "\n" or "\r\n" escapes) become one
/// `eol` each; "Erweitert" escapes (\t, \x41 …) are resolved.
pub fn doc_replacement(r: &str, mode: Mode, eol: Eol) -> String {
    searchcore::replacement_text(r, mode, eol)
}

/// Issue #33: the replacement of the match that covers exactly the character
/// offsets `sel` – with the engine of "Alle ersetzen" ($1, $&, ${name}, \1 in
/// regex mode); None when `sel` is not a match. Used by the single "Ersetzen"
/// (search bar, macros).
pub fn replacement_for_match(text: &str, q: &Query, replacement: &str, eol: Eol, sel: (i32, i32)) -> Result<Option<String>, String> {
    if q.text.contains('\0') || replacement.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let rep = doc_replacement(replacement, q.mode, eol);
    if rep.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden.").into());
    }
    let byte = |c: i32| text.char_indices().nth(c.max(0) as usize).map(|x| x.0).unwrap_or(text.len());
    let (bs, be) = (byte(sel.0), byte(sel.1));
    let (found, _, _) = searchcore::replacements_from(&m, text, &rep, q.mode == Mode::Regex, bs, 1, &AtomicBool::new(false))?;
    Ok(found.into_iter().next().filter(|(s, e, _)| *s == bs && *e == be).map(|(_, _, new)| new))
}

/// The replacements of `q` in `text` as character offsets (start, end, new);
/// `range`: only matches inside these character offsets.
pub fn plan(text: &str, q: &Query, replacement: &str, eol: Eol, range: Option<(i32, i32)>) -> Result<Vec<(i32, i32, String)>, String> {
    if q.text.contains('\0') || replacement.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let rep = doc_replacement(replacement, q.mode, eol);
    if rep.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden.").into());
    }
    let (found, more, _) = searchcore::replacements_cancellable(&m, text, &rep, q.mode == Mode::Regex, MAX, &AtomicBool::new(false))?;
    if more {
        return Err(crate::tr!("Mehr als {MAX} Treffer – bitte die Suche eingrenzen. Nichts wurde geändert."));
    }
    let mut out = Vec::with_capacity(found.len());
    let (mut chars, mut at) = (0usize, 0usize);
    for (s, e, new) in found {
        chars += text[at..s].chars().count();
        let cs = chars;
        chars += text[s..e].chars().count();
        at = e;
        if range.is_none_or(|(a, b)| cs as i32 >= a && chars as i32 <= b) {
            out.push((cs as i32, chars as i32, new));
        }
    }
    Ok(out)
}

/// The next match of `q` after (or before) character offset `from`, as
/// character offsets; `wrap`: from the other end when there is none.
/// Also inside folded/hidden text (the search bar uses it then).
/// Paket F ("In Auswahl"): every match inside `range` (char offsets).
pub fn matches_in(text: &str, q: &Query, range: (i32, i32)) -> Result<Vec<(i32, i32)>, String> {
    Ok(plan(text, q, "", crate::textio::Eol::Lf, Some(range))?.into_iter().map(|(s, e, _)| (s, e)).collect())
}

/// Issue #34: the number of matches of `q` in `text` (the count of the search bar).
pub fn count(text: &str, q: &Query) -> Result<usize, String> {
    if q.text.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let (found, more, _) = searchcore::replacements_cancellable(&m, text, "", false, MAX, &AtomicBool::new(false))?;
    Ok(found.len() + usize::from(more))
}

/// Paket F: the next match inside `range` from `from` (wrapping inside the range).
pub fn next_match_in(text: &str, q: &Query, from: i32, forward: bool, range: (i32, i32)) -> Result<Option<(i32, i32)>, String> {
    let all = matches_in(text, q, range)?;
    let found = if forward {
        all.iter().find(|(s, e)| *s > from || (*s == from && e > s)).or(all.first())
    } else {
        all.iter().rev().find(|(s, e)| *e < from || (*e == from && e > s)).or(all.last())
    };
    Ok(found.copied())
}

///
/// Issue #48: forward it looks only from `from` on – a cursor inside a match
/// finds the rest of it, as GtkSourceView's search does (before, every match of
/// the document was listed first); the search bar uses it in big documents
/// too, where GtkSourceView's own search from a cursor near the end took
/// 2.7 s in 50 MB.
pub fn next_match(text: &str, q: &Query, from: i32, forward: bool, wrap: bool) -> Result<Option<(i32, i32)>, String> {
    if q.text.contains('\0') {
        return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht oder eingefügt werden.").into());
    }
    let m = searchcore::build_regex(q)?.matcher();
    let no = AtomicBool::new(false);
    let byte_of = |c: i32| text.char_indices().nth(c.max(0) as usize).map(|x| x.0).unwrap_or(text.len());
    let chars = |s: usize, e: usize| {
        let cs = text[..s].chars().count() as i32;
        (cs, cs + text[s..e].chars().count() as i32)
    };
    if forward {
        let b = byte_of(from);
        let (near, _, _) = searchcore::replacements_from(&m, text, "", false, b, 2, &no)?;
        let mut hit = near.into_iter().map(|(s, e, _)| (s, e)).find(|&(s, e)| s > b || (s == b && e > s));
        if hit.is_none() && wrap {
            let (first, _, _) = searchcore::replacements_from(&m, text, "", false, 0, 1, &no)?;
            hit = first.into_iter().next().map(|(s, e, _)| (s, e));
        }
        return Ok(hit.map(|(s, e)| chars(s, e)));
    }
    // back: every match up to `from` (searching back is the rare way)
    let b = byte_of(from);
    let (all, _, _) = searchcore::replacements_cancellable(&m, text, "", false, MAX, &no)?;
    let found = all
        .iter()
        .rev()
        .find(|(s, e, _)| *e < b || (*e == b && e > s) || (*s < b && s == e))
        .or(if wrap { all.last() } else { None });
    Ok(found.map(|(s, e, _)| chars(*s, *e)))
}

/// Issue #48: the place (1-based) of the match that covers exactly the
/// character offsets `sel` among all matches, 0 when `sel` is none – "x von N"
/// of the search bar in big documents, in a worker thread (GtkSourceView's
/// occurrence_position held the window 0.76 s in 50 MB).
pub fn match_position(text: &str, q: &Query, sel: (i32, i32)) -> Result<usize, String> {
    if q.text.contains('\0') {
        return Ok(0);
    }
    let m = searchcore::build_regex(q)?.matcher();
    let byte_of = |c: i32| text.char_indices().nth(c.max(0) as usize).map(|x| x.0).unwrap_or(text.len());
    let (bs, be) = (byte_of(sel.0), byte_of(sel.1));
    let (all, _, _) = searchcore::replacements_cancellable(&m, text, "", false, MAX, &AtomicBool::new(false))?;
    Ok(all.iter().position(|(s, e, _)| *s == bs && *e == be).map(|p| p + 1).unwrap_or(0))
}

/// Replaces every match of `q` in `d` (inside `range` if given) as one undo
/// step. Ok(number of replacements). Issue #34: without the search contexts and
/// the per-change work while it runs (`quiet`).
pub fn replace_all(d: &Document, q: &Query, replacement: &str, range: Option<(i32, i32)>, origin: Origin) -> Result<usize, String> {
    let changes = plan(&d.text(), q, replacement, d.eol.get(), range)?;
    if changes.is_empty() {
        return Ok(0);
    }
    let n = changes.len();
    // a change inside hidden lines shows them (round 20)
    crate::hidelines::reveal_changed(d, &changes);
    let changes = if n >= COALESCE_MIN {
        let (marks, prot) = barriers(d);
        coalesce(&d.text(), &changes, &marks, &prot)
    } else {
        changes
    };
    quiet(d, || {
        d.edit(origin, |buf| {
            for (s, e, new) in changes.iter().rev() {
                apply_one(buf, *s, *e, new);
            }
        })
    })
    .map_err(|b| b.de().to_string())?;
    mark_big(d, n);
    Ok(n)
}

fn apply_one(buf: &sourceview5::Buffer, s: i32, e: i32, new: &str) {
    let mut a = buf.iter_at_offset(s);
    if s != e {
        let mut b = buf.iter_at_offset(e);
        buf.delete(&mut a, &mut b);
    }
    if !new.is_empty() {
        buf.insert(&mut a, new);
    }
}

// ---------------------------------------------------------------- issue #34: bulk steps

// The search text that `quiet` took away (restored when the last one ends).
thread_local! {
    static QUIET: RefCell<Option<(sourceview5::SearchSettings, Option<glib::GString>, u32)>> = const { RefCell::new(None) };
}

/// Issue #34: a bulk step (a replacement, its undo and redo). GtkSourceView's
/// search contexts look again at every single change (24 s for 8 080
/// replacements in 50 MB, 1.2 s without): while it runs, the shared search
/// settings have no search text – every context rests – and the per-change
/// work of the document runs once at the end (`bulk`). Afterwards the search
/// text comes back: the contexts look once, in the background.
pub fn quiet<R>(d: &Document, f: impl FnOnce() -> R) -> R {
    quiet_begin(d);
    let r = f();
    quiet_end(d);
    r
}

pub fn quiet_begin(d: &Document) {
    let st = d.search.settings();
    QUIET.with(|q| {
        let mut q = q.borrow_mut();
        match q.as_mut() {
            Some((_, _, depth)) => *depth += 1,
            None => {
                let text = st.search_text();
                if text.is_some() {
                    st.set_search_text(None);
                }
                *q = Some((st, text, 1));
            }
        }
    });
    // issue #53: every quiet step that holds `bulk` counts – also a nested one
    // (an undo inside a running replacement or inside the undo of one); before,
    // only the first counted, and the first nested quiet_end ended `bulk`: the
    // per-change work ran again for every piece (an undo of 18 pieces took
    // 97 ms). A `bulk` of an edit at many cursors (no quiet step) stays theirs.
    let was = d.bulk.replace(true);
    if !was || d.bulk_owner.get() > 0 {
        d.bulk_owner.set(d.bulk_owner.get() + 1);
    }
}

pub fn quiet_end(d: &Document) {
    if d.bulk_owner.get() > 0 {
        d.bulk_owner.set(d.bulk_owner.get() - 1);
        if d.bulk_owner.get() == 0 {
            d.bulk.set(false);
            for cb in d.after_bulk.borrow().iter() {
                cb();
            }
        }
    }
    let back = QUIET.with(|q| {
        let mut q = q.borrow_mut();
        let last = matches!(q.as_ref(), Some((_, _, 1)));
        if let Some((_, _, depth)) = q.as_mut() {
            *depth -= 1;
        }
        if last {
            q.take()
        } else {
            None
        }
    });
    if let Some((st, Some(text), _)) = back {
        st.set_search_text(Some(&text));
    }
}

/// From this many changes on, neighbouring changes go in as blocks (issue #34).
pub const COALESCE_MIN: usize = 2_000;
/// A block covers at most this many characters of the old text.
const BLOCK_SPAN: i32 = 64 * 1024;
/// Only changes at most this many characters apart join a block (sparse
/// changes are cheaper one by one than as blocks that write the text between
/// them again: 8 080 changes in 50 MB 0.4 s one by one, 1.8 s as blocks).
const BLOCK_GAP: i32 = 1024;

/// Issue #34: `changes` (ascending, character offsets of `text`) as fewer,
/// bigger changes: neighbours at most `BLOCK_GAP` characters apart whose old
/// text together spans at most `BLOCK_SPAN` characters become one block with the unchanged text between
/// them – 783 726 single changes cost 34 s and an undo of more than 1.5 GB of
/// memory; as blocks they are about a thousand. A block never covers what a
/// single change would have left alone: a position of `barriers` (marks –
/// bookmarks, folds, hidden lines, the "In Auswahl" range) between two
/// changes, and text with a tag of `protected` (style markings, hidden text …)
/// between them, end the block. The result is the same text as the changes
/// one by one.
pub fn coalesce(text: &str, changes: &[(i32, i32, String)], barriers: &[i32], protected: &[(i32, i32)]) -> Vec<(i32, i32, String)> {
    let mut barriers = barriers.to_vec();
    barriers.sort_unstable();
    let mut prot = protected.to_vec();
    prot.sort_unstable();
    // the highest end of the tagged ranges that start before a position
    let mut max_end = Vec::with_capacity(prot.len());
    let mut m = i32::MIN;
    for (_, e) in &prot {
        m = m.max(*e);
        max_end.push(m);
    }
    let blocked = |be: i32, cs: i32| -> bool {
        // a mark in [be, cs]
        let i = barriers.partition_point(|p| *p < be);
        if barriers.get(i).is_some_and(|p| *p <= cs) {
            return true;
        }
        // tagged text in [be, cs)
        let k = prot.partition_point(|(s, _)| *s < cs);
        k > 0 && max_end[k - 1] > be
    };
    // character → byte, walking forward only
    let mut at = (0i32, 0usize);
    let mut byte = |c: i32| -> usize {
        if c < at.0 {
            at = (0, 0);
        }
        let rest = &text[at.1..];
        let mut it = rest.char_indices();
        let mut n = at.0;
        let mut b = at.1;
        while n < c {
            match it.next() {
                Some((_, ch)) => {
                    b += ch.len_utf8();
                    n += 1;
                }
                None => break,
            }
        }
        at = (n, b);
        b
    };
    let mut out: Vec<(i32, i32, String)> = Vec::new();
    let mut cur: Option<(i32, i32, String)> = None;
    for (s, e, new) in changes {
        match cur.as_mut() {
            Some((bs, be, txt)) if *s >= *be && *s - *be <= BLOCK_GAP && *e - *bs <= BLOCK_SPAN && !blocked(*be, *s) => {
                let (a, b) = (byte(*be), byte(*s));
                txt.push_str(&text[a..b]);
                txt.push_str(new);
                *be = *e;
            }
            _ => {
                if let Some(c) = cur.take() {
                    out.push(c);
                }
                cur = Some((*s, *e, new.clone()));
            }
        }
    }
    out.extend(cur);
    out
}

/// The marks and tagged ranges of `d` a block must not cover (see `coalesce`).
pub fn barriers(d: &Document) -> (Vec<i32>, Vec<(i32, i32)>) {
    let buf = &d.buffer;
    let mut marks = Vec::new();
    // GtkSourceView marks: bookmarks, the lines of a comparison
    let mut it = buf.start_iter();
    if !buf.source_marks_at_iter(&mut it, None).is_empty() {
        marks.push(0);
    }
    loop {
        // (not bound in sourceview5: the C function)
        use glib::translate::{ToGlibPtr, ToGlibPtrMut};
        // SAFETY: a valid buffer and an iterator of it; NULL is "every category"
        let moved = unsafe {
            sourceview5::ffi::gtk_source_buffer_forward_iter_to_source_mark(
                ToGlibPtr::<*mut sourceview5::ffi::GtkSourceBuffer>::to_glib_none(buf).0,
                it.to_glib_none_mut().0,
                std::ptr::null(),
            )
        };
        if moved == 0 {
            break;
        }
        marks.push(it.offset());
    }
    let pos = |m: &gtk::TextMark| (!m.is_deleted()).then(|| buf.iter_at_mark(m).offset());
    for f in d.folds.borrow().iter() {
        marks.extend([pos(&f.header), pos(&f.start), pos(&f.end)].into_iter().flatten());
    }
    for (s, e) in d.hidden_lines.borrow().iter() {
        marks.extend([pos(s), pos(e)].into_iter().flatten());
    }
    if let Some(ed) = crate::fileio::the_editor() {
        if let Some((_, s, e)) = ed.search_selection.borrow().as_ref().filter(|(id, _, _)| *id == d.id) {
            marks.extend([pos(s), pos(e)].into_iter().flatten());
        }
    }
    // Kladde++'s own tags that nothing makes again (style markings, folds, hidden
    // text, comparisons …); links, the smart highlighting and the tag match come back
    let mut prot = Vec::new();
    let mut tags = Vec::new();
    buf.tag_table().foreach(|t| {
        if let Some(n) = t.name() {
            // (issue #43: the light background of "In Auswahl" only shows the range –
            // the marks hold it, show_search_range paints it again afterwards; as a
            // barrier it kept every change of the range apart: no blocks at all)
            if n.starts_with("kladde-") && !matches!(n.as_str(), "kladde-smart" | "kladde-link" | "kladde-tag-match" | "kladde-search-range") {
                tags.push(t.clone());
            }
        }
    });
    for t in tags {
        let mut it = buf.start_iter();
        let mut on = it.has_tag(&t).then_some(0);
        while it.forward_to_tag_toggle(Some(&t)) {
            match on.take() {
                Some(s) => prot.push((s, it.offset())),
                None => on = Some(it.offset()),
            }
        }
        if let Some(s) = on {
            prot.push((s, buf.char_count()));
        }
    }
    (marks, prot)
}

/// Below this many changes a step is no bulk step (its undo needs no care).
const BIG_STEP: usize = 200;

/// Notes that the step just done (and its undo/redo) is a bulk step.
pub fn mark_big(d: &Document, changes: usize) {
    if changes >= BIG_STEP {
        d.big_steps.borrow_mut().insert(d.edits.get());
    }
}

/// From this many characters on every undo and redo runs quietly (`attach_undo`).
const QUIET_UNDO_CHARS: i32 = 200_000;

/// Issue #43: undo and redo of a bulk step run quietly – whichever way they
/// come (Kladde++'s command, GtkTextView's own Ctrl+Z, MCP `run_command
/// undo`, a macro): at the buffer's "undo"/"redo" signals themselves. Before,
/// only Kladde++'s command did, and only when the step was known; GTK's
/// history then went through GtkSourceView's search contexts change by change
/// (the undo of a replacement in 10 MB took minutes and more than 1 GB).
/// Quiet when the step is a known bulk step or the document is big.
pub fn attach_undo(d: &Rc<Document>) {
    // issues #47, #53: the marked steps are seen while GTK undoes or redoes
    // them – their marker text comes into the buffer for a moment
    let m = Rc::new(Marks::default());
    let m2 = m.clone();
    d.buffer.connect_insert_text(move |_, _, text| {
        if m2.stepping.get() {
            match text {
                BULK_START => m2.start.set(true),
                BULK_END => m2.end.set(true),
                _ => m2.real.set(true),
            }
        }
    });
    let m2 = m.clone();
    d.buffer.connect_delete_range(move |b, s, e| {
        // (a step with any other change is a real one: never passed over)
        if m2.stepping.get() && !m2.real.get() {
            let n = e.offset() - s.offset();
            let marker = [BULK_START, BULK_END].iter().any(|k| k.chars().count() as i32 == n) && {
                let t = b.text(s, e, true);
                t == BULK_START || t == BULK_END
            };
            if !marker {
                m2.real.set(true);
            }
        }
    });
    // issue #53: after a redo GTK's history puts the end mark of the step BEFORE
    // it (gtktexthistory.c: the barrier moves first) – the next user action then
    // went into the redone step (typing over a selection, then undo, redo and a
    // typed character: one undo took both back). The user action that begins
    // now is ended at once and begun again: that puts the end mark in its place
    // (the redo steps go with any user action anyway – GTK clears them at its end).
    let m2 = m.clone();
    d.buffer.connect_begin_user_action(move |b| {
        if m2.splitting.get() || !m2.after_redo.replace(false) {
            return;
        }
        m2.splitting.set(true);
        b.end_user_action();
        b.begin_user_action();
        m2.splitting.set(false);
    });
    for sig in ["undo", "redo"] {
        let held = Rc::new(Cell::new(false));
        let (w, h, m2) = (Rc::downgrade(d), held.clone(), m.clone());
        d.buffer.connect_local(sig, false, move |_| {
            if let Some(d) = w.upgrade() {
                let big = d.big_steps.borrow().contains(&d.edits.get()) || d.buffer.char_count() >= QUIET_UNDO_CHARS;
                if big {
                    quiet_begin(&d);
                }
                h.set(big);
            }
            m2.stepping.set(true);
            if !m2.chaining.get() {
                m2.reset();
            }
            None
        });
        let (w, m2) = (Rc::downgrade(d), m.clone());
        d.buffer.connect_local(sig, true, move |_| {
            m2.stepping.set(false);
            let Some(d) = w.upgrade() else { return None };
            if held.replace(false) {
                quiet_end(&d);
                // the step back (or forward again) is a bulk step too
                d.big_steps.borrow_mut().insert(d.edits.get());
            }
            if m2.chaining.get() {
                return None;
            }
            let undo = sig == "undo";
            let buf = &d.buffer;
            if (undo && m2.end.get() && !m2.start.get()) || (!undo && m2.start.get() && !m2.end.get()) {
                // issues #53, #61: a replacement (or a conversion of the line
                // endings) in several steps of GTK's history (so that a cancel can
                // take them back one by one) is ONE step for the person: from its
                // end mark back to its start mark, or forward to its end mark
                let busy = Busy::begin(&d);
                quiet_begin(&d);
                m2.chaining.set(true);
                loop {
                    if !(if undo { buf.can_undo() } else { buf.can_redo() }) {
                        break;
                    }
                    let mark = if undo { &m2.start } else { &m2.end };
                    mark.set(false);
                    if undo {
                        buf.undo();
                    } else {
                        buf.redo();
                    }
                    if mark.get() {
                        break;
                    }
                    if let Some(b) = busy.as_ref() {
                        b.let_window_draw();
                    }
                }
                m2.chaining.set(false);
                quiet_end(&d);
                drop(busy);
            }
            m2.after_redo.set(!undo);
            // issue #55: the line ending follows the text – once per Ctrl+Z /
            // Ctrl+Y (not for the steps a cancel takes back: the text goes back
            // to where it was)
            if !d.replacing.get() {
                if d.buffer.char_count() < BIG_TEXT {
                    crate::editorconfig_ui::after_undo(&d, None);
                    // issue #60: changed exactly when the text is not the saved one
                    crate::savepoint::after_undo(&d, None);
                } else {
                    // a big document is copied once for both, for worker threads –
                    // in the next turn of the main loop (issue #61: together with
                    // the end of a long undo it held the window 111 ms at 50 MB);
                    // meanwhile both count as open: a line break typed or a
                    // question before closing decides at once
                    crate::editorconfig_ui::mark_pending(&d);
                    crate::savepoint::mark_pending(&d);
                    // (normal priority: GtkTextView lays out the shown 50 MB in
                    // the background above idle priority – an idle waited seconds)
                    let w = Rc::downgrade(&d);
                    glib::timeout_add_local_once(Duration::ZERO, move || {
                        if let Some(d) = w.upgrade() {
                            let snap = Some(std::sync::Arc::new(d.text()));
                            crate::editorconfig_ui::after_undo(&d, snap.clone());
                            crate::savepoint::after_undo(&d, snap);
                        }
                    });
                }
            }
            None
        });
    }
}

/// Issue #61: while the undo (redo) of a big bulk step goes through its steps
/// the window draws between them – the steps of 50 MB took a second in a row
/// (a line-ending conversion of 3 MB, one step per line break, 64 s). The
/// document is held meanwhile (it counts as a running job: closing waits) and
/// its views rest. Not while a macro plays or MCP waits for the answer (they
/// need the result at once, and nothing else may run in between).
struct Busy {
    d: Rc<Document>,
    shown: Vec<gtk::Widget>,
}

impl Busy {
    fn begin(d: &Rc<Document>) -> Option<Busy> {
        let playing = crate::fileio::the_editor().is_some_and(|ed| ed.recorder.try_borrow().is_ok_and(|r| r.is_playing()));
        if d.buffer.char_count() < BIG_TEXT || playing || crate::textops::sync_only() || d.replacing.get() {
            return None;
        }
        JOBS.with(|j| j.borrow_mut().push((d.id, Rc::new(Cell::new(false)))));
        d.replacing.set(true);
        d.sync_editable();
        // issue #64: undo, save, reload, line commands … greyed while it runs, as
        // during "Alle ersetzen" (Drop enables them again)
        if let Some(ed) = crate::fileio::the_editor() {
            ed.update_action_states();
        }
        let shown: Vec<gtk::Widget> = std::iter::once(d.root.clone().upcast::<gtk::Widget>()).chain(d.clone_root()).filter(|w| w.is_visible()).collect();
        for w in &shown {
            w.set_visible(false);
        }
        Some(Busy { d: d.clone(), shown })
    }

    /// One turn of the main loop – at most 30 ms of its work.
    fn let_window_draw(&self) {
        let ctx = glib::MainContext::default();
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(30) && ctx.iteration(false) {}
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        for w in &self.shown {
            w.set_visible(true);
        }
        JOBS.with(|j| j.borrow_mut().retain(|(id, _)| *id != self.d.id));
        self.d.replacing.set(false);
        self.d.sync_editable();
        if let Some(ed) = crate::fileio::the_editor() {
            ed.update_action_states();
        }
    }
}

/// What `attach_undo` saw in the step GTK undoes or redoes.
#[derive(Default)]
struct Marks {
    stepping: Cell<bool>,
    start: Cell<bool>,
    end: Cell<bool>,
    real: Cell<bool>,
    /// (one Ctrl+Z / Ctrl+Y going through the steps of a replacement)
    chaining: Cell<bool>,
    /// the last step was a redo (issue #53)
    after_redo: Cell<bool>,
    splitting: Cell<bool>,
}

impl Marks {
    fn reset(&self) {
        for c in [&self.start, &self.end, &self.real] {
            c.set(false);
        }
    }
}

/// Issue #53: the marks of the first and the last of the steps a replacement
/// is recorded in (inserted and deleted again inside them – never in the document).
const BULK_START: &str = "\u{F8FF}\u{F8FE}kladde-replace-start\u{F8FE}\u{F8FF}";
const BULK_END: &str = "\u{F8FF}\u{F8FE}kladde-replace-end\u{F8FE}\u{F8FF}";

/// A marker inserted and deleted again at `at` (inside the open user action).
fn put_mark(buf: &sourceview5::Buffer, at: i32, mark: &str) {
    let mut it = buf.iter_at_offset(at);
    buf.insert(&mut it, mark);
    let mut s = buf.iter_at_offset(at);
    let mut e = buf.iter_at_offset(at + mark.chars().count() as i32);
    buf.delete(&mut s, &mut e);
}

/// Issues #47, #56: drops the redo steps of a cancelled replacement – an EMPTY
/// user action: GTK's history clears its redo steps at the end of every user
/// action and removes an empty one again (gtk_text_history_end_user_action),
/// so nothing is left behind. Before (#47) a marked step of its own did it:
/// undo and redo passed over it, but a redo of the step before it left it on
/// the redo side (redo stayed possible and changed nothing), and at the bottom
/// of the history one Ctrl+Z did nothing.
fn drop_redo(d: &Document, at: i32) {
    let buf = &d.buffer;
    buf.begin_user_action();
    buf.end_user_action();
    buf.place_cursor(&buf.iter_at_offset(at.min(buf.char_count())));
}

/// Documents with more characters plan in the background and replace with
/// progress (the window keeps answering).
pub const BIG_TEXT: i32 = 2_000_000;
/// Time per piece of work on the main loop while a replacement runs. Issue
/// #53: each piece is one step of GTK's history – a cancel takes them back one
/// per turn of the main loop (one undo of all of it held the window up to
/// 1.24 s at 50 MB); GTK's undo of a step takes about two and a half times the
/// work that made it (measured).
const SLICE: Duration = Duration::from_millis(20);

thread_local! {
    /// documents (id) with a running replacement and their cancel flag
    static JOBS: RefCell<Vec<(u32, Rc<Cell<bool>>)>> = const { RefCell::new(Vec::new()) };
}

/// Whether "Alle ersetzen" runs in `d` right now.
pub fn running(d: &Document) -> bool {
    JOBS.with(|j| j.borrow().iter().any(|(id, _)| *id == d.id))
}

/// Cancels the running replacement of `d` (the text stays as it was).
pub fn cancel(d: &Document) {
    JOBS.with(|j| {
        for (id, c) in j.borrow().iter() {
            if *id == d.id {
                c.set(true);
            }
        }
    });
}

/// Whether "Alle ersetzen" runs in any document.
pub fn any_running() -> bool {
    JOBS.with(|j| !j.borrow().is_empty())
}

/// Cancels every running replacement (issue #44: before the program ends or
/// restarts – the text stays as it was).
pub fn cancel_all() {
    JOBS.with(|j| {
        for (_, c) in j.borrow().iter() {
            c.set(true);
        }
    });
}

/// The message of a cancelled replacement.
pub fn cancelled_text() -> &'static str {
    crate::i18n::t("Abgebrochen – nichts wurde geändert.")
}

/// Issue #34: "Alle ersetzen" of the search bar. A small document is done at
/// once (also during macro playback, `wait`). A big one is planned in a worker
/// thread and changed piece by piece on the main loop – one undo step, the
/// document held meanwhile, `progress(done, total)` after every piece; a
/// cancel puts the text back. `done` gets the number of replacements, or
/// `cancelled_text()` as the error after a cancel.
pub fn replace_all_bg(
    d: &Rc<Document>,
    q: Query,
    replacement: String,
    range: Option<(i32, i32)>,
    wait: bool,
    progress: impl Fn(usize, usize) + 'static,
    done: impl FnOnce(Result<usize, String>) + 'static,
) {
    if let Some(b) = d.edit_block() {
        return done(Err(b.de().to_string()));
    }
    if wait || d.buffer.char_count() < BIG_TEXT {
        return done(replace_all(d, &q, &replacement, range, Origin::Command));
    }
    let text = d.text();
    let eol = d.eol.get();
    let (marks, prot) = barriers(d);
    run_job(
        d,
        move || {
            plan(&text, &q, &replacement, eol, range).map(|c| {
                let n = c.len();
                let blocks = if n >= COALESCE_MIN { coalesce(&text, &c, &marks, &prot) } else { c.clone() };
                (c, blocks, n)
            })
        },
        progress,
        done,
    );
}

/// Issue #61: the changes of "Zeilenende umwandeln" to `eol` – the smallest one
/// per line break (LF→CRLF: only a "\r" in front; CRLF→LF: only the "\r" out;
/// round 23: a delete and insert of the whole break confused GTK's undo for
/// "\r\n"), as character offsets, ascending. U+2029 (a line break for GTK) too.
pub fn eol_changes(text: &str, eol: Eol) -> Vec<(i32, i32, String)> {
    let nl = eol.as_str();
    let mut out = Vec::new();
    let mut it = text.chars().peekable();
    let mut at = 0i32;
    while let Some(c) = it.next() {
        let (len, kind) = match c {
            '\r' if it.peek() == Some(&'\n') => {
                it.next();
                (2, Some(Eol::CrLf))
            }
            '\r' => (1, Some(Eol::Cr)),
            '\n' => (1, Some(Eol::Lf)),
            '\u{2029}' => (1, None),
            _ => {
                at += 1;
                continue;
            }
        };
        if kind != Some(eol) {
            out.push(match (kind, eol) {
                (Some(Eol::Lf), Eol::CrLf) => (at, at, "\r".to_string()),
                (Some(Eol::Cr), Eol::CrLf) => (at + 1, at + 1, "\n".to_string()),
                (Some(Eol::CrLf), Eol::Lf) => (at, at + 1, String::new()),
                (Some(Eol::CrLf), Eol::Cr) => (at + 1, at + 2, String::new()),
                _ => (at, at + len, nl.to_string()),
            });
        }
        at += len;
    }
    out
}

/// Issue #61: "Zeilenende umwandeln" of a big document in the background, as
/// "Alle ersetzen" (#34, #53): planned in a worker thread, the line breaks
/// joined into blocks, put in piece by piece in small steps of GTK's history
/// with start and end marks – one Ctrl+Z / Ctrl+Y for the person, and their
/// undo and redo let the window draw between the steps (attach_undo). Before,
/// every line break was a change of its own: undoing the conversion of 3 MB
/// (47 024 changes) held the window 64 s. `done(Ok(n))`: n line breaks changed.
pub fn convert_eol_bg(d: &Rc<Document>, eol: Eol, progress: impl Fn(usize, usize) + 'static, done: impl FnOnce(Result<usize, String>) + 'static) {
    if let Some(b) = d.edit_block() {
        return done(Err(b.de().to_string()));
    }
    let text = d.text();
    let (marks, prot) = barriers(d);
    run_job(
        d,
        move || {
            let c = eol_changes(&text, eol);
            let n = c.len();
            let blocks = if n >= COALESCE_MIN { coalesce(&text, &c, &marks, &prot) } else { c.clone() };
            Ok((c, blocks, n))
        },
        progress,
        done,
    );
}

/// Issues #34, #53, #61: a change of a big document in the background – `plan`
/// in a worker thread gives the single changes (for hidden lines), the blocks
/// to put in and their number; the blocks go in piece by piece on the main loop
/// (the document held meanwhile, `progress(done, total)` after each piece); a
/// cancel takes the pieces done back.
fn run_job(
    d: &Rc<Document>,
    plan: impl FnOnce() -> Result<(Vec<(i32, i32, String)>, Vec<(i32, i32, String)>, usize), String> + Send + 'static,
    progress: impl Fn(usize, usize) + 'static,
    done: impl FnOnce(Result<usize, String>) + 'static,
) {
    let stop = Rc::new(Cell::new(false));
    JOBS.with(|j| j.borrow_mut().push((d.id, stop.clone())));
    d.replacing.set(true);
    d.sync_editable();
    // reload, undo, save … greyed from the start (issue #62)
    if let Some(ed) = crate::fileio::the_editor() {
        ed.update_action_states();
    }
    let finish = {
        let d = d.clone();
        move || {
            JOBS.with(|j| j.borrow_mut().retain(|(id, _)| *id != d.id));
            d.replacing.set(false);
            d.sync_editable();
            // (undo, redo, save … were greyed while it ran)
            if let Some(ed) = crate::fileio::the_editor() {
                ed.update_action_states();
            }
        }
    };
    let d = d.clone();
    glib::spawn_future_local(async move {
        // (the changes for hidden lines, the blocks to apply, the number of changes)
        let planned = gio::spawn_blocking(plan).await;
        let (single, changes, total) = match planned {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                finish();
                return done(Err(e));
            }
            Err(_) => {
                finish();
                return done(Err(crate::i18n::t("Interner Fehler beim Ersetzen").into()));
            }
        };
        if stop.get() || changes.is_empty() {
            finish();
            return done(if stop.get() { Err(cancelled_text().into()) } else { Ok(0) });
        }
        crate::hidelines::reveal_changed(&d, &single);
        drop(single);
        let pieces = changes.len();
        quiet_begin(&d);
        for v in d.views() {
            crate::multicursor::clear(&v);
        }
        // the views rest while it runs: a shown view lays out every changed line
        // again after each piece (15 s instead of 1 s for 8 080 changes)
        let shown: Vec<gtk::Widget> = std::iter::once(d.root.clone().upcast::<gtk::Widget>()).chain(d.clone_root()).filter(|w| w.is_visible()).collect();
        for w in &shown {
            w.set_visible(false);
        }
        let was_modified = d.buffer.is_modified();
        // (issue #47: where the cursor goes back to after a cancel)
        let cursor = d.cursor_iter().offset();
        let mut left = pieces;
        // issue #53: the steps of GTK's history it is recorded in (the first
        // with BULK_START, the last – when it is done – with BULK_END), the open
        // one and its work so far; after a cancel: the steps still to take back
        let mut groups = 0usize;
        let mut open = false;
        let mut back: Option<usize> = None;
        let mut ended = false;
        let done = RefCell::new(Some(done));
        let finish = RefCell::new(Some(finish));
        let d2 = d.clone();
        // right after drawing (GDK's redraw is 120), before GtkTextView lays out
        // the lines in the background (125): that takes a while in 50 MB and would
        // keep an idle-priority job waiting for many seconds
        glib::idle_add_local_full(glib::Priority::from(121), move || {
            let t = Instant::now();
            let buf = &d2.buffer;
            let prev = d2.edit_origin.replace(Some(Origin::Command));
            // issue #53: a cancel takes the steps back one per turn
            if ended {
                d2.edit_origin.set(prev);
            } else if let Some(n) = back {
                if n > 0 {
                    buf.undo();
                    back = Some(n - 1);
                    d2.edit_origin.set(prev);
                    return glib::ControlFlow::Continue;
                }
                // all back: the redo steps go too (#47)
                drop_redo(&d2, cursor);
                d2.edit_origin.set(prev);
                // (the text is the one of the start again – so is its state;
                // not a new save point, #60)
                crate::savepoint::set_quietly(&d2, was_modified);
            } else {
                if !stop.get() && left > 0 && !open {
                    buf.begin_user_action();
                    open = true;
                    if groups == 0 {
                        put_mark(buf, cursor, BULK_START);
                    }
                    groups += 1;
                    // (GTK keeps 200 entries, its end marks counted: a long
                    // replacement must not push its first step out)
                    let lv = buf.max_undo_levels();
                    if lv != 0 && (2 * groups as u32 + 100) > lv {
                        buf.set_max_undo_levels(lv + 100);
                    }
                }
                while left > 0 && t.elapsed() < SLICE && !stop.get() {
                    left -= 1;
                    let (s, e, new) = &changes[left];
                    apply_one(buf, *s, *e, new);
                }
                if left == 0 && !stop.get() && open {
                    put_mark(buf, cursor.min(buf.char_count()), BULK_END);
                }
                if open {
                    buf.end_user_action();
                    open = false;
                }
                d2.edit_origin.set(prev);
                if left > 0 && !stop.get() {
                    progress(pieces - left, pieces);
                    return glib::ControlFlow::Continue;
                }
                if stop.get() && groups > 0 {
                    // issues #45, #47, #53: the pieces done go back with GTK's
                    // own undo, one step per turn (quiet, the views still rest)
                    back = Some(groups);
                    return glib::ControlFlow::Continue;
                }
            }
            let cancelled = stop.get();
            if !ended {
                // (the end in two turns: the views and the search contexts come
                // back first, the messages and the search bar's range next turn –
                // together they held the window about 200 ms at 50 MB)
                for w in &shown {
                    w.set_visible(true);
                }
                quiet_end(&d2);
                if !cancelled {
                    mark_big(&d2, total);
                }
                ended = true;
                return glib::ControlFlow::Continue;
            }
            if let Some(f) = finish.borrow_mut().take() {
                f();
            }
            if let Some(f) = done.borrow_mut().take() {
                f(if cancelled { Err(cancelled_text().into()) } else { Ok(total) });
            }
            glib::ControlFlow::Break
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, eol: Eol, q: &str, mode: Mode, rep: &str) -> String {
        let q = Query { text: q.into(), mode, case_sensitive: true, whole_word: false, dot_all: false };
        let mut t = text.to_string();
        let changes = plan(text, &q, rep, eol, None).unwrap();
        // apply from the end (character offsets)
        for (s, e, new) in changes.iter().rev() {
            let bs = t.char_indices().nth(*s as usize).map(|x| x.0).unwrap_or(t.len());
            let be = t.char_indices().nth(*e as usize).map(|x| x.0).unwrap_or(t.len());
            t.replace_range(bs..be, new);
        }
        t
    }

    // issue #61: the changes of "Zeilenende umwandeln" – applied one by one
    // and joined into blocks they give the same text
    #[test]
    fn eol_changes_convert_every_kind() {
        fn apply(text: &str, changes: &[(i32, i32, String)]) -> String {
            let mut t: Vec<char> = text.chars().collect();
            for (s, e, new) in changes.iter().rev() {
                t.splice(*s as usize..*e as usize, new.chars());
            }
            t.into_iter().collect()
        }
        let text = "a\nb\r\nc\rd\u{2029}ä\n\r\n\r\re";
        for (eol, want) in [
            (Eol::CrLf, "a\r\nb\r\nc\r\nd\r\nä\r\n\r\n\r\n\r\ne"),
            (Eol::Lf, "a\nb\nc\nd\nä\n\n\n\ne"),
            (Eol::Cr, "a\rb\rc\rd\rä\r\r\r\re"),
        ] {
            let c = eol_changes(text, eol);
            assert_eq!(apply(text, &c), want, "{eol:?}");
            assert_eq!(apply(text, &coalesce(text, &c, &[], &[])), want, "{eol:?} in blocks");
        }
        // many lines: blocks, the same result
        let big: String = (0..5000).map(|i| format!("Zeile {i} äöü\n")).collect();
        let c = eol_changes(&big, Eol::CrLf);
        let blocks = coalesce(&big, &c, &[], &[]);
        assert!(blocks.len() < c.len() / 10);
        assert_eq!(apply(&big, &blocks), big.replace('\n', "\r\n"));
        assert!(eol_changes(&big.replace('\n', "\r\n"), Eol::CrLf).is_empty());
    }

    // issue #48: next_match looks only from `from` on – the same matches as
    // the old way (every match listed first, then chosen)
    #[test]
    fn next_match_like_the_full_list() {
        fn old(text: &str, q: &Query, from: i32, forward: bool, wrap: bool) -> Option<(i32, i32)> {
            let all = plan(text, q, "", Eol::Lf, None).unwrap();
            let found = if forward {
                all.iter().find(|(s, e, _)| *s > from || (*s == from && e > s)).or(if wrap { all.first() } else { None })
            } else {
                all.iter().rev().find(|(s, e, _)| *e < from || (*e == from && e > s) || (*s < from && s == e)).or(if wrap { all.last() } else { None })
            };
            found.map(|(s, e, _)| (*s, *e))
        }
        let texts = ["Zeile 1 äöü foo\nZeile 22 bar\n\nfoo Zeile 333 ß\n", "aaa\r\nbab\r\n", "x", "", "ÄÖÜ foo foo\nfoo"];
        let pats: &[(&str, Mode)] = &[("Zeile (\\d+)", Mode::Regex), ("foo", Mode::Normal), ("^", Mode::Regex), ("$", Mode::Regex), ("a*", Mode::Regex), ("b", Mode::Normal), ("ß|ü", Mode::Regex)];
        let mut n = 0;
        for t in texts {
            let len = t.chars().count() as i32;
            for (p, mode) in pats {
                let q = Query { text: (*p).into(), mode: *mode, case_sensitive: true, whole_word: false, dot_all: false };
                let all = plan(t, &q, "", Eol::Lf, None).unwrap();
                for from in 0..=len {
                    // (a cursor inside a match: forward the search starts there,
                    // like GtkSourceView's – it finds the rest of that match)
                    let inside = all.iter().any(|(s, e, _)| *s < from && from < *e);
                    for forward in [true, false] {
                        if inside && forward {
                            continue;
                        }
                        for wrap in [true, false] {
                            assert_eq!(next_match(t, &q, from, forward, wrap).unwrap(), old(t, &q, from, forward, wrap), "{t:?} {p:?} from {from} forward {forward} wrap {wrap}");
                            n += 1;
                        }
                    }
                }
            }
        }
        assert!(n > 500);
    }

    // issue #48: the place of a match among all ("x von N")
    #[test]
    fn match_position_counts_from_one() {
        let q = Query { text: "Zeile (\\d+)".into(), mode: Mode::Regex, case_sensitive: true, whole_word: false, dot_all: false };
        let t = "Zeile 1\nä Zeile 22\nZeile 3\n";
        assert_eq!(match_position(t, &q, (0, 7)).unwrap(), 1);
        assert_eq!(match_position(t, &q, (10, 18)).unwrap(), 2);
        assert_eq!(match_position(t, &q, (19, 26)).unwrap(), 3);
        assert_eq!(match_position(t, &q, (1, 7)).unwrap(), 0);
    }

    // 0h: literal/regex × LF/CRLF × line break in search/replacement
    #[test]
    fn mcp_matrix() {
        use Mode::{Normal as N, Regex as R};
        let cases: &[(&str, &str, Eol, &str, Mode, &str, &str)] = &[
            ("lf_rx_b_nl", "a\nb\n", Eol::Lf, "b", R, r"x\ny", "a\nx\ny\n"),
            ("crlf_rx_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", R, r"x\ny", "a\r\nx\r\ny\r\n"),
            ("crlf_rx_nl_nl", "a\r\nb\r\n", Eol::CrLf, r"\n", R, r"\n", "a\r\nb\r\n"),
            ("crlf_rx_crnl_nl", "a\r\nb\r\n", Eol::CrLf, r"\r\n", R, r"\n", "a\r\nb\r\n"),
            ("crlf_rx_crnl_crnl", "a\r\nb\r\n", Eol::CrLf, r"\r\n", R, r"\r\n", "a\r\nb\r\n"),
            ("crlf_lit_crlf_nl", "a\r\nb\r\n", Eol::CrLf, "\r\n", N, "\n", "a\r\nb\r\n"),
            ("crlf_lit_nl_x", "a\r\nb\r\n", Eol::CrLf, "\n", N, "X", "aXbX"),
            ("crlf_lit_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", N, "x\ny", "a\r\nx\r\ny\r\n"),
            ("lf_lit_nl_x", "a\nb\n", Eol::Lf, "\n", N, "X", "aXbX"),
            ("lf_rx_nl_x", "a\nb\n", Eol::Lf, r"\n", R, "X", "aXbX"),
            ("crlf_rx_nl_x", "a\r\nb\r\n", Eol::CrLf, r"\n", R, "X", "aXbX"),
            ("crlf_rx_dollar_nl", "a\r\nb\r\n", Eol::CrLf, "b$", R, r"b\n", "a\r\nb\r\n\r\n"),
            ("crlf_rx_dollar", "ab\r\ncd\r\n", Eol::CrLf, ".$", R, "X", "aX\r\ncX\r\n"),
            ("crlf_rx_emptyline", "a\r\n\r\nb\r\n", Eol::CrLf, r"^\r?\n", R, "", "a\r\nb\r\n"),
            ("cr_rx_b_nl", "a\rb\rc", Eol::Cr, "b", R, r"x\ny", "a\rx\ry\rc"),
            ("cr_rx_dollar", "a\rb\rc", Eol::Cr, "$", R, "!", "a!\rb!\rc!"),
            ("lf_rx_dollar_ref", "k=v\n", Eol::Lf, r"(\w)=(\w)", R, "$2=$1", "v=k\n"),
            ("crlf_rx_backslash_ref", "k=v\r\n", Eol::CrLf, r"(\w)=(\w)", R, r"\2\n\1", "v\r\nk\r\n"),
            ("crlf_rx_literal_backslash_n", "a\r\n", Eol::CrLf, "a", R, r"\\n", "\\n\r\n"),
        ];
        let mut bad = Vec::new();
        for (name, text, eol, q, mode, rep, want) in cases {
            let got = run(text, *eol, q, *mode, rep);
            if got != *want {
                bad.push(format!("{name}: {got:?}, want {want:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn range_and_limits() {
        let q = Query { text: "a".into(), mode: Mode::Normal, case_sensitive: true, ..Default::default() };
        // only inside characters 2..5
        let c = plan("aaaaaaa", &q, "b", Eol::Lf, Some((2, 5))).unwrap();
        assert_eq!(c.iter().map(|x| x.0).collect::<Vec<_>>(), vec![2, 3, 4]);
        // multi-byte characters: character offsets
        let c = plan("äöa", &q, "b", Eol::Lf, None).unwrap();
        assert_eq!(c[0].0, 2);
        assert!(plan("x", &Query { text: "a\0".into(), ..q.clone() }, "", Eol::Lf, None).is_err());
    }
}
