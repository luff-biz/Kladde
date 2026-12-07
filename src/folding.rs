// SPDX-License-Identifier: GPL-3.0-or-later
//! Code folding by syntax: matching brackets outside strings and comments (as
//! highlighted by GtkSourceView), XML/HTML elements, multi-line comments, or
//! indentation for languages without block brackets.
//!
//! All folds share one invisible tag ("kladde-fold") that is applied to the
//! union of the folded ranges; the hidden lines are cached as sorted, merged
//! intervals, so the gutter asks "is this line hidden?" with a binary search.
//! The foldable blocks are found in a worker thread a moment after the last
//! change; plain text (no language) and very big documents are not folded.

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sourceview5::prelude::*;

use crate::document::Document;

/// Languages whose blocks are given by indentation.
const INDENT_LANGUAGES: &[&str] = &["python", "python3", "yaml", "haskell", "coffee", "nim", "makefile", "markdown", "fsharp"];
/// Languages folded by their elements.
const TAG_LANGUAGES: &[&str] = &["xml", "html", "xslt", "docbook", "mallard", "dtd"];

/// Bigger documents are not folded at all.
const MAX_FOLD_CHARS: i32 = 4_000_000;
const MAX_FOLD_LINES: i32 = 200_000;
/// Biggest document for which strings/comments are taken into account.
const MAX_SYNTAX_CHARS: i32 = 2_000_000;
/// Up to this size an explicit fold command may highlight the text first.
const MAX_SYNC_HIGHLIGHT: i32 = 200_000;
const FOLD_TAG: &str = "kladde-fold";

/// One folded block (marks only; the shared tag hides the text).
pub struct Fold {
    pub header: gtk::TextMark,
    pub start: gtk::TextMark,
    pub end: gtk::TextMark,
}

/// Cached view of the folds: hidden line intervals [first, end) and headers.
#[derive(Default)]
pub struct Hidden {
    intervals: Vec<(i32, i32)>,
    headers: HashSet<i32>,
}

/// Per-document folding state besides the folds and regions themselves.
pub struct FoldState {
    hidden: std::cell::RefCell<Option<Rc<Hidden>>>,
    /// value of `Document::edits` the regions were computed for (MAX = never)
    regions_gen: std::cell::Cell<u64>,
    /// number of the latest background computation
    job: std::cell::Cell<u64>,
    /// fold headers from the session, applied once the regions are known
    pending: std::cell::RefCell<Vec<i32>>,
    /// fold margins of further views (F8)
    pub margins: std::cell::RefCell<Vec<sourceview5::GutterRendererPixbuf>>,
    timer: std::cell::RefCell<Option<glib::SourceId>>,
    /// round 31 (Korrekturrunde L, 6): the running background computation's
    /// stop flag (a newer one stops it), the fold commands waiting for it
    cancel: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>,
    waiting: std::cell::RefCell<Vec<Deferred>>,
    /// (12) the number of the latest „Alles einklappen“ in portions (a newer one ends it)
    portions: std::cell::Cell<u64>,
}

/// A fold command that waits for the regions of a big document.
#[derive(Clone, Copy, Debug)]
enum Deferred {
    All,
    Level(u32),
    At(i32),
}

/// Documents with more characters than this get their regions for a fold
/// command in a worker thread (the command runs when they are there).
const SYNC_REGIONS_MAX: i32 = 200_000;
/// (12) „Alles einklappen“ folds at most this many blocks in one go.
const FOLD_PORTION: usize = 1500;

