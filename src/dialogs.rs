// SPDX-License-Identifier: GPL-3.0-or-later
//! Preferences, keyboard shortcuts, about and MCP information dialogs.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::editor::Editor;
use crate::settings::Settings;

fn switch_row(
    ed: &Rc<Editor>,
    title: &str,
    subtitle: &str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
) -> adw::SwitchRow {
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

pub fn preferences(ed: &Rc<Editor>) {
    preferences_at(ed, None);
}

/// The preferences, opened at a page ("run": Ausführen).
pub fn preferences_at(ed: &Rc<Editor>, page_name: Option<&str>) {
    let dlg = adw::PreferencesDialog::new();
    dlg.set_search_enabled(true);
    // Paket I: room for the page titles of 26 languages in the view switcher (default 640)
    dlg.set_content_width(800);
    dlg.set_title(crate::i18n::t("Einstellungen"));
    let s = ed.settings.borrow().clone();

    // ---- page: editor ----------------------------------------------------------
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Editor")).icon_name("document-edit-symbolic").build();

    let look = adw::PreferencesGroup::builder().title(crate::i18n::t("Schrift und Farben")).build();
    let font_row = adw::ActionRow::builder().title(crate::i18n::t("Schrift")).build();
    let font_btn = gtk::FontDialogButton::new(Some(gtk::FontDialog::builder().title(crate::i18n::t("Schrift wählen")).build()));
    font_btn.set_font_desc(&gtk::pango::FontDescription::from_string(&s.font));
    font_btn.set_valign(gtk::Align::Center);
    let w = Rc::downgrade(ed);
    font_btn.connect_font_desc_notify(move |b| {
        if let (Some(ed), Some(fd)) = (w.upgrade(), b.font_desc()) {
            ed.settings.borrow_mut().font = fd.to_string();
            ed.apply_settings_to_all();
        }
    });
    font_row.add_suffix(&font_btn);
    font_row.set_activatable_widget(Some(&font_btn));
    look.add(&font_row);

    let mode = adw::ComboRow::builder()
        .title(crate::i18n::t("Erscheinungsbild"))
        .model(&gtk::StringList::new(&[crate::i18n::t("Wie das System"), crate::i18n::t("Hell"), crate::i18n::t("Dunkel")]))
        .selected(s.color_mode)
        .build();
    let w = Rc::downgrade(ed);
    mode.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().color_mode = r.selected();
            ed.apply_color_mode();
            ed.settings.borrow().save();
        }
    });
    look.add(&mode);

    crate::theme_ui::scheme_rows(ed, &look);
    // round 21: the classic menu bar (for those who miss it)
    let bar = adw::SwitchRow::builder()
        .title(crate::i18n::t("Klassische Menüleiste"))
        .subtitle(crate::i18n::t("Menüs wie in Notepad++ unter der Kopfleiste (Alt+Buchstabe, F10); das Hauptmenü bleibt"))
        .active(s.classic_menubar)
        .build();
    let w = Rc::downgrade(ed);
    bar.connect_active_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.actions.change_action_state("classic-menubar", &r.is_active().to_variant());
        }
    });
    look.add(&bar);
    page.add(&look);

    let view = adw::PreferencesGroup::builder().title(crate::i18n::t("Anzeige")).build();
    view.add(&switch_row(ed, crate::i18n::t("Zeilennummern"), "", |s| s.show_line_numbers, |s, v| s.show_line_numbers = v));
    // issue #51: the columns of the left margin like Notepad++ (Einstellungen → Ränder)
    view.add(&switch_row(
        ed,
        crate::i18n::t("Lesezeichenspalte"),
        crate::i18n::t("Ein Klick setzt oder entfernt ein Lesezeichen; ausgeblendete Zeilen zeigen ihr Symbol auch ohne sie"),
        |s| s.show_bookmark_margin,
        |s, v| s.show_bookmark_margin = v,
    ));
    view.add(&switch_row(ed, crate::i18n::t("Änderungsverlauf"), crate::i18n::t("Farbiger Strich neben geänderten Zeilen"), |s| s.show_change_history, |s, v| s.show_change_history = v));
    view.add(&switch_row(ed, crate::i18n::t("Aktuelle Zeile hervorheben"), "", |s| s.highlight_line, |s, v| s.highlight_line = v));
    view.add(&switch_row(ed, crate::i18n::t("Zeilenumbruch"), crate::i18n::t("Lange Zeilen am Fensterrand umbrechen"), |s| s.wrap, |s, v| s.wrap = v));
    view.add(&switch_row(ed, crate::i18n::t("Leerzeichen und Tabs anzeigen"), "", |s| s.show_whitespace, |s, v| s.show_whitespace = v));
    view.add(&switch_row(ed, crate::i18n::t("Übersichtskarte"), crate::i18n::t("Verkleinerte Ansicht des Dokuments am rechten Rand"), |s| s.show_map, |s, v| s.show_map = v));
    view.add(&switch_row(ed, crate::i18n::t("Randlinie anzeigen"), "", |s| s.show_margin, |s, v| s.show_margin = v));
    let margin = adw::SpinRow::with_range(40.0, 200.0, 1.0);
    margin.set_title(crate::i18n::t("Randlinie bei Spalte"));
    margin.set_value(s.margin_column as f64);
    let w = Rc::downgrade(ed);
    margin.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().margin_column = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    view.add(&margin);
    page.add(&view);

    let indent = adw::PreferencesGroup::builder().title(crate::i18n::t("Einrückung")).build();
    let tw = adw::SpinRow::with_range(1.0, 16.0, 1.0);
    tw.set_title(crate::i18n::t("Tabbreite"));
    tw.set_value(s.tab_width as f64);
    let w = Rc::downgrade(ed);
    tw.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().tab_width = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    indent.add(&tw);
    indent.add(&switch_row(ed, crate::i18n::t("Leerzeichen statt Tabs"), crate::i18n::t("Die Tab-Taste fügt Leerzeichen ein"), |s| s.insert_spaces, |s, v| s.insert_spaces = v));
    indent.add(&switch_row(ed, crate::i18n::t("Automatisch einrücken"), crate::i18n::t("Neue Zeilen übernehmen die Einrückung"), |s| s.auto_indent, |s, v| s.auto_indent = v));
    page.add(&indent);
    // Paket F
    page.add(&crate::prefs24::editor_group(ed));
    // Paket G
    page.add(&crate::actions25::preferences_group(ed));
    dlg.add(&page);

    // ---- page: general ------------------------------------------------------------
    let general = adw::PreferencesPage::builder().title(crate::i18n::t("Allgemein")).icon_name("preferences-system-symbolic").build();
    let session = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Sitzung"))
        .description(crate::i18n::t("Wie bei Notepad++: Beim Schließen bleiben alle Tabs erhalten – auch ungespeicherte."))
        .build();
    session.add(&switch_row(ed, crate::i18n::t("Sitzung wiederherstellen"), crate::i18n::t("Offene Tabs beim nächsten Start wieder öffnen"), |s| s.restore_session, |s, v| s.restore_session = v));
    general.add(&session);

    // Paket I: the language of the interface (the names in their own language;
    // "Language" in English too – nobody is locked in a language they can't read)
    let lang_group = adw::PreferencesGroup::new();
    let mut names: Vec<String> = vec![crate::i18n::t("Systemsprache").to_string()];
    names.extend(crate::i18n::LANGUAGES.iter().map(|(_, n)| n.to_string()));
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let cur = ed.settings.borrow().ui_language.clone();
    let sel = crate::i18n::LANGUAGES.iter().position(|(c, _)| *c == cur).map(|i| i as u32 + 1).unwrap_or(0);
    let lang_row = adw::ComboRow::builder()
        .title(format!("{} / Language", crate::i18n::t("Sprache der Oberfläche")))
        .subtitle(crate::i18n::t("Wirkt nach einem Neustart von Kladde++"))
        .model(&gtk::StringList::new(&refs))
        .selected(sel)
        .build();
    let w = Rc::downgrade(ed);
    lang_row.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            let i = r.selected() as usize;
            ed.settings.borrow_mut().ui_language = if i == 0 { String::new() } else { crate::i18n::LANGUAGES.get(i - 1).map(|(c, _)| c.to_string()).unwrap_or_default() };
            ed.settings.borrow().save();
            ed.toast(crate::i18n::t("Die Sprache wechselt beim nächsten Start"));
        }
    });
    lang_group.add(&lang_row);
    general.add(&lang_group);

    let input = adw::PreferencesGroup::builder().title(crate::i18n::t("Eingabe")).build();
    let profile = adw::ComboRow::builder()
        .title(crate::i18n::t("Tastenkürzel-Profil"))
        .subtitle(profile_hint(ed.settings.borrow().shortcut_profile))
        .model(&gtk::StringList::new(&["Notepad++", "GNOME"]))
        .selected(ed.settings.borrow().shortcut_profile.min(1))
        .build();
    let w = Rc::downgrade(ed);
    profile.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().shortcut_profile = r.selected();
            ed.settings.borrow().save();
            crate::shortcuts::apply(&ed);
            r.set_subtitle(profile_hint(r.selected()));
        }
    });
    input.add(&profile);
    input.add(&switch_row(ed, crate::i18n::t("Autovervollständigung"), crate::i18n::t("Wörter, Funktionen und Schlüsselwörter vorschlagen (auch mit Strg+Leertaste)"), |s| s.autocomplete, |s, v| s.autocomplete = v));

    input.add(&switch_row(ed, crate::i18n::t("Klammern und Anführungszeichen schließen"), crate::i18n::t("Zu ( [ { \" ' wird das Gegenstück eingefügt"), |s| s.auto_close, |s, v| s.auto_close = v));
    let date = adw::EntryRow::builder()
        .title(crate::i18n::t("Eigenes Datumsformat (%Y-%m-%d %H:%M …)"))
        .text(ed.settings.borrow().date_format.as_str())
        .show_apply_button(true)
        .build();
    date.set_tooltip_text(Some(crate::i18n::t("Für „Datum/Uhrzeit einfügen (eigenes Format)“: %d Tag, %m Monat, %Y Jahr, %H Stunde, %M Minute, %S Sekunde, %A Wochentag, %B Monatsname")));
    let w = Rc::downgrade(ed);
    date.connect_apply(move |r| {
        let Some(ed) = w.upgrade() else { return };
        let f = r.text().to_string();
        match crate::actions_extra::format_now(&f) {
            Some(example) if !f.trim().is_empty() => {
                ed.settings.borrow_mut().date_format = f;
                ed.settings.borrow().save();
                r.remove_css_class("error");
                ed.toast(&crate::tr!("Beispiel: {example}"));
            }
            _ => r.add_css_class("error"),
        }
    });
    input.add(&date);
    input.add(&switch_row(ed, crate::i18n::t("Mehrfachbearbeitung"), crate::i18n::t("Strg+Klick setzt weitere Cursor; Alt+Ziehen wählt ein Rechteck"), |s| s.multi_edit, |s, v| s.multi_edit = v));
    general.add(&input);
    // round 20: the completion like Notepad++
    let ac = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Autovervollständigung"))
        .description(crate::i18n::t("Wie in Notepad++: Funktionen und Schlüsselwörter der Sprache (mitgelieferte API-Listen für Python, JavaScript, C, PHP und Shell; eigene Listen im Notepad++-Format lassen sich importieren), dazu die Wörter des Dokuments. Strg+Alt+Leertaste vervollständigt Pfade, Strg+Umschalt+Leertaste zeigt den Parameterhinweis."))
        .build();
    crate::acui::preferences(ed, &ac);
    general.add(&ac);

    crate::distraction::preferences(ed, &general);
    mcp_preferences(ed, &general, &dlg);
    dlg.add(&general);
    dlg.add(&crate::prefs24::files_page(ed));
    dlg.add(&crate::langsettings::preferences_page(ed));
    dlg.add(&crate::keymapui::preferences_page(ed, &dlg));
    dlg.add(&crate::runui::preferences_page(ed));
    // Paket H
    dlg.add(&crate::printing::preferences_page(ed));
    dlg.add(&crate::ctxmenu::preferences_page(ed));

    dlg.present(Some(&ed.window));
    if let Some(p) = page_name {
        dlg.set_visible_page_name(p);
    }
}

