// SPDX-License-Identifier: GPL-3.0-or-later
//! .editorconfig (https://editorconfig.org) without windows: the files from
//! the document's folder up to the one with `root = true`; closer files and
//! later sections win; `unset` removes a value. Kladde++ uses indent_style,
//! indent_size, tab_width, end_of_line, charset, trim_trailing_whitespace and
//! insert_final_newline.
//!
//! Round 21 (a 90 KB file full of "{1..1000}" ran for 25 s and grew the
//! memory): number ranges are checked as numbers (never written out), a
//! pattern has at most 4096 characters and its regular expression a size
//! limit, a file has at most 64 KB and 1000 sections, parsing stops after
//! 500 ms, and parsed files are kept per path, size and modification time.
//! What was ignored is named in `Props::warnings`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What .editorconfig says for one file (only what is set).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Props {
    /// true: spaces, false: tabs
    pub spaces: Option<bool>,
    pub indent_size: Option<u32>,
    pub tab_width: Option<u32>,
    pub end_of_line: Option<crate::textio::Eol>,
    pub charset: Option<String>,
    pub trim_trailing_whitespace: Option<bool>,
    pub insert_final_newline: Option<bool>,
    /// the .editorconfig files that said something (nearest last)
    pub sources: Vec<PathBuf>,
    /// round 21: files that were ignored, and why
    pub warnings: Vec<String>,
    /// round 21: the file these properties were looked up for
    pub for_file: Option<PathBuf>,
}

/// Round 21 limits.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
pub const MAX_SECTIONS: usize = 1000;
pub const MAX_PATTERN: usize = 4096;
const MAX_RANGES: usize = 32;
// (used by the tests; the extractor reads up to the first test module)
#[cfg_attr(not(test), allow(dead_code))]
const PARSE_TIME: std::time::Duration = std::time::Duration::from_millis(500);

/// Round 23 (30 folders of 63 KB files took 18 s and 1 GB): one search – all
/// folders together – has at most 300 ms, 500 translated patterns and about
/// 24 MB for them; the cache of parsed files at most 16 MB. What was left out
/// is named in the warnings. The search stops itself (no thread runs on).
pub const SEARCH_TIME: std::time::Duration = std::time::Duration::from_millis(300);
pub const SEARCH_PATTERNS: usize = 500;
pub const SEARCH_BYTES: usize = 24 * 1024 * 1024;
pub const CACHE_BYTES: usize = 16 * 1024 * 1024;

/// What one search may still use.
pub struct Budget {
    pub until: std::time::Instant,
    pub patterns: usize,
    pub bytes: usize,
    /// set when something was left out
    pub cut: bool,
}

impl Budget {
    pub fn new() -> Budget {
        Budget { until: std::time::Instant::now() + SEARCH_TIME, patterns: SEARCH_PATTERNS, bytes: SEARCH_BYTES, cut: false }
    }
    fn exhausted(&self) -> bool {
        self.patterns == 0 || self.bytes == 0 || std::time::Instant::now() > self.until
    }
}

impl Default for Budget {
    fn default() -> Self {
        Budget::new()
    }
}

/// A rough size of a translated pattern in memory (program and its caches).
fn glob_cost(g: &Glob) -> usize {
    16 * 1024 + g.re.as_str().len() * 64
}

/// A section pattern: a regular expression for the path plus the number
/// ranges ("{1..100000}") that its capture groups must fall into.
#[derive(Clone, Debug)]
pub struct Glob {
    re: regex::Regex,
    ranges: Vec<(i64, i64)>,
}

impl Glob {
    pub fn is_match(&self, path: &str) -> bool {
        if self.ranges.is_empty() {
            return self.re.is_match(path);
        }
        let Some(c) = self.re.captures(path) else { return false };
        self.ranges.iter().enumerate().all(|(i, (lo, hi))| match c.get(i + 1) {
            Some(m) => m.as_str().parse::<i64>().is_ok_and(|n| n >= *lo && n <= *hi),
            None => true,
        })
    }
}