impl Default for FoldState {
    fn default() -> Self {
        FoldState {
            hidden: Default::default(),
            regions_gen: std::cell::Cell::new(u64::MAX),
            job: Default::default(),
            pending: Default::default(),
            margins: Default::default(),
            timer: Default::default(),
            cancel: Default::default(),
            waiting: Default::default(),
            portions: Default::default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Brackets,
    Indent,
    Tags { html: bool },
    /// an imported language (round 20): its fold words (index in `udl`)
    Words(usize),
}

// ---------------------------------------------------------------------------
// pure region finding (tested without GTK)
// ---------------------------------------------------------------------------

/// Bracket blocks spanning more than one line: (first line, last line), 0-based.
/// `skip` holds sorted (start, end) char ranges (strings, comments) to ignore.
pub fn bracket_regions(text: &str, skip: &[(usize, usize)]) -> Vec<(i32, i32)> {
    let mut stack: Vec<(char, i32)> = Vec::new();
    let mut out: BTreeMap<i32, i32> = BTreeMap::new();
    let (mut line, mut si) = (0i32, 0usize);
    for (ci, c) in text.chars().enumerate() {
        if c == '\n' {
            line += 1;
            continue;
        }
        if !matches!(c, '{' | '}' | '[' | ']' | '(' | ')') {
            continue;
        }
        while si < skip.len() && skip[si].1 <= ci {
            si += 1;
        }
        if si < skip.len() && skip[si].0 <= ci {
            continue;
        }
        let open = match c {
            '}' => '{',
            ']' => '[',
            ')' => '(',
            _ => {
                stack.push((c, line));
                continue;
            }
        };
        if let Some(pos) = stack.iter().rposition(|(o, _)| *o == open) {
            let start = stack[pos].1;
            stack.truncate(pos);
            if line > start {
                let e = out.entry(start).or_insert(line);
                *e = (*e).max(line);
            }
        }
    }
    out.into_iter().collect()
}

const CDATA_OPEN: [char; 9] = ['<', '!', '[', 'C', 'D', 'A', 'T', 'A', '['];
const CDATA_CLOSE: [char; 3] = [']', ']', '>'];

const HTML_VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];

/// XML/HTML elements spanning more than one line. `skip` (comments, CDATA)
/// is ignored; attribute values are skipped by their quotes.
pub fn tag_regions(text: &str, skip: &[(usize, usize)], html: bool) -> Vec<(i32, i32)> {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut stack: Vec<(String, i32)> = Vec::new();
    let mut out: BTreeMap<i32, i32> = BTreeMap::new();
    let (mut line, mut i, mut si) = (0i32, 0usize, 0usize);
    while i < n {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c != '<' {
            i += 1;
            continue;
        }
        while si < skip.len() && skip[si].1 <= i {
            si += 1;
        }
        if si < skip.len() && skip[si].0 <= i {
            i += 1;
            continue;
        }
        // <![CDATA[ … ]]>: nothing inside is markup
        if chars[i..].starts_with(&CDATA_OPEN) {
            let mut j = i + CDATA_OPEN.len();
            while j < n && !chars[j..].starts_with(&CDATA_CLOSE) {
                if chars[j] == '\n' {
                    line += 1;
                }
                j += 1;
            }
            i = (j + CDATA_CLOSE.len()).min(n);
            continue;
        }
        let start_line = line;
        let closing = chars.get(i + 1) == Some(&'/');
        let mut j = i + 1 + closing as usize;
        let name_start = j;
        while j < n && (chars[j].is_alphanumeric() || matches!(chars[j], '-' | '_' | ':' | '.')) {
            j += 1;
        }
        if j == name_start {
            // "<!--", "<?xml", "<!DOCTYPE", "a < b"
            i += 1;
            continue;
        }
        let name: String = chars[name_start..j].iter().collect();
        let mut quote: Option<char> = None;
        while j < n {
            let ch = chars[j];
            if ch == '\n' {
                line += 1;
            }
            match quote {
                Some(q) if ch == q => quote = None,
                Some(_) => {}
                None if ch == '"' || ch == '\'' => quote = Some(ch),
                None if ch == '>' => break,
                None => {}
            }
            j += 1;
        }
        let self_closing = j < n && j > 0 && chars[j - 1] == '/';
        i = j + 1;
        if closing {
            let matches = |s: &String| if html { s.eq_ignore_ascii_case(&name) } else { *s == name };
            if let Some(pos) = stack.iter().rposition(|(s, _)| matches(s)) {
                let first = stack[pos].1;
                stack.truncate(pos);
                if line > first {
                    let e = out.entry(first).or_insert(line);
                    *e = (*e).max(line);
                }
            }
        } else if !self_closing && !(html && HTML_VOID.iter().any(|v| v.eq_ignore_ascii_case(&name))) {
            // HTML <script>/<style>: their content is code, not markup – skipped
            // up to the closing tag (which is then read as usual)
            let raw = html && (name.eq_ignore_ascii_case("script") || name.eq_ignore_ascii_case("style"));
            if raw {
                let close: Vec<char> = format!("</{}", name.to_ascii_lowercase()).chars().collect();
                let mut j = i;
                while j < n {
                    if chars[j] == '<' && j + close.len() <= n && chars[j..j + close.len()].iter().map(|c| c.to_ascii_lowercase()).eq(close.iter().copied()) {
                        break;
                    }
                    if chars[j] == '\n' {
                        line += 1;
                    }
                    j += 1;
                }
                i = j;
            }
            stack.push((name, start_line));
        }
    }
    out.into_iter().collect()
}

fn indent_width(line: &str, tab: usize) -> Option<usize> {
    if line.trim().is_empty() {
        return None;
    }
    let mut n = 0;
    for b in line.bytes() {
        match b {
            b' ' => n += 1,
            b'\t' => n += tab - (n % tab),
            _ => break,
        }
    }
    Some(n)
}

/// Indentation blocks: a line followed by more deeply indented lines.
/// One pass with a stack of open blocks.
pub fn indent_regions(text: &str, tab: usize) -> Vec<(i32, i32)> {
    let tab = tab.max(1);
    // open blocks: (header line, header indent, last deeper line)
    let mut open: Vec<(i32, usize, Option<i32>)> = Vec::new();
    let mut out = Vec::new();
    for (i, l) in text.split('\n').enumerate() {
        let Some(w) = indent_width(l, tab) else { continue };
        let i = i as i32;
        while let Some(&(h, base, last)) = open.last() {
            if w > base {
                break;
            }
            open.pop();
            if let Some(last) = last {
                out.push((h, last));
            }
        }
        for o in open.iter_mut() {
            o.2 = Some(i);
        }
        open.push((i, w, None));
    }
    while let Some((h, _, last)) = open.pop() {
        if let Some(last) = last {
            out.push((h, last));
        }
    }
    out.sort();
    out
}

/// Nesting depth of every region (1 = outermost); `regions` sorted by start.
/// One pass with a stack of the enclosing regions' ends.
pub fn depths(regions: &[(i32, i32)]) -> Vec<usize> {
    let mut stack: Vec<i32> = Vec::new();
    let mut out = Vec::with_capacity(regions.len());
    for &(s, e) in regions {
        while let Some(&top) = stack.last() {
            if top <= s || top < e {
                stack.pop();
            } else {
                break;
            }
        }
        out.push(stack.len() + 1);
        stack.push(e);
    }
    out
}

fn merge(mut v: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    v.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(v.len());
    for (s, e) in v {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

fn find_regions(kind: Kind, text: &str, skip: &[(usize, usize)], comments: &[(i32, i32)], tab: usize) -> BTreeMap<i32, i32> {
    find_regions_until(kind, text, skip, comments, tab, &|| false).unwrap_or_default()
}

/// `find_regions` that a newer computation can stop (None).
fn find_regions_until(kind: Kind, text: &str, skip: &[(usize, usize)], comments: &[(i32, i32)], tab: usize, cancelled: &dyn Fn() -> bool) -> Option<BTreeMap<i32, i32>> {
    let regions = match kind {
        Kind::Indent => indent_regions(text, tab),
        Kind::Brackets => bracket_regions(text, skip),
        Kind::Tags { html } => tag_regions(text, skip, html),
        Kind::Words(i) => match crate::udl::fold_words_at(i) {
            Some(f) => crate::udl::word_regions_until(text, skip, &f, cancelled)?,
            None => Vec::new(),
        },
    };
    let mut map: BTreeMap<i32, i32> = regions.into_iter().collect();
    for &(s, e) in comments {
        let v = map.entry(s).or_insert(e);
        *v = (*v).max(e);
    }
    Some(map)
}

// ---------------------------------------------------------------------------
// the document side
// ---------------------------------------------------------------------------

/// Char ranges to ignore (strings, comments; only comments for markup) and the
/// multi-line comments as line regions, from what GtkSourceView has highlighted
/// so far (no synchronous highlighting here).
fn syntax_info(buf: &sourceview5::Buffer, markup: bool) -> (Vec<(usize, usize)>, Vec<(i32, i32)>) {
    let mut ranges = Vec::new();
    let mut comments = Vec::new();
    if buf.char_count() > MAX_SYNTAX_CHARS {
        return (ranges, comments);
    }
    let classes: &[&str] = if markup { &["comment"] } else { &["string", "comment"] };
    for class in classes {
        let Some(tag) = buf.tag_table().lookup(&format!("gtksourceview:context-classes:{class}")) else { continue };
        let mut it = buf.start_iter();
        if !it.has_tag(&tag) && !it.forward_to_tag_toggle(Some(&tag)) {
            continue;
        }
        loop {
            let start = it;
            let more = it.forward_to_tag_toggle(Some(&tag));
            let end = if more { it } else { buf.end_iter() };
            ranges.push((start.offset() as usize, end.offset() as usize));
            if *class == "comment" {
                let last = if end.starts_line() && end.line() > start.line() { end.line() - 1 } else { end.line() };
                if last > start.line() {
                    comments.push((start.line(), last));
                }
            }
            if !more || !it.forward_to_tag_toggle(Some(&tag)) {
                break;
            }
        }
    }
    ranges.sort_unstable();
    (ranges, comments)
}

fn fold_tag(buf: &sourceview5::Buffer) -> gtk::TextTag {
    if let Some(t) = buf.tag_table().lookup(FOLD_TAG) {
        return t;
    }
    let t = gtk::TextTag::builder().name(FOLD_TAG).invisible(true).build();
    buf.tag_table().add(&t);
    t
}

impl Document {
    fn fold_kind(&self) -> Option<Kind> {
        let lang = self.buffer.language()?;
        if self.buffer.char_count() > MAX_FOLD_CHARS || self.buffer.line_count() > MAX_FOLD_LINES {
            return None;
        }
        let id = lang.id();
        if let Some(i) = crate::udl::fold_index(&id) {
            return Some(Kind::Words(i));
        }
        Some(if INDENT_LANGUAGES.contains(&id.as_str()) {
            Kind::Indent
        } else if TAG_LANGUAGES.contains(&id.as_str()) {
            Kind::Tags { html: id == "html" }
        } else {
            Kind::Brackets
        })
    }

    /// True when folding is possible at all (language set, not too big).
    pub fn can_fold(&self) -> bool {
        self.fold_kind().is_some()
    }

    /// True: „Alles einklappen“ waited for these regions (the caller starts it –
    /// it runs in portions and needs the Rc).
    #[must_use]
    fn set_regions(&self, regions: BTreeMap<i32, i32>, gen: u64) -> bool {
        *self.regions.borrow_mut() = regions;
        self.fold.regions_gen.set(gen);
        let mut want_all = false;
        // round 31: fold commands that waited for the regions of a big document
        if gen == self.edits.get() {
            let waiting: Vec<Deferred> = self.fold.waiting.borrow_mut().drain(..).collect();
            for w in waiting {
                match w {
                    Deferred::All => want_all = true,
                    Deferred::Level(l) => self.fold_level_now(l),
                    Deferred::At(line) => {
                        self.fold_at_now(line);
                    }
                }
            }
        }
        // headers that are no block of the current text anymore are not folded
        self.prune_folds();
        let pending: Vec<i32> = self.fold.pending.borrow_mut().drain(..).collect();
        if !pending.is_empty() {
            let regions: Vec<(i32, i32)> =
                pending.iter().filter_map(|h| self.regions.borrow().get(h).map(|e| (*h, *e))).collect();
            for (s, e) in regions {
                self.add_fold(s, e);
            }
            self.apply_folds();
        }
        self.redraw_margins();
        want_all
    }

    /// Finds the foldable blocks now (explicit fold commands, the demo).
    pub fn recompute_regions(&self) {
        let Some(kind) = self.fold_kind() else {
            if self.set_regions(BTreeMap::new(), self.edits.get()) {
                self.fold_all_at_once();
            }
            return;
        };
        if self.buffer.char_count() <= MAX_SYNC_HIGHLIGHT && kind != Kind::Indent {
            let (s, e) = self.buffer.bounds();
            self.buffer.ensure_highlight(&s, &e);
        }
        let markup = matches!(kind, Kind::Tags { .. });
        let (skip, comments) = if kind == Kind::Indent { (Vec::new(), Vec::new()) } else { syntax_info(&self.buffer, markup) };
        let tab = self.view.tab_width().max(1) as usize;
        let regions = find_regions(kind, &self.text(), &skip, &comments, tab);
        if self.set_regions(regions, self.edits.get()) {
            self.fold_all_at_once();
        }
    }

    /// Makes sure the regions belong to the current text (for fold commands).
    fn ensure_regions(&self) {
        if self.fold.regions_gen.get() != self.edits.get() {
            self.recompute_regions();
        }
    }

    /// Recomputes the regions in a worker thread 0.4 s after the last change.
    pub fn schedule_regions(self: &Rc<Self>) {
        if let Some(id) = self.fold.timer.borrow_mut().take() {
            id.remove();
        }
        let d = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            let Some(d) = d.upgrade() else { return };
            d.fold.timer.borrow_mut().take();
            d.compute_regions_in_background();
        });
        *self.fold.timer.borrow_mut() = Some(id);
    }

    fn compute_regions_in_background(self: &Rc<Self>) {
        let gen = self.edits.get();
        let job = self.fold.job.get() + 1;
        self.fold.job.set(job);
        let Some(kind) = self.fold_kind() else {
            if self.set_regions(BTreeMap::new(), gen) {
                self.fold_all_now();
            }
            return;
        };
        let markup = matches!(kind, Kind::Tags { .. });
        let (skip, comments) = if kind == Kind::Indent { (Vec::new(), Vec::new()) } else { syntax_info(&self.buffer, markup) };
        let tab = self.view.tab_width().max(1) as usize;
        let text = self.text();
        let d = Rc::downgrade(self);
        // round 31: the computation before stops (its result would be thrown away)
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some(old) = self.fold.cancel.replace(Some(stop.clone())) {
            old.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        glib::spawn_future_local(async move {
            let res = gtk::gio::spawn_blocking(move || find_regions_until(kind, &text, &skip, &comments, tab, &|| stop.load(std::sync::atomic::Ordering::SeqCst))).await;
            let (Some(d), Ok(Some(regions))) = (d.upgrade(), res) else { return };
            // a newer computation or an edit in between: that result counts
            if d.fold.job.get() == job && d.edits.get() == gen && d.set_regions(regions, gen) {
                d.fold_all_now();
            }
        });
    }

    fn redraw_margins(&self) {
        self.fold_margin.queue_draw();
        for m in self.fold.margins.borrow().iter() {
            m.queue_draw();
        }
        if let Some(n) = self.line_numbers.borrow().as_ref() {
            n.queue_draw();
        }
    }

    /// The hidden line intervals and fold headers, from the fold marks
    /// (cached until the text or the folds change).
    /// A fold stays a fold while its header is the line right above its
    /// (non-empty) body; deleting the header line or the whole body ends it.
    fn fold_valid(&self, f: &Fold) -> bool {
        if f.header.is_deleted() || f.start.is_deleted() || f.end.is_deleted() {
            return false;
        }
        let buf = &self.buffer;
        let s = buf.iter_at_mark(&f.start);
        let e = buf.iter_at_mark(&f.end);
        e.offset() > s.offset() && buf.iter_at_mark(&f.header).line() + 1 == s.line() && s.starts_line()
    }

    /// Ends folds that edits made invalid (and folds whose header is no
    /// block anymore once the blocks of the current text are known).
    pub fn prune_folds(&self) {
        let regions_current = self.fold.regions_gen.get() == self.edits.get();
        let gone: Vec<Fold> = {
            let regions = self.regions.borrow();
            let mut folds = self.folds.borrow_mut();
            let (keep, gone): (Vec<Fold>, Vec<Fold>) = folds.drain(..).partition(|f| {
                self.fold_valid(f)
                    && (!regions_current || regions.contains_key(&self.buffer.iter_at_mark(&f.header).line()))
            });
            *folds = keep;
            gone
        };
        if !gone.is_empty() {
            for f in &gone {
                self.delete_fold_marks(f);
            }
            self.apply_folds();
        }
    }

    fn hidden(&self) -> Rc<Hidden> {
        if let Some(h) = self.fold.hidden.borrow().as_ref() {
            return h.clone();
        }
        let buf = &self.buffer;
        let mut iv = Vec::new();
        let mut headers = HashSet::new();
        for f in self.folds.borrow().iter() {
            // an invalid fold (header deleted, body empty) is never shown as folded
            if !self.fold_valid(f) {
                continue;
            }
            headers.insert(buf.iter_at_mark(&f.header).line());
            let s = buf.iter_at_mark(&f.start);
            let e = buf.iter_at_mark(&f.end);
            if e.offset() <= s.offset() {
                continue;
            }
            // the end mark sits at the start of the first visible line after the fold
            let el = if e.is_end() && !e.starts_line() { e.line() + 1 } else { e.line() };
            if el > s.line() {
                iv.push((s.line(), el));
            }
        }
        // round 20: hidden lines ("Zeilen ausblenden") are hidden lines too
        if !self.hidden_lines.borrow().is_empty() {
            for (f, l) in self.hidden_blocks() {
                iv.push((f, l + 1));
            }
        }
        let h = Rc::new(Hidden { intervals: merge(iv), headers });
        *self.fold.hidden.borrow_mut() = Some(h.clone());
        h
    }

    /// Forgets the cached hidden lines (the text changed).
    pub fn invalidate_hidden(&self) {
        self.fold.hidden.borrow_mut().take();
    }

    /// True when some line is folded or hidden (issue #65: a long list of
    /// places need not be looked at one by one otherwise).
    pub fn has_hidden_lines(&self) -> bool {
        !self.hidden().intervals.is_empty()
    }

    /// True when `line` is inside a folded (hidden) range.
    pub fn is_line_hidden(&self, line: i32) -> bool {
        let h = self.hidden();
        let i = h.intervals.partition_point(|(s, _)| *s <= line);
        i > 0 && h.intervals[i - 1].1 > line
    }

    pub fn is_folded(&self, header_line: i32) -> bool {
        self.hidden().headers.contains(&header_line)
    }

    /// The region starting on `line`, or the innermost one containing it.
    fn region_for(&self, line: i32) -> Option<(i32, i32)> {
        let regions = self.regions.borrow();
        if let Some(e) = regions.get(&line) {
            return Some((line, *e));
        }
        regions.range(..line).rev().find(|(_, e)| **e >= line).map(|(s, e)| (*s, *e))
    }

    /// Creates the marks of a fold (the tag is applied by `apply_folds`).
    fn add_fold(&self, first: i32, last: i32) -> bool {
        let buf = &self.buffer;
        // whole lines are hidden (so their line numbers disappear too): the body
        // lines; for bracket, markup and comment blocks the closing line stays visible
        let hide_to = if self.fold_kind() == Some(Kind::Indent) { last + 1 } else { last };
        if hide_to <= first + 1 {
            return false;
        }
        let start = buf.iter_at_line(first + 1).unwrap_or_else(|| buf.end_iter());
        let end = buf.iter_at_line(hide_to).unwrap_or_else(|| buf.end_iter());
        if end.offset() <= start.offset() {
            return false;
        }
        let head = buf.iter_at_line(first).unwrap_or_else(|| buf.start_iter());
        self.folds.borrow_mut().push(Fold {
            header: buf.create_mark(None, &head, true),
            start: buf.create_mark(None, &start, true),
            end: buf.create_mark(None, &end, false),
        });
        true
    }

    fn delete_fold_marks(&self, f: &Fold) {
        for m in [&f.start, &f.end, &f.header] {
            if !m.is_deleted() {
                self.buffer.delete_mark(m);
            }
        }
    }

    /// Applies the shared invisible tag to the union of all folds and moves
    /// the cursor out of hidden text.
    fn apply_folds(&self) {
        let buf = &self.buffer;
        let tag = fold_tag(buf);
        let (s, e) = buf.bounds();
        buf.remove_tag(&tag, &s, &e);
        // drop folds whose text was deleted
        let empty: Vec<Fold> = {
            let mut folds = self.folds.borrow_mut();
            let (keep, gone): (Vec<Fold>, Vec<Fold>) = folds.drain(..).partition(|f| self.fold_valid(f));
            *folds = keep;
            gone
        };
        for f in &empty {
            self.delete_fold_marks(f);
        }
        let mut ranges: Vec<(i32, i32)> = self
            .folds
            .borrow()
            .iter()
            .map(|f| (buf.iter_at_mark(&f.start).offset(), buf.iter_at_mark(&f.end).offset()))
            .collect();
        ranges.extend(self.hidden_line_ranges());
        ranges = merge(ranges);
        for (a, b) in ranges {
            buf.apply_tag(&tag, &buf.iter_at_offset(a), &buf.iter_at_offset(b));
        }
        self.invalidate_hidden();
        let line = self.cursor_iter().line();
        if self.is_line_hidden(line) {
            let h = self.hidden();
            let i = h.intervals.partition_point(|(s, _)| *s <= line);
            let (start, end) = h.intervals[i - 1];
            // the line above the hidden block (below it when it starts at the top)
            let header = if start > 0 { start - 1 } else { end };
            if let Some(it) = buf.iter_at_line(header) {
                buf.place_cursor(&it);
            }
        }
        self.redraw_margins();
    }

    /// Round 31 (6): for a big document whose regions are out of date the
    /// command waits for the worker thread (true: it waits) – never a
    /// computation of seconds in the window's thread.
    fn wait_for_regions(self: &Rc<Self>, what: Deferred) -> bool {
        if self.fold.regions_gen.get() == self.edits.get() || self.buffer.char_count() <= SYNC_REGIONS_MAX || self.fold_kind().is_none() {
            return false;
        }
        self.fold.waiting.borrow_mut().push(what);
        if let Some(id) = self.fold.timer.borrow_mut().take() {
            id.remove();
        }
        self.compute_regions_in_background();
        true
    }

    /// Folds the block that starts at `line` (or contains it). False when there is none.
    pub fn fold_at(self: &Rc<Self>, line: i32) -> bool {
        if self.wait_for_regions(Deferred::At(line)) {
            return true;
        }
        self.fold_at_now(line)
    }

    fn fold_at_now(&self, line: i32) -> bool {
        self.ensure_regions();
        let Some((first, last)) = self.region_for(line) else { return false };
        if self.is_folded(first) {
            return true;
        }
        let ok = self.add_fold(first, last);
        if ok {
            self.apply_folds();
        }
        ok
    }

    fn remove_folds_where(&self, pred: impl Fn(i32, i32, i32) -> bool) -> bool {
        let buf = &self.buffer;
        let gone: Vec<Fold> = {
            let mut folds = self.folds.borrow_mut();
            let (gone, keep): (Vec<Fold>, Vec<Fold>) = folds.drain(..).partition(|f| {
                let h = buf.iter_at_mark(&f.header).line();
                let s = buf.iter_at_mark(&f.start).line();
                let e = buf.iter_at_mark(&f.end);
                let e = if e.is_end() && !e.starts_line() { e.line() + 1 } else { e.line() };
                pred(h, s, e)
            });
            *folds = keep;
            gone
        };
        for f in &gone {
            self.delete_fold_marks(f);
        }
        if !gone.is_empty() {
            self.apply_folds();
        }
        !gone.is_empty()
    }

    /// Unfolds the fold whose header is `line`, else the innermost fold containing it.
    pub fn unfold_at(&self, line: i32) -> bool {
        if self.is_folded(line) {
            return self.remove_folds_where(|h, _, _| h == line);
        }
        let innermost = {
            let buf = &self.buffer;
            self.folds
                .borrow()
                .iter()
                .map(|f| (buf.iter_at_mark(&f.header).line(), buf.iter_at_mark(&f.end).line()))
                .filter(|(h, e)| line >= *h && line <= *e)
                .map(|(h, _)| h)
                .max()
        };
        match innermost {
            Some(h) => self.remove_folds_where(|x, _, _| x == h),
            None => false,
        }
    }

    /// Unfolds every fold that hides `line` (jump targets must become visible);
    /// hidden lines there are shown again too (round 20).
    pub fn unfold_containing(&self, line: i32) -> bool {
        if !self.is_line_hidden(line) {
            return false;
        }
        let shown = !self.hidden_lines.borrow().is_empty() && self.reveal_hidden_range(line, line);
        self.remove_folds_where(|_, s, e| line >= s && line < e) || shown
    }

    /// Applies the invisible tag again (hidden lines changed).
    pub fn apply_hidden_tags(&self) {
        self.apply_folds();
    }

    pub fn toggle_fold(self: &Rc<Self>, line: i32) -> bool {
        if self.is_folded(line) {
            self.unfold_at(line)
        } else {
            self.fold_at(line)
        }
    }

    pub fn unfold_all(&self) {
        // (12) a „Alles einklappen“ still folding in portions stops
        self.fold.portions.set(self.fold.portions.get() + 1);
        let folds: Vec<Fold> = self.folds.borrow_mut().drain(..).collect();
        for f in &folds {
            self.delete_fold_marks(f);
        }
        self.fold.pending.borrow_mut().clear();
        self.apply_folds();
    }

    /// Folds every block (one pass; the tag is applied once).
    pub fn fold_all(self: &Rc<Self>) {
        if !self.wait_for_regions(Deferred::All) {
            self.fold_all_now();
        }
    }

    /// Korrekturrunde M (12): many blocks are folded in portions – the outermost
    /// first (the view looks folded after the first portion), the window stays
    /// usable in between; a change of the text ends it (what is folded stays).
    fn fold_all_now(self: &Rc<Self>) {
        self.ensure_regions();
        let folded = self.hidden().headers.clone();
        let regions: Vec<(i32, i32)> = self.regions.borrow().iter().map(|(s, e)| (*s, *e)).collect();
        let mut todo: Vec<(usize, i32, i32)> = regions.iter().zip(depths(&regions)).filter(|((s, _), _)| !folded.contains(s)).map(|(&(s, e), d)| (d, s, e)).collect();
        if todo.len() <= FOLD_PORTION {
            self.fold_all_at_once();
            return;
        }
        todo.sort_by_key(|(d, s, _)| (*d, *s));
        let gen = self.edits.get();
        let run = self.fold.portions.get() + 1;
        self.fold.portions.set(run);
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let tag = {
                let Some(d) = w.upgrade() else { return };
                fold_tag(&d.buffer)
            };
            for part in todo.chunks(FOLD_PORTION) {
                let Some(d) = w.upgrade() else { return };
                if d.edits.get() != gen || d.fold.portions.get() != run {
                    break;
                }
                for &(_, s, e) in part {
                    if d.add_fold(s, e) {
                        let f = d.folds.borrow().last().map(|f| (d.buffer.iter_at_mark(&f.start), d.buffer.iter_at_mark(&f.end)));
                        if let Some((a, b)) = f {
                            d.buffer.apply_tag(&tag, &a, &b);
                        }
                    }
                }
                drop(d);
                glib::timeout_future(std::time::Duration::ZERO).await;
            }
            let Some(d) = w.upgrade() else { return };
            d.invalidate_hidden();
            let line = d.cursor_iter().line();
            if d.is_line_hidden(line) {
                if let Some(it) = d.buffer.iter_at_line(d.hidden_header_of(line)) {
                    d.buffer.place_cursor(&it);
                }
            }
            d.redraw_margins();
        });
    }

