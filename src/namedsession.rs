// SPDX-License-Identifier: GPL-3.0-or-later
//! Named sessions like Notepad++ (Datei → Sitzung laden / speichern): the
//! open FILES of both views with their clones, cursor, folds, bookmarks,
//! language, encoding and read-only state – never unsaved text (saving says
//! so). A JSON file with a version; a Notepad++ session.xml can be loaded too
//! (paths, line/position, language, encoding as far as they map). Loading
//! asks about unsaved tabs first; missing files are reported and skipped.
//! The automatic session is not touched by any of this.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde::{Deserialize, Serialize};

use crate::document::Document;
use crate::editor::Editor;
use crate::settings::SessionTab;
use crate::textio::Enc;

pub const VERSION: u32 = 1;
/// at most this many entries in a session file (round 20)
pub const MAX_TABS: usize = 500;
/// at most this big (bytes) – a session file is a short list
pub const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedTab {
    /// local path or URI
    pub path: String,
    /// 0 main view, 1 other view
    pub view: u8,
    /// also shown in the other view (clone)
    pub cloned: bool,
    /// character offset of the cursor
    pub cursor: i32,
    /// (Notepad++ import) byte position of the cursor
    #[serde(skip_serializing_if = "Option::is_none")]
    pub byte_pos: Option<i64>,
    pub folds: Vec<i32>,
    pub bookmarks: Vec<i32>,
    pub language: Option<String>,
    pub encoding: Option<Enc>,
    pub readonly: bool,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NamedSession {
    pub kladde_session: u32,
    pub tabs: Vec<NamedTab>,
    /// index (in `tabs`) of the selected tab of each view
    pub active: Option<usize>,
    pub active2: Option<usize>,
    pub active_view: usize,
    pub split_vertical: Option<bool>,
    pub split_position: Option<i32>,
}

pub fn to_json(s: &NamedSession) -> String {
    serde_json::to_string_pretty(s).unwrap_or_default()
}

/// Reads a session file: Kladde++'s JSON or a Notepad++ session.xml.
pub fn parse(text: &str) -> Result<NamedSession, String> {
    if text.len() > MAX_BYTES {
        return Err(crate::tr!("Die Sitzungsdatei ist zu groß (höchstens {} MB).", MAX_BYTES / 1024 / 1024));
    }
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with('<') {
        return from_npp_xml(t).and_then(checked);
    }
    let s: NamedSession = serde_json::from_str(t).map_err(|e| crate::tr!("Keine Sitzungsdatei von Kladde++: {e}"))?;
    if s.kladde_session == 0 {
        return Err(crate::i18n::t("Keine Sitzungsdatei von Kladde++ (es fehlt „kladde_session“).").into());
    }
    if s.kladde_session > VERSION {
        return Err(crate::tr!("Die Sitzung stammt aus einer neueren Kladde++-Version ({}).", s.kladde_session));
    }
    checked(s)
}

/// Round 20: every entry checked before anything is closed – no control
/// characters (NUL …) in paths, at most `MAX_TABS` entries, each file once
/// per view (the selected tabs follow).
pub fn checked(mut s: NamedSession) -> Result<NamedSession, String> {
    if s.tabs.len() > MAX_TABS {
        return Err(crate::tr!("Die Sitzung hat {} Einträge – höchstens {MAX_TABS} werden geladen.", s.tabs.len()));
    }
    if let Some(t) = s.tabs.iter().find(|t| t.path.chars().any(|c| c.is_control())) {
        return Err(crate::tr!("Ungültiger Pfad in der Sitzung (Steuerzeichen): {}", t.path.escape_debug()));
    }
    if s.tabs.iter().any(|t| t.path.trim().is_empty()) {
        return Err(crate::i18n::t("Die Sitzung enthält einen leeren Pfad.").into());
    }
    let mut seen = std::collections::HashMap::new();
    let mut keep = Vec::new();
    let mut map = Vec::new();
    for (i, t) in s.tabs.iter().enumerate() {
        match seen.get(&(t.path.clone(), t.view)) {
            Some(&j) => map.push(j),
            None => {
                seen.insert((t.path.clone(), t.view), keep.len());
                map.push(keep.len());
                keep.push(i);
            }
        }
    }
    if keep.len() != s.tabs.len() {
        let tabs = std::mem::take(&mut s.tabs);
        s.tabs = keep.iter().map(|&i| tabs[i].clone()).collect();
        s.active = s.active.and_then(|a| map.get(a).copied());
        s.active2 = s.active2.and_then(|a| map.get(a).copied());
    }
    s.active = s.active.filter(|a| *a < s.tabs.len());
    s.active2 = s.active2.filter(|a| *a < s.tabs.len());
    s.view_check();
    Ok(s)
}

impl NamedSession {
    fn view_check(&mut self) {
        for t in &mut self.tabs {
            t.view = t.view.min(1);
        }
        self.active_view = self.active_view.min(1);
    }
}

/// Entries that are not local files (sftp://, http:// …).
pub fn remote_entries(s: &NamedSession) -> Vec<String> {
    s.tabs.iter().filter(|t| t.path.contains("://") && !t.path.starts_with("file://")).map(|t| t.path.clone()).collect()
}

thread_local! {
    /// a session is being loaded (round 20: never two at once)
    static LOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn loading() -> bool {
    LOADING.with(|l| l.get())
}

fn unescape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let ent = &after[1..end];
        let c = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) => out.push(c),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The attributes of a tag's inside ("File a=\"1\" b='2'").
fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = tag.as_bytes();
    let mut i = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        let ns = i;
        while i < b.len() && b[i] != b'=' && !(b[i] as char).is_whitespace() && b[i] != b'/' {
            i += 1;
        }
        let name = tag[ns..i].to_string();
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            i += 1;
            continue;
        }
        i += 1;
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        let Some(&q) = b.get(i) else { break };
        if q != b'"' && q != b'\'' {
            break;
        }
        let vs = i + 1;
        let Some(len) = tag[vs..].find(q as char) else { break };
        out.push((name, unescape_xml(&tag[vs..vs + len])));
        i = vs + len + 1;
    }
    out
}

