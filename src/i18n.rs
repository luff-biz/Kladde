// SPDX-License-Identifier: GPL-3.0-or-later
//! Translations (round 21) with gettext catalogs: the texts in the source are
//! German (the msgids), `po/en.po` holds the English ones, `po/de.po` the
//! German ones (complete, msgstr = msgid). The Flatpak build turns them into
//! `kladde.mo` files with msgfmt (/app/share/locale/<lang>/LC_MESSAGES/);
//! a development build without installed catalogs reads the .po files built
//! into the program. At start the language of the
//! system is taken (LANGUAGE, LC_ALL, LC_MESSAGES, LANG); a language Kladde++
//! has no catalog for gets English. Paket I: 22 languages, issue #21: 26 (`LANGUAGES`), and
//! the preference „Sprache der Oberfläche“ (empty: the system's). The .mo file
//! is read by Kladde++ itself (the GNU .mo format), so it works without an
//! installed system locale too. `KLADDE_LANG=<code>` chooses on purpose (checks).
//!
//! `t("…")` translates a text, `tr!("… {x} …", …)` a format string (same
//! syntax as `format!`): the German result is formatted first and its values
//! are put into the translated template.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const DOMAIN: &str = "kladde";

static CATALOG: OnceLock<Catalog> = OnceLock::new();
/// Issue #19: the English catalog for texts that go to programs (MCP answers).
static ENGLISH: OnceLock<Catalog> = OnceLock::new();

thread_local! {
    /// > 0 while `english` runs on this thread
    static FORCE_ENGLISH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Issue #19: runs `f` with the English texts on this thread – for errors that
/// MCP shares with the interface (an AI assistant reads them; the interface
/// itself stays in the person's language).
pub fn english<R>(f: impl FnOnce() -> R) -> R {
    FORCE_ENGLISH.with(|c| c.set(c.get() + 1));
    let r = f();
    FORCE_ENGLISH.with(|c| c.set(c.get().saturating_sub(1)));
    r
}

/// The catalog in effect on this thread (the English one inside `english`).
fn active() -> &'static Catalog {
    if FORCE_ENGLISH.with(|c| c.get()) > 0 {
        return ENGLISH.get_or_init(|| {
            let po = built_in("en").unwrap_or_default();
            Catalog {
                lang: "en".into(),
                map: parse_po(po).into_iter().filter(|(i, s)| !i.is_empty() && !s.is_empty()).collect(),
                plurals: parse_po_plurals(po),
                source: None,
            }
        });
    }
    catalog()
}

/// Paket I: the languages of the interface – code and name in the language itself.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("de", "Deutsch"),
    ("en", "English"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("pt_BR", "Português (Brasil)"),
    ("cs", "Čeština"),
    ("hu", "Magyar"),
    ("sv", "Svenska"),
    ("da", "Dansk"),
    ("nb", "Norsk bokmål"),
    ("fi", "Suomi"),
    ("tr", "Türkçe"),
    ("el", "Ελληνικά"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("ja", "日本語"),
    ("zh_CN", "简体中文"),
    ("zh_TW", "繁體中文"),
    ("ko", "한국어"),
    ("hi", "हिन्दी"),
    ("ar", "العربية"),
    ("tlh", "tlhIngan Hol (fan translation)"),
];

/// The language of Kladde++ for a locale entry ("pt_BR.UTF-8", "fr_CH",
/// "zh_CN@x", "no"), if it has one.
pub fn supported(entry: &str) -> Option<&'static str> {
    let e = entry.trim();
    let e = e.split(['.', '@']).next().unwrap_or("").replace('-', "_");
    if e.is_empty() {
        return None;
    }
    if let Some((c, _)) = LANGUAGES.iter().find(|(c, _)| c.eq_ignore_ascii_case(&e)) {
        return Some(c);
    }
    let base = e.split('_').next().unwrap_or("").to_ascii_lowercase();
    let region = e.split_once('_').map(|(_, r)| r.to_ascii_uppercase());
    match base.as_str() {
        // Norwegian: Bokmål for "no" and "nn" too (closer than English)
        "no" | "nn" | "nb" => Some("nb"),
        // Chinese: simplified (China, Singapore) or – issue #21 – traditional
        // (Taiwan, Hong Kong, Macau); a script tag decides too ("zh_Hant")
        "zh" => match region.as_deref() {
            None | Some("CN") | Some("SG") | Some("HANS") => Some("zh_CN"),
            Some("TW") | Some("HK") | Some("MO") | Some("HANT") => Some("zh_TW"),
            _ => None,
        },
        "pt" => Some(if region.as_deref() == Some("BR") { "pt_BR" } else { "pt" }),
        b => LANGUAGES.iter().find(|(c, _)| *c == b).map(|(c, _)| *c),
    }
}

