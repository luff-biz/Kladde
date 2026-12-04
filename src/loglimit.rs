// SPDX-License-Identifier: GPL-3.0-or-later
//! A limit for repeated GLib/GTK log messages: the same message (addresses
//! like 0x55d0… and other numbers don't count as a difference) is written at
//! most `LIMIT` times per minute; further ones are dropped and summed up once
//! when the minute is over. A message storm (a library looping on a warning)
//! can then no longer fill the disk with log output – and the first time a
//! message is dropped Kladde++ says once, clearly, that it should be restarted,
//! so an endless loop doesn't eat the CPU unnoticed.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

use gtk::glib;
use std::sync::Mutex;

/// The same message at most this often per minute.
pub const LIMIT: u32 = 20;
const WINDOW_SECS: u64 = 60;
/// At most this many different messages are counted per minute; further
/// different ones share one counter (the map can't grow without end).
pub const MAX_KEYS: usize = 256;
/// The key the messages beyond `MAX_KEYS` share.
const OTHERS: &str = "(weitere verschiedene Meldungen)";

/// Said once, the first time a message is dropped.
pub const ALARM: &str = "Kladde++ meldet wiederholt denselben Fehler – bitte Kladde++ neu starten";

/// What happens with one message.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Show,
    Drop,
}

#[derive(Default)]
pub struct Limiter {
    window: u64,
    counts: HashMap<String, u32>,
}

impl Limiter {
    /// Decides for a message at `now` (seconds); also returns the summary of
    /// what was dropped in the minute that just ended, if any.
    pub fn check(&mut self, message: &str, now: u64) -> (Decision, Option<String>) {
        let window = now / WINDOW_SECS;
        let mut summary = None;
        if window != self.window {
            let dropped: Vec<String> = self
                .counts
                .iter()
                .filter(|(_, n)| **n > LIMIT)
                .map(|(k, n)| format!("{}× {k}", n - LIMIT))
                .collect();
            if !dropped.is_empty() {
                let mut d = dropped;
                d.sort();
                summary = Some(crate::tr!("kladde: gleiche Meldungen unterdrückt: {}", d.join("; ")));
            }
            self.counts.clear();
            self.window = window;
        }
        let mut key = normalize(message);
        if !self.counts.contains_key(&key) && self.counts.len() >= MAX_KEYS {
            key = OTHERS.to_string();
        }
        let n = self.counts.entry(key).or_insert(0);
        *n = n.saturating_add(1);
        (if *n <= LIMIT { Decision::Show } else { Decision::Drop }, summary)
    }

    /// Number of different messages counted right now.
    #[cfg(test)]
    pub fn keys(&self) -> usize {
        self.counts.len()
    }
}

/// Addresses and other numbers (counters, line numbers, timestamps) don't
/// make a message different: "0x55d0…" becomes "0x…", every run of digits "#".
pub fn normalize(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    let mut chars = message.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '0' && chars.peek() == Some(&'x') {
            chars.next();
            while chars.peek().is_some_and(|h| h.is_ascii_hexdigit()) {
                chars.next();
            }
            out.push_str("0x…");
        } else if c.is_ascii_digit() {
            while chars.peek().is_some_and(|d| d.is_ascii_digit()) {
                chars.next();
            }
            out.push('#');
        } else {
            out.push(c);
        }
    }
    out
}

static LIMITER: Mutex<Option<Limiter>> = Mutex::new(None);
static ALARMED: AtomicBool = AtomicBool::new(false);

/// True once a message has been dropped (Kladde++ asked to be restarted).
pub fn alarmed() -> bool {
    ALARMED.load(Ordering::Relaxed)
}

