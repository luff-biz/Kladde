// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H: the style configurator (like Notepad++'s „Style Configurator“) –
//! for every colour scheme and every language all its style classes, the
//! global styles (GtkSourceView's and Kladde++'s own: smart highlight, marks,
//! bookmarks, change history, guides …), foreground/background, bold,
//! italic, underline and size per style, "Globale Vordergrund-/Hintergrund-
//! farbe verwenden", copying a scheme as one of its own, resetting, further
//! file extensions per language. Before Paket H, "Farbschema anpassen":
//! for the colour scheme
//! in use the important style classes – default text, comment, keyword,
//! string, number, operator, type, function, preprocessor, selection, current
//! line, line numbers, bracket match, search match, style marks 1–5 and the
//! comparison colours – get their own foreground/background/bold/italic/
//! underline. The change shows at once (all open tabs and a preview); it is
//! stored as a GtkSourceView scheme of its own in the user folder
//! ("<Name> (angepasst)", `parent-scheme` = the original, only the changed
//! styles). Light and dark schemes are customised separately (the one in use
//! now). "Zurücksetzen" removes the customisation. A Notepad++ theme
//! (stylers.model.xml) can be imported with the existing converter.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::editor::Editor;

/// Paket H: the global styles (like Notepad++'s "Global Styles"): GtkSourceView's
/// and Kladde++'s own colours. (style id, label)
pub const GLOBAL: &[(&str, &str)] = &[
    ("text", "Standard"),
    ("selection", "Auswahl"),
    ("current-line", "Aktuelle Zeile"),
    ("current-line-number", "Aktuelle Zeilennummer"),
    ("line-numbers", "Zeilennummern und Faltrand"),
    ("right-margin", "Randlinie"),
    ("draw-spaces", "Leerzeichen-Symbole"),
    ("kladde:guides", "Einrückungslinien"),
    ("bracket-match", "Klammern"),
    ("bracket-mismatch", "Klammer ohne Gegenstück"),
    ("search-match", "Suchtreffer"),
    ("kladde:smart", "Smart Highlight"),
    ("kladde:find-mark", "Suchmarkierung"),
    ("kladde:mark1", "Stil-Markierung 1"),
    ("kladde:mark2", "Stil-Markierung 2"),
    ("kladde:mark3", "Stil-Markierung 3"),
    ("kladde:mark4", "Stil-Markierung 4"),
    ("kladde:mark5", "Stil-Markierung 5"),
    ("kladde:bookmark", "Lesezeichen"),
    ("kladde:change-modified", "Änderungsverlauf: geändert"),
    ("kladde:change-saved", "Änderungsverlauf: gespeichert"),
    ("kladde:change-reverted-modified", "Änderungsverlauf: zurück auf geändert"),
    ("kladde:change-reverted-origin", "Änderungsverlauf: zurück auf Original"),
    ("kladde:cmp-add", "Vergleich: hinzugefügt"),
    ("kladde:cmp-del", "Vergleich: entfernt"),
    ("kladde:cmp-chg", "Vergleich: geändert"),
    ("kladde:cmp-word", "Vergleich: geänderte Wörter"),
    ("def:comment", "Kommentar (alle Sprachen)"),
    ("def:keyword", "Schlüsselwort (alle Sprachen)"),
    ("def:string", "Zeichenkette (alle Sprachen)"),
    ("def:number", "Zahl (alle Sprachen)"),
    ("def:operator", "Operator (alle Sprachen)"),
    ("def:type", "Typ (alle Sprachen)"),
    ("def:function", "Funktion (alle Sprachen)"),
    ("def:preprocessor", "Präprozessor (alle Sprachen)"),
];

/// (the older name, still used by checks of round 19)
#[allow(dead_code)]
pub const STYLES: &[(&str, &str)] = GLOBAL;

/// One style's own values (None: as in the original scheme).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attr {
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// Paket H: the size relative to the font (GtkSourceView's "scale")
    pub scale: Option<f64>,
}

impl Attr {
    pub fn is_empty(&self) -> bool {
        *self == Attr::default()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The custom scheme's id for an original.
pub fn custom_id(base: &str) -> String {
    // round 31 (Korrekturrunde L, 5): only letters, digits, "-" and "_" – any
    // other sign as its code (an id with "../" can't leave the style folder);
    // the ids customised so far stay the same
    let mut clean = String::new();
    for c in base.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            clean.push(c);
        } else {
            clean.push_str(&format!("-{:x}", c as u32));
        }
    }
    format!("{clean}-kladde-angepasst")
}

/// Round 31 (5): the file of scheme `id` – always inside the style folder.
pub fn scheme_file(id: &str) -> Result<PathBuf, String> {
    let dir = user_dir();
    let ok = !id.is_empty() && id.len() <= 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let p = dir.join(format!("{id}.xml"));
    // (checked again after joining: the parent is the style folder itself).
    // Issue #38: only the name is the person's – a ".." in the style folder's own
    // path (XDG_DATA_HOME) made every name "invalid"
    if !ok || p.parent() != Some(dir.as_path()) {
        return Err(crate::tr!("Ungültiger Name eines Farbschemas: „{id}“"));
    }
    Ok(p)
}

