// SPDX-License-Identifier: GPL-3.0-or-later
//! Line operations on plain strings (no GTK) – used by the editor commands
//! and covered by unit tests. Indentation is only ever measured in ASCII
//! spaces and tabs, so multi-byte whitespace can never split a character.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortMode {
    /// like Notepad++: lexicographic by code point (capital letters first)
    Lex,
    LexDesc,
    /// ignoring upper/lower case
    NoCase,
    NoCaseDesc,
    /// by the number at the start of the line (lines without one last)
    Number,
    NumberDesc,
    Length,
    LengthDesc,
    /// Paket F: by the rules of the language in use (glib collation)
    Locale,
    LocaleDesc,
    /// Paket F: the integer at the start of the line
    Integer,
    IntegerDesc,
    /// Paket F: decimal numbers with a comma ("3,14") / with a dot ("3.14")
    DecimalComma,
    DecimalCommaDesc,
    DecimalDot,
    DecimalDotDesc,
    /// reverse the order of the lines
    Reverse,
    /// shuffle (seeded, so it can be tested)
    Random(u64),
}

/// Leading ASCII spaces and tabs, in bytes.
pub fn indent_len(line: &str) -> usize {
    line.bytes().take_while(|b| *b == b' ' || *b == b'\t').count()
}

fn is_blank(line: &str) -> bool {
    line.chars().all(char::is_whitespace)
}

fn leading_number(line: &str) -> Option<f64> {
    let t = line.trim_start();
    let end = t
        .char_indices()
        .take_while(|(i, c)| c.is_ascii_digit() || *c == '.' || *c == ',' || ((*c == '-' || *c == '+') && *i == 0))
        .map(|(i, c)| i + c.len_utf8())
        .last()?;
    t[..end].replace(',', ".").parse().ok()
}

