// SPDX-License-Identifier: GPL-3.0-or-later
//! Function list in the sidebar (Paket G, like Notepad++'s Function List): a
//! tree class/namespace → method, a filter field, sorting (order in the file /
//! alphabetical), a jump on click and a selection that follows the cursor.
//! The entries come from simple patterns per language (more than 25
//! languages, among them Rust, Go, Java, C#, C/C++, Kotlin, Swift, Ruby, Perl,
//! Lua, SQL, PowerShell, Bash, INI, Markdown headings, the XML/HTML outline,
//! JSON/YAML keys); they are found in a worker thread, 0.5 s after the last
//! change, with a time limit.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

/// How a language nests its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nest {
    /// inside { } of a container
    Braces,
    /// by indentation (Python, YAML …)
    Indent,
    /// by the heading level (Markdown)
    Level,
    /// no nesting
    Flat,
}

/// (pattern, capture group of the name, kind, is a container)
type Pat = (&'static str, usize, &'static str, bool);

const C_FUNC: &str = r"^\s*(?:[\w:<>,\*&\[\]~]+\s+)+\**&?([A-Za-z_~][\w:~]*)\s*\([^;{]*\)\s*(?:const\s*)?(?:noexcept\s*)?(?:override\s*)?(?:->\s*[\w:<>]+\s*)?\{?\s*$";