/// The scheme XML: only the changed styles, everything else from `parent`.
pub fn scheme_xml(id: &str, name: &str, parent: &str, styles: &BTreeMap<String, Attr>) -> String {
    scheme_xml_full(id, name, Some(parent), styles, &[], None, None)
}

/// Paket H: the scheme XML with "Globale Vordergrund-/Hintergrundfarbe
/// verwenden": every style of `all_ids` without its own colour gets the
/// global one (`gfg`, `gbg`).
pub fn scheme_xml_full(id: &str, name: &str, parent: Option<&str>, styles: &BTreeMap<String, Attr>, all_ids: &[String], gfg: Option<&str>, gbg: Option<&str>) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let parent = parent.map(|p| format!(" parent-scheme=\"{}\"", esc(p))).unwrap_or_default();
    out.push_str(&format!(
        "<style-scheme id=\"{}\" name=\"{}\" version=\"1.0\"{parent}>\n  <author>Kladde++</author>\n  <description>Angepasst in Kladde++ (Stil-Konfigurator)</description>\n",
        esc(id),
        esc(name),
    ));
    let mut all: BTreeMap<String, Attr> = styles.clone();
    if gfg.is_some() || gbg.is_some() {
        for sid in all_ids {
            // (the selection and marks keep their own colours)
            if sid.starts_with("kladde:") || matches!(sid.as_str(), "selection" | "selection-unfocused" | "search-match" | "current-line" | "bracket-match" | "bracket-mismatch") {
                continue;
            }
            let e = all.entry(sid.clone()).or_default();
            if e.fg.is_none() {
                e.fg = gfg.map(String::from);
            }
            if e.bg.is_none() {
                e.bg = gbg.map(String::from);
            }
        }
    }
    for (style, a) in &all {
        if a.is_empty() {
            continue;
        }
        let mut attrs = format!("name=\"{}\"", esc(style));
        if let Some(c) = &a.fg {
            attrs.push_str(&format!(" foreground=\"{}\"", esc(c)));
        }
        if let Some(c) = &a.bg {
            attrs.push_str(&format!(" background=\"{}\"", esc(c)));
        }
        for (k, v) in [("bold", a.bold), ("italic", a.italic)] {
            if let Some(v) = v {
                attrs.push_str(&format!(" {k}=\"{v}\""));
            }
        }
        if let Some(u) = a.underline {
            attrs.push_str(&format!(" underline=\"{}\"", if u { "single" } else { "none" }));
        }
        if let Some(sc) = a.scale.filter(|s| (0.3..=4.0).contains(s)) {
            attrs.push_str(&format!(" scale=\"{sc:.2}\""));
        }
        out.push_str(&format!("  <style {attrs}/>\n"));
    }
    out.push_str("</style-scheme>\n");
    out
}

/// Where Kladde++ keeps schemes of the person (customised, imported).
pub fn user_dir() -> PathBuf {
    glib::user_data_dir().join("kladde").join("styles")
}

/// Adds the user folder to the scheme search path (once, at start).
pub fn install_user_dir() {
    // write-check(empty-dir): the folder of the own schemes; store() and the others write into it
    let d = user_dir();
    let _ = std::fs::create_dir_all(&d);
    let sm = sourceview5::StyleSchemeManager::default();
    let p = d.to_string_lossy().to_string();
    if !sm.search_path().iter().any(|x| x.as_str() == p) {
        sm.append_search_path(&p);
    }
}

/// The scheme a tab uses now without customisation (the chosen one, or Kladde++
/// Klassisch light/dark).
pub fn base_scheme(ed: &Editor) -> String {
    let dark = adw::StyleManager::default().is_dark();
    let chosen = ed.settings.borrow().scheme.clone();
    let sm = sourceview5::StyleSchemeManager::default();
    if !chosen.is_empty() && sm.scheme(&chosen).is_some() {
        return chosen;
    }
    if dark { "kladde-classic-dark" } else { "kladde-classic" }.to_string()
}

/// The customised scheme for `base`, if there is one (its file exists).
pub fn customised(ed: &Editor, base: &str) -> Option<String> {
    let id = ed.settings.borrow().custom_schemes.get(base).cloned()?;
    sourceview5::StyleSchemeManager::default().scheme(&id).map(|_| id)
}

/// The values of a customisation (from the settings).
pub fn load_styles(ed: &Editor, base: &str) -> BTreeMap<String, Attr> {
    ed.settings.borrow().custom_styles.get(base).cloned().unwrap_or_default().into_iter().map(|(k, v)| (k, from_saved(&v))).collect()
}

fn to_saved(a: &Attr) -> crate::settings::SavedStyle {
    crate::settings::SavedStyle { fg: a.fg.clone(), bg: a.bg.clone(), bold: a.bold, italic: a.italic, underline: a.underline, scale: a.scale }
}
fn from_saved(s: &crate::settings::SavedStyle) -> Attr {
    Attr { fg: s.fg.clone(), bg: s.bg.clone(), bold: s.bold, italic: s.italic, underline: s.underline, scale: s.scale }
}

/// The colour of the default text of `scheme` (foreground, background).
fn text_colours(scheme: &sourceview5::StyleScheme) -> (Option<String>, Option<String>) {
    let st = scheme.style("text");
    let get = |p: &str| st.as_ref().and_then(|s| s.property::<Option<String>>(p)).and_then(|c| gdk::RGBA::parse(c.as_str()).ok()).map(|c| rgba_hex(&c));
    (get("foreground"), get("background"))
}

