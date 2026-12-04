// SPDX-License-Identifier: GPL-3.0-or-later
//! Benutzerdefinierte Sprachen (round 20): import of Notepad++ "User Defined
//! Language" files (userDefineLang.xml with several languages, or one UDL
//! file of the UDL collection; UDL 2.x). Each language becomes a generated
//! GtkSourceView language file (`<id>.lang`) in Kladde++'s user folder plus a
//! small description (`<id>.json`: extensions, colours, fold words). It shows
//! in the language list (section "Benutzerdefiniert"), is chosen
//! automatically for its extensions, folds at its fold words, and its colours
//! are added to the colour scheme in use (an extra scheme in the cache folder
//! with the scheme in use as parent – only where the colour is readable on its
//! background). "Benutzerdefinierte Sprachen …" lists them, imports and
//! removes. The XML is read with `xmlmini` (no external entities, limits);
//! every word becomes an escaped piece of a regular expression.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::xmlmini::{self, Element};

/// Colours and font of one UDL style.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

/// Fold words of a language (open/close, in code; in comments).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FoldWords {
    /// "Folders in code1": no separation needed
    pub open1: Vec<String>,
    pub close1: Vec<String>,
    /// "Folders in code2": whole words
    pub open2: Vec<String>,
    pub close2: Vec<String>,
    pub case_ignored: bool,
}

impl FoldWords {
    pub fn is_empty(&self) -> bool {
        self.open1.is_empty() && self.open2.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delim {
    pub open: Vec<String>,
    pub escape: Vec<String>,
    /// empty string: end of line ("((EOL))")
    pub close: Vec<String>,
}

/// One imported language.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Udl {
    /// round 22: what the import had to leave out (shown to the person)
    pub warnings: Vec<String>,
    pub name: String,
    pub exts: Vec<String>,
    pub case_ignored: bool,
    pub keywords: [Vec<String>; 8],
    pub prefix: [bool; 8],
    pub line_comments: Vec<String>,
    /// Issue #8: code 01 – a line comment goes on in the next line when its line
    /// ends with this sign (e.g. "\\")
    pub line_comment_continue: Vec<String>,
    /// Issue #8: code 02 – what ends a line comment ("" = the end of the line, EOL)
    pub line_comment_close: Vec<String>,
    /// 0 anywhere, 1 only at the start of a line, 2 after spaces at the start
    pub line_comment_pos: u8,
    pub block_comments: Vec<(String, String)>,
    pub operators1: Vec<String>,
    pub operators2: Vec<String>,
    pub delimiters: [Delim; 8],
    pub fold: FoldWords,
    pub fold_comment_open: Vec<String>,
    pub fold_comment_close: Vec<String>,
    pub num_prefix: Vec<String>,
    pub num_extras: Vec<String>,
    pub num_suffix: Vec<String>,
    /// Paket H: "Numbers, range" (e.g. ":" of 1:10)
    pub num_range: Vec<String>,
    /// our style id (comment, keywords1 …) → style
    pub styles: BTreeMap<String, Style>,
}

/// The stored description next to the .lang file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub id: String,
    pub name: String,
    pub exts: Vec<String>,
    pub styles: BTreeMap<String, Style>,
    pub fold: FoldWords,
    /// keywords (for the completion)
    pub words: Vec<String>,
    pub line_comment: Option<String>,
    pub block_comment: Option<(String, String)>,
    /// where it came from (file name only)
    pub source: String,
}

/// (UDL style name, our style id, GtkSourceView default style, label)
pub const STYLES: &[(&str, &str, &str, &str)] = &[
    ("COMMENTS", "comment", "def:comment", "Kommentar"),
    ("LINE COMMENTS", "line-comment", "def:comment", "Zeilenkommentar"),
    ("NUMBERS", "numbers", "def:number", "Zahl"),
    ("KEYWORDS1", "keywords1", "def:keyword", "Schlüsselwörter 1"),
    ("KEYWORDS2", "keywords2", "def:type", "Schlüsselwörter 2"),
    ("KEYWORDS3", "keywords3", "def:builtin", "Schlüsselwörter 3"),
    ("KEYWORDS4", "keywords4", "def:function", "Schlüsselwörter 4"),
    ("KEYWORDS5", "keywords5", "def:constant", "Schlüsselwörter 5"),
    ("KEYWORDS6", "keywords6", "def:special-constant", "Schlüsselwörter 6"),
    ("KEYWORDS7", "keywords7", "def:preprocessor", "Schlüsselwörter 7"),
    ("KEYWORDS8", "keywords8", "def:identifier", "Schlüsselwörter 8"),
    ("OPERATORS", "operators", "def:operator", "Operator"),
    ("FOLDER IN CODE1", "folder-code1", "def:keyword", "Faltung im Code 1"),
    ("FOLDER IN CODE2", "folder-code2", "def:keyword", "Faltung im Code 2"),
    ("FOLDER IN COMMENT", "folder-comment", "def:comment", "Faltung im Kommentar"),
    ("DELIMITERS1", "delimiters1", "def:string", "Begrenzer 1"),
    ("DELIMITERS2", "delimiters2", "def:string", "Begrenzer 2"),
    ("DELIMITERS3", "delimiters3", "def:string", "Begrenzer 3"),
    ("DELIMITERS4", "delimiters4", "def:string", "Begrenzer 4"),
    ("DELIMITERS5", "delimiters5", "def:string", "Begrenzer 5"),
    ("DELIMITERS6", "delimiters6", "def:string", "Begrenzer 6"),
    ("DELIMITERS7", "delimiters7", "def:string", "Begrenzer 7"),
    ("DELIMITERS8", "delimiters8", "def:string", "Begrenzer 8"),
];

/// At most this many languages per file, words per list.
const MAX_LANGS: usize = 200;
const MAX_WORDS: usize = 100_000;
/// Round 22: the largest UDL file that is imported.
/// Openings of comments and delimiters (each is a context of its own).
const MAX_CODED: usize = 200;
pub const MAX_IMPORT: usize = 2 * 1024 * 1024;

// ---------------------------------------------------------------------------
// reading UDL
// ---------------------------------------------------------------------------

/// Korrekturrunde M (11): a value in quotes like Notepad++ writes it – from
/// the quote at `i` to the quote that ends the value (followed by a blank or
/// the end), so quotes inside it stay ("say "hi there"" → say "hi there").
/// None: no such end – then the quote is an ordinary sign.
/// In a coded list (`coded`) a blank with two digits after it starts the next
/// value – it never belongs to a quoted one (`00" 01\ 02"`: the quote is the value).
fn quoted(b: &[char], i: usize, coded: bool) -> Option<(String, usize)> {
    if !coded && b.get(i + 1).is_some_and(|c| c.is_whitespace()) {
        return None;
    }
    let mut j = i + 1;
    while j < b.len() {
        if coded && b[j].is_whitespace() && b.get(j + 1).is_some_and(char::is_ascii_digit) && b.get(j + 2).is_some_and(char::is_ascii_digit) {
            return None;
        }
        if b[j] == '"' && (j + 1 == b.len() || b[j + 1].is_whitespace()) && j > i + 1 {
            return Some((b[i + 1..j].iter().collect(), j + 1));
        }
        j += 1;
    }
    None
}

/// Splits a UDL list: whitespace separates, "…" keeps spaces (and quotes inside).
pub fn words(s: &str) -> Vec<String> {
    let b: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_whitespace() {
            i += 1;
            continue;
        }
        if b[i] == '"' {
            if let Some((w, next)) = quoted(&b, i, false) {
                out.push(w);
                i = next;
                continue;
            }
        }
        let st = i;
        while i < b.len() && !b[i].is_whitespace() {
            i += 1;
        }
        out.push(b[st..i].iter().collect());
    }
    out
}

