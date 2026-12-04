// SPDX-License-Identifier: GPL-3.0-or-later
//! Column (rectangular) selection and multiple cursors – the parts that
//! don't need GTK, tested on their own:
//!
//! * a rectangle's row spans in visual cells (tabs, wide characters, short
//!   lines with virtual space),
//! * planning an edit at many cursors: the edits are applied from the back of
//!   the text to the front, the new cursor positions are computed from the
//!   front; duplicate cursors act once,
//! * applying many edits in one pass,
//! * copying (a block, several selections, whole lines) and pasting a block,
//! * the number series of the column editor.
//!
//! The editor measures rectangles in pixels (`multicursor.rs`); here the unit
//! is the visual cell of `columns.rs`.

use crate::columns::{char_at_column, clusters, visual_column};
use crate::selection::Range;

/// What a rectangle covers in one line: chars `start..end`, plus virtual
/// space (cells beyond the end of a short line) before the start and the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // cell model; the editor measures in pixels
pub struct RowSpan {
    pub start: usize,
    pub end: usize,
    pub vstart: u32,
    pub vend: u32,
}

/// The span of the cell columns `left..right` in `line` (rounded outwards to
/// whole graphemes: a tab or wide character that is partly inside counts).
#[cfg_attr(not(test), allow(dead_code))]
pub fn row_span(line: &str, left: u32, right: u32, tab: u32) -> RowSpan {
    let (left, right) = (left.min(right), left.max(right));
    let len = line.chars().take_while(|c| *c != '\n' && *c != '\r').count();
    let width = visual_column(&line.chars().take(len).collect::<String>(), tab);
    let (start, _) = char_at_column(line, left, tab);
    let (mut end, inside) = char_at_column(line, right, tab);
    if inside {
        if let Some((st, n, _)) = clusters(line).into_iter().find(|(st, _, _)| *st == end) {
            end = (st + n).min(len);
        }
    }
    RowSpan {
        start: start.min(len),
        end: end.min(len).max(start.min(len)),
        vstart: left.saturating_sub(width),
        vend: right.saturating_sub(width),
    }
}

/// One change: delete `del` chars at `pos`, then insert `ins`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub pos: usize,
    pub del: usize,
    pub ins: String,
}

/// What happens at every cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiOp {
    Insert(String),
    /// one text per cursor (in the order of the cursors given to `plan`)
    InsertEach(Vec<String>),
    Backspace,
    Delete,
    /// Ctrl+Backspace / Ctrl+Delete
    BackspaceWord,
    DeleteWord,
    /// an opening bracket: around a selection, or the pair at an empty cursor
    Wrap(char, char),
    /// one text per cursor with the cursor's place inside it (automatic
    /// brackets where only some cursors get a pair)
    InsertAt(Vec<(String, usize)>),
    /// Return: one text per cursor ("\n" + indentation), never preceded by
    /// spaces for virtual space (no trailing blanks)
    Newline(Vec<String>),
    /// overwrite mode: the text replaces the given number of characters
    /// after each empty cursor (one count per cursor, 0 at a line end);
    /// a selection is replaced as a whole
    Overwrite(String, Vec<usize>),
}

/// The pairs of the automatic brackets (as for one cursor in `textops`).
pub const PAIRS: [(char, char); 5] = [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')];

/// Whether typing `open` between `prev` and `next` makes a pair: only in
/// front of the end, blanks, closing brackets or , ; : – and a quote not
/// right after a letter/digit (it's) or another quote.
pub fn auto_pair_ok(prev: char, next: char, open: char, close: char) -> bool {
    let next_ok = next == '\0' || next.is_whitespace() || [')', ']', '}', ',', ';', ':'].contains(&next);
    let quote = open == close;
    next_ok && !(quote && (prev.is_alphanumeric() || prev == open))
}

/// Whether `prev` and `next` form an automatic pair (Backspace removes both).
pub fn is_pair(prev: char, next: char) -> bool {
    PAIRS.iter().any(|(o, c)| *o == prev && *c == next)
}

/// What the editor knows about one cursor for planning: its range and the
/// lengths (in chars) of the grapheme and of the word part before and after
/// the cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaretCtx {
    pub range: Range,
    pub prev_len: usize,
    pub next_len: usize,
    pub prev_word_len: usize,
    pub next_word_len: usize,
    /// length of the closing half of an automatic pair right after the
    /// cursor (Backspace between "(" and ")" removes both); 0 otherwise
    pub pair_next: usize,
}