/// Notepad++ code page numbers (session.xml "encoding") → Kladde++'s encodings.
fn npp_encoding(code: i64) -> Option<Enc> {
    let label = match code {
        65001 => "utf-8",
        1200 => "utf-16le",
        1201 => "utf-16be",
        1250..=1258 => return crate::textio::enc_for_label(&format!("windows-{code}")),
        874 => "windows-874",
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        866 => "ibm866",
        20866 => "koi8-r",
        21866 => "koi8-u",
        51932 => "euc-jp",
        54936 => "gb18030",
        28591 => "iso-8859-1",
        28592..=28599 => return crate::textio::enc_for_label(&format!("iso-8859-{}", code - 28590)),
        28603 => "iso-8859-13",
        28605 => "iso-8859-15",
        _ => return None,
    };
    crate::textio::enc_for_label(label)
}

/// Notepad++ language names (session.xml "lang") → GtkSourceView ids.
pub fn npp_language(name: &str) -> Option<String> {
    let l = name.trim().to_lowercase();
    let id = match l.as_str() {
        "" | "normal text" | "none" => return None,
        "python" => "python3",
        "c++" => "cpp",
        "c#" => "c-sharp",
        "javascript" | "javascript.js" => "js",
        "shell" | "bash" => "sh",
        "batch" => "dosbatch",
        "html" => "html",
        "xml" => "xml",
        "css" => "css",
        "json" => "json",
        "markdown" => "markdown",
        "makefile" => "makefile",
        "ini file" | "ini" => "ini",
        "sql" => "sql",
        "php" => "php",
        "java" => "java",
        "rust" => "rust",
        "go" => "go",
        "lua" => "lua",
        "perl" => "perl",
        "ruby" => "ruby",
        "yaml" => "yaml",
        "diff" => "diff",
        "powershell" => "powershell",
        "typescript" => "typescript",
        other => other,
    };
    Some(id.to_string())
}