/// A coded list ("00// 01 03/* 04*/", delimiters "00\" 01\\ 02\""): code →
/// values. A value "((a b))" holds several; "EOL" in a group means the end of
/// the line.
pub fn coded(s: &str) -> BTreeMap<u8, Vec<String>> {
    let mut out: BTreeMap<u8, Vec<String>> = BTreeMap::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_whitespace() {
            i += 1;
        }
        if i + 1 >= b.len() || !b[i].is_ascii_digit() || !b[i + 1].is_ascii_digit() {
            // not a code: skip this token
            while i < b.len() && !b[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        let code = (b[i].to_digit(10).unwrap_or(0) * 10 + b[i + 1].to_digit(10).unwrap_or(0)) as u8;
        i += 2;
        // round 22: no copy of the rest per entry (that was quadratic)
        if i + 1 < b.len() && b[i] == '(' && b[i + 1] == '(' {
            let gs = i + 2;
            let mut ge = gs;
            while ge < b.len() && !(b[ge] == ')' && ge + 1 < b.len() && b[ge + 1] == ')') {
                ge += 1;
            }
            let group: String = b[gs..ge].iter().collect();
            let vals = out.entry(code).or_default();
            for w in group.split_whitespace() {
                vals.push(if w == "EOL" { String::new() } else { w.to_string() });
            }
            i = if ge < b.len() { ge + 2 } else { b.len() };
            continue;
        }
        // (11) a value with blanks (or one that starts like a group) in quotes
        if i < b.len() && b[i] == '"' {
            if let Some((v, next)) = quoted(&b, i, true) {
                out.entry(code).or_default().push(v);
                i = next;
                continue;
            }
        }
        let mut v = String::new();
        while i < b.len() && !b[i].is_whitespace() {
            v.push(b[i]);
            i += 1;
        }
        if !v.is_empty() {
            out.entry(code).or_default().push(v);
        }
    }
    out
}

fn colour(s: Option<&str>) -> Option<String> {
    let s = s?.trim().trim_start_matches('#');
    (s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", s.to_ascii_lowercase()))
}

/// Reads every `<UserLang>` of a Notepad++ UDL file.
pub fn parse(xml: &str) -> Result<Vec<Udl>, String> {
    if xml.len() > MAX_IMPORT {
        return Err(crate::tr!("Die Datei ist zu groß (höchstens {} MB).", MAX_IMPORT / 1024 / 1024));
    }
    let root = xmlmini::parse(xml)?;
    let mut langs: Vec<&Element> = Vec::new();
    if root.name.eq_ignore_ascii_case("UserLang") {
        langs.push(&root);
    } else {
        root.descendants("UserLang", &mut langs);
    }
    if langs.is_empty() {
        return Err(crate::i18n::t("Keine benutzerdefinierte Sprache von Notepad++ (es fehlt <UserLang>).").into());
    }
    langs.truncate(MAX_LANGS);
    langs.into_iter().map(read_lang).collect()
}

fn read_lang(e: &Element) -> Result<Udl, String> {
    let name: String = e.attr("name").unwrap_or("").chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string();
    if name.is_empty() {
        return Err(crate::i18n::t("Eine Sprache hat keinen Namen.").into());
    }
    let mut u = Udl { name, ..Default::default() };
    u.exts = e
        .attr("ext")
        .unwrap_or("")
        .split_whitespace()
        .map(|x| x.trim_start_matches("*.").trim_start_matches('.').to_string())
        // round 31 (10): any sign but control characters and slashes ("x<y", "a&b" stay)
        .filter(|x| !x.is_empty() && x.len() <= 32 && x.chars().all(|c| !c.is_control() && !matches!(c, '/' | '\\')))
        .take(50)
        .collect();
    let settings = e.first("Settings");
    if let Some(g) = settings.and_then(|s| s.first("Global")) {
        u.case_ignored = g.attr("caseIgnored").is_some_and(|v| v == "yes");
        u.line_comment_pos = g.attr("forcePureLC").and_then(|v| v.parse().ok()).filter(|v: &u8| *v <= 2).unwrap_or(0);
    }
    if let Some(p) = settings.and_then(|s| s.first("Prefix")) {
        for i in 0..8 {
            u.prefix[i] = p.attr(&format!("Keywords{}", i + 1)).is_some_and(|v| v == "yes");
        }
    }
    let mut list: BTreeMap<String, String> = BTreeMap::new();
    // round 31 (Korrekturrunde L, 10): what Notepad++'s lists can't hold
    // (words with blanks and quotes, codes with blanks, "EOL" as a word) –
    // Kladde++ writes it exactly in "kladdeExact" (Notepad++ ignores it)
    let mut exact: BTreeMap<String, String> = BTreeMap::new();
    if let Some(k) = e.first("KeywordLists") {
        for w in k.all("Keywords") {
            if let Some(n) = w.attr("name") {
                list.insert(n.to_string(), w.text.clone());
                if let Some(x) = w.attr("kladdeExact") {
                    exact.insert(n.to_string(), x.to_string());
                }
            }
        }
    }
    let get = |n: &str| list.get(n).map(String::as_str).unwrap_or("");
    let list_of = |n: &str| -> Vec<String> {
        match exact.get(n).and_then(|x| serde_json::from_str::<Vec<String>>(x).ok()) {
            Some(v) => v.into_iter().filter(|w| !w.is_empty()).collect(),
            None => words(get(n)),
        }
    };
    let coded_of = |n: &str| -> BTreeMap<u8, Vec<String>> {
        match exact.get(n).and_then(|x| serde_json::from_str::<BTreeMap<u8, Vec<String>>>(x).ok()) {
            Some(m) => m,
            None => coded(get(n)),
        }
    };
    let capped = |warn: &mut Vec<String>, n: &str| -> Vec<String> {
        let mut v = list_of(n);
        if v.len() > MAX_WORDS {
            warn.push(crate::tr!("Eine Liste wurde auf {} Wörter gekürzt ({} nicht übernommen).", MAX_WORDS, v.len() - MAX_WORDS));
            v.truncate(MAX_WORDS);
        }
        v
    };
    for i in 0..8 {
        let mut v = list_of(&format!("Keywords{}", i + 1));
        let cut = v.len().saturating_sub(MAX_WORDS);
        v.truncate(MAX_WORDS);
        if cut > 0 {
            u.warnings.push(crate::tr!("Schlüsselwörter {}: auf {} Wörter gekürzt ({} nicht übernommen).", i + 1, MAX_WORDS, cut));
        }
        u.keywords[i] = v;
    }
    let comments = coded_of("Comments");
    u.line_comments = comments.get(&0).cloned().unwrap_or_default().into_iter().filter(|s| !s.is_empty()).collect();
    // (issue #8) continuation and end of line comments – the end may be "" (EOL)
    u.line_comment_continue = comments.get(&1).cloned().unwrap_or_default().into_iter().filter(|s| !s.is_empty()).take(MAX_CODED).collect();
    u.line_comment_close = comments.get(&2).cloned().unwrap_or_default().into_iter().take(MAX_CODED).collect();
    let opens = comments.get(&3).cloned().unwrap_or_default();
    let closes = comments.get(&4).cloned().unwrap_or_default();
    for (i, o) in opens.iter().enumerate().filter(|(_, o)| !o.is_empty()) {
        if let Some(c) = closes.get(i).or(closes.first()).filter(|c| !c.is_empty()) {
            u.block_comments.push((o.clone(), c.clone()));
        }
    }
    u.operators1 = capped(&mut u.warnings, "Operators1");
    u.operators2 = capped(&mut u.warnings, "Operators2");
    let delims = coded_of("Delimiters");
    for k in 0..8u8 {
        let d = &mut u.delimiters[k as usize];
        d.open = delims.get(&(k * 3)).cloned().unwrap_or_default().into_iter().filter(|s| !s.is_empty()).collect();
        d.escape = delims.get(&(k * 3 + 1)).cloned().unwrap_or_default().into_iter().filter(|s| !s.is_empty()).collect();
        d.close = delims.get(&(k * 3 + 2)).cloned().unwrap_or_default();
        // each opening becomes its own context: at most MAX_CODED
        if d.open.len() > MAX_CODED {
            u.warnings.push(crate::tr!("Begrenzer {}: auf {} Anfänge gekürzt ({} nicht übernommen).", k + 1, MAX_CODED, d.open.len() - MAX_CODED));
            d.open.truncate(MAX_CODED);
        }
        d.escape.truncate(MAX_CODED);
        d.close.truncate(MAX_CODED);
    }
    for (n, len) in [("line", u.line_comments.len()), ("block", u.block_comments.len())] {
        if len > MAX_CODED {
            u.warnings.push(crate::tr!("Kommentare: auf {} Anfänge gekürzt ({} nicht übernommen).", MAX_CODED, len - MAX_CODED));
            if n == "line" {
                u.line_comments.truncate(MAX_CODED);
            } else {
                u.block_comments.truncate(MAX_CODED);
            }
        }
    }
    u.fold = FoldWords {
        open1: capped(&mut u.warnings, "Folders in code1, open"),
        close1: capped(&mut u.warnings, "Folders in code1, close"),
        open2: capped(&mut u.warnings, "Folders in code2, open"),
        close2: capped(&mut u.warnings, "Folders in code2, close"),
        case_ignored: u.case_ignored,
    };
    u.fold_comment_open = capped(&mut u.warnings, "Folders in comment, open");
    u.fold_comment_close = capped(&mut u.warnings, "Folders in comment, close");
    // round 31: at most MAX_FOLD_WORDS fold words (in list order)
    let total = fold_word_count(&u);
    if total > MAX_FOLD_WORDS {
        let mut left = MAX_FOLD_WORDS;
        for l in [&mut u.fold.open1, &mut u.fold.close1, &mut u.fold.open2, &mut u.fold.close2, &mut u.fold_comment_open, &mut u.fold_comment_close] {
            l.truncate(left);
            left -= l.len();
        }
        u.warnings.push(crate::tr!("Faltwörter: auf {} gekürzt ({} nicht übernommen).", MAX_FOLD_WORDS, total - MAX_FOLD_WORDS));
    }
    u.num_prefix = [capped(&mut u.warnings, "Numbers, prefix1"), capped(&mut u.warnings, "Numbers, prefix2")].concat();
    u.num_extras = [capped(&mut u.warnings, "Numbers, extras1"), capped(&mut u.warnings, "Numbers, extras2")].concat();
    u.num_suffix = [capped(&mut u.warnings, "Numbers, suffix1"), capped(&mut u.warnings, "Numbers, suffix2")].concat();
    u.num_range = capped(&mut u.warnings, "Numbers, range");
    // styles
    let mut raw: BTreeMap<String, &Element> = BTreeMap::new();
    if let Some(st) = e.first("Styles") {
        for w in st.all("WordsStyle") {
            if let Some(n) = w.attr("name") {
                raw.insert(n.to_ascii_uppercase(), w);
            }
        }
    }
    let default_bg = raw.get("DEFAULT").and_then(|d| colour(d.attr("bgColor")));
    for (udl_name, id, _, _) in STYLES {
        let Some(w) = raw.get(*udl_name) else { continue };
        let font: u32 = w.attr("fontStyle").and_then(|v| v.parse().ok()).unwrap_or(0);
        let cs: Option<u32> = w.attr("colorStyle").and_then(|v| v.parse().ok());
        let fg = colour(w.attr("fgColor")).filter(|_| cs.is_none_or(|c| c & 1 != 0));
        let bg = colour(w.attr("bgColor")).filter(|b| match cs {
            Some(c) => c & 2 != 0,
            None => Some(b) != default_bg.as_ref(),
        });
        let s = Style { fg, bg, bold: font & 1 != 0, italic: font & 2 != 0, underline: font & 4 != 0 };
        if s != Style::default() {
            u.styles.insert(id.to_string(), s);
        }
    }
    Ok(u)
}

// ---------------------------------------------------------------------------
// generating the GtkSourceView language
// ---------------------------------------------------------------------------

/// A language id from the name: "udl-" + lower-case letters, digits and "-".
pub fn id_for(name: &str) -> String {
    let mut s = String::from("udl-");
    let mut last_dash = true;
    for c in name.chars().flat_map(|c| c.to_lowercase()) {
        let c = match c {
            'ä' => 'a',
            'ö' => 'o',
            'ü' => 'u',
            'ß' => 's',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
            last_dash = false;
        } else if !last_dash {
            s.push('-');
            last_dash = true;
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s == "udl" { "udl-sprache".into() } else { s.chars().take(60).collect() }
}

/// A literal as a piece of a (PCRE) regular expression: every ASCII
/// character that is not a letter or digit is escaped (so "(?{", "\Q", "[",
/// "|" stay literal). `\E` can't end anything: backslashes are escaped too.
pub fn rx(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        if c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_' {
            if c.is_ascii_whitespace() {
                out.push_str(if c == ' ' { " " } else { "\\s" });
                continue;
            }
            if c.is_ascii_control() {
                continue;
            }
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// An alternation of words (longest first); word-like ones get word
/// boundaries, `prefix`: words that only have to start with one of them.
fn alternation(list: &[String], boundaries: bool, prefix: bool) -> Option<String> {
    // only for the short lists of the number pattern
    let mut v: Vec<&String> = list.iter().filter(|w| !w.is_empty()).take(500).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    v.dedup();
    let parts: Vec<String> = v
        .iter()
        .map(|w| {
            let first = w.chars().next().is_some_and(is_word);
            let last = w.chars().last().is_some_and(is_word);
            let mut p = String::new();
            if boundaries && first {
                p.push_str("(?<![\\w])");
            }
            p.push_str(&rx(w));
            if prefix {
                p.push_str("[\\w]*");
            } else if boundaries && last {
                p.push_str("(?![\\w])");
            }
            p
        })
        .collect();
    Some(format!("(?:{})", parts.join("|")))
}

/// Longest pattern text of one group (PCRE2 refuses patterns whose compiled
/// form is larger than 64 KB; the text stays well below).
const GROUP_CHARS: usize = 12_000;
/// Words longer than this are not put into the tree (nesting limit of PCRE2).
const TREE_WORD: usize = 100;

#[derive(Default)]
struct Trie {
    end: bool,
    next: BTreeMap<char, Trie>,
}

impl Trie {
    fn add(&mut self, w: &str) {
        let mut n = self;
        for c in w.chars() {
            n = n.next.entry(c).or_default();
        }
        n.end = true;
    }
    /// The pattern below this node; greedy, so the longest word is tried first.
    fn rx(&self, out: &mut String) {
        if self.next.is_empty() {
            return;
        }
        let wrap = self.end || self.next.len() > 1;
        if wrap {
            out.push_str("(?:");
        }
        for (k, (c, n)) in self.next.iter().enumerate() {
            if k > 0 {
                out.push('|');
            }
            out.push_str(&rx(&c.to_string()));
            n.rx(out);
        }
        if wrap {
            out.push(')');
        }
        if self.end {
            out.push('?');
        }
    }
}

fn tree_rx(words: &[&str]) -> String {
    let mut t = Trie::default();
    let mut flat = Vec::new();
    for w in words {
        if w.chars().count() > TREE_WORD {
            flat.push(rx(w));
        } else {
            t.add(w);
        }
    }
    let mut s = String::new();
    t.rx(&mut s);
    if !flat.is_empty() {
        flat.sort_by_key(|f| std::cmp::Reverse(f.len()));
        if !s.is_empty() {
            flat.push(s);
        }
        s = format!("(?:{})", flat.join("|"));
    }
    s
}

/// Round 22: a word list as several small patterns (prefix trees of at most
/// [`GROUP_CHARS`] characters) instead of one huge alternation that PCRE2
/// refuses for big lists („regular expression is too large“). The word
/// boundaries stand outside the group, once.
fn groups(list: &[String], boundaries: bool, prefix: bool) -> Vec<String> {
    let mut classes: BTreeMap<(bool, bool), Vec<&str>> = BTreeMap::new();
    for w in list.iter().filter(|w| !w.is_empty()) {
        let first = boundaries && w.chars().next().is_some_and(is_word);
        let last = boundaries && !prefix && w.chars().last().is_some_and(is_word);
        classes.entry((first, last)).or_default().push(w);
    }
    let mut out = Vec::new();
    for ((first, last), mut v) in classes {
        v.sort_unstable();
        v.dedup();
        let mut chunks: Vec<&[&str]> = v.chunks(2000).rev().collect();
        while let Some(c) = chunks.pop() {
            let t = tree_rx(c);
            if t.len() > GROUP_CHARS && c.len() > 1 {
                let (a, b) = c.split_at(c.len() / 2);
                chunks.push(b);
                chunks.push(a);
                continue;
            }
            let mut p = String::new();
            if first {
                p.push_str("(?<![\\w])");
            }
            p.push_str(&t);
            if prefix {
                p.push_str("[\\w]*");
            } else if last {
                p.push_str("(?![\\w])");
            }
            out.push(p);
        }
    }
    out
}

/// The number pattern (decimal, with the prefixes/extras/suffixes of the UDL).
fn number_rx(u: &Udl) -> String {
    let extras: String = u.num_extras.iter().chain(&u.num_range).filter(|e| e.chars().count() == 1).map(|e| rx(e)).collect();
    let mut alts = Vec::new();
    if let Some(p) = alternation(&u.num_prefix, false, false) {
        alts.push(format!("{p}[0-9{extras}]+"));
    }
    alts.push("[0-9]+(?:\\.[0-9]+)?(?:[eE][+-]?[0-9]+)?".to_string());
    let suffix = alternation(&u.num_suffix, false, false).map(|s| format!("{s}?")).unwrap_or_default();
    format!("(?<![\\w.])(?:{}){suffix}(?![\\w])", alts.join("|"))
}

/// The GtkSourceView language file (version 2) for `u` with id `id`.
pub fn lang_xml(u: &Udl, id: &str) -> String {
    use std::fmt::Write;
    let e = xmlmini::escape;
    let mut x = String::new();
    let _ = writeln!(x, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(x, "<!-- Generated by Kladde++ from a Notepad++ user defined language. -->");
    let _ = writeln!(x, "<language id=\"{id}\" name=\"{}\" version=\"2.0\" section=\"Benutzerdefiniert\">", e(&u.name));
    let _ = writeln!(x, "  <metadata>");
    let globs: Vec<String> = u.exts.iter().map(|g| format!("*.{g}")).collect();
    if !globs.is_empty() {
        let _ = writeln!(x, "    <property name=\"globs\">{}</property>", e(&globs.join(";")));
    }
    if let Some(l) = u.line_comments.first() {
        let _ = writeln!(x, "    <property name=\"line-comment-start\">{}</property>", e(l));
    }
    if let Some((o, c)) = u.block_comments.first() {
        let _ = writeln!(x, "    <property name=\"block-comment-start\">{}</property>", e(o));
        let _ = writeln!(x, "    <property name=\"block-comment-end\">{}</property>", e(c));
    }
    let _ = writeln!(x, "  </metadata>");
    let _ = writeln!(x, "  <styles>");
    for (_, sid, map, label) in STYLES {
        let _ = writeln!(x, "    <style id=\"{sid}\" name=\"{}\" map-to=\"{map}\"/>", e(label));
    }
    let _ = writeln!(x, "  </styles>");
    let _ = writeln!(x, "  <default-regex-options case-sensitive=\"{}\"/>", if u.case_ignored { "false" } else { "true" });
    let _ = writeln!(x, "  <definitions>");
    let mut inc: Vec<String> = Vec::new();
    let mut ctx = |x: &mut String, id: String, body: String| {
        let _ = writeln!(x, "    {}", body.replace("@ID@", &id));
        inc.push(id);
    };
    // comments first (they win over everything else)
    for (i, l) in u.line_comments.iter().enumerate() {
        let anchor = match u.line_comment_pos {
            1 => "^",
            2 => "^\\s*",
            _ => "",
        };
        // (issue #8) a sign that ends it (code 02), a sign that carries it into the next line (code 01)
        let closes: Vec<String> = u.line_comment_close.iter().filter(|c| !c.is_empty()).map(|c| rx(c)).collect();
        let cont: Vec<String> = u.line_comment_continue.iter().map(|c| rx(c)).collect();
        let body = if closes.is_empty() && cont.is_empty() {
            format!("<context id=\"@ID@\" style-ref=\"line-comment\" end-at-line-end=\"true\" class=\"comment\" class-disabled=\"no-spell-check\"><start>{}</start>{}</context>", e(&format!("{anchor}{}", rx(l))), comment_folds(u))
        } else {
            let mut ends = closes.clone();
            ends.push(if cont.is_empty() { "$".to_string() } else { format!("(?<!{})$", cont.join("|")) });
            format!("<context id=\"@ID@\" style-ref=\"line-comment\" class=\"comment\" class-disabled=\"no-spell-check\"><start>{}</start><end>{}</end>{}</context>", e(&format!("{anchor}{}", rx(l))), e(&ends.join("|")), comment_folds(u))
        };
        ctx(&mut x, format!("line-comment-{i}"), body);
    }
    for (i, (o, c)) in u.block_comments.iter().enumerate() {
        ctx(
            &mut x,
            format!("block-comment-{i}"),
            format!("<context id=\"@ID@\" style-ref=\"comment\" class=\"comment\" class-disabled=\"no-spell-check\"><start>{}</start><end>{}</end>{}</context>", e(&rx(o)), e(&rx(c)), comment_folds(u)),
        );
    }
    // delimiters (strings)
    for (k, d) in u.delimiters.iter().enumerate() {
        for (j, o) in d.open.iter().enumerate() {
            let closes: Vec<&String> = match d.close.get(j) {
                Some(c) if d.close.len() == d.open.len() => vec![c],
                _ => d.close.iter().collect(),
            };
            let eol = closes.is_empty() || closes.iter().any(|c| c.is_empty());
            let ends: Vec<String> = closes.iter().filter(|c| !c.is_empty()).map(|c| rx(c)).collect();
            let end = if ends.is_empty() { String::new() } else { format!("<end>{}</end>", e(&format!("(?:{})", ends.join("|")))) };
            let esc = if d.escape.is_empty() {
                String::new()
            } else {
                let alts: Vec<String> = d.escape.iter().map(|s| rx(s)).collect();
                format!("<include><context id=\"delim{}-{j}-escape\" style-ref=\"delimiters{}\"><match>{}</match></context></include>", k + 1, k + 1, e(&format!("(?:{}).", alts.join("|"))))
            };
            ctx(
                &mut x,
                format!("delim{}-{j}", k + 1),
                format!(
                    "<context id=\"@ID@\" style-ref=\"delimiters{}\" class=\"string\" class-disabled=\"no-spell-check\"{}><start>{}</start>{end}{esc}</context>",
                    k + 1,
                    if eol { " end-at-line-end=\"true\"" } else { "" },
                    e(&rx(o))
                ),
            );
        }
    }
    // fold words, keywords, numbers, operators
    // round 22: every list as groups of small patterns (ids with a number)
    let mut many = |x: &mut String, id: &str, style: &str, pats: Vec<String>| {
        let n = pats.len();
        for (k, a) in pats.into_iter().enumerate() {
            let cid = if n == 1 { id.to_string() } else { format!("{id}-{}", k + 1) };
            ctx(x, cid, format!("<context id=\"@ID@\" style-ref=\"{style}\"><match>{}</match></context>", e(&a)));
        }
    };
    many(&mut x, "folder-code1", "folder-code1", groups(&[u.fold.open1.clone(), u.fold.close1.clone()].concat(), false, false));
    many(&mut x, "folder-code2", "folder-code2", groups(&[u.fold.open2.clone(), u.fold.close2.clone()].concat(), true, false));
    for (i, list) in u.keywords.iter().enumerate() {
        let s = format!("keywords{}", i + 1);
        many(&mut x, &s, &s, groups(list, true, u.prefix[i]));
    }
    many(&mut x, "numbers", "numbers", vec![number_rx(u)]);
    let ops2: Vec<String> = groups(&u.operators2, false, false).into_iter().map(|a| format!("(?<=\\s|^)(?:{a})(?=\\s|$)")).collect();
    many(&mut x, "operators2", "operators", ops2);
    many(&mut x, "operators1", "operators", groups(&u.operators1, false, false));
    let _ = writeln!(x, "    <context id=\"{id}\" class=\"no-spell-check\">\n      <include>");
    for i in &inc {
        let _ = writeln!(x, "        <context ref=\"{i}\"/>");
    }
    let _ = writeln!(x, "      </include>\n    </context>\n  </definitions>\n</language>");
    x
}

/// Fold words inside comments ("region"/"endregion") get their own colour.
fn comment_folds(u: &Udl) -> String {
    let g = groups(&[u.fold_comment_open.clone(), u.fold_comment_close.clone()].concat(), true, false);
    if g.is_empty() {
        return String::new();
    }
    let inner: String = g.iter().map(|a| format!("<context style-ref=\"folder-comment\"><match>{}</match></context>", xmlmini::escape(a))).collect();
    format!("<include>{inner}</include>")
}

/// Round 22: compiles every regular expression of a generated language file
/// with the engine GtkSourceView uses (GRegex/PCRE2) and names the ones that
/// fail – shown to the person after an import instead of a silent language
/// without colours.
pub fn check_regexes(xml: &str) -> Vec<String> {
    let root = match xmlmini::parse(xml) {
        Ok(r) => r,
        Err(e) => return vec![e],
    };
    let caseless = {
        let mut d = Vec::new();
        root.descendants("default-regex-options", &mut d);
        d.first().and_then(|o| o.attr("case-sensitive")).is_some_and(|v| v == "false")
    };
    let mut out = Vec::new();
    for tag in ["match", "start", "end"] {
        let mut ms = Vec::new();
        root.descendants(tag, &mut ms);
        for m in ms {
            let flags = if caseless { gtk::glib::RegexCompileFlags::CASELESS } else { gtk::glib::RegexCompileFlags::empty() };
            if let Err(err) = gtk::glib::Regex::new(&m.text, flags, gtk::glib::RegexMatchFlags::empty()) {
                let what: String = m.text.chars().take(40).collect();
                out.push(crate::tr!("Muster „{}…“ ({} KB): {}", what, m.text.len() / 1024, err.message()));
            }
        }
    }
    out
}

/// A style id of this language in a colour scheme: "<lang>:<style>".
pub fn scheme_style_id(lang: &str, style: &str) -> String {
    format!("{lang}:{style}")
}

// ---------------------------------------------------------------------------
// fold regions at fold words (pure, also used in a worker thread)
// ---------------------------------------------------------------------------

/// Round 31 (Korrekturrunde L, 6): at most this many fold words per language.
pub const MAX_FOLD_WORDS: usize = 1000;

/// How many fold words a definition has (code and comments).
pub fn fold_word_count(u: &Udl) -> usize {
    u.fold.open1.len() + u.fold.close1.len() + u.fold.open2.len() + u.fold.close2.len() + u.fold_comment_open.len() + u.fold_comment_close.len()
}

/// The fold words as a tree of characters: from every position of the text
/// one walk down the tree finds every word that starts there (before, each
/// word was compared at each position: 2 MB × 4000 words took 93 s).
struct FoldTrie {
    /// first characters below 128 → node
    ascii: [u32; 128],
    /// per node: (character, child), the words ending here (open, whole word) in list order
    nodes: Vec<(Vec<(char, u32)>, Vec<(bool, bool)>)>,
}

impl FoldTrie {
    fn new() -> FoldTrie {
        FoldTrie { ascii: [0; 128], nodes: vec![(Vec::new(), Vec::new())] }
    }
    fn child(&self, node: usize, c: char) -> Option<usize> {
        if node == 0 && (c as u32) < 128 {
            let n = self.ascii[c as usize];
            return (n != 0).then_some(n as usize);
        }
        self.nodes[node].0.iter().find(|(x, _)| *x == c).map(|(_, n)| *n as usize)
    }
    fn insert(&mut self, w: &[char], open: bool, whole: bool) {
        let mut node = 0usize;
        for &c in w {
            node = match self.child(node, c) {
                Some(n) => n,
                None => {
                    let n = self.nodes.len() as u32;
                    self.nodes.push((Vec::new(), Vec::new()));
                    if node == 0 && (c as u32) < 128 {
                        self.ascii[c as usize] = n;
                    } else {
                        self.nodes[node].0.push((c, n));
                    }
                    n as usize
                }
            };
        }
        self.nodes[node].1.push((open, whole));
    }
}

/// Blocks between fold words spanning more than one line: (first, last line).
/// `skip`: sorted char ranges (strings, comments) to ignore.
#[cfg_attr(not(test), allow(dead_code))]
pub fn word_regions(text: &str, skip: &[(usize, usize)], f: &FoldWords) -> Vec<(i32, i32)> {
    word_regions_until(text, skip, f, &|| false).unwrap_or_default()
}

/// `word_regions` that stops (None) as soon as `cancelled()` says so – it is
/// asked every 64 K characters (a newer computation replaces this one).
pub fn word_regions_until(text: &str, skip: &[(usize, usize)], f: &FoldWords, cancelled: &dyn Fn() -> bool) -> Option<Vec<(i32, i32)>> {
    let norm = |s: &str| if f.case_ignored { s.chars().flat_map(|c| c.to_lowercase().take(1)).collect::<Vec<char>>() } else { s.chars().collect() };
    let mut trie = FoldTrie::new();
    let mut any = false;
    for (list, open, whole) in [(&f.open1, true, false), (&f.close1, false, false), (&f.open2, true, true), (&f.close2, false, true)] {
        // (the limit holds for old definitions too)
        for w in list.iter().take(MAX_FOLD_WORDS) {
            if !w.is_empty() {
                trie.insert(&norm(w), open, whole);
                any = true;
            }
        }
    }
    if !any {
        return Some(Vec::new());
    }
    let chars: Vec<char> = if f.case_ignored { text.chars().flat_map(|c| c.to_lowercase().take(1)).collect() } else { text.chars().collect() };
    let mut stack: Vec<i32> = Vec::new();
    let mut out: BTreeMap<i32, i32> = BTreeMap::new();
    let (mut line, mut si, mut i) = (0i32, 0usize, 0usize);
    let mut ends: Vec<(usize, usize)> = Vec::new();
    let mut next_check = 0usize;
    while i < chars.len() {
        if i >= next_check {
            if cancelled() {
                return None;
            }
            next_check = i + 65_536;
        }
        let c = chars[i];
        if c == '\n' {
            line += 1;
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
        // every word starting here: (length, node)
        ends.clear();
        let mut node = 0usize;
        let mut k = i;
        while k < chars.len() {
            match trie.child(node, chars[k]) {
                Some(n) => {
                    node = n;
                    k += 1;
                    if !trie.nodes[node].1.is_empty() {
                        ends.push((k - i, node));
                    }
                }
                None => break,
            }
        }
        // the longest word first (like before); a whole word needs no word character around it
        let mut hit = None;
        'found: for &(len, n) in ends.iter().rev() {
            for &(open, whole) in &trie.nodes[n].1 {
                if whole {
                    let before = i > 0 && is_word(chars[i - 1]) && is_word(chars[i]);
                    let after = i + len < chars.len() && is_word(chars[i + len]) && is_word(chars[i + len - 1]);
                    if before || after {
                        continue;
                    }
                }
                hit = Some((len, open));
                break 'found;
            }
        }
        match hit {
            Some((n, true)) => {
                stack.push(line);
                i += n;
            }
            Some((n, false)) => {
                if let Some(start) = stack.pop() {
                    if line > start {
                        let e = out.entry(start).or_insert(line);
                        *e = (*e).max(line);
                    }
                }
                i += n;
            }
            None => i += 1,
        }
    }
    Some(out.into_iter().collect())
}

// ---------------------------------------------------------------------------
// storage
// ---------------------------------------------------------------------------

/// Kladde++'s language folder (generated .lang and .json).
pub fn dir() -> PathBuf {
    gtk::glib::user_data_dir().join("kladde").join("language-specs")
}

/// Every imported language (sorted by name).
pub fn list_in(dir: &Path) -> Vec<Stored> {
    let mut out: Vec<Stored> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str::<Stored>(&t).ok())
        .filter(|s| s.id.starts_with("udl-") && dir.join(format!("{}.lang", s.id)).exists())
        .collect();
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

/// Writes the language files of `u` into `dir`. Ok(id).
pub fn store_in(dir: &Path, u: &Udl, source: &str) -> Result<String, String> {
    // write-path(own): the language folder of Kladde++
    // write-check(guard: own_dir_writable): the own language folder
    own_dir_writable(dir)?;
    let id = id_for(&u.name);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut words: Vec<String> = u.keywords.iter().flatten().filter(|w| w.chars().any(is_word)).cloned().collect();
    words.extend(u.fold.open2.iter().chain(&u.fold.close2).cloned());
    words.sort();
    words.dedup();
    let st = Stored {
        id: id.clone(),
        name: u.name.clone(),
        exts: u.exts.clone(),
        styles: u.styles.clone(),
        fold: u.fold.clone(),
        words,
        line_comment: u.line_comments.first().cloned(),
        block_comment: u.block_comments.first().cloned(),
        source: source.to_string(),
    };
    crate::textio::atomic_write(&dir.join(format!("{id}.lang")), lang_xml(u, &id).as_bytes()).map_err(|e| e.to_string())?;
    // Paket H: the whole definition (Notepad++'s format) – the editor reads it back
    crate::textio::atomic_write(&dir.join(format!("{id}.udl.xml")), to_xml(u).as_bytes()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&st).map_err(|e| e.to_string())?;
    crate::textio::atomic_write(&dir.join(format!("{id}.json")), json.as_bytes()).map_err(|e| e.to_string())?;
    Ok(id)
}

/// Removes language `id` from `dir` (only our own "udl-" files).
/// Round 31 (Korrekturrunde L, 7): Kladde++'s own language folder is written
/// only by the main instance in a run that may write.
fn own_dir_writable(dir: &Path) -> Result<(), String> {
    match crate::fileio::config_writes_blocked() {
        Some(why) if dir == self::dir().as_path() => Err(why.to_string()),
        _ => Ok(()),
    }
}

pub fn remove_in(dir: &Path, id: &str) -> Result<(), String> {
    // write-check(guard: own_dir_writable): the own language folder
    own_dir_writable(dir)?;
    if !id.starts_with("udl-") || id.contains(['/', '\\', '.']) {
        return Err(crate::i18n::t("Keine importierte Sprache").into());
    }
    for ext in ["lang", "json", "udl.xml"] {
        let p = dir.join(format!("{id}.{ext}"));
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Paket H: writing Notepad++'s format (export, and the editor's own copy)
// ---------------------------------------------------------------------------

/// A word for a keyword list (Korrekturrunde M, 11: as Notepad++ writes it) –
/// in quotes when it has blanks or starts with a quote; a code value also when
/// it starts like a group ("((").
fn word_out(w: &str) -> String {
    // (a single quote stays as it is: `00" 01\ 02"`, the usual string delimiter)
    if w.chars().any(char::is_whitespace) || (w.starts_with('"') && w != "\"") || w.starts_with("((") {
        format!("\"{w}\"")
    } else {
        w.to_string()
    }
}

fn list_out(v: &[String]) -> String {
    v.iter().map(|w| word_out(w)).collect::<Vec<_>>().join(" ")
}

/// A coded list as Notepad++ writes it (Korrekturrunde M, 11): every value
/// with its two-digit code (several values: the code again), a value with
/// blanks, a quote at the start or "((" in quotes, the end of the line as
/// "((EOL))".
fn coded_out(groups: &[(u8, &[String])]) -> String {
    let mut parts = Vec::new();
    for (code, vals) in groups {
        for v in vals.iter() {
            if v.is_empty() {
                parts.push(format!("{code:02}((EOL))"));
            } else {
                parts.push(format!("{code:02}{}", word_out(v)));
            }
        }
    }
    parts.join(" ")
}

fn hex6(c: &Option<String>, default: &str) -> String {
    c.as_deref().map(|c| c.trim_start_matches('#').to_ascii_uppercase()).unwrap_or_else(|| default.to_string())
}

/// Notepad++'s XML of `u` (UDL 2.1) – what `parse` reads back.
pub fn to_xml(u: &Udl) -> String {
    use std::fmt::Write;
    let e = xmlmini::escape;
    let yn = |b: bool| if b { "yes" } else { "no" };
    let mut x = String::new();
    let _ = writeln!(x, "<NotepadPlus>");
    let _ = writeln!(x, "    <UserLang name=\"{}\" ext=\"{}\" udlVersion=\"2.1\">", e(&u.name), e(&u.exts.join(" ")));
    let _ = writeln!(x, "        <Settings>");
    let _ = writeln!(x, "            <Global caseIgnored=\"{}\" allowFoldOfComments=\"no\" foldCompact=\"no\" forcePureLC=\"{}\" decimalSeparator=\"0\" />", yn(u.case_ignored), u.line_comment_pos);
    let prefix: Vec<String> = (0..8).map(|i| format!("Keywords{}=\"{}\"", i + 1, yn(u.prefix[i]))).collect();
    let _ = writeln!(x, "            <Prefix {} />", prefix.join(" "));
    let _ = writeln!(x, "        </Settings>");
    let _ = writeln!(x, "        <KeywordLists>");
    let (opens, closes): (Vec<String>, Vec<String>) = u.block_comments.iter().cloned().unzip();
    let comment_groups: Vec<(u8, &[String])> = vec![(0, &u.line_comments), (1, &u.line_comment_continue), (2, &u.line_comment_close), (3, &opens), (4, &closes)];
    let comments = coded_out(&comment_groups);
    let mut kw = |name: &str, text: String, exact: Option<String>| {
        match exact {
            Some(j) => {
                let _ = writeln!(x, "            <Keywords name=\"{}\" kladdeExact=\"{}\">{}</Keywords>", e(name), e(&j), e(&text));
            }
            None => {
                let _ = writeln!(x, "            <Keywords name=\"{}\">{}</Keywords>", e(name), e(&text));
            }
        }
    };
    // (a list or coded list whose text would not give it back: also exactly)
    let plain = |v: &[String]| -> (String, Option<String>) {
        let text = list_out(v);
        // (plain words – no blank, no quote at the start – always come back: no second reading)
        if v.iter().all(|w| !w.is_empty() && !w.starts_with('"') && !w.chars().any(char::is_whitespace)) {
            return (text, None);
        }
        let back: Vec<String> = words(&text);
        let exact = (back != v).then(|| serde_json::to_string(v).unwrap_or_default());
        (text, exact)
    };
    let coded_exact = |groups: &[(u8, &[String])], text: &str| -> Option<String> {
        let want: BTreeMap<u8, Vec<String>> = groups.iter().filter(|(_, v)| !v.is_empty()).map(|(c, v)| (*c, v.to_vec())).collect();
        (coded(text) != want).then(|| serde_json::to_string(&want).unwrap_or_default())
    };
    let ce = coded_exact(&comment_groups, &comments);
    kw("Comments", comments, ce);
    let mut kwl = |name: &str, v: &[String]| {
        let (t, ex) = plain(v);
        kw(name, t, ex);
    };
    kwl("Numbers, prefix1", &u.num_prefix);
    kwl("Numbers, prefix2", &[]);
    kwl("Numbers, extras1", &u.num_extras);
    kwl("Numbers, extras2", &[]);
    kwl("Numbers, suffix1", &u.num_suffix);
    kwl("Numbers, suffix2", &[]);
    kwl("Numbers, range", &u.num_range);
    kwl("Operators1", &u.operators1);
    kwl("Operators2", &u.operators2);
    kwl("Folders in code1, open", &u.fold.open1);
    kwl("Folders in code1, middle", &[]);
    kwl("Folders in code1, close", &u.fold.close1);
    kwl("Folders in code2, open", &u.fold.open2);
    kwl("Folders in code2, middle", &[]);
    kwl("Folders in code2, close", &u.fold.close2);
    kwl("Folders in comment, open", &u.fold_comment_open);
    kwl("Folders in comment, middle", &[]);
    kwl("Folders in comment, close", &u.fold_comment_close);
    for i in 0..8 {
        kwl(&format!("Keywords{}", i + 1), &u.keywords[i]);
    }
    let mut groups: Vec<(u8, &[String])> = Vec::new();
    for (k, d) in u.delimiters.iter().enumerate() {
        let k = k as u8;
        groups.push((k * 3, &d.open));
        groups.push((k * 3 + 1, &d.escape));
        groups.push((k * 3 + 2, &d.close));
    }
    let dt = coded_out(&groups);
    let de = coded_exact(&groups, &dt);
    drop(kwl);
    kw("Delimiters", dt, de);
    let _ = writeln!(x, "        </KeywordLists>");
    let _ = writeln!(x, "        <Styles>");
    let _ = writeln!(x, "            <WordsStyle name=\"DEFAULT\" fgColor=\"000000\" bgColor=\"FFFFFF\" colorStyle=\"0\" fontStyle=\"0\" nesting=\"0\" />");
    for (udl_name, id, _, _) in STYLES {
        let st = u.styles.get(*id).cloned().unwrap_or_default();
        let cs = u32::from(st.fg.is_some()) | (u32::from(st.bg.is_some()) << 1);
        let font = u32::from(st.bold) | (u32::from(st.italic) << 1) | (u32::from(st.underline) << 2);
        let _ = writeln!(
            x,
            "            <WordsStyle name=\"{udl_name}\" fgColor=\"{}\" bgColor=\"{}\" colorStyle=\"{cs}\" fontStyle=\"{font}\" nesting=\"0\" />",
            hex6(&st.fg, "000000"),
            hex6(&st.bg, "FFFFFF")
        );
    }
    let _ = writeln!(x, "        </Styles>");
    let _ = writeln!(x, "    </UserLang>");
    let _ = writeln!(x, "</NotepadPlus>");
    x
}

/// The whole definition of a stored language: its own copy (written since
/// Paket H), or – for languages imported before – what the description keeps
/// (keywords in list 1, the first comments, colours, extensions, fold words).
pub fn load_full_in(dir: &Path, id: &str) -> Option<Udl> {
    if let Some(u) = std::fs::read_to_string(dir.join(format!("{id}.udl.xml"))).ok().and_then(|x| parse(&x).ok()).and_then(|v| v.into_iter().next()) {
        return Some(u);
    }
    let st: Stored = serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()?;
    let mut u = Udl { name: st.name, exts: st.exts, styles: st.styles, fold: st.fold.clone(), ..Default::default() };
    u.case_ignored = st.fold.case_ignored;
    u.keywords[0] = st.words;
    u.line_comments = st.line_comment.into_iter().collect();
    u.block_comments = st.block_comment.into_iter().collect();
    u.warnings.push(crate::i18n::t("Vor Paket H importiert: nur Schlüsselwörter (in Liste 1), Kommentare, Farben, Endungen und Faltwörter sind erhalten.").to_string());
    Some(u)
}

pub fn load_full(id: &str) -> Option<Udl> {
    load_full_in(&dir(), id)
}

/// Checks a definition before it is written: the generated language must be
/// valid (regular expressions), lists within their limits. Err: the message.
pub fn validate(u: &Udl) -> Result<(), String> {
    if u.name.trim().is_empty() {
        return Err(crate::i18n::t("Die Sprache braucht einen Namen.").into());
    }
    let words: usize = u.keywords.iter().map(Vec::len).sum::<usize>() + u.operators1.len() + u.operators2.len();
    if words > MAX_WORDS {
        return Err(crate::tr!("Zu viele Wörter ({words}; höchstens {MAX_WORDS})."));
    }
    let folds = fold_word_count(u);
    if folds > MAX_FOLD_WORDS {
        return Err(crate::tr!("Zu viele Faltwörter ({folds}; höchstens {MAX_FOLD_WORDS})."));
    }
    let coded = u.line_comments.len() + u.block_comments.len() + u.delimiters.iter().map(|d| d.open.len()).sum::<usize>();
    if coded > MAX_CODED * 4 {
        return Err(crate::tr!("Zu viele Kommentar- und Begrenzer-Anfänge ({coded})."));
    }
    let bad = check_regexes(&lang_xml(u, &id_for(&u.name)));
    if let Some(b) = bad.first() {
        return Err(crate::tr!("Ein Ausdruck der erzeugten Sprache ist ungültig: {b}"));
    }
    Ok(())
}

/// Renames a stored language (its id follows the name). Ok(new id).
pub fn rename_in(dir: &Path, id: &str, new_name: &str) -> Result<String, String> {
    own_dir_writable(dir)?;
    let mut u = load_full_in(dir, id).ok_or_else(|| crate::i18n::t("Sprache nicht gefunden").to_string())?;
    let new_id = id_for(new_name);
    if new_id != id && dir.join(format!("{new_id}.lang")).exists() {
        return Err(crate::tr!("Eine Sprache „{new_name}“ gibt es schon."));
    }
    u.name = new_name.to_string();
    let source = list_in(dir).into_iter().find(|s| s.id == id).map(|s| s.source).unwrap_or_default();
    let got = store_in(dir, &u, &source)?;
    if got != id {
        remove_in(dir, id)?;
    }
    Ok(got)
}

// ---------------------------------------------------------------------------
// the language manager (with Kladde++'s folder) and the window side
// ---------------------------------------------------------------------------

thread_local! {
    static MANAGER: RefCell<Option<sourceview5::LanguageManager>> = const { RefCell::new(None) };
    static STORED: RefCell<Option<Rc<Vec<Stored>>>> = const { RefCell::new(None) };
    /// earlier managers stay alive: tabs may still use their languages, and
    /// GtkSourceView complains when a language goes while its highlighting data lives
    static OLD: RefCell<Vec<sourceview5::LanguageManager>> = const { RefCell::new(Vec::new()) };
}

/// The language manager of Kladde++: GtkSourceView's languages plus the
/// imported ones. A new one after an import or removal (GtkSourceView reads
/// its folders only once).
pub fn manager() -> sourceview5::LanguageManager {
    MANAGER.with(|m| {
        if let Some(lm) = m.borrow().as_ref() {
            return lm.clone();
        }
        let lm = sourceview5::LanguageManager::new();
        let mut path: Vec<String> = lm.search_path().iter().map(|s| s.to_string()).collect();
        let ours = dir().to_string_lossy().to_string();
        if !path.contains(&ours) {
            path.push(ours);
        }
        let refs: Vec<&str> = path.iter().map(String::as_str).collect();
        lm.set_search_path(&refs);
        *m.borrow_mut() = Some(lm.clone());
        lm
    })
}

/// The imported languages (cached).
pub fn stored() -> Rc<Vec<Stored>> {
    STORED.with(|s| {
        s.borrow_mut()
            .get_or_insert_with(|| {
                // round 31: the list a worker thread read right after an import
                let pre = PRELOADED.lock().ok().and_then(|mut p| p.take()).filter(|(d, _)| *d == dir());
                Rc::new(pre.map(|(_, v)| v).unwrap_or_else(|| list_in(&dir())))
            })
            .clone()
    })
}

/// Round 31: the language list read by the import's worker thread (the
/// window's thread only takes it – 100 000 words of JSON cost it 100 ms under load).
static PRELOADED: std::sync::Mutex<Option<(PathBuf, Vec<Stored>)>> = std::sync::Mutex::new(None);

/// (worker thread) reads the language list of `dir` for the next `stored()`.
pub fn preload(dir: &Path) {
    let v = list_in(dir);
    if let Ok(mut p) = PRELOADED.lock() {
        *p = Some((dir.to_path_buf(), v));
    }
}

/// After an import or removal: new manager, new list.
pub fn reload() {
    if let Some(old) = MANAGER.with(|m| m.borrow_mut().take()) {
        OLD.with(|o| o.borrow_mut().push(old));
    }
    STORED.with(|s| *s.borrow_mut() = None);
    sync_fold_words();
}

/// The imported language for a file name (its extension), if any – these win
/// over GtkSourceView's guess, like in Notepad++.
pub fn language_for_file(name: &str) -> Option<String> {
    let ext = name.rsplit_once('.')?.1.to_lowercase();
    stored().iter().find(|s| s.exts.iter().any(|e| e.to_lowercase() == ext)).map(|s| s.id.clone())
}

/// Fold words of the imported languages, for the worker threads of folding.
static FOLD_WORDS: std::sync::RwLock<Vec<(String, FoldWords)>> = std::sync::RwLock::new(Vec::new());

fn sync_fold_words() {
    let v: Vec<(String, FoldWords)> = stored().iter().filter(|s| !s.fold.is_empty()).map(|s| (s.id.clone(), s.fold.clone())).collect();
    if let Ok(mut w) = FOLD_WORDS.write() {
        *w = v;
    }
}

/// The fold words of language `id` (index for `fold_words_at`).
pub fn fold_index(id: &str) -> Option<usize> {
    if !id.starts_with("udl-") {
        return None;
    }
    if FOLD_WORDS.read().map(|w| w.is_empty()).unwrap_or(true) {
        sync_fold_words();
    }
    FOLD_WORDS.read().ok()?.iter().position(|(i, _)| i == id)
}

pub fn fold_words_at(i: usize) -> Option<FoldWords> {
    FOLD_WORDS.read().ok()?.get(i).map(|(_, f)| f.clone())
}

/// The styles of all imported languages for a colour scheme with background
/// `bg` ("#rrggbb"): colours that are hard to read on it are left out (the
/// scheme's own colour for that kind of word stays), bold/italic stay.
pub fn scheme_styles(bg: Option<&str>) -> BTreeMap<String, crate::stylecfg::Attr> {
    let mut out = BTreeMap::new();
    for s in stored().iter() {
        for (sid, st) in &s.styles {
            let fg = st.fg.clone().filter(|f| bg.is_none_or(|b| contrast(f, b) >= 3.0));
            // a background only where the foreground on it is readable too
            let bgc = st.bg.clone().filter(|b| bg.is_none_or(|sb| contrast(b, sb) < 1.6 || fg.is_some()));
            let a = crate::stylecfg::Attr {
                fg,
                bg: bgc,
                bold: st.bold.then_some(true),
                italic: st.italic.then_some(true),
                underline: st.underline.then_some(true),
                scale: None,
            };
            if !a.is_empty() {
                out.insert(scheme_style_id(&s.id, sid), a);
            }
        }
    }
    out
}

fn luminance(hex: &str) -> Option<f64> {
    let h = hex.trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let ch = |i: usize| -> Option<f64> {
        let v = u8::from_str_radix(&h[i..i + 2], 16).ok()? as f64 / 255.0;
        Some(if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })
    };
    Some(0.2126 * ch(0)? + 0.7152 * ch(2)? + 0.0722 * ch(4)?)
}

/// WCAG contrast ratio of two colours (1 … 21).
pub fn contrast(a: &str, b: &str) -> f64 {
    match (luminance(a), luminance(b)) {
        (Some(x), Some(y)) => (x.max(y) + 0.05) / (x.min(y) + 0.05),
        _ => 21.0,
    }
}

/// Imports every language of a UDL file. Ok(names imported).
pub fn import_text(xml: &str, source: &str) -> Result<Vec<String>, String> {
    let (names, _) = import_work(xml, source, &dir(), &std::sync::atomic::AtomicBool::new(false), &|_| {})?;
    reload();
    Ok(names)
}

/// Round 22: the import without the window (for a worker thread): reads,
/// builds every language file, compiles its patterns (a language whose
/// patterns fail is not stored – the error is returned) and only then writes
/// all files. `cancel` stops before anything is written; `progress` gets 0..1.
/// Ok((names, warnings)) – the warnings name what had to be cut.
pub fn import_work(xml: &str, source: &str, dir: &Path, cancel: &std::sync::atomic::AtomicBool, progress: &dyn Fn(f64)) -> Result<(Vec<String>, Vec<String>), String> {
    use std::sync::atomic::Ordering;
    let stopped = || crate::i18n::t("Import abgebrochen").to_string();
    progress(0.05);
    let langs = parse(xml)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(stopped());
    }
    progress(0.3);
    let mut warnings = Vec::new();
    for (k, u) in langs.iter().enumerate() {
        let l = lang_xml(u, &id_for(&u.name));
        let bad = check_regexes(&l);
        if !bad.is_empty() {
            return Err(crate::tr!("„{}“ kann nicht eingefärbt werden:\n{}", u.name, bad.iter().take(3).cloned().collect::<Vec<_>>().join("\n")));
        }
        for w in &u.warnings {
            warnings.push(format!("{}: {w}", u.name));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(stopped());
        }
        progress(0.3 + 0.6 * (k + 1) as f64 / langs.len() as f64);
    }
    let mut names = Vec::new();
    for u in &langs {
        store_in(dir, u, source)?;
        names.push(u.name.clone());
    }
    progress(1.0);
    Ok((names, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = include_str!("../data/testdata/udl/userDefineLang.xml");
    const ASM: &str = include_str!("../data/testdata/udl/Minimal_Asm.udl.xml");
    const BAD: &str = include_str!("../data/testdata/udl/Boese.udl.xml");

    #[test]
    fn reads_userdefinelang_with_two_languages() {
        let v = parse(ALL).unwrap();
        assert_eq!(v.len(), 2);
        let a = &v[0];
        assert_eq!(a.name, "Kladde++ Ablauf");
        assert_eq!(a.exts, ["kab", "ablauf"]);
        assert!(a.case_ignored);
        assert_eq!(a.keywords[0], ["setze", "gib", "zurück", "bis zum ende"]);
        assert!(a.prefix[2]);
        assert_eq!(a.line_comments, ["//", "#"]);
        assert_eq!(a.block_comments, [("/*".to_string(), "*/".to_string())]);
        assert_eq!(a.operators1.len(), 10);
        assert_eq!(a.delimiters[0].open, ["\""]);
        assert_eq!(a.delimiters[0].escape, ["\\"]);
        assert_eq!(a.delimiters[0].close, ["\""]);
        assert_eq!(a.delimiters[2].open, ["[["]);
        assert_eq!(a.fold.open2, ["wenn", "schleife"]);
        assert_eq!(a.fold.close1, ["}"]);
        assert_eq!(a.num_prefix, ["0x"]);
        let k1 = &a.styles["keywords1"];
        assert_eq!((k1.fg.as_deref(), k1.bold, k1.bg.as_deref()), (Some("#0000ff"), true, None));
        // colorStyle 3: foreground and background
        assert_eq!(a.styles["keywords8"].bg.as_deref(), Some("#ffff80"));
        assert!(a.styles["comment"].italic);
        let b = &v[1];
        assert_eq!(b.line_comment_pos, 1);
        // "((EOL \"))": end of line or a quote
        assert_eq!(b.delimiters[1].close, ["", "\""]);
    }

    #[test]
    fn single_udl_file() {
        let v = parse(ASM).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name, "Mini-Assembler");
        assert_eq!(v[0].num_prefix, ["$", "0x", "%"]);
        assert_eq!(v[0].line_comment_pos, 2);
        assert!(v[0].styles["keywords3"].bold && v[0].styles["keywords3"].italic);
        assert_eq!(id_for(&v[0].name), "udl-mini-assembler");
        assert_eq!(id_for("Konfig (INI-artig)"), "udl-konfig-ini-artig");
        assert_eq!(id_for("Größe"), "udl-grose");
    }

    #[test]
    fn hostile_file_is_safe() {
        let v = parse(BAD).unwrap();
        let u = &v[0];
        // no entity was expanded
        assert!(u.keywords[0].iter().any(|w| w == "&lol2;"));
        assert_eq!(u.line_comments, ["&xxe;"]);
        assert!(!u.styles.contains_key("keywords1") || u.styles["keywords1"].fg.is_none());
        let x = lang_xml(u, &id_for(&u.name));
        // well-formed again and every regex piece compiles
        let root = xmlmini::parse(&x).unwrap();
        assert_eq!(root.attr("name"), Some(u.name.as_str()));
        let mut ms = Vec::new();
        root.descendants("match", &mut ms);
        root.descendants("start", &mut ms);
        root.descendants("end", &mut ms);
        assert!(ms.len() > 3);
        for m in ms {
            regex_ok(&m.text);
        }
        assert!(!x.contains("passwd"));
    }

    fn regex_ok(p: &str) {
        // GtkSourceView's extra escapes (\%[ …) are not used; plain PCRE
        assert!(gtk::glib::Regex::new(p, gtk::glib::RegexCompileFlags::empty(), gtk::glib::RegexMatchFlags::empty()).is_ok(), "{p}");
    }

    #[test]
    fn generated_language_is_valid_and_matches() {
        for u in parse(ALL).unwrap().iter().chain(parse(ASM).unwrap().iter()) {
            let id = id_for(&u.name);
            let x = lang_xml(u, &id);
            let root = xmlmini::parse(&x).unwrap();
            assert_eq!(root.attr("id"), Some(id.as_str()));
            let mut ms = Vec::new();
            root.descendants("match", &mut ms);
            for m in &ms {
                regex_ok(&m.text);
            }
        }
        let u = &parse(ALL).unwrap()[0];
        let x = lang_xml(u, "udl-t");
        assert!(x.contains("<property name=\"globs\">*.kab;*.ablauf</property>"));
        assert!(x.contains("case-sensitive=\"false\""));
        // keyword pattern: whole words, the multi-word keyword too
        let k = keyword_rx(&x, "keywords1");
        let re = regex::Regex::new(&k.replace("(?<![\\w])", "\\b").replace("(?![\\w])", "\\b")).unwrap();
        assert!(re.is_match("setze x"));
        assert!(re.is_match("bis zum ende"));
        assert!(!re.is_match("ersetzen"));
        // prefix keywords: "$" starts a word
        assert!(x.contains("keywords3"));
        // "c++", "a.b", "[x]" are literal
        let k8 = keyword_rx(&x, "keywords8");
        assert!(k8.contains("c\\+\\+") && k8.contains("a\\.b") && k8.contains("\\[x\\]"));
    }

    fn keyword_rx(x: &str, id: &str) -> String {
        let root = xmlmini::parse(x).unwrap();
        let mut cs = Vec::new();
        root.descendants("context", &mut cs);
        // round 22: a list may be several groups ("keywords1-2")
        let v: Vec<String> = cs
            .iter()
            .filter(|c| c.attr("id").is_some_and(|i| i == id || i.strip_prefix(id).is_some_and(|r| r.starts_with('-'))))
            .filter_map(|c| c.first("match"))
            .map(|m| format!("(?:{})", m.text))
            .collect();
        assert!(!v.is_empty(), "{id}");
        v.join("|")
    }

    #[test]
    fn fold_words_find_blocks() {
        let f = FoldWords { open1: vec!["{".into()], close1: vec!["}".into()], open2: vec!["wenn".into()], close2: vec!["ende".into()], case_ignored: true };
        let t = "WENN x\n  a {\n  b\n  }\nENDE\nwenndann\nende\n";
        let r = word_regions(t, &[], &f);
        assert_eq!(r, vec![(0, 4), (1, 3)]);
        // inside a string (skip) nothing counts
        let r = word_regions("\"wenn\"\nx\nende", &[(0, 6)], &f);
        assert!(r.is_empty());
    }

    #[test]
    fn store_list_remove() {
        let d = crate::testdir::root().join(format!("kladde-udl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for u in parse(ALL).unwrap() {
            store_in(&d, &u, "userDefineLang.xml").unwrap();
        }
        let l = list_in(&d);
        assert_eq!(l.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Kladde++ Ablauf", "Konfig (INI-artig)"]);
        assert!(l[0].words.contains(&"setze".to_string()));
        remove_in(&d, "udl-kladde-ablauf").unwrap();
        assert_eq!(list_in(&d).len(), 1);
        assert!(remove_in(&d, "../x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn contrast_rule() {
        assert!(contrast("#000000", "#ffffff") > 20.0);
        assert!(contrast("#0000ff", "#1e1e1e") < 3.0);
        assert!(contrast("#ffff80", "#ffffff") < 1.6);
    }
}