/// Plans `op` at every cursor. Returns the edits (sorted from the back to
/// the front – apply them in this order) and the new cursors (in the text
/// after all edits, same order as `carets`).
///
/// Virtual space (`vanchor`/`vcursor`, cells beyond a short line's end):
/// text inserted at an empty cursor is preceded by spaces up to the LEFT
/// edge (`min(vanchor, vcursor)`); Backspace/Delete inside virtual space only
/// move the cursor, they never delete a real character. Cursors at the same
/// place act once; a cursor inside an earlier cursor's edit is dropped.
pub fn plan(carets: &[CaretCtx], op: &MultiOp) -> (Vec<Edit>, Vec<Range>) {
    let mut order: Vec<usize> = (0..carets.len()).collect();
    order.sort_by_key(|&i| (carets[i].range.start(), carets[i].range.end()));
    struct P {
        i: usize,
        edits: Vec<Edit>,
        // new anchor/cursor before shifting by earlier carets, and virtual cells
        anchor: usize,
        cursor: usize,
        v: u32,
    }
    let mut kept: Vec<P> = Vec::with_capacity(carets.len());
    let mut last_end: Option<usize> = None;
    let mut last_range: Option<(i32, i32)> = None;
    for (n, &i) in order.iter().enumerate() {
        let c = carets[i];
        let r = c.range;
        let (s, e) = (r.start() as usize, r.end() as usize);
        let empty = s == e;
        let vl = r.vanchor.min(r.vcursor);
        let vsel = empty && r.vanchor != r.vcursor;
        let v = if empty { r.vcursor } else { 0 };
        let text = match op {
            MultiOp::Insert(t) => Some(t.clone()),
            MultiOp::InsertEach(ts) => Some(ts.get(n).cloned().unwrap_or_default()),
            _ => None,
        };
        let del = |pos: usize, len: usize| Edit { pos, del: len, ins: String::new() };
        let p = match (op, text) {
            (MultiOp::InsertAt(ts), _) => {
                let (t, k) = ts.get(n).cloned().unwrap_or_default();
                if empty {
                    let pad = " ".repeat(vl as usize);
                    let at = s + vl as usize + k;
                    P { i, edits: vec![Edit { pos: s, del: 0, ins: format!("{pad}{t}") }], anchor: at, cursor: at, v: 0 }
                } else {
                    P { i, edits: vec![Edit { pos: s, del: e - s, ins: t }], anchor: s + k, cursor: s + k, v: 0 }
                }
            }
            (MultiOp::Overwrite(t, counts), _) => {
                if empty {
                    // virtual space: spaces up to the cursor, nothing to overwrite
                    let k = if vl > 0 { 0 } else { counts.get(n).copied().unwrap_or(0) };
                    let ins = format!("{}{t}", " ".repeat(vl as usize));
                    let at = s + ins.chars().count();
                    P { i, edits: vec![Edit { pos: s, del: k, ins }], anchor: at, cursor: at, v: 0 }
                } else {
                    let at = s + t.chars().count();
                    P { i, edits: vec![Edit { pos: s, del: e - s, ins: t.clone() }], anchor: at, cursor: at, v: 0 }
                }
            }
            (MultiOp::Newline(ts), _) => {
                // no spaces for virtual space before a line break
                let t = ts.get(n).cloned().unwrap_or_default();
                let at = s + t.chars().count();
                P { i, edits: vec![Edit { pos: s, del: e - s, ins: t }], anchor: at, cursor: at, v: 0 }
            }
            (_, Some(t)) if !empty => P { i, edits: vec![Edit { pos: s, del: e - s, ins: t.clone() }], anchor: s + t.chars().count(), cursor: s + t.chars().count(), v: 0 },
            (_, Some(t)) => {
                let ins = format!("{}{t}", " ".repeat(vl as usize));
                let at = s + ins.chars().count();
                P { i, edits: vec![Edit { pos: s, del: 0, ins }], anchor: at, cursor: at, v: 0 }
            }
            (MultiOp::Wrap(o, cl), _) if !empty => P {
                i,
                edits: vec![Edit { pos: s, del: 0, ins: o.to_string() }, Edit { pos: e, del: 0, ins: cl.to_string() }],
                anchor: if r.anchor <= r.cursor { s + 1 } else { e + 1 },
                cursor: if r.anchor <= r.cursor { e + 1 } else { s + 1 },
                v: 0,
            },
            (MultiOp::Wrap(o, cl), _) => {
                let ins = format!("{}{o}{cl}", " ".repeat(vl as usize));
                let at = s + vl as usize + 1;
                P { i, edits: vec![Edit { pos: s, del: 0, ins }], anchor: at, cursor: at, v: 0 }
            }
            (MultiOp::Backspace | MultiOp::Delete | MultiOp::BackspaceWord | MultiOp::DeleteWord, _) if !empty => {
                P { i, edits: vec![del(s, e - s)], anchor: s, cursor: s, v: 0 }
            }
            // a selection of virtual space only: back to its left edge
            (_, _) if vsel => P { i, edits: vec![], anchor: s, cursor: s, v: vl },
            (MultiOp::Backspace, _) if v > 0 => P { i, edits: vec![], anchor: s, cursor: s, v: v - 1 },
            (MultiOp::BackspaceWord, _) if v > 0 => P { i, edits: vec![], anchor: s, cursor: s, v: 0 },
            (MultiOp::Delete | MultiOp::DeleteWord, _) if v > 0 => P { i, edits: vec![], anchor: s, cursor: s, v },
            (MultiOp::Backspace, _) if c.pair_next > 0 => {
                let n = c.prev_len.min(s);
                P { i, edits: vec![del(s - n, n + c.pair_next)], anchor: s - n, cursor: s - n, v: 0 }
            }
            (MultiOp::Backspace | MultiOp::BackspaceWord, _) => {
                let n = if matches!(op, MultiOp::Backspace) { c.prev_len } else { c.prev_word_len }.min(s);
                P { i, edits: vec![del(s - n, n)], anchor: s - n, cursor: s - n, v: 0 }
            }
            (MultiOp::Delete | MultiOp::DeleteWord, _) => {
                let n = if matches!(op, MultiOp::Delete) { c.next_len } else { c.next_word_len };
                P { i, edits: vec![del(s, n)], anchor: s, cursor: s, v: 0 }
            }
            _ => P { i, edits: vec![], anchor: s, cursor: s, v: 0 },
        };
        // the same cursor twice acts once; a cursor inside an earlier edit is dropped
        if last_range == Some((r.start(), r.end())) {
            continue;
        }
        if let (Some(first), Some(le)) = (p.edits.first(), last_end) {
            if first.pos < le {
                // two deletions that overlap become one (Ctrl+Backspace at neighbours)
                let pure_delete = p.edits.len() == 1 && first.ins.is_empty();
                if let Some(prev) = kept.last_mut() {
                    if pure_delete && prev.edits.len() == 1 && prev.edits[0].ins.is_empty() {
                        let pe = &mut prev.edits[0];
                        let (lo, hi) = (pe.pos.min(first.pos), (pe.pos + pe.del).max(first.pos + first.del));
                        pe.pos = lo;
                        pe.del = hi - lo;
                        prev.anchor = lo;
                        prev.cursor = lo;
                        last_end = Some(hi);
                    }
                }
                continue;
            }
        }
        if let Some(last) = p.edits.last() {
            last_end = Some(last.pos + last.del);
        }
        last_range = Some((r.start(), r.end()));
        kept.push(p);
    }
    // new positions: shift by what all earlier kept carets changed
    let delta = |es: &[Edit]| es.iter().map(|e| e.ins.chars().count() as isize - e.del as isize).sum::<isize>();
    let mut new = vec![None; carets.len()];
    let mut shift: isize = 0;
    for p in &kept {
        let a = (p.anchor as isize + shift) as i32;
        let c = (p.cursor as isize + shift) as i32;
        new[p.i] = Some(Range { anchor: a, cursor: c, vanchor: p.v, vcursor: p.v });
        shift += delta(&p.edits);
    }
    // dropped cursors sit where the edits before them moved their start
    let new: Vec<Range> = (0..carets.len())
        .map(|i| {
            new[i].unwrap_or_else(|| {
                let start = carets[i].range.start() as usize;
                let before: isize =
                    kept.iter().flat_map(|p| p.edits.iter()).filter(|e| e.pos + e.del <= start).map(|e| e.ins.chars().count() as isize - e.del as isize).sum();
                Range::caret((start as isize + before).max(0) as i32)
            })
        })
        .collect();
    // from the back; at the same position the edit of the LATER cursor first
    // (an insertion applied later goes in front), so touching selections
    // wrapped with "(" become "(ab)(ab)", not "(ab()ab)"
    let mut seq: Vec<(usize, Edit)> =
        kept.into_iter().flat_map(|p| p.edits).filter(|e| e.del > 0 || !e.ins.is_empty()).enumerate().collect();
    seq.sort_by(|(ia, a), (ib, b)| b.pos.cmp(&a.pos).then(ib.cmp(ia)));
    (seq.into_iter().map(|(_, e)| e).collect(), new)
}

