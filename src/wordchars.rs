// SPDX-License-Identifier: GPL-3.0-or-later
//! Wortzeichen (Paket F, like Notepad++ "Delimiter → add your characters as
//! part of word"): extra characters that count as part of a word – for the
//! double click, Ctrl+←/→ (with Shift: selecting), smart highlighting and
//! "nur ganze Wörter" in the search. Without extra characters GTK's own word
//! rules stay (nothing changes).

use std::sync::RwLock;

use gtk::prelude::*;
use gtk::{gdk, glib};

static EXTRA: RwLock<String> = RwLock::new(String::new());

/// Sets the extra word characters (from the settings; blanks are ignored).
pub fn set(chars: &str) {
    let clean: String = chars.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect();
    if let Ok(mut e) = EXTRA.write() {
        *e = clean;
    }
}

pub fn extra() -> String {
    EXTRA.read().map(|e| e.clone()).unwrap_or_default()
}

pub fn is_word_with(c: char, extra: &str) -> bool {
    c.is_alphanumeric() || c == '_' || extra.contains(c)
}

pub fn is_word(c: char) -> bool {
    is_word_with(c, &extra())
}

/// The word around char index `at` of `chars` (start, end) – None outside words.
pub fn word_at(chars: &[char], at: usize, extra: &str) -> Option<(usize, usize)> {
    let w = |i: usize| chars.get(i).is_some_and(|c| is_word_with(*c, extra));
    if !w(at) {
        return None;
    }
    let mut s = at;
    while s > 0 && w(s - 1) {
        s -= 1;
    }
    let mut e = at;
    while w(e) {
        e += 1;
    }
    Some((s, e))
}

/// Ctrl+→ / Ctrl+← like Notepad++: over a word (or a run of other signs),
/// then over the blanks after it; backwards the same mirrored.
pub fn next_stop(chars: &[char], at: usize, forward: bool, extra: &str) -> usize {
    let kind = |c: char| if c.is_whitespace() { 0 } else if is_word_with(c, extra) { 1 } else { 2 };
    let n = chars.len();
    let mut i = at.min(n);
    if forward {
        if i >= n {
            return n;
        }
        if chars[i] == '\n' {
            return i + 1;
        }
        let k = kind(chars[i]);
        if k != 0 {
            while i < n && kind(chars[i]) == k && chars[i] != '\n' {
                i += 1;
            }
        }
        while i < n && kind(chars[i]) == 0 && chars[i] != '\n' {
            i += 1;
        }
        i
    } else {
        if i == 0 {
            return 0;
        }
        if chars[i - 1] == '\n' {
            return i - 1;
        }
        while i > 0 && kind(chars[i - 1]) == 0 && chars[i - 1] != '\n' {
            i -= 1;
        }
        if i > 0 && chars[i - 1] != '\n' {
            let k = kind(chars[i - 1]);
            while i > 0 && kind(chars[i - 1]) == k && chars[i - 1] != '\n' {
                i -= 1;
            }
        }
        i
    }
}

/// The word boundaries for "nur ganze Wörter" as a PCRE2 pattern around `p`.
pub fn whole_word_pattern(p: &str) -> String {
    let x = extra();
    if x.is_empty() {
        return format!(r"\b(?:{p})\b");
    }
    let class: String = x.chars().map(|c| glib::Regex::escape_string(&c.to_string()).replace(']', "\\]").replace('-', "\\-")).collect();
    format!(r"(?<![\w{class}])(?:{p})(?![\w{class}])")
}

