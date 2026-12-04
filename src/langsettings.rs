// SPDX-License-Identifier: GPL-3.0-or-later
//! Settings per language (like Notepad++ "Language → Tab Settings"): tab
//! width, spaces instead of tabs, auto indent, right margin and comment
//! characters per GtkSourceView language; what is not set comes from the
//! global settings. A .editorconfig (if allowed) wins over both. The status bar
//! tells where the values come from.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde::{Deserialize, Serialize};

use crate::editor::Editor;
use crate::settings::Settings;

/// One language's own values (None: the global value).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LangSettings {
    pub tab_width: Option<u32>,
    pub insert_spaces: Option<bool>,
    pub auto_indent: Option<bool>,
    /// right margin column (0: none)
    pub margin: Option<u32>,
    /// line comment instead of the language's ("//", "#" …)
    pub comment: Option<String>,
    pub block_start: Option<String>,
    pub block_end: Option<String>,
}

impl LangSettings {
    pub fn is_empty(&self) -> bool {
        *self == LangSettings::default()
    }
}

/// Where the indentation of a tab comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Global,
    Language(String),
    EditorConfig(Vec<std::path::PathBuf>),
}

/// The values a tab uses now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    pub tab_width: u32,
    pub insert_spaces: bool,
    pub auto_indent: bool,
    pub show_margin: bool,
    pub margin: u32,
    pub comment: Option<String>,
    pub block: Option<(String, String)>,
    pub source: Source,
}

/// global ⊕ language ⊕ .editorconfig (when `use_ec`).
pub fn effective(s: &Settings, lang: Option<&str>, ec: Option<&crate::editorconfig::Props>) -> Effective {
    let mut e = Effective {
        tab_width: s.tab_width,
        insert_spaces: s.insert_spaces,
        auto_indent: s.auto_indent,
        show_margin: s.show_margin,
        margin: s.margin_column,
        comment: None,
        block: None,
        source: Source::Global,
    };
    if let Some(l) = lang.and_then(|id| s.lang_settings.get(id).map(|x| (id, x))) {
        let (id, ls) = l;
        if ls.tab_width.is_some() || ls.insert_spaces.is_some() {
            e.source = Source::Language(id.to_string());
        }
        if let Some(w) = ls.tab_width {
            e.tab_width = w.clamp(1, 32);
        }
        if let Some(v) = ls.insert_spaces {
            e.insert_spaces = v;
        }
        if let Some(v) = ls.auto_indent {
            e.auto_indent = v;
        }
        if let Some(m) = ls.margin {
            e.show_margin = m > 0;
            if m > 0 {
                e.margin = m;
            }
        }
        e.comment = ls.comment.clone().filter(|c| !c.trim().is_empty());
        if let (Some(a), Some(b)) = (ls.block_start.clone().filter(|x| !x.is_empty()), ls.block_end.clone().filter(|x| !x.is_empty())) {
            e.block = Some((a, b));
        }
    }
    if s.editorconfig {
        if let Some(p) = ec.filter(|p| p.spaces.is_some() || p.width().is_some()) {
            if let Some(v) = p.spaces {
                e.insert_spaces = v;
            }
            // with spaces the step is indent_size; with tabs the tab width
            let w = if e.insert_spaces { p.width() } else { p.tab_width.or(p.width()) };
            if let Some(w) = w {
                e.tab_width = w;
            }
            e.source = Source::EditorConfig(p.sources.clone());
        }
    }
    e
}

/// The short text of the source for the status bar.
pub fn source_label(src: &Source) -> String {
    match src {
        Source::Global => String::new(),
        Source::Language(id) => {
            let name = crate::udl::manager().language(id).map(|l| l.name().to_string()).unwrap_or_else(|| id.clone());
            format!(" · {name}")
        }
        Source::EditorConfig(_) => " · .editorconfig".into(),
    }
}

pub fn source_tooltip(src: &Source) -> String {
    match src {
        Source::Global => crate::i18n::t("Einrückung aus den globalen Einstellungen").into(),
        Source::Language(id) => crate::tr!("Einrückung aus den Einstellungen der Sprache „{id}“ (Einstellungen → Sprachen)"),
        Source::EditorConfig(files) => crate::tr!(
            "Einrückung aus .editorconfig:\n{}",
            files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n")
        ),
    }
}

