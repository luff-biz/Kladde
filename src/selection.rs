// SPDX-License-Identifier: GPL-3.0-or-later
//! The selection as a list of ranges. Today the list holds exactly one range
//! (the buffer's selection or the cursor); multiple cursors and rectangular
//! selections will add more. Text operations ask this list instead of
//! `selection_bounds()`.

use gtk::prelude::*;

use crate::document::Document;

/// One range in character offsets; `anchor` stays, `cursor` moves. Like
/// Scintilla's virtual space, `vanchor`/`vcursor` are cells beyond the end
/// of a short line (column selection); 0 inside the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Range {
    pub anchor: i32,
    pub cursor: i32,
    pub vanchor: u32,
    pub vcursor: u32,
}

#[allow(dead_code)] // several ranges: multiple cursors (next step)
impl Range {
    pub fn caret(at: i32) -> Range {
        Range { anchor: at, cursor: at, ..Range::default() }
    }
    pub fn new(anchor: i32, cursor: i32) -> Range {
        Range { anchor, cursor, ..Range::default() }
    }
    pub fn start(&self) -> i32 {
        self.anchor.min(self.cursor)
    }
    pub fn end(&self) -> i32 {
        self.anchor.max(self.cursor)
    }
    pub fn is_empty(&self) -> bool {
        self.anchor == self.cursor
    }
}

/// Ranges sorted by start, never overlapping; one of them is the primary one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranges {
    ranges: Vec<Range>,
    primary: usize,
}

#[allow(dead_code)] // several ranges: multiple cursors (next step)
impl Ranges {
    pub fn single(r: Range) -> Ranges {
        Ranges { ranges: vec![r], primary: 0 }
    }

    /// Sorts the ranges and merges overlapping (or touching non-empty) ones;
    /// `primary` keeps pointing at the range that contains it.
    pub fn new(mut ranges: Vec<Range>, primary: usize) -> Ranges {
        if ranges.is_empty() {
            return Ranges::single(Range::caret(0));
        }
        let p = ranges[primary.min(ranges.len() - 1)];
        ranges.sort_by_key(|r| (r.start(), r.end()));
        let mut out: Vec<Range> = Vec::with_capacity(ranges.len());
        for r in ranges {
            match out.last_mut() {
                // overlapping ranges; a caret inside or at the edge of a range
                // (or the same caret twice) melts into it
                Some(last) if r.start() < last.end() || (r.start() == last.end() && (r.is_empty() || last.is_empty())) => {
                    let (s, e) = (last.start(), last.end().max(r.end()));
                    // the direction of the selected range wins over a caret's
                    let forward = if last.is_empty() { r.cursor >= r.anchor } else { last.cursor >= last.anchor };
                    *last = if forward { Range { anchor: s, cursor: e, ..Range::default() } } else { Range { anchor: e, cursor: s, ..Range::default() } };
                }
                _ => out.push(r),
            }
        }
        let primary = out.iter().position(|r| r.start() <= p.start() && p.end() <= r.end()).unwrap_or(0);
        Ranges { ranges: out, primary }
    }

    /// The ranges (sorted, merged) and the index of the primary one.
    pub fn into_parts(self) -> (Vec<Range>, usize) {
        (self.ranges, self.primary)
    }