/// The language chosen in the preferences ("" or None: the system's). Set
/// once in main() before the first text is translated.
static PREFERRED: OnceLock<String> = OnceLock::new();

pub fn set_preferred(lang: &str) {
    let _ = PREFERRED.set(lang.to_string());
}

#[derive(Default)]
pub struct Catalog {
    pub lang: String,
    pub map: HashMap<String, String>,
    /// Korrekturrunde N (9): the plural forms (msgstr[0], msgstr[1], …) by the
    /// singular msgid – ngettext
    pub plurals: HashMap<String, Vec<String>>,
    /// issue #41: the .mo file it was read from (None: built in, or German)
    pub source: Option<PathBuf>,
}

/// The language for the person: "de" or "en".
/// Round 23: the language like gettext chooses it: the locale (LC_ALL,
/// LC_MESSAGES, LANG – the first that is set); "C"/"POSIX" mean no
/// translation choice (English here, and LANGUAGE is ignored like in gettext);
/// otherwise every entry of LANGUAGE in order – the first language Kladde++ has
/// (German or English) wins (fr_FR:de_DE → German); when none of them is one,
/// the locale decides (German for German, English for every other).
pub fn pick_language(get: impl Fn(&str) -> Option<String>) -> String {
    let have = supported;
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| get(v).filter(|x| !x.trim().is_empty())).unwrap_or_default();
    let c_locale = locale == "C" || locale == "POSIX" || locale.starts_with("C.");
    if c_locale {
        return "en".into();
    }
    if let Some(list) = get("LANGUAGE") {
        for entry in list.split(':').filter(|e| !e.trim().is_empty()) {
            if let Some(l) = have(entry) {
                return l.into();
            }
        }
    }
    supported(&locale).unwrap_or("en").into()
}

pub fn wanted_language() -> String {
    if let Ok(l) = std::env::var("KLADDE_LANG") {
        if !l.is_empty() {
            return supported(&l).unwrap_or("en").into();
        }
    }
    if let Some(l) = PREFERRED.get().and_then(|p| supported(p)) {
        return l.into();
    }
    pick_language(|v| std::env::var(v).ok())
}

/// Where the .mo files are: KLADDE_LOCALEDIR, next to the program
/// (<prefix>/share/locale – the Flatpak), the build folder (development).
pub fn locale_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(d) = std::env::var("KLADDE_LOCALEDIR") {
        v.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(prefix) = exe.parent().and_then(Path::parent) {
            v.push(prefix.join("share").join("locale"));
        }
    }
    v
}