    /// The line above the hidden block around `line` (below it when it starts at the top).
    fn hidden_header_of(&self, line: i32) -> i32 {
        let h = self.hidden();
        let i = h.intervals.partition_point(|(s, _)| *s <= line);
        let (start, end) = h.intervals[i - 1];
        if start > 0 {
            start - 1
        } else {
            end
        }
    }

    fn fold_all_at_once(&self) {
        self.ensure_regions();
        let folded = self.hidden().headers.clone();
        let regions: Vec<(i32, i32)> = self.regions.borrow().iter().map(|(s, e)| (*s, *e)).collect();
        for (s, e) in regions {
            if !folded.contains(&s) {
                self.add_fold(s, e);
            }
        }
        self.apply_folds();
    }

    /// Alt+1…8: folds every block at nesting level `level` (1 = outermost).
    pub fn fold_level(self: &Rc<Self>, level: u32) {
        if !self.wait_for_regions(Deferred::Level(level)) {
            self.fold_level_now(level);
        }
    }

    fn fold_level_now(&self, level: u32) {
        self.ensure_regions();
        let folded = self.hidden().headers.clone();
        let regions: Vec<(i32, i32)> = self.regions.borrow().iter().map(|(s, e)| (*s, *e)).collect();
        for (&(s, e), d) in regions.iter().zip(depths(&regions)) {
            if d == level as usize && !folded.contains(&s) {
                self.add_fold(s, e);
            }
        }
        self.apply_folds();
    }