    pub fn primary(&self) -> Range {
        self.ranges[self.primary]
    }
    pub fn len(&self) -> usize {
        self.ranges.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = &Range> {
        self.ranges.iter()
    }
    pub fn has_selection(&self) -> bool {
        self.ranges.iter().any(|r| !r.is_empty())
    }

    /// The lines every range touches, merged: (first, last), 0-based.
    /// `line_of(offset)` gives (line, offset is at a line start).
    pub fn line_spans(&self, line_of: impl Fn(i32) -> (i32, bool)) -> Vec<(i32, i32)> {
        let mut spans: Vec<(i32, i32)> = Vec::new();
        for r in &self.ranges {
            let (a, _) = line_of(r.start());
            let (mut b, at_start) = line_of(r.end());
            // a selection ending at the start of a line doesn't include that line
            if !r.is_empty() && at_start && b > a {
                b -= 1;
            }
            match spans.last_mut() {
                Some(last) if a <= last.1 + 1 && a >= last.0 => last.1 = last.1.max(b),
                _ => spans.push((a, b)),
            }
        }
        spans
    }
}

/// The ranges of a document (today: its one selection, or the cursor).
pub fn of(d: &Document) -> Ranges {
    let buf = &d.buffer;
    let ins = buf.iter_at_mark(&buf.get_insert()).offset();
    let bound = buf.iter_at_mark(&buf.selection_bound()).offset();
    Ranges::single(Range { anchor: bound, cursor: ins, ..Range::default() })
}

/// The primary cursor (where typing goes).
pub fn cursor(d: &Document) -> gtk::TextIter {
    d.buffer.iter_at_offset(of(d).primary().cursor)
}

/// The primary range as iterators (start, end).
pub fn primary_iters(d: &Document) -> (gtk::TextIter, gtk::TextIter) {
    let r = of(d).primary();
    (d.buffer.iter_at_offset(r.start()), d.buffer.iter_at_offset(r.end()))
}

/// The primary range when it isn't empty (what `selection_bounds()` gave).
pub fn selected_iters(d: &Document) -> Option<(gtk::TextIter, gtk::TextIter)> {
    let r = of(d).primary();
    (!r.is_empty()).then(|| (d.buffer.iter_at_offset(r.start()), d.buffer.iter_at_offset(r.end())))
}

/// First and last line of every range, merged.
pub fn line_spans(d: &Document) -> Vec<(i32, i32)> {
    let buf = &d.buffer;
    of(d).line_spans(|o| {
        let it = buf.iter_at_offset(o);
        (it.line(), it.starts_line())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// lines of "ab\ncd\nef\n": offsets 0..3 line 0, 3..6 line 1, 6..9 line 2, 9 line 3
    fn line_of(o: i32) -> (i32, bool) {
        (o / 3, o % 3 == 0)
    }

    #[test]
    fn one_range() {
        let r = Ranges::single(Range { anchor: 5, cursor: 1, ..Range::default() });
        assert_eq!((r.primary().start(), r.primary().end()), (1, 5));
        assert!(r.has_selection());
        assert_eq!(r.line_spans(line_of), vec![(0, 1)]);
        // ending at a line start: that line isn't included
        assert_eq!(Ranges::single(Range { anchor: 0, cursor: 6, ..Range::default() }).line_spans(line_of), vec![(0, 1)]);
        // a caret at a line start is its line
        assert_eq!(Ranges::single(Range::caret(6)).line_spans(line_of), vec![(2, 2)]);
        assert!(!Ranges::single(Range::caret(6)).has_selection());
    }

    #[test]
    fn several_ranges_are_sorted_and_merged() {
        let r = Ranges::new(
            vec![Range { anchor: 7, cursor: 8, ..Range::default() }, Range { anchor: 0, cursor: 2, ..Range::default() }, Range { anchor: 1, cursor: 4, ..Range::default() }],
            0,
        );
        assert_eq!(r.len(), 2);
        let v: Vec<(i32, i32)> = r.iter().map(|x| (x.start(), x.end())).collect();
        assert_eq!(v, vec![(0, 4), (7, 8)]);
        // the primary range is the one containing the former primary
        assert_eq!((r.primary().start(), r.primary().end()), (7, 8));
        // line spans of neighbouring lines merge
        assert_eq!(r.line_spans(line_of), vec![(0, 2)]);
        // carets on separate lines stay separate
        let c = Ranges::new(vec![Range::caret(0), Range::caret(7), Range::caret(1)], 1);
        assert_eq!(c.len(), 3);
        assert_eq!(c.line_spans(line_of), vec![(0, 0), (2, 2)]);
        assert_eq!(Ranges::new(vec![], 0).len(), 1);
    }

    #[test]
    fn carets_melt_into_ranges() {
        // a caret inside, at the start and at the end of a range
        for at in [2, 0, 4] {
            let r = Ranges::new(vec![Range { anchor: 4, cursor: 0, ..Range::default() }, Range::caret(at)], 1);
            assert_eq!(r.len(), 1, "caret at {at}");
            let only = r.primary();
            // the selected range keeps its direction
            assert_eq!((only.anchor, only.cursor), (4, 0));
        }
        // touching selected ranges stay two
        assert_eq!(Ranges::new(vec![Range { anchor: 0, cursor: 3, ..Range::default() }, Range { anchor: 3, cursor: 5, ..Range::default() }], 0).len(), 2);
        // the same caret twice is one
        assert_eq!(Ranges::new(vec![Range::caret(3), Range::caret(3)], 0).len(), 1);
    }
}
