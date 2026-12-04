// SPDX-License-Identifier: GPL-3.0-or-later
//! Export like the classic NppExport plugin (Paket G): Datei → Exportieren
//! als HTML / RTF and Bearbeiten → „Als HTML kopieren“ / „Als RTF kopieren“
//! (the clipboard gets text/html or text/rtf plus plain text). The colours
//! come from the syntax highlighting of the current colour scheme, the font
//! from the settings; line numbers optional. HTML is UTF-8 and escaped; RTF
//! writes every non-ASCII character as \uN.
//!
//! Round 27: the highlighting is read in time slices (at most ~8 ms per
//! turn of the main loop, counted in characters – a 1 MB line too), the
//! styles are interned (a piece of text keeps a number, not its colours as
//! text), and the pieces go through a small bounded channel to a worker
//! thread that writes them out at once – memory stays small for any size.
//! The file is written through GIO's replace (atomic, like saving a
//! document: a link is followed to its target, the permissions stay). The
//! source file and files open in Kladde++ are never export targets; very big
//! documents ask first.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    /// "#rrggbb"
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub title: String,
    pub font: String,
    pub size_pt: f64,
    pub fg: String,
    pub bg: String,
    pub line_numbers: bool,
    /// the number of the first line (a selection may start later)
    pub first_line: usize,
}

/// Documents bigger than this (characters) ask before they are exported.
pub const ASK_CHARS: i32 = 20_000_000;
/// "Als … kopieren" holds the whole result in memory (the clipboard needs
/// it): at most this many characters.
pub const COPY_MAX_CHARS: i32 = 20_000_000;

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\r' => {}
            // NUL has no character reference in HTML: the replacement character
            '\0' => out.push('\u{FFFD}'),
            c if c.is_control() && c != '\n' && c != '\t' => out.push_str(&format!("&#x{:X};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn css(st: &Style) -> String {
    let mut v = Vec::new();
    if let Some(c) = &st.fg {
        v.push(format!("color:{c}"));
    }
    if let Some(c) = &st.bg {
        v.push(format!("background:{c}"));
    }
    if st.bold {
        v.push("font-weight:bold".into());
    }
    if st.italic {
        v.push("font-style:italic".into());
    }
    if st.underline {
        v.push("text-decoration:underline".into());
    }
    v.join(";")
}

/// RTF text: \ { } escaped, every non-ASCII character as \uN? (UTF-16, signed).
pub fn rtf_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\t' => out.push_str("\\tab "),
            '\r' => {}
            '\n' => out.push_str("\\par\n"),
            c if (c as u32) < 0x20 => {}
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{}?", *u as i16));
                }
            }
        }
    }
    out
}

fn rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    (p(0), p(2), p(4))
}

/// Round 27: writes the pieces of a document as HTML or RTF, one piece after
/// the other (nothing of the whole is kept). Line breaks: LF, CRLF and CR
/// alone (a CRLF split between two pieces too).
pub struct Writer {
    rtf: bool,
    o: Opts,
    width: usize,
    line: usize,
    /// per style number: the HTML css / the RTF format
    look: Vec<String>,
    /// RTF: the colour table (filled as colours come)
    colours: Vec<String>,
    /// the last character written was a CR (its LF is no second break)
    cr: bool,
}

impl Writer {
    /// `lines`: how many lines the range has (for the width of the numbers).
    pub fn new(rtf: bool, o: Opts, lines: usize) -> Writer {
        let width = (o.first_line + lines).to_string().len();
        let colours = vec![o.fg.clone(), o.bg.clone(), "#888888".into()];
        Writer { rtf, line: o.first_line, o, width, look: Vec::new(), colours, cr: false }
    }

    fn colour(&mut self, c: &str) -> usize {
        match self.colours.iter().position(|x| x == c) {
            Some(i) => i + 1,
            None => {
                self.colours.push(c.to_string());
                self.colours.len()
            }
        }
    }

    /// A new style gets the next number.
    pub fn add_style(&mut self, st: &Style) {
        let look = if self.rtf {
            let mut fmt = String::new();
            if let Some(c) = &st.fg {
                let k = self.colour(c);
                fmt.push_str(&format!("\\cf{k}"));
            }
            if let Some(c) = &st.bg {
                let k = self.colour(c);
                fmt.push_str(&format!("\\highlight{k}"));
            }
            if st.bold {
                fmt.push_str("\\b");
            }
            if st.italic {
                fmt.push_str("\\i");
            }
            if st.underline {
                fmt.push_str("\\ul");
            }
            fmt
        } else {
            css(st)
        };
        self.look.push(look);
    }

    fn number(&self, out: &mut dyn Write) -> std::io::Result<()> {
        if !self.o.line_numbers {
            return Ok(());
        }
        let w = self.width;
        if self.rtf {
            write!(out, "{{\\cf3 {:>w$} }}", self.line)
        } else {
            write!(out, "<span style=\"color:#888;user-select:none\">{:>w$} </span>", self.line)
        }
    }

    /// The start of the body (the first line number).
    pub fn begin(&mut self, out: &mut dyn Write) -> std::io::Result<()> {
        self.number(out)
    }

