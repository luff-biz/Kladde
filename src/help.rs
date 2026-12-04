// SPDX-License-Identifier: GPL-3.0-or-later
//! The built-in help (round 21, „?“ → „Hilfe“, F1): a short page per topic in
//! a sidebar layout (AdwNavigationSplitView) – getting started, the
//! shortcuts of each profile (the shortcuts window is built from the same
//! table of actions), column mode and several cursors, comparing, replacing
//! in files, „Ausführen“ (with its safety rules) and the MCP interface. All
//! texts are translatable.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::editor::Editor;

/// (id, title, paragraphs)
pub const TOPICS: &[(&str, &str, &[&str])] = &[
    (
        "start",
        "Erste Schritte",
        &[
            "Kladde++ ist ein Texteditor nach dem Vorbild von Notepad++. Öffnen Sie Dateien mit Strg+O, über „Ordner öffnen“ in der Seitenleiste (F9) oder per Ziehen ins Fenster. Beim Schließen bleiben alle Tabs erhalten – auch ungespeicherte – und kommen beim nächsten Start zurück.",
            "Notfallsicherung: Ungespeicherte Tabs werden wenige Sekunden nach einer Änderung (beim Durchtippen spätestens alle 5 Sekunden) still gesichert. Endet Kladde++ ohne Rückfrage – Absturz, vom System beendet –, bringt der nächste Start sie zurück; verloren gehen höchstens die letzten Sekunden.",
            "Alle Befehle finden Sie im Hauptmenü oben rechts, in der Befehlspalette (Strg+Umschalt+P) oder – wenn eingeschaltet – in der klassischen Menüleiste (Einstellungen → Darstellung). Die Statusleiste zeigt Sprache, Kodierung, Zeilenende und Einrückung; ein Klick ändert sie.",
            "Kladde++ löscht nie endgültig: „In den Papierkorb“ verschiebt nur, und vor jedem Ersetzen in Dateien entsteht eine Sicherung.",
        ],
    ),
    (
        "keys",
        "Tastenkürzel",
        &[
            "Es gibt zwei Profile: „Notepad++“ (Standard) und „GNOME“ (Einstellungen → Allgemein). Jedes Kürzel lässt sich unter Einstellungen → Tastenkürzel ändern; doppelte Belegungen werden abgelehnt.",
            "Die Übersicht unten zeigt alle Kürzel des gewählten Profils – erzeugt aus derselben Befehlstabelle wie die Befehlspalette.",
            "F1 hängt vom Profil ab: Im Notepad++-Profil öffnet F1 „Über Kladde++“ wie in Notepad++, im GNOME-Profil die Hilfe, wie in GNOME-Programmen. Die Hilfe erreichen Sie in beiden Profilen über „?“ → „Hilfe“.",
        ],
    ),
    (
        "columns",
        "Spaltenmodus und Mehrfach-Cursor",
        &[
            "Alt+Ziehen mit der Maus oder Alt+Umschalt+Pfeiltasten wählen ein Rechteck. Was Sie dann tippen, steht in jeder Zeile; Kopieren und Einfügen behalten die Blockform.",
            "Strg+Klick setzt weitere Cursor. „Nächstes Vorkommen hinzufügen“ (Strg+Alt+N) und „Alle Vorkommen“ wählen das Wort an der Schreibmarke mehrfach. Esc beendet die Mehrfachauswahl.",
            "Der Spalteneditor (Alt+C) fügt Text oder fortlaufende Zahlen (auch hexadezimal, mit führenden Nullen) in jede Zeile des Rechtecks ein. Ausgeblendete Zeilen werden übersprungen.",
        ],
    ),
    (
        "compare",
        "Vergleichen",
        &[
            "„Vergleichen“ (Strg+Alt+C) stellt zwei Tabs nebeneinander und markiert hinzugefügte, entfernte und geänderte Zeilen; Alt+Bild auf/ab springt zur vorigen/nächsten Abweichung.",
            "Sie können auch mit der gespeicherten Fassung (Strg+Alt+D) oder dem letzten git-Commit (Strg+Alt+G) vergleichen. „Abweichung übernehmen“ kopiert einen Block in die andere Seite – ein Rückgängig-Schritt.",
        ],
    ),
    (
        "replace",
        "Ersetzen in Dateien",
        &[
            "„In Dateien ersetzen …“ zeigt immer zuerst eine Vorschau: jede Datei und jeder Treffer lässt sich abwählen. Geschrieben wird erst nach „… Treffer in … Dateien ersetzen“.",
            "Jede Datei wird atomar ersetzt; Kodierung, BOM, Zeilenenden, Rechte und harte Verknüpfungen bleiben. Vorher kommt eine Sicherung in den Datenordner – „Letztes Ersetzen in Dateien rückgängig machen“ stellt alles wieder her, was seitdem nicht geändert wurde.",
            "Übersprungen werden Binärdateien, sehr große Dateien, Verknüpfungen nach außen und Dateien, die sich seit der Vorschau geändert haben.",
        ],
    ),
    (
        "run",
        "Ausführen (Sicherheit)",
        &[
            "„Ausführen“ ist ausgeschaltet, bis Sie es einschalten. Ein Befehl läuft nur, wenn Sie ihn selbst starten – nie durch Makros und nie durch die KI-Schnittstelle.",
            "Variablen wie $(FULL_CURRENT_PATH) werden so eingesetzt, dass Dateinamen keine Befehle einschleusen können. In der Flatpak-Fassung braucht das Ausführen auf dem Rechner eine eigene Freigabe, die Kladde++ erklärt.",
            "„Stoppen“ beendet den Befehl mit allen seinen Unterprozessen.",
        ],
    ),
    (
        "everyday",
        "Alltag wie in Notepad++",
        &[
            "Links: Webadressen im Text sind unterstrichen; Strg+Klick oder Doppelklick öffnet sie im Browser (nur http, https, mailto und ftp – eine file://-Adresse öffnet die Datei in Kladde++). Bearbeiten → Bei Auswahl (auch im Kontextmenü): „Datei öffnen“ öffnet den Pfad unter dem Cursor (relativ zum Ordner der Datei), „Enthaltenden Ordner öffnen“ zeigt ihn im Dateimanager, „Im Internet suchen“ sucht die Auswahl mit der Suchmaschine aus den Einstellungen.",
            "„In Auswahl“ (Optionen der Suchleiste): Weitersuchen, Rückwärtssuchen, Alle finden, Zählen, Markieren und Alle ersetzen bleiben im ausgewählten Bereich; er bleibt grau hinterlegt, solange die Option an ist.",
            "Sicherung beim Speichern (Einstellungen → Dateien): Einfach legt „datei.bak“ neben die Datei, Ausführlich eine Kopie mit Datum und Uhrzeit im Sicherungsordner. Gelingt die Sicherung nicht, fragt Kladde++, bevor es speichert.",
            "Sortieren (Bearbeiten → Zeilen): lexikografisch, nach Gebietsschema, als Ganzzahl, als Dezimalzahl mit Komma oder Punkt, nach Länge – auf- und absteigend. Mit einer Rechteckauswahl ist der Inhalt der Spalten der Schlüssel; die ganzen Zeilen werden umgestellt. Ein Rückgängig-Schritt, jede Zeile behält ihr Zeilenende.",
            "Weitere Befehle: Kopie speichern unter, Alle zuletzt geöffneten öffnen, Auswahl beginnen/beenden (auch als Spalte), Letzte Mehrfachauswahl zurücknehmen, Einrücken/Ausrücken, Ebene ein-/ausklappen und Zu Tab 1–9 (Ansicht), das mitgelieferte Makro „Leerraum am Zeilenende entfernen und speichern“.",
            "Kommandozeile (kladde --help): unter anderem -p<Position>, -fullReadOnly, -udl=Name, -titleAdd=Text, -settingsDir=Ordner (portabel; ein Ordner gehört immer nur einem Hauptfenster), -r mit Mustern, -monitor, -notabbar und -loadingTime.",
        ],
    ),
    (
        "pluginsg",
        "Rechtschreibung, Tags, Export",
        &[
            "Rechtschreibprüfung (Ansicht → Rechtschreibprüfung, für neue Dokumente in den Einstellungen): falsch geschriebene Wörter werden unterstrichen – in Code nur in Kommentaren und Zeichenketten. Ein Rechtsklick zeigt Vorschläge, „Zum Wörterbuch hinzufügen“ und „Ignorieren“; Umschalt+F7 springt zum nächsten Fehler. Kladde++ ändert ein Wort nur, wenn Sie einen Vorschlag wählen.",
            "XML und HTML: das passende öffnende und schließende Tag leuchten auf; „Zum passenden Tag springen“ und „Tag-Inhalt auswählen“ (ein zweites Mal: das ganze Element). Auf Wunsch fügt Kladde++ nach einem getippten „>“ das schließende Tag ein – nicht bei <br>, <img> …, nicht in Kommentaren, Skripten, Stilen und Attributwerten und nie beim Einfügen, Rückgängigmachen oder Ersetzen.",
            "Ergebnisfenster: jede Suche bleibt mit eigener Kopfzeile erhalten; Suchen und Dateien lassen sich einklappen, das Menü kopiert Zeilen oder Pfade, sucht in den Ergebnissen und behält auf Wunsch nur die aktuelle Suche. F4 und Umschalt+F4 gehen durch die Treffer aller Suchen.",
            "Funktionsliste (Seitenleiste): ein Baum Klasse → Methode für über 25 Sprachen, mit Filter, alphabetischer Sortierung und Auswahl, die dem Cursor folgt.",
            "Export: Datei → Exportieren als HTML oder RTF mit den Farben des Farbschemas; „Als HTML/RTF kopieren“ legt formatierten Text in die Zwischenablage. Große Dokumente werden im Hintergrund exportiert (mit Fortschritt und „Abbrechen“); die eigene Quelldatei und in Kladde++ geöffnete Dateien sind als Ziel gesperrt.",
            "Ansicht → Symbol anzeigen → Nicht druckbare Zeichen zeigt Steuerzeichen und unsichtbare Zeichen (NUL, ESC, ZWSP, BOM, Schreibrichtungszeichen …) als Kästchen. Enthält eine Datei Schreibrichtungszeichen, warnt ein Hinweis darüber.",
            "Zwischenablage-Verlauf (Bearbeiten): die letzten 30 kopierten Texte in der Seitenleiste; Doppelklick fügt ein. Der Verlauf bleibt nur im Arbeitsspeicher. Kopien anderer Programme übernimmt er nur, wenn Sie das in den Einstellungen einschalten – Inhalte, die Passwortmanager als geheim markieren, und Texte über 1 MB nie.",
        ],
    ),
    (
        "paketh",
        "Sprachen, Stile, Hex, JSON, Projekte",
        &[
            "Sprache → „Benutzerdefinierte Sprache definieren …“: eigene Sprachen wie in Notepad++ – Faltwörter, Schlüsselwortlisten 1–8, Kommentare, Zahlen, Operatoren, 8 Begrenzer-Paare und je Stil Farbe, fett, kursiv, unterstrichen. Jede Änderung zeigt sich sofort im aktuellen Dokument; Export als Notepad++-XML.",
            "Einstellungen → „Stil-Konfigurator …“: für jedes Farbschema die globalen Stile (Auswahl, aktuelle Zeile, Randlinie, Klammern, Smart Highlight, Stil-Markierungen, Lesezeichen, Änderungsverlauf …) und für jede Sprache alle ihre Stilklassen – Farben, fett, kursiv, unterstrichen, Größe; „Globale Vordergrund-/Hintergrundfarbe verwenden“, eigenes Schema kopieren, zusätzliche Dateiendungen je Sprache.",
            "Ansicht → Hex-Ansicht: die Bytes des Dokuments (in seiner Kodierung) mit Offset und ASCII; Hex-Ziffern überschreiben, Einfg/Entf fügen ein und löschen, „Übernehmen“ setzt gültige Bytes in den Text (nur die geänderten Zeichen). Ändert sich das Dokument inzwischen, zeigt die Hex-Ansicht das an und bietet „Neu einlesen“. Strg+Z und Strg+Umschalt+Z nehmen Änderungen im Hex-Fenster zurück oder wiederholen sie. Eine Binärdatei lässt sich beim Öffnen „Als Hex öffnen“ – Speichern schreibt genau ihre Bytes zurück und fragt nach, wenn die Datei inzwischen geändert, gelöscht oder ersetzt wurde.",
            "Ansicht → JSON-Baum: der Baum des JSON-Dokuments in der Seitenleiste; ein Klick springt hin, der Filter sucht Schlüssel und Werte, „Pfad kopieren“ legt den JSONPath in die Zwischenablage. Bei ungültigem JSON steht dort Zeile und Spalte des Fehlers.",
            "Ansicht → Projekt 1–3: Arbeitsbereiche wie die Projekt-Panels von Notepad++ – Projekte, virtuelle Ordner und Dateien, Notepad++-.workspace-Dateien öffnen und speichern, Zeilen auf einen Ordner ziehen, Dateien aus dem Dateimanager hineinziehen; ein Doppelklick öffnet.",
            "Einstellungen → „Kontextmenü anpassen …“ stellt das Kontextmenü des Textes zusammen (Befehle, Makros, Untermenüs; gespeicherte Ausführen-Befehle nur, wenn Ausführen an ist). Einstellungen → Drucken: Kopf- und Fußzeile mit Variablen, Ränder, Farben, Zeilennummern. ? → Debug-Info: Versionen und Einrichtung zum Kopieren – ohne persönliche Daten.",
        ],
    ),
    (
        "mcp",
        "KI-Schnittstelle (MCP)",
        &[
            "Über das Model Context Protocol kann ein KI-Assistent mit Kladde++ arbeiten – nur, wenn Sie es erlauben. Solange ein Assistent verbunden ist, zeigt ein Banner das an; „Trennen“ beendet die Verbindung.",
            "Der Assistent sieht nur freigegebene Ordner und offene Tabs. Er kann nicht ausführen, keine Makros abspielen, nicht in Dateien ersetzen und keine Sitzungen laden.",
        ],
    ),
];