/// The catalogs built into the program (development builds, and when no
/// .mo file is installed).
pub(crate) fn built_in(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "en" => include_str!("../po/en.po"),
        "de" => include_str!("../po/de.po"),
        "fr" => include_str!("../po/fr.po"),
        "es" => include_str!("../po/es.po"),
        "it" => include_str!("../po/it.po"),
        "nl" => include_str!("../po/nl.po"),
        "pl" => include_str!("../po/pl.po"),
        "pt" => include_str!("../po/pt.po"),
        "pt_BR" => include_str!("../po/pt_BR.po"),
        "cs" => include_str!("../po/cs.po"),
        "sv" => include_str!("../po/sv.po"),
        "da" => include_str!("../po/da.po"),
        "nb" => include_str!("../po/nb.po"),
        "fi" => include_str!("../po/fi.po"),
        "tr" => include_str!("../po/tr.po"),
        "ru" => include_str!("../po/ru.po"),
        "uk" => include_str!("../po/uk.po"),
        "ja" => include_str!("../po/ja.po"),
        "zh_CN" => include_str!("../po/zh_CN.po"),
        "zh_TW" => include_str!("../po/zh_TW.po"),
        "hu" => include_str!("../po/hu.po"),
        "el" => include_str!("../po/el.po"),
        "ar" => include_str!("../po/ar.po"),
        "ko" => include_str!("../po/ko.po"),
        "hi" => include_str!("../po/hi.po"),
        "tlh" => include_str!("../po/tlh.po"),
        _ => return None,
    })
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or("");
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => {}
        }
    }
    out
}

/// One entry of a .po file: msgid, msgid_plural, the msgstr (or msgstr[0..n]).
struct PoEntry {
    id: String,
    plural: Option<String>,
    strs: Vec<String>,
    fuzzy: bool,
}

fn po_entries(text: &str) -> Vec<PoEntry> {
    let mut out = Vec::new();
    let text = text.replace("\r\n", "\n");
    for block in text.split("\n\n") {
        let mut e = PoEntry { id: String::new(), plural: None, strs: Vec::new(), fuzzy: false };
        let mut have_id = false;
        // 1 msgid, 2 msgid_plural, 10+k msgstr[k], 3 other (msgctxt)
        let mut cur = 0usize;
        for line in block.lines() {
            let l = line.trim();
            if l.starts_with("#,") && l.contains("fuzzy") {
                e.fuzzy = true;
            } else if l.starts_with('#') || l.is_empty() {
                continue;
            } else if let Some(r) = l.strip_prefix("msgid_plural ") {
                e.plural = Some(unquote(r));
                cur = 2;
            } else if let Some(r) = l.strip_prefix("msgid ") {
                e.id = unquote(r);
                have_id = true;
                cur = 1;
            } else if let Some(r) = l.strip_prefix("msgstr[") {
                let (k, rest) = r.split_once(']').unwrap_or(("0", ""));
                let k: usize = k.parse().unwrap_or(0);
                if e.strs.len() <= k {
                    e.strs.resize(k + 1, String::new());
                }
                e.strs[k] = unquote(rest);
                cur = 10 + k;
            } else if let Some(r) = l.strip_prefix("msgstr ") {
                e.strs = vec![unquote(r)];
                cur = 10;
            } else if l.starts_with('"') {
                match cur {
                    1 => e.id.push_str(&unquote(l)),
                    2 => {
                        if let Some(p) = e.plural.as_mut() {
                            p.push_str(&unquote(l))
                        }
                    }
                    k if k >= 10 => {
                        if let Some(x) = e.strs.get_mut(k - 10) {
                            x.push_str(&unquote(l))
                        }
                    }
                    _ => {}
                }
            } else {
                // msgctxt: not used by Kladde++
                cur = 3;
                have_id = false;
            }
        }
        if have_id && !e.strs.is_empty() {
            out.push(e);
        }
    }
    out
}

/// (msgid, msgstr) of every translated, not fuzzy entry (the header too); of a
/// plural entry the first form. Entries are separated by empty lines (as
/// msgmerge/xgettext write them).
pub fn parse_po(text: &str) -> Vec<(String, String)> {
    po_entries(text)
        .into_iter()
        .filter(|e| !e.fuzzy && (!e.strs[0].is_empty() || e.id.is_empty()))
        .map(|e| (e.id, e.strs.into_iter().next().unwrap_or_default()))
        .collect()
}

/// (9) The plural forms of the plural entries (singular msgid → forms).
pub fn parse_po_plurals(text: &str) -> HashMap<String, Vec<String>> {
    po_entries(text).into_iter().filter(|e| !e.fuzzy && e.plural.is_some() && e.strs.iter().all(|x| !x.is_empty())).map(|e| (e.id, e.strs)).collect()
}

