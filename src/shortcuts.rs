// SPDX-License-Identifier: GPL-3.0-or-later
//! Keyboard shortcuts: a Notepad++ profile (default, after PowerEditor/src/Parameters.cpp)
//! and a GNOME profile; the shortcuts window and the command palette are built
//! from the same table of real actions.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::editor::Editor;

/// (action, label, section) – every command that appears in the palette.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("new", "Neuer Tab", "Datei"),
    ("open", "Öffnen …", "Datei"),
    ("open-folder", "Ordner öffnen …", "Datei"),
    ("save", "Speichern", "Datei"),
    ("save-as", "Speichern unter …", "Datei"),
    ("save-all", "Alle speichern", "Datei"),
    ("reload", "Neu laden", "Datei"),
    ("print", "Drucken …", "Datei"),
    ("close", "Tab schließen", "Datei"),
    ("close-all", "Alle Tabs schließen", "Datei"),
    ("close-others", "Andere Tabs schließen", "Datei"),
    ("close-left", "Tabs links schließen", "Datei"),
    ("close-right", "Tabs rechts schließen", "Datei"),
    ("close-unchanged", "Unveränderte Tabs schließen", "Datei"),
    ("reopen-closed", "Zuletzt geschlossenen Tab öffnen", "Datei"),
    ("pin-tab", "Tab anheften/lösen", "Datei"),
    ("copy-path", "Dateipfad kopieren", "Datei"),
    ("copy-filename", "Dateinamen kopieren", "Datei"),
    ("copy-directory", "Verzeichnis kopieren", "Datei"),
    ("toggle-readonly", "Schreibschutz ein/aus", "Datei"),
    // Paket F
    ("save-copy-as", "Kopie speichern unter …", "Datei"),
    ("open-all-recent", "Alle zuletzt geöffneten Dateien öffnen", "Datei"),
    ("rename-file", "Datei umbenennen …", "Datei"),
    ("trash-file", "Datei in den Papierkorb verschieben …", "Datei"),
    ("open-selected-file", "Bei Auswahl: Datei öffnen", "Bearbeiten"),
    ("open-containing-folder", "Bei Auswahl: Enthaltenden Ordner öffnen", "Bearbeiten"),
    ("search-internet", "Bei Auswahl: Im Internet suchen", "Bearbeiten"),
    ("begin-end-select", "Auswahl beginnen/beenden", "Bearbeiten"),
    ("begin-end-select-column", "Spaltenauswahl beginnen/beenden", "Bearbeiten"),
    ("undo-last-multi", "Letzte Mehrfachauswahl zurücknehmen", "Bearbeiten"),
    ("indent", "Einrücken", "Bearbeiten"),
    ("unindent", "Ausrücken", "Bearbeiten"),
    ("sort-lines-locale", "Zeilen nach Gebietsschema sortieren", "Zeilen"),
    ("sort-lines-locale-desc", "Zeilen nach Gebietsschema absteigend sortieren", "Zeilen"),
    ("sort-lines-integer", "Zeilen als Ganzzahlen sortieren", "Zeilen"),
    ("sort-lines-integer-desc", "Zeilen als Ganzzahlen absteigend sortieren", "Zeilen"),
    ("sort-lines-decimal-comma", "Zeilen als Dezimalzahlen (Komma) sortieren", "Zeilen"),
    ("sort-lines-decimal-comma-desc", "Zeilen als Dezimalzahlen (Komma) absteigend sortieren", "Zeilen"),
    ("sort-lines-decimal-dot", "Zeilen als Dezimalzahlen (Punkt) sortieren", "Zeilen"),
    ("sort-lines-decimal-dot-desc", "Zeilen als Dezimalzahlen (Punkt) absteigend sortieren", "Zeilen"),
    ("spaces-to-tabs-all", "Leerzeichen in Tabs umwandeln (alle)", "Zeilen"),
    ("tab-1", "Zu Tab 1", "Ansicht"),
    ("tab-2", "Zu Tab 2", "Ansicht"),
    ("tab-3", "Zu Tab 3", "Ansicht"),
    ("tab-4", "Zu Tab 4", "Ansicht"),
    ("tab-5", "Zu Tab 5", "Ansicht"),
    ("tab-6", "Zu Tab 6", "Ansicht"),
    ("tab-7", "Zu Tab 7", "Ansicht"),
    ("tab-8", "Zu Tab 8", "Ansicht"),
    ("tab-9", "Zum letzten Tab", "Ansicht"),
    ("macro-trim-save", "Leerraum am Zeilenende entfernen und speichern", "Makro"),
    // Paket G
    ("spell-check", "Rechtschreibprüfung ein/aus (Dokument)", "Ansicht"),
    ("spell-next", "Nächster Rechtschreibfehler", "Suchen"),
    ("tag-goto-match", "Zum passenden Tag springen", "Suchen"),
    ("tag-select-content", "Tag-Inhalt auswählen", "Bearbeiten"),
    ("auto-close-tags", "XML/HTML-Tags automatisch schließen", "Bearbeiten"),
    ("tag-match", "Passende Tags hervorheben", "Ansicht"),
    ("show-nonprint", "Nicht druckbare Zeichen anzeigen", "Ansicht"),
    ("export-html", "Als HTML exportieren …", "Datei"),
    ("export-rtf", "Als RTF exportieren …", "Datei"),
    ("copy-html", "Als HTML kopieren", "Bearbeiten"),
    ("copy-rtf", "Als RTF kopieren", "Bearbeiten"),
    ("clipboard-history", "Zwischenablage-Verlauf", "Bearbeiten"),
    ("results-clear", "Ergebnisfenster leeren", "Suchen"),
    ("results-keep-last", "Nur aktuelle Suche behalten", "Suchen"),
    ("results-fold-all", "Ergebnisse: alles einklappen", "Suchen"),
    ("results-unfold-all", "Ergebnisse: alles aufklappen", "Suchen"),
    ("results-copy-lines", "Ergebnisse: Zeilen kopieren", "Suchen"),
    ("results-copy-paths", "Ergebnisse: Pfade kopieren", "Suchen"),
    ("results-filter", "In Ergebnissen suchen", "Suchen"),
    ("results-wrap", "Ergebnisse: Zeilenumbruch", "Suchen"),
    ("undo", "Rückgängig", "Bearbeiten"),
    ("redo", "Wiederholen", "Bearbeiten"),
    ("duplicate-line", "Zeile duplizieren", "Bearbeiten"),
    ("delete-line", "Zeile löschen", "Bearbeiten"),
    ("cut-line", "Zeile ausschneiden", "Bearbeiten"),
    ("transpose-line", "Zeile mit Vorzeile tauschen", "Bearbeiten"),
    ("split-lines", "Zeilen teilen (an der Randlinie)", "Bearbeiten"),
    ("join-lines", "Zeilen verbinden", "Bearbeiten"),
    ("move-line-up", "Zeile nach oben", "Bearbeiten"),
    ("move-line-down", "Zeile nach unten", "Bearbeiten"),
    ("blank-line-above", "Leerzeile darüber einfügen", "Bearbeiten"),
    ("blank-line-below", "Leerzeile darunter einfügen", "Bearbeiten"),
    ("sort-lines", "Zeilen sortieren (lexikografisch, Großbuchstaben zuerst)", "Zeilen"),
    ("sort-lines-desc", "Zeilen absteigend sortieren", "Zeilen"),
    ("sort-lines-nocase", "Zeilen sortieren (ohne Groß-/Kleinschreibung)", "Zeilen"),
    ("sort-lines-nocase-desc", "Zeilen absteigend sortieren (ohne Groß-/Kleinschreibung)", "Zeilen"),
    ("sort-lines-number", "Zeilen nach Zahl sortieren", "Zeilen"),
    ("sort-lines-number-desc", "Zeilen nach Zahl absteigend sortieren", "Zeilen"),
    ("sort-lines-length", "Zeilen nach Länge sortieren", "Zeilen"),
    ("sort-lines-length-desc", "Zeilen nach Länge absteigend sortieren", "Zeilen"),
    ("reverse-lines", "Reihenfolge umkehren", "Zeilen"),
    ("shuffle-lines", "Zeilen zufällig anordnen", "Zeilen"),
    ("remove-duplicates", "Doppelte Zeilen entfernen", "Zeilen"),
    ("remove-consecutive-duplicates", "Aufeinanderfolgende doppelte Zeilen entfernen", "Zeilen"),
    ("remove-empty-lines", "Leere Zeilen entfernen", "Zeilen"),
    ("remove-blank-lines", "Leere Zeilen entfernen (auch mit Leerraum)", "Zeilen"),
    ("trim-trailing", "Leerraum am Zeilenende entfernen", "Zeilen"),
    ("trim-leading", "Leerraum am Zeilenanfang entfernen", "Zeilen"),
    ("trim-both", "Leerraum an beiden Zeilenseiten entfernen", "Zeilen"),
    ("eol-to-space", "Zeilenenden in Leerzeichen umwandeln", "Zeilen"),
    ("remove-unneeded-blanks", "Unnötige Leerzeichen und Zeilenenden entfernen", "Zeilen"),
    ("tabs-to-spaces", "Tabs in Leerzeichen umwandeln", "Zeilen"),
    ("spaces-to-tabs", "Leerzeichen am Zeilenanfang in Tabs umwandeln", "Zeilen"),
    ("uppercase", "GROSSBUCHSTABEN", "Bearbeiten"),
    ("lowercase", "kleinbuchstaben", "Bearbeiten"),
    ("titlecase", "Wortanfänge groß", "Bearbeiten"),
    ("sentencecase", "Satzanfang groß", "Bearbeiten"),
    ("sentencecase-blend", "Satzanfang groß (Rest unverändert)", "Bearbeiten"),
    ("invertcase", "Groß/klein iNVERTIEREN", "Bearbeiten"),
    ("randomcase", "Groß/klein zUfÄlLiG", "Bearbeiten"),
    ("toggle-comment", "Kommentar umschalten", "Bearbeiten"),
    ("comment-add", "Zeilen auskommentieren", "Bearbeiten"),
    ("comment-remove", "Kommentar entfernen", "Bearbeiten"),
    ("block-comment", "Blockkommentar", "Bearbeiten"),
    ("insert-date", "Datum und Uhrzeit einfügen (kurz)", "Bearbeiten"),
    ("insert-date-long", "Datum und Uhrzeit einfügen (lang)", "Bearbeiten"),
    ("insert-date-custom", "Datum und Uhrzeit einfügen (eigenes Format)", "Bearbeiten"),
    ("select-between-braces", "Alles zwischen passenden Klammern auswählen", "Bearbeiten"),
    ("find", "Suchen …", "Suchen"),
    ("replace", "Ersetzen …", "Suchen"),
    ("find-next", "Weitersuchen", "Suchen"),
    ("find-previous", "Rückwärts suchen", "Suchen"),
    ("select-find-next", "Auswahl/Wort suchen (vorwärts)", "Suchen"),
    ("select-find-previous", "Auswahl/Wort suchen (rückwärts)", "Suchen"),
    ("mark-dialog", "Markieren …", "Suchen"),
    ("mark-next", "Zur nächsten Stil-Markierung", "Suchen"),
    ("mark-previous", "Zur vorherigen Stil-Markierung", "Suchen"),
    ("copy-marked", "Markierten Text kopieren", "Suchen"),
    ("goto-line", "Gehe zu Zeile …", "Suchen"),
    ("find-in-files", "In Dateien suchen …", "Suchen"),
    ("replace-in-files", "In Dateien ersetzen …", "Suchen"),
    ("replace-in-files-undo", "Letztes Ersetzen in Dateien rückgängig machen", "Suchen"),
    ("find-all-current", "Alle finden im aktuellen Dokument", "Suchen"),
    ("find-all-docs", "Alle finden in allen Dokumenten", "Suchen"),
    ("result-next", "Nächster Treffer im Ergebnisfenster", "Suchen"),
    ("result-previous", "Vorheriger Treffer im Ergebnisfenster", "Suchen"),
    ("results-panel", "Ergebnisfenster ein/aus", "Suchen"),
    ("mark-1", "Markieren mit Stil 1", "Markieren"),
    ("mark-2", "Markieren mit Stil 2", "Markieren"),
    ("mark-3", "Markieren mit Stil 3", "Markieren"),
    ("mark-4", "Markieren mit Stil 4", "Markieren"),
    ("mark-5", "Markieren mit Stil 5", "Markieren"),
    ("unmark-1", "Stil-Markierung 1 entfernen", "Markieren"),
    ("unmark-2", "Stil-Markierung 2 entfernen", "Markieren"),
    ("unmark-3", "Stil-Markierung 3 entfernen", "Markieren"),
    ("unmark-4", "Stil-Markierung 4 entfernen", "Markieren"),
    ("unmark-5", "Stil-Markierung 5 entfernen", "Markieren"),
    ("clear-marks", "Alle Markierungen entfernen", "Markieren"),
    ("goto-brace", "Zur passenden Klammer", "Suchen"),
    ("bookmark-toggle", "Lesezeichen setzen/entfernen", "Suchen"),
    ("bookmark-next", "Nächstes Lesezeichen", "Suchen"),
    ("bookmark-previous", "Vorheriges Lesezeichen", "Suchen"),
    ("bookmark-clear", "Alle Lesezeichen entfernen", "Suchen"),
    ("bookmark-cut", "Lesezeichen-Zeilen ausschneiden", "Lesezeichen"),
    ("bookmark-copy", "Lesezeichen-Zeilen kopieren", "Lesezeichen"),
    ("bookmark-delete", "Lesezeichen-Zeilen löschen", "Lesezeichen"),
    ("bookmark-paste", "Lesezeichen-Zeilen durch Zwischenablage ersetzen", "Lesezeichen"),
    ("bookmark-delete-unmarked", "Zeilen ohne Lesezeichen löschen", "Lesezeichen"),
    ("bookmark-invert", "Lesezeichen umkehren", "Lesezeichen"),
    ("wrap", "Zeilenumbruch", "Ansicht"),
    ("show-whitespace", "Leerzeichen und Tabs anzeigen", "Ansicht"),
    ("line-numbers", "Zeilennummern", "Ansicht"),
    ("show-map", "Übersichtskarte", "Ansicht"),
    ("indent-guides", "Einrückungshilfslinien", "Ansicht"),
    ("doc-list", "Dokumentenliste", "Ansicht"),
    ("style-configurator", "Stil-Konfigurator …", "Ansicht"),
    // Paket H
    ("udl-editor", "Benutzerdefinierte Sprache definieren …", "Ansicht"),
    ("hex-view", "Hex-Ansicht", "Ansicht"),
    ("json-tree", "JSON-Baum", "Ansicht"),
    ("project-panel-1", "Projekt 1", "Ansicht"),
    ("project-panel-2", "Projekt 2", "Ansicht"),
    ("project-panel-3", "Projekt 3", "Ansicht"),
    ("context-menu-config", "Kontextmenü anpassen …", "Allgemein"),
    ("print-settings", "Druckeinstellungen …", "Datei"),
    ("debug-info", "Debug-Info", "Allgemein"),
    ("theme-import", "Notepad++-Theme importieren …", "Ansicht"),
    ("windows-dialog", "Fenster …", "Ansicht"),
    ("show-eol", "Zeilenenden anzeigen (CR LF / LF / CR)", "Ansicht"),
    ("wrap-symbol", "Umbruchsymbol anzeigen", "Ansicht"),
    ("sidebar", "Seitenleiste (Ordner, Funktionsliste)", "Ansicht"),
    ("clone-view", "In andere Ansicht klonen", "Ansicht"),
    ("move-to-other-view", "In andere Ansicht verschieben", "Ansicht"),
    ("switch-view", "Zur anderen Ansicht wechseln", "Ansicht"),
    ("split-vertical", "Ansichten untereinander statt nebeneinander", "Ansicht"),
    ("sync-vscroll", "Senkrechtes Scrollen synchronisieren", "Ansicht"),
    ("sync-hscroll", "Waagerechtes Scrollen synchronisieren", "Ansicht"),
    ("choose-language", "Sprache wählen …", "Ansicht"),
    ("monitor", "Überwachen (tail -f)", "Ansicht"),
    ("summary", "Zusammenfassung …", "Ansicht"),
    ("json-format", "JSON formatieren", "Werkzeuge"),
    ("json-minify", "JSON minimieren", "Werkzeuge"),
    ("json-check", "JSON prüfen", "Werkzeuge"),
    ("xml-format", "XML formatieren", "Werkzeuge"),
    ("xml-minify", "XML minimieren", "Werkzeuge"),
    ("xml-check", "XML prüfen (Wohlgeformtheit)", "Werkzeuge"),
    ("base64-encode", "Base64 kodieren", "Werkzeuge"),
    ("base64-decode", "Base64 dekodieren", "Werkzeuge"),
    ("base64url-encode", "Base64 kodieren (URL-sicher)", "Werkzeuge"),
    ("base64url-decode", "Base64 dekodieren (URL-sicher)", "Werkzeuge"),
    ("url-encode", "URL kodieren", "Werkzeuge"),
    ("url-decode", "URL dekodieren", "Werkzeuge"),
    ("hex-encode", "ASCII → Hex", "Werkzeuge"),
    ("hex-decode", "Hex → ASCII", "Werkzeuge"),
    ("hash-md5", "MD5 der Auswahl/des Dokuments", "Werkzeuge"),
    ("hash-sha1", "SHA-1 der Auswahl/des Dokuments", "Werkzeuge"),
    ("hash-sha256", "SHA-256 der Auswahl/des Dokuments", "Werkzeuge"),
    ("hash-sha512", "SHA-512 der Auswahl/des Dokuments", "Werkzeuge"),
    ("hash-files", "Prüfsummen von Dateien …", "Werkzeuge"),
    ("multi-next", "Mehrfachauswahl: nächstes Vorkommen hinzufügen", "Bearbeiten"),
    ("multi-skip", "Mehrfachauswahl: Vorkommen überspringen", "Bearbeiten"),
    ("multi-all", "Mehrfachauswahl: alle Vorkommen", "Bearbeiten"),
    ("column-editor", "Spalteneditor …", "Bearbeiten"),
    ("fullscreen", "Vollbild", "Ansicht"),
    ("udl-dialog", "Benutzerdefinierte Sprachen (UDL) …", "Ansicht"),
    ("classic-menubar", "Klassische Menüleiste ein/aus", "Ansicht"),
    ("help", "Hilfe", "Hilfe"),
    ("complete-path", "Pfad vervollständigen", "Bearbeiten"),
    ("change-history", "Änderungsverlauf anzeigen", "Ansicht"),
    ("bookmark-margin", "Lesezeichenspalte anzeigen", "Ansicht"),
    ("hide-lines", "Zeilen ausblenden", "Ansicht"),
    ("distraction-free", "Ablenkungsfreier Modus", "Ansicht"),
    ("show-all-lines", "Ausgeblendete Zeilen einblenden", "Ansicht"),
    ("change-next", "Zur nächsten Änderung", "Suchen"),
    ("change-previous", "Zur vorherigen Änderung", "Suchen"),
    ("change-clear", "Änderungsverlauf löschen", "Suchen"),
    ("show-calltip", "Parameterhinweis zeigen", "Bearbeiten"),
    ("ac-import", "API-Liste für die Autovervollständigung importieren …", "Bearbeiten"),
    ("zoom-in", "Vergrößern", "Ansicht"),
    ("zoom-out", "Verkleinern", "Ansicht"),
    ("zoom-reset", "Originalgröße", "Ansicht"),
    ("fold", "Block falten", "Falten"),
    ("unfold", "Block entfalten", "Falten"),
    ("fold-all", "Alles falten", "Falten"),
    ("unfold-all", "Alles entfalten", "Falten"),
    ("fold-level-1", "Ebene 1 falten", "Falten"),
    ("fold-level-2", "Ebene 2 falten", "Falten"),
    ("fold-level-3", "Ebene 3 falten", "Falten"),
    ("fold-level-4", "Ebene 4 falten", "Falten"),
    ("fold-level-5", "Ebene 5 falten", "Falten"),
    ("fold-level-6", "Ebene 6 falten", "Falten"),
    ("fold-level-7", "Ebene 7 falten", "Falten"),
    ("fold-level-8", "Ebene 8 falten", "Falten"),
    ("unfold-level-1", "Ebene 1 entfalten", "Falten"),
    ("unfold-level-2", "Ebene 2 entfalten", "Falten"),
    ("unfold-level-3", "Ebene 3 entfalten", "Falten"),
    ("unfold-level-4", "Ebene 4 entfalten", "Falten"),
    ("unfold-level-5", "Ebene 5 entfalten", "Falten"),
    ("unfold-level-6", "Ebene 6 entfalten", "Falten"),
    ("unfold-level-7", "Ebene 7 entfalten", "Falten"),
    ("unfold-level-8", "Ebene 8 entfalten", "Falten"),
    ("macro-record", "Makro aufnehmen/beenden", "Makro"),
    ("macro-play", "Makro abspielen", "Makro"),
    ("macro-save", "Aktuelles Makro speichern …", "Makro"),
    ("macro-repeat", "Makro mehrfach ausführen …", "Makro"),
    ("macro-manage", "Makros verwalten …", "Makro"),
    ("command-palette", "Befehlspalette", "Allgemein"),
    ("preferences", "Einstellungen", "Allgemein"),
    ("shortcuts", "Tastenkürzel", "Allgemein"),
    ("mcp-info", "KI-Schnittstelle (MCP)", "Allgemein"),
    ("about", "Über Kladde++", "Allgemein"),
    ("open-browser", "Im Browser öffnen", "Datei"),
    ("session-load", "Sitzung laden …", "Datei"),
    ("session-save", "Sitzung speichern …", "Datei"),
    ("compare", "Vergleichen (mit dem Tab der anderen Ansicht)", "Vergleichen"),
    ("compare-with", "Vergleichen mit …", "Vergleichen"),
    ("compare-saved", "Mit gespeicherter Version vergleichen", "Vergleichen"),
    ("compare-git", "Mit letztem Commit vergleichen (git)", "Vergleichen"),
    ("compare-end", "Vergleich beenden", "Vergleichen"),
    ("compare-refresh", "Vergleich aktualisieren", "Vergleichen"),
    ("compare-next", "Nächste Abweichung", "Vergleichen"),
    ("compare-previous", "Vorherige Abweichung", "Vergleichen"),
    ("compare-first", "Erste Abweichung", "Vergleichen"),
    ("compare-last", "Letzte Abweichung", "Vergleichen"),
    ("compare-take-left", "Abweichung nach links übernehmen", "Vergleichen"),
    ("compare-take-right", "Abweichung nach rechts übernehmen", "Vergleichen"),
    ("compare-ignore-space", "Vergleichen: Leerraum ignorieren", "Vergleichen"),
    ("compare-ignore-case", "Vergleichen: Groß/Klein ignorieren", "Vergleichen"),
    ("compare-ignore-eol", "Vergleichen: Zeilenenden ignorieren", "Vergleichen"),
    // "Ausführen": only shown while switched on (Preferences → Ausführen)
    ("run-dialog", "Ausführen …", "Ausführen"),
    ("run-manage", "Gespeicherte Befehle verwalten …", "Ausführen"),
    ("run-stop", "Laufenden Befehl stoppen", "Ausführen"),
    ("run-panel", "Ausgabe ein/aus", "Ausführen"),
    ("open-terminal", "Im Terminal öffnen", "Ausführen"),
    ("run-enable", "Ausführen aktivieren …", "Ausführen"),
];

