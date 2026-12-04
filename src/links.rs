// SPDX-License-Identifier: GPL-3.0-or-later
//! Links in the text and "Bei Auswahl" (Paket F, like Notepad++'s clickable
//! links and Edit → On Selection): web addresses are underlined (switchable);
//! Ctrl+click or a double click opens them through the desktop's OpenURI
//! portal – only http, https, mailto and ftp; a file:// link opens the file in
//! Kladde++ (with the usual opening limits); every other scheme is refused.
//! "Datei öffnen" opens the path under the cursor / in the selection
//! (relative to the document's folder), "Enthaltenden Ordner öffnen" shows its
//! folder in the file manager, "Im Internet suchen" opens the search engine
//! with the text (URL-encoded). Nothing is ever run.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::document::Document;
use crate::editor::Editor;

const TAG: &str = "kladde-link";
/// Bigger documents: only the visible part (and some lines around it) is looked at.
const WHOLE_DOC_BYTES: usize = 2 * 1024 * 1024;

/// The search engines offered (name, address with %s for the text).
pub const ENGINES: &[(&str, &str)] = &[
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Google", "https://www.google.com/search?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Wikipedia", "https://de.wikipedia.org/w/index.php?search=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
];
pub const DEFAULT_ENGINE: &str = "https://duckduckgo.com/?q=%s";

/// Web addresses in `text`: byte ranges. Recognised: http://, https://,
/// ftp://, file:// and mailto:; trailing punctuation (".", ",", ")" without
/// its "(" …) is not part of the link.
pub fn find_urls(text: &str) -> Vec<(usize, usize)> {
    thread_local! {
        // (round 26: invisible and direction characters end a link)
        static RE: regex::Regex = regex::Regex::new(r#"(?i)\b(?:https?://|ftp://|file://|mailto:)[^\s<>"'`\x00-\x1f\x7f\x{200B}-\x{200F}\x{202A}-\x{202E}\x{2060}\x{2066}-\x{2069}\x{FEFF}]+"#).expect("link pattern");
    }
    RE.with(|re| {
        re.find_iter(text)
            .filter_map(|m| {
                let s = m.as_str();
                let mut end = s.len();
                loop {
                    let Some(c) = s[..end].chars().last() else { break };
                    let open = |o: char| s[..end].matches(o).count();
                    let drop = match c {
                        '.' | ',' | ';' | ':' | '!' | '?' => true,
                        ')' => open('(') < open(')'),
                        ']' => open('[') < open(']'),
                        '}' => open('{') < open('}'),
                        _ => false,
                    };
                    if !drop {
                        break;
                    }
                    end -= c.len_utf8();
                }
                // a scheme alone ("http://") is no link
                let body = s[..end].split_once(':').map(|(_, b)| b.trim_start_matches('/')).unwrap_or("");
                (!body.is_empty()).then_some((m.start(), m.start() + end))
            })
            .collect()
    })
}

/// What a link may do.
#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    /// opened by the desktop (browser, mail program)
    Web(String),
    /// opened in Kladde++
    File(PathBuf),
    /// never opened (the reason)
    Refused(String),
}

/// Round 26: the longest link (and search address) Kladde++ opens.
pub const MAX_LINK: usize = 8 * 1024;

/// Invisible characters and those that change the writing direction.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}') || c.is_control()
}

/// Round 26: a mailto address keeps only the address, subject and body –
/// "attach", "attachment" and other parameters are left out (a link could
/// ask the mail program to attach a file).
fn clean_mailto(u: &str) -> String {
    let Some((addr, query)) = u.split_once('?') else { return u.to_string() };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|p| {
            let k = p.split_once('=').map(|(k, _)| k).unwrap_or(p).to_ascii_lowercase();
            k == "subject" || k == "body"
        })
        .collect();
    if kept.is_empty() {
        addr.to_string()
    } else {
        format!("{addr}?{}", kept.join("&"))
    }
}

