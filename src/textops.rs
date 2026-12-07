// SPDX-License-Identifier: GPL-3.0-or-later
//! Line and text operations (Notepad++ "Edit" commands) on the text buffer.
//! The actual string work happens in `lineops` (tested without GTK).

use std::rc::Rc;

use gtk::prelude::*;
use sourceview5::prelude::*;

use crate::document::Document;
use crate::lineops::{self, CommentMode, SortMode};
use crate::macro_rec::Origin;

// Every change goes through `Document::edit` (one undo step, read-only check,
// not recorded as typing). The selection comes from `selection` (a list of
// ranges; today exactly one).

/// First and last line (0-based) touched by the selection, or the cursor line.
pub fn line_range(d: &Document) -> (i32, i32) {
    let spans = crate::selection::line_spans(d);
    let first = spans.first().copied().unwrap_or((0, 0));
    let last = spans.last().copied().unwrap_or(first);
    (first.0, last.1)
}

fn lines(d: &Document, a: i32, b: i32) -> Vec<String> {
    lines_with_ends(d, a, b).into_iter().map(|(c, _)| c).collect()
}

/// Round 26: lines a..=b with their own endings – the text of the range read
/// once and split like GTK counts lines (100 000 lines: one call instead of
/// 200 000 iterator lookups).
fn lines_with_ends(d: &Document, a: i32, b: i32) -> Vec<(String, String)> {
    let buf = &d.buffer;
    let s = line_start(d, a);
    let e = buf.iter_at_line(b + 1).filter(|i| i.line() == b + 1).unwrap_or_else(|| buf.end_iter());
    let text = buf.text(&s, &e, true).to_string();
    let mut v: Vec<(String, String)> = crate::compare::lines(&text).into_iter().map(|(c, t)| (c.to_string(), t.to_string())).collect();
    // a range that ends with a line break has an empty piece after it
    if v.len() as i32 > b - a + 1 && v.last().is_some_and(|(c, t)| c.is_empty() && t.is_empty()) {
        v.pop();
    }
    v
}

fn line_start(d: &Document, l: i32) -> gtk::TextIter {
    d.buffer.iter_at_line(l).unwrap_or_else(|| d.buffer.end_iter())
}

fn line_end(d: &Document, l: i32) -> gtk::TextIter {
    let mut e = line_start(d, l);
    if !e.ends_line() {
        e.forward_to_line_end();
    }
    e
}


/// Replaces lines a..=b with `new` as one undo step (optionally selecting them).
/// Every line keeps its own line ending (it travels with the line when lines
/// are sorted or moved); new lines get the document's ending.
/// Returns false when nothing was changed (read-only document).
fn replace_lines(d: &Document, a: i32, b: i32, new: &[String], select: bool) -> bool {
    let buf = &d.buffer;
    let old: Vec<(String, String)> = lines_with_ends(d, a, b);
    let items = lineops::assign_line_ends(&old, new, d.nl());
    let text: String = items.iter().map(|(c, t)| format!("{c}{t}")).collect();
    let done = d.edit(Origin::Command, |buf| {
        let mut s = line_start(d, a);
        // up to the start of the next line: line b's own ending is part of the range
        let mut e = buf.iter_at_line(b + 1).filter(|i| i.line() == b + 1).unwrap_or_else(|| buf.end_iter());
        buf.delete(&mut s, &mut e);
        buf.insert(&mut s, &text);
    });
    if done.is_err() {
        return false;
    }
    if select && !new.is_empty() {
        let s = line_start(d, a);
        let e = line_end(d, a + new.len() as i32 - 1);
        buf.select_range(&s, &e);
    }
    true
}

/// The selected lines, or the whole document without a final empty line.
fn target_range(d: &Document) -> (i32, i32) {
    let (a, b) = line_range(d);
    if a != b {
        return (a, b);
    }
    let mut last = d.buffer.line_count() - 1;
    if last > 0 && d.line_text(last).is_empty() {
        last -= 1; // keep the empty line after the final line break where it is
    }
    (0, last)
}

/// Applies a line operation to the selection (or the whole document).
fn apply(d: &Document, f: impl FnOnce(&[String]) -> Vec<String>) -> usize {
    let (a, b) = target_range(d);
    let old = lines(d, a, b);
    let new = f(&old);
    let removed = old.len().saturating_sub(new.len());
    if new != old {
        let select = crate::selection::of(d).has_selection();
        // an empty result must still leave one (empty) line
        let new = if new.is_empty() { vec![String::new()] } else { new };
        replace_lines(d, a, b, &new, select);
    }
    removed
}