impl Props {
    pub fn is_empty(&self) -> bool {
        self.spaces.is_none()
            && self.indent_size.is_none()
            && self.tab_width.is_none()
            && self.end_of_line.is_none()
            && self.charset.is_none()
            && self.trim_trailing_whitespace.is_none()
            && self.insert_final_newline.is_none()
    }
    /// The width of one indentation step.
    pub fn width(&self) -> Option<u32> {
        self.indent_size.or(self.tab_width)
    }
}

/// One parsed .editorconfig: root flag and (pattern, properties) sections,
/// the patterns already translated (None: not usable).
#[derive(Clone, Debug, Default)]
pub struct File {
    pub root: bool,
    pub sections: Vec<(String, BTreeMap<String, String>)>,
    pub globs: Vec<Option<Glob>>,
    pub warnings: Vec<String>,
    /// round 23: estimated bytes in memory; whether the search budget cut it
    pub cost: usize,
    pub cut_by_budget: bool,
}

// (used by the tests; the extractor reads up to the first test module)
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse(text: &str) -> File {
    parse_with(text, &mut Budget { until: std::time::Instant::now() + PARSE_TIME, patterns: usize::MAX, bytes: usize::MAX, cut: false })
}

/// Parses with the budget of a search (round 23).
pub fn parse_with(text: &str, budget: &mut Budget) -> File {
    let mut f = parse_sections(text);
    f.cost = text.len() * 2;
    // the same pattern is translated once
    let mut seen: std::collections::HashMap<String, Option<Glob>> = std::collections::HashMap::new();
    for (i, (p, _)) in f.sections.iter().enumerate() {
        if budget.exhausted() {
            f.warnings.push(crate::tr!("nach {} Abschnitten abgebrochen (zu aufwendig)", i));
            f.cut_by_budget = true;
            budget.cut = true;
            break;
        }
        let g = match seen.get(p) {
            Some(g) => g.clone(),
            None => {
                let g = glob_regex(p);
                let c = g.as_ref().map(glob_cost).unwrap_or(256);
                budget.patterns = budget.patterns.saturating_sub(1);
                budget.bytes = budget.bytes.saturating_sub(c);
                f.cost += c;
                seen.insert(p.clone(), g.clone());
                g
            }
        };
        f.globs.push(g);
    }
    f.globs.resize(f.sections.len(), None);
    f
}

fn parse_sections(text: &str) -> File {
    let mut f = File::default();
    let mut current: Option<(String, BTreeMap<String, String>)> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') {
            if let Some(e) = line.rfind(']') {
                if let Some(s) = current.take() {
                    f.sections.push(s);
                }
                if f.sections.len() >= MAX_SECTIONS {
                    f.warnings.push(crate::tr!("mehr als {MAX_SECTIONS} Abschnitte – der Rest wird nicht beachtet"));
                    return f;
                }
                current = Some((line[1..e].to_string(), BTreeMap::new()));
            }
            continue;
        }
        let Some((k, v)) = line.split_once(['=', ':']) else { continue };
        let k = k.trim().to_lowercase();
        // a comment after the value (" ; …" / " # …")
        let v = v.split(" #").next().unwrap_or("").split(" ;").next().unwrap_or("").trim().to_string();
        match current.as_mut() {
            Some((_, props)) => {
                props.insert(k, v);
            }
            None if k == "root" => f.root = v.eq_ignore_ascii_case("true"),
            None => {}
        }
    }
    if let Some(s) = current.take() {
        f.sections.push(s);
    }
    f
}

