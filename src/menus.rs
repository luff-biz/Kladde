// SPDX-License-Identifier: GPL-3.0-or-later
//! Menu models (GNOME style: one main menu with submenus plus popovers in the status bar).

use gtk::gio;
use gtk::prelude::*;

use crate::document::{Enc, Eol};

thread_local! {
    /// shortcut profile the menus are built for (shown next to the entries)
    static PROFILE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// the keys now (profile + own layer), for the menu labels
    static KEYS: std::cell::RefCell<std::collections::HashMap<String, Vec<String>>> = std::cell::RefCell::new(std::collections::HashMap::new());
    /// saved macros (name, key) for the Makro menu
    static MACROS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// "Ausführen": None while switched off, else the saved commands (name, key)
    static RUN: std::cell::RefCell<Option<Vec<(String, String)>>> = const { std::cell::RefCell::new(None) };
    /// round 21: the submenus of the main menu by name – the classic menu bar
    /// is made of these same objects
    static REG: std::cell::RefCell<std::collections::HashMap<String, gio::Menu>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

thread_local! {
    /// round 23: what the main menu was last built from (profile, keys, macros,
    /// commands, language) and what the menu bar was built from
    static MENU_SIG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static BAR_SIG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Round 23: whether the main menu has to be built again. A new menu model on
/// a GtkMenuButton (or GtkPopoverMenuBar) makes new popovers whose memory GTK
/// does not give back (about 370 KB each time) – so it is only built again
/// when something it shows changed, not on every `shortcuts::apply`.
pub fn menu_changed(profile: u32) -> bool {
    let sig = format!(
        "{profile}|{}|{:?}|{:?}|{:?}",
        crate::i18n::language(),
        KEYS.with(|k| {
            let k = k.borrow();
            let mut v: Vec<(&String, &Vec<String>)> = k.iter().collect();
            v.sort();
            format!("{v:?}")
        }),
        MACROS.with(|m| m.borrow().clone()),
        RUN.with(|r| r.borrow().clone())
    );
    MENU_SIG.with(|s| {
        let changed = *s.borrow() != sig;
        if changed {
            *s.borrow_mut() = sig;
        }
        changed
    })
}

/// Round 23: whether the menu bar is older than the main menu (then it is
/// built again from the new submenus); marks it as current.
pub fn bar_outdated() -> bool {
    let main = MENU_SIG.with(|s| s.borrow().clone());
    BAR_SIG.with(|b| {
        let old = *b.borrow() != main;
        *b.borrow_mut() = main;
        old
    })
}

/// A submenu of the main menu ("Datei", "Bearbeiten", … "Hilfe").
pub fn registered(name: &str) -> Option<gio::Menu> {
    REG.with(|r| r.borrow().get(name).cloned())
}

fn register(name: &str, m: &gio::Menu) {
    REG.with(|r| r.borrow_mut().insert(name.to_string(), m.clone()));
}

pub fn set_run_menu(run: Option<Vec<(String, String)>>) {
    RUN.with(|r| *r.borrow_mut() = run);
    // Paket H: the context menu may show saved commands
    crate::ctxmenu::refresh();
}

/// The Ausführen menu: switched off only "Ausführen aktivieren …".
pub fn run_menu() -> gio::Menu {
    let m = gio::Menu::new();
    let Some(saved) = RUN.with(|r| r.borrow().clone()) else {
        m.append_section(None, &section(&[(crate::i18n::t("Ausführen aktivieren …"), "win.run-enable")]));
        return m;
    };
    m.append_section(None, &section(&[(crate::i18n::t("Ausführen …"), "win.run-dialog")]));
    if !saved.is_empty() {
        let s = gio::Menu::new();
        for (i, (name, accel)) in saved.iter().enumerate() {
            let item = gio::MenuItem::new(Some(name), None);
            item.set_action_and_target_value(Some("win.run-saved"), Some(&(i as i32).to_variant()));
            if !accel.is_empty() {
                item.set_attribute_value("accel", Some(&accel.to_variant()));
            }
            s.append_item(&item);
        }
        m.append_section(None, &s);
    }
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("Gespeicherte Befehle verwalten …"), "win.run-manage"),
            (crate::i18n::t("Ausgabe ein/aus"), "win.run-panel"),
            (crate::i18n::t("Laufenden Befehl stoppen"), "win.run-stop"),
        ]),
    );
    m.append_section(None, &section(&[(crate::i18n::t("Im Terminal öffnen"), "win.open-terminal")]));
    m
}

fn section(items: &[(&str, &str)]) -> gio::Menu {
    let m = gio::Menu::new();
    for (label, action) in items {
        // (round 21: every menu label is translated here)
        let item = gio::MenuItem::new(Some(&crate::i18n::t_owned(label)), Some(action));
        if let Some(name) = action.strip_prefix("win.") {
            let own = KEYS.with(|k| k.borrow().get(name).map(|v| v.first().cloned()));
            let key = match own {
                Some(k) => k,
                None => crate::shortcuts::accels_for(PROFILE.get(), name).first().map(|k| k.to_string()),
            };
            if let Some(k) = key {
                item.set_attribute_value("accel", Some(&k.to_variant()));
            }
        }
        m.append_item(&item);
    }
    m
}