    /// Alt+Shift+1…8: unfolds the folds at nesting level `level`.
    pub fn unfold_level(&self, level: u32) {
        let regions: Vec<(i32, i32)> = self.regions.borrow().iter().map(|(s, e)| (*s, *e)).collect();
        let at_level: HashSet<i32> =
            regions.iter().zip(depths(&regions)).filter(|(_, d)| *d == level as usize).map(|((s, _), _)| *s).collect();
        self.remove_folds_where(|h, _, _| at_level.contains(&h));
    }

    /// Header lines of the folded blocks (for the session).
    pub fn folded_headers(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.hidden().headers.iter().copied().collect();
        v.sort_unstable();
        v
    }

    /// Folds these headers as soon as the regions are known.
    pub fn restore_folds(self: &Rc<Self>, headers: &[i32]) {
        *self.fold.pending.borrow_mut() = headers.to_vec();
        self.schedule_regions();
    }
}

/// Connects a fold margin renderer: ▾ on foldable lines, ▸ on folded ones; a click toggles.
fn connect_margin(doc: &Rc<Document>, r: &sourceview5::GutterRendererPixbuf) {
    let d = Rc::downgrade(doc);
    r.connect_query_data(move |r, _, line| {
        let Some(d) = d.upgrade() else { return };
        let line = line as i32;
        if d.regions.borrow().contains_key(&line) && !d.is_line_hidden(line) {
            r.set_icon_name(Some(if d.is_folded(line) { "pan-end-symbolic" } else { "pan-down-symbolic" }));
        } else {
            r.set_icon_name(None);
        }
    });
    let d = Rc::downgrade(doc);
    r.connect_query_activatable(move |_, iter, _| d.upgrade().is_some_and(|d| d.regions.borrow().contains_key(&iter.line())));
    let d = Rc::downgrade(doc);
    r.connect_activate(move |_, iter, _, _, _, _| {
        if let Some(d) = d.upgrade() {
            d.toggle_fold(iter.line());
        }
    });
}