    fn part(&self, out: &mut dyn Write, text: &str, style: usize) -> std::io::Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let look = self.look.get(style).map(String::as_str).unwrap_or("");
        match (self.rtf, look.is_empty()) {
            (false, true) => out.write_all(html_escape(text).as_bytes()),
            (false, false) => write!(out, "<span style=\"{look}\">{}</span>", html_escape(text)),
            (true, true) => out.write_all(rtf_escape(text).as_bytes()),
            (true, false) => write!(out, "{{{look} {}}}", rtf_escape(text)),
        }
    }

    fn newline(&mut self, out: &mut dyn Write) -> std::io::Result<()> {
        out.write_all(if self.rtf { b"\\par\n" } else { b"\n" })?;
        self.line += 1;
        self.number(out)
    }

    /// A piece of text in style `style` (its number from `add_style`).
    pub fn piece(&mut self, out: &mut dyn Write, text: &str, style: usize) -> std::io::Result<()> {
        let mut start = 0;
        for (i, c) in text.char_indices() {
            match c {
                '\n' if self.cr => {
                    self.cr = false;
                    start = i + 1;
                }
                '\n' | '\r' => {
                    self.part(out, &text[start..i], style)?;
                    self.newline(out)?;
                    self.cr = c == '\r';
                    start = i + 1;
                }
                _ => self.cr = false,
            }
        }
        self.part(out, &text[start..], style)
    }

    /// What comes before the body (the RTF colour table is complete only now).
    pub fn header(&self, fragment: bool) -> String {
        let o = &self.o;
        if self.rtf {
            let mut h = String::new();
            h.push_str("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1\n");
            h.push_str(&format!("{{\\fonttbl{{\\f0\\fmodern {};}}}}\n", rtf_escape(&o.font)));
            h.push_str("{\\colortbl;");
            for c in &self.colours {
                let (r, g, b) = rgb(c);
                h.push_str(&format!("\\red{r}\\green{g}\\blue{b};"));
            }
            h.push_str("}\n");
            h.push_str(&format!("\\f0\\fs{}\\cf1\\cb2\\highlight2 ", (o.size_pt * 2.0).round() as i64));
            return h;
        }
        let pre = format!(
            "<pre style=\"font-family:'{}',monospace;font-size:{}pt;color:{};background:{};padding:8px\">",
            html_escape(&o.font).replace('\'', ""),
            o.size_pt,
            o.fg,
            o.bg
        );
        if fragment {
            return format!("<meta charset=\"utf-8\">{pre}");
        }
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"generator\" content=\"Kladde++\">\n<title>{}</title>\n</head>\n<body style=\"margin:0;background:{}\">\n{pre}",
            html_escape(&o.title),
            o.bg
        )
    }

    pub fn footer(&self, fragment: bool) -> &'static str {
        match (self.rtf, fragment) {
            (true, _) => "\n}\n",
            (false, true) => "</pre>",
            (false, false) => "</pre>\n</body>\n</html>\n",
        }
    }
}

/// How many lines the texts make (LF, CRLF, CR).
#[cfg_attr(not(test), allow(dead_code))]
fn count_lines<'a>(texts: impl Iterator<Item = &'a str>) -> usize {
    let mut n = 1;
    let mut cr = false;
    for t in texts {
        for c in t.chars() {
            match c {
                '\n' if cr => cr = false,
                '\n' => n += 1,
                '\r' => {
                    n += 1;
                    cr = true;
                }
                _ => cr = false,
            }
        }
    }
    n
}

#[cfg_attr(not(test), allow(dead_code))]
fn whole(segs: &[(String, Style)], o: &Opts, rtf: bool, fragment: bool) -> String {
    let mut w = Writer::new(rtf, o.clone(), count_lines(segs.iter().map(|(t, _)| t.as_str())));
    let mut table: HashMap<&Style, usize> = HashMap::new();
    let mut body: Vec<u8> = Vec::new();
    let _ = w.begin(&mut body);
    for (t, st) in segs {
        let k = match table.get(st) {
            Some(k) => *k,
            None => {
                w.add_style(st);
                let k = table.len();
                table.insert(st, k);
                k
            }
        };
        let _ = w.piece(&mut body, t, k);
    }
    let mut out = w.header(fragment);
    out.push_str(&String::from_utf8_lossy(&body));
    out.push_str(w.footer(fragment));
    out
}

/// The pieces as one HTML page (or, with `fragment`, only the <pre> for the clipboard).
#[cfg_attr(not(test), allow(dead_code))]
pub fn html(segs: &[(String, Style)], o: &Opts, fragment: bool) -> String {
    whole(segs, o, false, fragment)
}

/// The pieces as an RTF document.
#[cfg_attr(not(test), allow(dead_code))]
pub fn rtf(segs: &[(String, Style)], o: &Opts) -> String {
    whole(segs, o, true, false)
}

// ---------------------------------------------------------------------------
// reading the highlighting of a document
// ---------------------------------------------------------------------------

fn hex(c: &gdk::RGBA) -> String {
    format!("#{:02x}{:02x}{:02x}", (c.red() * 255.0).round() as u8, (c.green() * 255.0).round() as u8, (c.blue() * 255.0).round() as u8)
}

