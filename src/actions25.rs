// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket G: the commands of spell checking, tags, export, non-printing
//! characters and the clipboard history; the preferences group for them.

use std::rc::Rc;

use adw::prelude::*;

use crate::actions::act;
use crate::editor::Editor;

pub fn install(ed: &Rc<Editor>) {
    act(ed, "spell-check", |ed| {
        if let Some(d) = ed.current() {
            crate::spelling::toggle(ed, &d);
        }
    });
    act(ed, "spell-next", crate::spelling::next_error);
    act(ed, "tag-goto-match", crate::tags::goto_match);
    act(ed, "tag-select-content", crate::tags::select_content);
    act(ed, "export-html", |ed| crate::export::export_file(ed, false));
    act(ed, "export-rtf", |ed| crate::export::export_file(ed, true));
    act(ed, "copy-html", |ed| crate::export::copy_as(ed, false));
    act(ed, "copy-rtf", |ed| crate::export::copy_as(ed, true));
    act(ed, "clipboard-history", |ed| {
        let on_page = ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some("clipboard");
        if on_page {
            ed.split.set_show_sidebar(false);
        } else {
            ed.split.set_show_sidebar(true);
            ed.side_stack.set_visible_child_name("clipboard");
        }
    });
    crate::actions::toggle(ed, "show-nonprint", |s| s.show_nonprint, |s, v| s.show_nonprint = v);
    crate::actions::toggle(ed, "auto-close-tags", |s| s.auto_close_tags, |s, v| s.auto_close_tags = v);
    crate::actions::toggle(ed, "tag-match", |s| s.tag_match, |s, v| s.tag_match = v);
}

/// The preferences group: spell checking, tags, export.
pub fn preferences_group(ed: &Rc<Editor>) -> adw::PreferencesGroup {
    let s = ed.settings.borrow().clone();
    let g = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Rechtschreibung, Tags, Export"))
        .description(if crate::spelling::available() { "" } else { crate::spelling::missing_text() })
        .build();
    let spell = adw::SwitchRow::builder()
        .title(crate::i18n::t("Rechtschreibprüfung für neue Dokumente"))
        .subtitle(crate::i18n::t("In Code nur Kommentare und Zeichenketten; je Dokument umschaltbar (Ansicht → Rechtschreibprüfung)"))
        .active(s.spell_check)
        .sensitive(crate::spelling::available())
        .build();
    let w = Rc::downgrade(ed);
    spell.connect_active_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().spell_check = r.is_active();
            ed.apply_settings_to_all();
        }
    });
    g.add(&spell);
    let langs = crate::spelling::languages();
    let mut names: Vec<String> = vec![crate::tr!("Systemsprache ({})", crate::spelling::default_language())];
    names.extend(langs.iter().map(|(c, n)| format!("{n} ({c})")));
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let sel = langs.iter().position(|(c, _)| *c == s.spell_language).map(|i| i as u32 + 1).unwrap_or(0);
    let lang = adw::ComboRow::builder().title(crate::i18n::t("Sprache der Rechtschreibprüfung")).model(&gtk::StringList::new(&refs)).selected(sel).sensitive(!langs.is_empty()).build();
    if langs.is_empty() && crate::spelling::available() {
        lang.set_subtitle(crate::i18n::t("Keine Wörterbücher gefunden (hunspell/enchant)"));
    }
    let w = Rc::downgrade(ed);
    lang.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            let v = r.selected() as usize;
            ed.settings.borrow_mut().spell_language = if v == 0 { String::new() } else { langs.get(v - 1).map(|l| l.0.clone()).unwrap_or_default() };
            ed.apply_settings_to_all();
        }
    });
    g.add(&lang);
    let row = |title: &str, sub: &str, get: fn(&crate::settings::Settings) -> bool, set: fn(&mut crate::settings::Settings, bool)| {
        // round 28: the texts are plain text, not markup ("<br>, <img>" made GTK drop the subtitle)
        let r = adw::SwitchRow::builder().title(gtk::glib::markup_escape_text(title).as_str()).active(get(&ed.settings.borrow())).build();
        if !sub.is_empty() {
            r.set_subtitle(&gtk::glib::markup_escape_text(sub));
        }
        let w = Rc::downgrade(ed);
        r.connect_active_notify(move |r| {
            if let Some(ed) = w.upgrade() {
                set(&mut ed.settings.borrow_mut(), r.is_active());
                ed.apply_settings_to_all();
                crate::updates::settings_changed(&ed);
                ed.sync_toggle_states();
            }
        });
        r
    };
    // (row() escapes title and subtitle: markup-escaped)
    g.add(&row(crate::i18n::t("XML/HTML: schließendes Tag einfügen"), crate::i18n::t("Nach „>“ eines öffnenden Tags (nicht bei <br>, <img> …, „/>“, in Kommentaren und CDATA)"), |s| s.auto_close_tags, |s, v| s.auto_close_tags = v));
    g.add(&row(crate::i18n::t("XML/HTML: passende Tags hervorheben"), "", |s| s.tag_match, |s, v| s.tag_match = v));
    g.add(&row(crate::i18n::t("… mit Attributen (ganzes Tag)"), "", |s| s.tag_match_attributes, |s, v| s.tag_match_attributes = v));
    g.add(&row(
        crate::i18n::t("Zwischenablage-Verlauf: Kopien anderer Programme übernehmen"),
        crate::i18n::t("Aus: nur in Kladde++ Kopiertes. Inhalte, die Passwortmanager als geheim markieren, und Texte über 1 MB werden nie übernommen."),
        |s| s.clip_foreign,
        |s, v| s.clip_foreign = v,
    ));
    g.add(&row(crate::i18n::t("Export mit Zeilennummern"), crate::i18n::t("HTML und RTF (Datei und Zwischenablage)"), |s| s.export_line_numbers, |s, v| s.export_line_numbers = v));
    // issue #40
    g.add(&row(
        crate::i18n::t("Auf neue Versionen hinweisen"),
        crate::i18n::t("Im Flatpak aus dem Kladde++-Repository: das Flatpak-Portal des Systems sucht nach Updates – Kladde++ selbst hat keinen Netzzugang."),
        |s| s.update_notice,
        |s, v| s.update_notice = v,
    ));
    g
}