/// The section pattern as a regular expression for the path relative to the
/// .editorconfig's folder ("*.py" matches in every subfolder; with a "/" the
/// pattern is anchored at the folder). None for patterns that are too long or
/// too complex.
pub fn glob_regex(pattern: &str) -> Option<Glob> {
    if pattern.chars().count() > MAX_PATTERN {
        return None;
    }
    let mut ranges: Vec<(i64, i64)> = Vec::new();
    let p = pattern.strip_prefix('/').unwrap_or(pattern);
    let anchored = pattern.contains('/');
    let chars: Vec<char> = p.chars().collect();
    let mut re = String::from(if anchored { "^" } else { "^(?:.*/)?" });
    let mut i = 0;
    let mut braces = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '*' if chars.get(i + 1) == Some(&'*') => {
                re.push_str(".*");
                i += 1;
            }
            '*' => re.push_str("[^/]*"),
            '?' => re.push_str("[^/]"),
            '[' => {
                let end = chars[i..].iter().position(|&x| x == ']').map(|e| i + e);
                match end {
                    Some(e) if e > i + 1 => {
                        let mut class: String = chars[i + 1..e].iter().collect();
                        if let Some(rest) = class.strip_prefix('!') {
                            class = format!("^{rest}");
                        }
                        re.push('[');
                        re.push_str(&class.replace('\\', "\\\\"));
                        re.push(']');
                        i = e;
                    }
                    _ => re.push_str("\\["),
                }
            }
            '{' => {
                // {1..3}: a number range
                let end = chars[i..].iter().position(|&x| x == '}').map(|e| i + e);
                let inner: String = end.map(|e| chars[i + 1..e].iter().collect()).unwrap_or_default();
                if let Some((a, b)) = inner.split_once("..").and_then(|(a, b)| Some((a.parse::<i64>().ok()?, b.parse::<i64>().ok()?))) {
                    // a number, checked against the range after matching (round 21)
                    if ranges.len() >= MAX_RANGES {
                        return None;
                    }
                    ranges.push((a.min(b), a.max(b)));
                    re.push_str("([+-]?[0-9]+)");
                    i = end.unwrap_or(i);
                    i += 1;
                    continue;
                }
                if end.is_some() && inner.contains(',') {
                    re.push_str("(?:");
                    braces += 1;
                } else {
                    re.push_str("\\{");
                }
            }
            '}' if braces > 0 => {
                re.push(')');
                braces -= 1;
            }
            ',' if braces > 0 => re.push('|'),
            '\\' if i + 1 < chars.len() => {
                re.push_str(&regex::escape(&chars[i + 1].to_string()));
                i += 1;
            }
            c => re.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    re.push('$');
    // round 23: smaller limits (a search translates up to 500 patterns)
    let re = regex::RegexBuilder::new(&re).size_limit(64 * 1024).dfa_size_limit(16 * 1024).build().ok()?;
    Some(Glob { re, ranges })
}

fn apply(props: &mut BTreeMap<String, String>, section: &BTreeMap<String, String>) {
    for (k, v) in section {
        props.insert(k.clone(), v.clone());
    }
}

/// The properties for `file` from the given .editorconfig files (`files`:
/// (folder, parsed), the farthest first).
// (used by the tests; the extractor reads up to the first test module)
#[cfg_attr(not(test), allow(dead_code))]
pub fn resolve(file: &Path, files: &[(PathBuf, File, PathBuf)]) -> Props {
    let refs: Vec<(PathBuf, &File, PathBuf)> = files.iter().map(|(d, f, p)| (d.clone(), f, p.clone())).collect();
    resolve_refs(file, &refs)
}

fn resolve_refs(file: &Path, files: &[(PathBuf, &File, PathBuf)]) -> Props {
    let mut props: BTreeMap<String, String> = BTreeMap::new();
    let mut sources = Vec::new();
    for (dir, f, source) in files {
        let Ok(rel) = file.strip_prefix(dir) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let mut used = false;
        for (k, (_, section)) in f.sections.iter().enumerate() {
            if f.globs.get(k).and_then(|g| g.as_ref()).is_some_and(|g| g.is_match(&rel)) {
                apply(&mut props, section);
                used = true;
            }
        }
        if used {
            sources.push(source.clone());
        }
    }
    let get = |k: &str| props.get(k).map(|v| v.to_lowercase()).filter(|v| v != "unset");
    let num = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok()).filter(|n| (1..=32).contains(n));
    let boolean = |k: &str| get(k).and_then(|v| match v.as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    });
    let mut p = Props {
        spaces: get("indent_style").and_then(|v| match v.as_str() {
            "space" => Some(true),
            "tab" => Some(false),
            _ => None,
        }),
        indent_size: num("indent_size"),
        tab_width: num("tab_width"),
        end_of_line: get("end_of_line").and_then(|v| match v.as_str() {
            "lf" => Some(crate::textio::Eol::Lf),
            "crlf" => Some(crate::textio::Eol::CrLf),
            "cr" => Some(crate::textio::Eol::Cr),
            _ => None,
        }),
        charset: get("charset").filter(|c| ["latin1", "utf-8", "utf-8-bom", "utf-16be", "utf-16le"].contains(&c.as_str())),
        trim_trailing_whitespace: boolean("trim_trailing_whitespace"),
        insert_final_newline: boolean("insert_final_newline"),
        sources,
        warnings: Vec::new(),
        for_file: Some(file.to_path_buf()),
    };
    // indent_size = tab: the tab width
    if get("indent_size").as_deref() == Some("tab") {
        p.indent_size = p.tab_width;
    }
    if p.tab_width.is_none() {
        p.tab_width = p.indent_size;
    }
    p
}

