// SPDX-License-Identifier: GPL-3.0-or-later
//! Marking (Ctrl+M, five styles like Notepad++'s "Mark Style 1–5") and smart
//! highlighting (all occurrences of a double-clicked word). Both are text tags,
//! so they also show in the overview map; bookmarked lines get a line tag too.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::document::Document;

/// Notepad++ default "Mark Style 1–5" colours (stylers.model.xml), translucent.
const MARK_COLORS: [(f32, f32, f32); 5] = [
    (0.0, 1.0, 1.0),    // 00FFFF
    (1.0, 0.5, 0.0),    // FF8000
    (1.0, 1.0, 0.0),    // FFFF00
    (0.5, 0.0, 1.0),    // 8000FF
    (0.0, 0.5, 0.0),    // 008000
];
const SMART: &str = "kladde-smart";
pub const EOL_TAG_LF: &str = "kladde-eol-lf";
pub const EOL_TAG_CRLF: &str = "kladde-eol-crlf";
pub const EOL_TAG_CR: &str = "kladde-eol-cr";
/// "Suchen → Markieren …" (Notepad++'s red "Find Mark Style")
pub const FIND_MARK: &str = "kladde-mark-find";
const BOOKMARK_LINE: &str = "kladde-bookmark-line";
/// More matches than this are not highlighted (keeps typing fast in huge files).
const MAX_HIGHLIGHTS: usize = 10_000;

fn mark_tag_name(style: usize) -> String {
    format!("kladde-mark-{style}")
}

/// Creates the tags of a new buffer.
pub fn create_tags(buf: &sourceview5::Buffer) {
    let table = buf.tag_table();
    for (i, (r, g, b)) in MARK_COLORS.iter().enumerate() {
        let tag = gtk::TextTag::builder().name(mark_tag_name(i + 1)).background_rgba(&gdk::RGBA::new(*r, *g, *b, 0.45)).build();
        table.add(&tag);
    }
    // line breaks that keep their own ending (mixed files, single CR): invisible tags
    for name in [EOL_TAG_LF, EOL_TAG_CRLF, EOL_TAG_CR] {
        table.add(&gtk::TextTag::builder().name(name).build());
    }
    table.add(&gtk::TextTag::builder().name(FIND_MARK).background_rgba(&gdk::RGBA::new(1.0, 0.0, 0.0, 0.35)).build());
    table.add(&gtk::TextTag::builder().name(SMART).background_rgba(&gdk::RGBA::new(0.0, 1.0, 0.0, 0.35)).build());
    table.add(
        &gtk::TextTag::builder()
            .name(BOOKMARK_LINE)
            .paragraph_background_rgba(&gdk::RGBA::new(0.21, 0.52, 0.89, 0.16))
            .build(),
    );
}

fn tag(buf: &sourceview5::Buffer, name: &str) -> Option<gtk::TextTag> {
    buf.tag_table().lookup(name)
}

/// The selection, or the word at the cursor.
fn token(d: &Document) -> Option<String> {
    let buf = &d.buffer;
    let (s, e) = match buf.selection_bounds() {
        Some(r) => r,
        None => {
            let mut s = d.cursor_iter();
            let mut e = s;
            if !s.starts_word() {
                s.backward_word_start();
            }
            if !e.ends_word() {
                e.forward_word_end();
            }
            (s, e)
        }
    };
    let t = buf.text(&s, &e, true).to_string();
    (!t.is_empty()).then_some(t)
}

thread_local! {
    /// Paket F: smart highlighting (on, match case, whole words only)
    static SMART_CFG: std::cell::Cell<(bool, bool, bool)> = const { std::cell::Cell::new((true, true, true)) };
    /// Paket F: "In Auswahl" – marking only inside this range (document id, start, end marks)
    static MARK_RANGE: std::cell::RefCell<Option<(u32, gtk::TextMark, gtk::TextMark)>> = const { std::cell::RefCell::new(None) };
}

/// Paket F: the options of smart highlighting (from the settings).
pub fn set_smart(on: bool, case: bool, word: bool) {
    SMART_CFG.with(|c| c.set((on, case, word)));
}

/// Paket F: "In Auswahl" for marking (None: the whole document).
pub fn set_mark_range(r: Option<(u32, gtk::TextMark, gtk::TextMark)>) {
    MARK_RANGE.with(|m| *m.borrow_mut() = r);
}

fn mark_range(d: &Document) -> Option<(gtk::TextIter, gtk::TextIter)> {
    MARK_RANGE.with(|m| {
        m.borrow().as_ref().filter(|(id, s, e)| *id == d.id && !s.is_deleted() && !e.is_deleted()).map(|(_, s, e)| (d.buffer.iter_at_mark(s), d.buffer.iter_at_mark(e)))
    })
}

/// The selection or the word at the cursor (for "Im Internet suchen").
pub fn word_at_cursor(d: &Document) -> Option<String> {
    token(d)
}

/// Smart highlighting looks only at the visible part of bigger documents.
const SMART_WHOLE_DOC_CHARS: i32 = 1_000_000;