/// The style at `it` from the highlighting tags (Kladde++'s own marks left out).
fn style_at(it: &gtk::TextIter, skip: &[gtk::TextTag]) -> Style {
    let mut st = Style::default();
    for t in it.tags() {
        if skip.contains(&t) || t.name().is_some_and(|n| n.starts_with("kladde")) {
            continue;
        }
        if t.is_foreground_set() {
            if let Some(c) = t.foreground_rgba() {
                st.fg = Some(hex(&c));
            }
        }
        if t.is_background_set() {
            if let Some(c) = t.background_rgba() {
                st.bg = Some(hex(&c));
            }
        }
        if t.is_weight_set() {
            st.bold = t.weight() >= 600;
        }
        if t.is_style_set() {
            st.italic = t.style() != gtk::pango::Style::Normal;
        }
        if t.is_underline_set() {
            st.underline = t.underline() != gtk::pango::Underline::None;
        }
    }
    st
}

/// A part of the document: its text and its runs (bytes, style number); the
/// styles new in it come along (the receiver numbers them in order).
#[derive(Default)]
pub struct Chunk {
    pub text: String,
    pub runs: Vec<(usize, usize)>,
    pub new_styles: Vec<Style>,
}

/// Reads the highlighting between `a` and `b` (char offsets) into `chunk`,
/// with the styles numbered in `table`.
pub(crate) fn read_into(buf: &sourceview5::Buffer, a: i32, b: i32, skip: &[gtk::TextTag], table: &mut HashMap<Style, usize>, chunk: &mut Chunk) {
    // Issue #9: the highlighted pair of brackets at the cursor (GtkSourceView's own
    // tag, in the scheme's "bracket-match" colours, updated after a cursor move) is no
    // colour of the text – off while reading, so it never comes into an export
    let brackets = buf.is_highlight_matching_brackets();
    if brackets {
        buf.set_highlight_matching_brackets(false);
    }
    read_into_inner(buf, a, b, skip, table, chunk);
    if brackets {
        buf.set_highlight_matching_brackets(true);
    }
}

fn read_into_inner(buf: &sourceview5::Buffer, a: i32, b: i32, skip: &[gtk::TextTag], table: &mut HashMap<Style, usize>, chunk: &mut Chunk) {
    let (s, e) = (buf.iter_at_offset(a), buf.iter_at_offset(b));
    buf.ensure_highlight(&s, &e);
    let mut it = s;
    while it.offset() < b {
        let mut next = it;
        if !next.forward_to_tag_toggle(None::<&gtk::TextTag>) || next.offset() > b {
            next = e;
        }
        let st = style_at(&it, skip);
        let k = match table.get(&st) {
            Some(k) => *k,
            None => {
                let k = table.len();
                table.insert(st.clone(), k);
                chunk.new_styles.push(st);
                k
            }
        };
        let text = buf.slice(&it, &next, true);
        match chunk.runs.last_mut() {
            Some((len, k0)) if *k0 == k => *len += text.len(),
            _ => chunk.runs.push((text.len(), k)),
        }
        chunk.text.push_str(&text);
        if next.offset() <= it.offset() {
            break;
        }
        it = next;
    }
}

/// Font, size and the scheme's text colours for the export.
pub(crate) fn opts(ed: &Editor, d: &Document, first_line: usize) -> Opts {
    let s = ed.settings.borrow();
    let desc = gtk::pango::FontDescription::from_string(&s.font);
    let scheme = d.buffer.style_scheme();
    let text = scheme.as_ref().and_then(|sc| sc.style("text"));
    let col = |p: &str| text.as_ref().and_then(|t| t.property::<Option<String>>(p)).and_then(|c| gdk::RGBA::parse(c.as_str()).ok()).map(|c| hex(&c));
    Opts {
        title: d.title(),
        font: desc.family().map(|f| f.to_string()).unwrap_or_else(|| "monospace".into()),
        size_pt: crate::panels::font_size(&s.font),
        fg: col("foreground").unwrap_or_else(|| "#000000".into()),
        bg: col("background").unwrap_or_else(|| "#ffffff".into()),
        line_numbers: s.export_line_numbers,
        first_line,
    }
}

type Put = Box<dyn FnMut(Chunk) -> Result<(), Chunk>>;

/// Lines longer than this go into the colour buffer in pieces of at most
/// this many characters (round 30, Korrekturrunde K, 3 – before, such a line
/// was left out of it, and the lines after it got wrong colours).
pub const LONG_LINE: i32 = 20_000;

/// How many characters of `s` make the next piece of a long line: at most
/// `max`, ending after a blank (or another sign that is no part of a word) in
/// its second half when there is one – a word is never cut in two.
pub(crate) fn piece_cut(s: &str, max: usize) -> usize {
    let chars: Vec<char> = s.chars().take(max + 1).collect();
    if chars.len() <= max {
        return chars.len();
    }
    let half = max / 2;
    if let Some(i) = (half..max).rev().find(|i| chars[*i].is_whitespace()) {
        return i + 1;
    }
    if let Some(i) = (half..max).rev().find(|i| !chars[*i].is_alphanumeric() && chars[*i] != '_') {
        return i + 1;
    }
    max
}