/// Writes and activates the customisation of `base` (empty: removes it).
pub fn store(ed: &Rc<Editor>, base: &str, styles: &BTreeMap<String, Attr>) -> Result<(), String> {
    if let Some(why) = crate::fileio::config_writes_blocked() {
        return Err(why.to_string());
    }
    let sm = sourceview5::StyleSchemeManager::default();
    let id = custom_id(base);
    let path = scheme_file(&id)?;
    let used: BTreeMap<String, Attr> = styles.iter().filter(|(_, a)| !a.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
    let (gf, gb) = ed.settings.borrow().custom_global.get(base).copied().unwrap_or((false, false));
    if used.is_empty() && !gf && !gb {
        let _ = std::fs::remove_file(&path);
        let mut s = ed.settings.borrow_mut();
        s.custom_schemes.remove(base);
        s.custom_styles.remove(base);
    } else {
        let parent = sm.scheme(base);
        let name = crate::tr!("{} (angepasst)", crate::theme_ui::scheme_name(&sm, base));
        // "Globale Farbe verwenden": the default colours (own or the scheme's) for every style
        let (tfg, tbg) = parent.as_ref().map(text_colours).unwrap_or((None, None));
        let gfg = gf.then(|| used.get("text").and_then(|a| a.fg.clone()).or(tfg.clone())).flatten();
        let gbg = gb.then(|| used.get("text").and_then(|a| a.bg.clone()).or(tbg.clone())).flatten();
        let mut ids: Vec<String> = parent.as_ref().map(scheme_style_ids).unwrap_or_default();
        if gf || gb {
            // the language styles too (they may have colours of their own in the scheme)
            let lm = crate::udl::manager();
            for l in lm.language_ids() {
                if let Some(lang) = lm.language(&l) {
                    ids.extend(lang.style_ids().iter().map(|x| x.to_string()));
                }
            }
            ids.sort();
            ids.dedup();
        }
        std::fs::create_dir_all(user_dir()).map_err(|e| e.to_string())?;
        crate::textio::atomic_write_config(&path, scheme_xml_full(&id, &name, Some(base), &used, &ids, gfg.as_deref(), gbg.as_deref()).as_bytes(), false).map_err(|e| e.to_string())?;
        let mut s = ed.settings.borrow_mut();
        s.custom_schemes.insert(base.to_string(), id);
        s.custom_styles.insert(base.to_string(), used.iter().map(|(k, v)| (k.clone(), to_saved(v))).collect());
    }
    if !ed.screenshot_mode {
        ed.settings.borrow().save();
    }
    sm.force_rescan();
    ed.apply_scheme();
    Ok(())
}

/// „Als eigenes Schema kopieren“: the effective colours of `base` (with its
/// customisation) as a scheme of its own with `name`; it is chosen. Ok(id).
pub fn copy_scheme(ed: &Rc<Editor>, base: &str, name: &str) -> Result<String, String> {
    let slug: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>().trim_matches('-').chars().take(40).collect();
    if slug.is_empty() {
        return Err(crate::i18n::t("Der Name braucht Buchstaben oder Ziffern.").into());
    }
    if let Some(why) = crate::fileio::config_writes_blocked() {
        return Err(why.to_string());
    }
    // round 31 (8): a name of the same letters as an existing copy gets an id
    // of its own ("-2", "-3" …) – the other copy is never overwritten
    let sm0 = sourceview5::StyleSchemeManager::default();
    let first = format!("kladde-user-{slug}");
    let id = (1..1000)
        .map(|k| if k == 1 { first.clone() } else { format!("{first}-{k}") })
        .find(|id| !user_dir().join(format!("{id}.xml")).exists() && sm0.scheme(id).is_none())
        .ok_or_else(|| crate::i18n::t("Zu viele Schemata dieses Namens.").to_string())?;
    let path = scheme_file(&id)?;
    let styles = load_styles(ed, base);
    std::fs::create_dir_all(user_dir()).map_err(|e| e.to_string())?;
    crate::textio::atomic_write_config(&path, scheme_xml_full(&id, name, Some(base), &styles, &[], None, None).as_bytes(), false).map_err(|e| e.to_string())?;
    let sm = sourceview5::StyleSchemeManager::default();
    sm.force_rescan();
    if sm.scheme(&id).is_none() {
        return Err(crate::i18n::t("Das Schema ließ sich nicht laden.").into());
    }
    ed.settings.borrow_mut().scheme = id.clone();
    if !ed.screenshot_mode {
        ed.settings.borrow().save();
    }
    ed.apply_scheme();
    Ok(id)
}

/// The style ids a scheme defines (its file and its parents' files).
pub fn scheme_style_ids(scheme: &sourceview5::StyleScheme) -> Vec<String> {
    let sm = sourceview5::StyleSchemeManager::default();
    let mut out: Vec<String> = Vec::new();
    let mut cur = Some(scheme.clone());
    for _ in 0..8 {
        let Some(s) = cur.take() else { break };
        let Some(xml) = s.filename().and_then(|f| std::fs::read_to_string(f.as_str()).ok()) else { break };
        let Ok(root) = crate::xmlmini::parse(&xml) else { break };
        for st in root.all("style") {
            if let Some(n) = st.attr("name") {
                out.push(n.to_string());
            }
        }
        cur = root.attr("parent-scheme").and_then(|p| sm.scheme(p));
    }
    out.sort();
    out.dedup();
    out
}

fn rgba_hex(c: &gdk::RGBA) -> String {
    format!("#{:02x}{:02x}{:02x}", (c.red() * 255.0).round() as u8, (c.green() * 255.0).round() as u8, (c.blue() * 255.0).round() as u8)
}

/// The colour a style has in `scheme` (foreground or background).
pub fn style_colour(scheme: &sourceview5::StyleScheme, style: &str, background: bool) -> Option<gdk::RGBA> {
    let st = scheme.style(style)?;
    let c = if background { st.background() } else { st.foreground() }?;
    gdk::RGBA::parse(c.as_str()).ok()
}

/// The colour a language style shows with (its own, else its fallback chain).
fn effective(scheme: &sourceview5::StyleScheme, lang: Option<&sourceview5::Language>, style: &str, background: bool) -> Option<gdk::RGBA> {
    let mut s = style.to_string();
    for _ in 0..8 {
        if let Some(c) = style_colour(scheme, &s, background) {
            return Some(c);
        }
        match lang.and_then(|l| l.style_fallback(&s)) {
            Some(f) => s = f.to_string(),
            None => break,
        }
    }
    None
}

/// Paket H: extra file extensions per language (Einstellungen → Stile).
pub fn language_for_ext(ed: &Editor, file_name: &str) -> Option<String> {
    let ext = file_name.rsplit_once('.')?.1.to_lowercase();
    ed.settings.borrow().lang_exts.iter().find(|(_, v)| v.iter().any(|e| e.to_lowercase() == ext)).map(|(k, _)| k.clone())
}

const SAMPLE: &str = "// Vorschau der Farben\n#include <stdio.h>\nfn main() {\n    let zahl: u32 = 42; /* Block */\n    let text = \"Hallo\";\n    if zahl > 7 { println!(\"{text}\"); }\n}\n";

/// The rows of one style (colours, bold/italic/underline, size).
fn style_rows(row: &adw::ExpanderRow, id: &str, current: &Attr, shown: (Option<gdk::RGBA>, Option<gdk::RGBA>), styles: &Rc<RefCell<BTreeMap<String, Attr>>>, apply: &Rc<dyn Fn()>) {
    for background in [false, true] {
        let own = if background { current.bg.clone() } else { current.fg.clone() };
        let initial = own
            .as_deref()
            .and_then(|c| gdk::RGBA::parse(c).ok())
            .or(if background { shown.1 } else { shown.0 })
            .unwrap_or_else(|| if background { gdk::RGBA::WHITE } else { gdk::RGBA::BLACK });
        let btn = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::builder().with_alpha(false).build()));
        btn.set_rgba(&initial);
        btn.set_valign(gtk::Align::Center);
        let sw = adw::SwitchRow::builder().title(if background { crate::i18n::t("Eigener Hintergrund") } else { crate::i18n::t("Eigene Schriftfarbe") }).active(own.is_some()).build();
        sw.add_suffix(&btn);
        let (styles2, apply2, id2, btn2) = (styles.clone(), apply.clone(), id.to_string(), btn.clone());
        let set = Rc::new(move |on: bool| {
            {
                let mut st = styles2.borrow_mut();
                let e = st.entry(id2.clone()).or_default();
                let v = on.then(|| rgba_hex(&btn2.rgba()));
                if background {
                    e.bg = v;
                } else {
                    e.fg = v;
                }
            }
            apply2();
        });
        let s2 = set.clone();
        sw.connect_active_notify(move |r| s2(r.is_active()));
        let (s3, sw2) = (set.clone(), sw.clone());
        btn.connect_rgba_notify(move |_| {
            if sw2.is_active() {
                s3(true);
            } else {
                sw2.set_active(true);
            }
        });
        row.add_row(&sw);
    }
    for (k, title) in [("bold", crate::i18n::t("Fett")), ("italic", crate::i18n::t("Kursiv")), ("underline", crate::i18n::t("Unterstrichen"))] {
        let cur = match k {
            "bold" => current.bold,
            "italic" => current.italic,
            _ => current.underline,
        };
        let combo = adw::ComboRow::builder()
            .title(title)
            .model(&gtk::StringList::new(&[crate::i18n::t("wie im Schema"), crate::i18n::t("ja"), crate::i18n::t("nein")]))
            .selected(match cur {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            })
            .build();
        let (styles2, apply2, id2) = (styles.clone(), apply.clone(), id.to_string());
        combo.connect_selected_notify(move |c| {
            {
                let mut st = styles2.borrow_mut();
                let e = st.entry(id2.clone()).or_default();
                let v = match c.selected() {
                    1 => Some(true),
                    2 => Some(false),
                    _ => None,
                };
                match k {
                    "bold" => e.bold = v,
                    "italic" => e.italic = v,
                    _ => e.underline = v,
                }
            }
            apply2();
        });
        row.add_row(&combo);
    }
    // the size (the font itself is the editor's: GtkSourceView schemes have no font family)
    let size = adw::SpinRow::with_range(0.0, 300.0, 10.0);
    size.set_title(crate::i18n::t("Größe in % (0: wie die Schrift)"));
    size.set_value(current.scale.map(|s| s * 100.0).unwrap_or(0.0));
    let (styles2, apply2, id2) = (styles.clone(), apply.clone(), id.to_string());
    size.connect_value_notify(move |r| {
        {
            let mut st = styles2.borrow_mut();
            let e = st.entry(id2.clone()).or_default();
            e.scale = (r.value() >= 30.0).then(|| r.value() / 100.0);
        }
        apply2();
    });
    row.add_row(&size);
}