/// Applies edits (any order, not overlapping) to a string in ONE pass.
pub fn apply(text: &str, edits: &[Edit]) -> String {
    // ascending; edits at the same position in the reverse of their given
    // (back-to-front) order, i.e. in the order of the cursors
    let mut idx: Vec<(usize, &Edit)> = edits.iter().enumerate().collect();
    idx.sort_by(|(ia, a), (ib, b)| a.pos.cmp(&b.pos).then(ib.cmp(ia)));
    let sorted: Vec<&Edit> = idx.into_iter().map(|(_, e)| e).collect();
    // char index -> byte index, walked once
    let mut out = String::with_capacity(text.len() + edits.iter().map(|e| e.ins.len()).sum::<usize>());
    let mut chars = text.char_indices().peekable();
    let mut ci = 0usize; // current char index
    let mut copied_to = 0usize; // byte index copied so far
    let byte_at = |target: usize, ci: &mut usize, chars: &mut std::iter::Peekable<std::str::CharIndices>| -> usize {
        while *ci < target {
            if chars.next().is_none() {
                return text.len();
            }
            *ci += 1;
        }
        chars.peek().map(|(b, _)| *b).unwrap_or(text.len())
    };
    for e in sorted {
        let b = byte_at(e.pos, &mut ci, &mut chars);
        if b < copied_to {
            continue; // overlapping edit: ignored
        }
        out.push_str(&text[copied_to..b]);
        out.push_str(&e.ins);
        copied_to = byte_at(e.pos + e.del, &mut ci, &mut chars);
    }
    out.push_str(&text[copied_to..]);
    out
}