/// Reads a GNU .mo file into a map (msgid → msgstr).
pub fn read_mo(bytes: &[u8]) -> Option<HashMap<String, String>> {
    if bytes.len() < 28 {
        return None;
    }
    let le = match u32::from_le_bytes(bytes[0..4].try_into().ok()?) {
        0x950412de => true,
        _ if u32::from_be_bytes(bytes[0..4].try_into().ok()?) == 0x950412de => false,
        _ => return None,
    };
    let word = |at: usize| -> Option<usize> {
        let b: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    };
    let n = word(8)?;
    let (orig, trans) = (word(12)?, word(16)?);
    if n > 1_000_000 {
        return None;
    }
    let mut map = HashMap::with_capacity(n);
    for i in 0..n {
        let (ol, oo) = (word(orig + i * 8)?, word(orig + i * 8 + 4)?);
        let (tl, to) = (word(trans + i * 8)?, word(trans + i * 8 + 4)?);
        let id = std::str::from_utf8(bytes.get(oo..oo + ol)?).ok()?;
        let st = std::str::from_utf8(bytes.get(to..to + tl)?).ok()?;
        if id.is_empty() || st.is_empty() {
            continue; // the header, untranslated entries
        }
        // (plural forms: the first one here; read_mo_plurals gives all)
        let id = id.split('\0').next().unwrap_or(id);
        let st = st.split('\0').next().unwrap_or(st);
        map.insert(id.to_string(), st.to_string());
    }
    Some(map)
}

/// (9) The plural forms of a .mo file: "singular\0plural" → the forms.
pub fn read_mo_plurals(bytes: &[u8]) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    if bytes.len() < 28 {
        return out;
    }
    let le = u32::from_le_bytes(bytes[0..4].try_into().unwrap_or([0; 4])) == 0x950412de;
    let word = |at: usize| -> Option<usize> {
        let b: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) } as usize)
    };
    let (Some(n), Some(orig), Some(trans)) = (word(8), word(12), word(16)) else { return out };
    for i in 0..n.min(1_000_000) {
        let (Some(ol), Some(oo), Some(tl), Some(to)) = (word(orig + i * 8), word(orig + i * 8 + 4), word(trans + i * 8), word(trans + i * 8 + 4)) else { break };
        let (Some(id), Some(st)) = (bytes.get(oo..oo + ol).and_then(|b| std::str::from_utf8(b).ok()), bytes.get(to..to + tl).and_then(|b| std::str::from_utf8(b).ok())) else { continue };
        if let Some((one, _)) = id.split_once('\0') {
            let forms: Vec<String> = st.split('\0').map(str::to_string).collect();
            if forms.iter().all(|f| !f.is_empty()) {
                out.insert(one.to_string(), forms);
            }
        }
    }
    out
}

/// (9) Which plural form of `lang` a count takes – the rules of the
/// Plural-Forms headers of po/ (checked against them by a test).
pub fn plural_index(lang: &str, n: u64) -> usize {
    let (m10, m100) = (n % 10, n % 100);
    match lang {
        "fr" | "pt_BR" => usize::from(n > 1),
        "pl" => {
            if n == 1 {
                0
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                1
            } else {
                2
            }
        }
        "cs" => {
            if n == 1 {
                0
            } else if (2..=4).contains(&n) {
                1
            } else {
                2
            }
        }
        "ru" | "uk" => {
            if m10 == 1 && m100 != 11 {
                0
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                1
            } else {
                2
            }
        }
        "ja" | "zh_CN" | "zh_TW" | "ko" | "tr" => 0,
        // issue #21: Arabic has six forms (zero, one, two, few, many, other)
        "ar" => match (n, m100) {
            (0, _) => 0,
            (1, _) => 1,
            (2, _) => 2,
            (_, 3..=10) => 3,
            (_, 11..=99) => 4,
            _ => 5,
        },
        _ => usize::from(n != 1),
    }
}