thread_local! {
    /// (checks) the style ids the open dialog lists now
    static LISTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// (checks) the style ids the dialog lists for the language chosen.
#[allow(dead_code)]
pub fn listed() -> Vec<String> {
    LISTED.with(|l| l.borrow().clone())
}

/// The ids of a language's styles (all of them) with their names.
pub fn language_styles(lang: &sourceview5::Language) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = lang.style_ids().iter().map(|id| (id.to_string(), lang.style_name(id).map(|n| n.to_string()).unwrap_or_else(|| id.to_string()))).collect();
    v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    v
}

/// The dialog "Stil-Konfigurator" (Einstellungen → Stile).
pub fn dialog(ed: &Rc<Editor>) {
    dialog_for(ed, None);
}

/// The dialog, with a language chosen (`lang`: GtkSourceView id; None: the global styles).
pub fn dialog_for(ed: &Rc<Editor>, lang: Option<String>) {
    let base = base_scheme(ed);
    let sm = sourceview5::StyleSchemeManager::default();
    let base_name = crate::theme_ui::scheme_name(&sm, &base);
    let styles = Rc::new(RefCell::new(load_styles(ed, &base)));
    let original = styles.borrow().clone();
    let original_global = ed.settings.borrow().custom_global.get(&base).copied();
    let lm = crate::udl::manager();
    let language = lang.as_deref().and_then(|l| lm.language(l));

    // preview: a small editor with the current scheme (and the language chosen)
    let pbuf = sourceview5::Buffer::new(None);
    pbuf.set_text(SAMPLE);
    pbuf.set_language(language.as_ref().or(lm.language("rust").as_ref()));
    let preview = sourceview5::View::with_buffer(&pbuf);
    preview.set_monospace(true);
    preview.set_editable(false);
    preview.set_show_line_numbers(true);
    preview.set_highlight_current_line(true);
    let update_preview = {
        let (w, pbuf) = (Rc::downgrade(ed), pbuf.clone());
        move || {
            if let Some(ed) = w.upgrade() {
                let base = base_scheme(&ed);
                let id = customised(&ed, &base).unwrap_or(base);
                pbuf.set_style_scheme(sourceview5::StyleSchemeManager::default().scheme(&id).as_ref());
            }
        }
    };
    update_preview();
    let apply: Rc<dyn Fn()> = {
        let (w, styles, base, up) = (Rc::downgrade(ed), styles.clone(), base.clone(), update_preview.clone());
        Rc::new(move || {
            if let Some(ed) = w.upgrade() {
                if let Err(e) = store(&ed, &base, &styles.borrow()) {
                    ed.toast(&crate::tr!("Nicht gespeichert: {e}"));
                }
                up();
            }
        })
    };

    // which styles: a language's, or the global ones
    let page = adw::PreferencesPage::new();
    let scheme_now = sm.scheme(&base);
    let group = adw::PreferencesGroup::builder()
        .title(glib::markup_escape_text(&match &language {
            Some(l) => crate::tr!("Schema: {base_name} · Sprache: {}", l.name()),
            None => crate::tr!("Schema: {base_name} · Globale Stile"),
        }).as_str())
        .description(crate::i18n::t("Leere Felder: wie im Original-Schema. Dunkles und helles Schema werden getrennt angepasst (gerade aktiv: das, was die Tabs zeigen)."))
        .build();
    let list: Vec<(String, String)> = match &language {
        Some(l) => language_styles(l),
        None => GLOBAL.iter().map(|(a, b)| (a.to_string(), crate::i18n::t_owned(b))).collect(),
    };
    LISTED.with(|x| *x.borrow_mut() = list.iter().map(|(a, _)| a.clone()).collect());
    if language.is_none() {
        // "Globale Vordergrund-/Hintergrundfarbe verwenden"
        let (gf, gb) = original_global.unwrap_or((false, false));
        for (fg, title) in [(true, crate::i18n::t("Globale Vordergrundfarbe verwenden")), (false, crate::i18n::t("Globale Hintergrundfarbe verwenden"))] {
            let r = adw::SwitchRow::builder().title(title).subtitle(crate::i18n::t("Alle Stile zeigen die Farbe von „Standard“")).active(if fg { gf } else { gb }).build();
            let (w, base2, apply2) = (Rc::downgrade(ed), base.clone(), apply.clone());
            r.connect_active_notify(move |r| {
                if let Some(ed) = w.upgrade() {
                    let mut s = ed.settings.borrow_mut();
                    let e = s.custom_global.entry(base2.clone()).or_insert((false, false));
                    if fg {
                        e.0 = r.is_active();
                    } else {
                        e.1 = r.is_active();
                    }
                    if *e == (false, false) {
                        s.custom_global.remove(&base2);
                    }
                }
                apply2();
            });
            group.add(&r);
        }
    } else if let Some(l) = &language {
        // further file extensions of the language
        let id = l.id().to_string();
        let cur = ed.settings.borrow().lang_exts.get(&id).cloned().unwrap_or_default().join(" ");
        let r = adw::EntryRow::builder().title(crate::i18n::t("Zusätzliche Dateiendungen (mit Leerzeichen getrennt)")).text(cur.as_str()).build();
        let w = Rc::downgrade(ed);
        r.connect_changed(move |r| {
            if let Some(ed) = w.upgrade() {
                let v: Vec<String> = r.text().split_whitespace().map(|x| x.trim_start_matches("*.").trim_start_matches('.').to_lowercase()).filter(|x| !x.is_empty() && x.len() <= 32 && x.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+'))).take(50).collect();
                let mut s = ed.settings.borrow_mut();
                if v.is_empty() {
                    s.lang_exts.remove(&id);
                } else {
                    s.lang_exts.insert(id.clone(), v);
                }
            }
        });
        group.add(&r);
    }
    for (id, label) in &list {
        let a = styles.borrow().get(id).cloned().unwrap_or_default();
        let row = adw::ExpanderRow::builder().title(glib::markup_escape_text(label).as_str()).subtitle(glib::markup_escape_text(id).as_str()).build();
        let shown = scheme_now.as_ref().map(|s| (effective(s, language.as_ref(), id, false), effective(s, language.as_ref(), id, true))).unwrap_or((None, None));
        style_rows(&row, id, &a, shown, &styles, &apply);
        group.add(&row);
    }
    page.add(&group);

    // the header: scheme and language
    let ids: Vec<String> = {
        let mut v: Vec<String> = sm.scheme_ids().iter().map(|s| s.to_string()).filter(|s| !s.ends_with("-kladde-angepasst") && !s.contains("-udl-") && !s.ends_with("-kladde-print")).collect();
        v.sort();
        v
    };
    let names: Vec<String> = ids.iter().map(|i| crate::theme_ui::scheme_name(&sm, i)).collect();
    let nrefs: Vec<&str> = names.iter().map(String::as_str).collect();
    let scheme_dd = gtk::DropDown::from_strings(&nrefs);
    scheme_dd.set_enable_search(true);
    scheme_dd.set_expression(Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), None::<gtk::Expression>, "string")));
    if let Some(i) = ids.iter().position(|i| *i == base) {
        scheme_dd.set_selected(i as u32);
    }
    scheme_dd.set_tooltip_text(Some(crate::i18n::t("Farbschema")));
    scheme_dd.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Farbschema"))]);
    let mut langs: Vec<(String, String)> = lm.language_ids().iter().filter_map(|i| lm.language(i).filter(|l| !l.is_hidden()).map(|l| (i.to_string(), l.name().to_string()))).collect();
    langs.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    let mut lnames = vec![crate::i18n::t("Globale Stile").to_string()];
    lnames.extend(langs.iter().map(|(_, n)| n.clone()));
    let lrefs: Vec<&str> = lnames.iter().map(String::as_str).collect();
    let lang_dd = gtk::DropDown::from_strings(&lrefs);
    lang_dd.set_enable_search(true);
    lang_dd.set_expression(Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), None::<gtk::Expression>, "string")));
    if let Some(l) = &lang {
        if let Some(i) = langs.iter().position(|(id, _)| id == l) {
            lang_dd.set_selected(i as u32 + 1);
        }
    }
    lang_dd.set_tooltip_text(Some(crate::i18n::t("Sprache")));
    lang_dd.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Sprache"))]);

    let content = gtk::Paned::builder().orientation(gtk::Orientation::Vertical).position(170).build();
    let pscroll = gtk::ScrolledWindow::builder().child(&preview).min_content_height(150).build();
    content.set_start_child(Some(&pscroll));
    content.set_end_child(Some(&page));
    let reset = gtk::Button::builder().label(crate::i18n::t("Zurücksetzen")).css_classes(["destructive-action"]).build();
    let copy = gtk::Button::builder().label(crate::i18n::t("Als eigenes Schema kopieren …")).build();
    let import = gtk::Button::builder().label(crate::i18n::t("Notepad++-Theme importieren …")).build();
    let cancel = gtk::Button::with_label(crate::i18n::t("Abbrechen"));
    let done = gtk::Button::builder().label(crate::i18n::t("Fertig")).css_classes(["suggested-action"]).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&cancel);
    header.pack_end(&done);
    let pickers = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    pickers.append(&scheme_dd);
    pickers.append(&lang_dd);
    header.set_title_widget(Some(&pickers));
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bottom.set_margin_top(6);
    bottom.set_margin_bottom(6);
    bottom.set_margin_start(6);
    bottom.set_margin_end(6);
    bottom.append(&reset);
    bottom.append(&gtk::Box::builder().hexpand(true).build());
    bottom.append(&copy);
    bottom.append(&import);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&content));
    tv.add_bottom_bar(&bottom);
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Stil-Konfigurator")).content_width(720).content_height(760).child(&tv).build();
    {
        // another scheme: it becomes the scheme in use, the dialog opens for it
        let (w, d, ids2, lang2) = (Rc::downgrade(ed), dialog.clone(), ids.clone(), lang.clone());
        scheme_dd.connect_selected_notify(move |dd| {
            let (Some(ed), Some(id)) = (w.upgrade(), ids2.get(dd.selected() as usize)) else { return };
            ed.settings.borrow_mut().scheme = id.clone();
            ed.apply_scheme();
            d.close();
            dialog_for(&ed, lang2.clone());
        });
    }
    {
        let (w, d) = (Rc::downgrade(ed), dialog.clone());
        lang_dd.connect_selected_notify(move |dd| {
            let Some(ed) = w.upgrade() else { return };
            let l = (dd.selected() as usize).checked_sub(1).and_then(|i| langs.get(i)).map(|(id, _)| id.clone());
            d.close();
            dialog_for(&ed, l);
        });
    }
    {
        let d = dialog.clone();
        done.connect_clicked(move |_| {
            d.close();
        });
    }
    {
        // "Abbrechen": the customisation as it was before the dialog
        let (w, d, base) = (Rc::downgrade(ed), dialog.clone(), base.clone());
        cancel.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                match original_global {
                    Some(g) => ed.settings.borrow_mut().custom_global.insert(base.clone(), g),
                    None => ed.settings.borrow_mut().custom_global.remove(&base),
                };
                let _ = store(&ed, &base, &original);
            }
            d.close();
        });
    }
    {
        let (w, d, base) = (Rc::downgrade(ed), dialog.clone(), base.clone());
        reset.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                ed.settings.borrow_mut().custom_global.remove(&base);
                let _ = store(&ed, &base, &BTreeMap::new());
                ed.toast(crate::i18n::t("Farbschema zurückgesetzt"));
            }
            d.close();
        });
    }
    {
        let (w, d, base) = (Rc::downgrade(ed), dialog.clone(), base.clone());
        copy.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            let entry = gtk::Entry::builder().text(crate::tr!("{} (eigenes)", base_name).as_str()).activates_default(true).build();
            let ask = adw::AlertDialog::builder().heading(crate::i18n::t("Als eigenes Schema kopieren")).extra_child(&entry).build();
            ask.add_response("cancel", crate::i18n::t("_Abbrechen"));
            ask.add_response("ok", crate::i18n::t("_Kopieren"));
            ask.set_default_response(Some("ok"));
            let (ed2, d2, base2) = (ed.clone(), d.clone(), base.clone());
            ask.connect_response(None, move |_, r| {
                if r != "ok" {
                    return;
                }
                match copy_scheme(&ed2, &base2, entry.text().trim()) {
                    Ok(_) => {
                        ed2.toast(crate::i18n::t("Eigenes Schema angelegt und gewählt"));
                        d2.close();
                    }
                    Err(e) => ed2.show_error(crate::i18n::t("Stil-Konfigurator"), &e),
                }
            });
            ask.present(Some(&ed.window));
        });
    }
    {
        let (w, d) = (Rc::downgrade(ed), dialog.clone());
        import.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                d.close();
                import_dialog(&ed);
            }
        });
    }
    dialog.present(Some(&ed.window));
}