/// Notepad++ shortcuts (PowerEditor/src/Parameters.cpp).
const NOTEPADPP: &[(&str, &[&str])] = &[
    ("multi-next", &["<Ctrl><Alt>n"]),
    ("multi-skip", &["<Ctrl><Alt>k"]),
    ("multi-all", &["<Ctrl><Alt><Shift>d"]),
    ("column-editor", &["<Alt>c"]),
    ("new", &["<Ctrl>n"]),
    ("open", &["<Ctrl>o"]),
    ("open-folder", &["<Ctrl><Shift>o"]),
    ("save", &["<Ctrl>s"]),
    ("save-as", &["<Ctrl><Alt>s"]),
    ("save-all", &["<Ctrl><Shift>s"]),
    ("reload", &["<Ctrl>r"]),
    ("print", &["<Ctrl>p"]),
    ("close", &["<Ctrl>w", "<Ctrl>F4"]),
    ("close-all", &["<Ctrl><Shift>w"]),
    ("reopen-closed", &["<Ctrl><Shift>t"]),
    ("redo", &["<Ctrl>y"]),
    ("duplicate-line", &["<Ctrl>d"]),
    ("delete-line", &["<Ctrl><Shift>l"]),
    ("cut-line", &["<Ctrl>l"]),
    ("transpose-line", &["<Ctrl>t"]),
    ("split-lines", &["<Ctrl>i"]),
    ("join-lines", &["<Ctrl>j"]),
    ("move-line-up", &["<Ctrl><Shift>Up"]),
    ("move-line-down", &["<Ctrl><Shift>Down"]),
    ("blank-line-above", &["<Ctrl><Alt>Return"]),
    ("blank-line-below", &["<Ctrl><Alt><Shift>Return"]),
    // as in Notepad++ (IBus may take Ctrl+Shift+U for Unicode input: see README;
    // the GNOME profile has Ctrl+Alt+U for UPPERCASE as well)
    ("uppercase", &["<Ctrl><Shift>u"]),
    ("lowercase", &["<Ctrl>u"]),
    ("titlecase", &["<Alt>u"]),
    ("sentencecase", &["<Ctrl><Alt>u"]),
    ("sentencecase-blend", &["<Ctrl><Alt><Shift>u"]),
    ("invertcase", &["<Ctrl><Alt>i"]),
    // random case has no key: Ctrl+Alt+R is "text direction RTL" in Notepad++
    ("select-between-braces", &["<Ctrl><Alt>b"]),
    ("select-find-next", &["<Ctrl>F3"]),
    ("select-find-previous", &["<Ctrl><Shift>F3"]),
    ("toggle-comment", &["<Ctrl>q"]),
    ("comment-add", &["<Ctrl>k"]),
    ("comment-remove", &["<Ctrl><Shift>k"]),
    ("block-comment", &["<Ctrl><Shift>q"]),
    ("insert-date", &["<Ctrl>F5"]),
    ("find", &["<Ctrl>f"]),
    ("replace", &["<Ctrl>h"]),
    ("find-next", &["F3"]),
    ("find-previous", &["<Shift>F3"]),
    ("goto-line", &["<Ctrl>g"]),
    ("goto-brace", &["<Ctrl>b"]),
    ("find-in-files", &["<Ctrl><Shift>f"]),
    ("result-next", &["F4"]),
    ("result-previous", &["<Shift>F4"]),
    // Notepad++: Ctrl+M opens "Mark"
    ("mark-dialog", &["<Ctrl>m"]),
    ("clear-marks", &["<Ctrl><Shift>m"]),
    ("bookmark-toggle", &["<Ctrl>F2"]),
    ("bookmark-next", &["F2"]),
    ("bookmark-previous", &["<Shift>F2"]),
    // Notepad++: F8 "Zur anderen Ansicht wechseln" (cloning has no key)
    ("switch-view", &["F8"]),
    ("sidebar", &["F9"]),
    ("fullscreen", &["F11"]),
    ("complete-path", &["<Ctrl><Alt>space"]),
    ("show-calltip", &["<Ctrl><Shift>space"]),
    ("hide-lines", &["<Alt>h"]),
    ("distraction-free", &["<Shift>F11"]),
    // issue #31: F1 is "About" as in Notepad++ (the help: „?“ → „Hilfe“; in
    // the GNOME profile F1 stays the help, as in GNOME applications)
    ("about", &["F1"]),
    ("spell-next", &["<Shift>F7"]),
    ("zoom-in", &["<Ctrl>plus", "<Ctrl>KP_Add"]),
    ("zoom-out", &["<Ctrl>minus", "<Ctrl>KP_Subtract"]),
    ("zoom-reset", &["<Ctrl>KP_Divide", "<Ctrl>0"]),
    ("fold", &["<Ctrl><Alt>f"]),
    ("unfold", &["<Ctrl><Alt><Shift>f"]),
    ("fold-all", &["<Alt>0"]),
    ("unfold-all", &["<Alt><Shift>0"]),
    ("fold-level-1", &["<Alt>1"]),
    ("fold-level-2", &["<Alt>2"]),
    ("fold-level-3", &["<Alt>3"]),
    ("fold-level-4", &["<Alt>4"]),
    ("fold-level-5", &["<Alt>5"]),
    ("fold-level-6", &["<Alt>6"]),
    ("fold-level-7", &["<Alt>7"]),
    ("fold-level-8", &["<Alt>8"]),
    ("unfold-level-1", &["<Alt><Shift>1"]),
    ("unfold-level-2", &["<Alt><Shift>2"]),
    ("unfold-level-3", &["<Alt><Shift>3"]),
    ("unfold-level-4", &["<Alt><Shift>4"]),
    ("unfold-level-5", &["<Alt><Shift>5"]),
    ("unfold-level-6", &["<Alt><Shift>6"]),
    ("unfold-level-7", &["<Alt><Shift>7"]),
    ("unfold-level-8", &["<Alt><Shift>8"]),
    ("macro-record", &["<Ctrl><Shift>r"]),
    // Notepad++: Ctrl+Shift+P plays the macro; the palette (not in Notepad++) gets Ctrl+Alt+P
    ("macro-play", &["<Ctrl><Shift>p"]),
    ("command-palette", &["<Ctrl><Alt>p"]),
    ("preferences", &["<Ctrl>comma"]),
    ("shortcuts", &["<Ctrl>question"]),
    // Notepad++: F5 "Run…"
    ("run-dialog", &["F5"]),
    // Vergleichen (keys like the Compare plugin where free)
    ("compare", &["<Ctrl><Alt>c"]),
    ("compare-end", &["<Ctrl><Alt>x"]),
    ("compare-next", &["<Alt>Page_Down"]),
    ("compare-previous", &["<Alt>Page_Up"]),
    ("compare-first", &["<Ctrl><Alt>Page_Up"]),
    ("compare-last", &["<Ctrl><Alt>Page_Down"]),
    ("compare-saved", &["<Ctrl><Alt>d"]),
    ("compare-git", &["<Ctrl><Alt>g"]),
];