/// Round 28 (final audit, N2): a buffer of its own for the colours, without
/// a view – the document itself is never highlighted for the export (before,
/// the whole document was: 10 MB of Rust +346 MB that stayed). The text goes
/// in step by step; after a step is read its colour marks are taken away
/// again, so only GtkSourceView's analysis stays until the export ends.
fn colour_buffer(d: &Document) -> Option<sourceview5::Buffer> {
    let lang = d.buffer.language()?;
    let b = sourceview5::Buffer::new(None);
    b.set_language(Some(&lang));
    b.set_style_scheme(d.buffer.style_scheme().as_ref());
    b.set_highlight_syntax(true);
    b.set_highlight_matching_brackets(false);
    Some(b)
}

/// Reads `a`..`b` of the document in time slices of ~8 ms on the main loop
/// (after 0.3 s a toast with the progress and "Abbrechen"): the text goes
/// through the colour buffer (with `colours`) – round 30 (Korrekturrunde K,
/// 2): from the START of the document, so a selection in the middle of a
/// comment, a string or a heredoc gets the colours of the screen; only
/// `a`..`b` is put out. Long lines go in pieces (3); a line longer than the
/// screen highlights (`HIGHLIGHT_MAX_LINE`) and everything without colours
/// as plain text. Every chunk goes to `put` at once (Err gives it back when
/// the receiver is full – it is tried again on the next turn). `done` gets
/// true at the end, false when cancelled.
fn read_steps(ed: &Rc<Editor>, d: &Rc<Document>, a: i32, b: i32, colours: bool, cancel: Arc<AtomicBool>, mut put: Put, done: Box<dyn FnOnce(bool)>) {
    let tmp = if colours { colour_buffer(d) } else { None };
    // the colours need what comes before: the colour buffer starts at the document's start
    let feed_from = if tmp.is_some() { 0 } else { a };
    let total = (b - feed_from).max(1);
    let pos = Cell::new(feed_from);
    let mut table: HashMap<Style, usize> = HashMap::new();
    let mut waiting: Option<Chunk> = None;
    let mut done = Some(done);
    // the progress as a toast with "Abbrechen" (round 27: a dialog took the
    // keyboard focus – giving it back made GTK lay out a long line again)
    let toast = adw::Toast::builder().title(crate::i18n::t("Exportieren …")).button_label(crate::i18n::t("_Abbrechen")).timeout(0).build();
    {
        let c = cancel.clone();
        toast.connect_button_clicked(move |_| c.store(true, Ordering::SeqCst));
    }
    let start = Instant::now();
    let shown = Cell::new(false);
    let last_shown = Cell::new(0u32);
    let (wd, we) = (Rc::downgrade(d), Rc::downgrade(ed));
    glib::timeout_add_local(Duration::from_millis(1), move || {
        let mut finish = |ok: bool| {
            if shown.get() {
                toast.dismiss();
            }
            if let Some(f) = done.take() {
                f(ok);
            }
            glib::ControlFlow::Break
        };
        let (Some(d), Some(ed)) = (wd.upgrade(), we.upgrade()) else { return finish(false) };
        if cancel.load(Ordering::SeqCst) {
            ed.toast(crate::i18n::t("Export abgebrochen"));
            return finish(false);
        }
        // a chunk the receiver could not take yet
        if let Some(c) = waiting.take() {
            if let Err(c) = put(c) {
                waiting = Some(c);
                return glib::ControlFlow::Continue;
            }
        }
        if pos.get() >= b {
            return finish(true);
        }
        let t = Instant::now();
        let mut chunk = Chunk::default();
        let buf = &d.buffer;
        while t.elapsed() < Duration::from_millis(8) && pos.get() < b && chunk.text.len() < 512 * 1024 {
            let from = pos.get();
            // before `a`: only context for the colours (nothing put out)
            let out = from >= a;
            let limit = if out { b } else { a };
            let it = buf.iter_at_offset(from);
            let mut next_line = it;
            next_line.forward_line();
            let line_end = next_line.offset().min(limit).max(from + 1).min(limit);
            let line_start = {
                let mut s = it;
                s.set_line_offset(0);
                s.offset()
            };
            let line_len = next_line.offset() - line_start;
            let long = line_len > LONG_LINE;
            match &tmp {
                Some(tb) if !long => {
                    // whole lines up to ~6 000 characters (stopping before a long line);
                    // the context before `a` in bigger steps
                    let step = if out { 6_000 } else { 64_000 };
                    let mut to = line_end;
                    while to < limit && to - from < step {
                        let mut n = buf.iter_at_offset(to);
                        let ls = n.offset();
                        n.forward_line();
                        if n.offset() - ls > LONG_LINE {
                            break;
                        }
                        to = n.offset().min(limit);
                        if n.offset() <= ls {
                            break;
                        }
                    }
                    let text = buf.slice(&buf.iter_at_offset(from), &buf.iter_at_offset(to), true);
                    let ts = tb.end_iter().offset();
                    tb.insert(&mut tb.end_iter(), &text);
                    let te = tb.end_iter().offset();
                    if out {
                        read_into(tb, ts, te, &[], &mut table, &mut chunk);
                    } else {
                        tb.ensure_highlight(&tb.iter_at_offset(ts), &tb.end_iter());
                    }
                    // the colour marks of this step are read: they go again
                    tb.remove_all_tags(&tb.iter_at_offset(ts), &tb.end_iter());
                    pos.set(to);
                }
                Some(tb) if line_len <= crate::document::HIGHLIGHT_MAX_LINE => {
                    // round 30 (3): a long line in pieces (never a word cut in two)
                    let ahead = buf.slice(&buf.iter_at_offset(from), &buf.iter_at_offset((from + LONG_LINE + 1).min(line_end)), true);
                    let to = from + piece_cut(&ahead, LONG_LINE as usize) as i32;
                    let text = buf.slice(&buf.iter_at_offset(from), &buf.iter_at_offset(to), true);
                    let ts = tb.end_iter().offset();
                    tb.insert(&mut tb.end_iter(), &text);
                    let te = tb.end_iter().offset();
                    if out {
                        read_into(tb, ts, te, &[], &mut table, &mut chunk);
                    } else {
                        tb.ensure_highlight(&tb.iter_at_offset(ts), &tb.end_iter());
                    }
                    // (the line is analysed again with every piece: its marks go from its start)
                    let mut ls = tb.iter_at_offset(ts);
                    ls.set_line_offset(0);
                    tb.remove_all_tags(&ls, &tb.end_iter());
                    pos.set(to);
                }
                _ => {
                    // plain text: no colours, or a line longer than the screen
                    // highlights (in pieces of 256 K characters)
                    let to = if long { (from + 256 * 1024).min(line_end) } else { line_end };
                    let text = buf.slice(&buf.iter_at_offset(from), &buf.iter_at_offset(to), true);
                    if out {
                        let k = *table.entry(Style::default()).or_insert_with(|| {
                            chunk.new_styles.push(Style::default());
                            usize::MAX
                        });
                        let k = if k == usize::MAX {
                            let k = table.len() - 1;
                            table.insert(Style::default(), k);
                            k
                        } else {
                            k
                        };
                        match chunk.runs.last_mut() {
                            Some((len, k0)) if *k0 == k => *len += text.len(),
                            _ => chunk.runs.push((text.len(), k)),
                        }
                        chunk.text.push_str(&text);
                    }
                    // the colour buffer goes on with a line break (the context stays)
                    if let (Some(tb), true) = (&tmp, to == line_end && text.ends_with(['\n', '\r'])) {
                        tb.insert(&mut tb.end_iter(), "\n");
                    }
                    pos.set(to);
                }
            }
        }
        if cfg!(debug_assertions) && (t.elapsed() > Duration::from_millis(40) || std::env::var_os("KLADDE_DEBUG_EXPORT_ALL").is_some()) && std::env::var_os("KLADDE_DEBUG_EXPORT_TIMING").is_some() {
            eprintln!("kladde-export: slice {} ms up to {} (at {} ms)", t.elapsed().as_millis(), pos.get(), start.elapsed().as_millis());
        }
        if let Err(c) = put(chunk) {
            waiting = Some(c);
        }
        let percent = ((pos.get() - feed_from) as f64 * 100.0 / total as f64) as u32;
        if !shown.get() && start.elapsed().as_millis() > 300 && pos.get() < b {
            shown.set(true);
            ed.toasts.add_toast(toast.clone());
        }
        if shown.get() && percent != last_shown.get() {
            last_shown.set(percent);
            toast.set_title(&crate::tr!("Exportieren … {percent} %"));
        }
        glib::ControlFlow::Continue
    });
}