/// Round 28: more lines than this are sorted in a worker thread (the document
/// is read-only meanwhile) – the window never stalls.
pub const SORT_IN_BACKGROUND: i32 = 50_000;

thread_local! {
    /// commands must end before the call returns (MCP, macro playback)
    static SYNC_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Issue #61: whether an answer must come at once (MCP's run_command).
pub fn sync_only() -> bool {
    SYNC_ONLY.with(|s| s.get())
}

/// Runs `f` with every line command finishing before it returns (MCP's
/// run_command: its answer reports the document after the command).
pub fn synchronously<R>(f: impl FnOnce() -> R) -> R {
    let was = SYNC_ONLY.with(|s| s.replace(true));
    let r = f();
    SYNC_ONLY.with(|s| s.set(was));
    r
}

pub fn sort_lines(d: &Rc<Document>, mode: SortMode) {
    let (a, b) = target_range(d);
    let playing = crate::fileio::the_editor().is_some_and(|ed| ed.recorder.try_borrow().is_ok_and(|r| r.is_playing()));
    if b - a + 1 <= SORT_IN_BACKGROUND || playing || SYNC_ONLY.with(|s| s.get()) || d.edit_block().is_some() {
        apply(d, |l| lineops::sort(l, mode));
        return;
    }
    // the lines read here (one call), sorted and joined in a worker thread,
    // put in here as one undo step – unless the document changed meanwhile
    let old = lines_with_ends(d, a, b);
    let gen = d.edits.get();
    let nl = d.nl().to_string();
    let select = crate::selection::of(d).has_selection();
    // round 30 (Korrekturrunde K, 5): a state of its own – switching read-only
    // or the monitor (sync_editable) no longer lifts it
    d.sorting.set(true);
    d.sync_editable();
    // the progress: a toast that stays until the end
    let count = old.len();
    let toast = adw::Toast::builder().title(crate::trn!(count, "Sortieren … {count} Zeile", "Sortieren … {count} Zeilen")).timeout(0).build();
    if let Some(ed) = crate::fileio::the_editor() {
        ed.toasts.add_toast(toast.clone());
    }
    let started = std::time::Instant::now();
    let ticker = {
        let t = toast.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            let s = started.elapsed().as_secs();
            t.set_title(&crate::trn!(count, "Sortieren … {count} Zeile ({s} s)", "Sortieren … {count} Zeilen ({s} s)"));
            gtk::glib::ControlFlow::Continue
        })
    };
    let (tx, rx) = async_channel::bounded::<Option<(String, usize)>>(1);
    std::thread::spawn(move || {
        let contents: Vec<String> = old.iter().map(|(c, _)| c.clone()).collect();
        let new = lineops::sort(&contents, mode);
        let r = if new == contents {
            None
        } else {
            let n = new.len();
            let items = lineops::assign_line_ends(&old, &new, &nl);
            Some((items.iter().map(|(c, t)| format!("{c}{t}")).collect::<String>(), n))
        };
        let _ = tx.send_blocking(r);
    });
    let wd = Rc::downgrade(d);
    gtk::glib::spawn_future_local(async move {
        let r = rx.recv().await.ok().flatten();
        ticker.remove();
        toast.dismiss();
        let Some(d) = wd.upgrade() else { return };
        d.sorting.set(false);
        d.sync_editable();
        let Some((text, n)) = r else { return };
        let say = |text: &str| {
            if let Some(ed) = crate::fileio::the_editor() {
                ed.toast(text);
            }
        };
        if d.edits.get() != gen {
            say(crate::i18n::t("Sortieren abgebrochen – das Dokument wurde inzwischen geändert"));
            return;
        }
        // a result that can't go in is never dropped without a word
        if let Some(b) = d.edit_block() {
            say(&crate::tr!("Sortieren verworfen – {}", b.de()));
            return;
        }
        let t0 = std::time::Instant::now();
        let done = d.edit(Origin::Command, |buf| {
            let mut s = line_start(&d, a);
            let mut e = buf.iter_at_line(b + 1).filter(|i| i.line() == b + 1).unwrap_or_else(|| buf.end_iter());
            buf.delete(&mut s, &mut e);
            buf.insert(&mut s, &text);
        });
        if let Err(b) = &done {
            say(&crate::tr!("Sortieren verworfen – {}", b.de()));
        }
        if done.is_ok() && select && n > 0 {
            let s = line_start(&d, a);
            let e = line_end(&d, a + n as i32 - 1);
            d.buffer.select_range(&s, &e);
        }
        if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_TIMES").is_some() {
            eprintln!("kladde-debug: sort result put in {} ms", t0.elapsed().as_millis());
        }
    });
}