/// (9) `trn!`: the German text for `n` was formatted already (singular for 1,
/// plural else); its values go into the translation's form for `n`.
pub fn trn_formatted(one: &str, many: &str, n: u64, formatted: String) -> String {
    let c = active();
    trn_with(&c.plurals, &c.lang, one, many, n, formatted)
}

/// `trn_formatted` with a given catalog (tests: every language).
pub fn trn_with(plurals: &HashMap<String, Vec<String>>, lang: &str, one: &str, many: &str, n: u64, formatted: String) -> String {
    let german = if n == 1 { one } else { many };
    let Some(forms) = plurals.get(one) else { return formatted };
    let i = plural_index(lang, n).min(forms.len().saturating_sub(1));
    map_values(german, &forms[i], formatted)
}

/// Paket I: the value for LANGUAGE so that the texts of GTK and libadwaita
/// themselves (dialog titles, search buttons, file chooser) follow a language
/// chosen in the preferences or with KLADDE_LANG; None when it is the system's
/// language anyway (then nothing is changed).
pub fn toolkit_language(wanted: &str, system: &str) -> Option<String> {
    (wanted != system).then(|| wanted.to_string())
}

/// Chooses the language and loads its catalog (once, at start).
pub fn init() {
    let lang = catalog().lang.clone();
    if let Some(l) = toolkit_language(&lang, &pick_language(|v| std::env::var(v).ok())) {
        // still single-threaded: main() calls this before GTK starts
        std::env::set_var("LANGUAGE", l);
    }
}

pub fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        let lang = wanted_language();
        let mut c = Catalog { lang: lang.clone(), map: HashMap::new(), plurals: HashMap::new(), source: None };
        if lang != "de" {
            for d in locale_dirs() {
                let p = d.join(&lang).join("LC_MESSAGES").join(format!("{DOMAIN}.mo"));
                if let Some((m, pl)) = std::fs::read(&p).ok().and_then(|b| read_mo(&b).map(|m| (m, read_mo_plurals(&b)))) {
                    c.map = m;
                    c.plurals = pl;
                    c.source = Some(p);
                    break;
                }
            }
            if c.map.is_empty() {
                if let Some(po) = built_in(&lang) {
                    c.map = parse_po(po).into_iter().filter(|(i, s)| !i.is_empty() && !s.is_empty()).collect();
                    c.plurals = parse_po_plurals(po);
                }
            }
        }
        c
    })
}

/// The language in use ("de" / "en").
pub fn language() -> &'static str {
    &catalog().lang
}

/// Issue #21: whether the interface language is written right to left (Arabic).
pub fn is_rtl() -> bool {
    matches!(language(), "ar" | "he" | "fa" | "ur")
}

/// The translation of `s` (or `s` itself) – a `&'static str` like the
/// literal it replaces (the catalog lives as long as the program).
pub fn t(s: &'static str) -> &'static str {
    match active().map.get(s) {
        Some(x) => x.as_str(),
        None => s,
    }
}

/// `t` for a text that is not a literal (labels from tables, names).
pub fn t_owned(s: &str) -> String {
    match active().map.get(s) {
        Some(x) => x.clone(),
        None => s.to_string(),
    }
}

/// The pieces of a format template: literal text and placeholders (the
/// part inside the braces).
fn pieces(template: &str) -> Vec<Result<String, String>> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut it = template.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' if it.peek() == Some(&'{') => {
                it.next();
                lit.push('{');
            }
            '}' if it.peek() == Some(&'}') => {
                it.next();
                lit.push('}');
            }
            '{' => {
                let mut ph = String::new();
                for d in it.by_ref() {
                    if d == '}' {
                        break;
                    }
                    ph.push(d);
                }
                if !lit.is_empty() {
                    out.push(Ok(std::mem::take(&mut lit)));
                }
                out.push(Err(ph));
            }
            c => lit.push(c),
        }
    }
    if !lit.is_empty() {
        out.push(Ok(lit));
    }
    out
}