/// A Notepad++ session.xml: <Session activeView><mainView activeIndex><File
/// filename lang encoding userReadOnly startPos firstVisibleLine><Mark line/>
/// <Fold line/></File></mainView><subView>…</subView></Session>.
pub fn from_npp_xml(xml: &str) -> Result<NamedSession, String> {
    let mut s = NamedSession { kladde_session: VERSION, ..Default::default() };
    let mut view: Option<u8> = None;
    let mut active_index: [Option<usize>; 2] = [None, None];
    let mut first_index: [Option<usize>; 2] = [None, None];
    let mut count: [usize; 2] = [0, 0];
    let mut current: Option<usize> = None;
    let mut found_session = false;
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        if rest.starts_with("!--") {
            rest = rest.find("-->").map(|e| &rest[e + 3..]).unwrap_or("");
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let tag = rest[..gt].trim();
        rest = &rest[gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let closing = tag.starts_with('/');
        let self_closing = tag.ends_with('/');
        let tag = tag.trim_start_matches('/').trim_end_matches('/').trim();
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("");
        let attr = |k: &str| attributes(tag).into_iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v);
        match (name, closing) {
            ("Session", false) => {
                found_session = true;
                s.active_view = attr("activeView").and_then(|v| v.parse().ok()).unwrap_or(0).min(1);
            }
            ("mainView" | "subView", false) => {
                let v = if name == "mainView" { 0 } else { 1 };
                view = Some(v);
                active_index[v as usize] = attr("activeIndex").and_then(|x| x.parse().ok());
            }
            ("mainView" | "subView", true) => view = None,
            ("File", false) => {
                let Some(v) = view else { continue };
                let Some(path) = attr("filename").filter(|p| !p.is_empty()) else { continue };
                let tab = NamedTab {
                    path,
                    view: v,
                    byte_pos: attr("startPos").and_then(|x| x.parse().ok()),
                    language: attr("lang").and_then(|l| npp_language(&l)),
                    encoding: attr("encoding").and_then(|e| e.parse::<i64>().ok()).filter(|e| *e >= 0).and_then(npp_encoding),
                    readonly: attr("userReadOnly").is_some_and(|r| r == "yes"),
                    ..Default::default()
                };
                let vi = v as usize;
                if first_index[vi].is_none() {
                    first_index[vi] = Some(s.tabs.len());
                }
                if active_index[vi] == Some(count[vi]) {
                    if vi == 0 {
                        s.active = Some(s.tabs.len());
                    } else {
                        s.active2 = Some(s.tabs.len());
                    }
                }
                count[vi] += 1;
                s.tabs.push(tab);
                current = (!self_closing).then(|| s.tabs.len() - 1);
            }
            ("File", true) => current = None,
            ("Mark", false) => {
                if let (Some(i), Some(l)) = (current, attr("line").and_then(|x| x.parse::<i32>().ok())) {
                    s.tabs[i].bookmarks.push(l);
                }
            }
            ("Fold", false) => {
                if let (Some(i), Some(l)) = (current, attr("line").and_then(|x| x.parse::<i32>().ok())) {
                    s.tabs[i].folds.push(l);
                }
            }
            _ => {}
        }
    }
    if !found_session {
        return Err(crate::i18n::t("Weder eine Sitzung von Kladde++ noch eine session.xml von Notepad++.").into());
    }
    // a Notepad++ file open in both views: one tab and its clone
    let mut i = 0;
    while i < s.tabs.len() {
        if s.tabs[i].view == 1 {
            if let Some(j) = s.tabs.iter().position(|t| t.view == 0 && t.path == s.tabs[i].path) {
                s.tabs[j].cloned = true;
                s.tabs.remove(i);
                for a in [&mut s.active, &mut s.active2] {
                    *a = match *a {
                        Some(x) if x == i => Some(j),
                        Some(x) if x > i => Some(x - 1),
                        other => other,
                    };
                }
                continue;
            }
        }
        i += 1;
    }
    Ok(s)
}

/// The character offset of byte `pos` of `text` in UTF-8 (Notepad++ positions).
pub fn char_offset_of_byte(text: &str, pos: i64) -> i32 {
    let pos = pos.max(0) as usize;
    text.char_indices().take_while(|(b, _)| *b < pos).count() as i32
}

// ---------------------------------------------------------------------------
// window
// ---------------------------------------------------------------------------

fn location(d: &Document) -> Option<String> {
    let f = d.file.borrow().clone()?;
    Some(f.path().map(|p| p.display().to_string()).unwrap_or_else(|| f.uri().to_string()))
}