/// GNOME-style shortcuts (as in earlier Kladde++ versions).
const GNOME: &[(&str, &[&str])] = &[
    ("multi-next", &["<Ctrl><Alt>n"]),
    ("multi-skip", &["<Ctrl><Alt>k"]),
    ("multi-all", &["<Ctrl><Alt><Shift>d"]),
    ("column-editor", &["<Alt>c"]),
    ("new", &["<Ctrl>n", "<Ctrl>t"]),
    ("open", &["<Ctrl>o"]),
    ("open-folder", &["<Ctrl><Shift>o"]),
    ("save", &["<Ctrl>s"]),
    ("save-as", &["<Ctrl><Shift>s"]),
    ("save-all", &["<Ctrl><Alt>s"]),
    ("print", &["<Ctrl>p"]),
    ("close", &["<Ctrl>w"]),
    ("close-all", &["<Ctrl><Shift>w"]),
    ("reopen-closed", &["<Ctrl><Shift>t"]),
    ("duplicate-line", &["<Ctrl>d"]),
    ("delete-line", &["<Ctrl><Shift>l"]),
    ("move-line-up", &["<Alt>Up"]),
    ("move-line-down", &["<Alt>Down"]),
    ("join-lines", &["<Ctrl>j"]),
    // Ctrl+Shift+U is often taken by IBus: Ctrl+Alt+U as well
    ("uppercase", &["<Ctrl><Shift>u", "<Ctrl><Alt>u"]),
    ("lowercase", &["<Ctrl>u"]),
    ("toggle-comment", &["<Ctrl>k"]),
    ("insert-date", &["F5"]),
    ("find", &["<Ctrl>f"]),
    ("replace", &["<Ctrl>h"]),
    ("find-next", &["F3", "<Ctrl>g"]),
    ("find-previous", &["<Shift>F3", "<Ctrl><Shift>g"]),
    ("goto-line", &["<Ctrl>i", "<Ctrl>l"]),
    ("goto-brace", &["<Ctrl>b"]),
    ("find-in-files", &["<Ctrl><Shift>f"]),
    ("result-next", &["F4"]),
    ("result-previous", &["<Shift>F4"]),
    ("mark-dialog", &["<Ctrl>m"]),
    ("clear-marks", &["<Ctrl><Shift>m"]),
    ("bookmark-toggle", &["<Ctrl>F2"]),
    ("bookmark-next", &["F2"]),
    ("bookmark-previous", &["<Shift>F2"]),
    ("clone-view", &["F8"]),
    ("switch-view", &["<Ctrl>F8"]),
    ("select-find-next", &["<Ctrl>F3"]),
    ("select-find-previous", &["<Ctrl><Shift>F3"]),
    ("select-between-braces", &["<Ctrl><Alt>b"]),
    ("wrap", &["<Alt>z"]),
    ("sidebar", &["F9"]),
    ("fullscreen", &["F11"]),
    ("complete-path", &["<Ctrl><Alt>space"]),
    ("show-calltip", &["<Ctrl><Shift>space"]),
    ("hide-lines", &["<Alt>h"]),
    ("distraction-free", &["<Shift>F11"]),
    ("help", &["F1"]),
    ("spell-next", &["<Shift>F7"]),
    ("zoom-in", &["<Ctrl>plus", "<Ctrl>equal", "<Ctrl>KP_Add"]),
    ("zoom-out", &["<Ctrl>minus", "<Ctrl>KP_Subtract"]),
    ("zoom-reset", &["<Ctrl>0", "<Ctrl>KP_0"]),
    ("fold", &["<Ctrl><Shift>bracketleft"]),
    ("unfold", &["<Ctrl><Shift>bracketright"]),
    // Alt+0…9 switch tabs in this profile
    ("fold-all", &["<Ctrl><Alt>bracketleft"]),
    ("unfold-all", &["<Ctrl><Alt>bracketright"]),
    ("macro-record", &["<Ctrl><Shift>r"]),
    ("macro-play", &["<Ctrl><Alt>p"]),
    ("command-palette", &["<Ctrl><Shift>p"]),
    ("preferences", &["<Ctrl>comma"]),
    ("shortcuts", &["<Ctrl>question"]),
    // Vergleichen (keys like the Compare plugin where free)
    ("compare", &["<Ctrl><Alt>c"]),
    ("compare-end", &["<Ctrl><Alt>x"]),
    ("compare-next", &["<Alt>Page_Down"]),
    ("compare-previous", &["<Alt>Page_Up"]),
    ("compare-first", &["<Ctrl><Alt>Page_Up"]),
    ("compare-last", &["<Ctrl><Alt>Page_Down"]),
    ("compare-saved", &["<Ctrl><Alt>d"]),
    ("compare-git", &["<Ctrl><Alt>g"]),
];