/// More edits than this are done as one replacement of the text between the
/// first and the last edit – but only when no bookmark, mark (Ctrl+M) or
/// fold lies in that span (a replacement would move them).
pub const SPAN_THRESHOLD: usize = 200;

pub fn use_span(edits: usize, marks_in_span: bool) -> bool {
    edits > SPAN_THRESHOLD && !marks_in_span
}

/// The leading whitespace of a line (Return at several cursors keeps it).
pub fn indent_of(line_before_cursor: &str) -> String {
    line_before_cursor.chars().take_while(|c| *c == ' ' || *c == '\t').collect()
}

/// The clipboard text of several ranges: a rectangle's rows each end with
/// "\n"; other selections are joined with "\n".
pub fn join_copy(parts: &[String], rect: bool) -> String {
    if rect {
        parts.iter().map(|p| format!("{p}\n")).collect()
    } else {
        parts.join("\n")
    }
}

/// Copy with only empty cursors: their whole lines (each once, each with
/// its line break), like Notepad++ copies the line without a selection.
pub fn whole_lines(lines: &[(i32, String)]) -> String {
    let mut v: Vec<&(i32, String)> = lines.iter().collect();
    v.sort_by_key(|(l, _)| *l);
    v.dedup_by_key(|(l, _)| *l);
    v.iter().map(|(_, t)| format!("{t}\n")).collect()
}

