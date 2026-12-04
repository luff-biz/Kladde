// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket F – the everyday settings of Notepad++ (Preferences → New Document,
//! Default Directory, Recent Files History, Delimiter, Caret, Scrolling,
//! Multi-Edge, Smart Highlighting, Backup, clickable links): a page „Dateien“
//! and a group „Bearbeiten (wie Notepad++)“ on the editor page; the helpers
//! that apply them.

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;
use crate::settings::Settings;

// ---------------------------------------------------------------------------
// applying
// ---------------------------------------------------------------------------

/// The width of the text cursor in pixels: GTK draws it as a ratio of the line
/// height (gtk-cursor-aspect-ratio), so the ratio follows the font size.
pub fn apply_caret_width(px: u32, font_pt: f64) {
    let line_px = (font_pt.max(4.0) * 96.0 / 72.0) * 1.25;
    let ratio = (px.clamp(1, 4) as f64 / line_px).clamp(0.01, 0.4);
    if let Some(gs) = gtk::Settings::default() {
        gs.set_property("gtk-cursor-aspect-ratio", ratio);
    }
}

/// Scrolling past the end: the bottom margin is the height of the view less
/// one line (the last line can stand at the top), else a small margin.
pub fn scroll_past_end(view: &sourceview5::View, on: bool) {
    // SAFETY: the key is only used with a bool
    unsafe { view.set_data("kladde-scroll-past-end", on) };
    let set = |v: &sourceview5::View| {
        // SAFETY: as above
        let on = unsafe { v.data::<bool>("kladde-scroll-past-end").map(|p| *p.as_ref()).unwrap_or(false) };
        let h = v.vadjustment().map(|a| a.page_size()).unwrap_or(0.0) as i32;
        let line = (v.iter_location(&v.buffer().start_iter()).height()).max(12);
        v.set_bottom_margin(if on { (h - 2 * line).max(120) } else { 120 });
    };
    set(view);
    // once per view: follow the height of the window
    // SAFETY: the key is only used with a bool
    if unsafe { view.data::<bool>("kladde-spe-watch").is_none() } {
        unsafe { view.set_data("kladde-spe-watch", true) };
        if let Some(adj) = view.vadjustment() {
            let wv = view.downgrade();
            adj.connect_page_size_notify(move |_| {
                if let Some(v) = wv.upgrade() {
                    set(&v);
                }
            });
        }
    }
}

/// The folder an open/save dialog starts in (Preferences → „Standardordner“).
pub fn dialog_folder(ed: &Editor) -> Option<gio::File> {
    let s = ed.settings.borrow();
    let current = ed.current().and_then(|d| d.file.borrow().as_ref().and_then(|f| f.parent()));
    let fixed = (!s.dir_fixed.is_empty()).then(|| gio::File::for_path(&s.dir_fixed));
    let last = (!s.dir_last.is_empty()).then(|| gio::File::for_path(&s.dir_last));
    let fallback = ed.folder.borrow().clone();
    match s.dir_mode {
        1 => fixed.or(current).or(fallback),
        2 => last.or(current).or(fallback),
        _ => current.or(fallback),
    }
}

/// Remembers the folder of a file chosen in a dialog ("zuletzt verwendet").
pub fn note_dialog_folder(ed: &Editor, f: &gio::File) {
    if let Some(p) = f.parent().and_then(|p| p.path()) {
        ed.settings.borrow_mut().dir_last = p.display().to_string();
    }
}

/// A new empty document gets the defaults of „Neues Dokument“.
pub fn apply_new_document_defaults(ed: &Editor, d: &crate::document::Document) {
    let s = ed.settings.borrow();
    d.eol.set(match s.new_eol {
        1 => crate::textio::Eol::CrLf,
        2 => crate::textio::Eol::Cr,
        _ => crate::textio::Eol::Lf,
    });
    let (enc, bom) = match s.new_encoding.as_str() {
        "UTF-8-BOM" => (Some(crate::textio::Enc::Utf8), true),
        l => (crate::textio::enc_for_label(l), false),
    };
    if let Some(e) = enc {
        d.encoding.set(e);
        d.bom.set(bom);
    }
    if !s.new_language.is_empty() {
        if let Some(l) = crate::udl::manager().language(&s.new_language) {
            sourceview5::prelude::BufferExt::set_language(&d.buffer, Some(&l));
        }
    }
}