pub fn profile(id: u32) -> &'static [(&'static str, &'static [&'static str])] {
    if id == 1 {
        GNOME
    } else {
        NOTEPADPP
    }
}

pub fn accels_for(profile_id: u32, action: &str) -> &'static [&'static str] {
    profile(profile_id).iter().find(|(a, _)| *a == action).map(|(_, k)| *k).unwrap_or(&[])
}

/// True when the key is a shortcut of the profile (the macro recorder then
/// records the command, not the key).
pub fn is_bound(s: &crate::settings::Settings, key: gdk::Key, state: gdk::ModifierType) -> bool {
    use gdk::ModifierType as M;
    let mods = state & (M::CONTROL_MASK | M::SHIFT_MASK | M::ALT_MASK | M::SUPER_MASK);
    let key = key.to_lower();
    crate::keymap::effective(s).iter().any(|(_, keys)| {
        keys.iter().any(|k| gtk::accelerator_parse(k).is_some_and(|(kk, m)| kk.to_lower() == key && m == mods))
    })
}

/// Commands that change or move inside the text: their shortcuts only work
/// while the text view has the focus (never in the search field or a dialog).
pub fn is_editor_only(action: &str) -> bool {
    let section = ACTIONS.iter().find(|(a, _, _)| *a == action).map(|(_, _, s)| *s);
    matches!(section, Some("Bearbeiten" | "Zeilen" | "Falten" | "Markieren"))
        || matches!(action, "goto-brace" | "bookmark-toggle" | "bookmark-next" | "bookmark-previous")
}