/// Paket F: the number at the start of `line` as `mode` reads it: integer
/// ("-12abc" → -12), decimal with comma ("3,5" → 3.5; dots are thousands
/// separators) or with a dot ("3.5"; commas are thousands separators).
pub fn number_key(line: &str, mode: SortMode) -> Option<f64> {
    let t = line.trim_start();
    let mut s = String::new();
    let mut seen_sep = false;
    for (i, c) in t.char_indices() {
        match (c, mode) {
            ('-' | '+', _) if i == 0 => s.push(c),
            (d, _) if d.is_ascii_digit() => s.push(d),
            (',', SortMode::DecimalComma | SortMode::DecimalCommaDesc) | ('.', SortMode::DecimalDot | SortMode::DecimalDotDesc) if !seen_sep => {
                seen_sep = true;
                s.push('.');
            }
            ('.', SortMode::DecimalComma | SortMode::DecimalCommaDesc) | (',', SortMode::DecimalDot | SortMode::DecimalDotDesc) => {}
            _ => break,
        }
    }
    let s = s.trim_end_matches('.');
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn numeric(mode: SortMode) -> bool {
    matches!(mode, SortMode::Integer | SortMode::IntegerDesc | SortMode::DecimalComma | SortMode::DecimalCommaDesc | SortMode::DecimalDot | SortMode::DecimalDotDesc)
}

fn descending(mode: SortMode) -> bool {
    matches!(
        mode,
        SortMode::LexDesc | SortMode::NoCaseDesc | SortMode::NumberDesc | SortMode::LengthDesc | SortMode::LocaleDesc | SortMode::IntegerDesc | SortMode::DecimalCommaDesc | SortMode::DecimalDotDesc
    )
}

/// The sort key of `s` for the language in use (g_utf8_collate_key): keys
/// compare as bytes like g_utf8_collate compares the texts.
pub fn collate_key(s: &str) -> Vec<u8> {
    let c = std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
    // SAFETY: a valid NUL-terminated UTF-8 string; the key is freed with g_free
    unsafe {
        let k = gtk::glib::ffi::g_utf8_collate_key(c.as_ptr(), -1);
        if k.is_null() {
            return Vec::new();
        }
        let v = std::ffi::CStr::from_ptr(k).to_bytes().to_vec();
        gtk::glib::ffi::g_free(k as *mut _);
        v
    }
}

/// Paket F: sorts whole `lines` by `keys` (one per line – e.g. the text of a
/// column of a rectangular selection). Stable; numbers: lines without one
/// stay last in both directions.
pub fn sort_keyed(lines: &[String], keys: &[String], mode: SortMode) -> Vec<String> {
    if matches!(mode, SortMode::Reverse | SortMode::Random(_)) || keys.len() != lines.len() {
        return sort(lines, mode);
    }
    let mut idx: Vec<usize> = (0..lines.len()).collect();
    if numeric(mode) {
        let nums: Vec<Option<f64>> = keys.iter().map(|k| number_key(k, mode)).collect();
        idx.sort_by(|a, b| match (nums[*a], nums[*b]) {
            (Some(x), Some(y)) => {
                let o = x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
                if descending(mode) { o.reverse() } else { o }
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
    } else if matches!(mode, SortMode::Locale | SortMode::LocaleDesc) {
        // the order of the language in use: g_utf8_collate_key once per line
        // (round 28: before, g_utf8_collate for every comparison – 100 000 lines
        // took over a second), then plain byte comparisons of the keys
        let coll: Vec<Vec<u8>> = keys.iter().map(|k| collate_key(k)).collect();
        idx.sort_by(|a, b| {
            let o = coll[*a].cmp(&coll[*b]);
            if descending(mode) { o.reverse() } else { o }
        });
    } else {
        let sorted_keys = sort(keys, mode);
        // the order of the keys, ties in their original order (round 26: a map
        // of the positions per key instead of a search per key)
        let mut positions: std::collections::HashMap<&str, std::collections::VecDeque<usize>> = std::collections::HashMap::with_capacity(keys.len());
        for (i, k) in keys.iter().enumerate() {
            positions.entry(k.as_str()).or_default().push_back(i);
        }
        idx = sorted_keys.iter().filter_map(|k| positions.get_mut(k.as_str()).and_then(|q| q.pop_front())).collect();
    }
    idx.into_iter().map(|i| lines[i].clone()).collect()
}

pub fn sort(lines: &[String], mode: SortMode) -> Vec<String> {
    let mut v = lines.to_vec();
    match mode {
        SortMode::Locale | SortMode::LocaleDesc | SortMode::Integer | SortMode::IntegerDesc | SortMode::DecimalComma | SortMode::DecimalCommaDesc | SortMode::DecimalDot | SortMode::DecimalDotDesc => {
            return sort_keyed(lines, lines, mode);
        }
        SortMode::Lex => v.sort(),
        SortMode::LexDesc => v.sort_by(|a, b| b.cmp(a)),
        SortMode::NoCase => v.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))),
        SortMode::NoCaseDesc => v.sort_by(|a, b| b.to_lowercase().cmp(&a.to_lowercase()).then_with(|| b.cmp(a))),
        SortMode::Number | SortMode::NumberDesc => {
            v.sort_by(|a, b| match (leading_number(a), leading_number(b)) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => a.cmp(b),
            });
            if mode == SortMode::NumberDesc {
                // numbers descending, lines without a number stay last
                let split = v.iter().position(|l| leading_number(l).is_none()).unwrap_or(v.len());
                v[..split].reverse();
            }
        }
        SortMode::Length => v.sort_by_key(|l| l.chars().count()),
        SortMode::LengthDesc => v.sort_by_key(|l| std::cmp::Reverse(l.chars().count())),
        SortMode::Reverse => v.reverse(),
        SortMode::Random(seed) => {
            // xorshift + Fisher–Yates
            let mut x = seed | 1;
            for i in (1..v.len()).rev() {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                v.swap(i, (x % (i as u64 + 1)) as usize);
            }
        }
    }
    v
}

/// Removes every repeated line (keeps the first occurrence).
pub fn remove_duplicates(lines: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    lines.iter().filter(|l| seen.insert(l.as_str())).cloned().collect()
}

/// Removes a line when it equals the line right before it.
pub fn remove_consecutive_duplicates(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    for l in lines {
        if out.last() != Some(l) {
            out.push(l.clone());
        }
    }
    out
}

/// Removes empty lines; with `blank` also lines with only whitespace.
pub fn remove_empty(lines: &[String], blank: bool) -> Vec<String> {
    lines
        .iter()
        .filter(|l| if blank { !is_blank(l) } else { !l.is_empty() })
        .cloned()
        .collect()
}