/// The label of a recent file in the menu (name, or the full path).
pub fn recent_label(path: &str, full: bool) -> String {
    let p = std::path::Path::new(path);
    let l = if full { path.to_string() } else { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string()) };
    l.replace('_', "__")
}

// ---------------------------------------------------------------------------
// the preferences
// ---------------------------------------------------------------------------

fn combo(title: &str, subtitle: &str, items: &[&str], selected: u32, set: impl Fn(&Rc<Editor>, u32) + 'static, ed: &Rc<Editor>) -> adw::ComboRow {
    let r = adw::ComboRow::builder().title(title).model(&gtk::StringList::new(items)).selected(selected).build();
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    let w = Rc::downgrade(ed);
    r.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            set(&ed, r.selected());
            ed.apply_settings_to_all();
        }
    });
    r
}

fn switch(ed: &Rc<Editor>, title: &str, subtitle: &str, get: fn(&Settings) -> bool, set: fn(&mut Settings, bool)) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).active(get(&ed.settings.borrow())).build();
    if !subtitle.is_empty() {
        row.set_subtitle(subtitle);
    }
    let w = Rc::downgrade(ed);
    row.connect_active_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            set(&mut ed.settings.borrow_mut(), r.is_active());
            ed.apply_settings_to_all();
        }
    });
    row
}

fn entry(ed: &Rc<Editor>, title: &str, value: &str, check: impl Fn(&str) -> Result<(), String> + 'static, set: impl Fn(&mut Settings, String) + 'static) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).text(value).show_apply_button(true).build();
    let w = Rc::downgrade(ed);
    row.connect_apply(move |r| {
        let Some(ed) = w.upgrade() else { return };
        let t = r.text().to_string();
        match check(&t) {
            Ok(()) => {
                r.remove_css_class("error");
                set(&mut ed.settings.borrow_mut(), t);
                ed.apply_settings_to_all();
            }
            Err(e) => {
                r.add_css_class("error");
                ed.toast(&e);
            }
        }
    });
    row
}

/// The group on the editor page: links, word characters, cursor, scrolling,
/// edge lines, smart highlighting.
pub fn editor_group(ed: &Rc<Editor>) -> adw::PreferencesGroup {
    let s = ed.settings.borrow().clone();
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Bearbeiten (wie Notepad++)")).build();
    g.add(&switch(ed, crate::i18n::t("Links anklickbar"), crate::i18n::t("Webadressen unterstreichen; Strg+Klick oder Doppelklick öffnet sie (nur http, https, mailto, ftp; file:// als Datei in Kladde++)"), |s| s.clickable_links, |s, v| s.clickable_links = v));
    g.add(&entry(
        ed,
        crate::i18n::t("Zusätzliche Wortzeichen"),
        &s.word_chars,
        |t| if t.chars().any(char::is_whitespace) { Err(crate::i18n::t("Leerzeichen können kein Wortzeichen sein").into()) } else { Ok(()) },
        |s, v| s.word_chars = v,
    ));
    let caret = adw::SpinRow::with_range(1.0, 4.0, 1.0);
    caret.set_title(crate::i18n::t("Cursorbreite (Pixel)"));
    caret.set_value(s.caret_width as f64);
    let w = Rc::downgrade(ed);
    caret.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().caret_width = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    g.add(&caret);
    g.add(&switch(ed, crate::i18n::t("Über das Dateiende hinaus scrollen"), crate::i18n::t("Die letzte Zeile kann ganz oben stehen"), |s| s.scroll_past_end, |s, v| s.scroll_past_end = v));
    let edges: Vec<String> = s.extra_edges.iter().map(|c| c.to_string()).collect();
    g.add(&entry(
        ed,
        crate::i18n::t("Weitere Randlinien (Spalten, z. B. 100 120)"),
        &edges.join(" "),
        |_| Ok(()),
        |s, v| s.extra_edges = crate::viewdraw::parse_edges(&v),
    ));
    g.add(&switch(ed, crate::i18n::t("Intelligente Hervorhebung"), crate::i18n::t("Ein markiertes Wort leuchtet überall im Dokument auf"), |s| s.smart_highlight, |s, v| s.smart_highlight = v));
    g.add(&switch(ed, crate::i18n::t("… Groß-/Kleinschreibung beachten"), "", |s| s.smart_case, |s, v| s.smart_case = v));
    g.add(&switch(ed, crate::i18n::t("… nur ganze Wörter"), "", |s| s.smart_word, |s, v| s.smart_word = v));
    g
}