/// Sets the shortcuts of the chosen profile:
/// * window-wide commands (open, save, find …) as application accelerators,
///   switched off while a dialog is open;
/// * editing commands in a capture-phase controller on every text view, so they
///   act only with the focus in the editor and before the text view and the
///   input method see the key (Ctrl+Shift+U – unless IBus in the desktop shell
///   takes it even earlier, hence also Ctrl+Alt+U).
pub fn apply(ed: &Rc<Editor>) {
    // keys of saved commands that a command of Kladde++ (or GTK) uses are dropped
    // BEFORE any key is set (start, profile change, settings.json from outside)
    crate::runui::validate_saved_accels(ed);
    // the own layer (round 18): nothing doubled, nothing reserved
    let dropped = crate::keymap::repair(&mut ed.settings.borrow_mut());
    if !dropped.is_empty() {
        eprintln!("kladde: own keys dropped: {}", dropped.join("; "));
        ed.toast(&crate::tr!("Eigene Tastenkürzel entfernt (doppelt oder reserviert): {}", dropped.join("; ")));
    }
    let id = ed.settings.borrow().shortcut_profile;
    set_window_accels(ed, ed.window.visible_dialog().is_none());
    // AdwTabView: Alt+1…9/Alt+0 switch tabs in the GNOME profile; Notepad++ uses them for folding
    let alt = adw::TabViewShortcuts::ALT_DIGITS | adw::TabViewShortcuts::ALT_ZERO;
    if id == 1 {
        ed.tab_view.add_shortcuts(alt);
        ed.tab_view2.add_shortcuts(alt);
    } else {
        ed.tab_view.remove_shortcuts(alt);
        ed.tab_view2.remove_shortcuts(alt);
    }
    let mut shortcuts: Vec<gtk::Shortcut> = Vec::new();
    let effective = crate::keymap::effective(&ed.settings.borrow());
    for (action, keys) in &effective {
        if !is_editor_only(action) {
            continue;
        }
        for k in keys.iter() {
            if let Some(trigger) = gtk::ShortcutTrigger::parse_string(k) {
                shortcuts.push(gtk::Shortcut::new(Some(trigger), Some(gtk::NamedAction::new(&format!("win.{action}")))));
            }
        }
    }
    let model = &ed.shortcut_model;
    model.splice(0, model.n_items(), &shortcuts);
    // the Ausführen menu: only "Ausführen aktivieren …" while switched off
    let run = crate::runui::enabled(ed).then(|| {
        let s = ed.settings.borrow();
        s.run_commands.iter().map(|c| (c.name.clone(), c.accel.clone())).collect::<Vec<_>>()
    });
    crate::menus::set_run_menu(run);
    crate::menus::set_keys(effective.into_iter().collect());
    crate::menus::set_macro_menu(ed.settings.borrow().saved_macros.iter().map(|m| (m.name.clone(), m.accel.clone())).collect());
    // round 23: built again only when something in it changed (each new
    // model costs a popover that GTK never frees)
    if crate::menus::menu_changed(id) || ed.main_menu_button.menu_model().is_none() {
        ed.main_menu_button.set_menu_model(Some(&crate::menus::main_menu(id)));
    }
    // round 21: the classic menu bar is made of the same menus
    crate::menubar::refresh(ed);
}