/// The fold margin of the main view, and keeping the regions up to date.
pub fn attach_fold_margin(doc: &Rc<Document>) {
    connect_margin(doc, &doc.fold_margin);
    let d = Rc::downgrade(doc);
    let prune_queued = Rc::new(std::cell::Cell::new(false));
    let d2 = Rc::downgrade(doc);
    doc.after_bulk.borrow_mut().push(Box::new(move || {
        if let Some(d) = d2.upgrade() {
            d.invalidate_hidden();
            d.schedule_regions();
        }
    }));
    doc.buffer.connect_changed(move |_| {
        if let Some(d) = d.upgrade() {
            d.invalidate_hidden();
            if d.bulk.get() {
                return; // the regions once at the end of the bulk edit
            }
            d.schedule_regions();
            // folds whose header or body was deleted end right after the edit
            if !d.folds.borrow().is_empty() && !prune_queued.replace(true) {
                let (w, q) = (Rc::downgrade(&d), prune_queued.clone());
                glib::idle_add_local_once(move || {
                    q.set(false);
                    if let Some(d) = w.upgrade() {
                        d.prune_folds();
                    }
                });
            }
        }
    });
    let d = Rc::downgrade(doc);
    doc.buffer.connect_language_notify(move |_| {
        if let Some(d) = d.upgrade() {
            d.fold.regions_gen.set(u64::MAX);
            d.schedule_regions();
        }
    });
    // strings and comments become known while GtkSourceView highlights in the background
    let d = Rc::downgrade(doc);
    doc.buffer.connect_highlight_updated(move |_, _, _| {
        if let Some(d) = d.upgrade() {
            // above MAX_SYNTAX_CHARS strings/comments aren't used: nothing to redo
            if d.fold.timer.borrow().is_none() && d.can_fold() && d.buffer.char_count() <= MAX_SYNTAX_CHARS {
                d.schedule_regions();
            }
        }
    });
}