/// The page „Dateien“: new document, default folder, recent files, backup,
/// internet search.
pub fn files_page(ed: &Rc<Editor>) -> adw::PreferencesPage {
    let s = ed.settings.borrow().clone();
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Dateien")).icon_name("folder-documents-symbolic").name("files").build();

    let newdoc = adw::PreferencesGroup::builder().title(crate::i18n::t("Neues Dokument")).build();
    newdoc.add(&combo(crate::i18n::t("Zeilenende"), "", &["LF (Linux, macOS)", "CRLF (Windows)", "CR (altes macOS)"], s.new_eol.min(2), |ed, v| ed.settings.borrow_mut().new_eol = v, ed));
    // (ISO-8859-1 is read as Windows-1252 everywhere – the WHATWG rule)
    const ENCS: [&str; 4] = ["UTF-8", "UTF-8-BOM", "windows-1252", "ISO-8859-15"];
    let enc_sel = ENCS.iter().position(|e| *e == s.new_encoding).unwrap_or(0) as u32;
    newdoc.add(&combo(crate::i18n::t("Kodierung"), "", &ENCS, enc_sel, |ed, v| ed.settings.borrow_mut().new_encoding = ENCS[v as usize].to_string(), ed));
    let lm = crate::udl::manager();
    let mut ids: Vec<(String, String)> = lm.language_ids().iter().filter_map(|id| lm.language(id).map(|l| (l.name().to_string(), id.to_string()))).filter(|(_, id)| !id.starts_with("def")).collect();
    ids.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    let mut names = vec![crate::i18n::t("Normaler Text").to_string()];
    names.extend(ids.iter().map(|(n, _)| n.clone()));
    let lang_sel = ids.iter().position(|(_, id)| *id == s.new_language).map(|i| i as u32 + 1).unwrap_or(0);
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let ids2 = ids.clone();
    newdoc.add(&combo(crate::i18n::t("Sprache"), "", &name_refs, lang_sel, move |ed, v| ed.settings.borrow_mut().new_language = if v == 0 { String::new() } else { ids2[v as usize - 1].1.clone() }, ed));
    page.add(&newdoc);

    let dirs = adw::PreferencesGroup::builder().title(crate::i18n::t("Standardordner für Öffnen und Speichern")).build();
    dirs.add(&combo(crate::i18n::t("Ordner"), "", &[crate::i18n::t("Folgt dem aktuellen Dokument"), crate::i18n::t("Fester Ordner"), crate::i18n::t("Zuletzt verwendeter Ordner")], s.dir_mode.min(2), |ed, v| ed.settings.borrow_mut().dir_mode = v, ed));
    dirs.add(&entry(
        ed,
        crate::i18n::t("Fester Ordner"),
        &s.dir_fixed,
        |t| if t.is_empty() || std::path::Path::new(t).is_dir() { Ok(()) } else { Err(crate::i18n::t("Diesen Ordner gibt es nicht").into()) },
        |s, v| s.dir_fixed = v,
    ));
    page.add(&dirs);

    // Issue #7: the limit of the question about very long lines
    let long = adw::PreferencesGroup::builder().title(crate::i18n::t("Sehr lange Zeilen")).build();
    let ll = adw::SpinRow::with_range(0.0, 1_048_576.0, 256.0);
    ll.set_title(crate::i18n::t("Nachfragen ab einer Zeilenlänge von (KB)"));
    ll.set_subtitle(crate::i18n::t("Beim Öffnen: eingeschränkt (schreibgeschützt, ohne Umbruch), als Hex oder normal. 0: nie fragen"));
    ll.set_value(s.long_line_warn_kb as f64);
    let w = Rc::downgrade(ed);
    ll.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().long_line_warn_kb = r.value() as u32;
            ed.settings.borrow().save();
        }
    });
    long.add(&ll);
    page.add(&long);

    let recent = adw::PreferencesGroup::builder().title(crate::i18n::t("Zuletzt geöffnet")).build();
    let n = adw::SpinRow::with_range(0.0, 30.0, 1.0);
    n.set_title(crate::i18n::t("Einträge (0–30)"));
    n.set_value(s.recent_max as f64);
    let w = Rc::downgrade(ed);
    n.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            let m = r.value() as u32;
            ed.settings.borrow_mut().recent_max = m;
            ed.settings.borrow_mut().recent.truncate(m as usize);
            ed.update_recent_menu();
            ed.apply_settings_to_all();
        }
    });
    recent.add(&n);
    let full = switch(ed, crate::i18n::t("Vollständigen Pfad anzeigen"), "", |s| s.recent_full_path, |s, v| s.recent_full_path = v);
    let w = Rc::downgrade(ed);
    full.connect_active_notify(move |_| {
        if let Some(ed) = w.upgrade() {
            ed.update_recent_menu();
        }
    });
    recent.add(&full);
    page.add(&recent);

    let bk = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Sicherung beim Speichern"))
        .description(crate::i18n::t("Vor dem Überschreiben wird der bisherige Inhalt der Datei gesichert. Einfach: „datei.bak“ daneben (ist der Ordner schreibgeschützt, im Sicherungsordner). Ausführlich: eine Kopie mit Datum und Uhrzeit im Sicherungsordner, der Pfad der Datei darunter nachgebildet. Gelingt die Sicherung nicht, fragt Kladde++ vor dem Speichern."))
        .build();
    bk.add(&combo(crate::i18n::t("Sicherung"), "", &[crate::i18n::t("Aus"), crate::i18n::t("Einfach (.bak)"), crate::i18n::t("Ausführlich (mit Zeitstempel)")], s.backup_mode.min(2), |ed, v| ed.settings.borrow_mut().backup_mode = v, ed));
    bk.add(&entry(
        ed,
        crate::i18n::t("Sicherungsordner (leer: Standard)"),
        &s.backup_dir,
        |t| if t.is_empty() || std::path::Path::new(t).is_absolute() { Ok(()) } else { Err(crate::i18n::t("Bitte einen vollständigen Pfad angeben").into()) },
        |s, v| s.backup_dir = v,
    ));
    let keep = adw::SpinRow::with_range(1.0, 1000.0, 1.0);
    keep.set_title(crate::i18n::t("Kopien je Datei behalten (ausführlich)"));
    keep.set_value(s.backup_keep as f64);
    let w = Rc::downgrade(ed);
    keep.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().backup_keep = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    bk.add(&keep);
    let days = adw::SpinRow::with_range(0.0, 3650.0, 1.0);
    days.set_title(crate::i18n::t("Kopien löschen nach … Tagen (0: nie)"));
    days.set_value(s.backup_days as f64);
    let w = Rc::downgrade(ed);
    days.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().backup_days = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    bk.add(&days);
    page.add(&bk);

    let web = adw::PreferencesGroup::builder().title(crate::i18n::t("Im Internet suchen")).build();
    let mut engines: Vec<&str> = crate::links::ENGINES.iter().map(|(n, _)| *n).collect();
    engines.push(crate::i18n::t("Eigene Adresse"));
    let sel = crate::links::ENGINES.iter().position(|(_, u)| *u == s.search_engine).unwrap_or(crate::links::ENGINES.len()) as u32;
    web.add(&combo(crate::i18n::t("Suchmaschine"), "", &engines, sel, |ed, v| {
        if let Some((_, u)) = crate::links::ENGINES.get(v as usize) {
            ed.settings.borrow_mut().search_engine = u.to_string();
        }
    }, ed));
    web.add(&entry(
        ed,
        crate::i18n::t("Eigene Adresse (https://…%s…)"),
        &s.search_engine,
        |t| if crate::links::search_url(t, "x").is_some() { Ok(()) } else { Err(crate::i18n::t("Die Adresse muss mit https:// beginnen und %s enthalten").into()) },
        |s, v| s.search_engine = v,
    ));
    page.add(&web);
    page
}

/// (checks) the backup folder in use.
#[allow(dead_code)]
pub fn backup_dir(s: &Settings) -> PathBuf {
    crate::backup::Config::from_settings(s).dir
}

/// Runs `f` once the main loop is idle (keeps the call sites short).
#[allow(dead_code)]
pub fn later(f: impl FnOnce() + 'static) {
    glib::idle_add_local_once(f);
}