/// (path → (mtime, size, parsed, age)); limited by bytes (round 23)
type Cache = std::collections::HashMap<PathBuf, (Option<std::time::SystemTime>, u64, std::sync::Arc<File>, u64)>;
static CACHE: std::sync::Mutex<Option<Cache>> = std::sync::Mutex::new(None);
static AGE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// (checks) the estimated bytes of the cache.
#[allow(dead_code)]
pub fn cache_bytes() -> usize {
    CACHE.lock().ok().and_then(|c| c.as_ref().map(|c| c.values().map(|v| v.2.cost).sum())).unwrap_or(0)
}

/// One .editorconfig file, parsed once per size and modification time.
/// Err: it exists but is ignored (the reason).
fn read_file(p: &Path, budget: &mut Budget) -> Option<Result<std::sync::Arc<File>, String>> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > MAX_FILE_BYTES {
        return Some(Err(crate::tr!("„{}“: .editorconfig ignoriert – größer als 64 KB", p.display())));
    }
    let key = (meta.modified().ok(), meta.len());
    if let Some(f) = CACHE.lock().ok().and_then(|c| c.as_ref().and_then(|c| c.get(p)).filter(|(m, l, _, _)| (*m, *l) == key).map(|(_, _, f, _)| f.clone())) {
        budget.bytes = budget.bytes.saturating_sub(f.cost);
        return Some(Ok(f));
    }
    let bytes = match crate::safeopen::read_regular(p, MAX_FILE_BYTES) {
        Ok((b, _)) => b,
        Err(e) => return Some(Err(crate::tr!("„{}“: .editorconfig ignoriert – {e}", p.display()))),
    };
    let f = std::sync::Arc::new(parse_with(&String::from_utf8_lossy(&bytes), budget));
    // a file the search budget cut is not kept (another search may read more of it)
    if !f.cut_by_budget && f.cost <= CACHE_BYTES / 2 {
        if let Ok(mut c) = CACHE.lock() {
            let c = c.get_or_insert_with(Default::default);
            let age = AGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            c.insert(p.to_path_buf(), (key.0, key.1, f.clone(), age));
            // the oldest go until the cache is below its size
            let mut total: usize = c.values().map(|v| v.2.cost).sum();
            while total > CACHE_BYTES {
                let Some(oldest) = c.iter().min_by_key(|(_, v)| v.3).map(|(k, _)| k.clone()) else { break };
                if let Some(v) = c.remove(&oldest) {
                    total -= v.2.cost;
                }
            }
        }
    }
    Some(Ok(f))
}

/// Reads the .editorconfig files for `file` (from its folder up to `root = true`).
pub fn lookup(file: &Path) -> Props {
    lookup_with(file, &mut Budget::new())
}

/// Round 23: the search with a budget for all folders together; the nearest
/// files come first, so what is left out is the farthest.
pub fn lookup_with(file: &Path, budget: &mut Budget) -> Props {
    let mut found: Vec<(PathBuf, std::sync::Arc<File>, PathBuf)> = Vec::new();
    let mut warnings = Vec::new();
    let mut dir = file.parent();
    let mut depth = 0;
    while let Some(d) = dir {
        if budget.exhausted() {
            warnings.push(crate::tr!("Suche nach .editorconfig in „{}“ abgebrochen (zu viele oder zu aufwendige Dateien) – weiter oben liegende Regeln gelten nicht", d.display()));
            budget.cut = true;
            break;
        }
        let p = d.join(".editorconfig");
        match read_file(&p, budget) {
            Some(Ok(f)) => {
                let root = f.root;
                warnings.extend(f.warnings.iter().map(|w| crate::tr!("„{}“: {w}", p.display())));
                found.push((d.to_path_buf(), f, p));
                if root {
                    break;
                }
            }
            Some(Err(w)) => warnings.push(w),
            None => {}
        }
        depth += 1;
        if depth > 64 {
            break;
        }
        dir = d.parent();
    }
    found.reverse();
    let mut p = resolve_arc(file, &found);
    p.warnings = warnings;
    p
}