/// (checks) the Makro menu offers saved macro `i`
pub fn macro_menu_has(i: usize) -> bool {
    let m = macro_menu();
    (0..m.n_items()).any(|s| {
        m.item_link(s, "section").is_some_and(|sec| {
            (0..sec.n_items()).any(|k| {
                sec.item_attribute_value(k, "action", None).and_then(|v| v.get::<String>()).as_deref() == Some("win.macro-saved")
                    && sec.item_attribute_value(k, "target", None).and_then(|v| v.get::<i32>()) == Some(i as i32)
            })
        })
    })
}

/// (checks) the key a menu entry shows for `action`
pub fn menu_key(action: &str) -> Option<String> {
    let m = section(&[("x", &format!("win.{action}"))]);
    m.item_attribute_value(0, "accel", None).and_then(|v| v.get::<String>())
}

pub fn set_keys(keys: std::collections::HashMap<String, Vec<String>>) {
    KEYS.with(|k| *k.borrow_mut() = keys);
}

pub fn set_macro_menu(m: Vec<(String, String)>) {
    MACROS.with(|x| *x.borrow_mut() = m);
    crate::ctxmenu::refresh();
}

/// The Makro menu: record/play, the saved macros, save/repeat/manage.
pub fn macro_menu() -> gio::Menu {
    let m = gio::Menu::new();
    m.append_section(None, &section(&[(crate::i18n::t("Aufnahme starten/beenden"), "win.macro-record"), (crate::i18n::t("Makro abspielen"), "win.macro-play")]));
    let saved = MACROS.with(|x| x.borrow().clone());
    if !saved.is_empty() {
        let s = gio::Menu::new();
        for (i, (name, accel)) in saved.iter().enumerate() {
            let item = gio::MenuItem::new(Some(name), None);
            item.set_action_and_target_value(Some("win.macro-saved"), Some(&(i as i32).to_variant()));
            if !accel.is_empty() {
                item.set_attribute_value("accel", Some(&accel.to_variant()));
            }
            s.append_item(&item);
        }
        m.append_section(None, &s);
    }
    // Paket F: the shipped macro
    m.append_section(Some(crate::i18n::t("Mitgeliefert")), &section(&[(crate::i18n::t("Leerraum am Zeilenende entfernen und speichern"), "win.macro-trim-save")]));
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("Aktuelles Makro speichern …"), "win.macro-save"),
            (crate::i18n::t("Makro mehrfach ausführen …"), "win.macro-repeat"),
            (crate::i18n::t("Makros verwalten …"), "win.macro-manage"),
        ]),
    );
    m
}

/// Paket F: Ansicht → Ebene einklappen/ausklappen (1–8) and Zu Tab (1–9).
fn levels_and_tabs() -> gio::Menu {
    let fold = gio::Menu::new();
    let unfold = gio::Menu::new();
    for i in 1..=8 {
        fold.append_item(&item(&crate::tr!("Ebene {i}"), &format!("win.fold-level-{i}")));
        unfold.append_item(&item(&crate::tr!("Ebene {i}"), &format!("win.unfold-level-{i}")));
    }
    let tabs = gio::Menu::new();
    for i in 1..=8 {
        tabs.append_item(&item(&crate::tr!("Tab {i}"), &format!("win.tab-{i}")));
    }
    tabs.append_item(&item(crate::i18n::t("Letzter Tab"), "win.tab-9"));
    let s = gio::Menu::new();
    s.append_submenu(Some(crate::i18n::t("Ebene einklappen")), &fold);
    s.append_submenu(Some(crate::i18n::t("Ebene ausklappen")), &unfold);
    s.append_submenu(Some(crate::i18n::t("Zu Tab")), &tabs);
    s
}

/// One entry with the key of its action shown next to it.
fn item(label: &str, action: &str) -> gio::MenuItem {
    let m = section(&[(label, action)]);
    gio::MenuItem::from_model(&m, 0)
}

/// Paket F: Bearbeiten → Bei Auswahl (also in the context menu of the text).
pub fn on_selection_menu() -> gio::Menu {
    section(&[
        (crate::i18n::t("Datei öffnen"), "win.open-selected-file"),
        (crate::i18n::t("Enthaltenden Ordner öffnen"), "win.open-containing-folder"),
        (crate::i18n::t("Im Internet suchen"), "win.search-internet"),
    ])
}

fn sub(label: &'static str, sections: &[gio::Menu]) -> gio::MenuItem {
    let m = gio::Menu::new();
    for s in sections {
        m.append_section(None, s);
    }
    register(label, &m);
    gio::MenuItem::new_submenu(Some(crate::i18n::t(label)), &m)
}