/// The session of the open files now; (session, tabs left out: unsaved changes, without file).
pub fn collect(ed: &Editor) -> (NamedSession, usize, usize) {
    let docs = ed.docs_in_tab_order();
    let mut s = NamedSession { kladde_session: VERSION, active_view: ed.active_pane.get(), ..Default::default() };
    let (mut changed, mut untitled) = (0, 0);
    for (k, tv) in ed.tab_views().iter().enumerate() {
        let selected = tv.selected_page().map(|p| p.child());
        for i in 0..tv.n_pages() {
            let page = tv.nth_page(i);
            let child = page.child();
            let Some(d) = docs.iter().find(|d| d.root.upcast_ref::<gtk::Widget>() == &child) else { continue };
            if d.temp.get() {
                continue;
            }
            let Some(path) = location(d) else {
                untitled += 1;
                continue;
            };
            if d.is_modified() {
                changed += 1;
            }
            let cursor = d.cursor_iter().offset();
            let idx = s.tabs.len();
            if selected.as_ref() == Some(&child) {
                if k == 0 {
                    s.active = Some(idx);
                } else {
                    s.active2 = Some(idx);
                }
            }
            s.tabs.push(NamedTab {
                path,
                view: k as u8,
                cloned: d.clone_attached(),
                cursor,
                byte_pos: None,
                folds: d.folded_headers(),
                bookmarks: d.bookmark_lines(),
                language: d.language_id(),
                encoding: Some(d.encoding.get()),
                readonly: d.user_readonly.get(),
                pinned: page.is_pinned(),
            });
        }
        // the clone page selected in this view: its document's tab
        if let Some(c) = selected {
            if let Some(d) = docs.iter().find(|d| d.clone_root().is_some_and(|r| r == c)) {
                let p = location(d);
                let idx = s.tabs.iter().position(|t| Some(&t.path) == p.as_ref());
                if k == 1 {
                    s.active2 = idx.or(s.active2);
                }
            }
        }
    }
    let st = ed.settings.borrow();
    s.split_vertical = Some(st.split_vertical);
    s.split_position = (st.split_position > 0).then_some(st.split_position);
    (s, changed, untitled)
}

/// "Sitzung speichern …"
pub fn save_dialog(ed: &Rc<Editor>) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let fd = gtk::FileDialog::builder().title(crate::i18n::t("Sitzung speichern")).initial_name("sitzung.kladde-session").modal(true).build();
    let w = Rc::downgrade(ed);
    fd.save(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
        let Some(p) = f.path() else { return };
        match save_to(&ed, &p) {
            Ok(msg) => ed.toast(&msg),
            Err(e) => ed.show_error(crate::i18n::t("Sitzung nicht gespeichert"), &e),
        }
    });
}

/// Writes the session file; the message for the person.
pub fn save_to(ed: &Editor, path: &Path) -> Result<String, String> {
    // write-check(caller: save_dialog): „Sitzung speichern …“
    let (s, changed, untitled) = collect(ed);
    crate::textio::atomic_write_config(path, to_json(&s).as_bytes(), false).map_err(|e| e.to_string())?;
    let mut msg = crate::trn!(s.tabs.len(), "Sitzung gespeichert: {} Datei", "Sitzung gespeichert: {} Dateien", s.tabs.len());
    if changed > 0 || untitled > 0 {
        msg.push_str(crate::i18n::t(" – ungespeicherte Inhalte gehören nicht dazu"));
        if changed > 0 {
            msg.push_str(&crate::tr!(" ({changed} mit Änderungen: dort öffnet die gespeicherte Fassung)"));
        }
        if untitled > 0 {
            msg.push_str(&crate::trn!(untitled, " ({untitled} Tab ohne Datei fehlt)", " ({untitled} Tabs ohne Datei fehlen)"));
        }
    }
    Ok(msg)
}

/// "Sitzung laden …" (also a Notepad++ session.xml).
pub fn load_dialog(ed: &Rc<Editor>) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(crate::i18n::t("Sitzungen (Kladde++, Notepad++)")));
    filter.add_pattern("*.kladde-session");
    filter.add_pattern("*.json");
    filter.add_pattern("*.xml");
    let all = gtk::FileFilter::new();
    all.set_name(Some(crate::i18n::t("Alle Dateien")));
    all.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&all);
    let fd = gtk::FileDialog::builder().title(crate::i18n::t("Sitzung laden")).filters(&filters).modal(true).build();
    let w = Rc::downgrade(ed);
    fd.open(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
        load_file(&ed, f);
    });
}

