// SPDX-License-Identifier: GPL-3.0-or-later
//! XML/HTML tags (Paket G, like Notepad++'s "Auto-insert html/xml close tag",
//! the tag match highlighting and the XML Tools commands): typing the ">" of
//! an opening tag inserts its closing tag (not for void elements, "/>",
//! comments, CDATA, "<?…?>", "<!…>"); the opening and closing tag around the
//! cursor light up (only the names, or the whole tags with attributes);
//! "Zum passenden Tag springen" and "Tag-Inhalt auswählen". Works with
//! several cursors. The parsing is plain text work (tested without GTK).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::glib;

use crate::document::Document;
use crate::editor::Editor;

const MATCH_TAG: &str = "kladde-tag-match";
/// The text around the cursor that is looked at for matching tags.
const WINDOW: usize = 256 * 1024;

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr", "keygen", "command"];

/// Languages with tags (GtkSourceView ids); `html` ones know void elements.
pub fn tag_language(id: Option<&str>) -> Option<bool> {
    match id? {
        "html" | "php" | "jsp" | "erb-html" | "django" | "mako" => Some(true),
        "xml" | "xslt" | "docbook" | "mallard" | "dtd" | "svg" | "gtk-doc" | "xhtml" => Some(false),
        _ => None,
    }
}

/// The longest tag looked at ("<…>", attributes included): a longer one is
/// no tag (a stray "<" with an open quote) – round 27, no endless scans.
const MAX_TAG: usize = 64 * 1024;

/// The elements whose content is raw text in HTML (no tags inside).
const RAW: &[&str] = &["script", "style", "textarea", "title", "xmp"];

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-')
}

/// The position of the first "</name" (ASCII case-insensitive, followed by
/// no name character) in `text` from `from` on.
fn find_end_tag(text: &str, from: usize, name: &str) -> Option<usize> {
    let mut i = from;
    while let Some(off) = text[i..].find("</") {
        let s = i + off;
        let rest = &text[s + 2..];
        if rest.len() >= name.len()
            && rest.is_char_boundary(name.len())
            && rest[..name.len()].eq_ignore_ascii_case(name)
            && !rest[name.len()..].chars().next().is_some_and(name_char)
        {
            return Some(s);
        }
        i = s + 2;
    }
    None
}

/// The closing tag for the opening tag that `before` ends with (its ">"),
/// None when nothing is to be inserted. Round 27: `before` is read like a
/// browser does – the ">" must end an opening tag that stands in markup,
/// never one in a comment, CDATA, a processing instruction (<?php … ?>), a
/// declaration, an attribute value or the content of script/style.
pub fn closing_tag_for(before: &str, html: bool) -> Option<String> {
    if !before.ends_with('>') || before.ends_with("/>") {
        return None;
    }
    let b = before.as_bytes();
    let last = b.len() - 1;
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            // (plain text; the next "<")
            match before[i..].find('<') {
                Some(o) => {
                    i += o;
                    continue;
                }
                None => return None,
            }
        }
        let rest = &before[i..];
        let skip = |open: usize, close: &str| rest[open..].find(close).map(|e| i + open + e + close.len());
        if rest.starts_with("<!--") {
            match skip(4, "-->") {
                Some(e) => i = e,
                None => return None,
            }
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            match skip(9, "]]>") {
                Some(e) => i = e,
                None => return None,
            }
            continue;
        }
        if rest.starts_with("<?") {
            match skip(2, "?>") {
                Some(e) => i = e,
                None => return None,
            }
            continue;
        }
        if rest.starts_with("<!") {
            match skip(2, ">") {
                Some(e) if e - 1 < last => i = e,
                _ => return None,
            }
            continue;
        }
        // a tag: its ">" outside quotes
        let mut q: Option<u8> = None;
        let mut end = None;
        let mut j = i + 1;
        let stop = (i + 1 + MAX_TAG).min(b.len());
        while j < stop {
            match (q, b[j]) {
                (None, b'"' | b'\'') => q = Some(b[j]),
                (Some(x), c) if c == x => q = None,
                (None, b'>') => {
                    end = Some(j);
                    break;
                }
                (None, b'<') => break,
                _ => {}
            }
            j += 1;
        }
        let Some(e) = end else {
            if j >= b.len() {
                // the last ">" is inside an attribute value (or the tag is too long)
                return None;
            }
            i = j; // that "<" was text
            continue;
        };
        let tag = &before[i..=e];
        let closing = tag.starts_with("</");
        let ns = if closing { 2 } else { 1 };
        let name: String = tag[ns..].chars().take_while(|c| name_char(*c)).collect();
        let starts_ok = name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_');
        if e == last {
            if closing || !starts_ok {
                return None;
            }
            if html && VOID.contains(&name.to_ascii_lowercase().as_str()) {
                return None;
            }
            return Some(format!("</{name}>"));
        }
        // a finished tag before: raw text (script, style …) up to its end tag
        if html && !closing && starts_ok && !tag.ends_with("/>") && RAW.contains(&name.to_ascii_lowercase().as_str()) {
            match find_end_tag(before, e + 1, &name) {
                Some(p) => i = p,
                None => return None,
            }
            continue;
        }
        i = e + 1;
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// byte range of the whole tag "<…>"
    pub start: usize,
    pub end: usize,
    /// byte range of the name
    pub name_start: usize,
    pub name_end: usize,
    pub name: String,
    /// 0 opening, 1 closing, 2 self-closing / void
    pub kind: u8,
}