/// A fold margin for a further view of the same document (F8).
pub fn attach_extra_margin(doc: &Rc<Document>, view: &sourceview5::View) {
    let r = crate::kview::new_pixbuf_renderer();
    r.set_width_request(16);
    sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left).insert(&r, 50);
    connect_margin(doc, &r);
    doc.fold.margins.borrow_mut().push(r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_outside_strings_and_comments() {
        let text = "fn a() {\n    let s = \"{\";\n    if x {\n        y();\n    }\n}\n";
        // the "{" in the string (chars 21..24) must be ignored
        let s_start = text.find('"').unwrap();
        let skip = vec![(text[..s_start].chars().count(), text[..s_start].chars().count() + 3)];
        assert_eq!(bracket_regions(text, &skip), vec![(0, 5), (2, 4)]);
        // without the skip range the stray "{" breaks the outer block
        assert_ne!(bracket_regions(text, &[]), vec![(0, 5), (2, 4)]);
    }

    #[test]
    fn one_line_brackets_are_not_regions() {
        assert!(bracket_regions("f(a, b) { x }\n", &[]).is_empty());
        assert_eq!(bracket_regions("call(\n  1,\n)\n", &[]), vec![(0, 2)]);
    }

    #[test]
    fn indentation_and_depths() {
        let text = "def a():\n    if b:\n        c()\n\n    d()\ne()\n";
        let r = indent_regions(text, 4);
        assert_eq!(r, vec![(0, 4), (1, 2)]);
        assert_eq!(depths(&r), vec![1, 2]);
        // tabs count with the tab width
        assert_eq!(indent_regions("a\n\tb\n", 4), vec![(0, 1)]);
        // siblings and a later outer block
        assert_eq!(depths(&[(0, 9), (1, 3), (4, 6), (10, 12)]), vec![1, 2, 2, 1]);
        // "} else {": the next block starts on the line the previous one ends
        assert_eq!(depths(&[(0, 4), (4, 8)]), vec![1, 1]);
    }

    #[test]
    fn xml_elements_and_html_void_tags() {
        let xml = "<a>\n  <b x=\"1>2\">\n    t\n  </b>\n  <c/>\n</a>\n";
        assert_eq!(tag_regions(xml, &[], false), vec![(0, 5), (1, 3)]);
        let html = "<div>\n<br>\n<P>\n</p>\n</div>\n";
        assert_eq!(tag_regions(html, &[], true), vec![(0, 4), (2, 3)]);
        // comments (given as skip ranges) are ignored
        let c = "<!-- <x>\n -->\n<y>\n</y>\n";
        assert_eq!(tag_regions(c, &[(0, 13)], false), vec![(2, 3)]);
        // CDATA and script contents are not markup
        let cd = "<a>\n<![CDATA[ <b>\n x ]]>\n</a>\n";
        assert_eq!(tag_regions(cd, &[], false), vec![(0, 3)]);
        let sc = "<body>\n<script>\nif (a<b) { x = \"<div>\"; }\n</script>\n</body>\n";
        assert_eq!(tag_regions(sc, &[], true), vec![(0, 4), (1, 3)]);
    }

    #[test]
    fn comments_become_regions() {
        let map = find_regions(Kind::Brackets, "/*\n x\n*/\nf()\n", &[(0, 8)], &[(0, 2)], 4);
        assert_eq!(map.into_iter().collect::<Vec<_>>(), vec![(0, 2)]);
    }

    #[test]
    fn big_indentation_is_linear() {
        let mut text = String::new();
        for i in 0..20_000 {
            text.push_str(&" ".repeat(i % 40));
            text.push_str("x\n");
        }
        let t = std::time::Instant::now();
        let r = indent_regions(&text, 4);
        assert!(!r.is_empty());
        let d = depths(&r);
        assert_eq!(d.len(), r.len());
        assert!(t.elapsed().as_secs_f64() < 2.0);
    }
}