/// The preferences page "Sprachen".
pub fn preferences_page(ed: &Rc<Editor>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Sprachen")).icon_name("text-x-generic-symbolic").name("languages").build();
    let s = ed.settings.borrow().clone();
    // .editorconfig
    let ec = adw::PreferencesGroup::builder()
        .title(".editorconfig")
        .description(crate::i18n::t("Einrückung, Tabbreite und Zeilenende aus .editorconfig-Dateien des Projekts – sie gelten vor den Werten der Sprache."))
        .build();
    let use_ec = adw::SwitchRow::builder().title(crate::i18n::t(".editorconfig beachten")).active(s.editorconfig).build();
    let on_save = adw::SwitchRow::builder()
        .title(crate::i18n::t("Beim Speichern anwenden"))
        .subtitle(crate::i18n::t("trim_trailing_whitespace und insert_final_newline – ändern den Text beim Speichern"))
        .active(s.editorconfig_on_save)
        .build();
    ec.add(&use_ec);
    ec.add(&on_save);
    page.add(&ec);
    for (row, set) in [
        (use_ec.clone(), (|s: &mut Settings, v| s.editorconfig = v) as fn(&mut Settings, bool)),
        (on_save.clone(), |s: &mut Settings, v| s.editorconfig_on_save = v),
    ] {
        let w = Rc::downgrade(ed);
        row.connect_active_notify(move |r| {
            if let Some(ed) = w.upgrade() {
                set(&mut ed.settings.borrow_mut(), r.is_active());
                ed.refresh_editorconfig_all();
                ed.apply_settings_to_all();
            }
        });
    }
    // the languages
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Einstellungen pro Sprache"))
        .description(crate::i18n::t("Ohne eigene Werte gelten die globalen Einstellungen (Editor). Änderungen gelten sofort für offene Tabs dieser Sprache."))
        .build();
    let search = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Sprache suchen …")).build();
    group.set_header_suffix(Some(&search));
    let lm = crate::udl::manager();
    let mut langs: Vec<(String, String)> = lm
        .language_ids()
        .iter()
        .filter_map(|id| lm.language(id).filter(|l| !l.is_hidden()).map(|l| (id.to_string(), l.name().to_string())))
        .collect();
    langs.sort_by_key(|(_, n)| n.to_lowercase());
    let rows: Rc<std::cell::RefCell<Vec<(adw::ExpanderRow, String)>>> = Rc::new(std::cell::RefCell::new(Vec::new()));
    for (id, name) in langs {
        let own = s.lang_settings.get(&id).cloned().unwrap_or_default();
        let row = adw::ExpanderRow::builder()
            .title(glib::markup_escape_text(&name).as_str())
            .subtitle(if own.is_empty() { "global".to_string() } else { describe(&own) })
            .show_enable_switch(true)
            .enable_expansion(!own.is_empty())
            .build();
        row.set_widget_name(&id);
        let width = adw::SpinRow::builder().title(crate::i18n::t("Tabbreite")).adjustment(&gtk::Adjustment::new(own.tab_width.unwrap_or(s.tab_width) as f64, 1.0, 32.0, 1.0, 4.0, 0.0)).build();
        let spaces = adw::SwitchRow::builder().title(crate::i18n::t("Leerzeichen statt Tabs")).active(own.insert_spaces.unwrap_or(s.insert_spaces)).build();
        let auto = adw::SwitchRow::builder().title(crate::i18n::t("Automatisch einrücken")).active(own.auto_indent.unwrap_or(s.auto_indent)).build();
        let margin = adw::SpinRow::builder()
            .title(crate::i18n::t("Randlinie (Spalte, 0 = keine)"))
            .adjustment(&gtk::Adjustment::new(own.margin.unwrap_or(if s.show_margin { s.margin_column } else { 0 }) as f64, 0.0, 400.0, 1.0, 10.0, 0.0))
            .build();
        let default_comment = lm.language(&id).and_then(|l| l.metadata("line-comment-start")).map(|c| c.to_string()).unwrap_or_default();
        let comment = adw::EntryRow::builder().title(crate::tr!("Zeilenkommentar (Sprache: „{default_comment}“)")).text(own.comment.clone().unwrap_or_default()).build();
        let bstart = adw::EntryRow::builder().title(crate::i18n::t("Blockkommentar Anfang")).text(own.block_start.clone().unwrap_or_default()).build();
        let bend = adw::EntryRow::builder().title(crate::i18n::t("Blockkommentar Ende")).text(own.block_end.clone().unwrap_or_default()).build();
        row.add_row(&width);
        row.add_row(&spaces);
        row.add_row(&auto);
        row.add_row(&margin);
        row.add_row(&comment);
        row.add_row(&bstart);
        row.add_row(&bend);
        let store = {
            let (w, id, row, width, spaces, auto, margin, comment, bstart, bend) =
                (Rc::downgrade(ed), id.clone(), row.clone(), width.clone(), spaces.clone(), auto.clone(), margin.clone(), comment.clone(), bstart.clone(), bend.clone());
            Rc::new(move || {
                let Some(ed) = w.upgrade() else { return };
                let v = if row.enables_expansion() {
                    let opt = |t: glib::GString| Some(t.to_string()).filter(|x| !x.trim().is_empty());
                    LangSettings {
                        tab_width: Some(width.value() as u32),
                        insert_spaces: Some(spaces.is_active()),
                        auto_indent: Some(auto.is_active()),
                        margin: Some(margin.value() as u32),
                        comment: opt(comment.text()),
                        block_start: opt(bstart.text()),
                        block_end: opt(bend.text()),
                    }
                } else {
                    LangSettings::default()
                };
                row.set_subtitle(&if v.is_empty() { "global".to_string() } else { describe(&v) });
                set_language(&ed, &id, v);
            })
        };
        let st = store.clone();
        row.connect_enable_expansion_notify(move |_| st());
        for sp in [&width, &margin] {
            let st = store.clone();
            sp.connect_value_notify(move |_| st());
        }
        for sw in [&spaces, &auto] {
            let st = store.clone();
            sw.connect_active_notify(move |_| st());
        }
        for e in [&comment, &bstart, &bend] {
            let st = store.clone();
            e.connect_changed(move |_| st());
        }
        rows.borrow_mut().push((row.clone(), format!("{name} {id}").to_lowercase()));
        group.add(&row);
    }
    {
        let rows = rows.clone();
        search.connect_search_changed(move |e| {
            let q = e.text().to_lowercase();
            for (r, t) in rows.borrow().iter() {
                r.set_visible(q.is_empty() || t.contains(q.as_str()));
            }
        });
    }
    page.add(&group);
    page
}