pub fn classify(url: &str) -> Link {
    let u = url.trim();
    if u.len() > MAX_LINK {
        return Link::Refused(crate::tr!("zu lang (mehr als {} KB)", MAX_LINK / 1024));
    }
    if u.chars().any(invisible) {
        return Link::Refused(crate::i18n::t("enthält unsichtbare Zeichen oder Steuerzeichen für die Schreibrichtung").into());
    }
    let scheme = u.split_once(':').map(|(s, _)| s.to_ascii_lowercase()).unwrap_or_default();
    match scheme.as_str() {
        "http" | "https" | "ftp" => Link::Web(u.to_string()),
        "mailto" => Link::Web(clean_mailto(u)),
        "file" => {
            // only this computer: file:///… or file://localhost/…
            let rest = &u[5..];
            let host = rest.strip_prefix("//").map(|r| r.split('/').next().unwrap_or("")).unwrap_or("");
            if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                return Link::Refused(crate::tr!("„{host}“ ist ein anderer Rechner – nur lokale Dateien"));
            }
            match gio::File::for_uri(u).path() {
                Some(p) => Link::File(p),
                None => Link::Refused(crate::i18n::t("keine lokale Datei").into()),
            }
        }
        "" => Link::Refused(crate::i18n::t("keine Adresse").into()),
        s => Link::Refused(crate::tr!("„{s}:“-Adressen öffnet Kladde++ nicht")),
    }
}

/// Round 26: the address as it is really opened – a host with non-ASCII
/// letters (IDN, maybe look-alike letters) in its punycode form ("xn--…").
pub fn display_url(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_string() };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, authority),
    };
    let (host, port) = match hostport.rsplit_once(':').filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit())) {
        Some((h, p)) => (h, Some(p)),
        None => (hostport, None),
    };
    if host.is_ascii() {
        return url.to_string();
    }
    let ascii = gtk::glib::hostname_to_ascii(host).map(|h| h.to_string()).unwrap_or_else(|| host.to_string());
    let mut out = format!("{scheme}://");
    if let Some(u) = userinfo {
        out.push_str(u);
        out.push('@');
    }
    out.push_str(&ascii);
    if let Some(p) = port {
        out.push(':');
        out.push_str(p);
    }
    out.push_str(tail);
    out
}

/// The address of the search engine `template` ("…%s…", https only) for `text`.
pub fn search_url(template: &str, text: &str) -> Option<String> {
    let t = template.trim();
    if !t.starts_with("https://") || !t.contains("%s") {
        return None;
    }
    let q = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        return None;
    }
    let mut enc = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => enc.push(b as char),
            b' ' => enc.push('+'),
            _ => enc.push_str(&format!("%{b:02X}")),
        }
    }
    let u = t.replacen("%s", &enc, 1);
    // round 26: never longer than a link may be
    (u.len() <= MAX_LINK).then_some(u)
}

/// The path-like token around byte `at` of `line` (no blanks, quotes, <>|).
pub fn token_at(line: &str, at: usize) -> Option<String> {
    let stop = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '|' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';');
    let at = at.min(line.len());
    let start = line[..at].char_indices().rev().find(|(_, c)| stop(*c)).map(|(i, c)| i + c.len_utf8()).unwrap_or(0);
    let end = line[at..].char_indices().find(|(_, c)| stop(*c)).map(|(i, _)| at + i).unwrap_or(line.len());
    let t = line[start..end].trim_end_matches(['.', ':']);
    (!t.is_empty()).then(|| t.to_string())
}

/// The file a selected/clicked text names: "~/…", "file://…", absolute, or
/// relative to `base` (the document's folder). A position ("datei.rs:12") is
/// left out when only the name without it exists.
pub fn resolve_path(text: &str, base: Option<&Path>, home: &Path) -> Option<PathBuf> {
    let t = text.trim();
    if t.is_empty() || t.contains('\0') {
        return None;
    }
    let p = if let Link::File(p) = classify(t) {
        p
    } else if let Some(rest) = t.strip_prefix("~/") {
        home.join(rest)
    } else if t.starts_with('/') {
        PathBuf::from(t)
    } else {
        base?.join(t)
    };
    if !p.exists() {
        // "name:12" / "name:12:3"
        if let Some((name, _)) = t.split_once(':').filter(|(_, n)| n.split(':').all(|x| x.parse::<u32>().is_ok())) {
            return resolve_path(name, base, home);
        }
    }
    Some(p)
}