/// Window-wide accelerators on or off (off while a dialog is open).
pub fn set_window_accels(ed: &Editor, on: bool) {
    let id = ed.settings.borrow().shortcut_profile;
    let app = &ed.app;
    for (action, _, _) in ACTIONS {
        app.set_accels_for_action(&format!("win.{action}"), &[]);
    }
    for (action, _) in GNOME.iter().chain(NOTEPADPP.iter()) {
        app.set_accels_for_action(&format!("win.{action}"), &[]);
    }
    app.set_accels_for_action("app.quit", &[]);
    crate::runui::set_accels(ed, on);
    if !on {
        return;
    }
    let run_on = crate::runui::enabled(ed);
    // switched on but the Flatpak permission missing: F5 still answers – with the
    // explanation and the way to the preferences (nothing runs)
    let wanted = crate::runui::wanted(ed);
    // the profile with the person's own layer on top (Preferences → Tastenkürzel)
    let effective = crate::keymap::effective(&ed.settings.borrow());
    for (action, keys) in &effective {
        if !is_editor_only(action) && (run_on || !crate::runner::is_run_action(action) || (wanted && action == "run-dialog")) {
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            app.set_accels_for_action(&format!("win.{action}"), &keys);
        }
    }
    crate::macros::set_accels(ed);
    // quit: GNOME's Ctrl+Q only in the GNOME profile (Notepad++ uses Ctrl+Q for comments)
    if id == 1 {
        app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
    }
}


/// The shortcuts window, built from the actions and the current profile.
pub fn shortcuts_dialog(ed: &Rc<Editor>) {
    let id = ed.settings.borrow().shortcut_profile;
    shortcuts_dialog_for(ed, id, true);
}

/// The shortcuts of `profile` (round 21: also the other profile, from the
/// help); `own`: with the person's own keys (only for the profile in use).
pub fn shortcuts_dialog_for(ed: &Rc<Editor>, id: u32, own: bool) {
    let dialog = shortcuts_dialog_model(ed, id, own);
    dialog.present(Some(&ed.window));
}

/// (checks) the dialog without showing it.
pub fn shortcuts_dialog_model(ed: &Rc<Editor>, id: u32, own: bool) -> adw::ShortcutsDialog {
    let dialog = adw::ShortcutsDialog::new();
    dialog.set_title(crate::i18n::t(if id == 0 { crate::i18n::t("Tastenkürzel (Notepad++-Profil)") } else { crate::i18n::t("Tastenkürzel (GNOME-Profil)") }));
    for (sec, items) in overview(ed, id, own) {
        let section = adw::ShortcutsSection::new(Some(&sec));
        for it in items {
            section.add(adw::ShortcutsItem::new(&it.title, &it.keys.join(" ")));
        }
        dialog.add(section);
    }
    dialog
}

/// One line of the shortcut overview: what, which keys, and the action it
/// runs (e.g. win.save or app.quit; empty for keys of GTK itself).
#[derive(Clone, Debug)]
pub struct OverviewItem {
    pub title: String,
    pub keys: Vec<String>,
    pub action: String,
}

