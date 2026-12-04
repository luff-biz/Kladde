// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawn on Kladde++'s own layers of every text view (kview.rs), never text:
//! * indentation guides (Ansicht → „Einrückungshilfslinien“, like Notepad++
//!   "Show Indent Guide"): a thin line at every indentation step inside the
//!   leading whitespace; an empty line takes the smaller indentation of its
//!   neighbours. A wrapped line has its guides only in its first row (the
//!   following rows start at the margin), folded lines have none. Each view
//!   draws its own (also the clone in the other view).
//! * line endings as small symbols (CR LF / LF / CR / PS – the buffer holds the
//!   real ones), switched separately from spaces and tabs;
//! * a wrap symbol ↩ at the end of every row that a wrapped line continues after.
//! Colours come from the colour scheme ("draw-spaces"), else a grey.

use std::cell::Cell;

use gtk::prelude::*;
use sourceview5::prelude::*;

thread_local! {
    static GUIDES: Cell<bool> = const { Cell::new(true) };
    static EOL: Cell<bool> = const { Cell::new(false) };
    static WRAP: Cell<bool> = const { Cell::new(false) };
    /// Paket G: control characters and invisible Unicode characters as symbols
    static NONPRINT: Cell<bool> = const { Cell::new(false) };
    /// Paket F: further edge lines (columns) besides GtkSourceView's margin line
    static EDGES: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Paket G: "Nicht druckbare Zeichen" on/off.
pub fn set_nonprint(on: bool) {
    NONPRINT.with(|n| n.set(on));
}

const C0: [&str; 32] = [
    "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "BEL", "BS", "", "", "VT", "FF", "", "SO", "SI", "DLE", "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC", "FS", "GS", "RS", "US",
];
const C1: [&str; 32] = [
    "PAD", "HOP", "BPH", "NBH", "IND", "NEL", "SSA", "ESA", "HTS", "HTJ", "VTS", "PLD", "PLU", "RI", "SS2", "SS3", "DCS", "PU1", "PU2", "STS", "CCH", "MW", "SPA", "EPA", "SOS", "SGCI", "SCI", "CSI", "ST", "OSC", "PM", "APC",
];

/// Paket G: the symbol of a character that is not printed (None: a normal one;
/// tab, LF and CR have their own symbols).
pub fn nonprint_name(c: char) -> Option<&'static str> {
    let n = c as u32;
    match n {
        0x00..=0x1F => Some(C0[n as usize]).filter(|s| !s.is_empty()),
        0x7F => Some("DEL"),
        0x80..=0x9F => Some(C1[(n - 0x80) as usize]),
        0xAD => Some("SHY"),
        0x061C => Some("ALM"),
        0x180E => Some("MVS"),
        0x200B => Some("ZWSP"),
        0x200C => Some("ZWNJ"),
        0x200D => Some("ZWJ"),
        0x200E => Some("LRM"),
        0x200F => Some("RLM"),
        0x2028 => Some("LS"),
        0x2029 => Some("PS"),
        0x202A => Some("LRE"),
        0x202B => Some("RLE"),
        0x202C => Some("PDF"),
        0x202D => Some("LRO"),
        0x202E => Some("RLO"),
        0x2060 => Some("WJ"),
        0x2066 => Some("LRI"),
        0x2067 => Some("RLI"),
        0x2068 => Some("FSI"),
        0x2069 => Some("PDI"),
        0xFEFF => Some("BOM"),
        _ => None,
    }
}

/// Round 27: at most this many symbols per visible line, and in all – the
/// characters that turn the writing direction are drawn always, however
/// many others there are.
const SYMBOLS_PER_LINE: usize = 400;
const SYMBOLS_ALL: usize = 5000;