// ---------------------------------------------------------------------------
// window side
// ---------------------------------------------------------------------------

thread_local! {
    /// (checks) what would have been opened while KLADDE_TEST_NO_LAUNCH is set
    static LAUNCHED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// (checks) the addresses handed to the desktop so far.
pub fn launched() -> Vec<String> {
    LAUNCHED.with(|l| l.borrow().clone())
}

fn no_launch() -> bool {
    std::env::var("KLADDE_TEST_NO_LAUNCH").is_ok()
}

/// Opens `url` as `classify` allows.
pub fn open_link(ed: &Rc<Editor>, url: &str) {
    match classify(url) {
        Link::Web(u) => {
            LAUNCHED.with(|l| l.borrow_mut().push(u.clone()));
            if no_launch() {
                return;
            }
            let w = Rc::downgrade(ed);
            gtk::UriLauncher::new(&u).launch(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
                if let (Err(e), Some(ed)) = (r, w.upgrade()) {
                    ed.toast(&crate::tr!("Adresse nicht geöffnet: {}", e.message()));
                }
            });
        }
        Link::File(p) => open_path(ed, &p),
        Link::Refused(why) => ed.toast(&crate::tr!("Nicht geöffnet: {why}")),
    }
}

fn open_path(ed: &Rc<Editor>, p: &Path) {
    if p.is_dir() {
        ed.toast(&crate::tr!("„{}“ ist ein Ordner", p.display()));
        return;
    }
    if !p.exists() {
        ed.toast(&crate::tr!("Datei nicht gefunden: {}", p.display()));
        return;
    }
    ed.open_file(gio::File::for_path(p), |_| {});
}

/// The selection (one line) or the token at the cursor.
fn selection_or_token(d: &Document) -> Option<String> {
    let buf = &d.buffer;
    if let Some((s, e)) = buf.selection_bounds() {
        if s.line() == e.line() {
            let t = buf.text(&s, &e, true).to_string();
            if !t.trim().is_empty() {
                return Some(t.trim().to_string());
            }
        }
    }
    let it = crate::selection::cursor(d);
    let line = d.line_text(it.line());
    let col = it.line_offset() as usize;
    let at = line.char_indices().nth(col).map(|(i, _)| i).unwrap_or(line.len());
    token_at(&line, at)
}

fn doc_dir(d: &Document) -> Option<PathBuf> {
    d.path().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// "Bei Auswahl → Datei öffnen".
pub fn open_selected_file(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let Some(t) = selection_or_token(&d) else {
        ed.toast(crate::i18n::t("Kein Dateiname unter dem Cursor"));
        return;
    };
    match resolve_path(&t, doc_dir(&d).as_deref(), &glib::home_dir()) {
        Some(p) => open_path(ed, &p),
        None => ed.toast(&crate::tr!("„{t}“: kein Pfad (das Dokument ist noch nicht gespeichert)")),
    }
}

/// "Bei Auswahl → Enthaltenden Ordner öffnen": the folder of the path in the
/// selection, or of the document, in the file manager.
pub fn open_containing_folder(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let named = selection_or_token(&d).and_then(|t| resolve_path(&t, doc_dir(&d).as_deref(), &glib::home_dir())).filter(|p| p.exists());
    let Some(p) = named.or_else(|| d.path()) else {
        ed.toast(crate::i18n::t("Dieses Dokument ist noch nicht gespeichert"));
        return;
    };
    LAUNCHED.with(|l| l.borrow_mut().push(format!("folder:{}", p.display())));
    if no_launch() {
        return;
    }
    let w = Rc::downgrade(ed);
    gtk::FileLauncher::new(Some(&gio::File::for_path(&p))).open_containing_folder(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        if let (Err(e), Some(ed)) = (r, w.upgrade()) {
            ed.toast(&crate::tr!("Ordner nicht geöffnet: {}", e.message()));
        }
    });
}