/// Keeps the width of a line number column fitting the number of lines;
/// returns the buffer handler (the second view disconnects it when it closes
/// and calls this again when it opens).
pub fn watch_number_width(doc: &Rc<Document>, numbers: &sourceview5::GutterRendererText) -> glib::SignalHandlerId {
    let nr = numbers.downgrade();
    let digits = Rc::new(std::cell::Cell::new(0usize));
    let resize = Rc::new(move |d: &Document| {
        let Some(nr) = nr.upgrade() else { return };
        let n = (d.buffer.line_count().max(1) as f64).log10() as usize + 1;
        if digits.get() != n {
            let (w, _) = sourceview5::prelude::GutterRendererTextExt::measure(&nr, &"0".repeat(n.max(2)));
            // issue #51: the digits and NUMBER_PAD on each side (was 6 + 6)
            nr.set_width_request(w + 2 * NUMBER_PAD);
            // (not measurable yet – a column of a view not shown yet: again
            // when it is mapped)
            if w > 0 {
                digits.set(n);
            }
        }
    });
    resize(doc);
    // issue #51: the second view's column (F8) is made before it can measure –
    // it kept 8 px until the number of digits changed
    let (r2, d3) = (resize.clone(), Rc::downgrade(doc));
    numbers.connect_map(move |_| {
        if let Some(d) = d3.upgrade() {
            r2(&d);
        }
    });
    let d2 = Rc::downgrade(doc);
    doc.buffer.connect_changed(move |_| {
        if let Some(d) = d2.upgrade() {
            resize(&d);
        }
    })
}

/// Kladde++'s own line number and bookmark columns for a view. GtkSourceView's
/// built-in columns would draw the numbers and marks of folded (hidden) lines
/// on top of each other; these leave hidden lines empty. Returns the line
/// number column (the caller decides where to keep it).
pub fn attach_gutter(
    doc: &Rc<Document>,
    view: &sourceview5::View,
    with_bookmarks: bool,
) -> (sourceview5::GutterRendererText, glib::SignalHandlerId) {
    view.set_show_line_numbers(false);
    view.set_show_line_marks(false);
    let gutter = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);

    let numbers = crate::kview::new_text_renderer();
    numbers.set_xalign(1.0);
    numbers.set_xpad(NUMBER_PAD);
    numbers.add_css_class("kladde-line-numbers");
    let handler = watch_number_width(doc, &numbers);
    let d = Rc::downgrade(doc);
    numbers.connect_query_data(move |r, _, line| {
        let Some(d) = d.upgrade() else { return };
        let line = line as i32;
        if d.is_line_hidden(line) {
            r.set_text("");
        } else if d.cursor_iter().line() == line {
            r.set_markup(&format!("<b>{}</b>", line + 1));
        } else {
            r.set_text(&(line + 1).to_string());
        }
    });
    gutter.insert(&numbers, -30);

    if with_bookmarks {
        // issue #51: ONE column for bookmarks and the markers of hidden lines
        // (before, the hidden lines had a 16 px column of their own that was
        // empty almost always); without the bookmark column (setting) it shows
        // only while lines are hidden
        let marks = crate::kview::new_pixbuf_renderer();
        marks.set_width_request(MARKS_WIDTH);
        marks.add_css_class(MARKS_CLASS);
        let d = Rc::downgrade(doc);
        marks.connect_query_data(move |r, _, line| {
            let Some(d) = d.upgrade() else { return };
            let (icon, badge) = marks_for_line(&d, line as i32);
            r.set_icon_name(icon);
            // issue #57: a bookmark under another symbol shows as a badge on it
            if badge {
                BADGE.with(|b| r.overlay_paintable(b));
            }
        });
        marks.connect_query_activatable(|_, _, _| true);
        let d = Rc::downgrade(doc);
        marks.connect_activate(move |r, iter, _, button, _, n| {
            if button == 1 && n == 1 {
                if let Some(d) = d.upgrade() {
                    // the marker of a hidden block shows it; elsewhere a bookmark
                    if !(!d.hidden_lines.borrow().is_empty() && d.hidden_marker_line(iter.line()) && d.reveal_hidden_at(iter.line())) {
                        d.toggle_bookmark(iter.line());
                    }
                    r.queue_draw();
                }
            }
        });
        marks.set_visible(marks_column_shown(doc));
        gutter.insert(&marks, -20);
    }
    (numbers, handler)
}