pub fn trim_trailing(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| l.trim_end_matches([' ', '\t']).to_string()).collect()
}

pub fn trim_leading(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| l.trim_start_matches([' ', '\t']).to_string()).collect()
}

pub fn join(lines: &[String]) -> String {
    let mut out = lines.first().map(|l| l.trim_end().to_string()).unwrap_or_default();
    for l in lines.iter().skip(1) {
        let t = l.trim();
        if !t.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(t);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CommentMode {
    Toggle,
    Add,
    Remove,
}

fn is_commented(line: &str, prefix: &str) -> bool {
    line[indent_len(line)..].starts_with(prefix)
}

/// Line comments. Empty lines stay as they are.
pub fn comment_lines(lines: &[String], prefix: &str, mode: CommentMode) -> Vec<String> {
    let content: Vec<&String> = lines.iter().filter(|l| !is_blank(l)).collect();
    let add = match mode {
        CommentMode::Add => true,
        CommentMode::Remove => false,
        CommentMode::Toggle => !content.iter().all(|l| is_commented(l, prefix)),
    };
    let indent = content.iter().map(|l| indent_len(l)).min().unwrap_or(0);
    lines
        .iter()
        .map(|l| {
            if is_blank(l) {
                return l.clone();
            }
            if add {
                // `indent` only counts ASCII bytes that every content line starts with
                format!("{}{} {}", &l[..indent], prefix, &l[indent..])
            } else if is_commented(l, prefix) {
                let ws = indent_len(l);
                let rest = &l[ws + prefix.len()..];
                format!("{}{}", &l[..ws], rest.strip_prefix(' ').unwrap_or(rest))
            } else {
                l.clone()
            }
        })
        .collect()
}

/// Block comment around the text.
pub fn block_comment(text: &str, start: &str, end: &str) -> String {
    let t = text.trim();
    if t.starts_with(start) && t.ends_with(end) && t.len() >= start.len() + end.len() {
        let inner = &t[start.len()..t.len() - end.len()];
        let lead = &text[..text.len() - text.trim_start().len()];
        let trail = &text[text.trim_end().len()..];
        format!("{lead}{}{trail}", inner.strip_prefix(' ').unwrap_or(inner).strip_suffix(' ').unwrap_or(inner))
    } else {
        format!("{start} {text} {end}")
    }
}

pub fn tabs_to_spaces(lines: &[String], width: usize) -> Vec<String> {
    let w = width.max(1);
    lines
        .iter()
        .map(|l| {
            let mut s = String::with_capacity(l.len());
            let mut col = 0;
            for c in l.chars() {
                if c == '\t' {
                    let n = w - (col % w);
                    s.push_str(&" ".repeat(n));
                    col += n;
                } else {
                    s.push(c);
                    col += 1;
                }
            }
            s
        })
        .collect()
}

pub fn spaces_to_tabs(lines: &[String], width: usize) -> Vec<String> {
    let w = width.max(1);
    lines
        .iter()
        .map(|l| {
            let lead = l.bytes().take_while(|b| *b == b' ').count();
            format!("{}{}{}", "\t".repeat(lead / w), " ".repeat(lead % w), &l[lead..])
        })
        .collect()
}

/// Paket F ("Leerzeichen in Tabs (alle)"): every run of spaces that reaches a
/// tab stop becomes a tab – in the whole line, not only at its start. Text in
/// between and single spaces before a stop stay.
pub fn spaces_to_tabs_all(lines: &[String], width: usize) -> Vec<String> {
    let w = width.max(1);
    lines
        .iter()
        .map(|l| {
            let mut out = String::with_capacity(l.len());
            let (mut col, mut spaces) = (0usize, 0usize);
            for c in l.chars() {
                if c == ' ' {
                    spaces += 1;
                    col += 1;
                    if col % w == 0 {
                        out.push(if spaces > 1 { '\t' } else { ' ' });
                        spaces = 0;
                    }
                    continue;
                }
                out.extend(std::iter::repeat_n(' ', spaces));
                spaces = 0;
                if c == '\t' {
                    col = (col / w + 1) * w;
                } else {
                    col += 1;
                }
                out.push(c);
            }
            out.extend(std::iter::repeat_n(' ', spaces));
            out
        })
        .collect()
}

pub fn proper_case(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut start = true;
    for c in t.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

#[cfg_attr(not(test), allow(dead_code))]
/// Splits a whole document into lines; a final empty line (text ending with a
/// line break) is kept apart so operations don't move or remove it.
/// The line endings for replaced lines: `old` are the lines with their own
/// endings ("" for the last line of the document), `new` the new contents.
/// * the same lines in another order (sort, move): every ending travels with
///   its line;
/// * fewer/more lines (remove, join, split): kept lines keep their ending, new
///   ones get `default`;
/// * as many lines with changed content (trim, case, comment): by position.
///
/// At the end of the document the last result line gets no ending (the line
/// that moves away from the end takes the ending of the one that moves there).
pub fn assign_line_ends(old: &[(String, String)], new: &[String], default: &str) -> Vec<(String, String)> {
    let mut sorted_old: Vec<&str> = old.iter().map(|(c, _)| c.as_str()).collect();
    let mut sorted_new: Vec<&str> = new.iter().map(String::as_str).collect();
    sorted_old.sort_unstable();
    sorted_new.sort_unstable();
    let permutation = sorted_old == sorted_new;
    let mut out: Vec<(String, String)> = Vec::with_capacity(new.len().max(1));
    // round 26: the old lines by their text (positions in order) – linear instead of
    // searching the whole list for every line (100 000 lines took over a minute)
    let mut positions: std::collections::HashMap<&str, std::collections::VecDeque<usize>> = std::collections::HashMap::with_capacity(old.len());
    for (j, (c, _)) in old.iter().enumerate() {
        positions.entry(c.as_str()).or_default().push_back(j);
    }
    if permutation {
        // equal lines keep their endings in their order
        for c in new {
            let j = positions.get_mut(c.as_str()).and_then(|q| q.pop_front()).unwrap_or(0);
            out.push((c.clone(), old[j].1.clone()));
        }
    } else if new.len() == old.len() {
        for (i, c) in new.iter().enumerate() {
            out.push((c.clone(), old[i].1.clone()));
        }
    } else {
        // in order: a new line that equals the next old one keeps that one's ending
        let mut k = 0usize;
        for c in new {
            let found = positions.get(c.as_str()).and_then(|q| {
                let i = q.partition_point(|j| *j < k);
                q.get(i).copied()
            });
            match found {
                Some(j) => {
                    out.push((c.clone(), old[j].1.clone()));
                    k = j + 1;
                }
                None => out.push((c.clone(), default.to_string())),
            }
        }
    }
    if out.is_empty() {
        out.push((String::new(), String::new()));
    }
    let end = old.last().map(|(_, t)| t.clone()).unwrap_or_default();
    let last = out.len() - 1;
    if end.is_empty() && !out[last].1.is_empty() {
        // give the line that holds the range's last ending its place at the end
        match (0..last).find(|k| out[*k].1 == end) {
            Some(k) => {
                let t = std::mem::take(&mut out[last].1);
                out[k].1 = t;
                out[last].1 = end;
            }
            None => {
                // (the last line's own ending moves to the line before it)
                let t = std::mem::replace(&mut out[last].1, end);
                if last > 0 && out[last - 1].1.is_empty() {
                    out[last - 1].1 = t;
                }
            }
        }
    }
    // only the last line may be without an ending
    for (_, t) in out.iter_mut().take(last) {
        if t.is_empty() {
            *t = default.to_string();
        }
    }
    out
}

#[cfg(test)]
pub fn split_document(text: &str) -> (Vec<String>, bool) {
    let trailing = text.ends_with('\n');
    let body = if trailing { &text[..text.len() - 1] } else { text };
    (body.split('\n').map(String::from).collect(), trailing)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn join_document(lines: &[String], trailing: bool) -> String {
    let mut s = lines.join("\n");
    if trailing {
        s.push('\n');
    }
    s
}

/// Word count as shown in the status bar.
pub fn word_count(text: &str) -> usize {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '\'' || c == '-'))
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn sorting_like_notepad_plus_plus() {
        assert_eq!(sort(&v(&["b", "B", "a", "A"]), SortMode::Lex), v(&["A", "B", "a", "b"]));
        assert_eq!(sort(&v(&["b", "B", "a", "A"]), SortMode::LexDesc), v(&["b", "a", "B", "A"]));
        assert_eq!(sort(&v(&["b", "B", "a"]), SortMode::NoCase), v(&["a", "B", "b"]));
        assert_eq!(sort(&v(&["10 x", "9 y", "z", "-1"]), SortMode::Number), v(&["-1", "9 y", "10 x", "z"]));
        assert_eq!(sort(&v(&["10 x", "9 y", "z", "-1"]), SortMode::NumberDesc), v(&["10 x", "9 y", "-1", "z"]));
        assert_eq!(sort(&v(&["ccc", "a", "bb"]), SortMode::Length), v(&["a", "bb", "ccc"]));
        assert_eq!(sort(&v(&["1", "2", "3"]), SortMode::Reverse), v(&["3", "2", "1"]));
        let r = sort(&v(&["1", "2", "3", "4", "5"]), SortMode::Random(42));
        let mut back = r.clone();
        back.sort();
        assert_eq!(back, v(&["1", "2", "3", "4", "5"]));
    }

    #[test]
    fn duplicates_and_empty_lines() {
        assert_eq!(remove_duplicates(&v(&["a", "b", "a", "c", "b"])), v(&["a", "b", "c"]));
        assert_eq!(remove_consecutive_duplicates(&v(&["a", "a", "b", "a", "a"])), v(&["a", "b", "a"]));
        assert_eq!(remove_empty(&v(&["a", "", " \t", "b"]), false), v(&["a", " \t", "b"]));
        assert_eq!(remove_empty(&v(&["a", "", " \t", "\u{3000}", "b"]), true), v(&["a", "b"]));
    }

    #[test]
    fn trimming_and_joining() {
        assert_eq!(trim_trailing(&v(&["a  \t", "b"])), v(&["a", "b"]));
        assert_eq!(trim_leading(&v(&[" \t a", "b"])), v(&["a", "b"]));
        assert_eq!(join(&v(&["a ", "  b", "", "c"])), "a b c");
    }

    #[test]
    fn comments_never_split_multibyte_whitespace() {
        // U+3000 (ideographic space) and U+00A0 are multi-byte and must not be cut
        let lines = v(&["\u{3000}x = 1", "  y = 2", "\u{a0}z", ""]);
        let c = comment_lines(&lines, "//", CommentMode::Toggle);
        assert_eq!(c, v(&["// \u{3000}x = 1", "//   y = 2", "// \u{a0}z", ""]));
        let back = comment_lines(&c, "//", CommentMode::Toggle);
        assert_eq!(back, lines);
        // indented block keeps the common indentation
        let ind = v(&["    a", "\tb"]);
        assert_eq!(comment_lines(&ind, "#", CommentMode::Add), v(&[" #    a", "\t# b"]));
        assert_eq!(comment_lines(&v(&["  # a", "b"]), "#", CommentMode::Remove), v(&["  a", "b"]));
        assert_eq!(block_comment("x + y", "/*", "*/"), "/* x + y */");
        assert_eq!(block_comment("/* x + y */", "/*", "*/"), "x + y");
    }

    #[test]
    fn tabs_and_spaces() {
        assert_eq!(tabs_to_spaces(&v(&["\ta\tb"]), 4), v(&["    a   b"]));
        assert_eq!(spaces_to_tabs(&v(&["      x", "\u{3000} y"]), 4), v(&["\t  x", "\u{3000} y"]));
    }

    #[test]
    fn whole_document_keeps_final_empty_line() {
        let (lines, trailing) = split_document("c\nb\na\n");
        assert_eq!(lines, v(&["c", "b", "a"]));
        assert!(trailing);
        assert_eq!(join_document(&sort(&lines, SortMode::Lex), trailing), "a\nb\nc\n");
        let (lines, trailing) = split_document("x");
        assert_eq!((lines, trailing), (v(&["x"]), false));
        let (lines, trailing) = split_document("");
        assert_eq!((lines, trailing), (v(&[""]), false));
    }

    #[test]
    fn proper_case_and_words() {
        assert_eq!(proper_case("hello WORLD, ünd sO"), "Hello World, Ünd So");
        assert_eq!(word_count("Hallo Welt – it's a test-case 42\n"), 6);
        assert_eq!(word_count("  "), 0);
    }
}