const MODE_LABELS: [&str; 3] = ["Nur lesen", "Offene Tabs bearbeiten", "Dateien öffnen und speichern"];
const MODE_HINTS: [&str; 3] = [
    "Dokumente lesen und durchsuchen – nichts ändern",
    "Zusätzlich den Text offener Tabs ändern (rückgängig mit Strg+Z), nichts speichern",
    "Zusätzlich Dateien öffnen und speichern – außerhalb freigegebener Ordner nur nach Rückfrage",
];

/// MCP group: on/off (choosing a mode when switching on), mode and shared folders.
fn mcp_preferences(ed: &Rc<Editor>, page: &adw::PreferencesPage, dlg: &adw::PreferencesDialog) {
    let s = ed.settings.borrow().clone();
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("KI-Schnittstelle (MCP)"))
        .description(crate::i18n::t("KI-Assistenten können über das Model Context Protocol mit Kladde++ arbeiten. Standardmäßig aus. Jede erste Verbindung pro Sitzung müssen Sie bestätigen; solange ein Assistent verbunden ist, zeigt ein Banner das an."))
        .build();
    let on = adw::SwitchRow::builder().title(crate::i18n::t("MCP-Schnittstelle einschalten")).active(s.mcp_enabled).build();
    let mode = adw::ComboRow::builder()
        .title(crate::i18n::t("Was der Assistent darf"))
        .model(&gtk::StringList::new(&MODE_LABELS.map(crate::i18n::t)))
        .selected(s.mcp_mode.min(2))
        .subtitle(crate::i18n::t(MODE_HINTS[s.mcp_mode.min(2) as usize]))
        .sensitive(s.mcp_enabled)
        .build();
    group.add(&on);
    group.add(&mode);
    let info_row = adw::ButtonRow::builder().title(crate::i18n::t("Einrichtung anzeigen …")).action_name("win.mcp-info").build();
    group.add(&info_row);
    page.add(&group);

    let w = Rc::downgrade(ed);
    mode.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            let m = r.selected().min(2);
            r.set_subtitle(crate::i18n::t(MODE_HINTS[m as usize]));
            ed.set_mcp_mode(m);
        }
    });

    // switching on: choose the mode first ("Nur lesen" preselected)
    let w = Rc::downgrade(ed);
    let (mode2, dlg2) = (mode.clone(), dlg.clone());
    let busy = Rc::new(std::cell::Cell::new(false));
    on.connect_active_notify(move |row| {
        let Some(ed) = w.upgrade() else { return };
        if busy.get() {
            return;
        }
        if !row.is_active() {
            ed.settings.borrow_mut().mcp_enabled = false;
            ed.settings.borrow().save();
            ed.stop_mcp();
            mode2.set_sensitive(false);
            return;
        }
        let alert = adw::AlertDialog::new(
            Some(crate::i18n::t("KI-Schnittstelle einschalten")),
            Some(crate::i18n::t("Was darf ein verbundener KI-Assistent tun? Sie können das später ändern.")),
        );
        let choices = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let mut first: Option<gtk::CheckButton> = None;
        let mut buttons = Vec::new();
        for (i, label) in MODE_LABELS.iter().enumerate() {
            let b = gtk::CheckButton::builder().label(crate::i18n::t(label)).tooltip_text(crate::i18n::t(MODE_HINTS[i])).build();
            if let Some(f) = &first {
                b.set_group(Some(f));
            } else {
                first = Some(b.clone());
            }
            b.set_active(i == 0);
            choices.append(&b);
            buttons.push(b);
        }
        alert.set_extra_child(Some(&choices));
        alert.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("on", crate::i18n::t("_Einschalten"))]);
        alert.set_response_appearance("on", adw::ResponseAppearance::Suggested);
        alert.set_default_response(Some("on"));
        alert.set_close_response("cancel");
        let (row, mode3, busy2, w2) = (row.clone(), mode2.clone(), busy.clone(), Rc::downgrade(&ed));
        alert.connect_response(None, move |_, resp| {
            let Some(ed) = w2.upgrade() else { return };
            if resp == "on" {
                let m = buttons.iter().position(|b| b.is_active()).unwrap_or(0) as u32;
                ed.settings.borrow_mut().mcp_enabled = true;
                ed.set_mcp_mode(m);
                mode3.set_selected(m);
                mode3.set_sensitive(true);
                ed.start_mcp();
            } else {
                busy2.set(true);
                row.set_active(false);
                busy2.set(false);
            }
        });
        alert.present(Some(&dlg2));
    });

    // shared folders
    let folders = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Freigegebene Ordner"))
        .description(crate::i18n::t("Hier darf der Assistent im Modus „Dateien öffnen und speichern“ ohne Rückfrage öffnen und speichern. Ordner, die Sie in der Seitenleiste öffnen, werden nur nach Ihrer Bestätigung (Knopf „Freigeben“ im Hinweis) hinzugefügt. Versteckte Dateien, Verknüpfungen, /proc, /sys und /dev bleiben immer gesperrt."))
        .build();
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::new(RefCell::new(Vec::new()));
    fill_folder_rows(ed, &folders, &rows);
    let add = adw::ButtonRow::builder().title(crate::i18n::t("Ordner freigeben …")).start_icon_name("list-add-symbolic").build();
    let w = Rc::downgrade(ed);
    let (folders2, rows2, dlg3) = (folders.clone(), rows.clone(), dlg.clone());
    add.connect_activated(move |_| {
        let Some(ed) = w.upgrade() else { return };
        let fd = gtk::FileDialog::builder().title(crate::i18n::t("Ordner für den KI-Assistenten freigeben")).modal(true).build();
        let (folders3, rows3, w3) = (folders2.clone(), rows2.clone(), Rc::downgrade(&ed));
        let parent = dlg3.root().and_downcast::<gtk::Window>().unwrap_or_else(|| ed.window.clone().upcast());
        fd.select_folder(Some(&parent), None::<&gtk::gio::Cancellable>, move |res| {
            let (Some(ed), Ok(f)) = (w3.upgrade(), res) else { return };
            if let Some(p) = f.path() {
                let ed2 = ed.clone();
                ed.share_folder_with_mcp(p, move || fill_folder_rows(&ed2, &folders3, &rows3));
            }
        });
    });
    page.add(&folders);
    let add_group = adw::PreferencesGroup::new();
    add_group.add(&add);
    page.add(&add_group);
}