/// Every tag of `text` (comments, CDATA, <?…?> and <!…> left out).
#[allow(dead_code)]
pub fn tags(text: &str, html: bool) -> Vec<Tag> {
    tags_until(text, html, None).unwrap_or_default()
}

/// `tags`, None when `until` passed first (the work really stops then).
pub fn tags_until(text: &str, html: bool, until: Option<Instant>) -> Option<Vec<Tag>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut steps = 0u32;
    while let Some(off) = text[i..].find('<') {
        steps += 1;
        if steps % 2048 == 0 && until.is_some_and(|u| Instant::now() > u) {
            return None;
        }
        let s = i + off;
        let rest = &text[s..];
        let skip_to = |end: &str| rest.find(end).map(|e| s + e + end.len()).unwrap_or(text.len());
        if rest.starts_with("<!--") {
            i = skip_to("-->");
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            i = skip_to("]]>");
            continue;
        }
        if rest.starts_with("<?") {
            i = skip_to("?>");
            continue;
        }
        if rest.starts_with("<!") {
            i = skip_to(">");
            continue;
        }
        // the end of the tag outside quotes (at most MAX_TAG bytes)
        let mut q: Option<u8> = None;
        let mut e = None;
        let stop = (s + 1 + MAX_TAG).min(b.len());
        for (k, &c) in b[s + 1..stop].iter().enumerate() {
            match (q, c) {
                (None, b'"' | b'\'') => q = Some(c),
                (Some(x), c) if c == x => q = None,
                (None, b'>') => {
                    e = Some(s + 1 + k + 1);
                    break;
                }
                (None, b'<') => break,
                _ => {}
            }
        }
        let Some(e) = e else {
            i = s + 1;
            continue;
        };
        let closing = rest.starts_with("</");
        let ns = s + if closing { 2 } else { 1 };
        let name: String = text[ns..e].chars().take_while(|c| name_char(*c)).collect();
        if !name.is_empty() {
            let selfc = text[..e].ends_with("/>") || (html && !closing && VOID.contains(&name.to_ascii_lowercase().as_str()));
            let kind = if closing { 1 } else if selfc { 2 } else { 0 };
            // HTML: the content of script/style … is text (no tags in it)
            let raw = html && kind == 0 && RAW.contains(&name.to_ascii_lowercase().as_str());
            out.push(Tag { start: s, end: e, name_start: ns, name_end: ns + name.len(), name: name.clone(), kind });
            if raw {
                i = find_end_tag(text, e, &name).unwrap_or(text.len());
                continue;
            }
        }
        i = e;
    }
    Some(out)
}

fn same(a: &str, b: &str, html: bool) -> bool {
    if html { a.eq_ignore_ascii_case(b) } else { a == b }
}