/// Imports a Notepad++ theme (stylers.model.xml or a theme file) as a scheme of the person.
pub fn import_dialog(ed: &Rc<Editor>) {
    let fd = gtk::FileDialog::builder().title(crate::i18n::t("Notepad++-Theme importieren")).modal(true).build();
    let w = Rc::downgrade(ed);
    fd.open(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
        glib::spawn_future_local(async move {
            let bytes = match crate::safeopen::inspect(&f).await {
                Ok(_) => crate::safeopen::read_capped(&f, 4 * 1024 * 1024, std::time::Duration::from_secs(10)).await,
                Err(r) => Err(r.message()),
            };
            let name = f.basename().map(|b| b.to_string_lossy().trim_end_matches(".xml").to_string()).unwrap_or_else(|| crate::i18n::t("Theme").into());
            let xml = match bytes.and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine Textdatei").to_string())) {
                Ok(x) => x,
                Err(e) => {
                    ed.show_error(crate::i18n::t("Theme nicht importiert"), &e);
                    return;
                }
            };
            import_asking(&ed, xml, name);
        });
    });
}

/// Imports; when a scheme of that name was imported before, asks first
/// (round 21: replace it, or keep both).
pub fn import_asking(ed: &Rc<Editor>, xml: String, name: String) {
    let done = |ed: &Rc<Editor>, r: Result<String, String>, name: &str| match r {
        Ok(id) => {
            ed.settings.borrow_mut().scheme = id;
            ed.apply_scheme();
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            ed.toast(&crate::tr!("Theme „{name}“ importiert und gewählt"));
        }
        Err(e) => ed.show_error(crate::i18n::t("Theme nicht importiert"), &e),
    };
    if !user_dir().join(format!("{}.xml", import_id(&name))).exists() {
        let r = import_xml(ed, &xml, &name);
        done(ed, r, &name);
        return;
    }
    let w = Rc::downgrade(ed);
    ed.choose(
        &crate::tr!("Theme „{name}“ gibt es schon"),
        crate::i18n::t("Ein Theme mit diesem Namen wurde bereits importiert. Soll es ersetzt werden, oder sollen beide bleiben?"),
        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("both", crate::i18n::t("_Beide behalten"), None), ("replace", crate::i18n::t("_Ersetzen"), Some(adw::ResponseAppearance::Destructive))],
        move |r| {
            let Some(ed) = w.upgrade() else { return };
            let name = match r.as_str() {
                "replace" => name.clone(),
                "both" => (2..1000).map(|i| format!("{name} ({i})")).find(|n| !user_dir().join(format!("{}.xml", import_id(n))).exists()).unwrap_or_else(|| name.clone()),
                _ => return,
            };
            let res = import_xml(&ed, &xml, &name);
            done(&ed, res, &name);
        },
    );
}