/// Tags every occurrence of `text` between `from` and `to` (case sensitive;
/// `whole_word` like smart highlighting).
fn tag_range(d: &Document, tag: &gtk::TextTag, text: &str, whole_word: bool, from: gtk::TextIter, to: Option<&gtk::TextIter>) -> usize {
    tag_range_case(d, tag, text, whole_word, true, from, to)
}

/// Paket F: a word boundary with the extra word characters.
fn at_word_edges(s: &gtk::TextIter, e: &gtk::TextIter) -> bool {
    let x = crate::wordchars::extra();
    if x.is_empty() {
        return s.starts_word() && e.ends_word();
    }
    let mut b = *s;
    let before = if b.backward_char() { Some(b.char()) } else { None };
    let after = (!e.is_end()).then(|| e.char());
    !before.is_some_and(|c| crate::wordchars::is_word_with(c, &x)) && !after.is_some_and(|c| crate::wordchars::is_word_with(c, &x))
}

fn tag_range_case(d: &Document, tag: &gtk::TextTag, text: &str, whole_word: bool, case: bool, from: gtk::TextIter, to: Option<&gtk::TextIter>) -> usize {
    let buf = &d.buffer;
    let mut it = from;
    let mut n = 0;
    let flags = if case { gtk::TextSearchFlags::TEXT_ONLY } else { gtk::TextSearchFlags::TEXT_ONLY | gtk::TextSearchFlags::CASE_INSENSITIVE };
    while let Some((s, e)) = it.forward_search(text, flags, to) {
        if !whole_word || at_word_edges(&s, &e) {
            buf.apply_tag(tag, &s, &e);
            n += 1;
            if n >= MAX_HIGHLIGHTS {
                break;
            }
        }
        it = e;
    }
    n
}

impl Document {
    /// Ctrl+M (style 1) and "Markieren mit Stil N": marks all occurrences of the
    /// selection or of the word at the cursor. Returns how many were marked.
    pub fn mark_all(&self, style: usize) -> usize {
        let Some(text) = token(self) else { return 0 };
        let Some(t) = tag(&self.buffer, &mark_tag_name(style.clamp(1, 5))) else { return 0 };
        // Paket F: "In Auswahl" – only inside the remembered range
        match mark_range(self) {
            Some((s, e)) => tag_range(self, &t, &text, false, s, Some(&e)),
            None => tag_range(self, &t, &text, false, self.buffer.start_iter(), None),
        }
    }

    pub fn clear_marks(&self) {
        let (s, e) = self.buffer.bounds();
        for i in 1..=5 {
            if let Some(t) = tag(&self.buffer, &mark_tag_name(i)) {
                self.buffer.remove_tag(&t, &s, &e);
            }
        }
        self.clear_find_marks();
    }

    /// Removes one style ("Stil-Markierung N entfernen").
    pub fn clear_mark_style(&self, style: usize) {
        let (s, e) = self.buffer.bounds();
        if let Some(t) = tag(&self.buffer, &mark_tag_name(style.clamp(1, 5))) {
            self.buffer.remove_tag(&t, &s, &e);
        }
    }

    /// Removes the marks of "Suchen → Markieren …".
    pub fn clear_find_marks(&self) {
        let (s, e) = self.buffer.bounds();
        if let Some(t) = tag(&self.buffer, FIND_MARK) {
            self.buffer.remove_tag(&t, &s, &e);
        }
    }