/// Reads a session file (same limits as opening) and loads it.
pub fn load_file(ed: &Rc<Editor>, f: gio::File) {
    let ed = ed.clone();
    glib::spawn_future_local(async move {
        let bytes = match crate::safeopen::inspect(&f).await {
            Ok(i) if i.size > MAX_BYTES as u64 => Err(crate::tr!("Die Sitzungsdatei ist zu groß (höchstens {} MB).", MAX_BYTES / 1024 / 1024)),
            Ok(_) => crate::safeopen::read_capped(&f, MAX_BYTES as u64 + 1, std::time::Duration::from_secs(10)).await,
            Err(r) => Err(r.message()),
        };
        let parsed = bytes.and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine Textdatei (UTF-8)").to_string())).and_then(|t| parse(&t));
        match parsed {
            Ok(s) => load(&ed, s),
            Err(e) => ed.show_error(crate::i18n::t("Sitzung nicht geladen"), &e),
        }
    });
}

thread_local! {
    /// the last load: (opened, missing) – for the checks
    static LAST: std::cell::RefCell<Option<(usize, Vec<String>)>> = const { std::cell::RefCell::new(None) };
}

pub fn last_load() -> Option<(usize, Vec<String>)> {
    LAST.with(|l| l.borrow().clone())
}

/// Loads `s`: asks about unsaved tabs, closes the open ones, opens the files.
/// Round 20: one load at a time; entries that are not local files only after
/// asking.
pub fn load(ed: &Rc<Editor>, s: NamedSession) {
    if loading() {
        ed.toast(crate::i18n::t("Es wird gerade eine Sitzung geladen – bitte warten"));
        return;
    }
    let remote = remote_entries(&s);
    if remote.is_empty() {
        load_checked(ed, s);
        return;
    }
    LOADING.with(|l| l.set(true));
    let list: Vec<String> = remote.iter().take(10).map(|r| format!("• {r}")).collect();
    let more = if remote.len() > 10 { crate::tr!("\n… und {} weitere", remote.len() - 10) } else { String::new() };
    let w = Rc::downgrade(ed);
    ed.choose(
        crate::i18n::t("Sitzung enthält entfernte Adressen"),
        &crate::tr!("Diese Einträge sind keine lokalen Dateien:\n\n{}{more}\n\nSollen sie mit geöffnet werden?", list.join("\n")),
        &[
            ("cancel", crate::i18n::t("_Abbrechen"), None),
            ("local", crate::i18n::t("Nur _lokale Dateien"), None),
            ("all", crate::i18n::t("Alle _öffnen"), Some(adw::ResponseAppearance::Suggested)),
        ],
        move |r| {
            LOADING.with(|l| l.set(false));
            let Some(ed) = w.upgrade() else { return };
            let mut s = s.clone();
            match r.as_str() {
                "all" => {}
                "local" => {
                    let keep: Vec<bool> = s.tabs.iter().map(|t| !(t.path.contains("://") && !t.path.starts_with("file://"))).collect();
                    let mut map = Vec::new();
                    let mut n = 0;
                    for k in &keep {
                        map.push(if *k { Some(n) } else { None });
                        n += usize::from(*k);
                    }
                    let mut i = 0;
                    s.tabs.retain(|_| {
                        i += 1;
                        keep[i - 1]
                    });
                    s.active = s.active.and_then(|a| map.get(a).copied().flatten());
                    s.active2 = s.active2.and_then(|a| map.get(a).copied().flatten());
                }
                _ => return,
            }
            load_checked(&ed, s);
        },
    );
}

fn load_checked(ed: &Rc<Editor>, s: NamedSession) {
    let docs: Vec<Rc<Document>> = ed.docs_in_tab_order().into_iter().filter(|d| !d.temp.get()).collect();
    let unsaved: Vec<Rc<Document>> = docs.iter().filter(|d| d.unsaved() && !(d.file.borrow().is_none() && d.buffer.char_count() == 0)).cloned().collect();
    let w = Rc::downgrade(ed);
    let go = move |ok: bool| {
        let Some(ed) = w.upgrade() else { return };
        if !ok || loading() {
            return;
        }
        LOADING.with(|l| l.set(true));
        crate::compareui::end(&ed);
        for d in ed.docs_in_tab_order() {
            d.buffer.set_modified(false);
            ed.close_doc(&d);
        }
        open_all(&ed, s.clone());
    };
    if unsaved.is_empty() {
        go(true);
    } else {
        ed.ask_save_then(unsaved, go);
    }
}