/// Paket G: (line, char offset in the line, symbol) of every such character
/// in the VISIBLE part of the visible lines (round 27: a long line is only
/// read where it is on screen – without wrapping the columns in view, with
/// wrapping the rows in view).
pub fn nonprint_symbols(view: &sourceview5::View) -> Vec<(i32, i32, &'static str)> {
    let buf = view.buffer();
    let vis = view.visible_rect();
    let (first, last) = visible_lines(view);
    let mut out = Vec::new();
    let mut others = 0usize;
    for l in first..=last {
        let Some(start) = buf.iter_at_line(l) else { continue };
        let (ly, lh) = view.line_yrange(&start);
        if lh <= 0 {
            continue;
        }
        let mut end = start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        let top = ly.max(vis.y());
        let bottom = (ly + lh).min(vis.y() + vis.height()) - 1;
        // from the left edge of the first visible row to the right edge of the last one
        let mut a = view.iter_at_location(vis.x(), top).filter(|i| i.line() == l).unwrap_or(start);
        let mut b = view.iter_at_location(vis.x() + vis.width(), bottom.max(top)).filter(|i| i.line() == l).unwrap_or(end);
        a.backward_char();
        if a.line() != l {
            a = start;
        }
        b.forward_chars(2);
        if b.line() != l || b.offset() > end.offset() {
            b = end;
            // the line break itself too (U+2029 ends a GTK line; NEL is a character)
            b.forward_char();
        }
        let base = a.line_offset();
        let text = buf.text(&a, &b, true);
        let mut here = 0usize;
        for (i, c) in text.chars().enumerate() {
            let Some(n) = nonprint_name(c) else { continue };
            let bidi = crate::workspace::is_bidi_control(c);
            if !bidi {
                if here >= SYMBOLS_PER_LINE || others >= SYMBOLS_ALL {
                    continue;
                }
                here += 1;
                others += 1;
            }
            out.push((l, base + i as i32, n));
        }
    }
    out
}

/// Paket F: the further edge columns (empty: none).
pub fn set_edges(cols: Vec<u32>) {
    EDGES.with(|e| *e.borrow_mut() = cols);
}

/// Paket F: "1, 80 120" → [80, 120] (1–1000, at most 10, sorted, no doubles).
pub fn parse_edges(text: &str) -> Vec<u32> {
    let mut v: Vec<u32> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter_map(|x| x.trim().parse().ok()).filter(|c| (1..=1000).contains(c)).collect();
    v.sort_unstable();
    v.dedup();
    v.truncate(10);
    v
}

/// Paket F: the further edge lines over the whole visible height.
fn draw_edges(view: &sourceview5::View, snapshot: &gtk::Snapshot) {
    let cols = EDGES.with(|e| e.borrow().clone());
    if cols.is_empty() {
        return;
    }
    let r = view.visible_rect();
    let c = colour(view);
    let cw = char_width(view);
    let x0 = view.iter_location(&view.buffer().start_iter()).x() as f64;
    for col in cols {
        let x = x0 + col as f64 * cw;
        snapshot.append_color(&c, &gtk::graphene::Rect::new(x.round() as f32, r.y() as f32, 1.0, r.height() as f32));
    }
}

/// The switches (set from the settings).
pub fn set(guides: bool, eol: bool, wrap: bool) {
    GUIDES.with(|g| g.set(guides));
    EOL.with(|g| g.set(eol));
    WRAP.with(|g| g.set(wrap));
}

/// The visual width of the leading whitespace (tabs to the next stop); None
/// for a line that is empty or only whitespace.
pub fn indent_cols(line: &str, tab: u32) -> Option<u32> {
    let mut col = 0u32;
    for c in line.chars() {
        match c {
            ' ' => col += 1,
            '\t' => col = (col / tab.max(1) + 1) * tab.max(1),
            '\r' | '\n' | '\u{2029}' => return None,
            _ => return Some(col),
        }
    }
    None
}

/// The guide columns of each line (`unit`: one indentation step). An empty
/// line takes min(previous, next) indentation of non-empty lines.
pub fn guides(lines: &[&str], tab: u32, unit: u32) -> Vec<Vec<u32>> {
    let unit = unit.max(1);
    let ind: Vec<Option<u32>> = lines.iter().map(|l| indent_cols(l, tab)).collect();
    let n = ind.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let cols = match ind[i] {
            Some(c) => c,
            None => {
                let prev = (0..i).rev().find_map(|j| ind[j]).unwrap_or(0);
                let next = (i + 1..n).find_map(|j| ind[j]).unwrap_or(0);
                prev.min(next)
            }
        };
        out.push((0..).map(|k| k * unit).take_while(|c| *c < cols).collect());
    }
    out
}

fn colour(view: &sourceview5::View) -> gtk::gdk::RGBA {
    let buf = view.buffer().downcast::<sourceview5::Buffer>().ok();
    let from_scheme = buf
        .and_then(|b| b.style_scheme())
        // Paket H: the indent guides' own style first
        .and_then(|s| s.style("kladde:guides").filter(|st| st.foreground().is_some()).or_else(|| s.style("draw-spaces")))
        .and_then(|st| st.foreground())
        .and_then(|c| gtk::gdk::RGBA::parse(c.as_str()).ok());
    from_scheme.unwrap_or_else(|| gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.6))
}