/// The key of a placeholder: its name or position ("" → the next position).
fn keys(ps: &[Result<String, String>]) -> Vec<String> {
    let mut next = 0;
    ps.iter()
        .filter_map(|p| p.as_ref().err())
        .map(|ph| {
            let name = ph.split(':').next().unwrap_or("").trim();
            if name.is_empty() {
                let k = next.to_string();
                next += 1;
                k
            } else {
                name.to_string()
            }
        })
        .collect()
}

thread_local! {
    static REGEX: RefCell<HashMap<String, Option<regex::Regex>>> = RefCell::new(HashMap::new());
}

/// `tr!`: `formatted` is `template` filled in (German); the values are taken
/// out again and put into the translated template.
pub fn tr_formatted(template: &str, formatted: String) -> String {
    let Some(target) = active().map.get(template) else { return formatted };
    map_values(template, target, formatted)
}

/// The values of `formatted` (made from the German `template`) put into `target`.
fn map_values(template: &str, target: &str, formatted: String) -> String {
    let ps = pieces(template);
    let ks = keys(&ps);
    let re = REGEX.with(|r| {
        r.borrow_mut()
            .entry(template.to_string())
            .or_insert_with(|| {
                let mut s = String::from("(?s)^");
                for p in &ps {
                    match p {
                        Ok(l) => s.push_str(&regex::escape(l)),
                        Err(_) => s.push_str("(.*?)"),
                    }
                }
                s.push('$');
                regex::Regex::new(&s).ok()
            })
            .clone()
    });
    let Some(re) = re else { return formatted };
    let Some(caps) = re.captures(&formatted) else { return formatted };
    let values: HashMap<&str, &str> = ks.iter().enumerate().filter_map(|(i, k)| caps.get(i + 1).map(|m| (k.as_str(), m.as_str()))).collect();
    let tps = pieces(target);
    let tks = keys(&tps);
    let mut out = String::new();
    let mut ki = 0;
    for p in &tps {
        match p {
            Ok(l) => out.push_str(l),
            Err(_) => {
                let k = &tks[ki];
                ki += 1;
                match values.get(k.as_str()) {
                    Some(v) => out.push_str(v),
                    None => return formatted,
                }
            }
        }
    }
    out
}

/// Korrekturrunde N (9): a text with a count – `trn!(n, "{} Datei", "{} Dateien", n)`
/// (same syntax as `format!` after the two templates; both use the same values).
/// The German singular is used for 1, the plural else; the translation takes the
/// plural form of its language (ngettext).
#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $many:literal $(,)?) => {{
        let n__ = ($n) as u64;
        let s__ = if n__ == 1 { format!($one) } else { format!($many) };
        $crate::i18n::trn_formatted($one, $many, n__, s__)
    }};
    ($n:expr, $one:literal, $many:literal, $($rest:tt)*) => {{
        let n__ = ($n) as u64;
        let s__ = if n__ == 1 { format!($one, $($rest)*) } else { format!($many, $($rest)*) };
        $crate::i18n::trn_formatted($one, $many, n__, s__)
    }};
}