/// The selection, or the whole document: (start, end, first line number, lines).
pub(crate) fn range(d: &Document, whole: bool) -> (i32, i32, usize, usize) {
    let (s, e) = match d.buffer.selection_bounds().filter(|_| !whole) {
        Some((s, e)) => (s, e),
        None => d.buffer.bounds(),
    };
    (s.offset(), e.offset(), s.line() as usize + 1, (e.line() - s.line()) as usize + 1)
}

/// The name the save dialog proposes: the source's name with the new
/// extension – never the source's own name ("seite.html" → "seite.export.html").
pub fn proposed_name(source: &str, rtf_format: bool) -> String {
    let ext = if rtf_format { "rtf" } else { "html" };
    let stem = source.rsplit_once('.').map(|(a, _)| a).filter(|a| !a.is_empty()).unwrap_or(source);
    let name = format!("{stem}.{ext}");
    if name == source {
        format!("{stem}.export.{ext}")
    } else {
        name
    }
}

/// Datei → Exportieren als HTML / RTF.
pub fn export_file(ed: &Rc<Editor>, rtf_format: bool) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let Some(d) = ed.current() else { return };
    let name = proposed_name(&d.title(), rtf_format);
    let dialog = gtk::FileDialog::builder().title(if rtf_format { crate::i18n::t("Als RTF exportieren") } else { crate::i18n::t("Als HTML exportieren") }).modal(true).initial_name(name.as_str()).build();
    if let Some(dir) = crate::prefs24::dialog_folder(ed) {
        dialog.set_initial_folder(Some(&dir));
    }
    let ed2 = ed.clone();
    dialog.save(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let Ok(f) = r else { return };
        export_to(&ed2, &d, &f, rtf_format, |_| {});
    });
}