/// The patterns of a language id and how it nests.
pub fn patterns(lang: &str) -> (Vec<Pat>, Nest) {
    use Nest::*;
    match lang {
        "rust" => (
            vec![
                (r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+\S+\s+)?fn\s+([A-Za-z_]\w*)", 1, "fn", true),
                (r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|union)\s+([A-Za-z_]\w*)", 1, "type", true),
                (r"^\s*impl(?:<[^>]*>)?\s+(.+?)\s*(?:where.*)?\{?\s*$", 1, "impl", true),
                (r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*\{", 1, "mod", true),
            ],
            Braces,
        ),
        "python" | "python3" => (vec![(r"^\s*(?:async\s+)?def\s+([A-Za-z_]\w*)", 1, "def", true), (r"^\s*class\s+([A-Za-z_]\w*)", 1, "class", true)], Indent),
        "js" | "javascript" | "typescript" | "jsx" | "typescript-jsx" => (
            vec![
                (r"^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?class\s+([A-Za-z_$][\w$]*)", 1, "class", true),
                (r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*([A-Za-z_$][\w$]*)", 1, "function", true),
                (r"^\s*(?:export\s+)?(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*(?:async\s*)?(?:\([^)]*\)|[A-Za-z_$][\w$]*)\s*=>", 1, "function", false),
                (r"^\s*(?:export\s+)?interface\s+([A-Za-z_$][\w$]*)", 1, "interface", true),
                (r"^\s+(?:static\s+|async\s+|get\s+|set\s+|public\s+|private\s+|protected\s+)*([A-Za-z_$][\w$]*)\s*\([^)]*\)\s*(?::\s*[\w<>\[\]|]+\s*)?\{\s*$", 1, "method", true),
            ],
            Braces,
        ),
        "go" => (
            vec![(r"^func\s+(?:\([^)]*\)\s*)?([A-Za-z_]\w*)", 1, "func", false), (r"^type\s+([A-Za-z_]\w*)\s+(?:struct|interface)", 1, "type", false)],
            Flat,
        ),
        "java" | "c-sharp" | "csharp" | "kotlin" | "scala" | "groovy" | "vala" | "dart" | "d" => (
            vec![
                (r"^\s*(?:(?:public|private|protected|internal|static|abstract|final|sealed|partial|open|data|inner)\s+)*(?:class|interface|enum|record|struct|object|trait)\s+([A-Za-z_]\w*)", 1, "class", true),
                (r"^\s*namespace\s+([\w.]+)", 1, "namespace", true),
                (r"^\s*(?:(?:public|private|protected|internal|override|suspend|static|inline|open)\s+)*fun\s+(?:<[^>]*>\s*)?(?:[\w.]+\.)?([A-Za-z_]\w*)", 1, "fun", false),
                (r"^\s*(?:(?:public|private|protected|internal|override|def)\s+)*def\s+([A-Za-z_]\w*)", 1, "def", false),
                (r"^\s*(?:(?:public|private|protected|internal|static|final|abstract|virtual|override|async|synchronized|unsafe|extern|new|sealed)\s+)*[\w<>\[\],?\.]+\s+([A-Za-z_]\w*)\s*\([^;]*\)\s*(?:throws\s+[\w., ]+)?\s*\{?\s*$", 1, "method", true),
            ],
            Braces,
        ),
        "c" | "cpp" | "chdr" | "cpphdr" | "objc" | "cuda" => (
            vec![
                (r"^\s*namespace\s+([A-Za-z_]\w*)", 1, "namespace", true),
                (r"^\s*(?:class|struct|union)\s+(?:\w+\s+)?([A-Za-z_]\w*)\s*(?::[^{;]*)?\{?\s*$", 1, "class", true),
                (C_FUNC, 1, "function", true),
            ],
            Braces,
        ),
        "swift" => (
            vec![
                (r"^\s*(?:(?:public|private|internal|open|final|fileprivate)\s+)*(?:class|struct|enum|protocol|extension|actor)\s+([A-Za-z_]\w*)", 1, "type", true),
                (r"^\s*(?:(?:public|private|internal|open|final|static|override|mutating|fileprivate|@\w+)\s+)*func\s+([A-Za-z_]\w*)", 1, "func", true),
            ],
            Braces,
        ),
        "php" => (
            vec![
                (r"^\s*(?:(?:abstract|final)\s+)?(?:class|interface|trait|enum)\s+([A-Za-z_]\w*)", 1, "class", true),
                (r"^\s*(?:(?:public|private|protected|static|abstract|final)\s+)*function\s+&?([A-Za-z_]\w*)", 1, "function", true),
            ],
            Braces,
        ),
        "ruby" => (vec![(r"^\s*(?:class|module)\s+([A-Z][\w:]*)", 1, "class", true), (r"^\s*def\s+([\w.?!=]+)", 1, "def", false)], Indent),
        "perl" => (vec![(r"^\s*package\s+([\w:]+)", 1, "package", false), (r"^\s*sub\s+([A-Za-z_]\w*)", 1, "sub", false)], Flat),
        "lua" => (vec![(r"^\s*(?:local\s+)?function\s+([\w.:]+)", 1, "function", false), (r"^\s*(?:local\s+)?([\w.]+)\s*=\s*function", 1, "function", false)], Flat),
        "sql" => (
            vec![(r"(?i)^\s*create\s+(?:or\s+replace\s+)?(?:temporary\s+)?(table|view|function|procedure|trigger|index|schema|sequence)\s+(?:if\s+not\s+exists\s+)?([\w.\x22`\[\]]+)", 2, "sql", false)],
            Flat,
        ),
        "powershell" | "ps1" => (vec![(r"(?i)^\s*function\s+([\w-]+)", 1, "function", false), (r"(?i)^\s*class\s+([\w]+)", 1, "class", true)], Braces),
        "sh" | "bash" | "zsh" => (vec![(r"^\s*(?:function\s+)?([A-Za-z_][\w:-]*)\s*\(\)\s*\{?", 1, "function", false), (r"^\s*function\s+([A-Za-z_][\w:-]*)\s*\{?", 1, "function", false)], Flat),
        "ini" | "desktop" | "toml" | "systemd" => (vec![(r"^\s*\[+([^\]]+)\]+", 1, "section", false)], Flat),
        "markdown" => (vec![(r"^(#{1,6})\s+(.+?)\s*#*\s*$", 2, "heading", true)], Level),
        "makefile" => (vec![(r"^([A-Za-z0-9_.%/$()-][\w.%/$() -]*)\s*:(?:[^=]|$)", 1, "target", false)], Flat),
        "css" | "scss" | "less" => (vec![(r"^([^\s{}@/][^{}]*?)\s*\{", 1, "rule", false), (r"^\s*@media\s+([^{]+)\{", 1, "media", true)], Braces),
        "yaml" => (vec![(r#"^\s*(?:-\s+)?([A-Za-z0-9_"'][^:#]*?)\s*:(?:\s|$)"#, 1, "key", true)], Indent),
        "r" => (vec![(r"^\s*([A-Za-z_.][\w.]*)\s*(?:<-|=)\s*function", 1, "function", false)], Flat),
        "haskell" => (vec![(r"^([a-z_][\w']*)\s*::", 1, "function", false), (r"^(?:data|newtype|class|type)\s+([A-Z]\w*)", 1, "type", false)], Flat),
        "pascal" => (vec![(r"(?i)^\s*(?:procedure|function|constructor|destructor)\s+([\w.]+)", 1, "procedure", false)], Flat),
        "fortran" => (vec![(r"(?i)^\s*(?:(?:pure|elemental|recursive)\s+)*(?:subroutine|function|program|module)\s+(\w+)", 1, "unit", false)], Flat),
        _ => (Vec::new(), Flat),
    }
}

/// Languages handled without patterns (outline, keys).
fn special(lang: &str) -> bool {
    matches!(lang, "xml" | "html" | "xslt" | "svg" | "json")
}

/// Whether Kladde++ has a function list for `lang`.
pub fn supported(lang: &str) -> bool {
    special(lang) || !patterns(lang).0.is_empty()
}

/// One entry of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub line: usize,
    pub name: String,
    pub kind: &'static str,
    /// index of the parent entry
    pub parent: Option<usize>,
    /// the last line of a container (for following the cursor)
    pub end: usize,
}

const MAX_ENTRIES: usize = 5000;

/// Every entry of `text` (in file order, parents before children); stops at
/// `until` (a partial list – the bool is true then).
pub fn extract_tree(lang: &str, text: &str, until: Option<std::time::Instant>) -> (Vec<Entry>, bool) {
    if lang == "json" {
        return (json_keys(text), false);
    }
    if matches!(lang, "xml" | "html" | "xslt" | "svg") {
        return xml_outline(text, lang == "html", until);
    }
    let (pats, nest) = patterns(lang);
    let pats: Vec<(regex::Regex, usize, &str, bool)> = pats.into_iter().filter_map(|(p, g, k, c)| regex::Regex::new(p).ok().map(|r| (r, g, k, c))).collect();
    if pats.is_empty() {
        return (Vec::new(), false);
    }
    const KEYWORDS: &[&str] = &["if", "for", "while", "switch", "return", "else", "catch", "sizeof", "do", "new", "delete", "using", "throw", "foreach", "lock", "when"];
    let mut out: Vec<Entry> = Vec::new();
    // open containers: (entry index, body depth or indent/level, active)
    let mut stack: Vec<(usize, i64, bool)> = Vec::new();
    let mut depth: i64 = 0;
    let mut cut = false;
    let lines: Vec<&str> = text.lines().collect();
    let close = |out: &mut Vec<Entry>, stack: &mut Vec<(usize, i64, bool)>, i: usize, keep: &dyn Fn(i64, bool) -> bool| {
        while let Some((k, d, a)) = stack.last().copied() {
            if keep(d, a) {
                break;
            }
            out[k].end = i.saturating_sub(1).max(out[k].line);
            stack.pop();
        }
    };
    for (i, line) in lines.iter().enumerate() {
        if i % 256 == 0 && until.is_some_and(|u| std::time::Instant::now() > u) {
            cut = true;
            break;
        }
        let indent = line.len() - line.trim_start().len();
        let blank = line.trim().is_empty();
        match nest {
            Nest::Indent if !blank => close(&mut out, &mut stack, i, &|d, _| (indent as i64) > d),
            Nest::Braces => close(&mut out, &mut stack, i, &|d, a| !a || depth >= d),
            _ => {}
        }
        if line.len() <= 500 && !blank {
            for (re, g, kind, container) in &pats {
                let Some(c) = re.captures(line) else { continue };
                let Some(name) = c.get(*g).map(|m| m.as_str().trim().to_string()) else { continue };
                if KEYWORDS.contains(&name.as_str()) || name.is_empty() {
                    continue;
                }
                let level = if nest == Nest::Level { c.get(1).map(|m| m.as_str().len() as i64).unwrap_or(1) } else { 0 };
                if nest == Nest::Level {
                    close(&mut out, &mut stack, i, &|d, _| d < level);
                }
                // the parent: the innermost container that is open (its "{" was reached)
                let parent = stack.iter().rev().find(|s| s.2).map(|s| s.0);
                out.push(Entry { line: i, name, kind, parent, end: i });
                if *container {
                    let k = out.len() - 1;
                    match nest {
                        Nest::Braces => stack.push((k, depth + 1, false)),
                        Nest::Indent => stack.push((k, indent as i64, true)),
                        Nest::Level => stack.push((k, level, true)),
                        Nest::Flat => {}
                    }
                }
                break;
            }
        }
        if nest == Nest::Braces {
            // braces outside strings and line comments
            let mut q: Option<char> = None;
            let mut prev = ' ';
            let mut maxd = depth;
            for ch in line.chars() {
                match (q, ch) {
                    (None, '"' | '\'' | '`') => q = Some(ch),
                    (Some(x), c) if c == x && prev != '\\' => q = None,
                    (None, '/') if prev == '/' => break,
                    (None, '#') if matches!(*line.trim_start().as_bytes().first().unwrap_or(&b' '), b'#') && false => break,
                    (None, '{') => {
                        depth += 1;
                        maxd = maxd.max(depth);
                    }
                    (None, '}') => depth -= 1,
                    _ => {}
                }
                prev = ch;
            }
            // a container becomes "open" once its body depth is reached
            for s in stack.iter_mut() {
                if !s.2 && maxd >= s.1 {
                    s.2 = true;
                }
            }
            // opened and closed on the same line ("fn a() {}")
            while let Some((k, d, a)) = stack.last().copied() {
                if a && depth < d {
                    out[k].end = i;
                    stack.pop();
                } else {
                    break;
                }
            }
            // a container line without "{" in the next lines: not a container
            stack.retain(|(k, _, a)| *a || i <= out[*k].line + 2);
        }
        if out.len() >= MAX_ENTRIES {
            cut = true;
            break;
        }
    }
    let last = lines.len().saturating_sub(1);
    for (k, _, _) in stack {
        out[k].end = last;
    }
    (out, cut)
}

/// The flat list (line, name, kind) – kept for callers and tests of earlier rounds.
#[cfg_attr(not(test), allow(dead_code))]
pub fn extract(lang: &str, text: &str) -> Vec<(usize, String, &'static str)> {
    extract_tree(lang, text, None).0.into_iter().map(|e| (e.line, e.name, e.kind)).collect()
}

/// JSON: the keys, nested by objects (arrays are walked through).
fn json_keys(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut stack: Vec<Option<usize>> = Vec::new();
    let mut line = 0usize;
    let mut last_key: Option<usize> = None;
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < b.len() && out.len() < MAX_ENTRIES {
        match b[i] {
            '\n' => line += 1,
            '"' => {
                let s = i + 1;
                i += 1;
                while i < b.len() && b[i] != '"' {
                    if b[i] == '\\' {
                        i += 1;
                    }
                    if b.get(i) == Some(&'\n') {
                        line += 1;
                    }
                    i += 1;
                }
                let name: String = b[s..i.min(b.len())].iter().collect();
                let mut j = i + 1;
                while j < b.len() && b[j].is_whitespace() && b[j] != '\n' {
                    j += 1;
                }
                if b.get(j) == Some(&':') {
                    let parent = stack.iter().rev().find_map(|p| *p);
                    out.push(Entry { line, name, kind: "key", parent, end: line });
                    last_key = Some(out.len() - 1);
                }
            }
            // an object or an array belongs to the key before it
            '{' | '[' => stack.push(last_key.take()),
            '}' | ']' => {
                if let Some(Some(k)) = stack.pop() {
                    out[k].end = line;
                }
                last_key = None;
            }
            ',' => last_key = None,
            _ => {}
        }
        i += 1;
    }
    out
}

/// XML/HTML: the elements up to depth 6 (with their id, when they have one).
/// Round 27: linear – the open elements are a stack with an index by name
/// (before, every closing tag searched the whole stack), and it stops at
/// `until` (the bool: cut short).
fn xml_outline(text: &str, html: bool, until: Option<std::time::Instant>) -> (Vec<Entry>, bool) {
    let Some(tags) = crate::tags::tags_until(text, html, until) else { return (Vec::new(), true) };
    let line_of = {
        let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        move |b: usize| starts.partition_point(|s| *s <= b).saturating_sub(1)
    };
    let key = |n: &str| if html { n.to_ascii_lowercase() } else { n.to_string() };
    let mut out: Vec<Entry> = Vec::new();
    // (name key, its entry, the nearest shown entry at or above it)
    let mut stack: Vec<(String, Option<usize>, Option<usize>)> = Vec::new();
    let mut by_name: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for (n, t) in tags.into_iter().enumerate() {
        if n % 4096 == 0 && until.is_some_and(|u| std::time::Instant::now() > u) {
            return (out, true);
        }
        match t.kind {
            0 => {
                let parent = stack.last().and_then(|s| s.2);
                let shown = stack.len() < 6 && out.len() < MAX_ENTRIES;
                let idx = shown.then(|| {
                    let id = text[t.start..t.end].split_once("id=").and_then(|(_, r)| r.trim_start_matches(['"', '\'']).split(['"', '\'']).next()).filter(|x| !x.is_empty());
                    let name = match id {
                        Some(id) => format!("{} #{id}", t.name),
                        None => t.name.clone(),
                    };
                    out.push(Entry { line: line_of(t.start), name, kind: "element", parent, end: line_of(t.end) });
                    out.len() - 1
                });
                let k = key(&t.name);
                by_name.entry(k.clone()).or_default().push(stack.len());
                stack.push((k, idx, idx.or(parent)));
            }
            1 => {
                if let Some(p) = by_name.get(&key(&t.name)).and_then(|v| v.last().copied()) {
                    let end = line_of(t.start);
                    while stack.len() > p {
                        let Some((k, idx, _)) = stack.pop() else { break };
                        if let Some(v) = by_name.get_mut(&k) {
                            v.pop();
                        }
                        if let Some(i) = idx {
                            out[i].end = end;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (out, false)
}

/// The entry for `line`: the deepest whose range holds it, else the last before it.
pub fn entry_for_line(entries: &[Entry], line: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (k, e) in entries.iter().enumerate() {
        if e.line > line {
            break;
        }
        if e.end >= line || best.is_none_or(|b| entries[b].end < line) {
            best = Some(k);
        }
    }
    best
}

// ---------------------------------------------------------------------------
// the panel
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    entries: Vec<Entry>,
    /// the document they belong to and its change counter
    doc: Option<(u32, u64)>,
    filter: String,
    alphabetical: bool,
    job: u64,
    cut: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static WIDGETS: RefCell<Option<(gtk::ListView, gtk::SearchEntry, gtk::ToggleButton)>> = const { RefCell::new(None) };
}

/// (checks) the shown rows: (depth, name).
pub fn shown_rows() -> Vec<(usize, String)> {
    let Some(list) = WIDGETS.with(|w| w.borrow().as_ref().map(|w| w.0.clone())) else { return Vec::new() };
    let Some(model) = list.model() else { return Vec::new() };
    (0..model.n_items())
        .filter_map(|i| model.item(i))
        .filter_map(|o| {
            let row = o.downcast::<gtk::TreeListRow>().ok()?;
            let b = row.item()?.downcast::<glib::BoxedAnyObject>().ok()?;
            let k = *b.borrow::<usize>();
            STATE.with(|s| s.borrow().entries.get(k).map(|e| (row.depth() as usize, e.name.clone())))
        })
        .collect()
}

/// (checks) the selected row's name.
pub fn selected_name() -> Option<String> {
    let list = WIDGETS.with(|w| w.borrow().as_ref().map(|w| w.0.clone()))?;
    let sel = list.model()?.downcast::<gtk::SingleSelection>().ok()?;
    let row = sel.selected_item()?.downcast::<gtk::TreeListRow>().ok()?;
    let k = *row.item()?.downcast::<glib::BoxedAnyObject>().ok()?.borrow::<usize>();
    STATE.with(|s| s.borrow().entries.get(k).map(|e| e.name.clone()))
}

/// (checks) set the filter text / the sorting.
pub fn set_filter(t: &str) {
    if let Some((l, e, _)) = WIDGETS.with(|w| w.borrow().clone()) {
        e.set_text(t);
        // (the entry reports with a short delay; here at once)
        STATE.with(|s| s.borrow_mut().filter = t.to_string());
        rebuild(&l);
    }
}
pub fn set_alphabetical(on: bool) {
    if let Some(b) = WIDGETS.with(|w| w.borrow().as_ref().map(|w| w.2.clone())) {
        b.set_active(on);
    }
}

/// The children of `parent` (None: the roots) in the chosen order, as a model.
fn children_model(parent: Option<usize>) -> gio::ListStore {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    STATE.with(|s| {
        let s = s.borrow();
        let f = s.filter.to_lowercase();
        let mut ks: Vec<usize> = if f.is_empty() {
            (0..s.entries.len()).filter(|k| s.entries[*k].parent == parent).collect()
        } else if parent.is_none() {
            // filtered: a flat list of the matches
            (0..s.entries.len()).filter(|k| s.entries[*k].name.to_lowercase().contains(&f)).collect()
        } else {
            Vec::new()
        };
        if s.alphabetical {
            ks.sort_by(|a, b| s.entries[*a].name.to_lowercase().cmp(&s.entries[*b].name.to_lowercase()));
        }
        let v: Vec<glib::BoxedAnyObject> = ks.into_iter().map(glib::BoxedAnyObject::new).collect();
        store.splice(0, 0, &v);
    });
    store
}

fn rebuild(list: &gtk::ListView) {
    let tree = gtk::TreeListModel::new(children_model(None), false, true, |item| {
        let k = *item.downcast_ref::<glib::BoxedAnyObject>()?.borrow::<usize>();
        let has = STATE.with(|s| {
            let s = s.borrow();
            s.filter.is_empty() && s.entries.iter().any(|e| e.parent == Some(k))
        });
        has.then(|| children_model(Some(k)).upcast())
    });
    let sel = gtk::SingleSelection::builder().model(&tree).autoselect(false).can_unselect(true).build();
    sel.set_selected(gtk::INVALID_LIST_POSITION);
    list.set_model(Some(&sel));
}

/// The sidebar page: filter, sorting, the tree. Returns (page, list, empty page).
pub fn build_page() -> (gtk::Box, gtk::ListView, adw::StatusPage) {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.append(&gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
        b.append(&gtk::Label::builder().css_classes(["dimmed", "caption"]).build());
        let exp = gtk::TreeExpander::new();
        exp.set_child(Some(&b));
        item.set_child(Some(&exp));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(row) = item.item().and_downcast::<gtk::TreeListRow>() else { return };
        let Some(exp) = item.child().and_downcast::<gtk::TreeExpander>() else { return };
        exp.set_list_row(Some(&row));
        let Some(k) = row.item().and_downcast::<glib::BoxedAnyObject>().map(|b| *b.borrow::<usize>()) else { return };
        let Some(e) = STATE.with(|s| s.borrow().entries.get(k).cloned()) else { return };
        if let Some(b) = exp.child().and_downcast::<gtk::Box>() {
            if let Some(l) = b.first_child().and_downcast::<gtk::Label>() {
                l.set_label(&e.name);
            }
            if let Some(l) = b.last_child().and_downcast::<gtk::Label>() {
                l.set_label(e.kind);
            }
        }
        exp.set_tooltip_text(Some(&crate::tr!("Zeile {}", e.line + 1)));
    });
    let list = gtk::ListView::builder().factory(&factory).css_classes(["navigation-sidebar"]).single_click_activate(true).build();
    list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Funktionsliste"))]);
    let filter = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Filtern …")).hexpand(true).build();
    let sort = gtk::ToggleButton::builder().icon_name("view-sort-ascending-symbolic").tooltip_text(crate::i18n::t("Alphabetisch sortieren")).css_classes(["flat"]).build();
    sort.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Alphabetisch sortieren"))]);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    top.set_margin_start(6);
    top.set_margin_end(6);
    top.set_margin_top(4);
    top.set_margin_bottom(4);
    top.append(&filter);
    top.append(&sort);
    let lw = list.downgrade();
    filter.connect_search_changed(move |e| {
        STATE.with(|s| s.borrow_mut().filter = e.text().to_string());
        if let Some(l) = lw.upgrade() {
            rebuild(&l);
        }
    });
    let lw = list.downgrade();
    sort.connect_toggled(move |b| {
        STATE.with(|s| s.borrow_mut().alphabetical = b.is_active());
        if let Some(l) = lw.upgrade() {
            rebuild(&l);
        }
    });
    let empty = adw::StatusPage::builder().icon_name("view-list-symbolic").title(crate::i18n::t("Keine Einträge")).vexpand(true).css_classes(["compact"]).visible(false).build();
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&top);
    page.append(&empty);
    page.append(&scroll);
    WIDGETS.with(|w| *w.borrow_mut() = Some((list.clone(), filter, sort)));
    (page, list, empty)
}

impl Editor {
    /// Reads the function list of the current document in a worker thread.
    pub fn refresh_function_list(&self) {
        let Some(d) = self.current() else { return };
        let lang = d.language_id().unwrap_or_default();
        let key = (d.id, d.edits.get());
        if STATE.with(|s| s.borrow().doc == Some(key)) {
            self.follow_cursor_in_function_list();
            return;
        }
        let job = STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.job += 1;
            s.job
        });
        let text = if d.buffer.char_count() < 8_000_000 { d.text() } else { String::new() };
        let lang2 = lang.clone();
        let Some(me) = crate::fileio::the_editor() else { return };
        let w = Rc::downgrade(&me);
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || extract_tree(&lang2, &text, Some(std::time::Instant::now() + std::time::Duration::from_secs(2)))).await;
            let (Some(ed), Ok((entries, cut))) = (w.upgrade(), r) else { return };
            if STATE.with(|s| s.borrow().job) != job {
                return;
            }
            let empty = entries.is_empty();
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.entries = entries;
                s.doc = Some(key);
                s.cut = cut;
            });
            rebuild(&ed.func_list);
            ed.func_empty.set_visible(empty);
            if empty {
                ed.func_empty.set_description(Some(if supported(&lang) { crate::i18n::t("Keine Funktionen gefunden.") } else { crate::i18n::t("Für diese Sprache kennt Kladde++ keine Funktionsliste.") }));
            }
            if cut {
                ed.toast(crate::i18n::t("Funktionsliste unvollständig (zu groß oder zu langsam)"));
            }
            ed.follow_cursor_in_function_list();
        });
    }

    /// The entry at the cursor is selected (and scrolled to).
    pub fn follow_cursor_in_function_list(&self) {
        let Some(d) = self.current() else { return };
        let line = crate::selection::cursor(&d).line().max(0) as usize;
        let Some(k) = STATE.with(|s| entry_for_line(&s.borrow().entries, line)) else { return };
        let Some(sel) = self.func_list.model().and_downcast::<gtk::SingleSelection>() else { return };
        for i in 0..sel.n_items() {
            let hit = sel.item(i).and_downcast::<gtk::TreeListRow>().and_then(|r| r.item()).and_downcast::<glib::BoxedAnyObject>().is_some_and(|b| *b.borrow::<usize>() == k);
            if hit {
                sel.set_selected(i);
                self.func_list.scroll_to(i, gtk::ListScrollFlags::NONE, None);
                return;
            }
        }
    }

    pub fn setup_function_list(self: &Rc<Self>) {
        let ed = Rc::downgrade(self);
        self.func_list.connect_activate(move |list, pos| {
            let Some(ed) = ed.upgrade() else { return };
            let Some(k) = list.model().and_then(|m| m.item(pos)).and_downcast::<gtk::TreeListRow>().and_then(|r| r.item()).and_downcast::<glib::BoxedAnyObject>().map(|b| *b.borrow::<usize>()) else { return };
            let Some(line) = STATE.with(|s| s.borrow().entries.get(k).map(|e| e.line)) else { return };
            if let Some(d) = ed.current() {
                let it = d.iter_at(line as i32 + 1, 1);
                d.unfold_containing(it.line());
                d.buffer.place_cursor(&it);
                d.scroll_to_cursor();
                d.active_view().grab_focus();
            }
        });
    }

    /// The selection of the list follows the cursor of `doc` (0.15 s after it settles).
    pub fn attach_function_follow(self: &Rc<Self>, doc: &Rc<crate::document::Document>) {
        let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        let w = Rc::downgrade(self);
        doc.buffer.connect_mark_set(move |_, _, mark| {
            if mark.name().as_deref() != Some("insert") {
                return;
            }
            if let Some(id) = timer.borrow_mut().take() {
                id.remove();
            }
            let (w, t2) = (w.clone(), timer.clone());
            *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                t2.borrow_mut().take();
                if let Some(ed) = w.upgrade() {
                    if ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some("functions") {
                        ed.follow_cursor_in_function_list();
                    }
                }
            }));
        });
    }

    /// Refreshes the list 0.5 s after the last change (only while it is shown).
    pub fn schedule_function_list(self: &Rc<Self>) {
        // Paket H: the JSON tree follows the same changes (it reads only while shown)
        crate::jsontree::schedule(self);
        if let Some(id) = self.func_timer.borrow_mut().take() {
            id.remove();
        }
        let ed = Rc::downgrade(self);
        *self.func_timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            if let Some(ed) = ed.upgrade() {
                ed.func_timer.borrow_mut().take();
                if ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some("functions") {
                    ed.refresh_function_list();
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_and_python() {
        let rs = "pub fn alpha() {}\nstruct Beta;\nimpl Beta {\n    async fn gamma(&self) {}\n}\n// fn not_me\nfn delta() {}\n";
        let (e, _) = extract_tree("rust", rs, None);
        let names: Vec<&str> = e.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Beta", "Beta", "gamma", "delta"]);
        // gamma belongs to impl Beta, delta not
        assert_eq!(e[3].parent, Some(2));
        assert_eq!(e[4].parent, None);
        let py = "class A:\n    def b(self):\n        pass\nasync def c():\n    pass\n";
        let e = extract_tree("python3", py, None).0;
        assert_eq!(e.iter().map(|x| (x.line, x.name.as_str(), x.parent)).collect::<Vec<_>>(), vec![(0, "A", None), (1, "b", Some(0)), (3, "c", None)]);
    }

    #[test]
    fn c_like_skips_keywords() {
        let c = "int main(int argc, char **argv) {\n    if (x) {\n    }\n}\nstatic void helper(void);\n";
        let names: Vec<String> = extract("c", c).into_iter().map(|(_, n, _)| n).collect();
        assert_eq!(names, vec!["main"]);
        assert!(extract("unknown", "fn x() {}").is_empty());
    }

    #[test]
    fn many_languages() {
        let cases: &[(&str, &str, &[&str])] = &[
            ("go", "package x\nfunc (r *T) Run() {}\ntype T struct {}\n", &["Run", "T"]),
            ("java", "public class Foo {\n  public void bar(int x) {\n  }\n}\n", &["Foo", "bar"]),
            ("c-sharp", "namespace N {\n  class K {\n    public async Task Go() {\n    }\n  }\n}\n", &["N", "K", "Go"]),
            ("cpp", "namespace ns {\nclass W {\n};\nint W::size() const {\n}\n}\n", &["ns", "W", "W::size"]),
            ("kotlin", "data class P(val x: Int)\nfun main() {\n}\n", &["P", "main"]),
            ("swift", "struct S {\n  func f() {}\n}\n", &["S", "f"]),
            ("ruby", "module M\n  class C\n    def m\n    end\n  end\nend\n", &["M", "C", "m"]),
            ("perl", "package Foo;\nsub bar {\n}\n", &["Foo", "bar"]),
            ("lua", "local function a() end\nfunction M.b() end\n", &["a", "M.b"]),
            ("sql", "CREATE TABLE users (id int);\ncreate or replace view v_x as select 1;\n", &["users", "v_x"]),
            ("powershell", "function Get-Thing {\n}\n", &["Get-Thing"]),
            ("sh", "foo() {\n}\nfunction bar {\n}\n", &["foo", "bar"]),
            ("ini", "[core]\nx=1\n[remote \"o\"]\n", &["core", "remote \"o\""]),
            ("toml", "[package]\n[[bin]]\n", &["package", "bin"]),
            ("markdown", "# A\n## B\n### C\n## D\n", &["A", "B", "C", "D"]),
            ("yaml", "a:\n  b: 1\n  c:\n    d: 2\ne: 3\n", &["a", "b", "c", "d", "e"]),
            ("json", "{\"a\": {\"b\": [1, {\"c\": 2}]}, \"d\": 3}", &["a", "b", "c", "d"]),
            ("xml", "<root><item id=\"x\"><sub/></item></root>", &["root", "item #x"]),
            ("html", "<html><body><div id=\"main\"><br></div></body></html>", &["html", "body", "div #main"]),
            ("php", "<?php\nclass A {\n  public function b() {}\n}\n", &["A", "b"]),
            ("js", "class K {\n  run(x) {\n  }\n}\nconst f = (a) => a;\n", &["K", "run", "f"]),
            ("typescript", "export interface I {\n}\nexport function g(): void {\n}\n", &["I", "g"]),
            ("makefile", "all: build\nbuild:\n\tcc x.c\n", &["all", "build"]),
            ("css", "body {\n}\n.a .b {\n}\n", &["body", ".a .b"]),
            ("r", "f <- function(x) x\n", &["f"]),
            ("scala", "object O {\n  def run(): Unit = {\n  }\n}\n", &["O", "run"]),
        ];
        for (lang, text, want) in cases {
            let got: Vec<String> = extract_tree(lang, text, None).0.into_iter().map(|e| e.name).collect();
            assert_eq!(&got, want, "{lang}");
            assert!(supported(lang), "{lang}");
        }
        // nesting: markdown levels, yaml indentation, json objects
        let md = extract_tree("markdown", "# A\n## B\n### C\n## D\n", None).0;
        assert_eq!(md.iter().map(|e| e.parent).collect::<Vec<_>>(), vec![None, Some(0), Some(1), Some(0)]);
        let y = extract_tree("yaml", "a:\n  b: 1\n  c:\n    d: 2\ne: 3\n", None).0;
        assert_eq!(y.iter().map(|e| e.parent).collect::<Vec<_>>(), vec![None, Some(0), Some(0), Some(2), None]);
        let j = extract_tree("json", "{\"a\": {\"b\": [1, {\"c\": 2}]}, \"d\": 3}", None).0;
        assert_eq!(j.iter().map(|e| e.parent).collect::<Vec<_>>(), vec![None, Some(0), Some(1), None]);
        assert!(cases.len() >= 25);
    }

    #[test]
    fn cursor_lines_and_time_limit() {
        let rs = "impl A {\n    fn b() {\n        x();\n    }\n}\nfn c() {}\n";
        let e = extract_tree("rust", rs, None).0;
        assert_eq!(entry_for_line(&e, 2).map(|k| e[k].name.as_str()), Some("b"));
        assert_eq!(entry_for_line(&e, 5).map(|k| e[k].name.as_str()), Some("c"));
        // 200 000 lines: stops in time (a partial list is said)
        let big: String = (0..200_000).map(|i| format!("fn f{i}() {{}}\n")).collect();
        let t = std::time::Instant::now();
        let (e, cut) = extract_tree("rust", &big, Some(std::time::Instant::now() + std::time::Duration::from_millis(300)));
        assert!(t.elapsed().as_secs_f64() < 2.0 && cut && e.len() <= MAX_ENTRIES);
    }
}