fn describe(v: &LangSettings) -> String {
    let mut parts = Vec::new();
    if let Some(w) = v.tab_width {
        parts.push(format!("{} {w}", if v.insert_spaces == Some(true) { crate::i18n::t("Leerzeichen") } else { crate::i18n::t("Tabbreite") }));
    }
    if v.auto_indent == Some(false) {
        parts.push(crate::i18n::t("ohne Auto-Einrückung").into());
    }
    match v.margin {
        Some(0) => parts.push(crate::i18n::t("keine Randlinie").into()),
        Some(m) => parts.push(crate::tr!("Randlinie {m}")),
        None => {}
    }
    if let Some(c) = &v.comment {
        parts.push(crate::tr!("Kommentar „{c}“"));
    }
    parts.join(" · ")
}

/// Stores a language's values and applies them at once to its open tabs.
pub fn set_language(ed: &Rc<Editor>, id: &str, v: LangSettings) {
    {
        let mut s = ed.settings.borrow_mut();
        if v.is_empty() {
            s.lang_settings.remove(id);
        } else {
            s.lang_settings.insert(id.to_string(), v);
        }
        if !ed.screenshot_mode {
            s.save();
        }
    }
    for d in ed.docs_in_tab_order() {
        if d.language_id().as_deref() == Some(id) {
            ed.configure_view(&d);
        }
    }
    ed.update_status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_language_editorconfig() {
        let mut s = Settings { tab_width: 4, insert_spaces: false, ..Default::default() };
        let e = effective(&s, Some("python3"), None);
        assert_eq!((e.tab_width, e.insert_spaces, e.source.clone()), (4, false, Source::Global));
        s.lang_settings.insert("python3".into(), LangSettings { tab_width: Some(2), insert_spaces: Some(true), comment: Some("##".into()), margin: Some(0), ..Default::default() });
        let e = effective(&s, Some("python3"), None);
        assert_eq!((e.tab_width, e.insert_spaces, e.comment.as_deref(), e.show_margin), (2, true, Some("##"), false));
        assert_eq!(e.source, Source::Language("python3".into()));
        // another language: global
        assert_eq!(effective(&s, Some("rust"), None).tab_width, 4);
        // .editorconfig wins – unless switched off
        let ec = crate::editorconfig::Props { spaces: Some(true), indent_size: Some(8), sources: vec!["/p/.editorconfig".into()], ..Default::default() };
        s.editorconfig = true;
        let e = effective(&s, Some("python3"), Some(&ec));
        assert_eq!((e.tab_width, e.insert_spaces), (8, true));
        assert!(matches!(e.source, Source::EditorConfig(_)));
        s.editorconfig = false;
        assert_eq!(effective(&s, Some("python3"), Some(&ec)).tab_width, 2);
    }
}
