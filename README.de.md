# Kladde++

*English: [README.md](README.md)*

Kladde++ ist ein nativer GNOME-Text- und Code-Editor nach dem Vorbild von Notepad++ –
geschrieben in Rust mit GTK 4, libadwaita und GtkSourceView 5; erhältlich für Fedora (COPR),
als Flatpak, für Arch und als AppImage.

## Installieren

Fedora 43 oder neuer (bevorzugt – Updates kommen mit den Updates des Systems):

```sh
sudo dnf copr enable lufi77/kladde
sudo dnf install kladde
```

- Flatpak (jede Distribution): [app.kladde.Kladde.flatpakref](https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref) – [Details](#flatpak)
- Arch Linux: das Paket aus der PKGBUILD mit `makepkg` bauen – [Details](#arch-linux)
- AppImage (andere Distributionen, glibc 2.39 oder neuer): von der [Release-Seite](https://github.com/luff-biz/Kladde/releases) – [Details](#appimage-andere-distributionen)

Alle Wege und was sie brauchen: [Installation](#installation).

![Kladde++ mit Faltung, Funktionsliste, Änderungsverlauf und Suchergebnissen](data/screenshots/kladde-light.png)

Kladde++ ist ein unabhängiger Klon von Notepad++ für den GNOME-Desktop. Es ist weder mit dem
Notepad++-Projekt verbunden noch von ihm unterstützt (siehe [Marke und
Herkunft](#marke-und-herkunft)). Der Programmcode wurde unabhängig geschrieben (Clean Room
gegenüber dem Vorbild NotepadNext: dessen Code wurde nicht gelesen); er enthält keinen
Programmcode von Notepad++. Die Standardfarben (aus PowerEditor/src/stylers.model.xml) und
einige Farbschemata sind aus Notepad++ bzw. nppThemes umgewandelt – Lizenzen in
[THIRD-PARTY.md](THIRD-PARTY.md).

## Installation

Kladde++ braucht **libadwaita 1.8 oder neuer** (GNOME 49 und später): Fedora 43+, Arch
Linux, aktuelles openSUSE Tumbleweed. Ubuntu 24.04 und andere ältere Systeme sind für das
RPM- und das Arch-Paket zu alt – dort das Flatpak nehmen (es bringt seine eigene
GNOME-Laufzeit mit) oder das AppImage (es bringt GTK und libadwaita mit und braucht
glibc 2.39).

### Fedora (bevorzugt)

```sh
sudo dnf copr enable lufi77/kladde
sudo dnf install kladde
```

Updates kommen dann mit `dnf upgrade` und in GNOME Software. Lieber per Doppelklick? Das RPM
von der [Release-Seite](https://github.com/luff-biz/Kladde/releases) herunterladen und
öffnen – es bringt dieselbe Update-Quelle mit (die Repository-Datei, die `dnf copr enable`
schreibt), spätere Updates kommen also genauso. Das Paket legt diese Datei nur an, wenn es
noch keine gibt, und entfernt sie nur, wenn es sie selbst angelegt hat und niemand sie
geändert hat: eine Datei von `dnf copr enable` bleibt, wenn das Paket geht.

Das RPM (wie das Arch-Paket und das AppImage) läuft als normales Programm: Es findet die auf
dem Rechner installierten Coding-Agenten und übergibt ihnen die aktuelle Datei direkt
([An einen Coding-Agenten übergeben](#an-einen-coding-agenten-übergeben)). Das Flatpak kann
das nicht – siehe unten.

### Arch Linux

Im AUR gibt es noch kein Paket. Das Paket aus `packaging/aur/PKGBUILD` mit `makepkg -si`
bauen und installieren; es lädt den Release-Tarball selbst herunter.

### AppImage (andere Distributionen)

`Kladde-<Version>-x86_64.AppImage` von der Release-Seite laden (etwa 45 MB: GTK 4.20,
libadwaita 1.8, GtkSourceView 5, libspelling und Waylands Client-Bibliothek sind
enthalten), ausführbar machen und starten – Wayland und X11 funktionieren beide, im Stil
des Systems. [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) findet
neue Versionen über die `.zsync`-Datei des neuesten Releases.

Es braucht **glibc 2.39 oder neuer** (die C-Bibliothek kommt immer vom System; das AppImage
wird auf Debian 13 gebaut). Geprüft: es startet in frischen Containern von Debian 13 und
Ubuntu 24.04 (`tools/check-appimage46.sh --start …`). Auf einem System mit älterer
C-Bibliothek das Flatpak nehmen. Wie jedes AppImage nimmt es einige Bibliotheken vom
System – die zum Grafiktreiber, zum Display-Server und zu den Schriften gehören
(`tools/check-appimage46.sh` ermittelt sie in nackten Containern); jedes Desktop-System hat
sie, in einem minimalen Container müssen sie installiert werden:

- Grafik: `libEGL.so.1`, `libGLESv2.so.2` (Fedora: `libglvnd-egl libglvnd-gles`;
  Debian/Ubuntu: `libegl1 libgles2`)
- Anzeige: `libX11.so.6`, `libxcb.so.1` (Fedora: `libX11 libxcb`; Debian/Ubuntu:
  `libx11-6 libxcb1`)
- Schriften und Text: `libfontconfig.so.1`, `libfreetype.so.6`, `libharfbuzz.so.0`,
  `libfribidi.so.0` (Fedora: `fontconfig freetype harfbuzz fribidi`; Debian/Ubuntu:
  `libfontconfig1 libfreetype6 libharfbuzz0b libfribidi0`)
- die C-Bibliothek und `libcom_err.so.2` (Fedora: `libcom_err`; Debian/Ubuntu:
  `libcom-err2`), dazu FUSE 2 (`libfuse.so.2`) zum Einhängen des AppImages – ohne:
  `./Kladde-*.AppImage --appimage-extract-and-run`

```sh
chmod +x Kladde-*-x86_64.AppImage
./Kladde-*-x86_64.AppImage
```

### Flatpak

Kladde++ hat ein eigenes Flatpak-Repository (signiert, Zweig `stable`; die GNOME-Laufzeit
kommt von Flathub). Ein Klick auf
[app.kladde.Kladde.flatpakref](https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref)
installiert es mit GNOME Software, oder:

```sh
flatpak install --user https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref
```

Updates kommen dann mit `flatpak update` und in GNOME Software (die Quelle heißt
`kladde`). Nur das Repository:
`flatpak remote-add --user --if-not-exists kladde https://luff-biz.github.io/Kladde/kladde.flatpakrepo`.
Die `.flatpak`-Datei auf der Release-Seite fügt beim Installieren dasselbe Repository hinzu –
unter dem Namen `kladde-origin` (Flatpak benennt die Quelle eines Bundles selbst). Wer die
Quelle `kladde` schon hinzugefügt hat, installiert besser aus ihr statt aus der Datei
(`flatpak install --user kladde app.kladde.Kladde`), dann gibt es nur eine.

Das Flatpak selbst aus diesem Repository bauen:

```sh
git clone https://github.com/luff-biz/Kladde.git kladde
cd kladde/flatpak          # der Ordner mit app.kladde.Kladde.json
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50 \
    org.freedesktop.Sdk.Extension.rust-stable//25.08
flatpak-builder --user --install --force-clean build app.kladde.Kladde.json
flatpak run app.kladde.Kladde
```

Eine Datei aus dem Terminal öffnen (die Sandbox sieht nur Dateien, die ihr übergeben
werden):

```sh
flatpak run --file-forwarding app.kladde.Kladde @@ notizen.txt @@
```

Beim Bauen werden die Rust-Crates heruntergeladen (Netz nur beim *Bauen*). Das fertige
Programm hat keinen Netzzugang und sieht Ihre Dateien nur über die Dateiauswahl.

**Grenze des Flatpaks:** Die Sandbox kann Programme auf dem Rechner weder sehen noch
starten (dafür bräuchte es das Recht `org.freedesktop.Flatpak`, das die Sandbox praktisch
aufhebt – Kladde++ verlangt es nicht). „An Agent übergeben“ kopiert deshalb die fertige
Befehlszeile in die Zwischenablage, statt den Agenten zu starten; im Terminal einfügen. Das
RPM (COPR), das Arch-Paket und das AppImage starten den Agenten direkt.

## Funktionen

**Dokumente und Tabs** – Tabs mit Anheften und Farben, geschlossene Tabs wieder öffnen,
zwei Ansichten neben- oder untereinander (mit Klonen eines Dokuments), eine Sitzung, die
jeden Tab samt ungespeichertem Text behält (auch nach einem Absturz), benannte Sitzungen
(auch `session.xml` von Notepad++), Dokumentenliste, Ordner als Arbeitsbereich,
Projekt-Leisten (Arbeitsbereiche von Notepad++).

**Bearbeiten** – Syntaxhervorhebung für über 150 Sprachen (GtkSourceView),
benutzerdefinierte Sprachen von Notepad++ (UDL-Import und -Editor), Falten, Zeilen
ausblenden, Änderungsverlauf, Spaltenmodus und Mehrfach-Cursor, Spalteneditor
(Zahlenreihen), Zeilenwerkzeuge (vielfach sortieren, Duplikate, trimmen, verbinden,
teilen), Groß-/Kleinschreibung, Kommentare, Autovervollständigung mit API-Listen und
Parameterhinweisen, Klammern schließen, intelligentes Hervorheben, klickbare Links,
Lesezeichen, Stilmarkierungen, Makros (aufnehmen, speichern, mehrfach ausführen),
ablenkungsfreier Modus, Zoom.

**Suchen** – Suchen und Ersetzen mit regulären Ausdrücken und dem „erweiterten“ Modus von
Notepad++, Markieren, Suchen in allen Tabs, Suchen und Ersetzen in Dateien mit Vorschau,
Sicherungen und Rückgängig, eine Ergebnisleiste.

**Werkzeuge** – zwei Dokumente vergleichen, Hex-Ansicht und -Bearbeitung, JSON-Baum und
-Formatierung, XML prüfen und formatieren, Base64/URL-Kodierung, Prüfsummen (MD5, SHA),
Export als HTML/RTF, Drucken mit Kopf- und Fußzeile, Rechtschreibprüfung (libspelling),
Zwischenablage-Verlauf, eine Befehlspalette, Datei überwachen (`tail -f`), „Ausführen“ mit
gespeicherten Befehlen (das Wesentliche von NppExec, ab Werk aus).

**Dateien** – Kodierungen mit Erkennung und Umwandlung, Zeilenenden, sicheres Speichern mit
Prüfung von Kodierung und fremden Änderungen, Sicherung beim Speichern, `.editorconfig`,
Schutz vor Binärdateien, schreibgeschützte Dateien öffnen
schreibgeschützt (mit „Trotzdem bearbeiten“), Grenzen für große Dateien, eine Rückfrage vor dem Öffnen einer Datei mit
sehr langer Zeile (eingeschränkt, als Hex oder normal), die Kommandozeilen-Optionen von
Notepad++ (`-n`, `-c`, `-l`, `-ro`, `-multiInst`, `-openSession`, …).

**Aussehen und Tasten** – Tastenkürzel wie Notepad++ oder GNOME mit eigenen Kürzeln
darüber, eine optionale klassische Menüleiste (Alt+Buchstabe), 85 mitgelieferte
Farbschemata aus Notepad++ und nppThemes sowie Import von Notepad++-Themes, ein
Stil-Konfigurator, heller und dunkler Stil, eingebaute Hilfe, die Oberfläche in 26 Sprachen
(Arabisch von rechts nach links).

**KI-Schnittstelle (MCP)** – ein optionaler Model-Context-Protocol-Server für
KI-Assistenten, ab Werk aus, mit ausdrücklicher Erlaubnis je Verbindung und Zugriffsart
(siehe [Sicherheit](#sicherheit-und-mcp)).

**An einen Coding-Agenten übergeben** – ein Knopf neben der Suche übergibt die aktuelle
Datei an einen auf dem Rechner installierten Coding-Agenten (Claude Code, Codex, OpenCode,
Qwen Code, Codewhale, Gemini CLI, Aider, Goose, Crush oder einen eigenen Befehl): im
Terminal, im Projektordner der Datei, mit einer kurzen ersten Nachricht. Im Flatpak kopiert
er stattdessen die Befehlszeile ([Einzelheiten](#an-einen-coding-agenten-übergeben)).

Die vollständige, ausführliche Beschreibung steht in [docs/FEATURES.md](docs/FEATURES.md)
(Englisch); was sich in jeder Entwicklungsrunde geändert hat, samt ihrer bekannten Grenzen,
in [CHANGELOG.md](CHANGELOG.md).

## Abdeckung gegenüber Notepad++

Der Kern der Textbearbeitung von Notepad++ – Tabs und Sitzungen, Suchen und Ersetzen in
allen Formen, Spaltenmodus, Makros, Falten, benutzerdefinierte Sprachen, Kodierungen,
Zeilenwerkzeuge, Kommandozeile und Tastenkürzel – ist praktisch vollständig abgedeckt. Im
Ganzen deckt Kladde++ **etwa 90 % von Notepad++** ab (eine Schätzung, keine Messung). Der
Rest ist unter GNOME, Wayland und Flatpak nicht machbar oder bewusst anders gelöst:

- **Plugins, DLLs, PythonScript** – Kladde++ hat keine Plugin-Schnittstelle für nativen Code.
  Die meistgenutzten Plugin-Funktionen sind eingebaut (Vergleichen, JSON-/XML-Werkzeuge,
  Hex, Prüfsummen, Base64, Rechtschreibung), „Ausführen“ deckt das Wesentliche von NppExec
  ab, und die MCP-Schnittstelle lässt externe Werkzeuge und KI-Assistenten kontrolliert mit
  dem Editor arbeiten.
- **Immer im Vordergrund, Post-it-Modus, Fensterposition (`-x`/`-y`)** – Wayland erlaubt
  einem Programm nicht, sein Fenster selbst zu platzieren oder über anderen zu halten.
- **Symbol im Infobereich (Tray)** – GNOME hat keinen Infobereich.
- **Globaler Zwischenablage-Verlauf** – Wayland gibt einem Programm die Zwischenablage
  anderer Programme nur, solange es den Fokus hat. Kladde++ merkt sich, was in Kladde++
  kopiert wird, und – wenn Sie es einschalten – Kopien anderer Programme, sobald Kladde++
  den Fokus bekommt.
- **Werkzeugleiste, senkrechte und mehrzeilige Tabs** – Kladde++ folgt den GNOME Human
  Interface Guidelines: Kopfleiste, Hauptmenü, optionale klassische Menüleiste,
  Befehlspalette und die AdwTabBar mit ihrer Tab-Übersicht.
- **Windows-Eigenheiten** – Dateizuordnung über die Registry, der automatische Updater,
  DirectWrite, Einfügen von Binärdaten oder RTF, das Windows-Attribut „schreibgeschützt“.
  Unter Linux übernehmen Desktop-Datei, Flatpak-Updates und die Textdarstellung von GTK
  diese Aufgaben; Kladde++ hat einen eigenen Schreibschutz.
- **Neue Instanzen** – Kladde++ behält ein Fenster und öffnet Dateien darin; `-multiInst` und
  ein eigener Einstellungsordner (`-settingsDir`) geben bei Bedarf ein unabhängiges Fenster.
- **„Ausführen“ ist ab Werk aus** – zum Schutz der Sandbox und weil KI-Assistenten Kladde++
  über MCP erreichen können, darf Kladde++ erst Programme außerhalb der Sandbox starten,
  wenn Sie es selbst erlauben:
  `flatpak override --user --talk-name=org.freedesktop.Flatpak app.kladde.Kladde`
  (zurücknehmen mit `--no-talk-name=…`). Weder Makros noch MCP können je ein Programm starten.
- **Eine Schriftart je Stil** – Farben und Stile kommen aus Stilschemata von GtkSourceView,
  die eine Editor-Schrift haben; fett, kursiv und unterstrichen je Stil bleiben erhalten,
  eine Schriftfamilie oder -größe je Stil nicht.

### Warum noch ein Klon?

Unter Linux gab es über Jahre keine stetig weiterentwickelte, native Alternative zu
Notepad++. Notepadqq brachte zwischen der Beta von 2.0 (Oktober 2019) und Version 2.1.0
(Juli 2026) keine neue Version heraus; NotepadNext (Qt, plattformübergreifend) wird aktiv
weiterentwickelt – Version 0.15 erschien im September 2026 – und ist noch vor Version 1.0.
Beide haben viel gute Arbeit geleistet. (Stand: 4. Dezember 2026 (MCP und Agenten: 8. Dezember 2026), nach den Release-Seiten
der Projekte auf GitHub.) Kladde++ ist ein moderner, nativer GNOME-Nachbau
auf aktueller Grundlage – Rust, GTK 4, libadwaita, GtkSourceView 5, Flatpak –, der die
Arbeitsweise von Notepad++ beibehält und Eigenes ergänzt, etwa die MCP-Schnittstelle für
KI-Assistenten und eine Sitzung, die nie ungespeicherten Text verliert.

#### Kladde++, Notepadqq und NotepadNext im Vergleich

Stand: 4. Dezember 2026, verglichen mit **Notepadqq 2.1.1** (3. Juli 2026) und
**NotepadNext 0.15** (22. September 2026). Jede Zelle der beiden anderen Editoren ist mit
einem Issue, Release-Hinweis oder Commit des Projekts belegt (verlinkt); die Spalte Kladde++
folgt [docs/FEATURES.md](docs/FEATURES.md). ✔ ja · ◐ teilweise · ✘ nein

| Funktion | Notepadqq 2.1.1 | NotepadNext 0.15 | Kladde++ |
|---|---|---|---|
| Makros (aufzeichnen, abspielen, speichern) | ✘ ([#1062](https://github.com/notepadqq/notepadqq/issues/1062)) | ✔ ([#193](https://github.com/dail8859/NotepadNext/issues/193)) | ✔ |
| Spaltenmodus | ◐ nur mit der Maus ([#758](https://github.com/notepadqq/notepadqq/issues/758)) | ✔ Maus und Tastatur ([#1008](https://github.com/dail8859/NotepadNext/issues/1008)) | ✔ mit Spalten-Editor |
| Dateien vergleichen | ✘ ([#944](https://github.com/notepadqq/notepadqq/issues/944)) | ✘ ([#173](https://github.com/dail8859/NotepadNext/issues/173)) | ✔ auch mit gespeicherter Fassung und git |
| Benutzerdefinierte Sprachen, Notepad++-UDL-Import | ✘ ([#321](https://github.com/notepadqq/notepadqq/issues/321)) | ✘ ([#142](https://github.com/dail8859/NotepadNext/issues/142)) | ✔ |
| Suchen/Ersetzen in Dateien | ✔ ([#870](https://github.com/notepadqq/notepadqq/issues/870)) | ✘ ([#48](https://github.com/dail8859/NotepadNext/issues/48)) | ✔ mit Vorschau und Rückgängig |
| Zeilen einer Suche mit Lesezeichen markieren | ✘ ([#734](https://github.com/notepadqq/notepadqq/issues/734)) | ✔ (Release-Hinweise [0.15](https://github.com/dail8859/NotepadNext/releases/tag/v0.15)) | ✔ |
| Kodierungen außer UTF-8 (Windows-1252 …) | ✔ ([#730](https://github.com/notepadqq/notepadqq/issues/730)) | ◐ UTF-16 seit 0.15, andere offen ([#49](https://github.com/dail8859/NotepadNext/issues/49)) | ✔ |
| Ungespeicherte Tabs überstehen einen Absturz | ✔ (Release-Hinweise [2.1.0](https://github.com/notepadqq/notepadqq/releases/tag/v2.1.0), [#1183](https://github.com/notepadqq/notepadqq/issues/1183)) | ◐ ([#302](https://github.com/dail8859/NotepadNext/issues/302)) | ✔ |
| Dunkler Stil für das ganze Fenster | ◐ nur Editor-Themes ([#1061](https://github.com/notepadqq/notepadqq/issues/1061)) | ✘ ([#407](https://github.com/dail8859/NotepadNext/issues/407)) | ✔ |
| Plugins | ◐ Erweiterungen, experimentell ([#686](https://github.com/notepadqq/notepadqq/issues/686)) | ✘ ([#736](https://github.com/dail8859/NotepadNext/issues/736), [#422](https://github.com/dail8859/NotepadNext/issues/422)) | ✘ bewusst (eingebaute Werkzeuge stattdessen) |
| KI-Schnittstelle (MCP) für Assistenten | ✘ (nichts dazu, [Suche](https://github.com/notepadqq/notepadqq/issues?q=MCP)) | ✘ (nichts dazu, [Suche](https://github.com/dail8859/NotepadNext/issues?q=MCP)) | ✔ [kontrolliert, standardmäßig aus](#sicherheit-und-mcp) |
| Datei an einen Coding-Agenten übergeben (Claude Code, Codex …) | ✘ (nichts dazu, [Suche](https://github.com/notepadqq/notepadqq/issues?q=agent)) | ✘ (nichts dazu, [Suche](https://github.com/dail8859/NotepadNext/issues?q=agent)) | ✔ [alle gefundenen Agenten plus eigener Befehl](#an-einen-coding-agenten-übergeben) |

Nicht in der Tabelle, weil Issues und Release-Hinweise der anderen Projekte es nicht für
beide belegen: Hex-Ansicht (NotepadNext hat seinen Hex-Viewer im März 2026 entfernt,
[25783a27](https://github.com/dail8859/NotepadNext/commit/25783a27)), Funktionsliste, Dokumentübersicht, Änderungsverlauf,
Rechtschreibprüfung, Zwischenablage-Verlauf und die Zahl der
Oberflächensprachen. Kladde++ hat sie alle (Kladde++: 26 Sprachen). Korrekturen sind
willkommen – der Stand der anderen Projekte ändert sich.

## Sicherheit und MCP

- **MCP ist ab Werk aus.** Wenn Sie es einschalten (Einstellungen → Allgemein), muss jede
  erste Verbindung eines Programms in einer Sitzung in einem Dialog bestätigt werden, ein
  Banner zeigt eine laufende Verbindung, und „Trennen“ beendet sie jederzeit.
- **Zugriffsarten**: nur lesen, offene Tabs bearbeiten oder Dateien öffnen und speichern.
  Außerhalb freigegebener Ordner fragt Öffnen und Speichern immer nach. Versteckte Dateien,
  Verknüpfungen, `/proc`, `/sys` und `/dev` sind immer gesperrt.
- **MCP kann „Ausführen“ nie auslösen, ändern oder lesen**, und Makros zeichnen
  Ausführen-Schritte weder auf noch spielen sie sie ab. Nichts läuft ohne Ihre ausdrückliche
  Handlung.
- **MCP liest und schreibt nie die Zwischenablage – auch nicht die Auswahl, die ein
  Mittelklick einfügt (PRIMARY).** `run_command` hat eine eigene Erlaubnisliste nur mit
  Bearbeitungsbefehlen – ohne „Zeile ausschneiden“ und die Lesezeichen-Befehle, die über die
  Zwischenablage kopieren, ausschneiden oder einfügen. Text, den ein Assistent markiert, wird
  nicht zur Mittelklick-Auswahl; das wird nur Ihre eigene Auswahl. Tests probieren jeden Befehl
  des Fensters und jedes MCP-Werkzeug und vergleichen die Zwischenablage und die
  Mittelklick-Auswahl davor und danach.
- Das Flatpak hat keinen Netzzugang, keine Dateisystem-Berechtigung und keinen Zugriff auf
  den Host (`org.freedesktop.Flatpak`), außer Sie erteilen ihn für „Ausführen“.

Sicherheitsprobleme bitte vertraulich melden – siehe [SECURITY.md](SECURITY.md).

### An einen Coding-Agenten übergeben

Der Knopf mit dem Pfeil neben der Lupe erscheint, wenn Kladde++ einen Coding-Agenten findet
oder ein eigener Befehl eingestellt ist (Einstellungen → Ausführen → „An Agent übergeben“).
Mit einem Eintrag übergibt er sofort, mit mehreren zeigt er ein Menü.

![Das Agenten-Menü neben der Suche: Claude Code, Codex, OpenCode, Qwen Code, Codewhale und ein eigener Befehl – dunkler Stil mit klassischer Menüleiste](data/screenshots/kladde-agents-dark.png)

- **Wo Kladde++ sucht:** im `PATH` der Sitzung, im `PATH` der Login-Shell (einmal gefragt,
  mit Zeitgrenze – aus dem GNOME-Menü gestartete Programme sehen Einträge aus `~/.bashrc`
  nicht) und in den üblichen Installationsordnern (`~/.local/bin`, `~/.npm-global/bin`,
  `~/.opencode/bin`, `~/.bun/bin`, `~/.cargo/bin`, `~/.deno/bin`, `~/.claude/local`,
  `/usr/local/bin` …). Das Menü sucht bei jedem Öffnen neu.
- **Wie jeder Agent startet** (aus seiner eigenen `--help` abgeleitet, nicht geraten):
  `claude "<Nachricht>"`, `codex "<Nachricht>"`, `opencode <Projekt> --prompt
  "<Nachricht>"`, `qwen -i "<Nachricht>"` (ohne `-i` antwortet Qwen Code einmal und endet),
  `codewhale "<Nachricht>"`. Gemini CLI, Aider, Goose und Crush starten ohne Argumente; die
  erste Nachricht liegt dann in der Zwischenablage. Nie eine Option, die die eigenen
  Rückfragen des Agenten überspringt.
- **Wo:** im Standard-Terminal (`xdg-terminal-exec`, Ptyxis, GNOME Console, GNOME Terminal,
  Konsole, xterm – das erste vorhandene), im Projektordner der Datei (ihre Git-Wurzel, sonst
  ihr Ordner – nie der Persönliche Ordner selbst, auch nicht mit einem Dotfiles-Repository
  darin). Die erste Nachricht nennt die Datei relativ zu diesem Ordner. Das Terminal
  bleibt sichtbar; scheitert der Agent, bleibt es bis zur Eingabetaste offen. Ein Terminal,
  das nicht startet (z. B. `xdg-terminal-exec` ohne eingestelltes Terminal), wird durch das
  nächste ersetzt; scheitern alle, nennt eine Meldung sie.
- **Ungespeicherte Änderungen:** Kladde++ fragt „Änderungen vor der Übergabe speichern?“
  („Speichern und übergeben“, „Abbrechen“ und „Nicht mehr fragen, immer speichern“); ein
  neues Dokument wird zuerst mit „Speichern unter“ gespeichert. Ändert der Agent die Datei,
  erscheint das übliche Banner „von einem anderen Programm geändert – neu laden“.
- **Mit eingeschaltetem MCP:** Claude Code, Codex und Qwen Code bekommen den MCP-Server
  von Kladde++ nur für diese Sitzung (Claude Code und Qwen Code: `--mcp-config` mit
  `kladde --mcp`; Codex: `-c mcp_servers.kladde.command="…" -c
  mcp_servers.kladde.args=["--mcp"]`, das `~/.codex/config.toml` nur für diesen Lauf
  überschreibt; die eigene Konfiguration des Agenten bleibt unverändert) und können dann
  live am offenen Dokument arbeiten – jede Änderung sichtbar und Schritt für Schritt
  rückgängig zu machen, mit der üblichen Bestätigung der Verbindung. OpenCode und Codewhale
  haben laut ihrer `--help` keine solche Option: Die erste Nachricht nennt den Befehl
  (`kladde --mcp`) und bittet den Agenten, ihn nicht ohne Ihre Zustimmung dauerhaft
  einzurichten.
- **Eigener Befehl:** ein Name und eine Befehlszeile mit den Platzhaltern von „Ausführen“
  und `$(PROJECT_DIRECTORY)`, z. B. `aider --file $(FULL_CURRENT_PATH)`. Jeder Platzhalter
  wird ein Argument – ein Dateiname wird nie Shell-Code.
- **Sicherheit:** Pfade und Argumente gehen als einzelne Argumente weiter (Leerzeichen,
  Anführungszeichen, `$`, Zeilenumbrüche bleiben, wie sie sind); Makros und MCP können nie
  übergeben. Dateien auf eingehängten Netzlaufwerken gehen wie lokale – nur der Pfad wird
  übergeben.
- **Flatpak:** siehe [die Grenze des Flatpaks](#flatpak) – der Knopf kopiert die
  Befehlszeile (`cd <Projekt> && claude '<Nachricht>'`), im Menü stehen alle bekannten
  Agenten. Bei Gemini CLI, Aider, Goose und Crush (ohne Argument für die Nachricht) zeigt
  ein Dialog den Befehl und kopiert mit „Nachricht kopieren“ die erste Nachricht, sobald
  der Agent läuft.

## Datenschutz

- Kladde++ sendet nichts: keine Telemetrie, kein eigener Netzzugang. Als Flatpak aus seinem Repository installiert, fragt es das Flatpak-Portal Ihres Systems, ob eine neuere Version da ist – die Prüfung macht das System (wie GNOME Software), aktualisiert wird erst nach einem Klick auf „Aktualisieren“. Einstellungen → „Auf neue Versionen hinweisen“ schaltet den Hinweis ab; außerhalb des Flatpaks gibt es ihn nicht.
- Der Zwischenablage-Verlauf liegt **nur im Speicher** – nie in der Sitzung oder einer
  Datei – und überspringt Inhalte, die ein Passwortmanager als geheim kennzeichnet.
- Die Debug-Info (? → Debug-Info) enthält Versionen, Berechtigungen und Einstellungen, aber
  keine Dokumentinhalte, keine Datei- oder Ordnernamen, keinen Benutzer- und keinen
  Rechnernamen.
- Die Sitzung (offene Tabs, ungespeicherter Text) liegt in Ihrem eigenen Datenordner des
  Flatpaks.

## Sprachen

Die Oberfläche gibt es in 26 Sprachen: Englisch, Deutsch, Französisch, Spanisch, Italienisch,
Niederländisch, Polnisch, Portugiesisch (Portugal und Brasilien), Tschechisch, Ungarisch,
Schwedisch, Dänisch, Norwegisch (Bokmål), Finnisch, Türkisch, Griechisch, Russisch,
Ukrainisch, Japanisch, Chinesisch (vereinfacht und traditionell), Koreanisch, Hindi,
Arabisch und – als nicht-kanonische Fan-Übersetzung – Klingonisch. Auf Arabisch läuft die
ganze Oberfläche von rechts nach links; der Textbereich bleibt für Code links nach rechts. Sie folgt der Systemsprache; „Sprache der Oberfläche“ in den Einstellungen
wählt eine andere (nach einem Neustart).

Die erste Fassung jeder Übersetzung außer Deutsch und Englisch wurde maschinell erstellt;
Korrekturen von Muttersprachlern sind sehr willkommen – siehe [TRANSLATING.md](TRANSLATING.md).
Die längeren Hilfeseiten sind in diesen Sprachen englisch.

## Bauen und testen

`tools/cargo.sh` ruft cargo mit dem Build-Ordner in `$XDG_CACHE_HOME/kladde-target` und den
temporären Dateien der Tests in `$XDG_CACHE_HOME/kladde-tmp` auf (Standard `~/.cache/…`: die
lokale Platte – nicht das RAM-gestützte `/tmp` und nicht der Projektordner, der in einem
Sync-Ordner wie Nextcloud liegen kann). `target/debug/kladde` und `kladde-gtk` im Projekt
verweisen auf die gebauten Programme. `tools/flatpak-install.sh` baut und installiert das
Flatpak mit den Ordnern von flatpak-builder in `$XDG_CACHE_HOME/kladde-flatpak`.

```sh
tools/cargo.sh build                 # Debug-Build (cargo mit den Ordnern unten)
tools/cargo.sh test                  # Unit-Tests aller Ziele (ohne Bildschirm)
python3 tools/check-translations.py  # Kataloge: msgfmt, Platzhalter, Mnemonics, Markup
python3 tools/check-urls.py          # Projektadressen an einer Stelle
sh tools/regress.sh                  # alle GUI-Prüfungen (auf dem Host, siehe unten)
```

Die GUI-Prüfungen laufen über `tools/isolated.sh`: Jede Prüfung bekommt einen eigenen
Compositor ohne Bildschirm, einen eigenen D-Bus ohne Dienste, eigene XDG-Ordner und ein
Zeitlimit – sie berührt weder Ihren Desktop noch Ihre Dateien. Nötig sind `mutter`,
`dbus-run-session` und die GTK-Entwicklungspakete; siehe [CONTRIBUTING.md](CONTRIBUTING.md).

Temporäre Dateien der Unit-Tests und Prüfungen bleiben nie liegen: Die Unit-Tests schreiben
unter einen Ordner des Testprozesses (gelöscht, wenn er endet), jeder isolierte Lauf bekommt
ein eigenes `TMPDIR` in seinem Ordner (mit ihm gelöscht), und `tools/regress.sh` schlägt fehl,
wenn ein neues `/tmp/kladde-*` entsteht. Ein Wächter stoppt einen Lauf, der in den Ordnern
über dem Projekt einen neuen Eintrag anlegt. Seine Grenzen: Er sieht nur neue Namen (keine
Änderungen an vorhandenen Dateien), beobachtet nie `/tmp`, `/var/tmp`, `/dev/shm` oder den
Laufzeitordner und übergeht die Temporär- und Protokolldateien von Sync-Programmen wie
Nextcloud (`.~*`, `*.part`, `.sync_*`, `._sync_*`, `.owncloudsync.log*`).

## Marke und Herkunft

„Notepad++“ ist eine Marke ihres Inhabers. Der Name wird hier nur beschreibend verwendet –
als Vorbild von Kladde++. Kladde++ ist weder mit dem Notepad++-Projekt verbunden noch von
ihm unterstützt und verwendet kein Logo oder Bildmaterial von Notepad++.

Der Programmcode wurde unabhängig geschrieben (Clean Room gegenüber dem Vorbild NotepadNext:
dessen Code wurde nicht gelesen); er enthält keinen Programmcode von Notepad++. Die
Standardfarben (aus PowerEditor/src/stylers.model.xml) und einige Farbschemata sind aus
Notepad++ bzw. nppThemes umgewandelt – Lizenzen in [THIRD-PARTY.md](THIRD-PARTY.md).

## Mitmachen und Fehler melden

Fehler und Ideen: <https://github.com/luff-biz/Kladde/issues>. Wie man mitmacht und wie der
Code entstanden ist (mit KI-Hilfe), steht in [CONTRIBUTING.md](CONTRIBUTING.md); bitte
beachten Sie den [Verhaltenskodex](CODE_OF_CONDUCT.md).

Projektseite: <https://github.com/luff-biz/Kladde>

Sicherheitsprobleme: privat über die private Schwachstellenmeldung von GitHub (siehe
[SECURITY.md](SECURITY.md)) – die Betreuer müssen sie im Repository eingeschaltet haben
(Release-Checkliste in [CONTRIBUTING.md](CONTRIBUTING.md#release-checklist-maintainers)).

## Lizenz

Kladde++ ist freie Software unter der [GNU General Public License, Version 3 oder später](LICENSE)
(GPL-3.0-or-later). Teile Dritter und ihre Lizenzen: [THIRD-PARTY.md](THIRD-PARTY.md).