/// The text of a rectangle: every row's text, each followed by "\n".
#[cfg_attr(not(test), allow(dead_code))]
pub fn block_copy(lines: &[&str], rows: &[(usize, RowSpan)]) -> String {
    let parts: Vec<String> = rows
        .iter()
        .map(|(l, span)| {
            let line: Vec<char> = lines.get(*l).map(|s| s.chars().collect()).unwrap_or_default();
            line[span.start.min(line.len())..span.end.min(line.len())].iter().collect()
        })
        .collect();
    join_copy(&parts, true)
}

/// The rows of a block in the clipboard (a final line break doesn't make a
/// row; "\r\n" counts as one line break).
pub fn block_rows(text: &str) -> Vec<String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    let t = t.strip_suffix('\n').unwrap_or(&t);
    t.split('\n').map(String::from).collect()
}

/// Pastes `block` as a block: row i goes into line `first_line + i` at cell
/// column `col` (short lines are filled with spaces, missing lines are added
/// with only the spaces up to the column).
#[cfg_attr(not(test), allow(dead_code))]
pub fn block_paste(text: &str, first_line: usize, col: u32, block: &str, tab: u32) -> String {
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    for (i, row) in block_rows(block).iter().enumerate() {
        let l = first_line + i;
        while lines.len() <= l {
            lines.push(String::new());
        }
        let span = row_span(&lines[l], col, col, tab);
        let chars: Vec<char> = lines[l].chars().collect();
        let mut new: String = chars[..span.start].iter().collect();
        new.push_str(&" ".repeat(span.vstart as usize));
        new.push_str(row);
        new.extend(chars[span.start..].iter());
        lines[l] = new;
    }
    lines.join("\n")
}

/// Leading padding of the column editor's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leading {
    None,
    Zeros,
    Spaces,
}