thread_local! {
    /// what the window shows for the alarm (set by the editor, main thread)
    static ON_ALARM: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// The window's part of the alarm (a notice); runs on the main thread.
pub fn on_alarm(f: impl Fn() + 'static) {
    ON_ALARM.with(|a| *a.borrow_mut() = Some(Box::new(f)));
}

/// Writes a line to stderr; a failing stderr is ignored (never a panic in
/// GLib's log callback).
fn say(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

/// The first dropped message: say once that Kladde++ should be restarted.
fn raise_alarm() {
    if ALARMED.swap(true, Ordering::Relaxed) {
        return;
    }
    say(&format!("kladde: *** {ALARM} ***"));
    glib::MainContext::default().invoke(|| {
        ON_ALARM.with(|a| {
            if let Some(f) = a.borrow().as_ref() {
                f();
            }
        });
    });
}

/// Whether GLib's default writer drops the message anyway: debug and info
/// messages are only shown when G_MESSAGES_DEBUG names their domain or "all".
fn would_drop(level: glib::LogLevel, domain: &str) -> bool {
    static DEBUG: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    if !matches!(level, glib::LogLevel::Debug | glib::LogLevel::Info) {
        return false;
    }
    debug_hidden(DEBUG.get_or_init(|| std::env::var("G_MESSAGES_DEBUG").ok()).as_deref(), domain)
}

/// `would_drop` for a debug/info message, given G_MESSAGES_DEBUG.
pub fn debug_hidden(setting: Option<&str>, domain: &str) -> bool {
    match setting {
        None => true,
        Some(v) => !v.split([' ', ',']).any(|d| d == "all" || (!domain.is_empty() && d == domain)),
    }
}

/// Installs the limit as GLib's log writer (once, early in main).
pub fn install() {
    glib::log_set_writer_func(|level, fields| {
        let mut domain = "";
        let mut message = "";
        for f in fields {
            match f.key() {
                "GLIB_DOMAIN" => domain = f.value_str().unwrap_or(""),
                "MESSAGE" => message = f.value_str().unwrap_or(""),
                _ => {}
            }
        }
        // a message nobody sees (debug without G_MESSAGES_DEBUG) isn't counted
        if would_drop(level, domain) {
            return glib::log_writer_default(level, fields);
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let (decision, summary) = {
            let mut guard = LIMITER.lock().unwrap_or_else(|e| e.into_inner());
            guard.get_or_insert_with(Limiter::default).check(&format!("{domain}: {message}"), now)
        };
        if let Some(s) = summary {
            say(&s);
        }
        match decision {
            Decision::Show => glib::log_writer_default(level, fields),
            Decision::Drop => {
                raise_alarm();
                glib::LogWriterOutput::Handled
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_message_is_limited_per_minute() {
        let mut l = Limiter::default();
        let msg = |a: u32| format!("GtkSourceGutterRendererText 0x{a:x} has a parent during dispose");
        let shown = (0..1000).filter(|i| l.check(&msg(0x5000 + i), 120).0 == Decision::Show).count();
        assert_eq!(shown, LIMIT as usize, "addresses don't make it a new message");
        // another message is counted on its own
        assert_eq!(l.check("something else", 121).0, Decision::Show);
        // the next minute: one summary, counting starts again
        let (d, summary) = l.check(&msg(1), 185);
        assert_eq!(d, Decision::Show);
        let s = summary.expect("summary");
        assert!(s.contains("980×") && s.contains("0x…"), "{s}");
        assert!(l.check(&msg(2), 186).1.is_none());
    }

    #[test]
    fn addresses_are_normalized() {
        assert_eq!(normalize("a 0x55d03e23d510 b 0xff"), "a 0x… b 0x…");
        assert_eq!(normalize("0 x 10"), "# x #");
    }

    #[test]
    fn numbers_are_normalized() {
        // a counter or line number in the message doesn't make it a new one
        assert_eq!(normalize("line 12 of 345: error 7"), "line # of #: error #");
        let mut l = Limiter::default();
        let shown = (0..100).filter(|i| l.check(&format!("retry {i} failed"), 60).0 == Decision::Show).count();
        assert_eq!(shown, LIMIT as usize);
        assert_eq!(l.keys(), 1);
    }

    #[test]
    fn invisible_debug_messages_are_not_counted() {
        assert!(debug_hidden(None, "Gtk"));
        assert!(debug_hidden(Some("Gdk"), "Gtk"));
        assert!(!debug_hidden(Some("Gdk Gtk"), "Gtk"));
        assert!(!debug_hidden(Some("all"), "Gtk"));
        // warnings always count
        assert!(!would_drop(glib::LogLevel::Warning, "Gtk"));
        assert!(!would_drop(glib::LogLevel::Critical, ""));
    }

    #[test]
    fn the_map_stays_bounded() {
        // many really different messages: never more than MAX_KEYS (+1 shared) counters
        let mut l = Limiter::default();
        let words = |i: usize| -> String { (0..4).map(|k| char::from(b'a' + ((i >> (k * 4)) & 15) as u8)).collect() };
        for i in 0..5000 {
            l.check(&format!("message {}", words(i)), 60);
        }
        assert!(l.keys() <= MAX_KEYS + 1, "{}", l.keys());
    }
}