/// The shortcut overview of `profile` as data (the dialog is built from it).
pub fn overview(ed: &Rc<Editor>, id: u32, own: bool) -> Vec<(String, Vec<OverviewItem>)> {
    let mut out = Vec::new();
    let mut sections: Vec<&str> = Vec::new();
    for (_, _, sec) in ACTIONS {
        if !sections.contains(sec) {
            sections.push(sec);
        }
    }
    let item = |title: &str, keys: &str, action: &str| OverviewItem { title: title.to_string(), keys: keys.split(' ').map(str::to_string).collect(), action: action.to_string() };
    // round 23: "Ausführen" only while it is switched on (its keys work only then)
    let run_on = crate::runui::enabled(ed);
    let current = own && id == ed.settings.borrow().shortcut_profile;
    for sec in sections {
        if sec == "Ausführen" && !run_on {
            continue;
        }
        let mut items = Vec::new();
        for (action, label, s) in ACTIONS {
            if *s != sec {
                continue;
            }
            let keys: Vec<String> = if own && id == ed.settings.borrow().shortcut_profile {
                crate::keymap::keys_of(&ed.settings.borrow(), action)
            } else {
                accels_for(id, action).iter().map(|k| k.to_string()).collect()
            };
            if keys.is_empty() {
                continue;
            }
            items.push(OverviewItem { title: crate::i18n::t(label).to_string(), keys, action: format!("win.{action}") });
        }
        if sec == "Bearbeiten" {
            items.push(item(crate::i18n::t("Autovervollständigung"), "<Ctrl>space", ""));
            items.push(item(crate::i18n::t("Überschreibmodus"), "Insert", ""));
            items.push(item(crate::i18n::t("Rechteck auswählen (Spaltenmodus)"), "<Alt><Shift>Down", ""));
            if id == 1 {
                items.push(item(crate::i18n::t("Wiederholen"), "<Ctrl><Shift>z", ""));
            }
        }
        if sec == "Datei" && id == 1 {
            // GNOME profile: Strg+Q ends Kladde++ (an action of the application)
            items.push(item(crate::i18n::t("Beenden"), "<Ctrl>q", "app.quit"));
        }
        if !items.is_empty() {
            out.push((crate::i18n::t(sec).to_string(), items));
        }
    }
    // round 23: the keys of saved commands (only while "Ausführen" is on) and macros
    if current {
        let st = ed.settings.borrow();
        let mut own_items = Vec::new();
        if run_on {
            for (i, c) in st.run_commands.iter().enumerate().filter(|(_, c)| !c.accel.is_empty()) {
                own_items.push(OverviewItem { title: crate::tr!("Befehl „{}“", c.name), keys: vec![c.accel.clone()], action: format!("win.run-saved({i})") });
            }
        }
        for (i, m) in st.saved_macros.iter().enumerate().filter(|(_, m)| !m.accel.is_empty()) {
            own_items.push(OverviewItem { title: crate::tr!("Makro „{}“", m.name), keys: vec![m.accel.clone()], action: format!("win.macro-saved({i})") });
        }
        if !own_items.is_empty() {
            out.push((crate::i18n::t("Gespeicherte Befehle und Makros").to_string(), own_items));
        }
    }
    out.push((
        crate::i18n::t("Tabs").to_string(),
        vec![item(crate::i18n::t("Nächster / vorheriger Tab"), "<Ctrl>Page_Down <Ctrl>Page_Up", ""), item(crate::i18n::t("Tab verschieben"), "<Ctrl><Shift>Page_Down <Ctrl><Shift>Page_Up", "")],
    ));
    out
}

/// Fuzzy match: every query character in order; earlier and adjacent matches score higher.
pub fn fuzzy_score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut qi, mut score, mut last) = (0usize, 0i32, None::<usize>);
    for (i, c) in t.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += 10;
            if last.is_some_and(|l| l + 1 == i) {
                score += 15;
            }
            if i == 0 || !t[i - 1].is_alphanumeric() {
                score += 10;
            }
            score -= i as i32 / 8;
            last = Some(i);
            qi += 1;
        }
    }
    (qi == q.len()).then_some(score)
}

