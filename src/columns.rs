// SPDX-License-Identifier: GPL-3.0-or-later
//! Visual columns: where a cursor position appears on screen in its
//! (logical) line, counting a tab up to the next tab stop and wide (East
//! Asian, emoji) characters as two cells. Columns are counted in grapheme
//! clusters (what the cursor moves over): a base letter with its accents,
//! an emoji ZWJ sequence, a flag or an emoji with skin tone is one unit; no
//! position lies inside one. Soft wrapping and folding don't change the
//! column: it is always counted from the start of the buffer line. Used by
//! the status bar; later by column selection.

/// Display width of a character in cells (0 for combining marks).
pub fn char_width(c: char) -> u32 {
    let u = c as u32;
    if is_extend(c) || u == 0x200D {
        return 0;
    }
    let wide = matches!(u,
        0x1100..=0x115F          // Hangul Jamo
        | 0x2E80..=0x303E        // CJK radicals, punctuation
        | 0x3041..=0x33FF        // Hiragana, Katakana, CJK symbols
        | 0x3400..=0x4DBF        // CJK extension A
        | 0x4E00..=0x9FFF        // CJK unified ideographs
        | 0xA000..=0xA4CF        // Yi
        | 0xAC00..=0xD7A3        // Hangul syllables
        | 0xF900..=0xFAFF        // CJK compatibility ideographs
        | 0xFE30..=0xFE4F        // CJK compatibility forms
        | 0xFF00..=0xFF60        // fullwidth forms
        | 0xFFE0..=0xFFE6
        | 0x1F1E6..=0x1F1FF      // regional indicators (flags)
        | 0x1F300..=0x1F64F      // pictographs, emoticons
        | 0x1F680..=0x1F6FF      // transport
        | 0x1F900..=0x1F9FF
        | 0x1FA70..=0x1FAFF
        | 0x20000..=0x3FFFD);    // CJK extensions B…
    if wide {
        2
    } else {
        1
    }
}

/// Characters that attach to the one before (accents, variation selectors,
/// skin tones, zero-width characters).
fn is_extend(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A | 0x064B..=0x065F
        | 0x0900..=0x0903 | 0x093A..=0x094F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200B | 0x200C
        | 0x20D0..=0x20FF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
}

fn is_regional(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

/// Grapheme clusters of a line: (first char index, number of chars, cells).
/// Tabs are clusters of their own (their width depends on the position).
pub fn clusters(line: &str) -> Vec<(usize, usize, u32)> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        let first = chars[i];
        i += 1;
        if first == '\r' && chars.get(i) == Some(&'\n') {
            i += 1;
        } else if is_regional(first) && chars.get(i).is_some_and(|c| is_regional(*c)) {
            i += 1; // a flag is a pair of regional indicators
        }
        if first != '\t' && first != '\n' {
            loop {
                match chars.get(i) {
                    Some(c) if is_extend(*c) => i += 1,
                    // zero width joiner: the next character joins the cluster
                    Some('\u{200D}') => {
                        i += 1;
                        if chars.get(i).is_some() {
                            i += 1;
                        }
                    }
                    _ => break,
                }
            }
        }
        out.push((start, i - start, char_width(first)));
    }
    out
}

/// Visual column (0-based) after the text `before` (the line up to a position).
pub fn visual_column(before: &str, tab: u32) -> u32 {
    let tab = tab.max(1);
    let chars: Vec<char> = before.chars().collect();
    let mut col = 0u32;
    for (start, _, w) in clusters(before) {
        if chars[start] == '\t' {
            col += tab - (col % tab);
        } else {
            col += w;
        }
    }
    col
}

/// The char index in `line` at visual column `col` – always the start of a
/// cluster (or the cluster covering the column: a tab or a wide character),
/// and whether the column lies inside that cluster. Past the end: the
/// length of the line (without its line break).
pub fn char_at_column(line: &str, col: u32, tab: u32) -> (usize, bool) {
    let tab = tab.max(1);
    let chars: Vec<char> = line.chars().collect();
    let mut x = 0u32;
    for (start, _, cw) in clusters(line) {
        let c = chars[start];
        if c == '\n' || c == '\r' {
            return (start, false);
        }
        let w = if c == '\t' { tab - (x % tab) } else { cw };
        if x == col {
            return (start, false);
        }
        if col < x + w {
            return (start, true);
        }
        x += w;
    }
    (chars.iter().take_while(|c| **c != '\n' && **c != '\r').count(), false)
}

#[cfg(test)]
/// Column of a buffer position for the status bar: very long lines (over
/// `limit` characters before the position) only count characters, so that
/// moving the cursor stays fast.
pub fn status_column(before: &str, tab: u32, chars_before: i32, limit: i32) -> u32 {
    if chars_before > limit {
        chars_before as u32
    } else {
        visual_column(before, tab)
    }
}

/// Lines longer than this before the cursor count characters only.
const STATUS_LIMIT: i32 = 20_000;