/// The same file on disk (also through a link or another path).
fn same_on_disk(a: &gio::File, b: &gio::File) -> bool {
    if crate::fileio::same_file(a, b) {
        return true;
    }
    use std::os::unix::fs::MetadataExt;
    match (a.path().and_then(|p| std::fs::metadata(p).ok()), b.path().and_then(|p| std::fs::metadata(p).ok())) {
        (Some(x), Some(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

/// Writes the export of the whole document to `f`.
pub fn export_to(ed: &Rc<Editor>, d: &Rc<Document>, f: &gio::File, rtf_format: bool, then: impl FnOnce(bool) + 'static) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        then(false);
        return;
    }
    // round 27: never onto the source or another file open in Kladde++ (its
    // text would be gone – and the tab would show what is no more on disk)
    let open: Vec<Rc<Document>> = ed.docs.borrow().clone();
    if let Some(o) = open.iter().find(|o| o.file.borrow().as_ref().is_some_and(|of| same_on_disk(of, f))) {
        let what = if Rc::ptr_eq(o, d) { crate::i18n::t("die Quelldatei des Exports") } else { crate::i18n::t("in Kladde++ geöffnet") };
        ed.show_error(
            crate::i18n::t("Export abgelehnt"),
            &crate::tr!("„{}“ ist {what} – der Export würde ihren Inhalt ersetzen. Bitte einen anderen Namen wählen.", f.parse_name()),
        );
        then(false);
        return;
    }
    let chars = d.buffer.char_count();
    if chars > ASK_CHARS {
        // round 28: the colours of a very big document need a lot of memory
        // for a while (GtkSourceView's analysis): the person decides
        let (ed2, d2, f2) = (ed.clone(), d.clone(), f.clone());
        ed.choose(
            crate::i18n::t("Großes Dokument exportieren?"),
            &crate::tr!("Das Dokument hat {} Millionen Zeichen. Mit Farben braucht der Export eine Weile viel Arbeitsspeicher (etwa 30 Byte je Zeichen); ohne Farben fast keinen. Er läuft im Hintergrund, mit Fortschritt und „Abbrechen“.", chars / 1_000_000),
            &[
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("plain", crate::i18n::t("_Ohne Farben exportieren"), Some(adw::ResponseAppearance::Suggested)),
                ("colours", crate::i18n::t("_Mit Farben exportieren"), None),
            ],
            move |a| match a.as_str() {
                "plain" => start_export(&ed2, &d2, &f2, rtf_format, false, Box::new(then)),
                "colours" => start_export(&ed2, &d2, &f2, rtf_format, true, Box::new(then)),
                _ => then(false),
            },
        );
        return;
    }
    start_export(ed, d, f, rtf_format, true, Box::new(then));
}

static EXPORTS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The export itself: reading on the main loop, writing in a worker thread.
fn start_export(ed: &Rc<Editor>, d: &Rc<Document>, f: &gio::File, rtf_format: bool, colours: bool, then: Box<dyn FnOnce(bool)>) {
    // write-check(caller: export_to): reached only through export_to
    let (a, b, first, lines) = range(d, true);
    let o = opts(ed, d, first);
    let uri = f.uri().to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    // a small bounded channel: the reading waits for the writing (memory stays small)
    let (tx, rx) = std::sync::mpsc::sync_channel::<Chunk>(4);
    let (res_tx, res_rx) = async_channel::bounded::<Result<(), String>>(1);
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        let r = write_export(rx, &uri, rtf_format, o, lines, &c2);
        let _ = res_tx.send_blocking(r);
    });
    // the sender goes when the reading ends: then the writer knows it has all
    let tx = Rc::new(RefCell::new(Some(tx)));
    let t1 = tx.clone();
    let put: Put = Box::new(move |c| match t1.borrow().as_ref() {
        Some(tx) => match tx.try_send(c) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::TrySendError::Full(c)) => Err(c),
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => Ok(()),
        },
        None => Ok(()),
    });
    let (ed2, f2, c3) = (ed.clone(), f.clone(), cancel.clone());
    let done = Box::new(move |ok: bool| {
        if !ok {
            c3.store(true, Ordering::SeqCst);
        }
        tx.borrow_mut().take();
        glib::spawn_future_local(async move {
            let r = res_rx.recv().await.unwrap_or_else(|_| Err(String::new()));
            match r {
                Ok(()) => {
                    ed2.toast(&crate::tr!("Exportiert: {}", f2.parse_name()));
                    then(true);
                }
                Err(e) => {
                    if !e.is_empty() {
                        ed2.show_error(crate::i18n::t("Export fehlgeschlagen"), &e);
                    }
                    then(false);
                }
            }
        });
    });
    read_steps(ed, d, a, b, colours, cancel, put, done);
}