/// (checks) the topics shown.
pub fn topic_titles() -> Vec<String> {
    TOPICS.iter().map(|(_, t, _)| crate::i18n::t(t).to_string()).collect()
}

fn page(ed: &Rc<Editor>, id: &str, paragraphs: &[&'static str]) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.set_margin_top(18);
    b.set_margin_bottom(18);
    b.set_margin_start(24);
    b.set_margin_end(24);
    for p in paragraphs {
        let l = gtk::Label::builder().label(crate::i18n::t(p)).wrap(true).xalign(0.0).selectable(true).build();
        l.set_focusable(false);
        b.append(&l);
    }
    if id == "keys" {
        for (profile, label) in [(0u32, crate::i18n::t("Kürzel des Notepad++-Profils zeigen")), (1, crate::i18n::t("Kürzel des GNOME-Profils zeigen"))] {
            let btn = gtk::Button::builder().label(crate::i18n::t(label)).halign(gtk::Align::Start).css_classes(["pill"]).build();
            let w = Rc::downgrade(ed);
            btn.connect_clicked(move |_| {
                if let Some(ed) = w.upgrade() {
                    crate::shortcuts::shortcuts_dialog_for(&ed, profile, true);
                }
            });
            b.append(&btn);
        }
    }
    let clamp = adw::Clamp::builder().maximum_size(640).child(&b).build();
    gtk::ScrolledWindow::builder().child(&clamp).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build().upcast()
}

/// "Hilfe".
pub fn dialog(ed: &Rc<Editor>) {
    let stack = gtk::Stack::new();
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    for (id, title, paragraphs) in TOPICS {
        stack.add_titled(&page(ed, id, paragraphs), Some(id), crate::i18n::t(title));
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&gtk::Label::builder().label(crate::i18n::t(title)).xalign(0.0).margin_top(6).margin_bottom(6).margin_start(6).build()));
        row.set_widget_name(id);
        list.append(&row);
    }
    let content_title = adw::WindowTitle::new(crate::i18n::t(TOPICS[0].1), "");
    let st = stack.clone();
    let ct = content_title.clone();
    list.connect_row_selected(move |_, r| {
        if let Some(r) = r {
            let id = r.widget_name();
            st.set_visible_child_name(&id);
            if let Some(t) = TOPICS.iter().find(|(i, _, _)| *i == id.as_str()) {
                ct.set_title(crate::i18n::t(t.1));
            }
        }
    });
    let side = adw::ToolbarView::new();
    side.add_top_bar(&adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new(crate::i18n::t("Hilfe"), "")).show_end_title_buttons(false).build());
    side.set_content(Some(&gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).build()));
    let main = adw::ToolbarView::new();
    main.add_top_bar(&adw::HeaderBar::builder().title_widget(&content_title).build());
    main.set_content(Some(&stack));
    let split = adw::NavigationSplitView::builder()
        .sidebar(&adw::NavigationPage::builder().child(&side).title(crate::i18n::t("Hilfe")).build())
        .content(&adw::NavigationPage::builder().child(&main).title(crate::i18n::t("Thema")).build())
        .build();
    if let Some(r) = list.row_at_index(0) {
        list.select_row(Some(&r));
    }
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Hilfe")).content_width(820).content_height(560).child(&split).build();
    dialog.present(Some(&ed.window));
    let l = list.clone();
    glib::idle_add_local_once(move || {
        if let Some(r) = l.selected_row() {
            r.grab_focus();
        }
    });
}