/// The subtitle of the shortcut profile row: what the active profile does.
fn profile_hint(profile: u32) -> &'static str {
    if profile == 1 {
        crate::i18n::t("GNOME: z. B. Strg+Q Beenden, Strg+I Gehe zu Zeile, Strg+K Kommentar, Alt+1…9 Tabs")
    } else {
        crate::i18n::t("Notepad++: z. B. Strg+Q Kommentar, Strg+G Gehe zu Zeile, Strg+D Zeile duplizieren")
    }
}

fn fill_folder_rows(ed: &Rc<Editor>, group: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
    for r in rows.borrow_mut().drain(..) {
        group.remove(&r);
    }
    let list = ed.settings.borrow().mcp_folders.clone();
    if list.is_empty() {
        let empty = adw::ActionRow::builder().title(crate::i18n::t("Noch keine Ordner freigegeben")).css_classes(["dimmed"]).build();
        group.add(&empty);
        rows.borrow_mut().push(empty.upcast());
        return;
    }
    for folder in list {
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&folder).as_str())
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(crate::i18n::t("Freigabe entfernen"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let w = Rc::downgrade(ed);
        let (g, r2, f) = (group.clone(), rows.clone(), folder.clone());
        remove.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                ed.settings.borrow_mut().mcp_folders.retain(|x| *x != f);
                ed.settings.borrow().save();
                fill_folder_rows(&ed, &g, &r2);
            }
        });
        row.add_suffix(&remove);
        group.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
}

