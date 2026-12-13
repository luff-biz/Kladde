#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes data/app.kladde.Kladde.metainfo.xml and data/app.kladde.Kladde.desktop with all
translations (Paket I). The project address comes from `repository` in Cargo.toml – the one
place where it is kept. Run from app/: python3 tools/gen_appdata.py
The first translations were made by machine; corrections are welcome (TRANSLATING.md)."""
import re
from xml.sax.saxutils import escape

CARGO = open("Cargo.toml", encoding="utf-8").read()
REPO = re.search(r'^repository\s*=\s*"([^"]+)"', CARGO, re.M).group(1)


def release():
    """Issue #17: ONE source for the release – the version from Cargo.toml, its date
    from the CHANGELOG heading "## <version> – YYYY-MM-DD" (never typed here)."""
    version = re.search(r'^version\s*=\s*"([^"]+)"', CARGO, re.M).group(1)
    log = open("CHANGELOG.md", encoding="utf-8").read()
    m = re.search(r"^## " + re.escape(version) + r"\s+[–-]\s+(\d{4}-\d{2}-\d{2})\b", log, re.M)
    if not m:
        raise SystemExit(f"gen_appdata: CHANGELOG.md has no heading \"## {version} – YYYY-MM-DD\" for the version of Cargo.toml")
    return version, m.group(1)
RAW = REPO.replace("https://github.com/", "https://raw.githubusercontent.com/") + "/main"

# summary, first paragraph, 7 list items, 2 captions, metainfo keywords, desktop GenericName,
# desktop Comment, desktop Keywords, desktop action name, release note
T = {
"en": dict(
 summary="Text and code editor inspired by Notepad++",
 p="Kladde++ is a native GNOME text and code editor inspired by Notepad++, written in Rust with GTK 4, libadwaita and GtkSourceView 5. It keeps every tab – also unsaved ones – when you close it, and it never deletes files for good. Kladde++ is an independent project and is not affiliated with or endorsed by Notepad++.",
 items=["Tabs, two views, a session that keeps unsaved documents (also after a crash), named sessions",
  "Syntax highlighting for over 150 languages, Notepad++ user defined languages, folding, hidden lines, change history",
  "Search and replace with regular expressions, find and replace in files with a preview and undo",
  "Column mode, multiple cursors, macros, line tools, compare, completion with parameter hints",
  "Notepad++ or GNOME keyboard shortcuts, a command palette and an optional classic menu bar",
  "Safe saving that checks encodings and changes by other programs",
  "An optional, off-by-default MCP interface for AI assistants"],
 cap=["Code with folding, function list, change history and search results", "The same in the dark style"],
 kw=["text editor", "code editor", "notepad", "syntax highlighting", "regular expressions"],
 generic="Text Editor", comment="Text and code editor with tabs, syntax highlighting and find in files",
 dkw="Text;Editor;Code;Notepad;Plaintext;Programming;MCP;", new="New Document",
 rel="First release: tabs and sessions, syntax highlighting and folding, search and replace (also in files), column mode and multiple cursors, macros, compare, user defined languages, completion, change history, classic menu bar, interface in 22 languages."),
"de": dict(
 summary="Text- und Code-Editor nach dem Vorbild von Notepad++",
 p="Kladde++ ist ein nativer GNOME-Text- und Code-Editor nach dem Vorbild von Notepad++, geschrieben in Rust mit GTK 4, libadwaita und GtkSourceView 5. Beim Schließen bleiben alle Tabs erhalten – auch ungespeicherte –, und Kladde++ löscht nie endgültig. Kladde++ ist ein unabhängiges Projekt und weder mit Notepad++ verbunden noch von Notepad++ unterstützt.",
 items=["Tabs, zwei Ansichten, eine Sitzung, die ungespeicherte Dokumente behält (auch nach einem Absturz), benannte Sitzungen",
  "Syntaxhervorhebung für über 150 Sprachen, benutzerdefinierte Sprachen von Notepad++, Falten, Zeilen ausblenden, Änderungsverlauf",
  "Suchen und Ersetzen mit regulären Ausdrücken, Suchen und Ersetzen in Dateien mit Vorschau und Rückgängig",
  "Spaltenmodus, Mehrfach-Cursor, Makros, Zeilenwerkzeuge, Vergleichen, Autovervollständigung mit Parameterhinweisen",
  "Tastenkürzel wie Notepad++ oder GNOME, eine Befehlspalette und eine optionale klassische Menüleiste",
  "Sicheres Speichern mit Prüfung von Kodierung und fremden Änderungen",
  "Eine optionale, standardmäßig ausgeschaltete MCP-Schnittstelle für KI-Assistenten"],
 cap=["Code mit Faltung, Funktionsliste, Änderungsverlauf und Suchergebnissen", "Dasselbe im dunklen Stil"],
 kw=["Texteditor", "Code-Editor", "Notizblock"],
 generic="Texteditor", comment="Text- und Code-Editor mit Tabs, Syntaxhervorhebung und Suche in Dateien",
 dkw="Text;Editor;Code;Notizblock;Programmieren;MCP;", new="Neues Dokument",
 rel="Erste Fassung: Tabs und Sitzungen, Syntaxhervorhebung und Faltung, Suchen und Ersetzen (auch in Dateien), Spaltenmodus und Mehrfach-Cursor, Makros, Vergleichen, benutzerdefinierte Sprachen, Autovervollständigung, Änderungsverlauf, klassische Menüleiste, Oberfläche in 22 Sprachen."),
"fr": dict(
 summary="Éditeur de texte et de code inspiré de Notepad++",
 p="Kladde++ est un éditeur de texte et de code natif pour GNOME, inspiré de Notepad++, écrit en Rust avec GTK 4, libadwaita et GtkSourceView 5. À la fermeture, il garde tous les onglets – même non enregistrés – et il ne supprime jamais de fichiers définitivement. Kladde++ est un projet indépendant, ni affilié à Notepad++ ni soutenu par lui.",
 items=["Onglets, deux vues, une session qui garde les documents non enregistrés (même après un plantage), sessions nommées",
  "Coloration syntaxique pour plus de 150 langages, langages définis par l'utilisateur de Notepad++, repli, lignes masquées, historique des modifications",
  "Rechercher et remplacer avec expressions régulières, rechercher et remplacer dans les fichiers avec aperçu et annulation",
  "Mode colonne, curseurs multiples, macros, outils de lignes, comparaison, complétion avec aide des paramètres",
  "Raccourcis clavier de Notepad++ ou de GNOME, palette de commandes et barre de menus classique optionnelle",
  "Enregistrement sûr qui vérifie les encodages et les modifications faites par d'autres programmes",
  "Une interface MCP optionnelle, désactivée par défaut, pour les assistants IA"],
 cap=["Code avec repli, liste des fonctions, historique des modifications et résultats de recherche", "La même chose en style sombre"],
 kw=["éditeur de texte", "éditeur de code", "bloc-notes"],
 generic="Éditeur de texte", comment="Éditeur de texte et de code avec onglets, coloration syntaxique et recherche dans les fichiers",
 dkw="Texte;Éditeur;Code;Bloc-notes;Programmation;MCP;", new="Nouveau document",
 rel="Première version, interface en 22 langues."),
"es": dict(
 summary="Editor de texto y código inspirado en Notepad++",
 p="Kladde++ es un editor de texto y código nativo de GNOME inspirado en Notepad++, escrito en Rust con GTK 4, libadwaita y GtkSourceView 5. Al cerrarlo conserva todas las pestañas, también las no guardadas, y nunca borra archivos definitivamente. Kladde++ es un proyecto independiente, no afiliado a Notepad++ ni respaldado por él.",
 items=["Pestañas, dos vistas, una sesión que conserva los documentos sin guardar (también tras un fallo), sesiones con nombre",
  "Resaltado de sintaxis para más de 150 lenguajes, lenguajes definidos por el usuario de Notepad++, plegado, líneas ocultas, historial de cambios",
  "Buscar y reemplazar con expresiones regulares, buscar y reemplazar en archivos con vista previa y deshacer",
  "Modo columna, varios cursores, macros, herramientas de líneas, comparación, autocompletado con ayuda de parámetros",
  "Atajos de teclado de Notepad++ o de GNOME, paleta de comandos y barra de menús clásica opcional",
  "Guardado seguro que comprueba las codificaciones y los cambios de otros programas",
  "Una interfaz MCP opcional y desactivada por defecto para asistentes de IA"],
 cap=["Código con plegado, lista de funciones, historial de cambios y resultados de búsqueda", "Lo mismo en estilo oscuro"],
 kw=["editor de texto", "editor de código", "bloc de notas"],
 generic="Editor de texto", comment="Editor de texto y código con pestañas, resaltado de sintaxis y búsqueda en archivos",
 dkw="Texto;Editor;Código;Bloc de notas;Programación;MCP;", new="Documento nuevo",
 rel="Primera versión, interfaz en 22 idiomas."),
"it": dict(
 summary="Editor di testo e codice ispirato a Notepad++",
 p="Kladde++ è un editor di testo e codice nativo per GNOME ispirato a Notepad++, scritto in Rust con GTK 4, libadwaita e GtkSourceView 5. Alla chiusura mantiene tutte le schede, anche quelle non salvate, e non elimina mai file definitivamente. Kladde++ è un progetto indipendente, non affiliato a Notepad++ né da esso approvato.",
 items=["Schede, due viste, una sessione che conserva i documenti non salvati (anche dopo un crash), sessioni con nome",
  "Evidenziazione della sintassi per oltre 150 linguaggi, linguaggi definiti dall'utente di Notepad++, compressione, righe nascoste, cronologia modifiche",
  "Trova e sostituisci con espressioni regolari, trova e sostituisci nei file con anteprima e annullamento",
  "Modalità colonna, cursori multipli, macro, strumenti per le righe, confronto, completamento con suggerimenti dei parametri",
  "Scorciatoie da tastiera di Notepad++ o di GNOME, tavolozza dei comandi e barra dei menu classica opzionale",
  "Salvataggio sicuro che controlla le codifiche e le modifiche di altri programmi",
  "Un'interfaccia MCP opzionale e disattivata per impostazione predefinita per gli assistenti IA"],
 cap=["Codice con compressione, elenco funzioni, cronologia modifiche e risultati di ricerca", "Lo stesso nello stile scuro"],
 kw=["editor di testo", "editor di codice", "blocco note"],
 generic="Editor di testo", comment="Editor di testo e codice con schede, evidenziazione della sintassi e ricerca nei file",
 dkw="Testo;Editor;Codice;Blocco note;Programmazione;MCP;", new="Nuovo documento",
 rel="Prima versione, interfaccia in 22 lingue."),
"nl": dict(
 summary="Tekst- en code-editor naar het voorbeeld van Notepad++",
 p="Kladde++ is een native GNOME-tekst- en code-editor naar het voorbeeld van Notepad++, geschreven in Rust met GTK 4, libadwaita en GtkSourceView 5. Bij het sluiten blijven alle tabbladen bewaard – ook niet-opgeslagen – en Kladde++ verwijdert nooit definitief. Kladde++ is een onafhankelijk project, niet verbonden met of goedgekeurd door Notepad++.",
 items=["Tabbladen, twee weergaven, een sessie die niet-opgeslagen documenten bewaart (ook na een crash), benoemde sessies",
  "Syntaxiskleuring voor meer dan 150 talen, gebruikergedefinieerde talen van Notepad++, invouwen, verborgen regels, wijzigingsgeschiedenis",
  "Zoeken en vervangen met reguliere expressies, zoeken en vervangen in bestanden met voorbeeld en ongedaan maken",
  "Kolommodus, meerdere cursors, macro's, regelhulpmiddelen, vergelijken, aanvullen met parameterhints",
  "Sneltoetsen van Notepad++ of GNOME, een opdrachtenpalet en een optionele klassieke menubalk",
  "Veilig opslaan dat coderingen en wijzigingen door andere programma's controleert",
  "Een optionele, standaard uitgeschakelde MCP-interface voor AI-assistenten"],
 cap=["Code met invouwen, functielijst, wijzigingsgeschiedenis en zoekresultaten", "Hetzelfde in de donkere stijl"],
 kw=["teksteditor", "code-editor", "kladblok"],
 generic="Teksteditor", comment="Tekst- en code-editor met tabbladen, syntaxiskleuring en zoeken in bestanden",
 dkw="Tekst;Editor;Code;Kladblok;Programmeren;MCP;", new="Nieuw document",
 rel="Eerste versie, interface in 22 talen."),
"pl": dict(
 summary="Edytor tekstu i kodu wzorowany na Notepad++",
 p="Kladde++ to natywny edytor tekstu i kodu dla GNOME wzorowany na Notepad++, napisany w Rust z użyciem GTK 4, libadwaita i GtkSourceView 5. Przy zamykaniu zachowuje wszystkie karty – także niezapisane – i nigdy nie usuwa plików na stałe. Kladde++ to niezależny projekt, niepowiązany z Notepad++ i niewspierany przez niego.",
 items=["Karty, dwa widoki, sesja zachowująca niezapisane dokumenty (także po awarii), nazwane sesje",
  "Podświetlanie składni dla ponad 150 języków, języki użytkownika z Notepad++, zwijanie, ukryte wiersze, historia zmian",
  "Wyszukiwanie i zastępowanie z wyrażeniami regularnymi, wyszukiwanie i zastępowanie w plikach z podglądem i cofaniem",
  "Tryb kolumnowy, wiele kursorów, makra, narzędzia do wierszy, porównywanie, uzupełnianie z podpowiedziami parametrów",
  "Skróty klawiszowe Notepad++ lub GNOME, paleta poleceń i opcjonalny klasyczny pasek menu",
  "Bezpieczny zapis sprawdzający kodowania i zmiany wprowadzone przez inne programy",
  "Opcjonalny, domyślnie wyłączony interfejs MCP dla asystentów AI"],
 cap=["Kod ze zwijaniem, listą funkcji, historią zmian i wynikami wyszukiwania", "To samo w ciemnym stylu"],
 kw=["edytor tekstu", "edytor kodu", "notatnik"],
 generic="Edytor tekstu", comment="Edytor tekstu i kodu z kartami, podświetlaniem składni i wyszukiwaniem w plikach",
 dkw="Tekst;Edytor;Kod;Notatnik;Programowanie;MCP;", new="Nowy dokument",
 rel="Pierwsze wydanie, interfejs w 22 językach."),
"pt": dict(
 summary="Editor de texto e código inspirado no Notepad++",
 p="O Kladde++ é um editor de texto e código nativo do GNOME inspirado no Notepad++, escrito em Rust com GTK 4, libadwaita e GtkSourceView 5. Ao fechar mantém todos os separadores – também os não guardados – e nunca elimina ficheiros definitivamente. O Kladde++ é um projeto independente, não afiliado ao Notepad++ nem apoiado por ele.",
 items=["Separadores, duas vistas, uma sessão que mantém documentos não guardados (também após uma falha), sessões com nome",
  "Realce de sintaxe para mais de 150 linguagens, linguagens definidas pelo utilizador do Notepad++, recolha, linhas ocultas, histórico de alterações",
  "Localizar e substituir com expressões regulares, localizar e substituir em ficheiros com pré-visualização e anulação",
  "Modo de coluna, múltiplos cursores, macros, ferramentas de linhas, comparação, preenchimento com dicas de parâmetros",
  "Atalhos de teclado do Notepad++ ou do GNOME, paleta de comandos e barra de menus clássica opcional",
  "Gravação segura que verifica codificações e alterações feitas por outros programas",
  "Uma interface MCP opcional, desligada por predefinição, para assistentes de IA"],
 cap=["Código com recolha, lista de funções, histórico de alterações e resultados de pesquisa", "O mesmo no estilo escuro"],
 kw=["editor de texto", "editor de código", "bloco de notas"],
 generic="Editor de texto", comment="Editor de texto e código com separadores, realce de sintaxe e pesquisa em ficheiros",
 dkw="Texto;Editor;Código;Bloco de notas;Programação;MCP;", new="Novo documento",
 rel="Primeira versão, interface em 22 idiomas."),
"pt_BR": dict(
 summary="Editor de texto e código inspirado no Notepad++",
 p="O Kladde++ é um editor de texto e código nativo do GNOME inspirado no Notepad++, escrito em Rust com GTK 4, libadwaita e GtkSourceView 5. Ao fechar, ele mantém todas as abas – também as não salvas – e nunca exclui arquivos definitivamente. O Kladde++ é um projeto independente, não afiliado ao Notepad++ nem endossado por ele.",
 items=["Abas, duas visualizações, uma sessão que mantém documentos não salvos (também após uma falha), sessões nomeadas",
  "Realce de sintaxe para mais de 150 linguagens, linguagens definidas pelo usuário do Notepad++, recolhimento, linhas ocultas, histórico de alterações",
  "Localizar e substituir com expressões regulares, localizar e substituir em arquivos com prévia e desfazer",
  "Modo de coluna, múltiplos cursores, macros, ferramentas de linha, comparação, autocompletar com dicas de parâmetros",
  "Atalhos de teclado do Notepad++ ou do GNOME, paleta de comandos e barra de menus clássica opcional",
  "Gravação segura que verifica codificações e alterações feitas por outros programas",
  "Uma interface MCP opcional, desativada por padrão, para assistentes de IA"],
 cap=["Código com recolhimento, lista de funções, histórico de alterações e resultados de pesquisa", "O mesmo no estilo escuro"],
 kw=["editor de texto", "editor de código", "bloco de notas"],
 generic="Editor de texto", comment="Editor de texto e código com abas, realce de sintaxe e pesquisa em arquivos",
 dkw="Texto;Editor;Código;Bloco de notas;Programação;MCP;", new="Novo documento",
 rel="Primeira versão, interface em 22 idiomas."),
"cs": dict(
 summary="Textový editor a editor kódu inspirovaný Notepad++",
 p="Kladde++ je nativní textový editor a editor kódu pro GNOME inspirovaný Notepad++, napsaný v Rustu s GTK 4, libadwaita a GtkSourceView 5. Při zavření zachová všechny karty – i neuložené – a nikdy nemaže soubory natrvalo. Kladde++ je nezávislý projekt, není spojen s Notepad++ ani jím podporován.",
 items=["Karty, dvě zobrazení, relace, která uchová neuložené dokumenty (i po pádu), pojmenované relace",
  "Zvýraznění syntaxe pro více než 150 jazyků, uživatelsky definované jazyky Notepad++, sbalování, skryté řádky, historie změn",
  "Hledání a nahrazování s regulárními výrazy, hledání a nahrazování v souborech s náhledem a vrácením",
  "Sloupcový režim, více kurzorů, makra, nástroje pro řádky, porovnání, doplňování s nápovědou k parametrům",
  "Klávesové zkratky Notepad++ nebo GNOME, paleta příkazů a volitelný klasický panel nabídek",
  "Bezpečné ukládání, které kontroluje kódování a změny jinými programy",
  "Volitelné, ve výchozím stavu vypnuté rozhraní MCP pro asistenty AI"],
 cap=["Kód se sbalováním, seznamem funkcí, historií změn a výsledky hledání", "Totéž v tmavém stylu"],
 kw=["textový editor", "editor kódu", "poznámkový blok"],
 generic="Textový editor", comment="Textový editor a editor kódu s kartami, zvýrazněním syntaxe a hledáním v souborech",
 dkw="Text;Editor;Kód;Poznámkový blok;Programování;MCP;", new="Nový dokument",
 rel="První vydání, rozhraní ve 22 jazycích."),
"sv": dict(
 summary="Text- och kodredigerare inspirerad av Notepad++",
 p="Kladde++ är en inbyggd text- och kodredigerare för GNOME inspirerad av Notepad++, skriven i Rust med GTK 4, libadwaita och GtkSourceView 5. När den stängs behålls alla flikar – även osparade – och den raderar aldrig filer för gott. Kladde++ är ett fristående projekt, inte knutet till eller godkänt av Notepad++.",
 items=["Flikar, två vyer, en session som behåller osparade dokument (även efter en krasch), namngivna sessioner",
  "Syntaxfärgning för över 150 språk, användardefinierade språk från Notepad++, vikning, dolda rader, ändringshistorik",
  "Sök och ersätt med reguljära uttryck, sök och ersätt i filer med förhandsvisning och ångra",
  "Kolumnläge, flera markörer, makron, radverktyg, jämförelse, komplettering med parametertips",
  "Kortkommandon från Notepad++ eller GNOME, en kommandopalett och en valfri klassisk menyrad",
  "Säker sparning som kontrollerar kodningar och ändringar från andra program",
  "Ett valfritt MCP-gränssnitt för AI-assistenter, avstängt som standard"],
 cap=["Kod med vikning, funktionslista, ändringshistorik och sökresultat", "Samma sak i den mörka stilen"],
 kw=["textredigerare", "kodredigerare", "anteckningar"],
 generic="Textredigerare", comment="Text- och kodredigerare med flikar, syntaxfärgning och sökning i filer",
 dkw="Text;Redigerare;Kod;Anteckningar;Programmering;MCP;", new="Nytt dokument",
 rel="Första versionen, gränssnitt på 22 språk."),
"da": dict(
 summary="Tekst- og kodeeditor inspireret af Notepad++",
 p="Kladde++ er en indbygget tekst- og kodeeditor til GNOME inspireret af Notepad++, skrevet i Rust med GTK 4, libadwaita og GtkSourceView 5. Når den lukkes, beholdes alle faneblade – også dem, der ikke er gemt – og den sletter aldrig filer for altid. Kladde++ er et uafhængigt projekt, hverken tilknyttet eller godkendt af Notepad++.",
 items=["Faneblade, to visninger, en session, der beholder dokumenter, som ikke er gemt (også efter et nedbrud), navngivne sessioner",
  "Syntaksfremhævning for over 150 sprog, brugerdefinerede sprog fra Notepad++, foldning, skjulte linjer, ændringshistorik",
  "Søg og erstat med regulære udtryk, søg og erstat i filer med forhåndsvisning og fortryd",
  "Kolonnetilstand, flere markører, makroer, linjeværktøjer, sammenligning, fuldførelse med parametertip",
  "Tastaturgenveje fra Notepad++ eller GNOME, en kommandopalet og en valgfri klassisk menulinje",
  "Sikker gemning, der kontrollerer kodninger og ændringer fra andre programmer",
  "En valgfri MCP-grænseflade til AI-assistenter, slået fra som standard"],
 cap=["Kode med foldning, funktionsliste, ændringshistorik og søgeresultater", "Det samme i den mørke stil"],
 kw=["teksteditor", "kodeeditor", "notesblok"],
 generic="Teksteditor", comment="Tekst- og kodeeditor med faneblade, syntaksfremhævning og søgning i filer",
 dkw="Tekst;Editor;Kode;Notesblok;Programmering;MCP;", new="Nyt dokument",
 rel="Første udgivelse, brugerflade på 22 sprog."),
"nb": dict(
 summary="Tekst- og koderedigering inspirert av Notepad++",
 p="Kladde++ er en innebygd tekst- og kodebehandler for GNOME inspirert av Notepad++, skrevet i Rust med GTK 4, libadwaita og GtkSourceView 5. Når den lukkes, beholdes alle faner – også de som ikke er lagret – og den sletter aldri filer for godt. Kladde++ er et uavhengig prosjekt, verken tilknyttet eller godkjent av Notepad++.",
 items=["Faner, to visninger, en økt som beholder dokumenter som ikke er lagret (også etter et krasj), navngitte økter",
  "Syntaksutheving for over 150 språk, brukerdefinerte språk fra Notepad++, bretting, skjulte linjer, endringshistorikk",
  "Søk og erstatt med regulære uttrykk, søk og erstatt i filer med forhåndsvisning og angre",
  "Kolonnemodus, flere markører, makroer, linjeverktøy, sammenligning, fullføring med parametertips",
  "Hurtigtaster fra Notepad++ eller GNOME, en kommandopalett og en valgfri klassisk menylinje",
  "Trygg lagring som kontrollerer kodinger og endringer fra andre programmer",
  "Et valgfritt MCP-grensesnitt for KI-assistenter, slått av som standard"],
 cap=["Kode med bretting, funksjonsliste, endringshistorikk og søkeresultater", "Det samme i den mørke stilen"],
 kw=["tekstbehandler", "koderedigering", "notisblokk"],
 generic="Tekstbehandler", comment="Tekst- og koderedigering med faner, syntaksutheving og søk i filer",
 dkw="Tekst;Redigering;Kode;Notisblokk;Programmering;MCP;", new="Nytt dokument",
 rel="Første utgave, grensesnitt på 22 språk."),
"fi": dict(
 summary="Notepad++:n innoittama teksti- ja koodieditori",
 p="Kladde++ on Notepad++:n innoittama GNOMEn natiivi teksti- ja koodieditori, kirjoitettu Rustilla käyttäen GTK 4:ää, libadwaitaa ja GtkSourceView 5:tä. Suljettaessa se säilyttää kaikki välilehdet – myös tallentamattomat – eikä koskaan poista tiedostoja lopullisesti. Kladde++ on itsenäinen projekti, joka ei ole Notepad++:aan sidoksissa eikä sen tukema.",
 items=["Välilehdet, kaksi näkymää, istunto, joka säilyttää tallentamattomat asiakirjat (myös kaatumisen jälkeen), nimetyt istunnot",
  "Syntaksikorostus yli 150 kielelle, Notepad++:n käyttäjän määrittämät kielet, laskostus, piilotetut rivit, muutoshistoria",
  "Etsi ja korvaa säännöllisillä lausekkeilla, etsi ja korvaa tiedostoissa esikatselun ja kumoamisen kanssa",
  "Saraketila, useita kohdistimia, makrot, rivityökalut, vertailu, täydennys parametrivihjeineen",
  "Notepad++:n tai GNOMEn pikanäppäimet, komentopaletti ja valinnainen perinteinen valikkorivi",
  "Turvallinen tallennus, joka tarkistaa koodaukset ja muiden ohjelmien tekemät muutokset",
  "Valinnainen, oletuksena pois päältä oleva MCP-liittymä tekoälyavustajille"],
 cap=["Koodi laskostuksen, funktioluettelon, muutoshistorian ja hakutulosten kanssa", "Sama tummalla tyylillä"],
 kw=["tekstieditori", "koodieditori", "muistio"],
 generic="Tekstieditori", comment="Teksti- ja koodieditori välilehdillä, syntaksikorostuksella ja tiedostohaulla",
 dkw="Teksti;Editori;Koodi;Muistio;Ohjelmointi;MCP;", new="Uusi asiakirja",
 rel="Ensimmäinen julkaisu, käyttöliittymä 22 kielellä."),
"tr": dict(
 summary="Notepad++'tan esinlenen metin ve kod düzenleyici",
 p="Kladde++, Notepad++'tan esinlenen, Rust ile GTK 4, libadwaita ve GtkSourceView 5 kullanılarak yazılmış yerel bir GNOME metin ve kod düzenleyicisidir. Kapatıldığında tüm sekmeleri – kaydedilmemiş olanları da – korur ve dosyaları asla kalıcı olarak silmez. Kladde++ bağımsız bir projedir; Notepad++ ile bağlantılı değildir ve onun tarafından desteklenmez.",
 items=["Sekmeler, iki görünüm, kaydedilmemiş belgeleri koruyan bir oturum (çökmeden sonra da), adlandırılmış oturumlar",
  "150'den fazla dil için sözdizimi vurgulama, Notepad++ kullanıcı tanımlı dilleri, daraltma, gizli satırlar, değişiklik geçmişi",
  "Düzenli ifadelerle bul ve değiştir, önizleme ve geri alma ile dosyalarda bul ve değiştir",
  "Sütun modu, çoklu imleç, makrolar, satır araçları, karşılaştırma, parametre ipuçlu otomatik tamamlama",
  "Notepad++ veya GNOME klavye kısayolları, komut paleti ve isteğe bağlı klasik menü çubuğu",
  "Kodlamaları ve başka programların yaptığı değişiklikleri denetleyen güvenli kaydetme",
  "Yapay zekâ asistanları için isteğe bağlı, varsayılan olarak kapalı bir MCP arayüzü"],
 cap=["Daraltma, işlev listesi, değişiklik geçmişi ve arama sonuçlarıyla kod", "Aynısı koyu stilde"],
 kw=["metin düzenleyici", "kod düzenleyici", "not defteri"],
 generic="Metin Düzenleyici", comment="Sekmeli, sözdizimi vurgulamalı ve dosyalarda aramalı metin ve kod düzenleyici",
 dkw="Metin;Düzenleyici;Kod;Not defteri;Programlama;MCP;", new="Yeni Belge",
 rel="İlk sürüm, 22 dilde arayüz."),
"ru": dict(
 summary="Редактор текста и кода по мотивам Notepad++",
 p="Kladde++ – нативный редактор текста и кода для GNOME по мотивам Notepad++, написанный на Rust с GTK 4, libadwaita и GtkSourceView 5. При закрытии он сохраняет все вкладки – в том числе несохранённые – и никогда не удаляет файлы безвозвратно. Kladde++ – независимый проект, не связанный с Notepad++ и не одобренный им.",
 items=["Вкладки, два вида, сеанс, сохраняющий несохранённые документы (и после сбоя), именованные сеансы",
  "Подсветка синтаксиса для более чем 150 языков, пользовательские языки Notepad++, сворачивание, скрытые строки, история изменений",
  "Поиск и замена с регулярными выражениями, поиск и замена в файлах с предпросмотром и отменой",
  "Режим столбцов, несколько курсоров, макросы, инструменты для строк, сравнение, автодополнение с подсказками параметров",
  "Сочетания клавиш Notepad++ или GNOME, палитра команд и необязательная классическая строка меню",
  "Безопасное сохранение с проверкой кодировок и изменений другими программами",
  "Необязательный, по умолчанию выключенный интерфейс MCP для ИИ-ассистентов"],
 cap=["Код со сворачиванием, списком функций, историей изменений и результатами поиска", "То же в тёмном стиле"],
 kw=["текстовый редактор", "редактор кода", "блокнот"],
 generic="Текстовый редактор", comment="Редактор текста и кода с вкладками, подсветкой синтаксиса и поиском в файлах",
 dkw="Текст;Редактор;Код;Блокнот;Программирование;MCP;", new="Новый документ",
 rel="Первый выпуск, интерфейс на 22 языках."),
"uk": dict(
 summary="Редактор тексту й коду за мотивами Notepad++",
 p="Kladde++ – нативний редактор тексту й коду для GNOME за мотивами Notepad++, написаний на Rust з GTK 4, libadwaita і GtkSourceView 5. Під час закриття він зберігає всі вкладки – також незбережені – і ніколи не видаляє файли остаточно. Kladde++ – незалежний проєкт, не пов'язаний із Notepad++ і не схвалений ним.",
 items=["Вкладки, два вигляди, сеанс, що зберігає незбережені документи (і після збою), іменовані сеанси",
  "Підсвічування синтаксису для понад 150 мов, мови користувача Notepad++, згортання, приховані рядки, історія змін",
  "Пошук і заміна з регулярними виразами, пошук і заміна у файлах з попереднім переглядом і скасуванням",
  "Режим стовпців, кілька курсорів, макроси, інструменти для рядків, порівняння, автодоповнення з підказками параметрів",
  "Клавіатурні скорочення Notepad++ або GNOME, палітра команд і необов'язковий класичний рядок меню",
  "Безпечне збереження з перевіркою кодувань і змін іншими програмами",
  "Необов'язковий, типово вимкнений інтерфейс MCP для ШІ-асистентів"],
 cap=["Код зі згортанням, списком функцій, історією змін і результатами пошуку", "Те саме в темному стилі"],
 kw=["текстовий редактор", "редактор коду", "блокнот"],
 generic="Текстовий редактор", comment="Редактор тексту й коду з вкладками, підсвічуванням синтаксису та пошуком у файлах",
 dkw="Текст;Редактор;Код;Блокнот;Програмування;MCP;", new="Новий документ",
 rel="Перший випуск, інтерфейс 22 мовами."),
"ja": dict(
 summary="Notepad++ に着想を得たテキスト・コードエディター",
 p="Kladde++ は Notepad++ に着想を得た GNOME ネイティブのテキスト・コードエディターで、Rust と GTK 4、libadwaita、GtkSourceView 5 で書かれています。閉じるときにすべてのタブ (未保存のものも含む) を保持し、ファイルを完全に削除することはありません。Kladde++ は独立したプロジェクトであり、Notepad++ と提携も承認もされていません。",
 items=["タブ、2 つのビュー、未保存のドキュメントを (クラッシュ後も) 保持するセッション、名前付きセッション",
  "150 以上の言語の構文ハイライト、Notepad++ のユーザー定義言語、折りたたみ、行の非表示、変更履歴",
  "正規表現による検索と置換、プレビューと取り消しに対応したファイル内検索・置換",
  "矩形選択モード、マルチカーソル、マクロ、行ツール、比較、引数のヒント付き自動補完",
  "Notepad++ または GNOME のキーボードショートカット、コマンドパレット、オプションのクラシックメニューバー",
  "エンコーディングと他のプログラムによる変更を確認する安全な保存",
  "AI アシスタント用の MCP インターフェース (オプション、既定ではオフ)"],
 cap=["折りたたみ、関数一覧、変更履歴、検索結果を表示したコード", "同じ画面のダークスタイル"],
 kw=["テキストエディター", "コードエディター", "メモ帳"],
 generic="テキストエディター", comment="タブ、構文ハイライト、ファイル内検索を備えたテキスト・コードエディター",
 dkw="テキスト;エディター;コード;メモ帳;プログラミング;MCP;", new="新しいドキュメント",
 rel="最初のリリース。インターフェースは 22 言語に対応。"),
"zh_CN": dict(
 summary="受 Notepad++ 启发的文本和代码编辑器",
 p="Kladde++ 是一个受 Notepad++ 启发的 GNOME 原生文本和代码编辑器，使用 Rust 及 GTK 4、libadwaita 和 GtkSourceView 5 编写。关闭时它会保留所有标签页（包括未保存的），并且从不永久删除文件。Kladde++ 是一个独立项目，与 Notepad++ 无关联，也未获其认可。",
 items=["标签页、两个视图、保留未保存文档的会话（崩溃后也是）、命名会话",
  "150 多种语言的语法高亮、Notepad++ 用户自定义语言、折叠、隐藏行、更改历史",
  "使用正则表达式查找和替换，带预览和撤销的在文件中查找和替换",
  "列模式、多光标、宏、行工具、比较、带参数提示的自动补全",
  "Notepad++ 或 GNOME 键盘快捷键、命令面板和可选的经典菜单栏",
  "检查编码和其他程序所做更改的安全保存",
  "可选的、默认关闭的面向 AI 助手的 MCP 接口"],
 cap=["带折叠、函数列表、更改历史和搜索结果的代码", "深色风格下的同一画面"],
 kw=["文本编辑器", "代码编辑器", "记事本"],
 generic="文本编辑器", comment="带标签页、语法高亮和文件内搜索的文本和代码编辑器",
 dkw="文本;编辑器;代码;记事本;编程;MCP;", new="新建文档",
 rel="首个版本，界面支持 22 种语言。"),
"ko": dict(
 summary="Notepad++에서 영감을 받은 텍스트 및 코드 편집기",
 p="Kladde++는 Notepad++에서 영감을 받은 GNOME 네이티브 텍스트 및 코드 편집기로, Rust와 GTK 4, libadwaita, GtkSourceView 5로 작성되었습니다. 닫을 때 모든 탭 (저장하지 않은 탭 포함)을 유지하며, 파일을 영구 삭제하지 않습니다. Kladde++는 독립 프로젝트이며 Notepad++와 제휴하거나 보증받지 않았습니다.",
 items=["탭, 두 개의 보기, 저장하지 않은 문서를 유지하는 세션 (충돌 후에도), 이름 있는 세션",
  "150개 이상의 언어 구문 강조, Notepad++ 사용자 정의 언어, 접기, 줄 숨기기, 변경 기록",
  "정규 표현식 찾기 및 바꾸기, 미리 보기와 실행 취소가 있는 파일에서 찾기 및 바꾸기",
  "열 모드, 다중 커서, 매크로, 줄 도구, 비교, 매개변수 힌트가 있는 자동 완성",
  "Notepad++ 또는 GNOME 바로 가기 키, 명령 팔레트, 선택 사항인 클래식 메뉴 표시줄",
  "인코딩과 다른 프로그램의 변경을 확인하는 안전한 저장",
  "AI 도우미를 위한 선택 사항 MCP 인터페이스 (기본값은 꺼짐)"],
 cap=["접기, 함수 목록, 변경 기록, 검색 결과가 있는 코드", "어두운 스타일의 같은 화면"],
 kw=["텍스트 편집기", "코드 편집기", "메모장"],
 generic="텍스트 편집기", comment="탭, 구문 강조, 파일에서 찾기를 갖춘 텍스트 및 코드 편집기",
 dkw="텍스트;편집기;코드;메모장;프로그래밍;MCP;", new="새 문서",
 rel="첫 릴리스, 22개 언어 인터페이스."),
"hi": dict(
 summary="Notepad++ से प्रेरित टेक्स्ट और कोड एडिटर",
 p="Kladde++ Notepad++ से प्रेरित एक नेटिव GNOME टेक्स्ट और कोड एडिटर है, जो Rust में GTK 4, libadwaita और GtkSourceView 5 के साथ लिखा गया है। बंद करने पर यह सभी टैब रखता है – बिना सहेजे भी – और फ़ाइलें कभी स्थायी रूप से नहीं हटाता। Kladde++ एक स्वतंत्र प्रोजेक्ट है, न Notepad++ से संबद्ध, न उसके द्वारा समर्थित।",
 items=["टैब, दो दृश्य, बिना सहेजे दस्तावेज़ों को रखने वाला सत्र (क्रैश के बाद भी), नामित सत्र",
  "150 से अधिक भाषाओं के लिए सिंटैक्स हाइलाइटिंग, Notepad++ की उपयोगकर्ता परिभाषित भाषाएँ, संक्षिप्त करना, छिपी पंक्तियाँ, परिवर्तन इतिहास",
  "रेगुलर एक्सप्रेशन के साथ खोजें और बदलें, पूर्वावलोकन और पूर्ववत के साथ फ़ाइलों में खोजें और बदलें",
  "कॉलम मोड, एकाधिक कर्सर, मैक्रो, पंक्ति उपकरण, तुलना, पैरामीटर संकेत के साथ स्वतः पूर्ण",
  "Notepad++ या GNOME कीबोर्ड शॉर्टकट, कमांड पैलेट और वैकल्पिक क्लासिक मेनू बार",
  "एन्कोडिंग और दूसरे प्रोग्रामों के बदलावों की जाँच करने वाला सुरक्षित सहेजना",
  "एआई सहायकों के लिए वैकल्पिक, डिफ़ॉल्ट रूप से बंद MCP इंटरफ़ेस"],
 cap=["संक्षिप्त करना, फ़ंक्शन सूची, परिवर्तन इतिहास और खोज परिणामों के साथ कोड", "गहरी शैली में वही"],
 kw=["टेक्स्ट एडिटर", "कोड एडिटर", "नोटपैड"],
 generic="टेक्स्ट एडिटर", comment="टैब, सिंटैक्स हाइलाइटिंग और फ़ाइलों में खोज वाला टेक्स्ट और कोड एडिटर",
 dkw="टेक्स्ट;एडिटर;कोड;नोटपैड;प्रोग्रामिंग;MCP;", new="नया दस्तावेज़",
 rel="पहली रिलीज़, 22 भाषाओं में इंटरफ़ेस।"),
"hu": dict(
 summary="Szöveg- és kódszerkesztő a Notepad++ mintájára",
 p="A Kladde++ egy natív GNOME szöveg- és kódszerkesztő a Notepad++ mintájára, Rust nyelven írva GTK 4, libadwaita és GtkSourceView 5 használatával. Bezáráskor megtart minden lapot – a nem mentetteket is –, és soha nem töröl véglegesen fájlokat. A Kladde++ független projekt, nem kapcsolódik a Notepad++-hoz, és az nem is támogatja.",
 items=["Lapok, két nézet, a nem mentett dokumentumokat is megtartó munkamenet (összeomlás után is), elnevezett munkamenetek",
  "Szintaxiskiemelés több mint 150 nyelvhez, a Notepad++ felhasználói nyelvei, összecsukás, rejtett sorok, változáselőzmények",
  "Keresés és csere reguláris kifejezésekkel, keresés és csere fájlokban előnézettel és visszavonással",
  "Oszlopmód, több kurzor, makrók, soreszközök, összehasonlítás, kiegészítés paramétertippekkel",
  "Notepad++ vagy GNOME billentyűparancsok, parancspaletta és választható klasszikus menüsor",
  "Biztonságos mentés, amely ellenőrzi a kódolást és más programok módosításait",
  "Választható, alapból kikapcsolt MCP-felület MI-asszisztensekhez"],
 cap=["Kód összecsukással, függvénylistával, változáselőzményekkel és keresési találatokkal", "Ugyanez sötét stílusban"],
 kw=["szövegszerkesztő", "kódszerkesztő", "jegyzettömb"],
 generic="Szövegszerkesztő", comment="Szöveg- és kódszerkesztő lapokkal, szintaxiskiemeléssel és kereséssel fájlokban",
 dkw="Szöveg;Szerkesztő;Kód;Jegyzettömb;Programozás;MCP;", new="Új dokumentum",
 rel="Első kiadás, a felület 22 nyelven."),
"el": dict(
 summary="Επεξεργαστής κειμένου και κώδικα εμπνευσμένος από το Notepad++",
 p="Το Kladde++ είναι ένας εγγενής επεξεργαστής κειμένου και κώδικα για το GNOME, εμπνευσμένος από το Notepad++, γραμμένος σε Rust με GTK 4, libadwaita και GtkSourceView 5. Όταν κλείνει, κρατά όλες τις καρτέλες – και τις μη αποθηκευμένες – και δεν διαγράφει ποτέ οριστικά αρχεία. Το Kladde++ είναι ανεξάρτητο έργο και δεν συνδέεται με το Notepad++ ούτε υποστηρίζεται από αυτό.",
 items=["Καρτέλες, δύο προβολές, συνεδρία που κρατά τα μη αποθηκευμένα έγγραφα (και μετά από κατάρρευση), συνεδρίες με όνομα",
  "Επισήμανση σύνταξης για πάνω από 150 γλώσσες, γλώσσες χρήστη του Notepad++, δίπλωση, κρυφές γραμμές, ιστορικό αλλαγών",
  "Αναζήτηση και αντικατάσταση με κανονικές εκφράσεις, αναζήτηση και αντικατάσταση σε αρχεία με προεπισκόπηση και αναίρεση",
  "Λειτουργία στηλών, πολλαπλοί δρομείς, μακροεντολές, εργαλεία γραμμών, σύγκριση, συμπλήρωση με υποδείξεις παραμέτρων",
  "Συντομεύσεις πληκτρολογίου του Notepad++ ή του GNOME, παλέτα εντολών και προαιρετική κλασική γραμμή μενού",
  "Ασφαλής αποθήκευση που ελέγχει την κωδικοποίηση και τις αλλαγές άλλων προγραμμάτων",
  "Προαιρετική, απενεργοποιημένη από προεπιλογή διεπαφή MCP για βοηθούς ΤΝ"],
 cap=["Κώδικας με δίπλωση, λίστα συναρτήσεων, ιστορικό αλλαγών και αποτελέσματα αναζήτησης", "Το ίδιο με σκούρο στυλ"],
 kw=["επεξεργαστής κειμένου", "επεξεργαστής κώδικα", "σημειωματάριο"],
 generic="Επεξεργαστής κειμένου", comment="Επεξεργαστής κειμένου και κώδικα με καρτέλες, επισήμανση σύνταξης και αναζήτηση σε αρχεία",
 dkw="Κείμενο;Επεξεργαστής;Κώδικας;Σημειωματάριο;Προγραμματισμός;MCP;", new="Νέο έγγραφο",
 rel="Πρώτη έκδοση, διεπαφή σε 22 γλώσσες."),
"zh_TW": dict(
 summary="受 Notepad++ 啟發的文字與程式碼編輯器",
 p="Kladde++ 是一款受 Notepad++ 啟發的 GNOME 原生文字與程式碼編輯器，以 Rust 搭配 GTK 4、libadwaita 和 GtkSourceView 5 撰寫。關閉時會保留所有分頁（包括尚未儲存的），且從不永久刪除檔案。Kladde++ 是獨立專案，與 Notepad++ 無關，也未獲其認可。",
 items=["分頁、兩個檢視、保留未儲存文件的工作階段（當機後亦然）、具名工作階段",
  "超過 150 種語言的語法突顯、Notepad++ 使用者自訂語言、摺疊、隱藏行、變更記錄",
  "以正規表示式搜尋與取代，在檔案中搜尋與取代並提供預覽與復原",
  "欄模式、多重游標、巨集、行工具、比較、附參數提示的自動完成",
  "Notepad++ 或 GNOME 鍵盤快速鍵、指令面板與可選的傳統選單列",
  "安全儲存：檢查編碼與其他程式所做的變更",
  "可選、預設關閉的 MCP 介面，供 AI 助理使用"],
 cap=["具摺疊、函式清單、變更記錄與搜尋結果的程式碼", "相同畫面的深色樣式"],
 kw=["文字編輯器", "程式碼編輯器", "記事本"],
 generic="文字編輯器", comment="具分頁、語法突顯與檔案內搜尋的文字與程式碼編輯器",
 dkw="文字;編輯器;程式碼;記事本;程式設計;MCP;", new="新文件",
 rel="首次發行，介面支援 22 種語言。"),
"ar": dict(
 summary="محرر نصوص وشيفرات مستوحى من Notepad++",
 p="Kladde++ محرر نصوص وشيفرات أصيل لبيئة GNOME مستوحى من Notepad++، مكتوب بلغة Rust باستخدام GTK 4 وlibadwaita وGtkSourceView 5. عند إغلاقه يحتفظ بكل الألسنة – حتى غير المحفوظة – ولا يحذف الملفات نهائيًا أبدًا. Kladde++ مشروع مستقل، ليس تابعًا لـ Notepad++ ولا مدعومًا منه.",
 items=["ألسنة، وعرضان، وجلسة تحتفظ بالمستندات غير المحفوظة (حتى بعد الانهيار)، وجلسات مسماة",
  "تلوين الصياغة لأكثر من 150 لغة، ولغات Notepad++ المعرّفة من المستخدم، والطي، والأسطر المخفية، وسجل التغييرات",
  "البحث والاستبدال بالتعابير النمطية، والبحث والاستبدال في الملفات مع معاينة وتراجع",
  "وضع الأعمدة، والمؤشرات المتعددة، والماكرو، وأدوات الأسطر، والمقارنة، والإكمال مع تلميحات المعاملات",
  "اختصارات لوحة المفاتيح من Notepad++ أو GNOME، ولوحة أوامر، وشريط قوائم كلاسيكي اختياري",
  "حفظ آمن يتحقق من الترميز ومن تغييرات البرامج الأخرى",
  "واجهة MCP اختيارية ومعطّلة افتراضيًا لمساعدي الذكاء الاصطناعي"],
 cap=["شيفرة مع الطي وقائمة الدوال وسجل التغييرات ونتائج البحث", "الشيء نفسه بالنمط الداكن"],
 kw=["محرر نصوص", "محرر شيفرات", "مفكرة"],
 generic="محرر نصوص", comment="محرر نصوص وشيفرات بالألسنة وتلوين الصياغة والبحث في الملفات",
 dkw="نص;محرر;شيفرة;مفكرة;برمجة;MCP;", new="مستند جديد",
 rel="الإصدار الأول، الواجهة بـ 22 لغة."),
"tlh": dict(
 summary="ghItlh ngoq je choHwI' (Notepad++ ruchmoH)",
 p="Kladde++ ghaH GNOME ghItlh ngoq je choHwI', Notepad++ ruchmoH; Rust, GTK 4, libadwaita, GtkSourceView 5 je lo'DI' ghItlhlu'. SoQmoHlu'DI' QIn mI'mey Hoch pol – pollu'be'bogh je – 'ej not reH De'wI' teywI' Qaw'. Kladde++ jInmol nIH ghaH; Notepad++ rarbe' 'ej Notepad++ QaHbe'. (tlhIngan Hol mughmeH mu'mey: fan mughghach, ngo'be'.)",
 items=["QIn mI'mey, cha' legh, poH ghItlhmey pollu'be'bogh polbogh (Qaw'pu'DI' je), poHmey pong ghajbogh",
  "150 law' Holmey mu'tlhegh wovmoH, Notepad++ lo'wI' Holmey, lup, tlheghmey So'lu'bogh, choH qun",
  "mu'tlhegh mIw lo'DI' nej tam je, De'wI' teywI'mey Daq nej tam je ('ang chel je)",
  "tut lo', ghItlhwI' law', ra'wI' tlheghmey, tlhegh janmey, qel, rIn'eghmoH",
  "Notepad++ pagh GNOME leQmey, ra' nav, HIDjolev ngo' (DaneHchugh)",
  "pol Hung: ngoq choHmey latlh ghun choHmey je nuD",
  "De'wI' boQ MCP HIDjolev (DaneHchugh; motlh Qapbe')"],
 cap=["ngoq: lup, Qap tetlh, choH qun, nej ghotvam je", "rap, Hurgh mIw"],
 kw=["ghItlh choHwI'", "ngoq choHwI'"],
 generic="ghItlh choHwI'", comment="ghItlh ngoq je choHwI': QIn mI'mey, mu'tlhegh wovmoH, De'wI' teywI'mey Daq nej",
 dkw="ghItlh;choHwI';ngoq;MCP;", new="ghItlh chu'",
 rel="wa'DIch lI'; 22 Holmey HIDjolev."),
}

# Issue #23: the notes of each release. The newest release's version and date come from
# Cargo.toml and CHANGELOG.md (release(), #17) – its notes must be here; older releases keep
# their version, date and notes fixed (never regenerated with a new date). Newest first.
NOTES_0_2_0 = {
"en": "Safe saving on a full disk (the file is never left empty or half written), MCP without any access to the clipboard, files deleted outside Kladde++ and write-protected files are handled safely, UTF-8 files with a few broken bytes keep them, $& in regex replacements, four new interface languages (Arabic, Chinese Traditional, Hungarian, Greek – 26 in total) and a comparison with Notepadqq and NotepadNext in the README.",
"de": "Sicheres Speichern bei voller Platte (die Datei bleibt nie leer oder halb geschrieben), MCP ohne jeden Zugriff auf die Zwischenablage, außen gelöschte und schreibgeschützte Dateien werden sicher behandelt, UTF-8-Dateien mit einzelnen kaputten Bytes behalten sie, $& in Regex-Ersetzungen, vier neue Oberflächensprachen (Arabisch, Chinesisch traditionell, Ungarisch, Griechisch – insgesamt 26) und ein Vergleich mit Notepadqq und NotepadNext in der README.",
"fr": "Enregistrement sûr sur un disque plein (le fichier n’est jamais laissé vide ou à moitié écrit), MCP sans aucun accès au presse-papiers, fichiers supprimés hors de Kladde++ et fichiers protégés en écriture traités sûrement, fichiers UTF-8 avec quelques octets invalides conservés tels quels, $& dans les remplacements regex, quatre nouvelles langues (arabe, chinois traditionnel, hongrois, grec – 26 au total) et une comparaison avec Notepadqq et NotepadNext dans le README.",
"es": "Guardado seguro con el disco lleno (el archivo nunca queda vacío ni a medio escribir), MCP sin acceso al portapapeles, archivos eliminados fuera de Kladde++ y archivos protegidos contra escritura tratados con seguridad, archivos UTF-8 con algunos bytes dañados que los conservan, $& en reemplazos con expresiones regulares, cuatro idiomas nuevos (árabe, chino tradicional, húngaro, griego – 26 en total) y una comparación con Notepadqq y NotepadNext en el README.",
"it": "Salvataggio sicuro con il disco pieno (il file non resta mai vuoto o scritto a metà), MCP senza accesso agli appunti, file eliminati fuori da Kladde++ e file protetti da scrittura gestiti in sicurezza, file UTF-8 con pochi byte danneggiati che li conservano, $& nelle sostituzioni regex, quattro nuove lingue (arabo, cinese tradizionale, ungherese, greco – 26 in tutto) e un confronto con Notepadqq e NotepadNext nel README.",
"nl": "Veilig opslaan bij een volle schijf (het bestand blijft nooit leeg of half geschreven), MCP zonder toegang tot het klembord, buiten Kladde++ verwijderde en schrijfbeveiligde bestanden veilig behandeld, UTF-8-bestanden met enkele kapotte bytes behouden ze, $& in regex-vervangingen, vier nieuwe talen (Arabisch, traditioneel Chinees, Hongaars, Grieks – 26 in totaal) en een vergelijking met Notepadqq en NotepadNext in de README.",
"pl": "Bezpieczny zapis przy pełnym dysku (plik nigdy nie zostaje pusty ani zapisany do połowy), MCP bez dostępu do schowka, bezpieczna obsługa plików usuniętych poza Kladde++ i plików chronionych przed zapisem, pliki UTF-8 z kilkoma uszkodzonymi bajtami je zachowują, $& w zamianach regex, cztery nowe języki (arabski, chiński tradycyjny, węgierski, grecki – razem 26) i porównanie z Notepadqq i NotepadNext w README.",
"pt": "Gravação segura com o disco cheio (o ficheiro nunca fica vazio nem meio escrito), MCP sem acesso à área de transferência, ficheiros eliminados fora do Kladde++ e ficheiros protegidos contra escrita tratados com segurança, ficheiros UTF-8 com alguns bytes danificados mantêm-nos, $& nas substituições regex, quatro novos idiomas (árabe, chinês tradicional, húngaro, grego – 26 no total) e uma comparação com o Notepadqq e o NotepadNext no README.",
"pt_BR": "Salvamento seguro com o disco cheio (o arquivo nunca fica vazio nem gravado pela metade), MCP sem acesso à área de transferência, arquivos excluídos fora do Kladde++ e arquivos protegidos contra gravação tratados com segurança, arquivos UTF-8 com alguns bytes corrompidos os mantêm, $& nas substituições regex, quatro novos idiomas (árabe, chinês tradicional, húngaro, grego – 26 no total) e uma comparação com Notepadqq e NotepadNext no README.",
"cs": "Bezpečné ukládání při plném disku (soubor nikdy nezůstane prázdný ani napůl zapsaný), MCP bez přístupu ke schránce, bezpečné zacházení se soubory smazanými mimo Kladde++ a se soubory chráněnými proti zápisu, soubory UTF-8 s několika poškozenými bajty si je ponechají, $& v regulárních náhradách, čtyři nové jazyky (arabština, tradiční čínština, maďarština, řečtina – celkem 26) a srovnání s Notepadqq a NotepadNext v README.",
"hu": "Biztonságos mentés teli lemeznél (a fájl soha nem marad üres vagy félig írt), MCP vágólap-hozzáférés nélkül, a Kladde++-on kívül törölt és az írásvédett fájlok biztonságos kezelése, a néhány hibás bájtot tartalmazó UTF-8 fájlok megtartják azokat, $& a reguláris cserékben, négy új nyelv (arab, hagyományos kínai, magyar, görög – összesen 26) és összehasonlítás a Notepadqq-val és a NotepadNexttel a README-ben.",
"sv": "Säker sparning på full disk (filen blir aldrig tom eller halvskriven), MCP utan åtkomst till urklipp, filer som tagits bort utanför Kladde++ och skrivskyddade filer hanteras säkert, UTF-8-filer med några trasiga byte behåller dem, $& i regex-ersättningar, fyra nya språk (arabiska, traditionell kinesiska, ungerska, grekiska – 26 totalt) och en jämförelse med Notepadqq och NotepadNext i README.",
"da": "Sikker gemning på en fuld disk (filen efterlades aldrig tom eller halvt skrevet), MCP uden adgang til udklipsholderen, filer slettet uden for Kladde++ og skrivebeskyttede filer håndteres sikkert, UTF-8-filer med enkelte ødelagte byte beholder dem, $& i regex-erstatninger, fire nye sprog (arabisk, traditionelt kinesisk, ungarsk, græsk – 26 i alt) og en sammenligning med Notepadqq og NotepadNext i README.",
"nb": "Sikker lagring på full disk (filen blir aldri tom eller halvveis skrevet), MCP uten tilgang til utklippstavlen, filer slettet utenfor Kladde++ og skrivebeskyttede filer håndteres sikkert, UTF-8-filer med noen ødelagte byte beholder dem, $& i regex-erstatninger, fire nye språk (arabisk, tradisjonell kinesisk, ungarsk, gresk – 26 totalt) og en sammenligning med Notepadqq og NotepadNext i README.",
"fi": "Turvallinen tallennus täydelle levylle (tiedosto ei koskaan jää tyhjäksi tai puoliksi kirjoitetuksi), MCP ilman pääsyä leikepöydälle, Kladde++:n ulkopuolella poistetut ja kirjoitussuojatut tiedostot käsitellään turvallisesti, UTF-8-tiedostot säilyttävät muutaman rikkinäisen tavunsa, $& säännöllisten lausekkeiden korvauksissa, neljä uutta kieltä (arabia, perinteinen kiina, unkari, kreikka – yhteensä 26) ja vertailu Notepadqq:hun ja NotepadNextiin README-tiedostossa.",
"tr": "Dolu diskte güvenli kaydetme (dosya asla boş ya da yarım yazılmış kalmaz), panoya erişimi olmayan MCP, Kladde++ dışında silinen ve yazmaya karşı korumalı dosyaların güvenli işlenmesi, birkaç bozuk baytı olan UTF-8 dosyaları bunları korur, regex değiştirmelerinde $&, dört yeni dil (Arapça, Geleneksel Çince, Macarca, Yunanca – toplam 26) ve README’de Notepadqq ve NotepadNext ile karşılaştırma.",
"el": "Ασφαλής αποθήκευση σε γεμάτο δίσκο (το αρχείο δεν μένει ποτέ κενό ή μισογραμμένο), MCP χωρίς πρόσβαση στο πρόχειρο, ασφαλής χειρισμός αρχείων που διαγράφηκαν εκτός Kladde++ και αρχείων με προστασία εγγραφής, τα αρχεία UTF-8 με λίγα κατεστραμμένα byte τα διατηρούν, $& στις αντικαταστάσεις regex, τέσσερις νέες γλώσσες (αραβικά, παραδοσιακά κινεζικά, ουγγρικά, ελληνικά – 26 συνολικά) και σύγκριση με το Notepadqq και το NotepadNext στο README.",
"ru": "Безопасное сохранение при заполненном диске (файл никогда не остаётся пустым или записанным наполовину), MCP без доступа к буферу обмена, безопасная работа с файлами, удалёнными вне Kladde++, и с файлами, защищёнными от записи, файлы UTF-8 с несколькими повреждёнными байтами сохраняют их, $& в заменах регулярных выражений, четыре новых языка (арабский, традиционный китайский, венгерский, греческий – всего 26) и сравнение с Notepadqq и NotepadNext в README.",
"uk": "Безпечне збереження на заповненому диску (файл ніколи не лишається порожнім чи записаним наполовину), MCP без доступу до буфера обміну, безпечна робота з файлами, видаленими поза Kladde++, і з файлами, захищеними від запису, файли UTF-8 з кількома пошкодженими байтами зберігають їх, $& у замінах регулярних виразів, чотири нові мови (арабська, традиційна китайська, угорська, грецька – усього 26) і порівняння з Notepadqq та NotepadNext у README.",
"ja": "ディスクが満杯でも安全に保存（ファイルが空や書きかけになることはありません）、クリップボードにアクセスしない MCP、Kladde++ の外で削除されたファイルと書き込み禁止ファイルの安全な扱い、壊れたバイトが少しある UTF-8 ファイルはそのバイトを保持、正規表現の置換で $&、4 つの新しい言語（アラビア語、繁体字中国語、ハンガリー語、ギリシャ語 – 合計 26）、README に Notepadqq と NotepadNext との比較。",
"zh_CN": "磁盘已满时安全保存（文件绝不会变为空或只写一半），MCP 不访问剪贴板，安全处理在 Kladde++ 之外删除的文件和写保护文件，含少量损坏字节的 UTF-8 文件保留这些字节，正则替换支持 $&，四种新界面语言（阿拉伯语、繁体中文、匈牙利语、希腊语——共 26 种），README 中增加与 Notepadqq 和 NotepadNext 的比较。",
"zh_TW": "磁碟已滿時安全儲存（檔案絕不會變成空白或只寫一半），MCP 不存取剪貼簿，安全處理在 Kladde++ 之外刪除的檔案與防寫檔案，含少量損壞位元組的 UTF-8 檔案保留這些位元組，正規表示式取代支援 $&，四種新介面語言（阿拉伯語、繁體中文、匈牙利語、希臘語 – 共 26 種），README 中新增與 Notepadqq 和 NotepadNext 的比較。",
"ko": "디스크가 가득 차도 안전하게 저장(파일이 비거나 반만 쓰인 채로 남지 않음), 클립보드에 접근하지 않는 MCP, Kladde++ 밖에서 삭제된 파일과 쓰기 금지 파일의 안전한 처리, 깨진 바이트가 몇 개 있는 UTF-8 파일은 그 바이트를 유지, 정규식 바꾸기에서 $&, 네 가지 새 언어(아랍어, 중국어 번체, 헝가리어, 그리스어 – 모두 26개), README에 Notepadqq 및 NotepadNext와의 비교.",
"hi": "भरी डिस्क पर सुरक्षित सहेजना (फ़ाइल कभी ख़ाली या आधी लिखी नहीं रहती), क्लिपबोर्ड तक पहुँच के बिना MCP, Kladde++ के बाहर हटाई गई और लिखने से सुरक्षित फ़ाइलों का सुरक्षित प्रबंधन, कुछ टूटे बाइट वाली UTF-8 फ़ाइलें उन्हें बनाए रखती हैं, regex बदलाव में $&, चार नई भाषाएँ (अरबी, पारंपरिक चीनी, हंगेरियन, यूनानी – कुल 26) और README में Notepadqq व NotepadNext से तुलना।",
"ar": "حفظ آمن عند امتلاء القرص (لا يبقى الملف فارغًا أو مكتوبًا جزئيًا أبدًا)، وMCP دون أي وصول إلى الحافظة، ومعالجة آمنة للملفات المحذوفة خارج Kladde++ والملفات المحمية من الكتابة، وملفات UTF-8 التي فيها بايتات تالفة قليلة تحتفظ بها، و$& في الاستبدال بالتعابير النمطية، وأربع لغات واجهة جديدة (العربية والصينية التقليدية والمجرية واليونانية – 26 إجمالًا)، ومقارنة مع Notepadqq وNotepadNext في ملف README.",
"tlh": "ghItlh pollu'DI' De'wI' teywI' naQ Qan (De'wI' QIn chIm pagh bID ghItlhlu'pu'bogh not), MCP lo'DI' poQ Hoch tevbe'lu', Kladde++ Hurgh Qaw'lu'pu'bogh De'wI' QInmey ghItlh Qanlu'bogh QInmey je Qan, UTF-8 QInmey ghajbogh 'ay'mey ghorlu'pu'bogh polmoH, regex tamDI' $&, loS Holmey chu' (Arabic, Chinese Hant, Hungarian, Greek – 26 Hoch) README Daq Notepadqq NotepadNext je ngevmeH qel.",
}
NOTES_0_3_0 = {
"en": "Packages for Fedora (COPR and RPM), Arch Linux (AUR) and as an AppImage; a signed Flatpak repository with updates inside the app; safer saving of files that other programs or users share; fast „Replace All“ in big files, also in a selection, with progress and cancel; many fixes.",
"de": "Pakete für Fedora (COPR und RPM), Arch Linux (AUR) und als AppImage; ein signiertes Flatpak-Repository mit Updates in der App; sichereres Speichern von Dateien, die andere Programme oder Benutzer teilen; schnelles „Alle ersetzen“ in großen Dateien, auch in einer Auswahl, mit Fortschritt und Abbrechen; viele Fehlerbehebungen.",
"fr": "Paquets pour Fedora (COPR et RPM), Arch Linux (AUR) et en AppImage ; un dépôt Flatpak signé avec mises à jour dans l’application ; enregistrement plus sûr des fichiers partagés avec d’autres programmes ou utilisateurs ; « Tout remplacer » rapide dans les gros fichiers, aussi dans une sélection, avec progression et annulation ; de nombreuses corrections.",
"es": "Paquetes para Fedora (COPR y RPM), Arch Linux (AUR) y como AppImage; un repositorio Flatpak firmado con actualizaciones dentro de la aplicación; guardado más seguro de archivos que comparten otros programas o usuarios; «Reemplazar todo» rápido en archivos grandes, también en una selección, con progreso y cancelación; muchas correcciones.",
"it": "Pacchetti per Fedora (COPR e RPM), Arch Linux (AUR) e come AppImage; un repository Flatpak firmato con aggiornamenti dentro l’app; salvataggio più sicuro dei file condivisi con altri programmi o utenti; «Sostituisci tutto» veloce nei file grandi, anche in una selezione, con avanzamento e annullamento; molte correzioni.",
"nl": "Pakketten voor Fedora (COPR en RPM), Arch Linux (AUR) en als AppImage; een ondertekende Flatpak-repository met updates in de app; veiliger opslaan van bestanden die andere programma’s of gebruikers delen; snel „Alles vervangen” in grote bestanden, ook in een selectie, met voortgang en annuleren; veel reparaties.",
"pl": "Pakiety dla Fedory (COPR i RPM), Arch Linux (AUR) i jako AppImage; podpisane repozytorium Flatpak z aktualizacjami w aplikacji; bezpieczniejszy zapis plików współdzielonych z innymi programami lub użytkownikami; szybkie „Zamień wszystko” w dużych plikach, także w zaznaczeniu, z postępem i anulowaniem; wiele poprawek.",
"pt": "Pacotes para Fedora (COPR e RPM), Arch Linux (AUR) e como AppImage; um repositório Flatpak assinado com atualizações dentro da aplicação; gravação mais segura de ficheiros partilhados com outros programas ou utilizadores; «Substituir tudo» rápido em ficheiros grandes, também numa seleção, com progresso e cancelamento; muitas correções.",
"pt_BR": "Pacotes para Fedora (COPR e RPM), Arch Linux (AUR) e como AppImage; um repositório Flatpak assinado com atualizações dentro do aplicativo; salvamento mais seguro de arquivos compartilhados com outros programas ou usuários; „Substituir tudo“ rápido em arquivos grandes, também em uma seleção, com progresso e cancelamento; muitas correções.",
"cs": "Balíčky pro Fedoru (COPR a RPM), Arch Linux (AUR) a jako AppImage; podepsaný repozitář Flatpak s aktualizacemi přímo v aplikaci; bezpečnější ukládání souborů sdílených s jinými programy nebo uživateli; rychlé „Nahradit vše“ ve velkých souborech, i ve výběru, s průběhem a zrušením; mnoho oprav.",
"hu": "Csomagok Fedorához (COPR és RPM), Arch Linuxhoz (AUR) és AppImage-ként; aláírt Flatpak-tároló alkalmazáson belüli frissítésekkel; más programokkal vagy felhasználókkal megosztott fájlok biztonságosabb mentése; gyors „Összes cseréje” nagy fájlokban, kijelölésben is, folyamatjelzéssel és megszakítással; számos javítás.",
"sv": "Paket för Fedora (COPR och RPM), Arch Linux (AUR) och som AppImage; ett signerat Flatpak-förråd med uppdateringar i appen; säkrare sparning av filer som delas med andra program eller användare; snabbt ”Ersätt alla” i stora filer, även i en markering, med förlopp och avbryt; många rättningar.",
"da": "Pakker til Fedora (COPR og RPM), Arch Linux (AUR) og som AppImage; et signeret Flatpak-arkiv med opdateringer i appen; sikrere gemning af filer, som andre programmer eller brugere deler; hurtig „Erstat alle“ i store filer, også i en markering, med fremskridt og annullering; mange rettelser.",
"nb": "Pakker for Fedora (COPR og RPM), Arch Linux (AUR) og som AppImage; et signert Flatpak-lager med oppdateringer i appen; sikrere lagring av filer som andre programmer eller brukere deler; rask «Erstatt alle» i store filer, også i et utvalg, med fremdrift og avbryt; mange rettelser.",
"fi": "Paketit Fedoralle (COPR ja RPM), Arch Linuxille (AUR) ja AppImagena; allekirjoitettu Flatpak-varasto ja päivitykset sovelluksen sisällä; turvallisempi tallennus tiedostoille, joita muut ohjelmat tai käyttäjät jakavat; nopea ”Korvaa kaikki” suurissa tiedostoissa, myös valinnassa, edistymisellä ja peruutuksella; paljon korjauksia.",
"tr": "Fedora (COPR ve RPM), Arch Linux (AUR) için ve AppImage olarak paketler; uygulama içinde güncellemeli imzalı bir Flatpak deposu; başka programların veya kullanıcıların paylaştığı dosyaların daha güvenli kaydedilmesi; büyük dosyalarda, seçimde de, ilerleme ve iptal ile hızlı „Tümünü değiştir”; birçok düzeltme.",
"el": "Πακέτα για Fedora (COPR και RPM), Arch Linux (AUR) και ως AppImage· υπογεγραμμένο αποθετήριο Flatpak με ενημερώσεις μέσα στην εφαρμογή· ασφαλέστερη αποθήκευση αρχείων που μοιράζονται άλλα προγράμματα ή χρήστες· γρήγορη «Αντικατάσταση όλων» σε μεγάλα αρχεία, και σε επιλογή, με πρόοδο και ακύρωση· πολλές διορθώσεις.",
"ru": "Пакеты для Fedora (COPR и RPM), Arch Linux (AUR) и в виде AppImage; подписанный репозиторий Flatpak с обновлениями прямо в приложении; более безопасное сохранение файлов, которые используют другие программы или пользователи; быстрая «Заменить все» в больших файлах, в том числе в выделении, с ходом выполнения и отменой; множество исправлений.",
"uk": "Пакунки для Fedora (COPR і RPM), Arch Linux (AUR) і у вигляді AppImage; підписаний репозиторій Flatpak з оновленнями просто в застосунку; безпечніше збереження файлів, якими користуються інші програми чи користувачі; швидке «Замінити все» у великих файлах, також у виділенні, з поступом і скасуванням; багато виправлень.",
"ja": "Fedora（COPR と RPM）、Arch Linux（AUR）向けのパッケージと AppImage、アプリ内で更新できる署名付き Flatpak リポジトリ、他のプログラムやユーザーと共有するファイルのより安全な保存、大きなファイルでの高速な「すべて置換」（選択範囲内でも、進行状況とキャンセル付き）、多数の修正。",
"zh_CN": "适用于 Fedora（COPR 和 RPM）、Arch Linux（AUR）的软件包以及 AppImage；带应用内更新的签名 Flatpak 仓库；更安全地保存与其他程序或用户共享的文件；大文件中快速“全部替换”（也可在选区内，带进度和取消）；大量修复。",
"zh_TW": "適用於 Fedora（COPR 與 RPM）、Arch Linux（AUR）的套件以及 AppImage；附應用程式內更新的簽署 Flatpak 軟體庫；更安全地儲存與其他程式或使用者共用的檔案；大型檔案中快速「全部取代」（也可在選取範圍內，附進度與取消）；大量修正。",
"ko": "Fedora(COPR 및 RPM), Arch Linux(AUR)용 패키지와 AppImage, 앱 안에서 업데이트되는 서명된 Flatpak 저장소, 다른 프로그램이나 사용자와 공유하는 파일의 더 안전한 저장, 큰 파일에서 빠른 „모두 바꾸기“(선택 영역에서도, 진행 표시와 취소 포함), 많은 수정.",
"hi": "Fedora (COPR और RPM), Arch Linux (AUR) के लिए पैकेज और AppImage; ऐप के भीतर अपडेट वाला हस्ताक्षरित Flatpak रिपॉज़िटरी; दूसरे प्रोग्रामों या उपयोगकर्ताओं के साथ साझा फ़ाइलों का अधिक सुरक्षित सहेजना; बड़ी फ़ाइलों में तेज़ „सब बदलें“, चयन में भी, प्रगति और रद्द करने के साथ; कई सुधार।",
"ar": "حزم لـ Fedora ‏(COPR وRPM) وArch Linux ‏(AUR) وبصيغة AppImage، ومستودع Flatpak موقّع مع تحديثات داخل التطبيق، وحفظ أكثر أمانًا للملفات التي تشاركها برامج أو مستخدمون آخرون، و«استبدال الكل» سريع في الملفات الكبيرة، وفي التحديد أيضًا، مع عرض التقدم والإلغاء، وإصلاحات كثيرة.",
"tlh": "Fedora (COPR, RPM), Arch Linux (AUR) je ngaSwI'mey, AppImage je; Flatpak De' polmeH Daq Qan, ghItlh chu' ghunmeH QIn lo'lu'; latlh ghunmey lo'wI'pu' je QIn wavlu'bogh pol Qan law'; QIn tInDaq „Hoch tam“ nom, wIvlu'bogh Daq je, ghoS 'ej mevmoH; Qagh law' tI'lu'.",
}
NOTES_0_3_1 = {
"en": "Fixes from two audits: „Replace All“ and „Convert line endings“ keep the window responsive in big files, also when cancelled or undone; the search in big files runs in the background; „modified“ follows undo and redo exactly, also for encoding and line ending changes; no reload into a running replacement; a narrower left margin with one column for bookmarks; the AppImage is built on Debian 13.",
"de": "Korrekturen aus zwei Prüfungen: „Alle ersetzen“ und „Zeilenende umwandeln“ halten das Fenster in großen Dateien bedienbar, auch beim Abbrechen und Rückgängigmachen; die Suche in großen Dateien läuft im Hintergrund; „geändert“ folgt Rückgängig und Wiederholen genau, auch bei Kodierung und Zeilenende; kein Neuladen in eine laufende Ersetzung; ein schmalerer linker Rand mit einer Spalte für Lesezeichen; das AppImage wird auf Debian 13 gebaut.",
"fr": "Corrections issues de deux audits : « Tout remplacer » et « Convertir les fins de ligne » gardent la fenêtre réactive dans les gros fichiers, aussi lors d’une annulation ou d’un retour arrière ; la recherche dans les gros fichiers s’exécute en arrière-plan ; « modifié » suit exactement annuler et rétablir, aussi pour l’encodage et la fin de ligne ; pas de rechargement pendant un remplacement en cours ; une marge gauche plus étroite avec une colonne pour les signets ; l’AppImage est construite sur Debian 13.",
"es": "Correcciones de dos auditorías: «Reemplazar todo» y «Convertir finales de línea» mantienen la ventana receptiva en archivos grandes, también al cancelar o deshacer; la búsqueda en archivos grandes se ejecuta en segundo plano; «modificado» sigue exactamente a deshacer y rehacer, también con la codificación y el final de línea; no se recarga durante un reemplazo en curso; un margen izquierdo más estrecho con una columna para los marcadores; la AppImage se construye en Debian 13.",
"it": "Correzioni da due verifiche: «Sostituisci tutto» e «Converti fine riga» mantengono la finestra reattiva nei file grandi, anche annullando o tornando indietro; la ricerca nei file grandi avviene in background; «modificato» segue esattamente annulla e ripeti, anche per codifica e fine riga; nessun ricaricamento durante una sostituzione in corso; un margine sinistro più stretto con una colonna per i segnalibri; l’AppImage è costruita su Debian 13.",
"nl": "Reparaties uit twee audits: „Alles vervangen” en „Regeleinden omzetten” houden het venster bruikbaar in grote bestanden, ook bij annuleren of ongedaan maken; zoeken in grote bestanden gebeurt op de achtergrond; „gewijzigd” volgt ongedaan maken en opnieuw precies, ook bij codering en regeleinde; geen herladen tijdens een lopende vervanging; een smallere linkermarge met één kolom voor bladwijzers; de AppImage wordt gebouwd op Debian 13.",
"pl": "Poprawki z dwóch audytów: „Zamień wszystko” i „Konwertuj końce wierszy” utrzymują okno responsywne w dużych plikach, także przy anulowaniu i cofaniu; wyszukiwanie w dużych plikach działa w tle; „zmieniony” dokładnie podąża za cofnij i ponów, także przy kodowaniu i końcach wierszy; brak ponownego wczytania w trakcie zamiany; węższy lewy margines z jedną kolumną na zakładki; AppImage budowany jest na Debianie 13.",
"pt": "Correções de duas auditorias: «Substituir tudo» e «Converter fins de linha» mantêm a janela responsiva em ficheiros grandes, também ao cancelar ou anular; a pesquisa em ficheiros grandes corre em segundo plano; «modificado» segue exatamente anular e refazer, também na codificação e no fim de linha; sem recarregar durante uma substituição em curso; uma margem esquerda mais estreita com uma coluna para marcadores; a AppImage é construída em Debian 13.",
"pt_BR": "Correções de duas auditorias: „Substituir tudo“ e „Converter finais de linha“ mantêm a janela responsiva em arquivos grandes, também ao cancelar ou desfazer; a pesquisa em arquivos grandes roda em segundo plano; „modificado“ acompanha desfazer e refazer exatamente, também na codificação e no final de linha; sem recarregar durante uma substituição em andamento; uma margem esquerda mais estreita com uma coluna para favoritos; o AppImage é construído no Debian 13.",
"cs": "Opravy ze dvou auditů: „Nahradit vše“ a „Převést konce řádků“ udrží okno ve velkých souborech ovladatelné, i při zrušení a vracení zpět; hledání ve velkých souborech běží na pozadí; „změněno“ přesně sleduje zpět a znovu, i u kódování a konců řádků; žádné znovunačtení během běžícího nahrazování; užší levý okraj s jedním sloupcem pro záložky; AppImage se sestavuje na Debianu 13.",
"hu": "Javítások két auditból: az „Összes cseréje” és a „Sorvégek átalakítása” nagy fájlokban is kezelhetőn tartja az ablakot, megszakításkor és visszavonáskor is; a keresés nagy fájlokban a háttérben fut; a „módosítva” pontosan követi a visszavonást és az újra végrehajtást, kódolásnál és sorvégnél is; nincs újratöltés futó csere közben; keskenyebb bal margó egy oszloppal a könyvjelzőknek; az AppImage Debian 13-on készül.",
"sv": "Rättningar från två granskningar: ”Ersätt alla” och ”Konvertera radslut” håller fönstret följsamt i stora filer, även vid avbryt och ångra; sökningen i stora filer körs i bakgrunden; ”ändrad” följer ångra och gör om exakt, även för kodning och radslut; ingen omläsning under en pågående ersättning; en smalare vänstermarginal med en kolumn för bokmärken; AppImage byggs på Debian 13.",
"da": "Rettelser fra to gennemgange: „Erstat alle“ og „Konvertér linjeskift“ holder vinduet responsivt i store filer, også ved annullering og fortryd; søgningen i store filer kører i baggrunden; „ændret“ følger fortryd og gentag præcist, også for kodning og linjeskift; ingen genindlæsning under en igangværende erstatning; en smallere venstre margen med én kolonne til bogmærker; AppImage bygges på Debian 13.",
"nb": "Rettelser fra to gjennomganger: «Erstatt alle» og «Konverter linjeskift» holder vinduet responsivt i store filer, også ved avbryt og angre; søket i store filer kjører i bakgrunnen; «endret» følger angre og gjør om nøyaktig, også for koding og linjeskift; ingen ny innlasting under en pågående erstatning; en smalere venstremarg med én kolonne for bokmerker; AppImage bygges på Debian 13.",
"fi": "Korjauksia kahdesta auditoinnista: ”Korvaa kaikki” ja ”Muunna rivinvaihdot” pitävät ikkunan käytettävänä suurissa tiedostoissa, myös peruutettaessa ja kumottaessa; haku suurissa tiedostoissa toimii taustalla; ”muokattu” seuraa kumoamista ja uudelleen tekemistä tarkasti, myös merkistön ja rivinvaihdon osalta; ei uudelleenlatausta käynnissä olevan korvauksen aikana; kapeampi vasen marginaali yhdellä sarakkeella kirjanmerkeille; AppImage rakennetaan Debian 13:lla.",
"tr": "İki denetimden düzeltmeler: „Tümünü değiştir” ve „Satır sonlarını dönüştür” büyük dosyalarda, iptal ve geri almada da pencereyi yanıt verir halde tutar; büyük dosyalarda arama arka planda çalışır; „değiştirildi” geri al ve yinele işlemlerini, kodlama ve satır sonu için de tam olarak izler; süren bir değiştirme sırasında yeniden yükleme yok; yer imleri için tek sütunlu daha dar bir sol kenar boşluğu; AppImage Debian 13 üzerinde derlenir.",
"el": "Διορθώσεις από δύο ελέγχους: η «Αντικατάσταση όλων» και η «Μετατροπή τέλους γραμμής» κρατούν το παράθυρο αποκριτικό σε μεγάλα αρχεία, και κατά την ακύρωση ή την αναίρεση· η αναζήτηση σε μεγάλα αρχεία τρέχει στο παρασκήνιο· το «τροποποιημένο» ακολουθεί ακριβώς την αναίρεση και την επανάληψη, και για την κωδικοποίηση και το τέλος γραμμής· καμία επαναφόρτωση κατά τη διάρκεια αντικατάστασης· στενότερο αριστερό περιθώριο με μία στήλη για σελιδοδείκτες· το AppImage δημιουργείται σε Debian 13.",
"ru": "Исправления по итогам двух аудитов: «Заменить все» и «Преобразовать концы строк» не блокируют окно в больших файлах, в том числе при отмене и откате; поиск в больших файлах идёт в фоне; «изменён» точно следует отмене и повтору, в том числе для кодировки и концов строк; нет перезагрузки во время идущей замены; более узкое левое поле с одной колонкой для закладок; AppImage собирается на Debian 13.",
"uk": "Виправлення за підсумками двох аудитів: «Замінити все» і «Перетворити кінці рядків» не блокують вікно у великих файлах, також під час скасування й відкату; пошук у великих файлах іде у фоні; «змінено» точно слідує за скасуванням і повтором, також для кодування й кінців рядків; немає перезавантаження під час заміни; вужче ліве поле з однією колонкою для закладок; AppImage збирається на Debian 13.",
"ja": "2 回の監査による修正：大きなファイルでも「すべて置換」と「改行コードの変換」の間（キャンセルや元に戻す時も）ウィンドウが応答し続けます。大きなファイルの検索はバックグラウンドで実行されます。「変更あり」は元に戻す・やり直しに正確に従います（エンコーディングと改行コードも）。置換の実行中は再読み込みしません。ブックマーク用の 1 列だけの狭い左余白。AppImage は Debian 13 でビルドされます。",
"zh_CN": "来自两次审查的修复：在大文件中“全部替换”和“转换行尾”时窗口保持响应，取消或撤销时也是如此；大文件中的搜索在后台运行；“已修改”准确跟随撤销和重做，编码和行尾也一样；替换进行中不会重新载入；更窄的左边距，只有一列用于书签；AppImage 在 Debian 13 上构建。",
"zh_TW": "來自兩次稽核的修正：在大型檔案中「全部取代」與「轉換行尾」時視窗保持回應，取消或復原時也是如此；大型檔案中的搜尋在背景執行；「已修改」準確跟隨復原與重做，編碼與行尾也一樣；取代進行中不會重新載入；更窄的左邊界，只有一欄用於書籤；AppImage 在 Debian 13 上建置。",
"ko": "두 번의 감사에서 나온 수정: 큰 파일에서 „모두 바꾸기“와 „줄 끝 변환“ 중에도(취소하거나 실행 취소할 때도) 창이 계속 응답합니다; 큰 파일 검색은 백그라운드에서 실행됩니다; „수정됨“이 실행 취소와 다시 실행을 정확히 따릅니다(인코딩과 줄 끝도); 바꾸기 진행 중에는 다시 불러오지 않습니다; 책갈피용 한 열만 있는 더 좁은 왼쪽 여백; AppImage는 Debian 13에서 빌드됩니다.",
"hi": "दो ऑडिट से सुधार: बड़ी फ़ाइलों में „सब बदलें“ और „पंक्ति-अंत बदलें“ के दौरान, रद्द करने और पूर्ववत करने पर भी, विंडो प्रतिक्रियाशील रहती है; बड़ी फ़ाइलों में खोज पृष्ठभूमि में चलती है; „परिवर्तित“ पूर्ववत और फिर से करें का ठीक-ठीक पालन करता है, एन्कोडिंग और पंक्ति-अंत के लिए भी; चल रहे प्रतिस्थापन के दौरान फिर से लोड नहीं; बुकमार्क के लिए एक कॉलम वाला संकरा बायाँ हाशिया; AppImage Debian 13 पर बनाया जाता है।",
"ar": "إصلاحات من مراجعتين: تبقى النافذة مستجيبة في الملفات الكبيرة أثناء «استبدال الكل» و«تحويل نهايات الأسطر»، وكذلك عند الإلغاء أو التراجع؛ ويعمل البحث في الملفات الكبيرة في الخلفية؛ وتتبع علامة «معدَّل» التراجع والإعادة بدقة، وكذلك للترميز ونهاية السطر؛ ولا إعادة تحميل أثناء استبدال جارٍ؛ وهامش أيسر أضيق بعمود واحد للعلامات المرجعية؛ وتُبنى AppImage على Debian 13.",
"tlh": "cha' nuDmeH Qagh tI'lu': QIn tInDaq „Hoch tam“ „tlhegh van tam“ je lo'DI' Qorwagh jangtaH, mevmoHDI' DoHDI' je; QIn tInDaq nejmeH ghunmey Hutlh pa' qet; „choHlu'pu'“ DoH 'ej nIDqa' ghap tlha' pup, ngutlh mIw tlhegh van je; tam qetDI' QIn laDqa'be'lu'; poS HeH Qatlh law'be', 'ay' wa' ghajbogh ghItlh ngu'meH; Debian 13 Daq AppImage chenmoHlu'.",
}
NOTES_0_3_2 = {
"en": "Small fixes: actions are greyed while a replacement or a big undo runs; an encoding or line ending changed and changed back counts as unchanged again; „Select all occurrences“ finds the same places in big files as in small ones.",
"de": "Kleine Korrekturen: Aktionen sind ausgegraut, solange eine Ersetzung oder ein großes Rückgängig läuft; eine hin und zurück geänderte Kodierung oder ein Zeilenende gilt wieder als ungeändert; „Alle Vorkommen auswählen“ findet in großen Dateien dieselben Stellen wie in kleinen.",
"fr": "Petites corrections : les actions sont grisées pendant un remplacement ou une grande annulation ; un encodage ou une fin de ligne modifiés puis rétablis comptent de nouveau comme inchangés ; « Sélectionner toutes les occurrences » trouve les mêmes endroits dans les gros fichiers que dans les petits.",
"es": "Pequeñas correcciones: las acciones se atenúan mientras se ejecuta un reemplazo o un deshacer grande; una codificación o un final de línea cambiados y restaurados vuelven a contar como sin cambios; «Seleccionar todas las apariciones» encuentra los mismos lugares en archivos grandes que en pequeños.",
"it": "Piccole correzioni: le azioni sono disattivate durante una sostituzione o un annullamento grande; una codifica o un fine riga cambiati e ripristinati contano di nuovo come non modificati; «Seleziona tutte le occorrenze» trova gli stessi punti nei file grandi e in quelli piccoli.",
"nl": "Kleine reparaties: acties zijn uitgegrijsd zolang een vervanging of een grote ongedaanmaking loopt; een codering of regeleinde dat heen en terug is gewijzigd telt weer als ongewijzigd; „Alle voorkomens selecteren” vindt in grote bestanden dezelfde plaatsen als in kleine.",
"pl": "Drobne poprawki: akcje są wyszarzone podczas zamiany lub dużego cofania; kodowanie lub koniec wiersza zmienione i przywrócone znów liczą się jako niezmienione; „Zaznacz wszystkie wystąpienia” znajduje w dużych plikach te same miejsca co w małych.",
"pt": "Pequenas correções: as ações ficam desativadas enquanto decorre uma substituição ou uma anulação grande; uma codificação ou um fim de linha alterados e repostos voltam a contar como inalterados; «Selecionar todas as ocorrências» encontra os mesmos sítios em ficheiros grandes e pequenos.",
"pt_BR": "Pequenas correções: as ações ficam desativadas enquanto roda uma substituição ou um desfazer grande; uma codificação ou um final de linha alterados e restaurados voltam a contar como não modificados; „Selecionar todas as ocorrências“ encontra os mesmos lugares em arquivos grandes e pequenos.",
"cs": "Drobné opravy: akce jsou zašedlé, dokud běží nahrazování nebo velké vracení zpět; kódování nebo konec řádku změněné a vrácené se opět počítá jako nezměněné; „Vybrat všechny výskyty“ najde ve velkých souborech stejná místa jako v malých.",
"hu": "Kisebb javítások: a műveletek szürkék, amíg csere vagy nagy visszavonás fut; az oda-vissza módosított kódolás vagy sorvég ismét módosítatlannak számít; az „Összes előfordulás kijelölése” nagy fájlokban ugyanazokat a helyeket találja, mint kicsikben.",
"sv": "Små rättningar: åtgärder är gråade medan en ersättning eller en stor ångring pågår; en kodning eller ett radslut som ändrats fram och tillbaka räknas åter som oförändrad; ”Markera alla förekomster” hittar samma ställen i stora filer som i små.",
"da": "Små rettelser: handlinger er gråtonede, mens en erstatning eller en stor fortrydelse kører; en kodning eller et linjeskift ændret frem og tilbage tæller igen som uændret; „Markér alle forekomster“ finder de samme steder i store filer som i små.",
"nb": "Små rettelser: handlinger er grået ut mens en erstatning eller en stor angring pågår; en koding eller et linjeskift endret fram og tilbake teller igjen som uendret; «Merk alle forekomster» finner de samme stedene i store filer som i små.",
"fi": "Pieniä korjauksia: toiminnot ovat harmaina korvauksen tai suuren kumoamisen aikana; edestakaisin muutettu merkistö tai rivinvaihto lasketaan taas muuttamattomaksi; ”Valitse kaikki esiintymät” löytää suurista tiedostoista samat kohdat kuin pienistä.",
"tr": "Küçük düzeltmeler: bir değiştirme veya büyük bir geri alma sürerken eylemler soluk gösterilir; ileri geri değiştirilen kodlama veya satır sonu yeniden değiştirilmemiş sayılır; „Tüm geçişleri seç” büyük dosyalarda küçüklerdekiyle aynı yerleri bulur.",
"el": "Μικρές διορθώσεις: οι ενέργειες είναι απενεργοποιημένες όσο εκτελείται αντικατάσταση ή μεγάλη αναίρεση· μια κωδικοποίηση ή ένα τέλος γραμμής που άλλαξε και επανήλθε μετράει ξανά ως αμετάβλητο· η «Επιλογή όλων των εμφανίσεων» βρίσκει στα μεγάλα αρχεία τα ίδια σημεία με τα μικρά.",
"ru": "Небольшие исправления: действия неактивны, пока идёт замена или большой откат; кодировка или конец строки, изменённые туда и обратно, снова считаются неизменёнными; «Выделить все вхождения» находит в больших файлах те же места, что и в маленьких.",
"uk": "Невеликі виправлення: дії неактивні, поки триває заміна або великий відкат; кодування чи кінець рядка, змінені туди й назад, знову вважаються незміненими; «Виділити всі входження» знаходить у великих файлах ті самі місця, що й у малих.",
"ja": "小さな修正：置換や大きな元に戻す操作の実行中は操作が無効表示になります。エンコーディングや改行コードを変更して元に戻すと、再び未変更として扱われます。「すべての出現箇所を選択」は大きなファイルでも小さなファイルと同じ箇所を見つけます。",
"zh_CN": "小修复：替换或大型撤销进行时相关操作变为灰色；编码或行尾改动后又改回，会重新视为未修改；“选择所有匹配项”在大文件中与小文件找到相同的位置。",
"zh_TW": "小修正：取代或大型復原進行時相關動作變為灰色；編碼或行尾改動後又改回，會重新視為未修改；「選取所有相符項目」在大型檔案中與小型檔案找到相同的位置。",
"ko": "작은 수정: 바꾸기나 큰 실행 취소가 진행되는 동안 동작이 회색으로 표시됩니다; 인코딩이나 줄 끝을 바꿨다가 되돌리면 다시 수정되지 않은 것으로 봅니다; „모든 항목 선택“이 큰 파일에서도 작은 파일과 같은 위치를 찾습니다.",
"hi": "छोटे सुधार: प्रतिस्थापन या बड़ा पूर्ववत चलने के दौरान क्रियाएँ धूसर रहती हैं; बदलकर वापस किया गया एन्कोडिंग या पंक्ति-अंत फिर से अपरिवर्तित गिना जाता है; „सभी घटनाएँ चुनें“ बड़ी फ़ाइलों में भी छोटी फ़ाइलों जैसे ही स्थान ढूँढता है।",
"ar": "إصلاحات صغيرة: تُعطَّل الإجراءات أثناء استبدال أو تراجع كبير؛ ويُعدّ الترميز أو نهاية السطر الذي غُيّر ثم أُعيد غير معدَّل من جديد؛ ويجد «تحديد كل التكرارات» في الملفات الكبيرة المواضع نفسها كما في الصغيرة.",
"tlh": "Qagh mach tI'lu': tam qetDI' DoH tIn qetDI' je ta'mey lo'laHbe'lu'; ngutlh mIw tlhegh van ghap choHlu'DI' chegh je choHlu'pu'be' 'e' qellu'qa'; „Hoch Daq wIv“ QIn tInDaq QIn machDaq rur Daqmey tu'.",
}
NOTES_0_4_0 = {
"en": "New: the button next to the search hands the current file to a local coding agent – Claude Code, Codex, OpenCode, Qwen Code, Codewhale and others found on the system, or a command of your own. It opens in a terminal in the file's project folder and can work with Kladde++ over MCP. In the Flatpak the command line is copied instead.",
"de": "Neu: Die Schaltfläche neben der Suche übergibt die aktuelle Datei an einen lokalen Coding-Agenten – Claude Code, Codex, OpenCode, Qwen Code, Codewhale und weitere, die auf dem System gefunden werden, oder einen eigenen Befehl. Er startet in einem Terminal im Projektordner der Datei und kann über MCP mit Kladde++ arbeiten. Im Flatpak wird stattdessen die Befehlszeile kopiert.",
"fr": "Nouveau : le bouton à côté de la recherche confie le fichier courant à un agent de programmation local – Claude Code, Codex, OpenCode, Qwen Code, Codewhale et d'autres trouvés sur le système, ou une commande personnelle. Il s'ouvre dans un terminal dans le dossier du projet du fichier et peut travailler avec Kladde++ via MCP. Dans le Flatpak, la ligne de commande est copiée à la place.",
"es": "Nuevo: el botón junto a la búsqueda entrega el archivo actual a un agente de programación local – Claude Code, Codex, OpenCode, Qwen Code, Codewhale y otros encontrados en el sistema, o un comando propio. Se abre en una terminal en la carpeta del proyecto del archivo y puede trabajar con Kladde++ mediante MCP. En el Flatpak se copia la línea de órdenes en su lugar.",
"it": "Novità: il pulsante accanto alla ricerca passa il file corrente a un agente di programmazione locale – Claude Code, Codex, OpenCode, Qwen Code, Codewhale e altri trovati nel sistema, oppure un comando personale. Si apre in un terminale nella cartella del progetto del file e può lavorare con Kladde++ tramite MCP. Nel Flatpak viene invece copiata la riga di comando.",
"nl": "Nieuw: de knop naast het zoeken geeft het huidige bestand door aan een lokale programmeeragent – Claude Code, Codex, OpenCode, Qwen Code, Codewhale en andere die op het systeem gevonden worden, of een eigen opdracht. Hij opent in een terminal in de projectmap van het bestand en kan via MCP met Kladde++ werken. In de Flatpak wordt in plaats daarvan de opdrachtregel gekopieerd.",
"pl": "Nowość: przycisk obok wyszukiwania przekazuje bieżący plik lokalnemu agentowi programistycznemu – Claude Code, Codex, OpenCode, Qwen Code, Codewhale i innym znalezionym w systemie albo własnemu poleceniu. Uruchamia się w terminalu w folderze projektu pliku i może pracować z Kladde++ przez MCP. We Flatpaku zamiast tego kopiowany jest wiersz polecenia.",
"pt": "Novo: o botão junto à pesquisa entrega o ficheiro atual a um agente de programação local – Claude Code, Codex, OpenCode, Qwen Code, Codewhale e outros encontrados no sistema, ou um comando próprio. Abre num terminal na pasta do projeto do ficheiro e pode trabalhar com o Kladde++ através de MCP. No Flatpak é copiada a linha de comandos em vez disso.",
"pt_BR": "Novo: o botão ao lado da pesquisa entrega o arquivo atual a um agente de programação local – Claude Code, Codex, OpenCode, Qwen Code, Codewhale e outros encontrados no sistema, ou um comando próprio. Ele abre em um terminal na pasta do projeto do arquivo e pode trabalhar com o Kladde++ via MCP. No Flatpak, a linha de comando é copiada em vez disso.",
"cs": "Nové: tlačítko vedle hledání předá aktuální soubor místnímu programovacímu agentovi – Claude Code, Codex, OpenCode, Qwen Code, Codewhale a dalším nalezeným v systému, nebo vlastnímu příkazu. Spustí se v terminálu ve složce projektu souboru a může s Kladde++ pracovat přes MCP. Ve Flatpaku se místo toho zkopíruje příkazový řádek.",
"hu": "Új: a keresés melletti gomb átadja az aktuális fájlt egy helyi programozó ügynöknek – Claude Code, Codex, OpenCode, Qwen Code, Codewhale és más, a rendszeren talált ügynököknek, vagy egy saját parancsnak. Terminálban indul a fájl projektmappájában, és MCP-n keresztül dolgozhat a Kladde++-szal. A Flatpakban ehelyett a parancssor kerül a vágólapra.",
"sv": "Nytt: knappen bredvid sökningen lämnar över den aktuella filen till en lokal kodagent – Claude Code, Codex, OpenCode, Qwen Code, Codewhale och andra som hittas på systemet, eller ett eget kommando. Den öppnas i en terminal i filens projektmapp och kan arbeta med Kladde++ via MCP. I Flatpak kopieras kommandoraden i stället.",
"da": "Nyt: knappen ved siden af søgningen overdrager den aktuelle fil til en lokal kodeagent – Claude Code, Codex, OpenCode, Qwen Code, Codewhale og andre, der findes på systemet, eller en egen kommando. Den åbner i en terminal i filens projektmappe og kan arbejde med Kladde++ via MCP. I Flatpak kopieres kommandolinjen i stedet.",
"nb": "Nytt: knappen ved siden av søket overleverer den gjeldende filen til en lokal kodeagent – Claude Code, Codex, OpenCode, Qwen Code, Codewhale og andre som finnes på systemet, eller en egen kommando. Den åpnes i en terminal i filens prosjektmappe og kan arbeide med Kladde++ via MCP. I Flatpak kopieres kommandolinjen i stedet.",
"fi": "Uutta: haun vieressä oleva painike antaa nykyisen tiedoston paikalliselle ohjelmointiagentille – Claude Code, Codex, OpenCode, Qwen Code, Codewhale ja muut järjestelmästä löytyvät, tai oma komento. Se avautuu päätteeseen tiedoston projektikansiossa ja voi työskennellä Kladde++:n kanssa MCP:n kautta. Flatpakissa kopioidaan sen sijaan komentorivi.",
"tr": "Yeni: aramanın yanındaki düğme geçerli dosyayı yerel bir kodlama ajanına verir – Claude Code, Codex, OpenCode, Qwen Code, Codewhale ve sistemde bulunan diğerleri ya da kendi komutunuz. Dosyanın proje klasöründe bir uçbirimde açılır ve MCP üzerinden Kladde++ ile çalışabilir. Flatpak'te bunun yerine komut satırı kopyalanır.",
"el": "Νέο: το κουμπί δίπλα στην αναζήτηση παραδίδει το τρέχον αρχείο σε έναν τοπικό πράκτορα προγραμματισμού – Claude Code, Codex, OpenCode, Qwen Code, Codewhale και άλλους που βρίσκονται στο σύστημα, ή σε μια δική σας εντολή. Ανοίγει σε τερματικό στον φάκελο έργου του αρχείου και μπορεί να δουλέψει με το Kladde++ μέσω MCP. Στο Flatpak αντιγράφεται αντί γι' αυτό η γραμμή εντολών.",
"ru": "Новое: кнопка рядом с поиском передаёт текущий файл локальному агенту для программирования – Claude Code, Codex, OpenCode, Qwen Code, Codewhale и другим, найденным в системе, или собственной команде. Он открывается в терминале в папке проекта файла и может работать с Kladde++ через MCP. Во Flatpak вместо этого копируется командная строка.",
"uk": "Нове: кнопка поруч із пошуком передає поточний файл локальному агенту для програмування – Claude Code, Codex, OpenCode, Qwen Code, Codewhale та іншим, знайденим у системі, або власній команді. Він відкривається в терміналі в теці проєкту файлу й може працювати з Kladde++ через MCP. У Flatpak натомість копіюється командний рядок.",
"ja": "新機能：検索の横のボタンで、現在のファイルをローカルのコーディングエージェントに渡せます。Claude Code、Codex、OpenCode、Qwen Code、Codewhale などシステムで見つかったもの、または独自のコマンドです。ファイルのプロジェクトフォルダーで端末が開き、MCP 経由で Kladde++ と連携できます。Flatpak では代わりにコマンドラインがコピーされます。",
"zh_CN": "新功能：搜索旁的按钮可将当前文件交给本地编程代理——系统中找到的 Claude Code、Codex、OpenCode、Qwen Code、Codewhale 等，或您自己的命令。它在文件所在项目文件夹的终端中启动，并可通过 MCP 与 Kladde++ 协作。在 Flatpak 中则改为复制命令行。",
"zh_TW": "新功能：搜尋旁的按鈕可將目前檔案交給本機程式設計代理——系統中找到的 Claude Code、Codex、OpenCode、Qwen Code、Codewhale 等，或您自己的指令。它會在檔案所屬專案資料夾的終端機中啟動，並可透過 MCP 與 Kladde++ 協作。在 Flatpak 中則改為複製指令列。",
"ko": "새 기능: 검색 옆 버튼으로 현재 파일을 로컬 코딩 에이전트에 넘길 수 있습니다 – 시스템에서 찾은 Claude Code, Codex, OpenCode, Qwen Code, Codewhale 등 또는 직접 지정한 명령. 파일의 프로젝트 폴더에서 터미널로 열리며 MCP로 Kladde++와 함께 작업할 수 있습니다. Flatpak에서는 대신 명령줄이 복사됩니다.",
"hi": "नया: खोज के पास वाला बटन वर्तमान फ़ाइल को किसी स्थानीय कोडिंग एजेंट को सौंपता है – सिस्टम पर मिले Claude Code, Codex, OpenCode, Qwen Code, Codewhale आदि, या आपका अपना आदेश। यह फ़ाइल के प्रोजेक्ट फ़ोल्डर में टर्मिनल में खुलता है और MCP के ज़रिए Kladde++ के साथ काम कर सकता है। Flatpak में इसके बजाय कमांड लाइन कॉपी होती है।",
"ar": "جديد: يسلّم الزر المجاور للبحث الملف الحالي إلى وكيل برمجة محلي – Claude Code وCodex وOpenCode وQwen Code وCodewhale وغيرها مما يوجد على النظام، أو أمر خاص بك. يُفتح في طرفية داخل مجلد مشروع الملف ويمكنه العمل مع Kladde++ عبر MCP. أما في Flatpak فيُنسخ سطر الأوامر بدلًا من ذلك.",
"tlh": "chu': nejmeH leQ retlh leQ lo'DI' De'wI' QIn Qu'vatlh naQ ngoDHom ghunwI' SuvwI'Daq nobta' – Claude Code, Codex, OpenCode, Qwen Code, Codewhale latlh je pat Daq tu'lu'bogh, pagh ra'meH mu'tlhegh DIlo'. QIn ngoqDe' qachDaq tlhegh ra'wI'Daq poSlu' 'ej MCP lo'taHvIS Kladde++ Damuv. Flatpak Daq ra'meH mu'tlhegh lI'lu'.",
}
NOTES_0_4_1 = {
"en": "A click on the round unsaved indicator of a tab saves that document; a new screenshot shows the hand-over of the open file to a coding agent; the README compares the AI interface and the hand-over with other editors.",
"de": "Ein Klick auf den runden Ungespeichert-Indikator eines Tabs speichert dieses Dokument; ein neuer Screenshot zeigt die Übergabe der offenen Datei an einen Coding-Agenten; die README vergleicht die KI-Schnittstelle und die Übergabe mit anderen Editoren.",
"fr": "Un clic sur l’indicateur rond de modifications non enregistrées d’un onglet enregistre ce document ; une nouvelle capture d’écran montre la transmission du fichier ouvert à un agent de programmation ; le README compare l’interface IA et la transmission avec d’autres éditeurs.",
"es": "Un clic en el indicador redondo de cambios sin guardar de una pestaña guarda ese documento; una nueva captura muestra cómo se pasa el archivo abierto a un agente de programación; el README compara la interfaz de IA y esa función con otros editores.",
"it": "Un clic sull’indicatore rotondo delle modifiche non salvate di una scheda salva quel documento; una nuova schermata mostra il passaggio del file aperto a un agente di programmazione; il README confronta l’interfaccia IA e il passaggio con altri editor.",
"nl": "Een klik op de ronde indicator voor niet-opgeslagen wijzigingen van een tabblad slaat dat document op; een nieuwe schermafbeelding toont het overdragen van het geopende bestand aan een coding-agent; de README vergelijkt de AI-interface en het overdragen met andere editors.",
"pl": "Kliknięcie okrągłego wskaźnika niezapisanych zmian na karcie zapisuje ten dokument; nowy zrzut ekranu pokazuje przekazanie otwartego pliku agentowi programistycznemu; README porównuje interfejs AI i przekazywanie z innymi edytorami.",
"pt": "Um clique no indicador redondo de alterações não guardadas de um separador guarda esse documento; uma nova captura mostra a passagem do ficheiro aberto a um agente de programação; o README compara a interface de IA e a passagem com outros editores.",
"pt_BR": "Um clique no indicador redondo de alterações não salvas de uma aba salva esse documento; uma nova captura de tela mostra a passagem do arquivo aberto para um agente de programação; o README compara a interface de IA e a passagem com outros editores.",
"cs": "Kliknutí na kulatý ukazatel neuložených změn na kartě uloží tento dokument; nový snímek obrazovky ukazuje předání otevřeného souboru programovacímu agentovi; README porovnává rozhraní AI a předání s jinými editory.",
"hu": "A lap kerek, nem mentett változásokat jelző ikonjára kattintva menti a dokumentumot; egy új képernyőkép mutatja a megnyitott fájl átadását egy programozó ügynöknek; a README összeveti az MI-felületet és az átadást más szerkesztőkkel.",
"sv": "Ett klick på den runda indikatorn för osparade ändringar på en flik sparar dokumentet; en ny skärmbild visar hur den öppna filen lämnas över till en kodagent; README jämför AI-gränssnittet och överlämningen med andra redigerare.",
"da": "Et klik på den runde indikator for ugemte ændringer på en fane gemmer dokumentet; et nyt skærmbillede viser overdragelsen af den åbne fil til en kodeagent; README sammenligner AI-grænsefladen og overdragelsen med andre editorer.",
"nb": "Et klikk på den runde indikatoren for ulagrede endringer på en fane lagrer dokumentet; et nytt skjermbilde viser overleveringen av den åpne filen til en kodeagent; README sammenligner KI-grensesnittet og overleveringen med andre redigeringsprogrammer.",
"fi": "Välilehden pyöreän tallentamattomien muutosten ilmaisimen napsautus tallentaa asiakirjan; uusi kuvakaappaus näyttää avoimen tiedoston luovutuksen koodausagentille; README vertaa tekoälyrajapintaa ja luovutusta muihin editoreihin.",
"tr": "Bir sekmedeki yuvarlak kaydedilmemiş değişiklik göstergesine tıklamak o belgeyi kaydeder; yeni bir ekran görüntüsü açık dosyanın bir kodlama ajanına devredilmesini gösterir; README yapay zekâ arayüzünü ve devretmeyi diğer düzenleyicilerle karşılaştırır.",
"el": "Ένα κλικ στη στρογγυλή ένδειξη μη αποθηκευμένων αλλαγών μιας καρτέλας αποθηκεύει το έγγραφο· ένα νέο στιγμιότυπο δείχνει την παράδοση του ανοιχτού αρχείου σε πράκτορα προγραμματισμού· το README συγκρίνει τη διεπαφή ΤΝ και την παράδοση με άλλους επεξεργαστές.",
"ru": "Щелчок по круглому индикатору несохранённых изменений на вкладке сохраняет этот документ; новый снимок экрана показывает передачу открытого файла агенту для программирования; README сравнивает интерфейс ИИ и передачу с другими редакторами.",
"uk": "Клацання по круглому індикатору незбережених змін на вкладці зберігає цей документ; новий знімок екрана показує передавання відкритого файлу агентові для програмування; README порівнює інтерфейс ШІ та передавання з іншими редакторами.",
"ja": "タブの丸い未保存インジケーターをクリックするとその文書を保存します。新しいスクリーンショットでは、開いているファイルをコーディングエージェントに渡す様子を示します。README では AI インターフェースと受け渡しを他のエディターと比較しています。",
"zh_CN": "单击标签页上表示未保存更改的圆形指示器即可保存该文档；新的截图展示了把打开的文件交给编程代理；README 将 AI 接口和交接功能与其他编辑器进行了比较。",
"zh_TW": "按一下分頁上表示未儲存變更的圓形指示器即可儲存該文件；新的截圖展示把開啟的檔案交給程式設計代理；README 將 AI 介面與交接功能和其他編輯器做比較。",
"ko": "탭의 둥근 저장 안 됨 표시를 클릭하면 그 문서를 저장합니다. 새 스크린샷은 열린 파일을 코딩 에이전트에게 넘기는 모습을 보여 줍니다. README는 AI 인터페이스와 넘기기 기능을 다른 편집기와 비교합니다.",
"hi": "टैब के गोल बिना-सहेजे संकेतक पर क्लिक करने से वह दस्तावेज़ सहेजा जाता है; नया स्क्रीनशॉट खुली फ़ाइल को कोडिंग एजेंट को सौंपना दिखाता है; README AI इंटरफ़ेस और सौंपने की सुविधा की तुलना दूसरे संपादकों से करता है।",
"ar": "النقر على المؤشر الدائري للتغييرات غير المحفوظة في لسان يحفظ ذلك المستند؛ ولقطة شاشة جديدة تُظهر تسليم الملف المفتوح إلى وكيل برمجة؛ ويقارن ملف README واجهة الذكاء الاصطناعي والتسليم بمحررات أخرى.",
"tlh": "ngaj Qagh pollu'be'bogh Hergh 'ay' 'uyDI' ghItlhvam pollu'; QIn chu' Daq ra'wI'vaD QIn poSmoHlu'pu'bogh nob ngaSlu'; README Daq latlh ghItlh ghunmey rurlu' AI De'wI' nob je.",
}
NOTES = {"0.4.1": NOTES_0_4_1}
# older releases: (version, date, notes – a dict by language, or the key of the note in T)
# – fixed, never regenerated
OLDER = [("0.4.0", "2026-12-07", NOTES_0_4_0), ("0.3.2", "2026-12-07", NOTES_0_3_2), ("0.3.1", "2026-12-07", NOTES_0_3_1), ("0.3.0", "2026-12-05", NOTES_0_3_0), ("0.2.0", "2026-12-04", NOTES_0_2_0), ("0.1.0", "2026-12-04", "rel")]


# issue #85: the caption of the third screenshot (the hand-over to an agent)
CAP3 = {'en': 'Hand the open file to a coding agent – dark style with the classic menu bar',
 'de': 'Die offene Datei an einen Coding-Agenten übergeben – dunkler Stil mit klassischer Menüleiste',
 'fr': 'Confier le fichier ouvert à un agent de programmation – style sombre avec la barre de menus classique',
 'es': 'Pasar el archivo abierto a un agente de programación: estilo oscuro con la barra de menús clásica',
 'it': 'Passare il file aperto a un agente di programmazione – stile scuro con la barra dei menu classica',
 'nl': 'Het geopende bestand aan een coding-agent overdragen – donkere stijl met de klassieke menubalk',
 'pl': 'Przekazanie otwartego pliku agentowi programistycznemu – ciemny styl z klasycznym paskiem menu',
 'pt': 'Passar o ficheiro aberto a um agente de programação – estilo escuro com a barra de menus clássica',
 'pt_BR': 'Passar o arquivo aberto para um agente de programação – estilo escuro com a barra de menus clássica',
 'cs': 'Předání otevřeného souboru programovacímu agentovi – tmavý styl s klasickou nabídkovou lištou',
 'hu': 'A megnyitott fájl átadása egy programozó ügynöknek – sötét stílus klasszikus menüsorral',
 'sv': 'Lämna över den öppna filen till en kodagent – mörk stil med den klassiska menyraden',
 'da': 'Overdrag den åbne fil til en kodeagent – mørk stil med den klassiske menulinje',
 'nb': 'Overlever den åpne filen til en kodeagent – mørk stil med den klassiske menylinjen',
 'fi': 'Avoimen tiedoston luovutus koodausagentille – tumma tyyli ja perinteinen valikkopalkki',
 'tr': 'Açık dosyayı bir kodlama ajanına devretme – klasik menü çubuğuyla koyu stil',
 'el': 'Παράδοση του ανοιχτού αρχείου σε πράκτορα προγραμματισμού – σκούρο στιλ με την κλασική γραμμή μενού',
 'ru': 'Передача открытого файла агенту для программирования – тёмный стиль с классической строкой меню',
 'uk': 'Передавання відкритого файлу агентові для програмування – темний стиль із класичним рядком меню',
 'ja': '開いているファイルをコーディングエージェントに渡す – クラシックなメニューバー付きのダークスタイル',
 'zh_CN': '将打开的文件交给编程代理——带经典菜单栏的深色样式',
 'zh_TW': '將開啟的檔案交給程式設計代理——附經典選單列的深色樣式',
 'ko': '열린 파일을 코딩 에이전트에게 넘기기 – 클래식 메뉴 막대가 있는 어두운 스타일',
 'hi': 'खुली फ़ाइल को कोडिंग एजेंट को सौंपना – क्लासिक मेनू बार के साथ गहरी शैली',
 'ar': 'تسليم الملف المفتوح إلى وكيل برمجة – النمط الداكن مع شريط القوائم الكلاسيكي',
 'tlh': "QIn poSmoHlu'pu'bogh ngaj ra'wI'vaD nob – Hurgh mIw, HoS De'wI' ghItlh tlhegh je"}

LANGS = [l.strip() for l in open("po/LINGUAS", encoding="utf-8") if l.strip() and not l.startswith("#")]
assert set(LANGS) == set(T), set(LANGS) ^ set(T)
assert set(LANGS) == set(CAP3), set(LANGS) ^ set(CAP3)
ORDER = ["en"] + [l for l in LANGS if l != "en"]


def x(s):
    return escape(s, {'"': "&quot;"})


def attr(l):
    return "" if l == "en" else f' xml:lang="{l}"'


def metainfo():
    o = ['<?xml version="1.0" encoding="UTF-8"?>',
         "<!-- Generated by tools/gen_appdata.py (translations: po/ and TRANSLATING.md); edit the script, not this file. -->",
         '<component type="desktop-application">',
         "  <id>app.kladde.Kladde</id>",
         "  <metadata_license>CC0-1.0</metadata_license>",
         "  <project_license>GPL-3.0-or-later</project_license>",
         "  <name>Kladde++</name>"]
    for l in ORDER:
        o.append(f"  <summary{attr(l)}>{x(T[l]['summary'])}</summary>")
    o.append("  <description>")
    for l in ORDER:
        o.append(f"    <p{attr(l)}>{x(T[l]['p'])}</p>")
    o.append("    <ul>")
    for i in range(7):
        for l in ORDER:
            o.append(f"      <li{attr(l)}>{x(T[l]['items'][i])}</li>")
    o.append("    </ul>")
    o.append("  </description>")
    o += ['  <launchable type="desktop-id">app.kladde.Kladde.desktop</launchable>',
          f'  <url type="homepage">{REPO}</url>',
          f'  <url type="bugtracker">{REPO}/issues</url>',
          f'  <url type="vcs-browser">{REPO}</url>',
          f'  <url type="help">{REPO}#readme</url>',
          f'  <url type="translate">{REPO}/blob/main/TRANSLATING.md</url>',
          f'  <url type="contribute">{REPO}/blob/main/CONTRIBUTING.md</url>',
          '  <translation type="gettext">kladde</translation>',
          '  <content_rating type="oars-1.1"/>',
          '  <developer id="io.github.luff-biz">',
          "    <name>Kladde++ contributors</name>",
          '    <name xml:lang="de">Kladde++-Mitwirkende</name>',
          "  </developer>",
          "  <categories>", "    <category>Utility</category>", "    <category>TextEditor</category>",
          "    <category>Development</category>", "  </categories>", "  <keywords>"]
    for l in ORDER:
        for k in T[l]["kw"]:
            o.append(f"    <keyword{attr(l)}>{x(k)}</keyword>")
    o.append("  </keywords>")
    o.append("  <screenshots>")
    # issue #85: the third picture – the hand-over to an agent (tools/make-screenshots.sh agents)
    for n, (img, default) in enumerate([("kladde-light.png", True), ("kladde-dark.png", False), ("kladde-agents-dark.png", False)]):
        o.append('    <screenshot type="default">' if default else "    <screenshot>")
        for l in ORDER:
            cap = T[l]["cap"][n] if n < 2 else CAP3[l]
            o.append(f"      <caption{attr(l)}>{x(cap)}</caption>")
        o.append(f'      <image type="source" width="1100" height="720">{RAW}/data/screenshots/{img}</image>')
        o.append("    </screenshot>")
    o.append("  </screenshots>")
    o += ["  <branding>", '    <color type="primary" scheme_preference="light">#99c1f1</color>',
          '    <color type="primary" scheme_preference="dark">#1a5fb4</color>', "  </branding>",
          "  <requires>", '    <display_length compare="ge">360</display_length>', "  </requires>",
          "  <supports>", "    <control>keyboard</control>", "    <control>pointing</control>", "  </supports>",
          "  <provides>", "    <binary>kladde</binary>", "  </provides>",
          "  <releases>"]
    # issue #23: the release history, newest first – the newest from Cargo.toml/CHANGELOG
    version, date = release()
    history = []
    if version not in [v for v, _, _ in OLDER]:
        if version not in NOTES:
            raise SystemExit(f"gen_appdata: no release notes for {version} in NOTES (tools/gen_appdata.py)")
        history.append((version, date, NOTES[version]))
    history += [(v, d, notes if isinstance(notes, dict) else {l: T[l][notes] for l in ORDER}) for v, d, notes in OLDER]
    for v, d, notes in history:
        assert set(notes) == set(ORDER), (v, set(ORDER) ^ set(notes))
        o += [f'    <release version="{v}" date="{d}">', "      <description>"]
        for l in ORDER:
            o.append(f"        <p{attr(l)}>{x(notes[l])}</p>")
        o += ["      </description>", "    </release>"]
    o += ["  </releases>", "</component>"]
    return "\n".join(o) + "\n"


def desktop():
    def loc(key, field):
        r = [f"{key}={T['en'][field]}"]
        r += [f"{key}[{l}]={T[l][field]}" for l in ORDER if l != "en"]
        return r
    o = ["[Desktop Entry]", "Name=Kladde++"] + loc("GenericName", "generic") + loc("Comment", "comment") + [
        "Exec=kladde %F", "Icon=app.kladde.Kladde", "Terminal=false", "Type=Application", "StartupNotify=true",
        "DBusActivatable=false", "Categories=GTK;GNOME;Utility;TextEditor;"] + loc("Keywords", "dkw") + [
        "MimeType=text/plain;text/x-csrc;text/x-chdr;text/x-c++src;text/x-c++hdr;text/x-python;text/x-rust;text/x-java;text/x-go;text/x-csharp;text/x-sql;text/x-php;text/x-ruby;text/x-perl;text/x-lua;text/x-makefile;text/x-patch;text/x-diff;text/markdown;text/html;text/css;text/csv;text/xml;text/x-log;text/x-ini;application/json;application/xml;application/x-shellscript;application/javascript;application/typescript;application/x-yaml;application/toml;application/x-desktop;",
        '# (one window with tabs: "New Window" would only show the same window – so only "New Document")',
        "Actions=new-document;", "", "[Desktop Action new-document]"] + loc("Name", "new") + ["Exec=kladde --new"]
    return "\n".join(o) + "\n"


if __name__ == "__main__":
    import argparse
    import sys
    # issue #17: unknown arguments are refused (before, "--help" or a typo rewrote the files)
    ap = argparse.ArgumentParser(
        prog="tools/gen_appdata.py",
        description="Writes data/app.kladde.Kladde.metainfo.xml and data/app.kladde.Kladde.desktop "
        "(version from Cargo.toml, release date from CHANGELOG.md). Run from app/.",
    )
    ap.add_argument("--check", action="store_true", help="only compare with the files in data/; exit 1 when they are out of date")
    args = ap.parse_args()
    m, d = metainfo(), desktop()
    if args.check:
        ok = open("data/app.kladde.Kladde.metainfo.xml", encoding="utf-8").read() == m and \
             open("data/app.kladde.Kladde.desktop", encoding="utf-8").read() == d
        print("gen_appdata: up to date" if ok else "gen_appdata: OUT OF DATE – run python3 tools/gen_appdata.py")
        sys.exit(0 if ok else 1)
    open("data/app.kladde.Kladde.metainfo.xml", "w", encoding="utf-8").write(m)
    open("data/app.kladde.Kladde.desktop", "w", encoding="utf-8").write(d)
    print(f"gen_appdata: {len(ORDER)} languages written ({REPO})")