/// `count` numbers for the column editor: `start`, `start+step` …, each one
/// `repeat` times, in `base` (10, 16, 8, 2), padded to the widest number.
pub fn number_series(count: usize, start: i64, step: i64, repeat: usize, base: u32, leading: Leading) -> Vec<String> {
    let repeat = repeat.max(1);
    let fmt = |n: i64| -> String {
        let (neg, a) = (n < 0, n.unsigned_abs());
        let digits = match base {
            16 => format!("{a:X}"),
            8 => format!("{a:o}"),
            2 => format!("{a:b}"),
            _ => a.to_string(),
        };
        if neg {
            format!("-{digits}")
        } else {
            digits
        }
    };
    let nums: Vec<String> = (0..count).map(|i| fmt(start + step * (i / repeat) as i64)).collect();
    let width = nums.iter().map(|s| s.chars().count()).max().unwrap_or(0);
    nums.into_iter()
        .map(|s| match leading {
            Leading::None => s,
            Leading::Spaces => format!("{s:>width$}"),
            Leading::Zeros => match s.strip_prefix('-') {
                Some(rest) => format!("-{rest:0>w$}", w = width - 1),
                None => format!("{s:0>width$}"),
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caret(at: i32) -> CaretCtx {
        CaretCtx { range: Range::caret(at), prev_len: 1, next_len: 1, prev_word_len: 1, next_word_len: 1, pair_next: 0 }
    }

    fn ctx(r: Range) -> CaretCtx {
        CaretCtx { range: r, prev_len: 1, next_len: 1, prev_word_len: 1, next_word_len: 1, pair_next: 0 }
    }

    #[test]
    fn rectangle_over_short_lines_and_tabs() {
        assert_eq!(row_span("abcdefg", 2, 5, 4), RowSpan { start: 2, end: 5, vstart: 0, vend: 0 });
        assert_eq!(row_span("ab", 2, 5, 4), RowSpan { start: 2, end: 2, vstart: 0, vend: 3 });
        assert_eq!(row_span("a", 3, 6, 4), RowSpan { start: 1, end: 1, vstart: 2, vend: 5 });
        assert_eq!(row_span("a\tb", 2, 5, 4), RowSpan { start: 1, end: 3, vstart: 0, vend: 0 });
        assert_eq!(row_span("a\tb", 2, 7, 4), RowSpan { start: 1, end: 3, vstart: 0, vend: 2 });
        assert_eq!(row_span("日本語", 1, 3, 4), RowSpan { start: 0, end: 2, vstart: 0, vend: 0 });
        assert_eq!(row_span("abcdefg", 5, 2, 4), row_span("abcdefg", 2, 5, 4));
    }

    #[test]
    fn overwrite_at_every_cursor() {
        // "abc\nabc", cursors at the start of both lines: X replaces the a's
        let text = "abc\nabc";
        let (edits, new) = plan(&[caret(0), caret(4)], &MultiOp::Overwrite("X".into(), vec![1, 1]));
        assert_eq!(apply(text, &edits), "Xbc\nXbc");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![1, 5]);
        // at a line end nothing is overwritten (count 0): the text is appended
        let (edits, _) = plan(&[caret(3), caret(7)], &MultiOp::Overwrite("X".into(), vec![0, 0]));
        assert_eq!(apply(text, &edits), "abcX\nabcX");
        // a selection is replaced as a whole
        let (edits, _) = plan(&[ctx(Range::new(0, 2)), caret(5)], &MultiOp::Overwrite("X".into(), vec![0, 1]));
        assert_eq!(apply(text, &edits), "Xc\naXc");
        // in virtual space: spaces up to the cursor, nothing replaced
        let v = ctx(Range { anchor: 3, cursor: 3, vanchor: 2, vcursor: 2 });
        let (edits, _) = plan(&[v], &MultiOp::Overwrite("X".into(), vec![0]));
        assert_eq!(apply(text, &edits), "abc  X\nabc");
    }

    #[test]
    fn edits_from_the_back() {
        let text = "ab\ncd\nef";
        let carets = [caret(1), caret(4), caret(7)];
        let (edits, new) = plan(&carets, &MultiOp::Insert("X".into()));
        assert!(edits.windows(2).all(|w| w[0].pos > w[1].pos), "back to front");
        assert_eq!(apply(text, &edits), "aXb\ncXd\neXf");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![2, 6, 10]);
        let (edits, new) = plan(&carets, &MultiOp::Backspace);
        assert_eq!(apply(text, &edits), "b\nd\nf");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![0, 2, 4]);
        let (edits, _) = plan(&carets, &MultiOp::Delete);
        assert_eq!(apply(text, &edits), "a\nc\ne");
        let sel = [ctx(Range::new(0, 2)), ctx(Range::new(5, 3))];
        let (edits, new) = plan(&sel, &MultiOp::Insert("Z".into()));
        assert_eq!(apply(text, &edits), "Z\nZ\nef");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![1, 3]);
        // one text per cursor
        let (edits, _) = plan(&carets, &MultiOp::InsertEach(vec!["1".into(), "2".into(), "3".into()]));
        assert_eq!(apply(text, &edits), "a1b\nc2d\ne3f");
    }

    #[test]
    fn virtual_space_pads_to_the_left_edge() {
        // a caret 3 cells after the end of "ab"
        let c = ctx(Range { anchor: 2, cursor: 2, vanchor: 3, vcursor: 3 });
        let (edits, new) = plan(&[c], &MultiOp::Insert("x".into()));
        assert_eq!(apply("ab", &edits), "ab   x");
        assert_eq!(new[0].cursor, 6);
        // Backspace in virtual space only moves back, never deletes "b"
        let (edits, new) = plan(&[c], &MultiOp::Backspace);
        assert!(edits.is_empty());
        assert_eq!((new[0].cursor, new[0].vcursor), (2, 2));
        // a rectangle row dragged forward in a short line: virtual 1..4
        let row = ctx(Range { anchor: 2, cursor: 2, vanchor: 1, vcursor: 4 });
        let (edits, _) = plan(&[row], &MultiOp::Insert("#".into()));
        assert_eq!(apply("ab", &edits), "ab #", "padded to the LEFT edge");
        // Delete / Backspace on virtual-only rows: back to the left edge, no text change
        for op in [MultiOp::Delete, MultiOp::Backspace] {
            let (edits, new) = plan(&[row], &op);
            assert!(edits.is_empty());
            assert_eq!(new[0].vcursor, 1);
        }
    }

    #[test]
    fn duplicate_and_overlapping_cursors() {
        // the same cursor twice types once
        let (edits, new) = plan(&[caret(1), caret(1)], &MultiOp::Insert("x".into()));
        assert_eq!(apply("ab", &edits), "axb");
        assert_eq!(new[0], new[1]);
        // neighbours: Backspace at both
        let (edits, new) = plan(&[caret(2), caret(3)], &MultiOp::Backspace);
        assert_eq!(apply("abc", &edits), "a");
        assert_eq!(new[0].cursor, new[1].cursor);
        assert_eq!(crate::selection::Ranges::new(new, 0).len(), 1);
    }

    #[test]
    fn wrap_and_words() {
        // an opening bracket around selections (they stay selected inside)
        let sel = [ctx(Range::new(0, 2)), ctx(Range::new(5, 3))];
        let (edits, new) = plan(&sel, &MultiOp::Wrap('(', ')'));
        assert_eq!(apply("ab\ncd\nef", &edits), "(ab)\n(cd)\nef");
        assert_eq!((new[0].anchor, new[0].cursor), (1, 3));
        assert_eq!((new[1].anchor, new[1].cursor), (8, 6), "backward selection stays backward");
        // at empty cursors: the pair with the cursor inside
        let (edits, new) = plan(&[caret(1), caret(4)], &MultiOp::Wrap('[', ']'));
        assert_eq!(apply("ab\ncd", &edits), "a[]b\nc[]d");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![2, 7]);
        // word-wise Backspace / Delete
        let w = CaretCtx { range: Range::caret(7), prev_len: 1, next_len: 1, prev_word_len: 3, next_word_len: 4, pair_next: 0 };
        let (edits, _) = plan(&[w], &MultiOp::BackspaceWord);
        assert_eq!(apply("one two three", &edits), "one  three");
        let (edits, _) = plan(&[w], &MultiOp::DeleteWord);
        assert_eq!(apply("one two three", &edits), "one twoee");
    }

    #[test]
    fn touching_selections_are_wrapped_separately() {
        // "abab", both "ab" selected, "(" typed
        let sel = [ctx(Range::new(0, 2)), ctx(Range::new(2, 4))];
        let (edits, new) = plan(&sel, &MultiOp::Wrap('(', ')'));
        assert_eq!(apply("abab", &edits), "(ab)(ab)");
        assert_eq!((new[0].anchor, new[0].cursor), (1, 3));
        assert_eq!((new[1].anchor, new[1].cursor), (5, 7));
        // applied one by one from the back (as the editor does) gives the same
        let mut t: Vec<char> = "abab".chars().collect();
        for e in &edits {
            t.splice(e.pos..e.pos + e.del, e.ins.chars());
        }
        assert_eq!(t.into_iter().collect::<String>(), "(ab)(ab)");
    }

    #[test]
    fn automatic_brackets_follow_the_single_cursor_rules() {
        assert!(auto_pair_ok(' ', '\0', '(', ')'));
        assert!(auto_pair_ok('x', ')', '[', ']'));
        assert!(!auto_pair_ok(' ', 'x', '(', ')'), "not in front of a word");
        assert!(!auto_pair_ok('t', ' ', '\'', '\''), "it's: no pair after a letter");
        assert!(!auto_pair_ok('"', ' ', '"', '"'), "not right after a quote");
        assert!(is_pair('(', ')') && is_pair('"', '"') && !is_pair('(', ']'));
        // cursors where only some get a pair: one text each, cursor inside
        let carets = [caret(1), caret(4)];
        let (edits, new) = plan(&carets, &MultiOp::InsertAt(vec![("()".into(), 1), ("(".into(), 1)]));
        assert_eq!(apply("ab
cd", &edits), "a()b
c(d");
        assert_eq!(new.iter().map(|r| r.cursor).collect::<Vec<_>>(), vec![2, 7]);
        // Backspace between a pair removes both
        let pair = CaretCtx { range: Range::caret(2), prev_len: 1, next_len: 1, prev_word_len: 1, next_word_len: 1, pair_next: 1 };
        let (edits, new) = plan(&[pair], &MultiOp::Backspace);
        assert_eq!(apply("a()b", &edits), "ab");
        assert_eq!(new[0].cursor, 1);
    }

    #[test]
    fn overlapping_word_deletions_are_united() {
        // "abc", cursors at 2 and 3, Ctrl+Backspace: everything goes
        let a = CaretCtx { range: Range::caret(2), prev_len: 1, next_len: 1, prev_word_len: 2, next_word_len: 1, pair_next: 0 };
        let b = CaretCtx { range: Range::caret(3), prev_len: 1, next_len: 0, prev_word_len: 3, next_word_len: 0, pair_next: 0 };
        let (edits, new) = plan(&[a, b], &MultiOp::BackspaceWord);
        assert_eq!(apply("abc", &edits), "");
        assert_eq!((new[0].cursor, new[1].cursor), (0, 0));
    }

    #[test]
    fn return_has_no_trailing_blanks_in_virtual_space() {
        let c = ctx(Range { anchor: 2, cursor: 2, vanchor: 3, vcursor: 3 });
        let (edits, new) = plan(&[c], &MultiOp::Newline(vec!["\n  ".into()]));
        assert_eq!(apply("ab", &edits), "ab\n  ");
        assert_eq!(new[0].cursor, 5);
    }

    #[test]
    fn apply_is_one_pass() {
        // 2 MB, 10 000 edits: fast (the old way copied the text per edit)
        let text = "abcdefghij\n".repeat(200_000);
        let edits: Vec<Edit> = (0..10_000).map(|i| Edit { pos: i * 200, del: 1, ins: "XY".into() }).collect();
        let t = std::time::Instant::now();
        let out = apply(&text, &edits);
        assert!(t.elapsed().as_secs_f64() < 1.0, "{:?}", t.elapsed());
        assert_eq!(out.chars().count(), text.chars().count() + 10_000);
        assert!(out.starts_with("XYbcdefghij\n"));
        // unicode and an edit at the very end
        assert_eq!(apply("äöü", &[Edit { pos: 3, del: 0, ins: "!".into() }, Edit { pos: 1, del: 1, ins: "o".into() }]), "äoü!");
        assert!(use_span(201, false) && !use_span(201, true) && !use_span(200, false));
    }

    #[test]
    fn copy_texts() {
        assert_eq!(join_copy(&["a".into(), "b".into()], false), "a\nb");
        assert_eq!(join_copy(&["a".into(), "".into()], true), "a\n\n");
        // empty cursors: whole lines, each once
        assert_eq!(whole_lines(&[(2, "c".into()), (0, "a".into()), (2, "c".into())]), "a\nc\n");
        assert_eq!(indent_of("    \tx = 1"), "    \t");
    }

    #[test]
    fn block_copy_and_paste() {
        let lines = ["abcdef", "ab", "a\tbcd"];
        let rows: Vec<(usize, RowSpan)> = (0..3).map(|l| (l, row_span(lines[l], 1, 3, 4))).collect();
        let block = block_copy(&lines, &rows);
        assert_eq!(block, "bc\nb\n\t\n");
        assert_eq!(block_rows(&block), vec!["bc", "b", "\t"]);
        let out = block_paste("0123456\nxy", 0, 4, "AB\nCD\nEF\n", 4);
        assert_eq!(out, "0123AB456\nxy  CD\n    EF");
        assert_eq!(block_rows("a\r\nb\r\n"), vec!["a", "b"]);
    }

    #[test]
    fn column_editor_numbers() {
        assert_eq!(number_series(4, 1, 1, 1, 10, Leading::None), vec!["1", "2", "3", "4"]);
        assert_eq!(number_series(4, 8, 1, 1, 10, Leading::Zeros), vec!["08", "09", "10", "11"]);
        assert_eq!(number_series(3, 9, 1, 1, 10, Leading::Spaces), vec![" 9", "10", "11"]);
        assert_eq!(number_series(5, 0, 10, 2, 10, Leading::None), vec!["0", "0", "10", "10", "20"]);
        assert_eq!(number_series(3, 14, 1, 1, 16, Leading::Zeros), vec!["0E", "0F", "10"]);
        assert_eq!(number_series(3, 6, 1, 1, 8, Leading::None), vec!["6", "7", "10"]);
        assert_eq!(number_series(3, 1, 1, 1, 2, Leading::Zeros), vec!["01", "10", "11"]);
        assert_eq!(number_series(3, -1, 1, 1, 10, Leading::Zeros), vec!["-1", "00", "01"]);
    }
}