/// The worker thread: the body goes to a private temporary file as it
/// comes (its name is gone at once – only the open file is used); at the
/// end the target is written – a local one through `textio::atomic_write_stream`
/// (round 30: complete or not at all, a link followed like saving, permissions
/// kept), a remote one through GIO's replace: head, body, foot. Nothing is
/// written to the target when cancelled.
pub(crate) fn write_export(rx: std::sync::mpsc::Receiver<Chunk>, uri: &str, rtf: bool, o: Opts, lines: usize, cancel: &AtomicBool) -> Result<(), String> {
    // write-path(remote): the body goes to a private temporary file in the cache; a target without a local path through GIO's replace, a local one through textio::write_user_file
    // write-check(caller: start_export): the export of a file the person chose
    use std::io::{Read, Seek};
    let dir = glib::user_cache_dir().join("kladde");
    let _ = std::fs::create_dir_all(&dir);
    let n = EXPORTS.fetch_add(1, Ordering::SeqCst);
    let body_path = dir.join(format!("export-{}-{n}.tmp", std::process::id()));
    let file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&body_path).map_err(|e| e.to_string())?
    };
    let _ = std::fs::remove_file(&body_path);
    let mut body = std::io::BufWriter::with_capacity(256 * 1024, file);
    let mut w = Writer::new(rtf, o, lines);
    w.begin(&mut body).map_err(|e| e.to_string())?;
    // the reader ends by dropping its sender; a cancel is told by the flag
    for chunk in rx.iter() {
        if cancel.load(Ordering::SeqCst) {
            return Err(String::new());
        }
        for st in &chunk.new_styles {
            w.add_style(st);
        }
        let mut p = 0;
        for (len, k) in &chunk.runs {
            w.piece(&mut body, &chunk.text[p..p + len], *k).map_err(|e| e.to_string())?;
            p += len;
        }
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(String::new());
    }
    let mut file = body.into_inner().map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    file.seek(std::io::SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let target = gio::File::for_uri(uri);
    // round 30 (Korrekturrunde K, 6): a local target through Kladde++'s one safe
    // way of writing – a temporary file without a name, renamed over the
    // target only when complete (a link followed like saving, permissions
    // kept); a cancel or a crash leaves the target as it was (a new one: none)
    if let Some(path) = target.path() {
        let path = follow_link(&path);
        let mut copy = |out: &mut std::fs::File| -> std::io::Result<()> {
            let mut out = std::io::BufWriter::with_capacity(256 * 1024, out);
            out.write_all(w.header(false).as_bytes())?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                if cancel.load(Ordering::SeqCst) {
                    return Err(std::io::Error::other("cancelled"));
                }
                let k = file.read(&mut buf)?;
                if k == 0 {
                    break;
                }
                out.write_all(&buf[..k])?;
                // checks (debug builds): a crash in the middle of writing the target
                if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_EXPORT_CRASH").is_some() {
                    out.flush()?;
                    eprintln!("kladde-debug: export crash now");
                    std::process::abort();
                }
            }
            out.write_all(w.footer(false).as_bytes())?;
            out.flush()
        };
        // issue #32: the one write path of the person's files
        let r = crate::textio::write_user_file(&path, &mut copy, &|| !cancel.load(Ordering::SeqCst), None, crate::textio::UserWrite { nofollow: false, anonymous: true });
        return match r {
            Ok(true) => Ok(()),
            Ok(false) => Err(String::new()),
            Err(_) if cancel.load(Ordering::SeqCst) => Err(String::new()),
            Err(e) => Err(e.to_string()),
        };
    }
    // a target without a local path (a remote folder): GIO's replace
    let gc = gio::Cancellable::new();
    let stream = target.replace(None, false, gio::FileCreateFlags::NONE, Some(&gc)).map_err(|e| e.message().to_string())?;
    let mut out = std::io::BufWriter::with_capacity(256 * 1024, stream.clone().upcast::<gio::OutputStream>().into_write());
    let result = (|| -> std::io::Result<()> {
        out.write_all(w.header(false).as_bytes())?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(std::io::Error::other("cancelled"));
            }
            let k = file.read(&mut buf)?;
            if k == 0 {
                break;
            }
            out.write_all(&buf[..k])?;
            // checks (debug builds): a crash in the middle of writing the target
            if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_EXPORT_CRASH").is_some() {
                out.flush()?;
                eprintln!("kladde-debug: export crash now");
                std::process::abort();
            }
        }
        out.write_all(w.footer(false).as_bytes())?;
        out.flush()
    })();
    drop(out);
    match result {
        Ok(()) => stream.close(None::<&gio::Cancellable>).map(|_| ()).map_err(|e| e.message().to_string()),
        Err(e) => {
            // closing with a cancelled cancellable: GIO leaves the target as it was
            gc.cancel();
            let _ = stream.close(Some(&gc));
            Err(if cancel.load(Ordering::SeqCst) { String::new() } else { e.to_string() })
        }
    }
}

/// The file a link at `p` stands for (like saving a document: the link
/// stays, its target gets the new content); `p` itself when it is no link.
fn follow_link(p: &std::path::Path) -> std::path::PathBuf {
    let mut p = p.to_path_buf();
    for _ in 0..40 {
        match std::fs::read_link(&p) {
            Ok(next) => p = if next.is_absolute() { next } else { p.parent().map(|d| d.join(&next)).unwrap_or(next) },
            Err(_) => break,
        }
    }
    p
}