fn open_all(ed: &Rc<Editor>, s: NamedSession) {
    if let Some(v) = s.split_vertical {
        ed.set_split_vertical(v);
    }
    if let Some(p) = s.split_position.filter(|p| *p > 0) {
        ed.settings.borrow_mut().split_position = p;
    }
    let total = s.tabs.len();
    let state = Rc::new(std::cell::RefCell::new((0usize, Vec::<Option<Rc<Document>>>::new(), Vec::<String>::new())));
    state.borrow_mut().1 = vec![None; total];
    if total == 0 {
        finish(ed, &s, &state);
        return;
    }
    for (i, t) in s.tabs.iter().enumerate() {
        let file = if t.path.contains("://") { gio::File::for_uri(&t.path) } else { gio::File::for_path(&t.path) };
        let (ed2, st, s2, t2, file2) = (ed.clone(), state.clone(), s.clone(), t.clone(), file.clone());
        let ed = ed.clone();
        glib::spawn_future_local(async move {
            let exists = matches!(crate::document::probe(&file2).await, crate::document::Probe::Exists(_));
            let done = Rc::new(move |doc: Option<Rc<Document>>, missing: Option<String>| {
                let mut g = st.borrow_mut();
                g.0 += 1;
                g.1[i] = doc;
                if let Some(m) = missing {
                    g.2.push(m);
                }
                let all = g.0 == g.1.len();
                drop(g);
                if all {
                    finish(&ed2, &s2, &st);
                }
            });
            if !exists {
                done(None, Some(t2.path.clone()));
                return;
            }
            let ed2 = ed.clone();
            let doc = ed2.add_document(ed2.make_doc(String::new()));
            doc.set_file(Some(file2.clone()));
            ed2.update_tab(&doc);
            let (ed3, d3) = (ed2.clone(), doc.clone());
            ed2.load_into(&doc, file2, t2.encoding, false, move |r| match r {
                Ok(()) => {
                    let cursor = match t2.byte_pos {
                        Some(b) => char_offset_of_byte(&d3.text(), b),
                        None => t2.cursor,
                    };
                    let st = SessionTab {
                        language: t2.language.clone(),
                        cursor: cursor.min(d3.buffer.char_count()),
                        bookmarks: t2.bookmarks.clone(),
                        folds: t2.folds.clone(),
                        readonly: t2.readonly,
                        pinned: t2.pinned,
                        ..Default::default()
                    };
                    ed3.finish_restored_tab(&d3, &st);
                    ed3.watch(&d3);
                    done(Some(d3), None);
                }
                Err(e) => {
                    d3.buffer.set_modified(false);
                    ed3.close_doc(&d3);
                    done(None, Some(if e == crate::safeopen::DECLINED { crate::tr!("{} (nicht geladen)", t2.path) } else { format!("{} ({e})", t2.path) }));
                }
            });
        });
    }
}

type LoadState = Rc<std::cell::RefCell<(usize, Vec<Option<Rc<Document>>>, Vec<String>)>>;

fn finish(ed: &Rc<Editor>, s: &NamedSession, st: &LoadState) {
    let (docs, missing) = {
        let g = st.borrow();
        (g.1.clone(), g.2.clone())
    };
    // the other view and clones, like the automatic session
    for (i, t) in s.tabs.iter().enumerate() {
        let Some(d) = docs[i].as_ref() else { continue };
        if t.view == 1 {
            if let Some(p) = ed.page_for(d) {
                if ed.view_of_page(&p) == Some(0) {
                    ed.tab_view.transfer_page(&p, &ed.tab_view2, ed.tab_view2.n_pages());
                }
            }
        }
    }
    for (i, t) in s.tabs.iter().enumerate() {
        if let Some(d) = docs[i].as_ref().filter(|_| t.cloned) {
            if !d.clone_attached() {
                ed.toggle_clone_view(d);
            }
        }
    }
    ed.update_panes();
    if let Some(d) = s.active2.and_then(|i| docs.get(i).cloned().flatten()) {
        ed.select_doc(&d);
    }
    if let Some(d) = s.active.and_then(|i| docs.get(i).cloned().flatten()) {
        ed.select_doc(&d);
    }
    ed.set_active_pane(if s.active_view == 1 && ed.tab_view2.n_pages() > 0 { 1 } else { 0 });
    if let Some(d) = ed.current() {
        let d2 = d.clone();
        glib::idle_add_local_once(move || d2.scroll_to_cursor());
    }
    let opened = docs.iter().filter(|d| d.is_some()).count();
    if ed.total_pages() == 0 {
        ed.new_document();
    }
    LAST.with(|l| *l.borrow_mut() = Some((opened, missing.clone())));
    LOADING.with(|l| l.set(false));
    if missing.is_empty() {
        ed.toast(&crate::trn!(opened, "Sitzung geladen: {opened} Datei", "Sitzung geladen: {opened} Dateien"));
    } else {
        let list: Vec<String> = missing.iter().take(25).map(|m| format!("• {m}")).collect();
        ed.show_error(
            &crate::trn!(missing.len(), "Sitzung geladen – {} Datei fehlt", "Sitzung geladen – {} Dateien fehlen", missing.len()),
            &crate::trn!(opened, "{opened} Datei geöffnet. Diese wurden übersprungen:\n\n{}", "{opened} Dateien geöffnet. Diese wurden übersprungen:\n\n{}", list.join("\n")),
        );
    }
    ed.schedule_session_save();
}