/// The visible buffer lines (first, last).
fn visible_lines(view: &sourceview5::View) -> (i32, i32) {
    let vis = view.visible_rect();
    let (a, _) = view.line_at_y(vis.y());
    let (b, _) = view.line_at_y(vis.y() + vis.height());
    (a.line(), b.line())
}

/// One guide segment per line: (line, guide columns, top y, height).
pub fn guide_segments(view: &sourceview5::View) -> Vec<(i32, Vec<u32>, i32, i32)> {
    let buf = view.buffer();
    let (first, last) = visible_lines(view);
    // some lines around the visible ones, for the indentation of empty lines
    let from = (first - 50).max(0);
    let to = (last + 50).min(buf.line_count() - 1);
    let mut texts: Vec<String> = Vec::new();
    for l in from..=to {
        let Some(s) = buf.iter_at_line(l) else { break };
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        // the leading part is enough (indentation)
        let t = buf.text(&s, &e, true).to_string();
        texts.push(t.chars().take(400).collect());
    }
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let tab = view.tab_width().max(1);
    let unit = if view.indent_width() > 0 { view.indent_width() as u32 } else { tab };
    let g = guides(&refs, tab, unit);
    let mut out = Vec::new();
    for l in first..=last {
        let idx = (l - from) as usize;
        let Some(cols) = g.get(idx) else { continue };
        if cols.is_empty() {
            continue;
        }
        let Some(start) = buf.iter_at_line(l) else { continue };
        let (y, h) = view.line_yrange(&start);
        if h <= 0 {
            continue; // folded away
        }
        // wrapped: only the first row (the next rows start at the margin)
        let mut row_end = start;
        view.forward_display_line_end(&mut row_end);
        let wrapped = row_end.line() == l && !row_end.ends_line();
        let height = if wrapped { view.iter_location(&start).height() } else { h };
        out.push((l, cols.clone(), y, height));
    }
    out
}

fn char_width(view: &sourceview5::View) -> f64 {
    crate::multicursor::cell_width(view)
}

/// Below the text: the indentation guides.
pub fn draw_below(view: &sourceview5::View, snapshot: &gtk::Snapshot) {
    draw_edges(view, snapshot);
    if !GUIDES.with(|g| g.get()) {
        return;
    }
    let segs = guide_segments(view);
    if segs.is_empty() {
        return;
    }
    let c = colour(view);
    let cw = char_width(view);
    let x0 = view.iter_location(&view.buffer().start_iter()).x() as f64 - (view.left_margin() as f64 - view.left_margin() as f64);
    for (_, cols, y, h) in segs {
        for col in cols {
            let x = x0 + col as f64 * cw;
            // a dotted line: short dashes
            let mut yy = y;
            while yy < y + h {
                let len = 2.min(y + h - yy);
                snapshot.append_color(&c, &gtk::graphene::Rect::new(x.round() as f32, yy as f32, 1.0, len as f32));
                yy += 4;
            }
        }
    }
}

/// The line ending at the end of buffer line `l` (None: the last line).
pub fn eol_name(buf: &gtk::TextBuffer, l: i32) -> Option<&'static str> {
    let mut e = buf.iter_at_line(l)?;
    if !e.ends_line() {
        e.forward_to_line_end();
    }
    let c = e.char();
    let mut n = e;
    n.forward_char();
    match c {
        '\r' if n.char() == '\n' => Some("CR LF"),
        '\r' => Some("CR"),
        '\n' => Some("LF"),
        '\u{2029}' => Some("PS"),
        _ => None,
    }
}

fn small_label(view: &sourceview5::View, snapshot: &gtk::Snapshot, text: &str, x: i32, y: i32, h: i32, fg: &gtk::gdk::RGBA, boxed: bool) {
    let layout = view.create_pango_layout(Some(text));
    let mut fd = view.pango_context().font_description().unwrap_or_default();
    let size = (fd.size() as f64 * 0.7) as i32;
    if size > 0 {
        fd.set_size(size);
    }
    layout.set_font_description(Some(&fd));
    let (lw, lh) = layout.pixel_size();
    let top = y + (h - lh).max(0) / 2;
    if boxed {
        let bg = gtk::gdk::RGBA::new(fg.red(), fg.green(), fg.blue(), 0.18);
        let r = gtk::graphene::Rect::new((x + 2) as f32, top as f32, (lw + 4) as f32, lh as f32);
        snapshot.append_color(&bg, &r);
    }
    snapshot.save();
    snapshot.translate(&gtk::graphene::Point::new((x + 4) as f32, top as f32));
    snapshot.append_layout(&layout, fg);
    snapshot.restore();
}