/// "Als HTML/RTF kopieren": the selection (or the whole document) to the
/// clipboard – formatted plus plain text.
pub fn copy_as(ed: &Rc<Editor>, rtf_format: bool) {
    let Some(d) = ed.current() else { return };
    let (a, b, first, lines) = range(&d, false);
    if b - a > COPY_MAX_CHARS {
        ed.show_error(
            crate::i18n::t("Zu groß für die Zwischenablage"),
            crate::i18n::t("Mehr als 20 Millionen Zeichen lassen sich nicht formatiert kopieren – bitte „Exportieren als HTML/RTF“ verwenden."),
        );
        return;
    }
    let plain = d.buffer.text(&d.buffer.iter_at_offset(a), &d.buffer.iter_at_offset(b), true).to_string();
    let o = opts(ed, &d, first);
    let w = Rc::new(RefCell::new(Writer::new(rtf_format, o, lines)));
    let body: Rc<RefCell<Vec<u8>>> = Rc::new(RefCell::new(Vec::new()));
    let _ = w.borrow_mut().begin(&mut *body.borrow_mut());
    let (w2, b2) = (w.clone(), body.clone());
    let put: Put = Box::new(move |c: Chunk| {
        let mut w = w2.borrow_mut();
        for st in &c.new_styles {
            w.add_style(st);
        }
        let mut p = 0;
        let mut out = b2.borrow_mut();
        for (len, k) in &c.runs {
            let _ = w.piece(&mut *out, &c.text[p..p + len], *k);
            p += len;
        }
        Ok(())
    });
    let ed2 = ed.clone();
    let done = Box::new(move |ok: bool| {
        if !ok {
            return;
        }
        let w = w.borrow();
        let fragment = !rtf_format;
        let mut data = w.header(fragment);
        data.push_str(&String::from_utf8_lossy(&body.borrow()));
        data.push_str(w.footer(fragment));
        let mime = if rtf_format { "text/rtf" } else { "text/html" };
        let providers = [
            gdk::ContentProvider::for_bytes(mime, &glib::Bytes::from_owned(data.clone().into_bytes())),
            gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &glib::Bytes::from_owned(plain.clone().into_bytes())),
            gdk::ContentProvider::for_value(&plain.to_value()),
        ];
        let p = gdk::ContentProvider::new_union(&providers);
        if ed2.window.clipboard().set_content(Some(&p)).is_ok() {
            crate::cliphist::note_own(&plain);
            ed2.toast(if rtf_format { crate::i18n::t("Als RTF kopiert") } else { crate::i18n::t("Als HTML kopiert") });
        }
        LAST.with(|l| *l.borrow_mut() = Some((mime.to_string(), data)));
    });
    read_steps(ed, &d, a, b, true, Arc::new(AtomicBool::new(false)), put, done);
}

thread_local! {
    /// (checks) the last formatted copy
    static LAST: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// (checks) the last "Als … kopieren" (mime, content).
pub fn last_copy() -> Option<(String, String)> {
    LAST.with(|l| l.borrow().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o() -> Opts {
        Opts { title: "a<b>".into(), font: "Mono".into(), size_pt: 11.0, fg: "#000000".into(), bg: "#ffffff".into(), line_numbers: false, first_line: 1 }
    }

    #[test]
    fn html_is_escaped_and_coloured() {
        let kw = Style { fg: Some("#0000ff".into()), bold: true, ..Default::default() };
        let segs = vec![("fn".to_string(), kw), (" <x> & \"y\"\nzwei ä".to_string(), Style::default())];
        let h = html(&segs, &o(), false);
        assert!(h.contains("<meta charset=\"utf-8\">") && h.contains("<title>a&lt;b&gt;</title>"));
        assert!(h.contains("<span style=\"color:#0000ff;font-weight:bold\">fn</span>"));
        assert!(h.contains(" &lt;x&gt; &amp; &quot;y&quot;\nzwei ä"));
        let mut ln = o();
        ln.line_numbers = true;
        let h = html(&segs, &ln, true);
        assert!(h.contains(">1 </span>") && h.contains(">2 </span>zwei"), "{h}");
    }

    #[test]
    fn rtf_is_escaped_with_colour_table() {
        let kw = Style { fg: Some("#ff0000".into()), italic: true, ..Default::default() };
        let segs = vec![("{a}\\".to_string(), kw), ("\nä😀".to_string(), Style::default())];
        let r = rtf(&segs, &o());
        assert!(r.starts_with("{\\rtf1\\ansi"));
        assert!(r.contains("\\red255\\green0\\blue0;"));
        assert!(r.contains("{\\cf4\\i \\{a\\}\\\\}"), "{r}");
        assert!(r.contains("\\par\n\\u228?\\u-10179?\\u-8704?"), "{r}");
        // round 27: the proposed name is never the source's own
        assert_eq!(proposed_name("seite.html", false), "seite.export.html");
        assert_eq!(proposed_name("seite.html", true), "seite.rtf");
        assert_eq!(proposed_name("notiz", false), "notiz.html");
        assert_eq!(proposed_name(".bashrc", true), ".bashrc.rtf");
        // balanced braces (escaped characters skipped)
        let (mut depth, mut chars) = (0i32, r.chars());
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            assert!(depth >= 0);
        }
        assert_eq!(depth, 0);
    }
}