fn resolve_arc(file: &Path, files: &[(PathBuf, std::sync::Arc<File>, PathBuf)]) -> Props {
    // (the parsed files are shared with the cache – no copies)
    let refs: Vec<(PathBuf, &File, PathBuf)> = files.iter().map(|(d, f, p)| (d.clone(), f.as_ref(), p.clone())).collect();
    resolve_refs(file, &refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs() {
        let m = |p: &str, path: &str| glob_regex(p).is_some_and(|r| r.is_match(path));
        assert!(m("*", "a.txt") && m("*", "sub/a.txt"));
        assert!(m("*.py", "x/y/z.py") && !m("*.py", "z.pyc"));
        assert!(m("{*.js,*.ts}", "src/a.ts") && !m("{*.js,*.ts}", "a.rs"));
        assert!(m("lib/**.js", "lib/a/b.js") && !m("lib/**.js", "other/lib/b.js"));
        assert!(m("/Makefile", "Makefile") && !m("/Makefile", "sub/Makefile"));
        assert!(m("file[0-9].txt", "file3.txt") && !m("file[!0-9].txt", "file3.txt"));
        assert!(m("v{1..3}.txt", "v2.txt") && !m("v{1..3}.txt", "v4.txt"));
        assert!(m("a?c", "abc") && !m("a?c", "a/c"));
    }

    #[test]
    fn nearest_and_later_win_and_unset() {
        let top = parse("root = true\n[*]\nindent_style = tab\ntab_width = 8\nend_of_line = crlf\ncharset = utf-8\n[*.py]\nindent_style = space\nindent_size = 4\n");
        let sub = parse("[*.py]\nindent_size = 2\ntrim_trailing_whitespace = true\ninsert_final_newline = true\nend_of_line = unset\n");
        let files = vec![
            (PathBuf::from("/p"), top, PathBuf::from("/p/.editorconfig")),
            (PathBuf::from("/p/sub"), sub, PathBuf::from("/p/sub/.editorconfig")),
        ];
        let py = resolve(Path::new("/p/sub/a.py"), &files);
        assert_eq!((py.spaces, py.indent_size, py.tab_width), (Some(true), Some(2), Some(8)));
        assert_eq!((py.trim_trailing_whitespace, py.insert_final_newline, py.end_of_line), (Some(true), Some(true), None));
        assert_eq!(py.sources.len(), 2);
        let txt = resolve(Path::new("/p/sub/a.txt"), &files);
        assert_eq!((txt.spaces, txt.width(), txt.end_of_line), (Some(false), Some(8), Some(crate::textio::Eol::CrLf)));
        assert_eq!(txt.sources, vec![PathBuf::from("/p/.editorconfig")]);
        let other = resolve(Path::new("/q/x.py"), &files);
        assert!(other.is_empty());
    }

    #[test]
    fn root_stops_the_search_and_comments() {
        let d = crate::testdir::root().join(format!("kladde-ec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("proj/src")).unwrap();
        std::fs::write(d.join(".editorconfig"), "[*]\nindent_size = 7\n").unwrap();
        std::fs::write(d.join("proj/.editorconfig"), "# Projekt\nroot = true\n\n[*.rs] ; Rust\nindent_style = space # Leerzeichen\nindent_size = 4\n").unwrap();
        let p = lookup(&d.join("proj/src/main.rs"));
        assert_eq!((p.spaces, p.indent_size), (Some(true), Some(4)));
        let q = lookup(&d.join("proj/src/x.txt"));
        assert!(q.is_empty(), "the file above root=true was read: {q:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