fn sub_of(label: &'static str, m: &gio::Menu) -> gio::MenuItem {
    register(label, m);
    gio::MenuItem::new_submenu(Some(crate::i18n::t(label)), m)
}

pub fn main_menu(profile: u32) -> gio::Menu {
    PROFILE.set(profile);
    let menu = gio::Menu::new();
    menu.append_section(
        None,
        &section(&[
            (crate::i18n::t("Befehlspalette …"), "win.command-palette"),
            (crate::i18n::t("Neuer Tab"), "win.new"),
            (crate::i18n::t("Öffnen …"), "win.open"),
            (crate::i18n::t("Ordner öffnen …"), "win.open-folder"),
            (crate::i18n::t("In Dateien suchen …"), "win.find-in-files"),
        ]),
    );

    let more = gio::Menu::new();
    more.append_item(&sub(
        "Datei",
        &[
            section(&[(crate::i18n::t("Neuer Tab"), "win.new"), (crate::i18n::t("Öffnen …"), "win.open"), (crate::i18n::t("Ordner öffnen …"), "win.open-folder")]),
            section(&[
                (crate::i18n::t("Speichern"), "win.save"),
                (crate::i18n::t("Speichern unter …"), "win.save-as"),
                (crate::i18n::t("Kopie speichern unter …"), "win.save-copy-as"),
                (crate::i18n::t("Alle speichern"), "win.save-all"),
            ]),
            section(&[
                (crate::i18n::t("Datei umbenennen …"), "win.rename-file"),
                (crate::i18n::t("In den Papierkorb verschieben …"), "win.trash-file"),
                (crate::i18n::t("Alle zuletzt geöffneten Dateien öffnen"), "win.open-all-recent"),
            ]),
            section(&[(crate::i18n::t("Neu laden"), "win.reload"), (crate::i18n::t("Im Browser öffnen"), "win.open-browser"), (crate::i18n::t("Drucken …"), "win.print"), (crate::i18n::t("Druckeinstellungen …"), "win.print-settings")]),
            {
                // Paket G: export like NppExport
                let s = gio::Menu::new();
                s.append_item(&sub_of("Exportieren", &section(&[(crate::i18n::t("Als HTML exportieren …"), "win.export-html"), (crate::i18n::t("Als RTF exportieren …"), "win.export-rtf")])));
                s
            },
            section(&[(crate::i18n::t("Sitzung laden …"), "win.session-load"), (crate::i18n::t("Sitzung speichern …"), "win.session-save")]),
            section(&[
                (crate::i18n::t("Tab schließen"), "win.close"),
                (crate::i18n::t("Andere Tabs schließen"), "win.close-others"),
                (crate::i18n::t("Alle Tabs schließen"), "win.close-all"),
                (crate::i18n::t("Unveränderte Tabs schließen"), "win.close-unchanged"),
                (crate::i18n::t("Zuletzt geschlossenen Tab öffnen"), "win.reopen-closed"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Bearbeiten",
        &[
            section(&[(crate::i18n::t("Rückgängig"), "win.undo"), (crate::i18n::t("Wiederholen"), "win.redo")]),
            section(&[
                ("Dateipfad kopieren", "win.copy-path"),
                ("Dateinamen kopieren", "win.copy-filename"),
                (crate::i18n::t("Verzeichnis kopieren"), "win.copy-directory"),
                (crate::i18n::t("Schreibschutz"), "win.toggle-readonly"),
            ]),
            section(&[
                (crate::i18n::t("Zeile duplizieren"), "win.duplicate-line"),
                (crate::i18n::t("Zeile löschen"), "win.delete-line"),
                (crate::i18n::t("Zeile ausschneiden"), "win.cut-line"),
                (crate::i18n::t("Zeile mit Vorzeile tauschen"), "win.transpose-line"),
                (crate::i18n::t("Zeile nach oben"), "win.move-line-up"),
                (crate::i18n::t("Zeile nach unten"), "win.move-line-down"),
                (crate::i18n::t("Leerzeile darüber"), "win.blank-line-above"),
                ("Leerzeile darunter", "win.blank-line-below"),
                (crate::i18n::t("Zeilen teilen"), "win.split-lines"),
                (crate::i18n::t("Zeilen verbinden"), "win.join-lines"),
            ]),
            section(&[
                ("GROSSBUCHSTABEN", "win.uppercase"),
                ("kleinbuchstaben", "win.lowercase"),
                (crate::i18n::t("Wortanfänge groß"), "win.titlecase"),
                (crate::i18n::t("Satzanfang groß"), "win.sentencecase"),
                (crate::i18n::t("Satzanfang groß (Rest unverändert)"), "win.sentencecase-blend"),
                ("iNVERTIEREN", "win.invertcase"),
                (crate::i18n::t("zUfÄlLiG"), "win.randomcase"),
            ]),
            section(&[
                ("Kommentar umschalten", "win.toggle-comment"),
                ("Auskommentieren", "win.comment-add"),
                ("Kommentar entfernen", "win.comment-remove"),
                ("Blockkommentar", "win.block-comment"),
            ]),
            section(&[
                (crate::i18n::t("Alles zwischen passenden Klammern auswählen"), "win.select-between-braces"),
                (crate::i18n::t("Auswahl beginnen/beenden"), "win.begin-end-select"),
                (crate::i18n::t("Spaltenauswahl beginnen/beenden"), "win.begin-end-select-column"),
            ]),
            section(&[(crate::i18n::t("Einrücken"), "win.indent"), (crate::i18n::t("Ausrücken"), "win.unindent")]),
            // Paket G
            section(&[
                (crate::i18n::t("Als HTML kopieren"), "win.copy-html"),
                (crate::i18n::t("Als RTF kopieren"), "win.copy-rtf"),
                (crate::i18n::t("Zwischenablage-Verlauf"), "win.clipboard-history"),
            ]),
            section(&[
                (crate::i18n::t("Tag-Inhalt auswählen"), "win.tag-select-content"),
                (crate::i18n::t("XML/HTML-Tags automatisch schließen"), "win.auto-close-tags"),
            ]),
            section(&[
                (crate::i18n::t("Datum und Uhrzeit (kurz)"), "win.insert-date"),
                (crate::i18n::t("Datum und Uhrzeit (lang)"), "win.insert-date-long"),
                (crate::i18n::t("Datum und Uhrzeit (eigenes Format)"), "win.insert-date-custom"),
            ]),
            {
                // Paket F: Bei Auswahl
                let s = gio::Menu::new();
                s.append_item(&sub_of("Bei Auswahl", &on_selection_menu()));
                s
            },
            section(&[(crate::i18n::t("Befehlspalette …"), "win.command-palette")]),
        ],
    ));
    more.append_item(&sub(
        "Mehrfachauswahl",
        &[
            section(&[
                (crate::i18n::t("Nächstes Vorkommen hinzufügen"), "win.multi-next"),
                (crate::i18n::t("Vorkommen überspringen"), "win.multi-skip"),
                (crate::i18n::t("Alle Vorkommen"), "win.multi-all"),
            ]),
            section(&[(crate::i18n::t("Letzte Mehrfachauswahl zurücknehmen"), "win.undo-last-multi")]),
            section(&[(crate::i18n::t("Groß-/Kleinschreibung beachten"), "win.multi-case"), (crate::i18n::t("Nur ganze Wörter"), "win.multi-word")]),
            section(&[(crate::i18n::t("Spalteneditor …"), "win.column-editor")]),
        ],
    ));
    more.append_item(&sub(
        "Zeilen",
        &[
            section(&[
                (crate::i18n::t("Sortieren (Großbuchstaben zuerst)"), "win.sort-lines"),
                ("Absteigend sortieren", "win.sort-lines-desc"),
                (crate::i18n::t("Sortieren ohne Groß-/Kleinschreibung"), "win.sort-lines-nocase"),
                (crate::i18n::t("Absteigend ohne Groß-/Kleinschreibung"), "win.sort-lines-nocase-desc"),
                ("Nach Zahl sortieren", "win.sort-lines-number"),
                ("Nach Zahl absteigend", "win.sort-lines-number-desc"),
                (crate::i18n::t("Nach Länge sortieren"), "win.sort-lines-length"),
                (crate::i18n::t("Nach Länge absteigend"), "win.sort-lines-length-desc"),
                ("Reihenfolge umkehren", "win.reverse-lines"),
                (crate::i18n::t("Zufällig anordnen"), "win.shuffle-lines"),
            ]),
            section(&[
                (crate::i18n::t("Nach Gebietsschema sortieren"), "win.sort-lines-locale"),
                (crate::i18n::t("Nach Gebietsschema absteigend"), "win.sort-lines-locale-desc"),
                (crate::i18n::t("Als Ganzzahlen sortieren"), "win.sort-lines-integer"),
                (crate::i18n::t("Als Ganzzahlen absteigend"), "win.sort-lines-integer-desc"),
                (crate::i18n::t("Als Dezimalzahlen (Komma) sortieren"), "win.sort-lines-decimal-comma"),
                (crate::i18n::t("Als Dezimalzahlen (Komma) absteigend"), "win.sort-lines-decimal-comma-desc"),
                (crate::i18n::t("Als Dezimalzahlen (Punkt) sortieren"), "win.sort-lines-decimal-dot"),
                (crate::i18n::t("Als Dezimalzahlen (Punkt) absteigend"), "win.sort-lines-decimal-dot-desc"),
            ]),
            section(&[
                (crate::i18n::t("Doppelte Zeilen entfernen"), "win.remove-duplicates"),
                ("Aufeinanderfolgende Duplikate entfernen", "win.remove-consecutive-duplicates"),
                (crate::i18n::t("Leere Zeilen entfernen"), "win.remove-empty-lines"),
                (crate::i18n::t("Leere Zeilen entfernen (auch mit Leerraum)"), "win.remove-blank-lines"),
            ]),
            section(&[
                (crate::i18n::t("Leerraum am Zeilenende entfernen"), "win.trim-trailing"),
                (crate::i18n::t("Leerraum am Zeilenanfang entfernen"), "win.trim-leading"),
                ("Leerraum an beiden Seiten entfernen", "win.trim-both"),
                (crate::i18n::t("Zeilenenden in Leerzeichen umwandeln"), "win.eol-to-space"),
                (crate::i18n::t("Unnötige Leerzeichen und Zeilenenden entfernen"), "win.remove-unneeded-blanks"),
                (crate::i18n::t("Tabs in Leerzeichen umwandeln"), "win.tabs-to-spaces"),
                (crate::i18n::t("Leerzeichen am Zeilenanfang in Tabs umwandeln"), "win.spaces-to-tabs"),
                (crate::i18n::t("Leerzeichen in Tabs umwandeln (alle)"), "win.spaces-to-tabs-all"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Suchen",
        &[
            section(&[
                (crate::i18n::t("Suchen …"), "win.find"),
                (crate::i18n::t("Ersetzen …"), "win.replace"),
                ("Weitersuchen", "win.find-next"),
                (crate::i18n::t("Rückwärts suchen"), "win.find-previous"),
                (crate::i18n::t("Auswahl/Wort suchen (vorwärts)"), "win.select-find-next"),
                (crate::i18n::t("Auswahl/Wort suchen (rückwärts)"), "win.select-find-previous"),
                (crate::i18n::t("Gehe zu …"), "win.goto-line"),
                ("Zur passenden Klammer", "win.goto-brace"),
            ]),
            section(&[(crate::i18n::t("Markieren …"), "win.mark-dialog"), (crate::i18n::t("In Dateien suchen …"), "win.find-in-files")]),
            section(&[(crate::i18n::t("Nächster Rechtschreibfehler"), "win.spell-next"), (crate::i18n::t("Zum passenden Tag springen"), "win.tag-goto-match")]),
            {
                let s = gio::Menu::new();
                s.append_item(&sub_of(
                    "Ergebnisfenster",
                    &section(&[
                        (crate::i18n::t("Ergebnisfenster ein/aus"), "win.results-panel"),
                        (crate::i18n::t("Zeilen kopieren"), "win.results-copy-lines"),
                        (crate::i18n::t("Pfade kopieren"), "win.results-copy-paths"),
                        (crate::i18n::t("Alles einklappen"), "win.results-fold-all"),
                        (crate::i18n::t("Alles aufklappen"), "win.results-unfold-all"),
                        (crate::i18n::t("In Ergebnissen suchen"), "win.results-filter"),
                        (crate::i18n::t("Zeilenumbruch"), "win.results-wrap"),
                        (crate::i18n::t("Nur aktuelle Suche behalten"), "win.results-keep-last"),
                        (crate::i18n::t("Leeren"), "win.results-clear"),
                    ]),
                ));
                s
            },
            section(&[
                (crate::i18n::t("Zur nächsten Änderung"), "win.change-next"),
                (crate::i18n::t("Zur vorherigen Änderung"), "win.change-previous"),
                (crate::i18n::t("Änderungsverlauf löschen"), "win.change-clear"),
            ]),
        ],
    ));
    // the submenus inside "Suchen": bookmarks and style marks
    if let Some(search) = more.item_link(more.n_items() - 1, "submenu").and_downcast::<gio::Menu>() {
        let bm = gio::Menu::new();
        bm.append_section(
            None,
            &section(&[
                (crate::i18n::t("Lesezeichen setzen/entfernen"), "win.bookmark-toggle"),
                (crate::i18n::t("Nächstes Lesezeichen"), "win.bookmark-next"),
                (crate::i18n::t("Vorheriges Lesezeichen"), "win.bookmark-previous"),
                (crate::i18n::t("Alle Lesezeichen entfernen"), "win.bookmark-clear"),
            ]),
        );
        bm.append_section(
            None,
            &section(&[
                (crate::i18n::t("Lesezeichen-Zeilen ausschneiden"), "win.bookmark-cut"),
                (crate::i18n::t("Lesezeichen-Zeilen kopieren"), "win.bookmark-copy"),
                (crate::i18n::t("Lesezeichen-Zeilen löschen"), "win.bookmark-delete"),
                (crate::i18n::t("Durch Zwischenablage ersetzen"), "win.bookmark-paste"),
                (crate::i18n::t("Zeilen ohne Lesezeichen löschen"), "win.bookmark-delete-unmarked"),
                (crate::i18n::t("Lesezeichen umkehren"), "win.bookmark-invert"),
            ]),
        );
        let marks = gio::Menu::new();
        marks.append_section(
            None,
            &section(&[
                (crate::i18n::t("Markieren mit Stil 1"), "win.mark-1"),
                (crate::i18n::t("Markieren mit Stil 2"), "win.mark-2"),
                (crate::i18n::t("Markieren mit Stil 3"), "win.mark-3"),
                (crate::i18n::t("Markieren mit Stil 4"), "win.mark-4"),
                (crate::i18n::t("Markieren mit Stil 5"), "win.mark-5"),
            ]),
        );
        marks.append_section(
            None,
            &section(&[
                ("Stil 1 entfernen", "win.unmark-1"),
                ("Stil 2 entfernen", "win.unmark-2"),
                ("Stil 3 entfernen", "win.unmark-3"),
                ("Stil 4 entfernen", "win.unmark-4"),
                ("Stil 5 entfernen", "win.unmark-5"),
                (crate::i18n::t("Alle Markierungen entfernen"), "win.clear-marks"),
            ]),
        );
        marks.append_section(
            None,
            &section(&[
                (crate::i18n::t("Zur nächsten Stil-Markierung"), "win.mark-next"),
                (crate::i18n::t("Zur vorherigen Stil-Markierung"), "win.mark-previous"),
                (crate::i18n::t("Markierten Text kopieren"), "win.copy-marked"),
            ]),
        );
        let s = gio::Menu::new();
        s.append_submenu(Some(crate::i18n::t("Lesezeichen")), &bm);
        s.append_submenu(Some(crate::i18n::t("Stil-Markierungen")), &marks);
        search.append_section(None, &s);
    }
    more.append_item(&sub(
        "Ansicht",
        &[
            section(&[
                ("Zeilenumbruch", "win.wrap"),
                (crate::i18n::t("Einrückungshilfslinien"), "win.indent-guides"),
                (crate::i18n::t("Rechtschreibprüfung"), "win.spell-check"),
                (crate::i18n::t("Passende Tags hervorheben"), "win.tag-match"),
                ("Dokumentenliste", "win.doc-list"),
                (crate::i18n::t("Fenster …"), "win.windows-dialog"),
                (crate::i18n::t("Stil-Konfigurator …"), "win.style-configurator"),
                (crate::i18n::t("Benutzerdefinierte Sprachen …"), "win.udl-dialog"),
                (crate::i18n::t("Zeilennummern"), "win.line-numbers"),
                (crate::i18n::t("Aktuelle Zeile hervorheben"), "win.highlight-line"),
                (crate::i18n::t("Randlinie anzeigen"), "win.show-margin"),
                (crate::i18n::t("Übersichtskarte"), "win.show-map"),
                (crate::i18n::t("Änderungsverlauf"), "win.change-history"),
                (crate::i18n::t("Lesezeichenspalte"), "win.bookmark-margin"),
            ]),
            {
                // Paket G: Ansicht → Symbol anzeigen
                let s = gio::Menu::new();
                s.append_item(&sub_of(
                    "Symbol anzeigen",
                    &section(&[
                        (crate::i18n::t("Leerzeichen und Tabs anzeigen"), "win.show-whitespace"),
                        (crate::i18n::t("Zeilenenden anzeigen"), "win.show-eol"),
                        (crate::i18n::t("Umbruchsymbol anzeigen"), "win.wrap-symbol"),
                        (crate::i18n::t("Nicht druckbare Zeichen"), "win.show-nonprint"),
                    ]),
                ));
                s
            },
            section(&[
                (crate::i18n::t("In andere Ansicht verschieben"), "win.move-to-other-view"),
                (crate::i18n::t("In andere Ansicht klonen"), "win.clone-view"),
                (crate::i18n::t("Zur anderen Ansicht wechseln"), "win.switch-view"),
                ("Ansichten untereinander", "win.split-vertical"),
            ]),
            section(&[("Senkrechtes Scrollen synchronisieren", "win.sync-vscroll"), ("Waagerechtes Scrollen synchronisieren", "win.sync-hscroll")]),
            section(&[(crate::i18n::t("Überwachen (tail -f)"), "win.monitor"), (crate::i18n::t("Zusammenfassung …"), "win.summary")]),
            section(&[
                (crate::i18n::t("Block einklappen"), "win.fold"),
                (crate::i18n::t("Block ausklappen"), "win.unfold"),
                (crate::i18n::t("Alles einklappen"), "win.fold-all"),
                (crate::i18n::t("Alles ausklappen"), "win.unfold-all"),
            ]),
            section(&[(crate::i18n::t("Zeilen ausblenden"), "win.hide-lines"), (crate::i18n::t("Ausgeblendete Zeilen einblenden"), "win.show-all-lines")]),
            levels_and_tabs(),
            section(&[
                (crate::i18n::t("Vergrößern"), "win.zoom-in"),
                (crate::i18n::t("Verkleinern"), "win.zoom-out"),
                (crate::i18n::t("Originalgröße"), "win.zoom-reset"),
                (crate::i18n::t("Vollbild"), "win.fullscreen"),
                ("Ablenkungsfreier Modus", "win.distraction-free"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Werkzeuge",
        &[
            section(&[("JSON formatieren", "win.json-format"), ("JSON minimieren", "win.json-minify"), (crate::i18n::t("JSON prüfen"), "win.json-check")]),
            section(&[("XML formatieren", "win.xml-format"), ("XML minimieren", "win.xml-minify"), (crate::i18n::t("XML prüfen"), "win.xml-check")]),
            section(&[
                ("Base64 kodieren", "win.base64-encode"),
                ("Base64 dekodieren", "win.base64-decode"),
                ("Base64 kodieren (URL-sicher)", "win.base64url-encode"),
                ("Base64 dekodieren (URL-sicher)", "win.base64url-decode"),
                ("URL kodieren", "win.url-encode"),
                ("URL dekodieren", "win.url-decode"),
                (crate::i18n::t("ASCII → Hex"), "win.hex-encode"),
                (crate::i18n::t("Hex → ASCII"), "win.hex-decode"),
            ]),
            section(&[
                ("MD5", "win.hash-md5"),
                ("SHA-1", "win.hash-sha1"),
                ("SHA-256", "win.hash-sha256"),
                ("SHA-512", "win.hash-sha512"),
                (crate::i18n::t("Prüfsummen von Dateien …"), "win.hash-files"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Vergleichen",
        &[
            section(&[
                (crate::i18n::t("Vergleichen"), "win.compare"),
                (crate::i18n::t("Vergleichen mit …"), "win.compare-with"),
                ("Mit gespeicherter Version vergleichen", "win.compare-saved"),
                ("Mit letztem Commit vergleichen (git)", "win.compare-git"),
            ]),
            section(&[
                (crate::i18n::t("Nächste Abweichung"), "win.compare-next"),
                (crate::i18n::t("Vorherige Abweichung"), "win.compare-previous"),
                (crate::i18n::t("Erste Abweichung"), "win.compare-first"),
                (crate::i18n::t("Letzte Abweichung"), "win.compare-last"),
            ]),
            section(&[
                (crate::i18n::t("Abweichung nach links übernehmen"), "win.compare-take-left"),
                (crate::i18n::t("Abweichung nach rechts übernehmen"), "win.compare-take-right"),
                (crate::i18n::t("Vergleich aktualisieren"), "win.compare-refresh"),
                (crate::i18n::t("Vergleich beenden"), "win.compare-end"),
            ]),
            section(&[
                ("Leerraum ignorieren", "win.compare-ignore-space"),
                (crate::i18n::t("Groß/Klein ignorieren"), "win.compare-ignore-case"),
                ("Zeilenenden ignorieren", "win.compare-ignore-eol"),
            ]),
        ],
    ));
    more.append_item(&sub_of("Ausführen", &run_menu()));
    more.append_item(&sub_of("Makro", &macro_menu()));
    // round 21: Notepad++'s other menus – in the main menu too, so the classic
    // menu bar (made of these same objects) offers nothing the main menu lacks
    more.append_item(&sub_of("Kodierung", &encoding_menu()));
    more.append_item(&sub(
        "Sprache",
        &[
            section(&[(crate::i18n::t("Sprache wählen …"), "win.choose-language")]),
            section(&[
                (crate::i18n::t("Benutzerdefinierte Sprache definieren …"), "win.udl-editor"),
                (crate::i18n::t("Benutzerdefinierte Sprachen …"), "win.udl-dialog"),
                (crate::i18n::t("API-Liste für die Autovervollständigung importieren …"), "win.ac-import"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Einstellungen",
        &[
            section(&[(crate::i18n::t("Einstellungen …"), "win.preferences")]),
            section(&[(crate::i18n::t("Stil-Konfigurator …"), "win.style-configurator"), (crate::i18n::t("Notepad++-Theme importieren …"), "win.theme-import")]),
            section(&[(crate::i18n::t("Kontextmenü anpassen …"), "win.context-menu-config"), (crate::i18n::t("Druckeinstellungen …"), "win.print-settings")]),
            section(&[(crate::i18n::t("Klassische Menüleiste"), "win.classic-menubar")]),
        ],
    ));
    more.append_item(&sub(
        "Fenster",
        &[
            section(&[("Dokumentenliste", "win.doc-list"), (crate::i18n::t("Fenster …"), "win.windows-dialog")]),
            section(&[(crate::i18n::t("Zur anderen Ansicht wechseln"), "win.switch-view"), (crate::i18n::t("In andere Ansicht verschieben"), "win.move-to-other-view")]),
            section(&[(crate::i18n::t("Ordner-Seitenleiste"), "win.sidebar"), (crate::i18n::t("Ergebnisse"), "win.results-panel")]),
            section(&[
                (crate::i18n::t("Hex-Ansicht"), "win.hex-view"),
                (crate::i18n::t("JSON-Baum"), "win.json-tree"),
                (crate::i18n::t("Projekt 1"), "win.project-panel-1"),
                (crate::i18n::t("Projekt 2"), "win.project-panel-2"),
                (crate::i18n::t("Projekt 3"), "win.project-panel-3"),
            ]),
        ],
    ));
    more.append_item(&sub(
        "Hilfe",
        &[
            section(&[(crate::i18n::t("Hilfe"), "win.help"), (crate::i18n::t("Tastenkürzel"), "win.shortcuts")]),
            section(&[("KI-Schnittstelle (MCP)", "win.mcp-info"), (crate::i18n::t("Debug-Info"), "win.debug-info"), (crate::i18n::t("Über Kladde++"), "win.about")]),
        ],
    ));
    menu.append_section(None, &more);

    menu.append_section(
        None,
        &section(&[
            (crate::i18n::t("Einstellungen"), "win.preferences"),
            ("KI-Schnittstelle (MCP)", "win.mcp-info"),
            (crate::i18n::t("Tastenkürzel"), "win.shortcuts"),
            (crate::i18n::t("Über Kladde++"), "win.about"),
        ]),
    );
    menu
}

pub fn tab_menu() -> gio::Menu {
    crate::tabmenu::menu()
}


pub fn search_options_menu() -> gio::Menu {
    let m = gio::Menu::new();
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("Groß-/Kleinschreibung beachten"), "win.search-case"),
            (crate::i18n::t("Nur ganze Wörter"), "win.search-word"),
            (crate::i18n::t("Reguläre Ausdrücke"), "win.search-regex"),
            (crate::i18n::t("„.“ findet Zeilenumbruch (reguläre Ausdrücke)"), "win.search-dotall"),
            (crate::i18n::t("Am Ende von vorn beginnen"), "win.search-wrap"),
            (crate::i18n::t("Erweitert (\\n, \\t, \\x…)"), "win.search-extended"),
            (crate::i18n::t("In Auswahl (Suchen, Zählen, Markieren, Ersetzen)"), "win.search-in-selection"),
        ]),
    );
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("Alle finden im Dokument"), "win.find-all-current"),
            (crate::i18n::t("Alle finden in allen Tabs"), "win.find-all-docs"),
            (crate::i18n::t("In Dateien suchen …"), "win.find-in-files"),
        ]),
    );
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("In allen Tabs ersetzen"), "win.replace-all-docs"),
            (crate::i18n::t("In Dateien ersetzen …"), "win.replace-in-files"),
            (crate::i18n::t("Letztes Ersetzen in Dateien rückgängig machen"), "win.replace-in-files-undo"),
        ]),
    );
    m
}

/// The encodings grouped like Notepad++ (Unicode, Westeuropäisch, Kyrillisch,
/// Asiatisch …): one submenu per group, each with "Speichern als" (the
/// encoding used when saving) and "Mit Kodierung neu laden". (Submenu labels
/// must be unique in a popover menu, so the groups are the submenus.)
pub fn encoding_menu() -> gio::Menu {
    let all = Enc::all();
    let mut groups: Vec<&str> = Vec::new();
    for e in &all {
        if !groups.contains(&e.group()) {
            groups.push(e.group());
        }
    }
    let item = |e: &Enc, action: &str| {
        let item = gio::MenuItem::new(Some(e.label()), None);
        item.set_action_and_target_value(Some(action), Some(&e.id().to_variant()));
        item
    };
    let list = gio::Menu::new();
    for g in &groups {
        let save = gio::Menu::new();
        let reload = gio::Menu::new();
        for e in all.iter().filter(|e| e.group() == *g) {
            save.append_item(&item(e, "win.encoding"));
            reload.append_item(&item(e, "win.reopen-encoding"));
        }
        let sub = gio::Menu::new();
        sub.append_section(Some(crate::i18n::t("Speichern als")), &save);
        sub.append_section(Some(crate::i18n::t("Mit Kodierung neu laden")), &reload);
        list.append_submenu(Some(g), &sub);
    }
    let m = gio::Menu::new();
    m.append_section(Some(crate::i18n::t("Kodierung")), &list);
    m
}

pub fn eol_menu() -> gio::Menu {
    let m = gio::Menu::new();
    let s = gio::Menu::new();
    for e in Eol::ALL {
        let item = gio::MenuItem::new(Some(e.label()), None);
        item.set_action_and_target_value(Some("win.eol"), Some(&e.id().to_variant()));
        s.append_item(&item);
    }
    m.append_section(Some(crate::i18n::t("Zeilenende")), &s);
    m
}

pub fn indent_menu() -> gio::Menu {
    let m = gio::Menu::new();
    m.append_section(None, &section(&[(crate::i18n::t("Leerzeichen statt Tabs"), "win.insert-spaces")]));
    let w = gio::Menu::new();
    for n in [2, 3, 4, 8] {
        let item = gio::MenuItem::new(Some(&n.to_string()), None);
        item.set_action_and_target_value(Some("win.tab-width"), Some(&n.to_string().to_variant()));
        w.append_item(&item);
    }
    m.append_section(Some(crate::i18n::t("Tabbreite")), &w);
    m.append_section(
        None,
        &section(&[
            (crate::i18n::t("Tabs in Leerzeichen umwandeln"), "win.tabs-to-spaces"),
            (crate::i18n::t("Leerzeichen in Tabs umwandeln"), "win.spaces-to-tabs"),
        ]),
    );
    m
}