/// Visual column of a buffer position (counted in its buffer line). The
/// length is checked before anything is copied out of the buffer.
pub fn column_of(buf: &gtk::TextBuffer, it: &gtk::TextIter, tab: u32) -> u32 {
    use gtk::prelude::*;
    if it.line_offset() > STATUS_LIMIT {
        return it.line_offset() as u32;
    }
    let mut s = *it;
    s.set_line_offset(0);
    visual_column(&buf.slice(&s, it, true), tab)
}

/// The position at visual column `col` of buffer line `line` (end of the
/// line when it is shorter; a tab or wide character covering the column
/// gives its start). Never between a letter and its accent: the result is
/// moved back to a cursor position as GTK sees it.
#[allow(dead_code)] // used by the coming column selection
pub fn iter_at_column(buf: &gtk::TextBuffer, line: i32, col: u32, tab: u32) -> gtk::TextIter {
    use gtk::prelude::*;
    let Some(s) = buf.iter_at_line(line) else { return buf.end_iter() };
    let mut e = s;
    if !e.ends_line() {
        e.forward_to_line_end();
    }
    let (i, _) = char_at_column(&buf.slice(&s, &e, true), col, tab);
    let mut it = s;
    it.forward_chars(i as i32);
    if !it.is_cursor_position() {
        it.backward_cursor_position();
    }
    it
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_go_to_the_next_stop() {
        assert_eq!(visual_column("", 4), 0);
        assert_eq!(visual_column("\t", 4), 4);
        assert_eq!(visual_column("ab\t", 4), 4);
        assert_eq!(visual_column("abcd\t", 4), 8);
        assert_eq!(visual_column("a\tb\t", 8), 16);
        assert_eq!(visual_column("\t", 0), 1, "tab width 0 counts as 1");
    }

    #[test]
    fn wide_and_combining_characters() {
        assert_eq!(visual_column("日本", 4), 4);
        assert_eq!(visual_column("a日\t", 4), 4);
        assert_eq!(visual_column("e\u{301}", 4), 1, "e + combining accent is one cell");
        assert_eq!(visual_column("äöü", 4), 3);
        assert_eq!(visual_column("😀x", 4), 3);
    }

    #[test]
    fn graphemes_are_one_unit() {
        // family emoji: man ZWJ woman ZWJ girl – one cluster of width 2
        let family = "👨\u{200D}👩\u{200D}👧";
        assert_eq!(clusters(family), vec![(0, 5, 2)]);
        assert_eq!(visual_column(&format!("{family}x"), 4), 3);
        // flag (two regional indicators), thumbs up with skin tone
        assert_eq!(clusters("🇩🇪👍🏽"), vec![(0, 2, 2), (2, 2, 2)]);
        // base letter + two accents
        assert_eq!(clusters("e\u{301}\u{323}x"), vec![(0, 3, 1), (3, 1, 1)]);
        // no position between a letter and its accent
        let line = "ae\u{301}b";
        assert_eq!(char_at_column(line, 1, 4), (1, false));
        assert_eq!(char_at_column(line, 2, 4), (3, false), "after é comes b at char 3");
        // inside a ZWJ sequence: its start
        assert_eq!(char_at_column(&format!("{family}x"), 1, 4), (0, true));
        assert_eq!(char_at_column(&format!("{family}x"), 2, 4), (5, false));
    }

    #[test]
    fn column_back_to_character() {
        let line = "a\tb日c";
        // a=0, tab covers 1..4, b=4, 日 covers 5..7, c=7
        assert_eq!(char_at_column(line, 0, 4), (0, false));
        assert_eq!(char_at_column(line, 2, 4), (1, true));
        assert_eq!(char_at_column(line, 4, 4), (2, false));
        assert_eq!(char_at_column(line, 6, 4), (3, true));
        assert_eq!(char_at_column(line, 7, 4), (4, false));
        assert_eq!(char_at_column(line, 50, 4), (5, false));
        // round trip for every character start
        for (i, _) in line.chars().enumerate() {
            let before: String = line.chars().take(i).collect();
            assert_eq!(char_at_column(line, visual_column(&before, 4), 4), (i, false));
        }
        // the line break ends the line
        assert_eq!(char_at_column("ab\ncd", 9, 4), (2, false));
        assert_eq!(char_at_column("ab\r\n", 9, 4), (2, false));
    }

    #[test]
    fn wrapping_and_folding_do_not_matter() {
        // the column is counted in the buffer line: a soft-wrapped line of 300
        // characters still has column 250 at character 250
        let long = "x".repeat(300);
        assert_eq!(visual_column(&long[..250], 4), 250);
        // very long lines only count characters in the status bar
        assert_eq!(status_column("\t\t", 4, 25_000, 20_000), 25_000);
        assert_eq!(status_column("\t\t", 4, 2, 20_000), 8);
    }
}