/// "Bei Auswahl → Im Internet suchen".
pub fn search_internet(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let text = match d.buffer.selection_bounds() {
        Some((s, e)) => d.buffer.text(&s, &e, true).to_string(),
        None => crate::marks::word_at_cursor(&d).unwrap_or_default(),
    };
    let engine = ed.settings.borrow().search_engine.clone();
    match search_url(&engine, &text) {
        Some(u) => open_link(ed, &u),
        None if text.trim().is_empty() => ed.toast(crate::i18n::t("Nichts zum Suchen ausgewählt")),
        None if text.len() > MAX_LINK / 2 => ed.toast(crate::i18n::t("Die Auswahl ist zu lang für eine Suche im Internet")),
        None => ed.toast(crate::i18n::t("Die Suchmaschinen-Adresse muss mit https:// beginnen und %s enthalten (Einstellungen → Dateien)")),
    }
}

fn link_tag(buf: &gtk::TextBuffer) -> gtk::TextTag {
    let table = buf.tag_table();
    if let Some(t) = table.lookup(TAG) {
        return t;
    }
    let t = gtk::TextTag::builder().name(TAG).underline(gtk::pango::Underline::Single).build();
    table.add(&t);
    t
}

/// Underlines the links of `d` (or removes them when switched off).
pub fn refresh(d: &Document, on: bool) {
    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
    let tag = link_tag(&buf);
    let (s, e) = buf.bounds();
    buf.remove_tag(&tag, &s, &e);
    if !on {
        return;
    }
    let (from, to) = if (buf.char_count() as usize) * 2 <= WHOLE_DOC_BYTES {
        (buf.start_iter(), buf.end_iter())
    } else {
        let v = d.active_view();
        let r = v.visible_rect();
        let top = v.iter_at_location(r.x(), r.y()).map(|i| i.line()).unwrap_or(0);
        let bottom = v.iter_at_location(r.x(), r.y() + r.height()).map(|i| i.line()).unwrap_or(top);
        (buf.iter_at_line((top - 300).max(0)).unwrap_or_else(|| buf.start_iter()), buf.iter_at_line(bottom + 300).unwrap_or_else(|| buf.end_iter()))
    };
    let text = buf.text(&from, &to, true).to_string();
    let base = from.offset();
    // byte → char offsets, in order
    let (mut chars, mut at) = (0i32, 0usize);
    for (a, b) in find_urls(&text) {
        chars += text[at..a].chars().count() as i32;
        let cs = chars;
        chars += text[a..b].chars().count() as i32;
        at = b;
        buf.apply_tag(&tag, &buf.iter_at_offset(base + cs), &buf.iter_at_offset(base + chars));
    }
}

/// The link at a buffer position (its text).
pub fn link_at(buf: &gtk::TextBuffer, it: &gtk::TextIter) -> Option<String> {
    let tag = buf.tag_table().lookup(TAG)?;
    if !it.has_tag(&tag) {
        return None;
    }
    let mut s = *it;
    if !s.starts_tag(Some(&tag)) {
        s.backward_to_tag_toggle(Some(&tag));
    }
    let mut e = *it;
    e.forward_to_tag_toggle(Some(&tag));
    Some(buf.text(&s, &e, true).to_string())
}

/// Keeps the links of `doc` underlined (0.3 s after a change) and opens them
/// with Ctrl+click or a double click in `view`.
pub fn attach(ed: &Rc<Editor>, doc: &Rc<Document>) {
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let (w, we) = (Rc::downgrade(doc), Rc::downgrade(ed));
    doc.buffer.connect_changed(move |_| {
        if let Some(id) = timer.borrow_mut().take() {
            id.remove();
        }
        let (w, we, t2) = (w.clone(), we.clone(), timer.clone());
        *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            t2.borrow_mut().take();
            if let (Some(d), Some(ed)) = (w.upgrade(), we.upgrade()) {
                refresh(&d, ed.settings.borrow().clickable_links);
            }
        }));
    });
    refresh(doc, ed.settings.borrow().clickable_links);
}