fn key(t: &Tag, html: bool) -> String {
    if html { t.name.to_ascii_lowercase() } else { t.name.clone() }
}

/// The partner of tag `k` in `list` (index); Err when `until` passed.
fn partner(list: &[Tag], k: usize, html: bool, until: Option<Instant>) -> Result<Option<usize>, ()> {
    let t = &list[k];
    let mut depth = 0i32;
    let late = |n: usize| n % 4096 == 0 && until.is_some_and(|u| Instant::now() > u);
    match t.kind {
        0 => {
            for (j, u) in list.iter().enumerate().skip(k + 1) {
                if late(j) {
                    return Err(());
                }
                if same(&u.name, &t.name, html) {
                    match u.kind {
                        0 => depth += 1,
                        1 if depth == 0 => return Ok(Some(j)),
                        1 => depth -= 1,
                        _ => {}
                    }
                }
            }
            Ok(None)
        }
        1 => {
            for j in (0..k).rev() {
                if late(j) {
                    return Err(());
                }
                let u = &list[j];
                if same(&u.name, &t.name, html) {
                    match u.kind {
                        1 => depth += 1,
                        0 if depth == 0 => return Ok(Some(j)),
                        0 => depth -= 1,
                        _ => {}
                    }
                }
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// The opening and closing tag (in this order) when `at` is inside one of them.
#[allow(dead_code)]
pub fn match_at(text: &str, at: usize, html: bool) -> Option<(Tag, Tag)> {
    match_until(text, at, html, None).ok().flatten()
}

/// `match_at` with a time limit (Err: the time was up).
pub fn match_until(text: &str, at: usize, html: bool, until: Option<Instant>) -> Result<Option<(Tag, Tag)>, ()> {
    let list = tags_until(text, html, until).ok_or(())?;
    match_in(&list, at, html, until)
}

fn match_in(list: &[Tag], at: usize, html: bool, until: Option<Instant>) -> Result<Option<(Tag, Tag)>, ()> {
    // the tag that holds `at` (a later one that starts exactly there wins)
    let k = list.partition_point(|t| t.start <= at);
    let k = if k > 0 && list[k - 1].end >= at && !(list[k - 1].end == at && list[k - 1].start < at && list.get(k).is_some_and(|u| u.start == at)) {
        k - 1
    } else {
        return Ok(None);
    };
    let Some(j) = partner(list, k, html, until)? else { return Ok(None) };
    let (a, b) = if list[k].kind == 0 { (k, j) } else { (j, k) };
    Ok(Some((list[a].clone(), list[b].clone())))
}

/// The element around `at` (its opening and closing tag), also when `at` is
/// in its content.
#[allow(dead_code)]
pub fn enclosing(text: &str, at: usize, html: bool) -> Option<(Tag, Tag)> {
    enclosing_until(text, at, html, None).ok().flatten()
}

/// `enclosing` with a time limit (Err: the time was up). Linear: the open
/// elements are a stack with an index by name, so a closing tag finds its
/// opening one at once (round 27: before, every closing tag searched the
/// whole stack – 546 KB of "<a>…</b>" took seconds).
pub fn enclosing_until(text: &str, at: usize, html: bool, until: Option<Instant>) -> Result<Option<(Tag, Tag)>, ()> {
    let list = tags_until(text, html, until).ok_or(())?;
    if let Some(m) = match_in(&list, at, html, until)? {
        return Ok(Some(m));
    }
    let mut stack: Vec<usize> = Vec::new();
    let mut by_name: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for (k, t) in list.iter().enumerate() {
        if t.start >= at {
            break;
        }
        if k % 4096 == 0 && until.is_some_and(|u| Instant::now() > u) {
            return Err(());
        }
        match t.kind {
            0 => {
                by_name.entry(key(t, html)).or_default().push(stack.len());
                stack.push(k);
            }
            1 => {
                if let Some(p) = by_name.get(&key(t, html)).and_then(|v| v.last().copied()) {
                    while stack.len() > p {
                        let j = stack.pop().unwrap_or_default();
                        if let Some(v) = by_name.get_mut(&key(&list[j], html)) {
                            v.pop();
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let Some(&k) = stack.last() else { return Ok(None) };
    let Some(j) = partner(&list, k, html, until)? else { return Ok(None) };
    Ok(Some((list[k].clone(), list[j].clone())))
}

// ---------------------------------------------------------------------------
// window side
// ---------------------------------------------------------------------------

fn html_of(d: &Document) -> Option<bool> {
    tag_language(d.language_id().as_deref())
}

/// The text around `at` (char offset): (text, char offset of its start, at as byte index in it).
fn window(d: &Document, at: i32) -> (String, i32, usize) {
    let buf = &d.buffer;
    let from = buf.iter_at_offset((at - WINDOW as i32).max(0));
    let to = buf.iter_at_offset(at + WINDOW as i32);
    let text = buf.text(&from, &to, true).to_string();
    let rel = (at - from.offset()) as usize;
    let byte = text.char_indices().nth(rel).map(|(i, _)| i).unwrap_or(text.len());
    (text, from.offset(), byte)
}

fn chars_at(text: &str, base: i32, byte: usize) -> i32 {
    base + text[..byte].chars().count() as i32
}

/// How long the tag commands and the highlighting may look (round 27: a
/// hostile document never blocks the window; the work stops then).
const LOOK: Duration = Duration::from_millis(150);
const LOOK_HIGHLIGHT: Duration = Duration::from_millis(40);

/// Lights up the tag pair around the cursor.
pub fn highlight(d: &Document, attributes: bool) {
    let buf = &d.buffer;
    let table = buf.tag_table();
    let tag = table.lookup(MATCH_TAG).unwrap_or_else(|| {
        let t = gtk::TextTag::builder().name(MATCH_TAG).background_rgba(&gtk::gdk::RGBA::new(0.95, 0.6, 0.1, 0.30)).build();
        table.add(&t);
        t
    });
    let (s, e) = buf.bounds();
    buf.remove_tag(&tag, &s, &e);
    let Some(html) = html_of(d) else { return };
    let at = crate::selection::cursor(d).offset();
    let (text, base, byte) = window(d, at);
    if let Ok(Some((o, c))) = match_until(&text, byte, html, Some(Instant::now() + LOOK_HIGHLIGHT)) {
        for t in [o, c] {
            let (a, b) = if attributes { (t.start, t.end) } else { (t.name_start, t.name_end) };
            buf.apply_tag(&tag, &buf.iter_at_offset(chars_at(&text, base, a)), &buf.iter_at_offset(chars_at(&text, base, b)));
        }
    }
}

/// The element around the cursor for the two commands (a message when there
/// is none, or when looking took too long).
fn element_at_cursor(ed: &Rc<Editor>, d: &Document) -> Option<(String, i32, usize, Tag, Tag)> {
    let Some(html) = html_of(d) else {
        ed.toast(crate::i18n::t("Nur in XML- und HTML-Dokumenten"));
        return None;
    };
    let at = crate::selection::cursor(d).offset();
    let (text, base, byte) = window(d, at);
    match enclosing_until(&text, byte, html, Some(Instant::now() + LOOK)) {
        Ok(Some((o, c))) => Some((text, base, byte, o, c)),
        Ok(None) => {
            ed.toast(crate::i18n::t("Kein passendes Tag gefunden"));
            None
        }
        Err(()) => {
            ed.toast(crate::i18n::t("Zu viele Tags um den Cursor – die Suche wurde nach 0,15 s abgebrochen"));
            None
        }
    }
}

/// "Zum passenden Tag springen".
pub fn goto_match(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let Some((text, base, byte, o, c)) = element_at_cursor(ed, &d) else { return };
    // in the opening tag: to the closing one, else to the opening one
    let target = if byte >= o.start && byte <= o.end { c.name_start } else { o.name_start };
    d.buffer.place_cursor(&d.buffer.iter_at_offset(chars_at(&text, base, target)));
    d.scroll_to_cursor();
}

/// "Tag-Inhalt auswählen": everything between the opening and closing tag
/// around the cursor (once more: the whole element).
pub fn select_content(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let Some((text, base, _, o, c)) = element_at_cursor(ed, &d) else { return };
    let (inner_a, inner_b) = (chars_at(&text, base, o.end), chars_at(&text, base, c.start));
    let sel = d.buffer.selection_bounds().map(|(s, e)| (s.offset(), e.offset()));
    let (a, b) = if sel == Some((inner_a, inner_b)) { (chars_at(&text, base, o.start), chars_at(&text, base, c.end)) } else { (inner_a, inner_b) };
    d.buffer.select_range(&d.buffer.iter_at_offset(a), &d.buffer.iter_at_offset(b));
}

/// Round 27: whether a ">" going into `d` now was TYPED – by a key press or
/// an input method (GTK's text view inserts it from its input method's
/// "commit"), or typed at several cursors. Never undo/redo, paste, the
/// clipboard history, replacing, MCP, macros or any other change by Kladde++
/// (those carry an origin, or come without a commit).
pub fn typed_now(d: &Document) -> bool {
    // (several cursors insert with the origin of a command – the flag says it was typed)
    crate::multicursor::typing() || (d.edit_origin.get().is_none() && d.views().iter().any(crate::multicursor::in_commit_of))
}

/// Auto-closing and the match highlighting for a document.
pub fn attach(ed: &Rc<Editor>, doc: &Rc<Document>) {
    // ">" typed (also at several cursors): note where; close after the input.
    // The list belongs to this document (round 27: one list for all documents
    // mixed up the marks of two documents typed into in the same turn).
    let pending: Rc<RefCell<Vec<gtk::TextMark>>> = Rc::new(RefCell::new(Vec::new()));
    let (we, wd) = (Rc::downgrade(ed), Rc::downgrade(doc));
    doc.buffer.connect_local("insert-text", true, move |args| {
        let (Some(ed), Some(d)) = (we.upgrade(), wd.upgrade()) else { return None };
        // (round 30: only one character matters – a long insert is not copied)
        if args.get(3).and_then(|v| v.get::<i32>().ok()).is_some_and(|n| n != 1) {
            return None;
        }
        let text: String = args.get(2).and_then(|v| v.get::<String>().ok()).unwrap_or_default();
        if text != ">" || !typed_now(&d) || !ed.settings.borrow().auto_close_tags || html_of(&d).is_none() {
            return None;
        }
        let it: gtk::TextIter = args.get(1).and_then(|v| v.get::<gtk::TextIter>().ok())?;
        let first = {
            let mut p = pending.borrow_mut();
            p.push(d.buffer.create_mark(None, &it, true));
            p.len() == 1
        };
        if first {
            let (wd, pending) = (wd.clone(), pending.clone());
            glib::idle_add_local_full(glib::Priority::HIGH, move || {
                let marks = std::mem::take(&mut *pending.borrow_mut());
                if let Some(d) = wd.upgrade() {
                    let offs: Vec<i32> = marks.iter().filter(|m| !m.is_deleted()).map(|m| d.buffer.iter_at_mark(m).offset()).collect();
                    for m in &marks {
                        if !m.is_deleted() {
                            d.buffer.delete_mark(m);
                        }
                    }
                    close_at(&d, offs);
                }
                glib::ControlFlow::Break
            });
        }
        None
    });
    // the pair around the cursor lights up (0.1 s after it settles)
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let (we, wd) = (Rc::downgrade(ed), Rc::downgrade(doc));
    doc.buffer.connect_mark_set(move |_, _, mark| {
        if mark.name().as_deref() != Some("insert") {
            return;
        }
        if let Some(id) = timer.borrow_mut().take() {
            id.remove();
        }
        let (we, wd, t2) = (we.clone(), wd.clone(), timer.clone());
        *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(100), move || {
            t2.borrow_mut().take();
            if let (Some(ed), Some(d)) = (we.upgrade(), wd.upgrade()) {
                let (on, attrs) = (ed.settings.borrow().tag_match, ed.settings.borrow().tag_match_attributes);
                if on {
                    highlight(&d, attrs);
                }
            }
        }));
    });
}

/// Inserts the closing tags after the ">" at `offs` (char offsets after the
/// ">"); every cursor stays where it was (before the inserted tag).
fn close_at(d: &Document, mut offs: Vec<i32>) {
    let Some(html) = html_of(d) else { return };
    offs.sort_unstable();
    offs.dedup();
    let buf = &d.buffer;
    let mut inserts: Vec<(i32, String)> = Vec::new();
    for at in offs {
        let it = buf.iter_at_offset(at);
        // (64 K characters back: a script or comment opened before still counts)
        let from = buf.iter_at_offset((at - 65_536).max(0));
        let before = buf.text(&from, &it, true).to_string();
        // in a comment or string by GtkSourceView's highlighting too
        let gt = buf.iter_at_offset((at - 1).max(0));
        if ["comment", "string"].iter().any(|c| sourceview5::prelude::BufferExt::iter_has_context_class(buf, &gt, c)) {
            continue;
        }
        if let Some(close) = closing_tag_for(&before, html) {
            inserts.push((at, close));
        }
    }
    if inserts.is_empty() {
        return;
    }
    let view = d.active_view();
    let (ranges, primary) = crate::multicursor::ranges(&view, d);
    let multi = ranges.len() > 1;
    let _ = d.edit(crate::macro_rec::Origin::Program, |b| {
        for (at, close) in inserts.iter().rev() {
            b.insert(&mut b.iter_at_offset(*at), close);
        }
    });
    // cursors that stood right after a ">" stay there (before the new tag)
    let shift = |o: i32| -> i32 { inserts.iter().filter(|(at, _)| *at < o).map(|(_, c)| c.chars().count() as i32).sum::<i32>() + o };
    let fixed: Vec<crate::selection::Range> = ranges
        .iter()
        .map(|r| crate::selection::Range { anchor: shift(r.anchor), cursor: shift(r.cursor), vanchor: r.vanchor, vcursor: r.vcursor })
        .collect();
    if multi {
        crate::multicursor::set_ranges(&view, d, fixed, primary);
    } else if let Some(r) = fixed.first() {
        buf.select_range(&buf.iter_at_offset(r.cursor), &buf.iter_at_offset(r.anchor));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_tags() {
        assert_eq!(closing_tag_for("<div class=\"a>b\">", true).as_deref(), Some("</div>"));
        assert_eq!(closing_tag_for("<x:item id='1'>", false).as_deref(), Some("</x:item>"));
        for no in ["<br>", "<img src=x>", "<a/>", "</p>", "<!DOCTYPE html>", "<?xml version=\"1.0\"?>", "<!-- <p>", "<![CDATA[ <p>", "a > b", "<1x>"] {
            assert_eq!(closing_tag_for(no, true), None, "{no}");
        }
        // void elements only in HTML
        assert_eq!(closing_tag_for("<br>", false).as_deref(), Some("</br>"));
        // a closed comment before is fine
        assert_eq!(closing_tag_for("<!-- x --><p>", true).as_deref(), Some("</p>"));
    }

    #[test]
    fn matching_and_enclosing() {
        let t = "<a><b x=\"<\">1</b><b>2<br>3</b><!-- <b> --></a>";
        let (o, c) = match_at(t, 1, true).unwrap();
        assert_eq!((o.name.as_str(), &t[c.start..c.end]), ("a", "</a>"));
        // on the second </b>: its own opening <b>, not the first one
        let p = t.rfind("</b>").unwrap() + 2;
        let (o, _) = match_at(t, p, true).unwrap();
        assert_eq!(&t[o.start..o.end], "<b>");
        assert_eq!(o.start, t.find("<b>2").unwrap());
        // in the content "2": the enclosing <b>…</b>
        let (o, c) = enclosing(t, t.find('2').unwrap(), true).unwrap();
        assert_eq!(&t[o.end..c.start], "2<br>3");
        assert!(match_at("<p>", 1, true).is_none());
        // XML is case-sensitive
        assert!(match_at("<A></a>", 1, false).is_none());
        assert!(match_at("<A></a>", 1, true).is_some());
    }
}
