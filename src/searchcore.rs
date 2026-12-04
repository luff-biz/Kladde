// SPDX-License-Identifier: GPL-3.0-or-later
//! Search without GTK widgets: query building (normal, extended with \n \t …,
//! regular expression), matching in a text and walking a folder (find in files).
//!
//! Regular expressions use GLib's GRegex – PCRE2, the same engine as the search
//! in the document (GtkSourceView) – so back references, lookaround and the
//! "." option behave the same in "Alle finden", "In Dateien suchen" and
//! "Markieren". A compiled GRegex stays in its thread: `Pattern` (Send) is
//! checked once and compiled again where it is used (`Pattern::matcher`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::glib;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    /// \n \r \t \0 \\ \xHH \uHHHH are replaced by the characters
    Extended,
    Regex,
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    pub text: String,
    pub mode: Mode,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// regular expressions: "." also finds line breaks
    pub dot_all: bool,
}

/// "Erweitert" for searching in Kladde++'s text (line breaks are "\n" there):
/// like Notepad++, \r\n and \r find line breaks too.
/// A regex replacement: its "\n" escapes become the document's line ending
/// ("\r\n" in a CRLF file); "\\n" (an escaped backslash) stays.
pub fn eol_escapes(r: &str, eol: crate::textio::Eol) -> String {
    let nl = match eol {
        crate::textio::Eol::Lf => "\\n",
        crate::textio::Eol::CrLf => "\\r\\n",
        crate::textio::Eol::Cr => "\\r",
    };
    let mut out = String::with_capacity(r.len() + 8);
    let mut it = r.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                // "\r\n" is one line break too (round 20)
                Some('r') if it.clone().take(2).collect::<String>() == "\\n" => {
                    it.next();
                    it.next();
                    out.push_str(nl);
                }
                Some('n') => out.push_str(nl),
                Some(n) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn unescape_search(s: &str) -> String {
    unescape_extended(s).replace("\r\n", "\n").replace('\r', "\n")
}

/// Turns the escapes of the "extended" search mode into characters.
pub fn unescape_extended(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some(k @ ('x' | 'u')) => {
                let n = if k == 'x' { 2 } else { 4 };
                let hex: String = (0..n).filter_map(|_| it.next_if(|c| c.is_ascii_hexdigit())).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(ch) if hex.len() == n => out.push(ch),
                    _ => {
                        out.push('\\');
                        out.push(k);
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A checked search pattern; it can go to another thread (`matcher` there).
#[derive(Clone, Debug)]
pub struct Pattern {
    pattern: String,
    flags: glib::RegexCompileFlags,
}

/// A compiled pattern (GRegex, PCRE2); stays in the thread that made it.
pub struct Matcher(glib::Regex);

impl Pattern {
    pub fn matcher(&self) -> Matcher {
        // checked when the pattern was built, so this compiles
        Matcher(compile(&self.pattern, self.flags).expect("pattern was checked"))
    }
}

fn compile(pattern: &str, flags: glib::RegexCompileFlags) -> Result<glib::Regex, String> {
    match glib::Regex::new(pattern, flags, glib::RegexMatchFlags::empty()) {
        Ok(Some(r)) => Ok(r),
        Ok(None) => Err(crate::i18n::t("Ungültiger regulärer Ausdruck").into()),
        Err(e) => Err(crate::tr!("Ungültiger regulärer Ausdruck: {}", e.message())),
    }
}

/// The pattern text as the search in the document gets it: a regular
/// expression starts with "(*ANYCRLF)" (round 20: ^ $ never fall between CR
/// and LF of a CRLF line end), its "\n" / "\r\n" outside character classes
/// become "\R" (one line break, whatever it is), and with the "." option "(?s)".
pub fn document_pattern(text: &str, regex: bool, dot_all: bool) -> String {
    if !regex {
        return text.to_string();
    }
    format!("{}{}", if dot_all { "(?s)" } else { "" }, newline_escapes(text))
}

/// "\r\n" and "\n" outside [...] become "\R" (any line break, CRLF as one).
pub fn newline_escapes(p: &str) -> String {
    let c: Vec<char> = p.chars().collect();
    let mut out = String::with_capacity(p.len() + 8);
    let mut class = false;
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' if i + 1 < c.len() => {
                if !class && c[i + 1] == 'r' && c.get(i + 2) == Some(&'\\') && c.get(i + 3) == Some(&'n') {
                    out.push_str("\\R");
                    i += 4;
                    continue;
                }
                if !class && c[i + 1] == 'n' {
                    out.push_str("\\R");
                } else {
                    out.push(c[i]);
                    out.push(c[i + 1]);
                }
                i += 2;
                continue;
            }
            '[' if !class => class = true,
            ']' if class => class = false,
            _ => {}
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// "$1" … "$9", "${name}" in a regex replacement as GRegex's "\1", "\g<name>";
/// "$$" is a "$" (round 20: like Notepad++, both forms work); issue #15: "$&"
/// is the whole match like "$0" (Notepad++/Boost).
pub fn dollar_refs(r: &str) -> String {
    let c: Vec<char> = r.chars().collect();
    let mut out = String::with_capacity(r.len());
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' if i + 1 < c.len() => {
                out.push(c[i]);
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            '$' if c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) => {
                out.push('\\');
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            '$' if c.get(i + 1) == Some(&'{') => {
                if let Some(end) = c[i + 2..].iter().position(|x| *x == '}') {
                    let name: String = c[i + 2..i + 2 + end].iter().collect();
                    out.push_str(&format!("\\g<{name}>"));
                    i += 3 + end;
                    continue;
                }
            }
            '$' if c.get(i + 1) == Some(&'$') => {
                out.push('$');
                i += 2;
                continue;
            }
            '$' if c.get(i + 1) == Some(&'&') => {
                out.push_str("\\0");
                i += 2;
                continue;
            }
            _ => {}
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

pub fn build_regex(q: &Query) -> Result<Pattern, String> {
    if q.text.is_empty() {
        return Err(crate::i18n::t("Der Suchtext ist leer").into());
    }
    let pattern = match q.mode {
        // (*ANYCRLF) is added below; "\n" as any line break (round 20)
        Mode::Regex => newline_escapes(&q.text),
        Mode::Normal => literal_pattern(&q.text),
        Mode::Extended => {
            let t = unescape_search(&q.text);
            if t.contains('\0') {
                return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht gesucht werden").into());
            }
            literal_pattern(&t)
        }
    };
    // Paket F: the extra word characters of the preferences count as word
    let pattern = if q.whole_word { crate::wordchars::whole_word_pattern(&pattern) } else { pattern };
    // (CRLF is searched as LF – see `Crlf`; a lone CR is a line end too)
    let mut flags = glib::RegexCompileFlags::MULTILINE | glib::RegexCompileFlags::OPTIMIZE | glib::RegexCompileFlags::NEWLINE_CR | glib::RegexCompileFlags::NEWLINE_RESERVED1; // = G_REGEX_NEWLINE_ANYCRLF
    if !q.case_sensitive {
        flags |= glib::RegexCompileFlags::CASELESS;
    }
    if q.dot_all && q.mode == Mode::Regex {
        flags |= glib::RegexCompileFlags::DOTALL;
    }
    compile(&pattern, flags)?;
    Ok(Pattern { pattern, flags })
}

/// A literal search text as a pattern; each line break in it (CRLF, CR or LF)
/// finds any line break (round 20).
fn literal_pattern(t: &str) -> String {
    crate::textio::normalize_eol(t).split('\n').map(|p| glib::Regex::escape_string(p).to_string()).collect::<Vec<_>>().join("\\R")
}

/// The message for a PCRE2 error while matching (match/depth/heap limit …).
/// Issue #36: whether a GRegex error is a failed match (PCRE2 gave up: match
/// limit, too costly) – not an invalid expression.
pub fn is_match_error(e: &glib::Error) -> bool {
    use glib::translate::ToGlibPtr;
    let raw: *const glib::ffi::GError = e.to_glib_none().0;
    // SAFETY: a valid GError of the glib::Error; g_regex_error_quark is a plain query
    unsafe { (*raw).domain == glib::ffi::g_regex_error_quark() && (*raw).code == glib::ffi::G_REGEX_ERROR_MATCH }
}

pub fn match_error_text(message: &str) -> String {
    let m = message.to_lowercase();
    if m.contains("limit") || m.contains("recursion") || m.contains("stack") || m.contains("heap") {
        crate::i18n::t("Suche abgebrochen: Ausdruck zu aufwendig").to_string()
    } else {
        crate::tr!("Suche abgebrochen: {message}")
    }
}

/// Byte ranges of all non-empty matches, in order (`f` returns false to stop).
/// An error of PCRE2 (e.g. "match limit exceeded") is returned with the byte
/// position where the failed attempt started – never swallowed. GLib is called
/// directly: glib-rs' `match_full` asserts (panics in debug builds) when GLib
/// returns a match info together with an error.
fn for_each_match(m: &Matcher, text: &glib::GStr, mut f: impl FnMut(usize, usize) -> bool) -> Result<(), (usize, String)> {
    use glib::translate::{from_glib_full, ToGlibPtr};
    let mut last_end = 0usize;
    // SAFETY: plain GRegex API on a valid regex and a NUL-terminated string that
    // outlive the match info; the match info and the error are freed here.
    unsafe {
        let mut info: *mut glib::ffi::GMatchInfo = std::ptr::null_mut();
        let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
        let regex: *mut glib::ffi::GRegex = m.0.to_glib_none().0;
        glib::ffi::g_regex_match_full(regex, text.as_ptr(), text.len() as isize, 0, 0, &mut info, &mut err);
        let result = loop {
            if !err.is_null() {
                let e: glib::Error = from_glib_full(err);
                break Err((last_end, match_error_text(e.message())));
            }
            if info.is_null() || glib::ffi::g_match_info_matches(info) == 0 {
                break Ok(());
            }
            let (mut s, mut e) = (0i32, 0i32);
            if glib::ffi::g_match_info_fetch_pos(info, 0, &mut s, &mut e) != 0 && e > s {
                last_end = e as usize;
                if !f(s as usize, e as usize) {
                    break Ok(());
                }
            }
            glib::ffi::g_match_info_next(info, &mut err);
        };
        if !info.is_null() {
            glib::ffi::g_match_info_free(info);
        }
        result
    }
}

/// A text with every CRLF as LF, and the way back to the original positions
/// (round 20: PCRE2 sees each CRLF as one line end – "$", "\s+$", "^\r?\n"
/// never fall between CR and LF; a lone CR stays a line end of its own).
pub struct Crlf {
    pub text: String,
    /// positions (in `text`) of the LFs whose CR was taken out
    removed: Vec<usize>,
}

impl Crlf {
    pub fn new(t: &str) -> Crlf {
        if !t.contains("\r\n") {
            return Crlf { text: t.to_string(), removed: Vec::new() };
        }
        let mut text = String::with_capacity(t.len());
        let mut removed = Vec::new();
        let mut rest = t;
        while let Some(i) = rest.find("\r\n") {
            text.push_str(&rest[..i]);
            removed.push(text.len());
            text.push('\n');
            rest = &rest[i + 2..];
        }
        text.push_str(rest);
        Crlf { text, removed }
    }
    /// The original byte position of position `p` (a CR before an LF belongs to it).
    pub fn orig(&self, p: usize) -> usize {
        p + self.removed.partition_point(|r| *r < p)
    }
    /// The position in `text` of original byte position `o` (issue #33).
    pub fn norm(&self, o: usize) -> usize {
        // the i-th removed CR stood at removed[i] + i in the original (increasing)
        let (mut lo, mut hi) = (0usize, self.removed.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.removed[mid] + mid < o {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        o - lo
    }
}

/// Issue #33: the ONE preparation of a replacement text (search bar, "In
/// Dateien ersetzen", macros, MCP): "Erweitert" escapes (\t, \x41 …) are
/// resolved, literal line breaks become one `eol` each, and in regex mode the
/// escapes "\n" / "\r\n" too. The references ($1, $&, \1, ${name}) are filled
/// in per match by `replacements_from`.
pub fn replacement_text(r: &str, mode: Mode, eol: crate::textio::Eol) -> String {
    let r = match mode {
        Mode::Extended => unescape_search(r),
        _ => r.to_string(),
    };
    let r = crate::textio::with_eol(&crate::textio::normalize_eol(&r), eol);
    match mode {
        Mode::Regex => eol_escapes(&r, eol),
        _ => r,
    }
}

/// Every match with its replacement: (start, end, new text) in bytes of
/// `text`. `expand`: the replacement's references (\0…\9, \g<n>, $1, named
/// groups) are filled in by GRegex – the engine of the search; otherwise it
/// is taken literally. At most `max` (then the second value is true); stops
/// when `cancel` is set (third value true). Empty matches ("^", "$") are
/// replacements too (round 20).
pub fn replacements_cancellable(
    m: &Matcher,
    text: &str,
    replacement: &str,
    expand: bool,
    max: usize,
    cancel: &AtomicBool,
) -> Result<(Vec<(usize, usize, String)>, bool, bool), String> {
    replacements_from(m, text, replacement, expand, 0, max, cancel)
}

/// `replacements_cancellable` from byte `start` of `text` on (issue #33: one
/// replacement at the selection – the text before it still counts for "^",
/// "\b" and lookbehind).
pub fn replacements_from(
    m: &Matcher,
    text: &str,
    replacement: &str,
    expand: bool,
    start: usize,
    max: usize,
    cancel: &AtomicBool,
) -> Result<(Vec<(usize, usize, String)>, bool, bool), String> {
    let replacement = if expand { dollar_refs(replacement) } else { replacement.to_string() };
    let replacement = replacement.as_str();
    let mut stopped = false;
    use glib::translate::{from_glib_full, ToGlibPtr};
    let norm = Crlf::new(text);
    let gtext = glib::GString::from(norm.text.as_str());
    let grep = glib::GString::from(replacement);
    let mut out = Vec::new();
    let mut more = false;
    // SAFETY: plain GRegex API on a valid regex and NUL-terminated strings that
    // outlive the match info; match info, errors and expanded strings are freed.
    unsafe {
        let mut info: *mut glib::ffi::GMatchInfo = std::ptr::null_mut();
        let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
        let regex: *mut glib::ffi::GRegex = m.0.to_glib_none().0;
        glib::ffi::g_regex_match_full(regex, gtext.as_ptr(), gtext.len() as isize, norm.norm(start) as i32, 0, &mut info, &mut err);
        let result = loop {
            if !err.is_null() {
                let e: glib::Error = from_glib_full(err);
                break Err(match_error_text(e.message()));
            }
            if info.is_null() || glib::ffi::g_match_info_matches(info) == 0 {
                break Ok(());
            }
            let (mut s, mut e) = (0i32, 0i32);
            if out.len() % 256 == 255 && cancel.load(Ordering::Relaxed) {
                stopped = true;
                break Ok(());
            }
            if glib::ffi::g_match_info_fetch_pos(info, 0, &mut s, &mut e) != 0 && e >= s {
                if out.len() >= max {
                    more = true;
                    break Ok(());
                }
                let new = if expand {
                    let mut xerr: *mut glib::ffi::GError = std::ptr::null_mut();
                    let p = glib::ffi::g_match_info_expand_references(info, grep.as_ptr(), &mut xerr);
                    if !xerr.is_null() {
                        let e: glib::Error = from_glib_full(xerr);
                        break Err(crate::tr!("Ersetzung ungültig: {}", e.message()));
                    }
                    let g: glib::GString = from_glib_full(p);
                    g.to_string()
                } else {
                    replacement.to_string()
                };
                out.push((norm.orig(s as usize), norm.orig(e as usize), new));
            }
            glib::ffi::g_match_info_next(info, &mut err);
        };
        if !info.is_null() {
            glib::ffi::g_match_info_free(info);
        }
        result.map(|_| (out, more, stopped))
    }
}

/// One match: 0-based line, column and length in characters. `line_text`
/// is the line (or, for very long lines, an excerpt around the match);
/// `text_col` is where the match starts in `line_text`.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub line: usize,
    pub column: usize,
    pub length: usize,
    pub line_text: String,
    pub text_col: usize,
}

const LINE_TEXT_MAX: usize = 300;
/// Characters shown before the match in an excerpt of a long line.
const EXCERPT_BEFORE: usize = 80;

/// All matches in `text` (at most `max`).
#[cfg(test)]
pub fn search_text(re: &Pattern, text: &str, max: usize) -> Vec<Hit> {
    search_text_cancellable(&re.matcher(), text, max, &AtomicBool::new(false)).map(|r| r.0).unwrap_or_default()
}

/// All matches in `text` (at most `max`); stops early when `cancel` is set
/// (then the second value is true). Line and column are counted
/// incrementally, so a 10 MB single-line file costs one pass. Err: PCRE2
/// gave up ("Suche abgebrochen: Ausdruck zu aufwendig (ab Zeile n)").
pub fn search_text_cancellable(re: &Matcher, text: &str, max: usize, cancel: &AtomicBool) -> Result<(Vec<Hit>, bool), String> {
    // CRLF as LF (lines and columns stay the same: the CR is at the line's end)
    let norm = Crlf::new(text);
    let text = norm.text.as_str();
    let mut hits = Vec::new();
    let mut stopped = false;
    let gtext = glib::GString::from(text);
    let mut line = 0usize;
    let mut line_start = 0usize; // byte offset of the current line
    let mut line_end = text.find('\n').unwrap_or(text.len());
    let (mut col_pos, mut col_chars) = (0usize, 0usize);
    // the current line's text, when it is short enough to be shown whole
    let mut whole: Option<String> = None;
    let mut k = 0usize;
    // empty matches (e.g. "^") are not useful results: skipped in for_each_match
    let failed = for_each_match(re, gtext.as_gstr(), |m_start, m_end| {
        if k % 256 == 0 && cancel.load(Ordering::Relaxed) {
            stopped = true;
            return false;
        }
        k += 1;
        let m = (m_start, m_end);
        if m.0 > line_end {
            let seg = &text[line_end..m.0];
            line += seg.bytes().filter(|b| *b == b'\n').count();
            line_start = line_end + seg.rfind('\n').unwrap_or(0) + 1;
            line_end = text[line_start..].find('\n').map(|i| line_start + i).unwrap_or(text.len());
            col_pos = line_start;
            col_chars = 0;
            whole = None;
        }
        col_chars += text[col_pos..m.0].chars().count();
        col_pos = m.0;
        let length = text[m.0..m.1].chars().count();
        let line_str = text[line_start..line_end].strip_suffix('\r').unwrap_or(&text[line_start..line_end]);
        let (line_text, text_col) = if line_str.len() <= LINE_TEXT_MAX {
            let t = whole.get_or_insert_with(|| line_str.to_string()).clone();
            (t, col_chars)
        } else {
            // a window around the match
            let before = &text[line_start..m.0];
            let from = before.char_indices().rev().nth(EXCERPT_BEFORE - 1).map(|(i, _)| line_start + i).unwrap_or(line_start);
            let mut t = String::new();
            let mut col = text[from..m.0].chars().count();
            if from > line_start {
                t.push('…');
                col += 1;
            }
            let mut rest = line_str.get(from - line_start..).unwrap_or("").chars();
            t.extend(rest.by_ref().take(LINE_TEXT_MAX));
            if rest.next().is_some() {
                t.push('…');
            }
            (t, col)
        };
        hits.push(Hit { line, column: col_chars, length, line_text, text_col });
        hits.len() < max
    });
    if let Err((at, msg)) = failed {
        let line = text.as_bytes()[..at.min(text.len())].iter().filter(|b| **b == b'\n').count() + 1;
        return Err(crate::tr!("{msg} (ab Zeile {line})"));
    }
    Ok((hits, stopped))
}

#[derive(Clone, Debug)]
pub struct FolderOptions {
    pub subfolders: bool,
    /// also hidden files and folders (round 18; "In Dateien suchen/ersetzen")
    pub hidden: bool,
    pub gitignore: bool,
    /// e.g. ["*.rs", "*.txt"]; empty = all files
    pub filters: Vec<String>,
}

/// Matches in one file.
#[derive(Clone, Debug)]
pub struct FileHits {
    pub path: PathBuf,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub files_searched: usize,
    pub files_skipped: usize,
    pub matches: usize,
    pub cancelled: bool,
    pub limit_reached: bool,
    /// files where PCRE2 gave up: "file: message (ab Zeile n)"
    pub errors: Vec<String>,
}

const MAX_FILE: u64 = 16 * 1024 * 1024;
pub const MAX_MATCHES: usize = 20_000;

/// A file for "In Dateien suchen": only a regular file (a FIFO that took its
/// place never blocks), at most `max` bytes (round 19).
pub fn read_file_for_search(path: &Path, max: u64) -> Option<Vec<u8>> {
    crate::safeopen::read_regular(path, max).ok().map(|(b, _)| b)
}

/// Splits "*.rs *.txt; *.md" into globs.
pub fn parse_filters(s: &str) -> Vec<String> {
    s.split([' ', ';', ','])
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(String::from)
        .collect()
}

/// Searches every text file below `root`. Hidden files, binary files (NUL
/// bytes), files over 16 MB and – when wanted – what .gitignore excludes are
/// skipped. `cancel` stops the search; `sink` gets every file with matches.
pub fn search_folder(
    root: &Path,
    re: &Pattern,
    opts: &FolderOptions,
    cancel: &AtomicBool,
    mut sink: impl FnMut(FileHits),
) -> Result<Summary, String> {
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(!opts.hidden)
        .follow_links(false)
        .git_ignore(opts.gitignore)
        .git_exclude(opts.gitignore)
        .git_global(opts.gitignore)
        .ignore(opts.gitignore)
        .parents(opts.gitignore)
        .require_git(false)
        .max_depth(if opts.subfolders { None } else { Some(1) });
    if !opts.filters.is_empty() {
        let mut ob = ignore::overrides::OverrideBuilder::new(root);
        for f in &opts.filters {
            ob.add(f).map_err(|e| crate::tr!("Ungültiger Filter „{f}“: {e}"))?;
        }
        builder.overrides(ob.build().map_err(|e| e.to_string())?);
    }
    let mut summary = Summary::default();
    let re = re.matcher();
    for entry in builder.build() {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        // hidden files and folders stay out, also when a file filter is set
        // (the filter list would otherwise override the hidden-file rule)
        let hidden = path
            .strip_prefix(root)
            .map(|rel| rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')))
            .unwrap_or(false);
        if hidden && !opts.hidden {
            continue;
        }
        if entry.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) {
            summary.files_skipped += 1;
            continue;
        }
        let Some(bytes) = read_file_for_search(path, MAX_FILE) else {
            summary.files_skipped += 1;
            continue;
        };
        // binary files (NUL bytes outside UTF-16 text) are skipped
        let Ok(mut decoded) = crate::textio::decode(&bytes, None) else {
            summary.files_skipped += 1;
            continue;
        };
        // issue #35: invalid bytes kept as placeholders are U+FFFD in the results
        if decoded.raw_bytes > 0 {
            decoded.text = crate::rawbytes::visible(&decoded.text).into_owned();
        }
        summary.files_searched += 1;
        let left = MAX_MATCHES.saturating_sub(summary.matches);
        let (hits, stopped) = match search_text_cancellable(&re, &decoded.text, left, cancel) {
            Ok(r) => r,
            Err(e) => {
                summary.errors.push(format!("{}: {e}", path.display()));
                continue;
            }
        };
        if stopped {
            summary.cancelled = true;
            break;
        }
        if !hits.is_empty() {
            summary.matches += hits.len();
            sink(FileHits { path: path.to_path_buf(), hits });
        }
        if summary.matches >= MAX_MATCHES {
            summary.limit_reached = true;
            break;
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(text: &str, mode: Mode) -> Query {
        Query { text: text.into(), mode, case_sensitive: false, whole_word: false, dot_all: false }
    }

    #[test]
    fn extended_mode() {
        assert_eq!(unescape_extended(r"a\tb\nc\\d\x41é\q"), "a\tb\nc\\dAé\\q");
        let re = build_regex(&q(r"one\ntwo", Mode::Extended)).unwrap();
        let hits = search_text(&re, "zero\none\ntwo\n", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].line, hits[0].column), (1, 0));
    }

    #[test]
    fn normal_regex_word_case() {
        let text = "Foo foo food\nbar FOO\n";
        let re = build_regex(&q("foo", Mode::Normal)).unwrap();
        assert_eq!(search_text(&re, text, 100).len(), 4);
        let mut word = q("foo", Mode::Normal);
        word.whole_word = true;
        assert_eq!(search_text(&build_regex(&word).unwrap(), text, 100).len(), 3);
        word.case_sensitive = true;
        let hits = search_text(&build_regex(&word).unwrap(), text, 100);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].line, hits[0].column, hits[0].length), (0, 4, 3));
        let re = build_regex(&q(r"b\w+", Mode::Regex)).unwrap();
        let hits = search_text(&re, text, 100);
        assert_eq!((hits[0].line, hits[0].column), (1, 0));
        assert!(build_regex(&q("(", Mode::Regex)).is_err());
        // "(" is literal in the normal mode
        assert!(build_regex(&q("(", Mode::Normal)).is_ok());
    }

    #[test]
    fn long_single_line_is_fast_and_excerpted() {
        // a 10 MB one-line JSON with many matches
        let mut text = String::from("[");
        while text.len() < 10_000_000 {
            text.push_str("{\"key\":\"välue\"},");
        }
        text.push(']');
        let re = build_regex(&q("key", Mode::Normal)).unwrap();
        let t = std::time::Instant::now();
        let hits = search_text(&re, &text, 20_000);
        assert_eq!(hits.len(), 20_000);
        assert!(t.elapsed().as_secs_f64() < 3.0, "took {:?}", t.elapsed());
        let h = &hits[1000];
        assert_eq!(h.line, 0);
        assert!(h.line_text.starts_with('…') && h.line_text.ends_with('…'));
        let shown: String = h.line_text.chars().skip(h.text_col).take(3).collect();
        assert_eq!(shown, "key");
        // the column counts characters (ä counts once)
        assert_eq!(h.column, 3 + 1000 * 16);
    }

    #[test]
    fn cancel_stops_inside_a_file() {
        let text = "x ".repeat(100_000);
        let re = build_regex(&q("x", Mode::Normal)).unwrap();
        let (hits, stopped) = search_text_cancellable(&re.matcher(), &text, usize::MAX, &AtomicBool::new(true)).unwrap();
        assert!(stopped && hits.is_empty());
    }

    #[test]
    fn pcre_features_like_the_document_search() {
        // back reference, lookahead, lookbehind: PCRE2 as in GtkSourceView
        let hits = search_text(&build_regex(&q(r"(\w)\1", Mode::Regex)).unwrap(), "abba otto", 10);
        assert_eq!(hits.iter().map(|h| h.column).collect::<Vec<_>>(), vec![1, 6]);
        let hits = search_text(&build_regex(&q(r"foo(?=bar)", Mode::Regex)).unwrap(), "foobar foobaz", 10);
        assert_eq!(hits.len(), 1);
        let hits = search_text(&build_regex(&q(r"(?<=\$)\d+", Mode::Regex)).unwrap(), "$12 and 34", 10);
        assert_eq!((hits.len(), hits[0].column, hits[0].length), (1, 1, 2));
        // "." and line breaks: only with the option
        let mut dq = q("a.b", Mode::Regex);
        assert!(search_text(&build_regex(&dq).unwrap(), "a\nb", 10).is_empty());
        dq.dot_all = true;
        let hits = search_text(&build_regex(&dq).unwrap(), "x\na\nb", 10);
        assert_eq!((hits.len(), hits[0].line, hits[0].length), (1, 1, 3));
        assert_eq!(document_pattern("a.b", true, true), "(?s)a.b");
        assert_eq!(document_pattern("a\\r?\\n[^\\n]", true, false), "a\\r?\\R[^\\n]");
        assert_eq!(dollar_refs("$2=$1 ${y} $$ \\$1"), "\\2=\\1 \\g<y> $ \\$1");
        assert_eq!(document_pattern("a.b", false, true), "a.b");
        // the normal mode escapes everything
        assert_eq!(search_text(&build_regex(&q("a.b(", Mode::Normal)).unwrap(), "axb( a.b(", 10).len(), 1);
    }

    #[test]
    fn columns_count_characters() {
        let re = build_regex(&q("x", Mode::Normal)).unwrap();
        let hits = search_text(&re, "äöü x", 10);
        assert_eq!(hits[0].column, 4);
    }

    #[test]
    fn folder_search() {
        let root = crate::testdir::root().join(format!("kladde-fif-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(root.join("a.rs"), "fn needle() {}\n").unwrap();
        std::fs::write(root.join("b.txt"), "needle\nneedle\n").unwrap();
        std::fs::write(root.join("sub/c.rs"), "// needle\n").unwrap();
        std::fs::write(root.join("target/d.rs"), "needle\n").unwrap();
        std::fs::write(root.join("bin.dat"), b"needle\0\x01").unwrap();
        std::fs::write(root.join(".hidden.rs"), "needle\n").unwrap();
        std::fs::write(root.join(".gitignore"), "target/\n").unwrap();
        let re = build_regex(&q("needle", Mode::Normal)).unwrap();
        let cancel = AtomicBool::new(false);
        let run = |opts: FolderOptions| {
            let mut files = Vec::new();
            let s = search_folder(&root, &re, &opts, &cancel, |f| {
                files.push(f.path.strip_prefix(&root).unwrap().display().to_string())
            })
            .unwrap();
            files.sort();
            (files, s)
        };
        let all = FolderOptions { subfolders: true, hidden: false, gitignore: true, filters: vec![] };
        let (files, s) = run(all.clone());
        assert_eq!(files, vec!["a.rs", "b.txt", "sub/c.rs"]);
        assert_eq!(s.matches, 4);
        assert!(s.files_skipped >= 1, "binary file skipped");
        let (files, _) = run(FolderOptions { gitignore: false, ..all.clone() });
        assert!(files.contains(&"target/d.rs".to_string()));
        let (files, _) = run(FolderOptions { subfolders: false, ..all.clone() });
        assert_eq!(files, vec!["a.rs", "b.txt"]);
        let (files, _) = run(FolderOptions { filters: parse_filters("*.rs"), ..all.clone() });
        assert_eq!(files, vec!["a.rs", "sub/c.rs"]);
        cancel.store(true, Ordering::Relaxed);
        let (files, s) = run(all);
        assert!(files.is_empty() && s.cancelled);
    }
}