/// Ctrl+click / double click on a link in `view` (capture phase: before the
/// extra cursor of Ctrl+click and before the word selection of a double click).
pub fn attach_view(ed: &Rc<Editor>, view: &sourceview5::View) {
    let click = gtk::GestureClick::builder().button(1).propagation_phase(gtk::PropagationPhase::Capture).build();
    let (we, wv) = (Rc::downgrade(ed), view.downgrade());
    click.connect_pressed(move |g, n, x, y| {
        let (Some(ed), Some(v)) = (we.upgrade(), wv.upgrade()) else { return };
        if !ed.settings.borrow().clickable_links {
            return;
        }
        let ctrl = g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
        if !(n == 2 || (n == 1 && ctrl)) {
            return;
        }
        let (bx, by) = v.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(it) = v.iter_at_location(bx, by) else { return };
        let buf = v.buffer();
        if let Some(url) = link_at(&buf, &it) {
            g.set_state(gtk::EventSequenceState::Claimed);
            open_link(&ed, &url);
        }
    });
    view.add_controller(click);
    // round 26: the tooltip shows the address as it is opened (punycode for IDN hosts)
    view.set_has_tooltip(true);
    view.connect_query_tooltip(|v, x, y, _, tip| {
        let (bx, by) = v.window_to_buffer_coords(gtk::TextWindowType::Widget, x, y);
        let Some(it) = v.iter_at_location(bx, by) else { return false };
        let Some(url) = link_at(&v.buffer(), &it) else { return false };
        let shown = display_url(&url);
        let text = match classify(&url) {
            Link::Refused(why) => crate::tr!("Wird nicht geöffnet: {why}"),
            _ if shown != url => crate::tr!("{shown}\n(der Name enthält Zeichen außerhalb von ASCII)"),
            _ => crate::tr!("{shown}\nStrg+Klick oder Doppelklick öffnet"),
        };
        tip.set_text(Some(&text.chars().take(600).collect::<String>()));
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_links_without_trailing_punctuation() {
        let t = "Siehe https://example.org/a_(b). Und (http://x.de/y), mailto:a@b.de; ftp://f.org/p! file:///tmp/x.txt nein:// http://";
        let got: Vec<&str> = find_urls(t).into_iter().map(|(a, b)| &t[a..b]).collect();
        assert_eq!(got, ["https://example.org/a_(b)", "http://x.de/y", "mailto:a@b.de", "ftp://f.org/p", "file:///tmp/x.txt"]);
    }

    #[test]
    fn only_safe_schemes() {
        assert!(matches!(classify("https://a.de"), Link::Web(_)));
        assert!(matches!(classify("MAILTO:x@y.z"), Link::Web(_)));
        assert_eq!(classify("file:///etc/hosts"), Link::File(PathBuf::from("/etc/hosts")));
        for bad in ["javascript:alert(1)", "smb://srv/x", "data:text/html,x", "ssh://h", "vscode://x", "/etc/passwd"] {
            assert!(matches!(classify(bad), Link::Refused(_)), "{bad}");
        }
    }

    #[test]
    fn search_address_is_encoded() {
        assert_eq!(search_url(DEFAULT_ENGINE, "Grüße & mehr?").as_deref(), Some("https://duckduckgo.com/?q=Gr%C3%BC%C3%9Fe+%26+mehr%3F"));
        assert!(search_url("http://unsicher/?q=%s", "x").is_none());
        assert!(search_url("https://ohne-platzhalter/", "x").is_none());
        assert!(search_url(DEFAULT_ENGINE, "   ").is_none());
    }

    #[test]
    fn paths_under_the_cursor() {
        assert_eq!(token_at("siehe \"src/main.rs\" bitte", 10).as_deref(), Some("src/main.rs"));
        assert_eq!(token_at("open(./a/b.txt)", 8).as_deref(), Some("./a/b.txt"));
        let d = crate::testdir::root().join(format!("kladde-links-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/x.rs"), "").unwrap();
        assert_eq!(resolve_path("sub/x.rs", Some(&d), Path::new("/h")), Some(d.join("sub/x.rs")));
        assert_eq!(resolve_path("sub/x.rs:12", Some(&d), Path::new("/h")), Some(d.join("sub/x.rs")));
        assert_eq!(resolve_path("~/n.txt", None, Path::new("/h")), Some(PathBuf::from("/h/n.txt")));
        assert_eq!(resolve_path("rel.txt", None, Path::new("/h")), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