/// Ctrl+Shift+P: all actions, fuzzy search, Enter runs the first match.
pub fn command_palette(ed: &Rc<Editor>) {
    let id = ed.settings.borrow().shortcut_profile;
    let entry = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Befehl suchen …")).hexpand(true).build();
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    let scroller = gtk::ScrolledWindow::builder()
        .child(&list)
        .min_content_height(360)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&entry);
    content.append(&scroller);
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Befehlspalette")).content_width(560).content_height(460).child(&content).build();

    // (row, what it runs: an action name or "tab:<id>", the text searched)
    let rows: Rc<RefCell<Vec<(gtk::ListBoxRow, String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    // open tabs first: typing a file name finds its tab
    for d in ed.docs_in_tab_order() {
        let row = gtk::ListBoxRow::new();
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.append(&gtk::Image::from_icon_name("text-x-generic-symbolic"));
        b.append(&gtk::Label::builder().label(d.title()).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::Middle).build());
        let place = d.folder().unwrap_or_else(|| crate::i18n::t("nicht gespeichert").into());
        b.append(&gtk::Label::builder().label(crate::tr!("Tab · {place}")).css_classes(["dimmed", "caption"]).ellipsize(gtk::pango::EllipsizeMode::Start).max_width_chars(40).build());
        row.set_child(Some(&b));
        list.append(&row);
        rows.borrow_mut().push((row, format!("tab:{}", d.id), crate::tr!("{} Tab {place}", d.title())));
    }
    let run_on = crate::runui::enabled(ed);
    for (action, label, section) in ACTIONS {
        if *action == "command-palette" {
            continue;
        }
        // "Ausführen" switched off: none of it in the palette
        if *section == "Ausführen" && !run_on {
            continue;
        }
        let row = gtk::ListBoxRow::new();
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let (label, section) = (crate::i18n::t(label), crate::i18n::t(section));
        b.append(&gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build());
        b.append(&gtk::Label::builder().label(section).css_classes(["dimmed", "caption"]).build());
        if let Some(k) = accels_for(id, action).first() {
            if let Some((key, mods)) = gtk::accelerator_parse(*k) {
                b.append(&gtk::Label::builder().label(gtk::accelerator_get_label(key, mods)).css_classes(["dimmed", "monospace"]).build());
            }
        }
        row.set_child(Some(&b));
        // commands that can't run now (e.g. editing a read-only document) are dimmed
        let enabled = ed.actions.lookup_action(action).is_none_or(|a| a.is_enabled());
        if !enabled {
            row.set_sensitive(false);
            row.set_activatable(false);
            row.set_tooltip_text(Some(crate::i18n::t("Im Moment nicht verfügbar")));
        }
        list.append(&row);
        rows.borrow_mut().push((row, action.to_string(), format!("{label} {section}")));
    }
    let run = {
        let (ed, dialog) = (Rc::downgrade(ed), dialog.clone());
        move |action: &str| {
            dialog.close();
            if let Some(ed) = ed.upgrade() {
                let a = action.to_string();
                glib::idle_add_local_once(move || {
                    if let Some(id) = a.strip_prefix("tab:").and_then(|i| i.parse::<u32>().ok()) {
                        if let Some(d) = ed.doc_by_id(id) {
                            ed.select_doc(&d);
                            d.active_view().grab_focus();
                        }
                    } else {
                        let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{a}"), None);
                    }
                });
            }
        }
    };
    let filter = {
        let (rows, list) = (rows.clone(), list.clone());
        move |q: &str| {
            let mut scored: Vec<(i32, gtk::ListBoxRow)> = Vec::new();
            for (row, _, text) in rows.borrow().iter() {
                match fuzzy_score(q, text) {
                    Some(s) => {
                        row.set_visible(true);
                        scored.push((s, row.clone()));
                    }
                    None => row.set_visible(false),
                }
            }
            scored.sort_by(|a, b| b.0.cmp(&a.0));
            // best matches first
            for (i, (_, row)) in scored.iter().enumerate() {
                list.remove(row);
                list.insert(row, i as i32);
            }
            if let Some((_, first)) = scored.iter().find(|(_, r)| r.is_sensitive()) {
                list.select_row(Some(first));
            }
        }
    };
    filter("");
    let f2 = filter.clone();
    entry.connect_search_changed(move |e| f2(&e.text()));
    let (rows2, run2, list2) = (rows.clone(), run.clone(), list.clone());
    entry.connect_activate(move |_| {
        if let Some(sel) = list2.selected_row() {
            if let Some((_, a, _)) = rows2.borrow().iter().find(|(r, _, _)| *r == sel) {
                run2(a);
            }
        }
    });
    let (rows3, run3) = (rows.clone(), run.clone());
    list.connect_row_activated(move |_, row| {
        if let Some((_, a, _)) = rows3.borrow().iter().find(|(r, _, _)| r == row) {
            run3(a);
        }
    });
    // arrow keys move through the list while typing
    let keys = gtk::EventControllerKey::new();
    let list3 = list.clone();
    let scroller2 = scroller.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        let step = match key {
            gdk::Key::Down => 1,
            gdk::Key::Up => -1,
            _ => return glib::Propagation::Proceed,
        };
        let mut idx = list3.selected_row().map(|r| r.index()).unwrap_or(-1);
        loop {
            idx += step;
            match list3.row_at_index(idx) {
                Some(r) if r.is_visible() && r.is_sensitive() => {
                    // select only: the focus stays in the search field, so typing keeps filtering
                    list3.select_row(Some(&r));
                    if let Some(b) = r.compute_bounds(&list3) {
                        let adj = scroller2.vadjustment();
                        let (top, bottom) = (b.y() as f64, (b.y() + b.height()) as f64);
                        if top < adj.value() {
                            adj.set_value(top);
                        } else if bottom > adj.value() + adj.page_size() {
                            adj.set_value(bottom - adj.page_size());
                        }
                    }
                    break;
                }
                Some(_) => continue,
                None => break,
            }
        }
        glib::Propagation::Stop
    });
    entry.add_controller(keys);
    dialog.present(Some(&ed.window));
    entry.grab_focus();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy() {
        assert!(fuzzy_score("zldup", "Zeile duplizieren").is_some());
        assert!(fuzzy_score("xyz", "Zeile duplizieren").is_none());
        let a = fuzzy_score("spei", "Speichern").unwrap();
        let b = fuzzy_score("spei", "Alle speichern").unwrap();
        assert!(a > b);
    }

    #[test]
    fn every_profile_action_exists() {
        for (a, _) in NOTEPADPP.iter().chain(GNOME.iter()) {
            assert!(
                ACTIONS.iter().any(|(x, _, _)| x == a) || a.starts_with("fold-level") || a.starts_with("unfold-level"),
                "{a} missing in ACTIONS"
            );
        }
    }

    /// Needs a display (GTK's own accelerator parser): reported as ignored by
    /// a plain `cargo test`; run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs a display (GTK); run with --ignored"]
    fn no_shortcut_twice() {
        gtk::init().expect("a display for GTK");
        // no key twice in one profile, and none that the tab bar uses
        // (GNOME: Alt+0…9 switch tabs; both: Ctrl+Page Up/Down, Ctrl+Tab)
        // also the keys of the rectangle (Alt+Shift+arrows/page), Esc and the
        // clipboard. Compared as parsed accelerators, not as strings.
        let tab_keys = [
            "<Ctrl>Page_Up", "<Ctrl>Page_Down", "<Ctrl><Shift>Page_Up", "<Ctrl><Shift>Page_Down", "<Ctrl>Tab", "<Ctrl><Shift>Tab",
            "<Alt><Shift>Left", "<Alt><Shift>Right", "<Alt><Shift>Up", "<Alt><Shift>Down", "<Alt><Shift>Page_Up",
            "<Alt><Shift>Page_Down", "Escape", "<Ctrl>c", "<Ctrl>x", "<Ctrl>v",
        ];
        let gnome_tab_keys: Vec<String> = (0..=9).map(|i| format!("<Alt>{i}")).collect();
        let canon = |k: &str| -> String {
            let (key, mods) = gtk::accelerator_parse(k).unwrap_or_else(|| panic!("{k} doesn't parse"));
            gtk::accelerator_name(key.to_lower(), mods).to_string()
        };
        for (i, p) in [NOTEPADPP, GNOME].into_iter().enumerate() {
            let mut seen: std::collections::HashMap<String, String> =
                tab_keys.iter().map(|k| (canon(k), format!("tab bar/editor key {k}"))).collect();
            if i == 1 {
                seen.extend(gnome_tab_keys.iter().map(|k| (canon(k), format!("tab key {k}"))));
            }
            for (action, keys) in p {
                for k in keys.iter() {
                    if let Some(other) = seen.insert(canon(k), format!("{action} {k}")) {
                        panic!("{k} ({action}) is already used by {other}");
                    }
                }
            }
        }
        // round 18: with the person's own layer (and commands, macros) – none twice,
        // none reserved; what the key mapper does keeps it so
        for id in [0, 1] {
            let mut s = crate::settings::Settings { shortcut_profile: id, ..Default::default() };
            assert!(crate::keymap::duplicates(&s).is_empty(), "profile {id}: {:?}", crate::keymap::duplicates(&s));
            use crate::keymap::{assign, check, holder, take_away, Owner};
            for (who, key) in [("goto-line", "<Ctrl><Alt>j"), ("find", "<Ctrl>s"), ("replace", "<Ctrl><Alt>j")] {
                let me = Owner::Action(who.into());
                let k = match check(&s, key, &me) {
                    Ok(k) => k,
                    Err(_) => {
                        // "Dem anderen Befehl wegnehmen"
                        let other = holder(&s, key, Some(&me)).expect("taken by someone");
                        take_away(&mut s, &other, key);
                        check(&s, key, &me).expect("free now")
                    }
                };
                assign(&mut s, &me, &k, false);
                assert!(crate::keymap::duplicates(&s).is_empty(), "profile {id} after {who} {key}: {:?}", crate::keymap::duplicates(&s));
            }
        }
        // the parser treats spellings alike
        assert_eq!(canon("<Control><Shift>U"), canon("<Ctrl><Shift>u"));
        assert_eq!(canon("<Primary>d"), canon("<Ctrl>D"));
        assert_ne!(canon("<Ctrl>d"), canon("<Ctrl><Alt>d"));
    }
}