    /// Every marked range (styles 1–5 and "Markieren …"), sorted, as offsets;
    /// touching ranges of the same tag are one.
    pub fn mark_ranges(&self) -> Vec<(i32, i32)> {
        let mut out = Vec::new();
        let names: Vec<String> = (1..=5).map(mark_tag_name).chain(std::iter::once(FIND_MARK.to_string())).collect();
        for name in names {
            let Some(t) = tag(&self.buffer, &name) else { continue };
            let mut it = self.buffer.start_iter();
            loop {
                if !it.starts_tag(Some(&t)) && !it.forward_to_tag_toggle(Some(&t)) {
                    break;
                }
                if !it.starts_tag(Some(&t)) {
                    // a toggle that ends a range: go on
                    if it.is_end() {
                        break;
                    }
                    continue;
                }
                let s = it.offset();
                it.forward_to_tag_toggle(Some(&t));
                out.push((s, it.offset()));
                if it.is_end() {
                    break;
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Jumps to the next/previous marked text (any style) and selects it.
    pub fn goto_mark(&self, forward: bool) -> bool {
        let ranges = self.mark_ranges();
        if ranges.is_empty() {
            return false;
        }
        let a = match self.buffer.selection_bounds() {
            Some((s, _)) => s.offset(),
            None => self.cursor_iter().offset(),
        };
        let target = if forward {
            ranges.iter().find(|(s, _)| *s > a).copied().unwrap_or(ranges[0])
        } else {
            ranges.iter().rev().find(|(s, _)| *s < a).copied().unwrap_or(*ranges.last().unwrap())
        };
        let s = self.buffer.iter_at_offset(target.0);
        self.unfold_containing(s.line());
        self.buffer.select_range(&s, &self.buffer.iter_at_offset(target.1));
        self.scroll_to_cursor();
        true
    }

    /// The marked texts, one per line ("Markierten Text kopieren").
    pub fn marked_text(&self) -> String {
        self.mark_ranges()
            .iter()
            .map(|(s, e)| format!("{}\n", self.buffer.text(&self.buffer.iter_at_offset(*s), &self.buffer.iter_at_offset(*e), true)))
            .collect()
    }

    /// "Markieren …": marks every match of `m`; with `bookmark` their lines
    /// get a bookmark, with `purge` earlier marks of this kind go first.
    /// Returns the number of matches.
    pub fn mark_matches(&self, m: &crate::searchcore::Matcher, bookmark: bool, purge: bool) -> Result<usize, String> {
        if purge {
            self.clear_find_marks();
        }
        let Some(t) = tag(&self.buffer, FIND_MARK) else { return Ok(0) };
        let text = crate::textio::gtk_lines(&self.text());
        let (hits, _) = crate::searchcore::search_text_cancellable(m, &text, 1_000_000, &std::sync::atomic::AtomicBool::new(false))?;
        // Paket F: "In Auswahl" – only the matches inside the range
        let range = mark_range(self).map(|(s, e)| ((s.line() as usize, s.line_offset() as usize), (e.line() as usize, e.line_offset() as usize)));
        let hits: Vec<_> = hits.into_iter().filter(|h| range.is_none_or(|(a, b)| (h.line, h.column) >= a && (h.line, h.column + h.length) <= b)).collect();
        let marked: std::collections::HashSet<i32> = if bookmark { self.bookmark_lines().into_iter().collect() } else { Default::default() };
        let mut done_lines = std::collections::HashSet::new();
        for h in &hits {
            let Some(s) = self.buffer.iter_at_line_offset(h.line as i32, h.column as i32) else { continue };
            let mut e = s;
            e.forward_chars(h.length as i32);
            self.buffer.apply_tag(&t, &s, &e);
            if bookmark {
                let l = h.line as i32;
                if !marked.contains(&l) && done_lines.insert(l) {
                    self.toggle_bookmark(l);
                }
            }
        }
        Ok(hits.len())
    }

    /// Smart highlighting: a selected single word lights up everywhere.
    pub fn smart_highlight(&self) {
        let buf = &self.buffer;
        let Some(t) = tag(buf, SMART) else { return };
        let (s, e) = buf.bounds();
        buf.remove_tag(&t, &s, &e);
        // Paket F: switchable, with "match case" and "whole words only"
        let (on, case, whole) = SMART_CFG.with(|c| c.get());
        if !on {
            return;
        }
        let Some((a, b)) = buf.selection_bounds() else { return };
        if a.line() != b.line() || (whole && !at_word_edges(&a, &b)) {
            return;
        }
        let word = buf.text(&a, &b, true).to_string();
        if word.chars().count() < 2 || !word.chars().all(crate::wordchars::is_word) {
            return;
        }
        if buf.char_count() <= SMART_WHOLE_DOC_CHARS {
            tag_range_case(self, &t, &word, whole, case, buf.start_iter(), None);
        } else {
            // big document: the visible lines and a margin around them
            let r = self.view.visible_rect();
            let top = self.view.iter_at_location(r.x(), r.y()).map(|i| i.line()).unwrap_or(0);
            let bottom = self.view.iter_at_location(r.x(), r.y() + r.height()).map(|i| i.line()).unwrap_or(top);
            let from = buf.iter_at_line((top - 200).max(0)).unwrap_or_else(|| buf.start_iter());
            let to = buf.iter_at_line(bottom + 200).unwrap_or_else(|| buf.end_iter());
            tag_range_case(self, &t, &word, whole, case, from, Some(&to));
        }
    }

    /// Shows a bookmark also as a line background (visible in the overview map).
    pub fn paint_bookmark_line(&self, line: i32, on: bool) {
        let buf = &self.buffer;
        let Some(t) = tag(buf, BOOKMARK_LINE) else { return };
        let Some(s) = buf.iter_at_line(line) else { return };
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        if on {
            buf.apply_tag(&t, &s, &e);
        } else {
            buf.remove_tag(&t, &s, &e);
        }
    }
}

/// Smart highlighting follows the selection (0.25 s after it settles).
pub fn attach_smart_highlight(doc: &Rc<Document>) {
    let d = Rc::downgrade(doc);
    let timer: Rc<std::cell::RefCell<Option<glib::SourceId>>> = Rc::new(std::cell::RefCell::new(None));
    doc.buffer.connect_mark_set(move |_, _, mark| {
        if mark.name().as_deref() != Some("selection_bound") && mark.name().as_deref() != Some("insert") {
            return;
        }

        if let Some(id) = timer.borrow_mut().take() {
            id.remove();
        }
        let (d, t2) = (d.clone(), timer.clone());
        *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            t2.borrow_mut().take();
            if let Some(d) = d.upgrade() {
                d.smart_highlight();
            }
        }));
    });
}