/// `format!` with a translated template (see the module text).
#[macro_export]
macro_rules! tr {
    ($lit:literal $(,)?) => {
        $crate::i18n::tr_formatted($lit, format!($lit))
    };
    ($lit:literal, $($rest:tt)*) => {
        $crate::i18n::tr_formatted($lit, format!($lit, $($rest)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_and_keys() {
        let p = pieces("„{name}“ hat {} Zeilen ({:.1} %) {{x}}");
        assert_eq!(keys(&p), ["name", "0", "1"]);
        assert!(p.iter().any(|x| x.as_ref().ok().is_some_and(|l| l.contains("{x}"))));
    }

    #[test]
    fn mo_round_trip() {
        // a small .mo written the way build.rs writes them
        let mo = crate::i18n::tests::write_mo(&[("", "Header"), ("Datei", "File"), ("{} Treffer", "{} matches")]);
        let m = read_mo(&mo).unwrap();
        assert_eq!(m.get("Datei").map(String::as_str), Some("File"));
        assert_eq!(m.get("{} Treffer").map(String::as_str), Some("{} matches"));
        assert!(!m.contains_key(""));
    }

    pub fn write_mo(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut e: Vec<(&str, &str)> = entries.to_vec();
        e.sort();
        let n = e.len();
        let (o_tab, t_tab) = (28, 28 + n * 8);
        let mut data_at = 28 + n * 16;
        let mut out = vec![0u8; data_at];
        let put = |out: &mut Vec<u8>, at: usize, v: usize| out[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
        put(&mut out, 0, 0x950412de);
        put(&mut out, 8, n);
        put(&mut out, 12, o_tab);
        put(&mut out, 16, t_tab);
        let mut blobs = Vec::new();
        for (i, (id, _)) in e.iter().enumerate() {
            put(&mut out, o_tab + i * 8, id.len());
            put(&mut out, o_tab + i * 8 + 4, data_at);
            blobs.extend_from_slice(id.as_bytes());
            blobs.push(0);
            data_at += id.len() + 1;
        }
        for (i, (_, st)) in e.iter().enumerate() {
            put(&mut out, t_tab + i * 8, st.len());
            put(&mut out, t_tab + i * 8 + 4, data_at);
            blobs.extend_from_slice(st.as_bytes());
            blobs.push(0);
            data_at += st.len() + 1;
        }
        out.extend(blobs);
        out
    }

    #[test]
    fn language_choice() {
        // (no env changes here: other tests run at the same time)
        assert!(LANGUAGES.iter().any(|(c, _)| *c == wanted_language()));
    }

    /// Korrekturrunde N (9): a C plural expression of a Plural-Forms header (n only)
    fn eval_plural(expr: &str, n: i64) -> i64 {
        fn parse(t: &[String], i: &mut usize, n: i64) -> i64 {
            let c = or(t, i, n);
            if t.get(*i).map(String::as_str) == Some("?") {
                *i += 1;
                let a = parse(t, i, n);
                *i += 1; // ':'
                let b = parse(t, i, n);
                return if c != 0 { a } else { b };
            }
            c
        }
        fn or(t: &[String], i: &mut usize, n: i64) -> i64 {
            let mut v = and(t, i, n);
            while t.get(*i).map(String::as_str) == Some("||") {
                *i += 1;
                let r = and(t, i, n);
                v = i64::from(v != 0 || r != 0);
            }
            v
        }
        fn and(t: &[String], i: &mut usize, n: i64) -> i64 {
            let mut v = cmp(t, i, n);
            while t.get(*i).map(String::as_str) == Some("&&") {
                *i += 1;
                let r = cmp(t, i, n);
                v = i64::from(v != 0 && r != 0);
            }
            v
        }
        fn cmp(t: &[String], i: &mut usize, n: i64) -> i64 {
            let a = modulo(t, i, n);
            match t.get(*i).map(String::as_str) {
                Some(op @ ("==" | "!=" | "<" | ">" | "<=" | ">=")) => {
                    let op = op.to_string();
                    *i += 1;
                    let b = modulo(t, i, n);
                    i64::from(match op.as_str() { "==" => a == b, "!=" => a != b, "<" => a < b, ">" => a > b, "<=" => a <= b, _ => a >= b })
                }
                _ => a,
            }
        }
        fn modulo(t: &[String], i: &mut usize, n: i64) -> i64 {
            let mut v = atom(t, i, n);
            while t.get(*i).map(String::as_str) == Some("%") {
                *i += 1;
                v %= atom(t, i, n);
            }
            v
        }
        fn atom(t: &[String], i: &mut usize, n: i64) -> i64 {
            let x = t[*i].clone();
            *i += 1;
            match x.as_str() {
                "(" => {
                    let v = parse(t, i, n);
                    *i += 1;
                    v
                }
                "n" => n,
                d => d.parse().unwrap(),
            }
        }
        let re = regex::Regex::new(r"\d+|n|==|!=|<=|>=|&&|\|\||[()?:<>%]").unwrap();
        let toks: Vec<String> = re.find_iter(expr).map(|m| m.as_str().to_string()).collect();
        parse(&toks, &mut 0, n)
    }

    #[test]
    fn n9_plural_rules_match_the_catalog_headers() {
        for (lang, _) in LANGUAGES {
            let po = built_in(lang).unwrap();
            let h = po.lines().find(|l| l.contains("Plural-Forms:")).unwrap_or("\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"");
            let expr = h.split("plural=").nth(1).unwrap().split(';').next().unwrap();
            let np: usize = h.split("nplurals=").nth(1).unwrap().split(';').next().unwrap().trim().parse().unwrap();
            for n in 0..250u64 {
                assert_eq!(plural_index(lang, n) as i64, eval_plural(expr, n as i64), "{lang} n={n} ({expr})");
                assert!(plural_index(lang, n) < np);
            }
            // every plural entry has as many forms as the language has
            for (id, forms) in parse_po_plurals(po) {
                assert_eq!(forms.len(), np, "{lang}: {id}");
            }
        }
    }

    /// (9) the .mo files of the Flatpak (made by msgfmt) give the same plural forms
    #[test]
    fn n9_mo_plurals_like_po() {
        let dir = crate::testdir::root().join("mo-plurals");
        std::fs::create_dir_all(&dir).unwrap();
        let mo = dir.join("ru.mo");
        let ok = std::process::Command::new("msgfmt").arg("-o").arg(&mo).arg(concat!(env!("CARGO_MANIFEST_DIR"), "/po/ru.po")).status().is_ok_and(|s| s.success());
        if !ok {
            eprintln!("(msgfmt not found – .mo test skipped)");
            return;
        }
        let from_mo = read_mo_plurals(&std::fs::read(&mo).unwrap());
        let from_po = parse_po_plurals(built_in("ru").unwrap());
        assert!(!from_po.is_empty());
        assert_eq!(from_mo, from_po);
    }

    #[test]
    fn n9_counts_take_the_right_form() {
        let one = "{} Treffer";
        let f = |lang: &str, n: u64| trn_with(&parse_po_plurals(built_in(lang).unwrap()), lang, one, "{} Treffer", n, format!("{n} Treffer"));
        assert_eq!(f("en", 1), "1 match");
        assert_eq!(f("en", 0), "0 matches");
        assert_eq!(f("en", 2), "2 matches");
        assert_eq!(f("fr", 0), "0 correspondance");
        assert_eq!(f("ru", 1), "1 совпадение");
        assert_eq!(f("ru", 3), "3 совпадения");
        assert_eq!(f("ru", 11), "11 совпадений");
        assert_eq!(f("ru", 21), "21 совпадение");
        assert_eq!(f("pl", 22), "22 trafienia");
        assert_eq!(f("cs", 5), "5 shod");
        assert_eq!(f("ja", 1), "1 件");
        // the status bar's words: never "1 words"
        let w = |lang: &str, n: u64| trn_with(&parse_po_plurals(built_in(lang).unwrap()), lang, "  ·  {n} Wort", "  ·  {n} Wörter", n, if n == 1 { format!("  ·  {n} Wort") } else { format!("  ·  {n} Wörter") });
        assert_eq!(w("en", 1), "  ·  1 word");
        assert_eq!(w("en", 7), "  ·  7 words");
        assert_eq!(w("de", 1), "  ·  1 Wort");
        for (lang, _) in LANGUAGES {
            assert!(!w(lang, 1).contains("1 words"), "{lang}");
        }
    }

    #[test]
    fn toolkit_follows_a_chosen_language() {
        assert_eq!(toolkit_language("fr", "de").as_deref(), Some("fr"));
        assert_eq!(toolkit_language("pt_BR", "en").as_deref(), Some("pt_BR"));
        assert_eq!(toolkit_language("de", "de"), None);
    }
}