/// Paket F: with a rectangular selection the text of the selected columns is
/// the key – the whole lines are sorted by it (like Notepad++). One undo step;
/// every line keeps its own line ending. False when there was no rectangle.
pub fn sort_lines_by_column(view: &sourceview5::View, d: &Document, mode: SortMode) -> bool {
    if !crate::multicursor::has_rect(view) {
        return false;
    }
    let (ranges, _) = crate::multicursor::ranges(view, d);
    if ranges.len() < 2 {
        return false;
    }
    let buf = &d.buffer;
    let mut rows: Vec<(i32, String)> = ranges
        .iter()
        .map(|r| {
            let (a, b) = (r.anchor.min(r.cursor), r.anchor.max(r.cursor));
            let s = buf.iter_at_offset(a);
            (s.line(), buf.text(&s, &buf.iter_at_offset(b), true).to_string())
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    rows.dedup_by_key(|r| r.0);
    let (first, last) = (rows[0].0, rows[rows.len() - 1].0);
    if last - first + 1 != rows.len() as i32 {
        return false;
    }
    let old = lines(d, first, last);
    let keys: Vec<String> = rows.into_iter().map(|r| r.1).collect();
    let new = lineops::sort_keyed(&old, &keys, mode);
    crate::multicursor::clear(view);
    if new != old {
        replace_lines(d, first, last, &new, false);
    }
    true
}

pub fn remove_duplicates(d: &Document) -> usize {
    apply(d, lineops::remove_duplicates)
}

pub fn remove_consecutive_duplicates(d: &Document) -> usize {
    apply(d, lineops::remove_consecutive_duplicates)
}

pub fn remove_empty(d: &Document, blank: bool) -> usize {
    apply(d, |l| lineops::remove_empty(l, blank))
}

pub fn trim_trailing(d: &Document) {
    apply(d, lineops::trim_trailing);
}

pub fn trim_leading(d: &Document) {
    apply(d, lineops::trim_leading);
}

/// Blanks at both ends of every line (selection or whole document).
pub fn trim_both(d: &Document) {
    apply(d, crate::tools::trim_both);
}

/// Line breaks to blanks (selection or whole document).
pub fn eol_to_space(d: &Document) {
    apply(d, crate::tools::eol_to_space);
}

/// Lines trimmed, empty ones left out, joined with single blanks.
pub fn remove_unneeded_blanks(d: &Document) {
    apply(d, crate::tools::remove_unneeded_blanks);
}

/// "Alles zwischen passenden Klammern auswählen" (Ctrl+Alt+B).
pub fn select_between_brackets(d: &Document) -> bool {
    let chars: Vec<char> = d.text().chars().collect();
    let cur = crate::selection::cursor(d).offset() as usize;
    match crate::tools::between_brackets(&chars, cur) {
        Some((s, e)) => {
            d.buffer.select_range(&d.buffer.iter_at_offset(s as i32), &d.buffer.iter_at_offset(e as i32));
            true
        }
        None => false,
    }
}

pub fn tabs_to_spaces(d: &Document, width: u32) {
    apply(d, |l| lineops::tabs_to_spaces(l, width as usize));
}

/// Paket F: "Leerzeichen in Tabs (alle)".
pub fn spaces_to_tabs_all(d: &Document, width: u32) {
    apply(d, |l| lineops::spaces_to_tabs_all(l, width as usize));
}

pub fn spaces_to_tabs(d: &Document, width: u32) {
    apply(d, |l| lineops::spaces_to_tabs(l, width as usize));
}

pub fn duplicate(d: &Document) {
    let buf = &d.buffer;
    if let Some((s, e)) = crate::selection::selected_iters(d) {
        if s.line() == e.line() {
            let t = buf.text(&s, &e, true).to_string();
            let eo = e.offset();
            let _ = d.edit(Origin::Command, |buf| buf.insert(&mut buf.iter_at_offset(eo), &t));
            return;
        }
    }
    let (a, b) = line_range(d);
    // the lines exactly as they are (their own endings), after a new line break
    let text = buf.text(&line_start(d, a), &line_end(d, b), true).to_string();
    let nl = d.nl();
    let _ = d.edit(Origin::Command, |buf| buf.insert(&mut line_end(d, b), &format!("{nl}{text}")));
}

/// Deletes the selected lines; with `cut` they go to the clipboard first.
pub fn delete_lines(d: &Document, cut: bool) {
    let buf = &d.buffer;
    let (a, b) = line_range(d);
    let last = buf.line_count() - 1;
    if cut {
        let mut text = lines(d, a, b).join("\n");
        text.push('\n');
        if !d.can_edit() {
            return;
        }
        crate::cliphist::copy_text(&d.active_view(), &text);
    }
    let (so, eo) = if b < last {
        (line_start(d, a).offset(), line_start(d, b + 1).offset())
    } else if a > 0 {
        (line_end(d, a - 1).offset(), buf.end_iter().offset())
    } else {
        (0, buf.end_iter().offset())
    };
    let _ = d.edit(Origin::Command, |buf| buf.delete(&mut buf.iter_at_offset(so), &mut buf.iter_at_offset(eo)));
}

pub fn move_lines(d: &Document, up: bool) {
    let (a, b) = line_range(d);
    let last = d.buffer.line_count() - 1;
    let cur = crate::selection::cursor(d);
    let (cl, co) = (cur.line(), cur.line_offset());
    let had_sel = crate::selection::of(d).has_selection();
    if up {
        if a == 0 {
            return;
        }
        let mut ls = lines(d, a - 1, b);
        let first = ls.remove(0);
        ls.push(first);
        if !replace_lines(d, a - 1, b, &ls, false) {
            return;
        }
        if had_sel {
            d.buffer.select_range(&line_start(d, a - 1), &line_end(d, b - 1));
        } else {
            d.buffer.place_cursor(&d.iter_at(cl, co + 1));
        }
    } else {
        if b >= last {
            return;
        }
        let mut ls = lines(d, a, b + 1);
        let l = ls.pop().unwrap_or_default();
        ls.insert(0, l);
        if !replace_lines(d, a, b + 1, &ls, false) {
            return;
        }
        if had_sel {
            d.buffer.select_range(&line_start(d, a + 1), &line_end(d, b + 1));
        } else {
            d.buffer.place_cursor(&d.iter_at(cl + 2, co + 1));
        }
    }
}

/// Ctrl+T: swaps the current line with the one above.
pub fn transpose_line(d: &Document) {
    let cur = crate::selection::cursor(d);
    let (l, co) = (cur.line(), cur.line_offset());
    if l == 0 {
        return;
    }
    let ls = lines(d, l - 1, l);
    if replace_lines(d, l - 1, l, &[ls[1].clone(), ls[0].clone()], false) {
        d.buffer.place_cursor(&d.iter_at(l + 1, co + 1));
    }
}

/// Inserts an empty line above or below the cursor line and moves there.
pub fn insert_blank_line(d: &Document, above: bool) {
    let l = crate::selection::cursor(d).line();
    let _ = d.edit(Origin::Command, |buf| {
        if above {
            let mut at = line_start(d, l);
            buf.insert(&mut at, d.nl());
            buf.place_cursor(&line_start(d, l));
        } else {
            let mut at = line_end(d, l);
            buf.insert(&mut at, d.nl());
            buf.place_cursor(&line_start(d, l + 1));
        }
    });
}

/// Ctrl+I: splits the selected lines at the right margin column (at spaces).
pub fn split_lines(d: &Document, width: usize) {
    let width = width.max(10);
    let (a, b) = line_range(d);
    let old = lines(d, a, b);
    let mut out = Vec::new();
    for line in &old {
        let mut cur = String::new();
        for word in line.split(' ') {
            if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    if out != old {
        replace_lines(d, a, b, &out, false);
    }
}

pub fn join_lines(d: &Document) {
    let (a, mut b) = line_range(d);
    if a == b {
        b = (a + 1).min(d.buffer.line_count() - 1);
    }
    if a == b {
        return;
    }
    let ls = lines(d, a, b);
    replace_lines(d, a, b, &[lineops::join(&ls)], false);
}

pub fn selection_or_word(d: &Document) -> (gtk::TextIter, gtk::TextIter) {
    if let Some(r) = crate::selection::selected_iters(d) {
        return r;
    }
    let mut s = crate::selection::cursor(d);
    let mut e = s;
    if !s.starts_word() && (s.inside_word() || s.ends_word()) {
        s.backward_word_start();
    }
    if !e.ends_word() && e.inside_word() {
        e.forward_word_end();
    }
    (s, e)
}

pub fn change_case(d: &Document, mode: &str) {
    let (s, e) = selection_or_word(d);
    if s.offset() == e.offset() {
        return;
    }
    let t = d.buffer.text(&s, &e, true).to_string();
    let new = match mode {
        "upper" => t.to_uppercase(),
        "lower" => t.to_lowercase(),
        "sentence" => crate::tools::sentence_case(&t),
        "sentence-blend" => crate::tools::sentence_case_blend(&t),
        "invert" => crate::tools::invert_case(&t),
        "random" => crate::tools::random_case(&t, gtk::glib::monotonic_time() as u64 ^ 0x2545_F491_4F6C_DD1D),
        _ => lineops::proper_case(&t),
    };
    let (so, eo) = (s.offset(), e.offset());
    let buf = &d.buffer;
    let done = d.edit(Origin::Command, |buf| {
        let mut s = buf.iter_at_offset(so);
        buf.delete(&mut s, &mut buf.iter_at_offset(eo));
        buf.insert(&mut s, &new);
    });
    if done.is_err() {
        return;
    }
    let a = buf.iter_at_offset(so);
    let b = buf.iter_at_offset(so + new.chars().count() as i32);
    buf.select_range(&a, &b);
}

fn line_comment_prefix(d: &Document) -> Option<String> {
    // the language settings' own comment characters first (round 19)
    if let Some(c) = d.comment_override.borrow().clone() {
        return Some(c);
    }
    d.buffer.language().and_then(|l| l.metadata("line-comment-start")).map(|s| s.to_string())
}

/// Returns false when the language has no line comment syntax.
pub fn comment(d: &Document, mode: CommentMode) -> bool {
    let Some(prefix) = line_comment_prefix(d) else { return false };
    let (a, b) = line_range(d);
    let old = lines(d, a, b);
    let new = lineops::comment_lines(&old, &prefix, mode);
    if new != old {
        replace_lines(d, a, b, &new, a != b);
    }
    true
}

/// Ctrl+Shift+Q: block comment around the selection (or the current line).
pub fn block_comment(d: &Document) -> bool {
    let lang = d.buffer.language();
    let own = d.block_comment_override.borrow().clone();
    let (Some(start), Some(end)) = (
        own.as_ref().map(|o| o.0.clone()).or_else(|| lang.as_ref().and_then(|l| l.metadata("block-comment-start")).map(|x| x.to_string())),
        own.as_ref().map(|o| o.1.clone()).or_else(|| lang.as_ref().and_then(|l| l.metadata("block-comment-end")).map(|x| x.to_string())),
    ) else {
        return false;
    };
    let (s, e) = match crate::selection::selected_iters(d) {
        Some(r) => r,
        None => {
            let l = crate::selection::cursor(d).line();
            (line_start(d, l), line_end(d, l))
        }
    };
    let text = d.buffer.text(&s, &e, true).to_string();
    let new = lineops::block_comment(&text, &start, &end);
    let buf = &d.buffer;
    let (so, eo) = (s.offset(), e.offset());
    let done = d.edit(Origin::Command, |buf| {
        let mut s = buf.iter_at_offset(so);
        buf.delete(&mut s, &mut buf.iter_at_offset(eo));
        buf.insert(&mut s, &new);
    });
    if done.is_err() {
        return true;
    }
    buf.select_range(&buf.iter_at_offset(so), &buf.iter_at_offset(so + new.chars().count() as i32));
    true
}

/// Ctrl+B: jumps to the matching bracket.
pub fn goto_matching_brace(d: &Document) -> bool {
    let pairs = [('(', ')'), ('[', ']'), ('{', '}')];
    let cur = crate::selection::cursor(d);
    let mut at = cur;
    let mut ch = at.char();
    if !pairs.iter().any(|(o, c)| *o == ch || *c == ch) {
        // bracket just before the cursor?
        if at.backward_char() {
            ch = at.char();
        }
        if !pairs.iter().any(|(o, c)| *o == ch || *c == ch) {
            return false;
        }
    }
    let (open, close, forward) = match pairs.iter().find(|(o, c)| *o == ch || *c == ch) {
        Some((o, c)) if *o == ch => (*o, *c, true),
        Some((o, c)) => (*o, *c, false),
        None => return false,
    };
    let mut depth = 0i32;
    let mut it = at;
    loop {
        let c = it.char();
        if c == open {
            depth += if forward { 1 } else { -1 };
        } else if c == close {
            depth += if forward { -1 } else { 1 };
        }
        if depth == 0 {
            d.buffer.place_cursor(&it);
            d.scroll_to_cursor();
            return true;
        }
        let moved = if forward { it.forward_char() } else { it.backward_char() };
        if !moved {
            return false;
        }
    }
}

/// Whether GTK's text buffer accepts `text`: no NUL character (the buffer
/// rejects it – and a delete before it would lose text). Checked BEFORE any
/// deletion, so a refused text never changes the document.
pub fn check_insertable(text: &str) -> Result<(), String> {
    match text.find('\0') {
        Some(i) => Err(crate::tr!(
            "Das Ergebnis enthält ein Nullzeichen (NUL, an Stelle {}). Es kann nicht in den Text eingefügt werden – der Text bleibt unverändert.",
            text[..i].chars().count() + 1
        )),
        None => Ok(()),
    }
}

/// Replaces the selection (or inserts at the cursor); `origin` tells who asks.
/// Text with NUL characters is refused before anything changes.
pub fn insert_text_at_cursor(d: &Document, text: &str, origin: Origin) -> Result<(), crate::document::EditBlock> {
    if check_insertable(text).is_err() {
        return Ok(());
    }
    let r = crate::selection::of(d).primary();
    d.edit(origin, |buf| {
        let mut s = buf.iter_at_offset(r.start());
        buf.delete(&mut s, &mut buf.iter_at_offset(r.end()));
        buf.insert(&mut s, text);
        buf.place_cursor(&s);
    })
}

/// What the automatic bracket closing did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoClosed {
    /// inserted "()" with the cursor in between
    Pair(char, char),
    /// typed the closing character in front of the same one: cursor moved over it
    StepOver,
    /// put the pair around the selection
    Wrap(char, char),
    /// Backspace between an empty pair removed both
    BackspacePair,
}

/// Puts `open`/`close` around the selection (keeps the selection inside).
pub fn wrap_selection(d: &Document, open: char, close: char) {
    let buf = &d.buffer;
    let Some((s, e)) = crate::selection::selected_iters(d) else {
        let _ = d.edit(Origin::Command, |buf| buf.insert_at_cursor(&format!("{open}{close}")));
        return;
    };
    let (so, eo) = (s.offset(), e.offset());
    let done = d.edit(Origin::Command, |buf| {
        let mut at = buf.iter_at_offset(eo);
        buf.insert(&mut at, &close.to_string());
        let mut at = buf.iter_at_offset(so);
        buf.insert(&mut at, &open.to_string());
    });
    if done.is_err() {
        return;
    }
    buf.select_range(&buf.iter_at_offset(so + 1), &buf.iter_at_offset(eo + 1));
}

/// Automatic closing of brackets and quotes. Returns what was done, or None.
pub fn auto_close(d: &Document, key: gtk::gdk::Key) -> Option<AutoClosed> {
    const PAIRS: [(char, char); 5] = [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')];
    let buf = &d.buffer;
    let cur = crate::selection::cursor(d);
    let next = cur.char();
    let mut before = cur;
    let prev = if before.backward_char() { before.char() } else { '\0' };

    if key == gtk::gdk::Key::BackSpace {
        if !crate::selection::of(d).has_selection() && PAIRS.iter().any(|(o, c)| *o == prev && *c == next) {
            let so = before.offset();
            d.edit(Origin::Command, |buf| buf.delete(&mut buf.iter_at_offset(so), &mut buf.iter_at_offset(so + 2))).ok()?;
            return Some(AutoClosed::BackspacePair);
        }
        return None;
    }
    let ch = key.to_unicode()?;
    let &(open, close) = PAIRS.iter().find(|(o, c)| *o == ch || *c == ch)?;
    let has_sel = crate::selection::of(d).has_selection();
    if ch == close && next == close && !has_sel {
        let mut it = cur;
        it.forward_char();
        buf.place_cursor(&it);
        return Some(AutoClosed::StepOver);
    }
    if ch != open {
        return None;
    }
    if has_sel {
        wrap_selection(d, open, close);
        return Some(AutoClosed::Wrap(open, close));
    }

    // no pair for apostrophes in words (it's) or right after another quote
    if !crate::blockops::auto_pair_ok(prev, next, open, close) {
        return None;
    }
    d.edit(Origin::Command, |buf| buf.insert_at_cursor(&format!("{open}{close}"))).ok()?;
    let mut it = crate::selection::cursor(d);
    it.backward_char();
    buf.place_cursor(&it);
    Some(AutoClosed::Pair(open, close))
}