/// The id of an imported scheme: letters and digits as they are (lower
/// case), every other character as its code – "Dark+" and "Dark-" stay
/// two schemes (round 21; before both became "dark-").
pub fn import_id(name: &str) -> String {
    let mut clean = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            clean.push(c.to_ascii_lowercase());
        } else {
            clean.push_str(&format!("-{:x}", c as u32));
        }
    }
    format!("kladde-import-{clean}")
}

/// The Notepad++ XML as a scheme of the person; its id.
pub fn import_xml(_ed: &Editor, xml: &str, name: &str) -> Result<String, String> {
    if let Some(why) = crate::fileio::config_writes_blocked() {
        return Err(why.to_string());
    }
    let id = import_id(name);
    let path = scheme_file(&id)?;
    let scheme = crate::npp_convert::convert(xml, &id, &crate::tr!("{name} (importiert)"), name)?;
    std::fs::create_dir_all(user_dir()).map_err(|e| e.to_string())?;
    crate::textio::atomic_write_config(&path, scheme.as_bytes(), false).map_err(|e| e.to_string())?;
    sourceview5::StyleSchemeManager::default().force_rescan();
    Ok(id)
}

/// The style marks and comparison colours of the scheme (where it has them).
/// Paket H: also smart highlight, the search mark, the bookmark line and the
/// change history (the indent guides are read where they are drawn).
pub fn apply_kladde_colours(buf: &sourceview5::Buffer) {
    let Some(scheme) = buf.style_scheme() else { return };
    let table = buf.tag_table();
    for (tag, style, alpha, para) in [("kladde-smart", "kladde:smart", 0.35, false), ("kladde-mark-find", "kladde:find-mark", 0.35, false), ("kladde-bookmark-line", "kladde:bookmark", 0.16, true)] {
        if let (Some(t), Some(c)) = (table.lookup(tag), style_colour(&scheme, style, true)) {
            let c = gdk::RGBA::new(c.red(), c.green(), c.blue(), alpha);
            if para {
                t.set_paragraph_background_rgba(Some(&c));
            } else {
                t.set_background_rgba(Some(&c));
            }
        }
    }
    crate::changehist::set_colours([
        style_colour(&scheme, "kladde:change-modified", true),
        style_colour(&scheme, "kladde:change-saved", true),
        style_colour(&scheme, "kladde:change-reverted-modified", true),
        style_colour(&scheme, "kladde:change-reverted-origin", true),
    ]);
    for i in 1..=5 {
        if let (Some(t), Some(c)) = (table.lookup(&format!("kladde-mark-{i}")), style_colour(&scheme, &format!("kladde:mark{i}"), true)) {
            t.set_background_rgba(Some(&gdk::RGBA::new(c.red(), c.green(), c.blue(), 0.45)));
        }
    }
    for (tag, style, para) in [("kladde-cmp-add", "kladde:cmp-add", true), ("kladde-cmp-del", "kladde:cmp-del", true), ("kladde-cmp-chg", "kladde:cmp-chg", true), ("kladde-cmp-word", "kladde:cmp-word", false)] {
        if let (Some(t), Some(c)) = (table.lookup(tag), style_colour(&scheme, style, true)) {
            let c = gdk::RGBA::new(c.red(), c.green(), c.blue(), if para { 0.25 } else { 0.45 });
            if para {
                t.set_paragraph_background_rgba(Some(&c));
            } else {
                t.set_background_rgba(Some(&c));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_has_only_changed_styles() {
        let mut m = BTreeMap::new();
        m.insert("def:keyword".to_string(), Attr { fg: Some("#ff0000".into()), bold: Some(true), ..Default::default() });
        m.insert("def:comment".to_string(), Attr::default());
        m.insert("kladde:mark1".to_string(), Attr { bg: Some("#00ff00".into()), underline: Some(false), ..Default::default() });
        let x = scheme_xml("a-kladde-angepasst", "A & B (angepasst)", "a", &m);
        assert!(x.contains("parent-scheme=\"a\""));
        assert!(x.contains("name=\"A &amp; B (angepasst)\""));
        assert!(x.contains("<style name=\"def:keyword\" foreground=\"#ff0000\" bold=\"true\"/>"), "{x}");
        assert!(x.contains("<style name=\"kladde:mark1\" background=\"#00ff00\" underline=\"none\"/>"), "{x}");
        assert!(!x.contains("def:comment"));
    }
}