/// Above the text: line ending symbols and wrap symbols.
pub fn draw_above(view: &sourceview5::View, snapshot: &gtk::Snapshot) {
    // Paket G: control and invisible characters as boxed abbreviations
    if NONPRINT.with(|n| n.get()) {
        let buf = view.buffer();
        let fg = colour(view);
        for (l, i, name) in nonprint_symbols(view) {
            if let Some(it) = buf.iter_at_line_offset(l, i) {
                let r = view.iter_location(&it);
                small_label(view, snapshot, name, r.x(), r.y(), r.height(), &fg, true);
            }
        }
    }
    let (eol, wrap) = (EOL.with(|g| g.get()), WRAP.with(|g| g.get()) && view.wrap_mode() != gtk::WrapMode::None);
    if !eol && !wrap {
        return;
    }
    let buf = view.buffer();
    let fg = colour(view);
    let (first, last) = visible_lines(view);
    for l in first..=last {
        let Some(start) = buf.iter_at_line(l) else { continue };
        if view.line_yrange(&start).1 <= 0 {
            continue;
        }
        if wrap {
            let mut it = start;
            loop {
                if !view.forward_display_line_end(&mut it) || it.line() != l || it.ends_line() {
                    break;
                }
                let r = view.iter_location(&it);
                // inside the visible width (the row may end right at the edge)
                let vis = view.visible_rect();
                let x = r.x().min(vis.x() + vis.width() - 18);
                small_label(view, snapshot, "↩", x, r.y(), r.height(), &fg, false);
                if !view.forward_display_line(&mut it) {
                    break;
                }
            }
        }
        if eol {
            if let Some(name) = eol_name(&buf, l) {
                let mut e = start;
                if !e.ends_line() {
                    e.forward_to_line_end();
                }
                let r = view.iter_location(&e);
                small_label(view, snapshot, name, r.x(), r.y(), r.height(), &fg, true);
            }
        }
    }
}

/// (checks) the line ending symbols a view would draw: (line, name)
pub fn eol_symbols(view: &sourceview5::View) -> Vec<(i32, &'static str)> {
    let buf = view.buffer();
    let (first, last) = visible_lines(view);
    (first..=last).filter_map(|l| eol_name(&buf, l).map(|n| (l, n))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonprint_names() {
        assert_eq!(nonprint_name('\0'), Some("NUL"));
        assert_eq!(nonprint_name('\u{1b}'), Some("ESC"));
        assert_eq!(nonprint_name('\u{85}'), Some("NEL"));
        assert_eq!(nonprint_name('\u{202e}'), Some("RLO"));
        assert_eq!(nonprint_name('\u{2069}'), Some("PDI"));
        assert_eq!(nonprint_name('\u{feff}'), Some("BOM"));
        assert_eq!(nonprint_name('\u{200b}'), Some("ZWSP"));
        assert_eq!(nonprint_name('\u{2029}'), Some("PS"));
        for c in ['\t', '\n', '\r', 'a', 'ä', ' ', '\u{a0}'] {
            assert_eq!(nonprint_name(c), None, "{c:?}");
        }
    }

    #[test]
    fn guide_columns() {
        let lines = ["fn a() {", "    if x {", "        y();", "", "        z();", "    }", "\tt", "}"];
        let g = guides(&lines, 4, 4);
        assert_eq!(g[0], Vec::<u32>::new());
        assert_eq!(g[1], vec![0]);
        assert_eq!(g[2], vec![0, 4]);
        assert_eq!(g[3], vec![0, 4], "an empty line inside a block keeps its guides");
        assert_eq!(g[5], vec![0]);
        assert_eq!(g[6], vec![0], "a tab is one step");
        assert_eq!(g[7], Vec::<u32>::new());
        // tab width 8, steps of 2
        assert_eq!(guides(&["\t  x"], 8, 2)[0], vec![0, 2, 4, 6, 8]);
        assert_eq!(indent_cols("   ", 4), None);
    }
}