pub fn about(ed: &Rc<Editor>) {
    let about = adw::AboutDialog::builder()
        .application_name("Kladde++")
        .application_icon(crate::APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name(crate::i18n::t("Kladde++-Mitwirkende"))
        .comments(crate::i18n::t("Ein nativer GNOME-Texteditor nach dem Vorbild von Notepad++ – mit Tabs, Syntaxhervorhebung für über 150 Sprachen, Suchen und Ersetzen, Zeilenwerkzeugen, Makros und einer MCP-Schnittstelle für KI-Assistenten."))
        // Paket I: the project's one address (Cargo.toml "repository")
        .website(crate::REPOSITORY)
        .issue_url(format!("{}/issues", crate::REPOSITORY))
        .license_type(gtk::License::Gpl30)
        .build();
    // issue #21: every translation but German and English was made by machine – the
    // about dialog says so in the language itself (TRANSLATING.md for corrections)
    if !matches!(crate::i18n::language(), "de" | "en") {
        about.set_translator_credits(crate::i18n::t("Maschinelle Übersetzung, noch nicht von Muttersprachlern geprüft – Korrekturen sind willkommen (TRANSLATING.md)."));
    }
    about.add_legal_section(
        crate::i18n::t("Notepad++"),
        None,
        gtk::License::Custom,
        Some(crate::i18n::t("Kladde++ ist ein unabhängiger Nachbau, angelehnt an Notepad++. „Notepad++“ ist eine Marke ihres Inhabers; Kladde++ ist mit Notepad++ weder verbunden noch von dort unterstützt. Der Programmcode wurde unabhängig geschrieben (Clean Room gegenüber dem Vorbild NotepadNext: dessen Code wurde nicht gelesen); er enthält keinen Programmcode von Notepad++. Die Standardfarben (aus PowerEditor/src/stylers.model.xml) und einige Farbschemata sind aus Notepad++ bzw. nppThemes umgewandelt – Lizenzen in THIRD-PARTY.md.")),
    );
    about.add_legal_section(
        crate::i18n::t("Farbschemata"),
        Some(crate::i18n::t("© die in THIRD-PARTY.md genannten Autorinnen und Autoren")),
        gtk::License::Gpl30Only,
        Some(crate::i18n::t("„Kladde++ Klassisch“ verwendet die Standardfarben von Notepad++ (GPL-3.0). Die zusätzlichen Themes stammen aus github.com/notepad-plus-plus/notepad-plus-plus und github.com/notepad-plus-plus/nppThemes und stehen unter GPL-3.0 oder MIT; jedes Theme nennt Autor und Lizenz in seinem Dateikopf.")),
    );
    about.present(Some(&ed.window));
}

pub fn mcp_info(ed: &Rc<Editor>) {
    let enabled = ed.settings.borrow().mcp_enabled;
    let path = ed.mcp_path.borrow().clone();
    let status = match (&path, enabled) {
        (Some(p), true) => crate::tr!("Aktiv – wartet auf Verbindungen unter\n{}", p.display()),
        (None, true) => crate::i18n::t("Nicht aktiv – ein anderes Kladde++-Fenster stellt die Schnittstelle bereits bereit, oder XDG_RUNTIME_DIR fehlt.").to_string(),
        _ => crate::i18n::t("Ausgeschaltet – in den Einstellungen unter „Allgemein“ einschalten.").to_string(),
    };
    let status = crate::tr!("{}\nModus: {}", status, crate::i18n::t(ed.mcp_access().label()));
    let config = crate::mcp::client_config();
    let tools: Vec<String> = crate::mcp::tool_names_for(ed.mcp_access()).iter().map(|s| s.to_string()).collect();

    let page = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Status"))
        .build();
    g.add(&adw::ActionRow::builder().title(glib::markup_escape_text(&status).as_str()).css_classes(["property"]).build());
    page.add(&g);

    let g2 = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Einrichtung im KI-Programm"))
        .description(crate::i18n::t("Diesen Eintrag in die MCP-Konfiguration des Assistenten übernehmen (z. B. Claude Desktop, Claude Code oder ein anderer MCP-Client)."))
        .build();
    let tv = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(12)
        .bottom_margin(12)
        .left_margin(12)
        .right_margin(12)
        .css_classes(["card"])
        .build();
    tv.buffer().set_text(&config);
    g2.add(&tv);
    let copy = gtk::Button::builder()
        .label(crate::i18n::t("In die Zwischenablage kopieren"))
        .halign(gtk::Align::End)
        .margin_top(12)
        .css_classes(["pill"])
        .build();
    let w = Rc::downgrade(ed);
    let cfg = config.clone();
    copy.connect_clicked(move |b| {
        crate::cliphist::copy_text(b, &cfg);
        if let Some(ed) = w.upgrade() {
            ed.toast(crate::i18n::t("MCP-Konfiguration kopiert"));
        }
    });
    g2.add(&copy);
    page.add(&g2);

    let g3 = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Werkzeuge im aktuellen Modus"))
        .description(tools.join(", ").as_str())
        .build();
    page.add(&g3);

    let tbv = adw::ToolbarView::new();
    tbv.add_top_bar(&adw::HeaderBar::new());
    tbv.set_content(Some(&page));
    let dlg = adw::Dialog::builder()
        .title(crate::i18n::t("KI-Schnittstelle (MCP)"))
        .content_width(560)
        .content_height(560)
        .child(&tbv)
        .build();
    dlg.present(Some(&ed.window));
}

/// Alt+C: the column editor (like Notepad++): text, or a number series
/// (start, step, repeat, leading zeros/spaces, decimal/hex/octal/binary),
/// at the rectangle or from the cursor's column to the end of the document.
pub fn column_editor(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    if let Some(b) = d.edit_block() {
        ed.toast(b.de());
        return;
    }
    let kind = adw::ComboRow::builder()
        .title(crate::i18n::t("Einfügen"))
        .model(&gtk::StringList::new(&[crate::i18n::t("Text"), crate::i18n::t("Zahlen")]))
        .build();
    let text = adw::EntryRow::builder().title(crate::i18n::t("Text")).build();
    let start = adw::SpinRow::with_range(-1_000_000_000.0, 1_000_000_000.0, 1.0);
    start.set_title(crate::i18n::t("Anfangszahl"));
    start.set_value(1.0);
    let step = adw::SpinRow::with_range(-1_000_000.0, 1_000_000.0, 1.0);
    step.set_title(crate::i18n::t("Schrittweite"));
    step.set_value(1.0);
    let repeat = adw::SpinRow::with_range(1.0, 10_000.0, 1.0);
    repeat.set_title(crate::i18n::t("Wiederholen"));
    repeat.set_value(1.0);
    let leading = adw::ComboRow::builder()
        .title(crate::i18n::t("Auffüllen"))
        .model(&gtk::StringList::new(&[crate::i18n::t("Nicht auffüllen"), crate::i18n::t("Führende Nullen"), crate::i18n::t("Führende Leerzeichen")]))
        .build();
    let base = adw::ComboRow::builder()
        .title(crate::i18n::t("Format"))
        .model(&gtk::StringList::new(&[crate::i18n::t("Dezimal"), crate::i18n::t("Hexadezimal"), crate::i18n::t("Oktal"), crate::i18n::t("Binär")]))
        .build();
    let numbers = [start.upcast_ref::<gtk::Widget>().clone(), step.clone().upcast(), repeat.clone().upcast(), leading.clone().upcast(), base.clone().upcast()];
    let group = adw::PreferencesGroup::builder()
        .description(crate::i18n::t("An der Rechteckauswahl, sonst ab der Cursorspalte bis zum Dateiende. Kurze Zeilen werden mit Leerzeichen aufgefüllt."))
        .build();
    group.add(&kind);
    group.add(&text);
    for w in &numbers {
        group.add(w);
        w.set_visible(false);
    }
    let (t2, n2) = (text.clone(), numbers.clone());
    kind.connect_selected_notify(move |k| {
        let num = k.selected() == 1;
        t2.set_visible(!num);
        for w in &n2 {
            w.set_visible(num);
        }
    });
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let go = gtk::Button::builder().label(crate::i18n::t("Einfügen")).css_classes(["suggested-action"]).build();
    let cancel = gtk::Button::builder().label(crate::i18n::t("Abbrechen")).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&cancel);
    header.pack_end(&go);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Spalteneditor")).content_width(420).child(&tv).build();
    dialog.set_default_widget(Some(&go));
    let dl = dialog.clone();
    cancel.connect_clicked(move |_| {
        dl.close();
    });
    // the document and view of the moment the dialog opened, used together
    let (w, dl) = (Rc::downgrade(ed), dialog.clone());
    let view = d.active_view();
    let doc = Rc::downgrade(&d);
    go.connect_clicked(move |_| {
        let Some(ed) = w.upgrade() else { return };
        let Some(d) = doc.upgrade() else {
            dl.close();
            return;
        };
        let lead = ["none", "zeros", "spaces"][leading.selected().min(2) as usize];
        let b = [10, 16, 8, 2][base.selected().min(3) as usize];
        let op = if kind.selected() == 0 {
            crate::macro_rec::Op::ColumnInsert { text: Some(text.text().to_string()), start: 0, step: 0, repeat: 0, base: 0, leading: String::new() }
        } else {
            crate::macro_rec::Op::ColumnInsert {
                text: None,
                start: start.value() as i64,
                step: step.value() as i64,
                repeat: repeat.value() as u32,
                base: b,
                leading: lead.into(),
            }
        };
        dl.close();
        ed.recorder.borrow_mut().begin_command(Some(crate::macro_rec::Step { op: op.clone(), scope: crate::macro_rec::Scope::AllCarets }));
        crate::multicursor::play(&ed, &d, &view, &op);
        ed.recorder.borrow_mut().end_command();
        view.grab_focus();
    });
    dialog.present(Some(&ed.window));
}