/// Double click and Ctrl+←/→ with the extra characters (only while some are set).
pub fn attach_view(view: &sourceview5::View) {
    let click = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
    let wv = view.downgrade();
    click.connect_pressed(move |g, n, x, y| {
        let Some(v) = wv.upgrade() else { return };
        let x_extra = extra();
        if n != 2 || x_extra.is_empty() || g.current_event_state().intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK) {
            return;
        }
        let (bx, by) = v.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(it) = v.iter_at_location(bx, by) else { return };
        let buf = v.buffer();
        let (Some(ls), line_end) = (buf.iter_at_line(it.line()), {
            let mut e = it;
            if !e.ends_line() {
                e.forward_to_line_end();
            }
            e
        }) else {
            return;
        };
        let chars: Vec<char> = buf.text(&ls, &line_end, true).chars().collect();
        if let Some((s, e)) = word_at(&chars, it.line_offset() as usize, &x_extra) {
            g.set_state(gtk::EventSequenceState::Claimed);
            let base = ls.offset();
            buf.select_range(&buf.iter_at_offset(base + s as i32), &buf.iter_at_offset(base + e as i32));
        }
    });
    view.add_controller(click);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let wv = view.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(v) = wv.upgrade() else { return glib::Propagation::Proceed };
        let x_extra = extra();
        let forward = match key {
            gdk::Key::Right | gdk::Key::KP_Right => true,
            gdk::Key::Left | gdk::Key::KP_Left => false,
            _ => return glib::Propagation::Proceed,
        };
        if x_extra.is_empty() || !state.contains(gdk::ModifierType::CONTROL_MASK) || state.contains(gdk::ModifierType::ALT_MASK) || crate::multicursor::is_multi(&v) || crate::multicursor::has_rect(&v) {
            return glib::Propagation::Proceed;
        }
        let buf = v.buffer();
        let ins = buf.iter_at_mark(&buf.get_insert());
        // the line around the cursor is enough (a stop never crosses more than one line end)
        let from = buf.iter_at_line((ins.line() - 1).max(0)).unwrap_or_else(|| buf.start_iter());
        let to = buf.iter_at_line(ins.line() + 2).unwrap_or_else(|| buf.end_iter());
        let chars: Vec<char> = buf.text(&from, &to, true).chars().collect();
        let at = (ins.offset() - from.offset()) as usize;
        let stop = next_stop(&chars, at, forward, &x_extra);
        let target = buf.iter_at_offset(from.offset() + stop as i32);
        if state.contains(gdk::ModifierType::SHIFT_MASK) {
            buf.move_mark(&buf.get_insert(), &target);
        } else {
            buf.place_cursor(&target);
        }
        v.scroll_mark_onscreen(&buf.get_insert());
        glib::Propagation::Stop
    });
    view.add_controller(keys);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_with_extra_characters() {
        let c: Vec<char> = "a-b c$d".chars().collect();
        assert_eq!(word_at(&c, 1, ""), None);
        assert_eq!(word_at(&c, 0, ""), Some((0, 1)));
        assert_eq!(word_at(&c, 1, "-"), Some((0, 3)));
        assert_eq!(word_at(&c, 5, "$"), Some((4, 7)));
        // Ctrl+→: word, then blanks
        let t: Vec<char> = "foo-bar  baz\nx".chars().collect();
        assert_eq!(next_stop(&t, 0, true, ""), 3);
        assert_eq!(next_stop(&t, 0, true, "-"), 9);
        assert_eq!(next_stop(&t, 9, true, "-"), 12);
        assert_eq!(next_stop(&t, 12, true, "-"), 13);
        assert_eq!(next_stop(&t, 12, false, "-"), 9);
        assert_eq!(next_stop(&t, 9, false, "-"), 0);
    }

    #[test]
    fn whole_word_pattern_uses_the_characters() {
        set("-");
        let p = whole_word_pattern("b");
        let re = glib::Regex::new(&p, glib::RegexCompileFlags::empty(), glib::RegexMatchFlags::empty()).unwrap().unwrap();
        assert!(!re.match_(glib::GStr::from_str_until_nul("a-b\0").unwrap(), glib::RegexMatchFlags::empty()).map(|m| m.matches()).unwrap_or(false));
        assert!(re.match_(glib::GStr::from_str_until_nul("a b\0").unwrap(), glib::RegexMatchFlags::empty()).map(|m| m.matches()).unwrap_or(false));
        set("");
        assert_eq!(whole_word_pattern("x"), r"\b(?:x)\b");
    }
}