/// The session file given with -openSession.
pub fn open_from_command_line(ed: &Rc<Editor>, path: &str, cwd: Option<PathBuf>) {
    let p = PathBuf::from(path);
    let p = match (cwd, p.is_absolute()) {
        (Some(d), false) => d.join(p),
        _ => p,
    };
    load_file(ed, gio::File::for_path(p));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_and_version() {
        let s = NamedSession {
            kladde_session: VERSION,
            tabs: vec![NamedTab { path: "/tmp/a.txt".into(), view: 1, cloned: true, cursor: 7, folds: vec![3], bookmarks: vec![1, 4], language: Some("rust".into()), encoding: Some(Enc::Windows1252), readonly: true, pinned: true, byte_pos: None }],
            active: Some(0),
            active2: None,
            active_view: 1,
            split_vertical: Some(true),
            split_position: Some(300),
        };
        let back = parse(&to_json(&s)).unwrap();
        assert_eq!(back, s);
        // unsaved text is no part of the format
        assert!(!to_json(&s).contains("\"text\""));
        assert!(parse(r#"{"kladde_session": 9, "tabs": []}"#).is_err());
        assert!(parse(r#"{"tabs": []}"#).is_err());
        assert!(parse("Unsinn").is_err());
    }

    #[test]
    fn notepad_plus_plus_session_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<NotepadPlus>
    <Session activeView="1">
        <mainView activeIndex="1">
            <File firstVisibleLine="0" xOffset="0" startPos="12" endPos="12" selMode="0" lang="Python" encoding="-1" userReadOnly="no" filename="/home/x/a.py" backupFilePath="">
                <Mark line="3" />
                <Fold line="10" />
            </File>
            <File startPos="0" lang="Normal text" encoding="1252" userReadOnly="yes" filename="/home/x/b &amp; c.txt" />
        </mainView>
        <subView activeIndex="0">
            <File startPos="5" lang="C++" encoding="932" filename="/home/x/d.cpp" />
            <File startPos="0" lang="Python" encoding="-1" filename="/home/x/a.py" />
        </subView>
    </Session>
</NotepadPlus>"#;
        let s = parse(xml).unwrap();
        assert_eq!(s.tabs.len(), 3, "{:?}", s.tabs);
        let a = &s.tabs[0];
        assert_eq!((a.path.as_str(), a.language.as_deref(), a.byte_pos, a.cloned), ("/home/x/a.py", Some("python3"), Some(12), true));
        assert_eq!((a.bookmarks.clone(), a.folds.clone()), (vec![3], vec![10]));
        let b = &s.tabs[1];
        assert_eq!((b.path.as_str(), b.readonly, b.encoding, b.language.clone()), ("/home/x/b & c.txt", true, Some(Enc::Windows1252), None));
        let d = &s.tabs[2];
        assert_eq!((d.view, d.language.as_deref(), d.encoding.map(|e| e.label().to_string())), (1, Some("cpp"), crate::textio::enc_for_label("shift_jis").map(|e| e.label().to_string())));
        assert_eq!((s.active, s.active2, s.active_view), (Some(1), Some(2), 1));
        assert!(parse("<html><body/></html>").is_err());
    }

    #[test]
    fn byte_positions() {
        assert_eq!(char_offset_of_byte("äbc", 2), 1);
        assert_eq!(char_offset_of_byte("äbc", 3), 2);
        assert_eq!(char_offset_of_byte("abc", 99), 3);
    }
}