/// Issues #51, #57: what the column shows on `line` – its symbol (the marker of a
/// hidden block before a comparison's before a bookmark) and whether a bookmark
/// lies under it: then a badge on the symbol shows it. Before (#51 → #57) a
/// bookmark on such a line was not to be seen; a click on it changed nothing
/// visible. The column stays one symbol wide (16 px).
pub fn marks_for_line(d: &Document, line: i32) -> (Option<&'static str>, bool) {
    let bookmark = !d.is_line_hidden(line) && !d.buffer.source_marks_at_line(line, Some("bookmark")).is_empty();
    if !d.hidden_lines.borrow().is_empty() && d.hidden_marker_line(line) {
        (Some("view-reveal-symbolic"), bookmark)
    } else if let Some(i) = crate::compareui::mark_icon(d, line) {
        (Some(i), bookmark)
    } else if bookmark {
        (Some("user-bookmarks-symbolic"), false)
    } else {
        (None, false)
    }
}

thread_local! {
    static BADGE: Badge = glib::Object::new();
}

mod badge_imp {
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use gtk::{gdk, glib, gsk};

    #[derive(Default)]
    pub struct Badge;

    #[glib::object_subclass]
    impl ObjectSubclass for Badge {
        const NAME: &'static str = "KladdeBookmarkBadge";
        type Type = super::Badge;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for Badge {}

    impl PaintableImpl for Badge {
        /// A small bookmark ribbon in the top right corner of the symbol (the
        /// blue of the bookmarks' line background), with a light edge so that
        /// it stands out on the symbol in the light and the dark style.
        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else { return };
            let (w, h) = ((width * 0.5).max(5.0) as f32, (height * 0.7).max(7.0) as f32);
            let x = width as f32 - w;
            let ribbon = |grow: f32| {
                let p = gsk::PathBuilder::new();
                p.move_to(x - grow, -grow);
                p.line_to(x + w + grow, -grow);
                p.line_to(x + w + grow, h + grow);
                p.line_to(x + w / 2.0, h * 0.7);
                p.line_to(x - grow, h + grow);
                p.close();
                p.to_path()
            };
            snapshot.append_fill(&ribbon(1.0), gsk::FillRule::Winding, &gdk::RGBA::new(1.0, 1.0, 1.0, 0.9));
            snapshot.append_fill(&ribbon(0.0), gsk::FillRule::Winding, &gdk::RGBA::new(0.21, 0.52, 0.89, 1.0));
        }
    }
}

glib::wrapper! {
    /// Issue #57: the badge of a bookmark on another symbol of the column.
    pub struct Badge(ObjectSubclass<badge_imp::Badge>) @implements gtk::gdk::Paintable;
}

/// Issue #51: the space on each side of the line numbers (logical pixels).
pub const NUMBER_PAD: i32 = 4;
/// Issue #51: the column of bookmarks and hidden-line markers.
pub const MARKS_WIDTH: i32 = 16;
pub const MARKS_CLASS: &str = "kladde-marks-column";

thread_local! {
    /// Issue #51: the setting "Lesezeichenspalte" (Notepad++: Display bookmark)
    static BOOKMARK_MARGIN: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Issue #51: the bookmark column on or off (configure_view).
pub fn set_bookmark_margin(on: bool) {
    BOOKMARK_MARGIN.with(|b| b.set(on));
}

/// Whether the column of `doc` shows: switched on, or lines are hidden (their
/// marker needs it), or it is compared (the symbols of the comparison).
pub fn marks_column_shown(doc: &Document) -> bool {
    BOOKMARK_MARGIN.with(|b| b.get()) || !doc.hidden_lines.borrow().is_empty() || crate::compareui::comparing(doc)
}

/// Issue #51: the gutter renderers of `view` with the CSS class `class`.
pub fn gutter_parts(view: &sourceview5::View, class: &str) -> Vec<gtk::Widget> {
    let gutter = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let mut out = Vec::new();
    let mut c = gutter.first_child();
    while let Some(w) = c {
        if w.has_css_class(class) {
            out.push(w.clone());
        }
        c = w.next_sibling();
    }
    out
}

/// Issue #51: GtkSourceView's own mark column (18 px). Kladde++ draws
/// bookmarks, the markers of hidden lines and the symbols of a comparison in
/// its own column; GtkSourceView's stays hidden. Before, it was always there
/// – empty, or with every bookmark a second time. ("show line marks" stays
/// on: the coloured line backgrounds of the marks need it.)
pub fn show_builtin_marks(view: &sourceview5::View, on: bool) {
    let gutter = sourceview5::prelude::ViewExt::gutter(view, gtk::TextWindowType::Left);
    let mut c = gutter.first_child();
    while let Some(w) = c {
        if w.type_().name() == "GtkSourceGutterRendererMarks" {
            w.set_visible(on);
        }
        c = w.next_sibling();
    }
}

/// Issue #51: the bookmark column of every view of `doc` shown or not.
pub fn sync_marks_column(doc: &Document) {
    let on = marks_column_shown(doc);
    for v in doc.views() {
        for w in gutter_parts(&v, MARKS_CLASS) {
            w.set_visible(on);
        }
    }
}
