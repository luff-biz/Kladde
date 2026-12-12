# Kladde++ – feature reference

This is the detailed reference of what Kladde++ does, how its safety rules work and how it is
built and checked. The short overview is the [README](../README.md); the history of the
development rounds, with the limits noted in each round, is in [CHANGELOG.md](../CHANGELOG.md).

Some menu and dialog names below are quoted in German, the source language of the program
(the msgids are German); the interface itself is available in 26 languages (see
„Translations“ below).

## Features

### Documents and tabs
- Tabs (AdwTabView); pin tabs; close left / right / unchanged / others; "close all" keeps
  pinned tabs; reopen the last closed tab (Ctrl+Shift+T, up to 20).
- Ctrl+Tab / Ctrl+Shift+Tab switch tabs in the order they were used (committed when Ctrl
  is released).
- **Two views** like Notepad++ (main view and other view): two tab views side by side or
  one above the other (Ansicht → „Ansichten untereinander statt nebeneinander“), the divider can be dragged and
  its position is remembered. Each view has its own tabs; the other view appears with its
  first tab and disappears when its last tab goes. The active view (where commands, search,
  macros and MCP act) is marked by a coloured line under its tab bar.
  - „In andere Ansicht verschieben“, „In andere Ansicht klonen“, „Zur anderen Ansicht
    wechseln“ (Ansicht menu, tab context menu, command palette; Notepad++ profile: F8
    switches the view; GNOME profile: F8 clones, Ctrl+F8 switches). Tabs can also be
    dragged from one view to the other.
  - A **clone** is the same document in both views (one buffer: changes appear at once in
    both) with its own cursor, line numbers, bookmark column and fold margin; it is built
    by the same setup as the main view (settings, zoom, editing keys, macro recording,
    bracket closing) and is read-only exactly when the main view is. Closing one of the two
    tabs never closes the document and never asks; the question about unsaved changes
    comes only when the last tab of the document closes.
  - „Ansicht synchronisieren“: two switches (Ansicht menu) couple the vertical and the
    horizontal scrolling of both views – by line, so also for different documents.
  - The session keeps both views with their tabs, clones, the active view, the layout and
    the divider position; sessions of older versions still load (everything in the main
    view).
- Narrow windows (below 600 px, down to 360 px): an `AdwBreakpoint` hides the tab bar
  and shows a tab button for the **tab overview** (`AdwTabOverview`, with "+" for a new
  tab); the folder button, title, search button (still Ctrl+F and the menu) and parts of
  the status bar make room, the sidebar overlays the text. Language, encoding, line
  ending and indentation then sit in a "⋮" menu at the right of the status bar
  ("Sprache wählen …" is also in the command palette).
- Sidebar (F9) with three pages: the folders, the **function list** (functions, classes,
  headings for Rust, Python, JavaScript/TypeScript, Go, C/C++/Java/C#/PHP-like languages,
  shell, Ruby, Lua, Markdown, INI; found with patterns, refreshed 1 s after changes) and
  the **document list**.
- **Folders as a workspace** (like Notepad++ "Folder as Workspace"): several root folders
  („+“ in the sidebar or „Ordner öffnen“), kept in the session. Context menu of an entry:
  Öffnen, Neue Datei …, Neuer Ordner …, Umbenennen (inline in the tree), In den Papierkorb
  … (asks; never deleted for good – without a trash nothing happens), Im Dateimanager
  zeigen (portal / FileManager1), Pfad/Namen kopieren, In Dateien suchen … (this folder),
  Aktualisieren, Aus dem Arbeitsbereich entfernen. Folders are watched, so changes by
  other programs appear; hidden files on/off (eye button), a name filter (`main`, `*.rs`).
  Open tabs follow a rename of their file or folder (new path; the text – also unsaved
  changes – stays). No operation follows a symbolic link out of a root: such links are not
  expanded, and every target (also a new name behind a link) is resolved and checked
  against the roots.
- **Document list** (Ansicht → „Dokumentenliste“, like Notepad++'s Document List Panel):
  all open documents of both views with columns Name / Pfad / Erw. (sortable by a click on
  the header) and marks ● unsaved, 🔒 read-only, 👁 monitored; a click activates, right
  click opens the tab menu, several can be selected (Ctrl/Shift) to save or close them.
  „Fenster …“ (Ansicht menu, like Notepad++ Window → Windows…) shows the same list in a
  dialog with Aktivieren / Speichern / Schließen.
- **Tab context menu** like Notepad++: Speichern, Speichern unter …, Umbenennen … (the file
  on disk, asks; the tab keeps its text), In den Papierkorb … (asks, closes the tab), Neu
  laden, Schreibschutz, Im Browser öffnen, Dateipfad/Dateinamen/Verzeichnis kopieren, Im
  Dateimanager zeigen, In andere Ansicht verschieben/klonen, **Tab-Farbe** (yellow, green,
  blue, orange, pink like Notepad++ 8.x – a coloured dot on the tab, kept in the session;
  with a read-only/monitor mark inside), Anheften/Lösen, the close variants and
  „Zuletzt geschlossenen Tab öffnen“. „In neuem Fenster öffnen“ is left out on purpose:
  Kladde++ has one window with two views (move/clone to the other view instead).
- Session: all tabs including unsaved text, cursor, bookmarks, folds, pinned state,
  encoding, line ending and recently closed tabs. Temporary comparison tabs
  („… (gespeichert)“, „… (HEAD)“) are never part of it or of the emergency save.
- **Named sessions** (Datei → „Sitzung laden …“ / „Sitzung speichern …“, like Notepad++):
  the open **files** of both views with clones, cursor, folds, bookmarks, language,
  encoding, read-only and pinned state, the layout and the divider – a JSON file with a
  version (`"kladde_session": 1`). Unsaved content is never stored: saving says how many
  tabs had changes (there the saved version opens) and how many tabs without a file are
  left out. Loading asks about unsaved tabs (Speichern/Verwerfen/Abbrechen), closes the
  open tabs and opens the files with the same limits as every opening; missing files are
  listed and skipped. A Notepad++ **session.xml** loads too: paths, cursor position
  (`startPos`), language (`lang`, mapped to GtkSourceView), encoding (code page numbers
  such as 1252, 932, 65001), read-only, bookmarks (`Mark`), folds (`Fold`), both views (a
  file in both views becomes a clone). `kladde -openSession DATEI` starts an own Kladde++
  with that session; the automatic session is then neither restored nor overwritten
  (checked with real processes). The automatic session is never touched by named ones.

### Editing
- Syntax highlighting for all GtkSourceView languages, line numbers, current line,
  bracket matching, right margin, whitespace display, overview map.
- Line tools: duplicate, delete, cut line, swap with previous line, move up/down, split at
  the right margin, join, blank line above/below, sort (lexicographic with capitals first
  like Notepad++, case-insensitive, by number, by length, reversed, random), remove
  duplicates / consecutive duplicates / empty lines / blank lines, trim leading/trailing
  whitespace (leading, trailing, both sides), line breaks → blanks, "remove unnecessary
  blanks and line breaks", tabs ↔ spaces, UPPER/lower/Proper case, Satzanfang (sentence
  case), iNVERTIEREN, zUfÄlLiG, line comment toggle/add/remove, block comment, go to
  matching bracket, select everything between the matching brackets around the cursor
  (Ctrl+Alt+B), insert date and time (short Ctrl+F5, long, own format from Preferences →
  Allgemein, e.g. `%Y-%m-%d %H:%M:%S`).
- **Context menu of the text**: GTK's cut, copy, paste, delete, select all, plus set/remove
  style marks 1–5, remove all marks, toggle comment, block comment, UPPER/lower case,
  „Suchen …“ (search bar with the selection) and „Markieren …“.
- **Read-only per tab** (Bearbeiten → Schreibschutz, tab menu, `-ro`): a lock icon in the
  tab; typing, every editing command, macros and the MCP writing tools are refused.
- Copy the file path, the file name or the folder (Bearbeiten and tab menu).
- **Summary** (Ansicht → Zusammenfassung …): path, size when saved (in the document's
  encoding and line endings) and on disk, characters (with and without blanks), words,
  lines, date of the last change.
- **Monitoring** (Ansicht → Überwachen (tail -f), like Notepad++): the tab becomes
  read-only (eye icon) and follows the file; a growing file gets only its new bytes
  appended (no undo step, the view stays at the end; an incomplete UTF-8 character or a
  lone CR wait for the next look – a CR at the very end is shown when the file stays
  unchanged; NUL bytes are shown as � with one notice and never block), a shorter file
  (log rotation), a replaced one (new inode, e.g. tmp + rename) or one whose already shown
  last 4 KiB changed (shortened and rewritten bigger) is loaded again. Line endings and
  losses of appended parts are kept/marked. The remembered file state always matches
  exactly what the tab shows, so saving after „Überwachen aus“ warns when the file has more
  or other content. The file monitor triggers a check and a 1-second poll catches
  files whose monitor reports nothing (portal, network shares). Round 19: at most 16 MB are
  read per look (the rest with the next looks); a file over 64 MB, or one replaced by a
  FIFO/device, ends monitoring with a message instead of blocking. Only for saved local files
  without unsaved changes; UTF-16 and the multi-byte Asian encodings are loaded completely
  on every change.
- Completion (Ctrl+Space and while typing): words of the document plus the functions and
  keywords of the language, parameter hints and path completion – see
  „Autovervollständigung“ below; automatic closing of brackets and quotes (both can be
  switched off).
- **Code folding by syntax**: blocks between matching brackets outside strings and
  comments (as highlighted by GtkSourceView so far – nothing is highlighted synchronously
  while loading), XML/HTML elements (HTML void tags like `<br>` don't open a block;
  `<![CDATA[…]]>` and the contents of `<script>`/`<style>` are skipped),
  multi-line comments, or indentation for Python, YAML, Markdown and similar. Plain text
  (no language) and documents over 4 million characters or 200 000 lines are not folded.
  The blocks are found in a worker thread 0.4 s after the last change (again when the
  highlighting has progressed, up to 2 million characters). A fold ends when its header
  line or its whole body is deleted, and after bigger changes headers that are no block
  anymore are not shown as folded. All folds share one invisible tag; the hidden lines are
  cached as sorted intervals (binary search for the gutter), "fold all" and fold levels
  work in one pass. A fold margin shows ▾ on foldable lines and ▸ on folded ones.
  Ctrl+Alt+F / Ctrl+Alt+Shift+F, Alt+1…8 fold levels, Alt+0 / Alt+Shift+0 all (GNOME
  profile: Ctrl+Alt+[ / Ctrl+Alt+]). Jumps (go to line, F3 / Enter in the search field,
  replace, search result, function list, bookmark) unfold every fold that hides the
  target. Kladde++ draws its own line
  number and bookmark columns so folded lines leave no numbers behind.
- Bookmarks (click the bookmark column, Ctrl+F2 / F2 / Shift+F2); bookmarked lines are
  also tinted, so they show in the overview map.
- **Style marks** 1–5 (Suchen → Stil-Markierungen, context menu, palette): mark all
  occurrences of the selection/word, remove one style or all (Ctrl+Shift+M), jump to the
  next/previous marked text (any style), copy the marked texts (one per line).
- **Suchen → Markieren …** (Ctrl+M like Notepad++): search text with the options of the
  search (normal/extended/regular expression, case, whole word, „. findet
  Zeilenumbruch“), „Lesezeichen setzen“, „Vor dem Markieren löschen“, „Alle markieren“
  (shows the number of matches; recorded as ONE macro step with its options), „Markierten
  Text kopieren“, „Alle Markierungen löschen“. Marks are red like Notepad++'s find marks.
- **Bookmarked lines** (Suchen → Lesezeichen): cut, copy, delete, replace by the clipboard,
  delete the lines without bookmark, invert the bookmarks – each ONE undo step (the
  bookmarks are set again afterwards; an undo brings back the text, not the bookmarks).
- **Smart highlighting** of a selected single word (in documents over 1 million
  characters only around the visible lines). Marks and highlights are text tags and
  therefore appear in the overview map as well.
- Macros (Ctrl+Shift+R record, Ctrl+Shift+P play as in Notepad++; GNOME profile Ctrl+Alt+P), in both views: typed text, navigation
  keys (Ctrl+Backspace/Delete word-wise), cut/copy, deleting a selection by typing or
  pasting over it, Tab/Shift+Tab (un)indenting lines, an accepted word completion (one
  step), all editing commands, fold commands, bookmark jumps, undo/redo (Ctrl+Z and
  Ctrl+Shift+Z go through the window actions; they also work when played), find
  next/previous and Enter in the search field, replace / replace all and Enter in the
  replace field (each with the search text and options) and automatic bracket closing.
  Keys that are shortcuts record their command only once. Changes that don't come from
  the person – MCP edits, a file finishing loading or reloading, session restore – are
  never recorded. Playing keeps the current selection, so line commands act on it like in
  Notepad++, and runs in the view that had the focus (F8 stays focused). A macro without
  undo/redo steps is played as ONE undo step; a macro with undo/redo steps plays every
  step on its own, so an undo takes back exactly the step before it. Several cursors and
  column selections are recorded too (see below). The last macro is kept across restarts
  in a versioned format.
- Printing (Ctrl+P) with syntax colours, line numbers, header and page numbers; a dark
  editor scheme is replaced by the light one while printing. Paket H: Einstellungen →
  Drucken (also Datei → „Druckeinstellungen …“) – header and footer left/centre/right
  with variables (`$(FILE_NAME)`, `$(FULL_CURRENT_PATH)`, `$(CURRENT_PRINTING_PAGE)`,
  `$(TOTAL_PAGES)`, `$(SHORT_DATE)`, `$(LONG_DATE)`, `$(TIME)`), margins in mm, colours
  (as on screen, black on white, without background colours), line numbers on/off.
- Word count in the status bar (selections under 50 000 characters directly, bigger
  selections and the whole text 0.3 s after they settle; in lines longer than 20 000
  characters the column counts characters without expanding tabs).
- One central check decides whether a document may be changed (placeholder, still
  loading, read-only after an incomplete read): every command that changes the text is
  greyed out (menu, shortcuts, command palette), Enter in the replace field and macros do
  nothing, the second view is read-only too, "Speichern"/"Speichern unter" are blocked,
  and the MCP tools `set_document_text`, `insert_text`, `replace_range`,
  `replace_selection`, `replace_all`, editing `run_command`s and `save_document` answer
  with an error.

### Column mode and multiple cursors (like Notepad++)

- **Rectangle**: Alt+drag with the mouse, or Alt+Shift+arrow keys / Page Up / Page Down
  from the cursor. Columns follow what is drawn (pixel positions, like Scintilla): tabs,
  wide characters and emoji are as wide as they look, edges are always grapheme
  boundaries. Short lines get virtual space; spaces are filled in only when typing.
  Folded (hidden) lines are left out of a rectangle; with soft wrapping the column counts
  in the first display row of each line. The rectangle's lines are kept as marks, so it
  follows inserted and deleted lines (also the second view's rectangle). Any change made
  elsewhere in that view (undo, a line command, folding, MCP …) ends the rectangle; a
  rectangle whose rows are all gone falls back to the normal cursor. A change of font
  size or zoom ends a rectangle. Alt+drag also works right of the end of short lines; the
  drag position is converted from window coordinates at every step, and at the window's
  edges the view scrolls on its own (also over several pages). A row of a rectangle in
  the other view whose line is deleted from the end of the line before continues in the
  next line. A rectangle without width copies (and cuts) whole lines.
- Typing, Backspace, Delete, Return, Tab/Shift+Tab, paste and cut act in every row (a
  rectangle with width replaces its block). Virtual space is filled up to the
  rectangle's left edge; Backspace/Delete in virtual space never delete a real character.
  Copy of a rectangle: each row followed by a line break, offered as `text/plain` and as
  the block type `MSDEVColumnSelect`. Pasting into a rectangle replaces its content (a
  block or a text with as many lines as rows: row by row); a block pasted at one cursor
  goes in as a block into the following visible lines, adding lines at the end when
  needed. Line breaks of pasted text are normalized first.
- **Further cursors**: Ctrl+click adds one where the click hits the text (also in a
  wrapped row), right of a line's end at that line's end (Ctrl+click on a
  cursor removes it; can be switched off: Einstellungen → Eingabe → „Mehrfachbearbeitung“);
  Esc, a click without Ctrl or GTK moving the cursor itself (Ctrl+A, go to line, F2 …)
  goes back to one cursor. Duplicate cursors and cursors inside or at the edge of a
  selection melt into one. The main cursor keeps its virtual space (drawn there) until
  the cursor moves otherwise. Arrows, Home/End (smart), Ctrl+arrows and Ctrl+Home/End
  move every cursor, with Shift they extend; Ctrl+Backspace/Delete work word-wise
  (overlapping deletions are united); Return keeps each line's indentation when automatic
  indentation is on, and never leaves blanks for virtual space. Automatic brackets follow
  the rules of one cursor at every cursor: an opening bracket or quote goes around every
  selection (touching selections each get their own pair); at empty cursors a pair only
  in front of the end, blanks, closing brackets or , ; : – and no quote pair after a
  letter (it's); a closing character in front of the same steps over it; Backspace
  between a pair removes both.
  Further cursors in lines that get folded go away. Pasting text with as many lines as
  there are cursors puts one line at each. Copy/cut with only empty cursors takes their
  whole lines (like Notepad++ without a selection).
- **Bearbeiten → Mehrfachauswahl** (also in the command palette): „Nächstes Vorkommen
  hinzufügen“ (Ctrl+Alt+N; until round 17 Ctrl+Alt+D, which now compares with the saved version like ComparePlus), „Vorkommen überspringen“ (Ctrl+Alt+K), „Alle Vorkommen“
  (Ctrl+Alt+Shift+D), with the options „Groß-/Kleinschreibung beachten“ and „Nur ganze
  Wörter“ (both on by default). Without a selection the word at the cursor is taken.
- **Spalteneditor** (Alt+C, Bearbeiten → Mehrfachauswahl): text, or numbers (start, step,
  repeat, leading zeros or spaces, decimal/hex/octal/binary) at the rectangle's left edge
  in every row, or – without a rectangle – from the cursor's line to the end of the
  document at the cursor's column.
- Every edit at several cursors is ONE undo step, applied from the back of the text to
  the front; undo and redo bring back the cursors of that edit. Extra cursors and the
  rectangle are drawn by the view itself (above the text, colours of the colour scheme;
  only what is visible), they blink with their own timer that follows the desktop's
  cursor blink settings.
- Each view keeps its own cursors: the second view (F8) has its own main cursor and its
  own further cursors; changing the focus between the views brings each view's cursors
  back (GTK itself shares one cursor between them). F8 closes the second view by hiding
  it: its cursors and all its buffer handlers go, it gets an empty buffer of its own, and
  the main view gets its kept cursor back; the next F8 attaches it again.
- Kladde++'s gutter columns (line numbers, bookmarks, fold margin) are created with
  `glib::Object::builder`, not `GutterRendererText::new()`/`GutterRendererPixbuf::new()`:
  the sourceview5 binding takes the new renderer's floating reference without sinking it,
  so Kladde++ and the gutter shared one reference. When a view was destroyed (closing F8
  before, or freeing a closed tab's document) GtkSourceView reported
  "GtkSourceGutterRendererText … has a parent GtkSourceGutter … during dispose. Parents
  hold a reference, so this should not happen." and then looped endlessly on
  "gtk_widget_unparent: assertion 'GTK_IS_WIDGET (widget)' failed".
- GLib/GTK log messages are limited: the same message (addresses and other numbers don't
  count) at most 20 times per minute, the rest is summed up once – a library looping on a
  warning can't fill the disk with log output any more. Debug messages nobody sees
  (without `G_MESSAGES_DEBUG`) aren't counted, at most 256 different messages are counted
  per minute. The first time a message is dropped Kladde++ says once, on the terminal and
  as a notice in the window, "Kladde++ meldet wiederholt denselben Fehler – bitte Kladde++ neu
  starten", so an endless loop doesn't eat the CPU unnoticed.
- With several cursors: the search (F3, Enter in the search field) goes back to one
  cursor; line operations, comments, case and sorting act on the main cursor's lines;
  changes by the program (MCP, reloading a file) end the further cursors. Typed
  characters and Backspace/Delete/Return/Tab go to the input method first (also GTK's own
  compose for dead keys; a dead key + Backspace ends the compose sequence, an arrow key
  after a dead key ends it too and moves). The input method's "commit" signal is the one
  source of truth: while the view's own input method commits (marked by a GLib emission
  hook, only during that signal), its text (é, è, ^, `) is caught where it would enter the
  buffer and inserted at every cursor and rectangle row as one step (one undo step, one
  macro step) – also when the text comes without any key press (GNOME on Wayland composes
  "´ + e" in the compositor) and when it replaces the main selection; a deletion is only
  held back when it belongs to that commit. In overwrite mode (Insert key) the text
  replaces the next character at every cursor (not at a line end), like Notepad++. Keys
  typed while a commit is still due (IBus delivers it later) run after it, so "abc⏎"
  stays in that order; they hold only weak references (dropped when the tab was closed)
  and wait at most 300 ms after the last key. Every other change that doesn't come from
  Kladde++ (word completion, a middle-click paste …) ends the further cursors and goes in
  once at the main cursor; GtkSourceView's own "move lines" key binding runs Kladde++'s
  command instead.
- Macros: Ctrl+click and Alt+drag are recorded too – in lines and visual columns, so
  they don't depend on the font size; undoing a macro played as one step also brings back
  the cursors of its start.
- MCP `get_selection` answers with every range (`ranges`).
- 10 000 cursors („Alle Vorkommen“ in a document of 10 000 lines, debug build): select
  about 60 ms, typing a character about 0.7 s, undo about 1 s. More than 200 cursors are
  edited as one replacement of the text between the first and the last cursor (built in
  one pass) – but only when no bookmark, mark (Ctrl+M), fold, or cursor/rectangle of the
  other view lies in that span; otherwise every cursor is edited on its own, so those
  stay where they are.
- Checks: GTK-free unit tests for rectangle rows, planning (virtual space, duplicates,
  wrapping, word deletion), the one-pass apply, copy texts, block copy/paste and the
  number series; a debug-only check (`KLADDE_SCREENSHOT_MULTI`) runs the GTK cases
  (empty rectangle, left padding, virtual main cursor, Ctrl+A ending the cursors,
  duplicates, CRLF, block into rectangle, wrapping, word deletion and Return, dead-key
  text, bookmarks with 300 cursors, 10 000 cursors) and `KLADDE_SCREENSHOT_MACRO` the
  undo behaviour of macros; `KLADDE_SCREENSHOT_RUN13` checks „Ausführen“ (off by default,
  MCP and macros refused, variables, saved command keys, unsaved prompt, stop, output
  limit, closing) and `kladde --run-selftest` (debug build, run inside a Flatpak sandbox)
  the `flatpak-spawn --host` path; `KLADDE_SCREENSHOT_ROUND12` checks the tools, marks,
  bookmark commands, encodings, monitoring, read-only tabs, the overwrite macro and more
  (40 checks, see `src/checks12.rs`).

### Tools (Menu → Werkzeuge, built in instead of plugins)
Each acts on the selection, or on the whole document without one, as ONE undo step;
invalid input leaves the text unchanged and shows why.
- **JSON** format (indented with the document's indentation: a Tab or n spaces),
  minify, check. Kladde++'s own parser and writer (RFC 8259): keys keep their order (also
  duplicate keys), numbers and strings are copied exactly as written (big numbers, `1.50`,
  `\u00e9` stay). Errors with line and column and a button „Zur Stelle springen“.
- **XML** format, minify, check well-formedness (tags, attributes in quotes and not twice,
  entities – predefined, numeric, or any with a DOCTYPE –, one root, comments without
  `--`, the XML declaration only at the start). Comments, CDATA, processing instructions,
  the DOCTYPE and entity references stay exactly as written; elements with text or mixed
  content are kept as written, only element-only content is re-indented. Errors with line
  and column (in the document, also for a selection) and the jump.
- **Base64** encode/decode (standard and URL-safe; URL-safe without „=“), **URL** encode/
  decode (RFC 3986, UTF-8), **ASCII → Hex** and **Hex → ASCII**. Encoding uses the UTF-8
  bytes of the text. Decoding refuses invalid input and results that aren't valid UTF-8
  (message, text unchanged – no garbage in the document).
- **Vergleichen** (its own submenu, built in instead of the Compare plugin):
  - „Vergleichen“ (Ctrl+Alt+C) compares the current tab with the selected tab of the
    other view (without one: a list of the tabs), „Vergleichen mit …“ with a chosen tab,
    „Mit gespeicherter Version vergleichen“ with the file on disk and „Mit letztem Commit
    vergleichen (git)“ with the version of the last commit (HEAD) – read directly from the
    repository files with gix, no git program is started. Saved and committed versions
    open as read-only tabs that close when the comparison ends.
  - The two documents are shown side by side in the two views, scrolled together.
    Lines: added green, removed red, changed orange, and inside changed lines the changed
    words in a stronger colour; marks (+ / − / pencil) in the gutter; the colours also
    show in the document map. Where one side has lines the other lacks, the other side
    gets a hatched gap of the same height – only drawn, never text – so equal lines stay
    side by side (soft wrapping is off during the comparison and comes back afterwards).
  - A bar above the text shows the summary („x hinzugefügt · y entfernt · z geändert“) and
    buttons for first/previous/next/last difference (like ComparePlus: Ctrl+Alt+Page_Up /
    Alt+Page_Up / Alt+Page_Down / Ctrl+Alt+Page_Down; Ctrl+Alt+D compares with the saved
    version, Ctrl+Alt+G with git), „Abweichung nach links/rechts übernehmen“ (one undo step,
    with the line endings of the target document), „Vergleich aktualisieren“ and „Vergleich
    beenden“ (Ctrl+Alt+X). Navigation and „Übernehmen“ never use a diff of an older text: after
    a change they compare again first. „Übernehmen“ rebuilds the lines and puts the line
    breaks right (taking lines at the end of a file without a final line break never glues
    lines together, removing the last line adds no line break; checked with a table of edge
    cases: first/last line, empty, without EOL, CRLF, mixed endings).
    Options (remembered): ignore whitespace, ignore case, ignore line endings (on by
    default). After a change the comparison runs again by itself (0.6 s later).
  - The diff (similar crate: Patience for lines, Myers for words) runs in a worker thread;
    a new comparison or „Vergleich beenden“ stops the running one at once (also inside the
    computation), and after 4 s a coarser result is shown („zu unterschiedlich …“).
    2 × 100 000 lines (1 000 changed) took
    0.6–1.2 s in a debug build, the window kept answering (longest pause 48–73 ms). Texts over
    100 MB or 2 million lines are refused with a message. The documents' encodings and
    line endings are respected (the buffer holds the real line endings).
  - Comparing never changes text and never marks a document changed; „Vergleich beenden“
    removes every colour, mark and gap – the text of both documents is byte-identical to
    before (checked). Closing one of the compared tabs ends the comparison.
- **MD5, SHA-1, SHA-256, SHA-512** of the selection or the document – over the bytes in the
  document's current encoding and line endings (the whole document as it would be saved,
  with its BOM, so the value matches the saved file) – in a dialog with „Kopieren“; and
  **„Prüfsummen von Dateien …“**: several files through the file chooser portal, hashed in a
  worker thread, the list copyable in the format of `sha256sum`.

### Benutzerdefinierte Sprachen (Notepad++ UDL import)
- **Ansicht → „Benutzerdefinierte Sprachen …“** imports Notepad++ „User Defined
  Language“ files: a whole `userDefineLang.xml` (several languages) or a single UDL file
  of the UDL collection (UDL 2.x). Taken over: keyword groups 1–8 (also „…“ with spaces,
  prefix mode), line comments (anywhere / only at the line start / after spaces) and block
  comments, numbers (prefixes such as `0x`, extra digits, suffixes), operators 1 and 2,
  delimiters 1–8 (open, escape, close, also „end of line“), fold words in code 1 and 2
  (folding at them) and in comments, extensions, „ignore case“, and the styles (colour,
  background, bold, italic, underline).
- Each language becomes a generated GtkSourceView language file plus a small description
  in Kladde++'s user folder (`~/.local/share/kladde/language-specs/`, inside Flatpak the
  app's data folder). It appears in the language list (section „Benutzerdefiniert“), is
  chosen automatically for its extensions (before GtkSourceView's own guess, like
  Notepad++), and its colours are added on top of the colour scheme in use (a generated
  scheme in the cache folder; a colour that would be hard to read on the scheme's
  background is left out, bold/italic stay). The dialog lists the imported languages and
  removes them (after a question; open tabs become plain text).
- Safe reading: an own small XML reader – a DOCTYPE is skipped, no external or custom
  entities are expanded (no file is read, no entity bomb), at most 8 MB, 64 levels and
  400 000 elements; names are cleaned; every word becomes an escaped piece of a regular
  expression (`(?{`, `\Q`, `[`, `|` stay literal); colours must be `RRGGBB`.
- Round 22: the import runs in a **worker thread** with a progress dialog (after 0.3 s)
  and „Abbrechen“ – the window stays usable; reading is linear (1 MiB of `&` or a 340 KiB
  delimiter list take well under a second); files over **2 MB** are refused (also API
  lists). Big keyword lists become several small patterns (prefix trees of at most
  12 000 characters, word boundaries outside) instead of one huge alternation that PCRE2
  refused („regular expression is too large“), so a list of 100 000 words is coloured.
  Every pattern of the generated file is compiled after the import with the same engine
  as GtkSourceView; a language whose patterns fail is not stored and the error is shown.
  Limits: 100 000 words per list, 200 openings of comments/delimiters per kind – anything
  cut is named after the import („… gekürzt“).

### Autovervollständigung and parameter hints (like Notepad++)
- Proposals from the **language** – its functions and keywords – next to the words of the
  document: shipped API lists in Notepad++'s autoCompletion XML format (self-made) for
  **Python, JavaScript, C (also C++ headers), PHP and Shell**; for other languages the
  keywords of the GtkSourceView language file; for imported UDL languages their keyword
  groups. Functions come first, with their signature.
- **Parameter hint (calltip)** at „(“: the signature of the function from the API list,
  the current parameter in `[ ]` (it follows the commas), several overloads with ↑/↓ or
  the arrow buttons („1/2“); Esc or the closing „)“ hides it; **Ctrl+Shift+Space** shows
  it for the call at the cursor.
- **Path completion** (Ctrl+Alt+Space, like Notepad++): the files and folders for the path
  before the cursor (absolute, `~/…` or relative to the file's folder) in a list; Enter
  inserts the rest. Round 22: the folder is read in a worker thread (a network folder that
  does not answer within 3 s gives a note, the window never waits); the name filter comes
  before the limit (in a folder with 80 000 entries the wanted one is still found; at most
  500 000 entries / 2 s are read); links to folders end in „/“.
- Settings (Einstellungen → Allgemein → Autovervollständigung): proposals from n characters
  on, „Wörter im Dokument / Funktionen und Schlüsselwörter der Sprache / beides“, ignore
  case, parameter hints on/off, and **„API-Liste importieren …“** (a Notepad++
  autoCompletion file for the language of the current tab; it is stored in Kladde++'s user
  folder and wins over the shipped list).

### Änderungsverlauf (change history, like Notepad++ 8.4+)
- A narrow bar in the margin shows per line: **orange** changed and not saved, **green**
  changed and saved, **yellow-green** changed after saving and taken back to the saved
  text, **blue** taken back to the text as opened (also with Ctrl+Z after saving).
- The states come from comparing three line lists (as opened, as last saved, now), so
  every way of changing text counts the same: typing, undo/redo, several cursors, column
  mode, replace (also „In Dateien ersetzen“ in a tab), „Übernehmen“ of a comparison,
  macros, MCP. Computed in a worker thread shortly after a change; switched off above
  200 000 lines / 16 MB.
- Round 22: the comparison is exact for scattered changes (lines that occur once on both
  sides are anchors – Patience – and only small pieces between them are compared in
  detail): 5000 changes in 100 000 lines are exactly 5000 marks (before: a 400 ms limit
  marked almost everything after it). When a comparison takes longer than 3 s nothing is
  marked instead of a guess; a big block whose lines are nearly all in another order (e.g.
  reversed) counts as changed. Saving turns orange lines green at once and computes the
  rest in the worker (saving waits for nothing); „Zur nächsten Änderung“ computes old
  states in the worker too.
- Ansicht → „Änderungsverlauf“ shows/hides the bar; Suchen → „Zur nächsten/vorherigen
  Änderung“ jumps between changed blocks (hidden or folded lines are shown);
  „Änderungsverlauf löschen“ makes the current text the new starting point. Opening and
  reloading a file start a new history.

### Zeilen ausblenden (Notepad++ „Hide Lines“)
- **Alt+H** (Ansicht → „Zeilen ausblenden“) hides the selected lines (or the cursor's
  line); the text itself stays and is saved unchanged. An eye symbol in the margin next to
  the block shows it again with one click; „Ausgeblendete Zeilen einblenden“ shows all.
  The session remembers the blocks.
- Hidden lines share the „hidden lines“ of folding: every jump target shows them again
  (search bar – also with plain text search, „Alle finden“ and its results, Gehe zu,
  bookmarks, function list, changes, MCP `goto_line`), a replacement inside them shows
  them, the cursor keys and macros move over them, a column of cursors (Alt+drag, column
  editor) skips them.
- Round 22: hidden text is never changed unseen. Every change of the buffer that would
  touch a hidden block – Entf at the end of the line before it, Rück at the start of the
  line after it, Ctrl+Rück/Ctrl+Entf, a selection over it, several cursors, Alt+↑/↓, lines
  swapped or deleted, typing over a selection – first shows the block again (it is checked
  in the buffer itself, so every command, macro and MCP edit is covered); edits beside the
  block keep it hidden. Lines are always hidden whole.

### Ablenkungsfreier Modus (Notepad++ „Distraction Free“)
- Ansicht → „Ablenkungsfreier Modus“ (**Shift+F11**): full screen without header bar, tab
  bars, status bar, side panel and result panels; the text stands in a centred column
  whose width is set in Einstellungen → Allgemein (40–300 characters, default 90). **Esc**
  in the text or the same command again ends it and puts everything back as it was.
  Round 22: Esc first ends extra cursors, a column selection, the completion or path list
  and a call tip (as everywhere else) – only the next Esc ends the mode; Ctrl+F shows the
  search bar in the mode too.

### Search
- **„In Dateien ersetzen …“** (Suchen menu, and „Ersetzen …“ in the find-in-files dialog,
  like Notepad++ „Replace in Files“): folder, filter (`*.txt;*.md;!*.min.js` – „!“
  excludes), subfolders, hidden files (switch), `.gitignore`, the same options and PCRE2
  engine as the search (groups `\1`, named groups; „Erweitert“ escapes). Safety:
  - Always a **preview** first: every file with its number of matches, each match with
    the line before and after; files and single matches can be switched off. Nothing is
    written before „… Treffer in … Dateien ersetzen“. Round 20: the preview is a
    virtual list (only the visible rows exist; a file's matches appear when it is
    opened, at most 300 per file are listed) – 5000 files × 20 matches stay below
    300 MB for the whole editor (measured: 215 MB); files are sorted by name; removed and
    added line breaks show as „⏎“ (CRLF as one).
  - Each file is written **atomically** (temporary file in the same folder, fsync,
    rename; permissions, owner/group where the system allows, ACLs and other extended
    attributes kept). A file with several **hard links** is written in place (same
    inode, after its backup), so every name sees the new text. Issue #32: this goes
    through the one write path of the person's files, `textio::write_user_file`, like
    saving, „Kopie speichern“, the hex view, export and session/project files: a
    group-writable file of another user (whose owner or group a new file could not
    get) is written in place too and keeps owner and group, and in place the whole new
    content is written to a temporary file first, so a full disk leaves the file intact.
    `tools/check-writes33.py` finds any other function that writes a file directly; it
    must say why it writes Kladde++'s own file (`// write-path(own|remote|new): …`). Round 22: such a file is
    written with the whole new content first and then cut to its length, then synced; the
    new content is kept next to the backup, and „Rückgängig“ recognises a write that
    Kladde++ itself left half done (the entry is still „in Arbeit“ – no „done“ line – and the
    file is the start of the new content, possibly followed by the rest of the old one)
    and puts the old content back. A symbolic link is never
    written through (also not by the undo, which checks that the file is still the same
    inode on the same device). Encoding, BOM and every
    line ending of the file stay as they were (mixed endings too); new line breaks in the
    replacement get the file's ending. A file is only replaced when it can be written back
    byte for byte apart from the change.
  - Round 22: when the replacement takes the **last line break** of files away (e.g.
    `\s+$`, because `\s` matches line breaks too), the preview says so clearly
    („Achtung: N Dateien verlieren ihren letzten Zeilenumbruch …“) and suggests `[ \t]+$`.
  - Skipped and named in the summary: binary files, files over 16 MB, links that point
    out of the folder (links inside are not followed – their target is visited itself),
    FIFOs and devices, read-only files and folders, files that can't be read without loss,
    a replacement the encoding can't hold, and files that changed since the preview (size,
    modification time and SHA-256 – checked again right before the rename).
  - Files open in Kladde++ are replaced in their tab (one undo step, not saved), never on
    disk; a tab changed since the preview is skipped.
  - **Undo of the whole action**: before a file is replaced its old content goes to
    `~/.local/share/kladde/replace-backup/<UTC time>-<counter>/` (inside Flatpak the app's
    data folder; 0700/0600); the list of backups is appended line by line (JSON lines,
    paths as bytes – also names that are no UTF-8) and each entry is written *before*
    its file is changed (if it can't be written, the file is skipped). A file whose
    permissions changed since the preview is skipped. „Letztes Ersetzen in Dateien
    rückgängig machen“ (asks first) restores every file that was not changed again since,
    and names the others. Backups older than 14 days are deleted; left-over temporary
    files of Kladde++ (`.<name>.kladde-<pid>-<n>.tmp` of processes that no longer run) are
    removed at the next replacement.
  - „Abbrechen“ any time (also inside a big file while planning; while writing between
    two files – a file is always old or new, never half; closing the preview stops the
    planning);
    progress bar; the result in the results panel (F4 goes through it), skipped files in a
    message. Not reachable through MCP (no tool, checked by a test).
- Search bar: case, whole word, regular expression, wrap around, mode **"Erweitert"**
  (`\n \r \t \\ \xHH \uHHHH`, also in the replacement; `\0` can't be searched – the field
  shows an error state – and is refused in the replacement),
  match counter, search history (Up/Down in the field),
  replace, replace all, replace in all tabs, and "Alle ersetzen nur in der Auswahl" (the
  selection when the option is switched on; it only applies to *Alle ersetzen*).
- Ctrl+F3 / Ctrl+Shift+F3: the selection or the word at the cursor becomes the search
  text, then the next/previous occurrence (Notepad++ „Auswahl suchen“).
- „Gehe zu“ (Ctrl+G): line (also „Zeile:Spalte“), character position (from 0) or byte
  position in the file (its encoding and line endings).
- **One regular-expression engine everywhere**: the search bar (GtkSourceView), „Alle
  finden“, „In Dateien suchen“ and „Markieren“ all use GLib's GRegex, i.e. PCRE2 – back
  references, lookahead/lookbehind behave the same. Round 20: „Alle ersetzen“ of the
  search bar (also „In Auswahl“ and in all tabs), MCP `replace_all` and „In Dateien
  ersetzen“ use one replacement function: a CRLF counts as ONE line end (`$`, `\s+$`,
  `^\r?\n` never split it – before, `^\r?\n` turned a CRLF file into CR), a line break
  in the search (`\n`, `\r\n` or a literal one) finds every line break, a line break in
  the replacement becomes exactly one line ending of the file, `$1`/`${name}` work besides
  `\1`/`\g<name>`, `$&` and `$0` are the whole match (issue #15, like Notepad++), `$$` is a
  `$`, and it is one undo step. Issue #34: a bulk replacement (and its undo and redo) runs
  without GtkSourceView's search contexts – they looked again after every single change –
  and without the per-change work of the status bar and the side panels; changes at most
  1 024 characters apart go in as blocks of up to 64 K characters that never cover a
  bookmark, a fold, hidden lines, the „In Auswahl“ range or style markings. In a document of
  more than 2 million characters the plan is made in a worker thread and the text changes
  piece by piece (the window keeps answering; progress in the search bar, a message with
  „Abbrechen“ – a cancel leaves the text as it was; the document is held meanwhile). The
  search bar counts its matches in a worker thread with the same engine. Measured on
  50 MB with 783 726 lines (checkopt build): 8 080 replacements 0.37 s, 783 726 regex
  replacements 1.9 s, each undo below 2 s, the longest pause of the window 62 ms. Issue #33: the single „Ersetzen“ (also as a macro step)
  uses the same engine – before, it put `$1` or `$&` in literally. With folded or hidden lines the search bar
  finds inside them too (and shows them). Option **„. findet Zeilenumbruch“**
  (search options menu, find-in-files dialog, mark dialog; recorded in macros).
- **Find all** in the current document or in all tabs, and **find in files**
  (Ctrl+Shift+F): folder, file filter (`*.rs *.txt`), subfolders, case, whole word,
  normal/extended/regular expression, „. findet Zeilenumbruch“, `.gitignore`; hidden and binary files and files over
  16 MB are skipped. Both run in a worker thread, can be cancelled (also inside a big
  file) and a new search cancels the running one. Lines and columns are counted
  incrementally (a 10 MB one-line JSON is one pass); very long lines are shown as an
  excerpt around the match. At most 20 000 matches over all files/documents. Results
  appear in a list view (only visible rows are widgets) below the editor; F4 / Shift+F4
  go through them and put the focus back into the text.

### Everyday things of Notepad++ (Paket F)
- **Links** (Einstellungen → Editor → „Links anklickbar“, on by default): web addresses
  (`http://`, `https://`, `ftp://`, `mailto:`, `file://`) are underlined (the whole document
  up to 2 MB, else the visible part); **Ctrl+click** or a **double click** opens them through
  the desktop's OpenURI portal (`gtk::UriLauncher`) – only http, https, mailto and ftp; a
  `file://` address opens the file in Kladde++ (with the usual opening limits); every other
  scheme (`javascript:`, `smb://`, `data:` …) is refused with a note. Nothing is ever run.
  Trailing punctuation („.“, „,“, a „)“ without its „(“) is not part of the link. Ctrl+click
  on a link opens it instead of adding a cursor there.
- **Bearbeiten → Bei Auswahl** (also in the context menu of the text): „Datei öffnen“
  (the path in the selection or under the cursor – `~/…`, absolute, `file://…` or relative
  to the document's folder; „name:12“ finds „name“), „Enthaltenden Ordner öffnen“ (the
  folder of that path, else of the document, in the file manager through the portal),
  „Im Internet suchen“ (the selection or the word at the cursor, URL-encoded; search
  engine in Einstellungen → Dateien: DuckDuckGo (default), Google, Bing, Wikipedia,
  Startpage or an own `https://…%s…` address).
- **„In Auswahl“** (options of the search bar, like Notepad++): Weitersuchen,
  Rückwärtssuchen (both wrap inside the range), the match count („2 von 5 in der
  Auswahl“), „Alle finden“ (current document), Markieren (style marks and the Mark
  dialog) and „Alle ersetzen“ stay inside the range that was selected when the option was
  switched on; the range keeps a light grey background (marks that move with edits) while
  the option is on, also while matches inside it are selected.
- **Sicherung beim Speichern** (Einstellungen → Dateien; **off** by default, like
  Notepad++): „Einfach“ writes `datei.bak` next to the file (when its folder is not
  writable: below the backup folder, path mirrored), „Ausführlich“ writes
  `datei.YYYY-MM-DD_HHMMSS.bak` into the backup folder (default
  `~/.local/share/kladde/backup`, inside Flatpak the app's data folder) with the path of the
  file mirrored below it. The copy of the file as it is on disk is written **before** the
  file is overwritten (atomically, mode 0600); when that fails, Kladde++ asks („Ohne
  Sicherung speichern“ / „Abbrechen“) instead of going on. Verbose copies are cleaned up
  by number per file (default 10) and age (default 30 days, 0: never) – only files that
  match Kladde++'s own pattern in the mirrored folder of that file.
- **Sortieren** (Bearbeiten → Zeilen): besides lexicographic (with/without case), by
  number and by length now also **by locale** (g_utf8_collate – „Äpfel“ next to „apfel“),
  **as integers**, **as decimals with comma** and **with dot** (the other sign is a
  thousands separator), each ascending and descending; lines without a number stay last.
  With a **rectangular selection** the text of the selected columns is the key and the
  whole lines move. Mixed line endings stay (every line keeps its own), one undo step.
- **Preferences** (new page „Dateien“ and the group „Bearbeiten (wie Notepad++)“ on the
  editor page): new document (line ending, encoding, language), the folder of the
  open/save dialogs (follows the current document / fixed / last used), length (0–30) and
  look (name / full path) of „Zuletzt geöffnet“, **additional word characters** (they
  count for the double click, Ctrl+←/→ with and without Shift, smart highlighting and
  „nur ganze Wörter“ in every search), **cursor width** (1–4 px; GTK draws the cursor as a
  ratio of the line height, so it is set from the font size), **scrolling beyond the end**
  of the file, **further edge lines** (a list of columns besides the margin line, drawn
  while the margin line is shown), **smart highlighting** on/off with „Groß-/Kleinschreibung
  beachten“ and „nur ganze Wörter“.
- **Datei**: „Kopie speichern unter …“ (the tab keeps its file and its „changed“ state),
  „Alle zuletzt geöffneten Dateien öffnen“, „Datei umbenennen …“ and „In den Papierkorb
  verschieben …“; **Makro → Mitgeliefert**: „Leerraum am Zeilenende entfernen und
  speichern“.
- **Bearbeiten**: „Auswahl beginnen/beenden“ and „Spaltenauswahl beginnen/beenden“ (the
  first call remembers the cursor, the second selects up to the cursor – as a rectangle
  between the two visual columns), „Letzte Mehrfachauswahl zurücknehmen“, „Leerzeichen
  am Zeilenanfang in Tabs“ / „… in Tabs (alle)“, Einrücken/Ausrücken; **Ansicht**: „Ebene
  einklappen/ausklappen“ 1–8 and „Zu Tab“ 1–8 / „Letzter Tab“.
- Every new command is in the command table (palette, shortcut overview, own keys in
  Einstellungen → Tastenkürzel), in the main menu and – made of the same menu objects –
  in the classic menu bar, and translated (German/English).

### Spelling, tags, results, function list, export, symbols, clipboard (Paket G)
- **Rechtschreibprüfung** with **libspelling** (the spell checker made for GtkSourceView 5;
  dictionaries through enchant – hunspell/nuspell): Ansicht → „Rechtschreibprüfung“ per
  document, Einstellungen → Editor → „Rechtschreibprüfung für neue Dokumente“ (off by
  default) and the language (system language or any dictionary enchant offers). In code
  only comments and strings are checked (libspelling leaves out the text GtkSourceView
  marks with the context class „no-spell-check“). A right click shows suggestions, „Zum
  Wörterbuch hinzufügen“ and „Ignorieren“ (libspelling's menu and actions; the word under
  the pointer counts); **Shift+F7** „Nächster Rechtschreibfehler“. Checking runs in small
  steps while the window is idle – 100 000 lines checked: longest pause 105 ms. The text is
  never changed without the person picking a suggestion. libspelling is loaded when Kladde++
  runs (`libspelling-1.so.2`); the Flatpak builds it (0.4.10) as a module of its own;
  without it every spelling command says „Die Rechtschreibprüfung braucht libspelling …“.
- **XML/HTML tags** (like Notepad++ and XML Tools): „XML/HTML-Tags automatisch schließen“
  (off by default, like Notepad++) inserts `</name>` after a TYPED `>` (a key or an input
  method, also at several cursors) of an opening tag in markup – never for a `>` that comes
  by pasting, the clipboard history, undo/redo, replacing, MCP or a macro; not for HTML
  void elements (`<br>`, `<img>` …), `/>`, and not inside comments, CDATA, `<?…?>`, `<!…>`,
  attribute values or the content of script/style/textarea/title; with several cursors
  every cursor gets its tag and stays before it. The opening and
  closing tag around the cursor light up (only the names, or the whole tags with „… mit
  Attributen“); „Zum passenden Tag springen“ and „Tag-Inhalt auswählen“ (once more: the
  whole element). Comments, CDATA and quoted `>` are skipped; HTML names are compared
  without case, XML names with case. Matching is linear (546 KB of hostile tags: ~70 ms)
  and stops after 0.15 s with a note (the highlighting after 0.04 s).
- **Suchergebnis-Fenster** like Notepad++: every search („Alle finden“, „In Dateien
  suchen“, the report of „In Dateien ersetzen“) stays as a group with a header (pattern,
  mode and options, number of matches and files); older searches fold; searches and files
  fold/unfold with a click on their header. Menu (button and right click): Zeilen kopieren
  (each line once), Pfade kopieren, Alles markieren, Alles einklappen/aufklappen, In
  Ergebnissen suchen (a filter field), Zeilenumbruch, Nur aktuelle Suche behalten, Leeren.
  The match is highlighted; **F4/Shift+F4** go through the matches of all searches (a
  folded one opens). Up to 100 000 matches per search and 200 000 kept (the oldest searches
  go first – before a new search begins, so never more are kept, not even for a moment);
  the list is virtual and the row text is made when a row is shown – 100 000 matches:
  +49 MB; they are added in steps of 5000 (longest pause 15–35 ms).
- **Funktionsliste**: a tree class/namespace/impl → method (by braces, indentation or
  heading level), a filter field (a flat list of the matches), sorting (order in the file
  / alphabetical), a click jumps, the selection follows the cursor. Parsers for 26+
  languages: Rust, Python, JavaScript/TypeScript, Go, Java, C#, Kotlin, Scala, Groovy,
  Vala, Dart, D, C, C++, Objective-C, Swift, PHP, Ruby, Perl, Lua, SQL, PowerShell,
  Bash/Shell, INI/desktop/TOML/systemd, Markdown headings, Makefile, CSS, YAML keys, JSON
  keys, XML/HTML outline (with `id`), R, Haskell, Pascal, Fortran. They run in a worker
  thread 0.5 s after the last change, with a 2 s time limit and at most 5000 entries (a
  note says when the list is incomplete).
- **Export** (like NppExport): Datei → Exportieren → „Als HTML exportieren …“ / „Als RTF
  exportieren …“, Bearbeiten → „Als HTML kopieren“ / „Als RTF kopieren“ (the selection or
  the whole document; the clipboard gets `text/html` or `text/rtf` plus plain text). The
  colours, bold, italic and underline come from the syntax highlighting of the colour
  scheme in use, font and size from the settings, line numbers optional (Einstellungen →
  Editor). HTML is UTF-8 and escaped; RTF writes every non-ASCII character as `\uN?`
  (UTF-16); LF, CRLF and CR alone are line breaks. The colours come from a GtkSourceView
  buffer of the export's own, without a view (round 28): the lines go in step by step in
  time slices of ~8 ms, each step's colour marks are read and taken away again – the
  document itself is never highlighted for the export (10 MB of Rust: +104 MB while the
  export runs, longest pause 68 ms; before +340 MB that stayed). Round 30: the colour
  buffer always starts at the document's start – „Als … kopieren“ of a selection in the
  middle of a block comment, a raw string, a heredoc or a CDATA section gets the colours
  of the screen (only the selection is put out); lines over 20 000 characters go into it
  in pieces of at most 20 000 characters that never cut a word (before they were left
  out and the lines after them got wrong colours). The styles are numbered once, and a
  worker thread writes the pieces at once (a toast with the progress and „Abbrechen“
  after 0.3 s). A local file is written through Kladde++'s one safe way of writing
  (round 30): a temporary file without a name (O_TMPFILE; a hidden name where the file
  system can't) that is renamed over the target only when it is complete – a cancel or
  a crash leaves the old file, or no file at all; a link is followed to its target and
  the permissions stay (remote folders: GIO's atomic replace);
  the source file and files open in Kladde++ are refused as the target; the save dialog
  never proposes the source's own name („seite.html“ → „seite.export.html“); documents
  over 20 million characters ask first: with colours (much memory for a while) or without. „Als … kopieren“ takes at most 20 million
  characters.
- **Nicht druckbare Zeichen** (Ansicht → Symbol anzeigen, a submenu with spaces/tabs, line
  endings and the wrap symbol): C0/C1 control characters (NUL, SOH, ESC …, NEL), DEL, SHY,
  ZWSP/ZWNJ/ZWJ, LRM/RLM/ALM, the bidi controls (LRE … RLO, LRI … PDI), WJ, BOM, LS/PS are
  drawn as boxed abbreviations in Kladde++'s own drawing layer (per view – also the second
  view – with wrapping and folding; logical units, sharp on HiDPI). Only the part of a
  line that is on screen is looked at; at most 400 symbols per line and 5000 in all – the
  direction characters are drawn always. A file that contains embedding, override or
  isolate characters (LRE … RLO, LRI … PDI; LRM/RLM/ALM alone are normal in right-to-left
  text) gets a warning banner of its own („Trojan Source“, with the count and the first
  line – CR-only line ends counted too) that stays next to notices about encoding or line
  endings; pasting or typing such a character brings it too.
- **Zwischenablage-Verlauf** (Bearbeiten → Zwischenablage-Verlauf; a page of the sidebar):
  the last 30 texts copied or cut in Kladde++ (noted where they are copied – Kladde++ never
  reads its own clipboard back). The text of another program only when „Zwischenablage-
  Verlauf: Kopien anderer Programme übernehmen“ is on (Einstellungen, off by default), and
  then only when Kladde++ gets the focus (Wayland gives it only then). Before reading, the
  offered formats are looked at: content a password manager marks as secret
  (`x-kde-passwordManagerHint` and similar markers) is never read; the text is read as a
  stream and dropped after 1 MB. A double click (Enter) inserts it at the cursor; entries
  can be removed one by one or all. Kept only in memory – never in the session or a file.

### Languages, styles, hex, JSON, projects, context menu, printing, debug info (Paket H)
- **Benutzerdefinierte Sprache definieren** (Sprache menu, like Notepad++'s „User Defined
  Language“ dialog): make, rename and remove languages and export them as Notepad++ XML
  (UDL 2.1 – the format the import reads; an export reads back unchanged). Pages as in
  Notepad++: „Ordner & Standard“ (name, file extensions, case, fold words in code 1/2
  and in comments), „Schlüsselwörter“ 1–8 (with prefix mode), „Kommentare & Zahlen“ (line
  comments and where they may stand, block comments, number prefixes, further
  characters, suffixes, ranges), „Operatoren & Begrenzer“ (two operator lists, 8
  delimiter pairs with escape; an empty end is the end of the line), „Stile“ (colour,
  background, bold, italic, underline per style). Every change is checked (at most
  100 000 words; the regular expressions of the generated GtkSourceView language must be
  valid – a message says what is wrong, nothing is written then) and written 0.4 s later
  into Kladde++'s language folder; „Vorschau“ shows it in the current tab at once. Languages
  imported before Paket H keep their keywords (in list 1), comments, colours, extensions
  and fold words – their full definition was not kept by the import then.
- **Stil-Konfigurator** (like Notepad++'s „Style Configurator“): a colour scheme and a
  language chosen in the header; for a language ALL its style classes (the ones of its
  GtkSourceView language file), for „Globale Stile“ Standard, selection, current line and
  its number, line numbers and fold margin, edge line, space symbols, indent guides,
  brackets (matching and without partner), search matches, smart highlight, the search
  mark, style marks 1–5, bookmarks, the four colours of the change history, the
  comparison colours and the general kinds (comment, keyword … for all languages). Per
  style: foreground, background, bold, italic, underline, size (GtkSourceView's „scale“ –
  a font family per style is not possible in GtkSourceView schemes). „Globale
  Vordergrund-/Hintergrundfarbe verwenden“, „Als eigenes Schema kopieren“ (a scheme of
  its own, chosen at once), „Zurücksetzen“, further file extensions per language (they win
  over GtkSourceView's guess). Stored as GtkSourceView scheme XML in Kladde++'s data folder;
  light and dark schemes stay separate. Smart highlight, the search mark, bookmarks, the
  change history and the indent guides now take their colours from the scheme
  (`kladde:smart`, `kladde:find-mark`, `kladde:bookmark`, `kladde:change-*`,
  `kladde:guides`).
- **Hex-Ansicht** (Ansicht menu, like the HEX-Editor plugin): a window with offset |
  bytes | ASCII, 8/16/32 bytes per row, a virtual list (a 100 MB file: +100 MB, rows made
  only while visible). Hex digits overwrite the byte at the cursor, Einfg/Entf (and the
  buttons) insert and delete, „Gehe zu Offset“ (decimal, `0x…`, `…h`), searching a byte
  sequence („de ad be ef“ or "Text"). For a document the bytes are its text in its
  encoding; the text cursor follows the byte cursor; „Übernehmen“ puts edited bytes back
  only when they are valid text in that encoding (one undo step). A binary file gets „Als
  Hex öffnen“ in the question when it is opened (besides „Als Text öffnen“): its own bytes,
  saved exactly (with the backup and the checks of saving) – a round trip is
  byte-identical. Round 31: one hex window per document or file (a second call shows
  it); a change of the document marks the window as old (a banner with „Neu einlesen“)
  and „Übernehmen“ then asks (Neu einlesen / Trotzdem übernehmen – the whole text /
  Abbrechen); „Übernehmen“ replaces only the changed characters (bookmarks and marks
  elsewhere stay; 100 MB: 1 ms) and takes over an inserted or removed byte order mark;
  the character of a byte comes from an index (checkpoints every 64 KB – a cursor move at
  the end of 100 MB: 1 ms, before 0.5 s); undo and redo of the window's own changes
  (Strg+Z, Strg+Umschalt+Z, two buttons) until „Übernehmen“/„Speichern“. Saving a file
  checks like saving a document: changed on disk (Neu einlesen / Überschreiben /
  Abbrechen), gone (Neu anlegen / Abbrechen), another file at its name – a link put
  there (Neu einlesen / Abbrechen), the file saved anew by another program (a new
  inode: Neu einlesen / Überschreiben / Abbrechen); a write-protected file gets a clear
  message; the backup of saving (when it fails: „Ohne Sicherung speichern“ / Abbrechen);
  the bytes through GIO's replace with the file's permissions and extended attributes,
  like a document – a file with several hard links is written in place (same inode,
  every name sees the new bytes). A file is read and saved in the background, with the
  time limit of saving (Korrekturrunde M). Unsaved bytes of a file have no emergency
  copy (the window says so); closing the window, its tab or Kladde++ asks for them.
- **JSON-Baum** (Ansicht menu, a page of the sidebar, like the JSON Viewer plugin): objects,
  arrays and values with a type symbol ({} [] "" # ✓ ∅), a click jumps to the value, a
  filter over keys and values, „Pfad kopieren“ (JSONPath, `$.a.b[2]['x y']`). Read 0.5 s
  after a change in a worker thread with limits (200 000 nodes, depth 200 – deeper values
  are read over without recursion –, 2 s); invalid JSON shows line, column and why. For
  documents in the language JSON or with the extension .json.
- **Projekt 1–3** (Ansicht menu, pages of the sidebar, like Notepad++'s Project Panels):
  workspaces with projects, virtual folders and files; Notepad++ .workspace XML is read and
  written (file names relative to the workspace file; „\“ of Windows accepted); add
  projects, virtual folders, the current document, files, whole folders of the file system
  (at most 5000 entries, hidden ones left out); rename projects and folders (only in the
  project), remove entries, drag rows onto a folder, drop files and folders from the file
  manager; a double click opens a file. The workspace of each panel is opened again at
  the next start; written only when the person saves (her file). Round 31: a workspace is
  read and parsed in a worker thread (7 MB: the window never waits); „Neuer
  Arbeitsbereich“ and „Arbeitsbereich öffnen …“ ask before unsaved changes go
  (Speichern / Verwerfen / Abbrechen); quitting saves a changed workspace that has a file
  (like Notepad++) and asks about one without a file. A file name that is no UTF-8 is
  kept as a `file://` address with its bytes percent-coded (Kladde++ reads it back
  exactly; Notepad++ can't open such an entry – a toast says so when saving).
- **Kontextmenü anpassen** (Einstellungen → Kontextmenü, like contextMenu.xml): the
  entries of the text's context menu – commands of the command table, saved macros, saved
  commands of „Ausführen“ (offered and shown only while Ausführen is on, and then through
  Ausführen's own action with its checks), separators, submenus (3 levels, 300 entries);
  order up/down, remove, „Zurücksetzen“ (Kladde++'s own menu). Commands that switch
  Ausführen or the AI interface are never offered.
- **Debug-Info** (Hilfe/? menu): Kladde++, GTK, libadwaita, GtkSourceView and libspelling (file
  and number of dictionaries), the Flatpak runtime and the sandbox's permissions (folders
  only as „<Ordner>“), whether „Ausführen“ may start programs, Kladde++'s folders (home as
  „~“), the instance and the options in use, the number of open tabs – nothing of
  documents or the session; „Kopieren“. Round 31: of the permissions only fixed tokens
  are shown (home, host, xdg-documents …, network, wayland …, with „!“ and „:ro“);
  every folder, subfolder of a token (`xdg-documents/<Ordner>`), persistent folder or
  other value as „<Ordner>“; the user name and the computer name never appear (also in
  paths outside the home folder: „<Benutzer>“, „<Rechner>“).
- Tests: the modules' own unit tests (ctxmenu, debuginfo, printing, jsontree, projects,
  hexview) and `audit29` (UDL export round trip, checks, renaming; the scheme XML),
  `ROUND29_<part>` (menus, udl, styles, hex, hexbig, json, projects, ctxmenu, print, debug).
- Limits: drag and drop in the project panels and the clicks into the hex rows were not
  driven by the checks (no pointer in the headless runs; moving and the byte positions are
  checked through the same functions). Printing itself was not run (the print dialog waits
  for a person); the settings are checked on GtkSourceView's compositor. A font family per
  style is not possible (GtkSourceView schemes); the editor font is used.

### Classic menu bar, help, translations, accessibility (round 21)
- **Klassische Menüleiste** (Einstellungen → Darstellung, off by default; also in the
  menu Einstellungen and the command palette): a menu bar below the header bar like in
  Notepad++ – Datei, Bearbeiten (with Zeilen and Mehrfachauswahl), Suchen, Ansicht,
  Kodierung, Sprache, Einstellungen, Werkzeuge, Vergleichen, Makro, Ausführen, Fenster, ?.
  It is made of the **same menu objects** as the main menu (no second menu structure;
  checked: both offer exactly the same commands) and shows the keys next to the entries.
  **Alt+letter** opens a menu (German: D B S A K P E W V M N F ?, English: F E S V N L T O
  P M R W ? – no letter is a shortcut of Kladde++, so Alt+digits, Alt+arrows and Alt+drag
  keep their meaning), **F10** opens the first menu while the bar is shown (otherwise F10
  opens the main menu, as in GNOME). Switching it on or off works at once; the main menu
  stays; full screen and the distraction free mode hide it.
- **Hilfe** („?“ → Hilfe; **F1** in the GNOME profile): a built-in help with pages for getting started,
  keyboard shortcuts (with buttons for the shortcut window of the Notepad++ and of the
  GNOME profile – both built from the action table; round 23: exactly the keys that work –
  „Beenden“ Strg+Q in the GNOME profile, „Ausführen“ only while it is switched on, the keys
  of saved commands and macros; a check compares it with the real accelerators of both
  profiles; issue #31: the page says that **F1 differs by profile** – „Über Kladde++“ in the
  Notepad++ profile, as in Notepad++, the help in the GNOME profile, as in GNOME
  applications), column mode and several cursors,
  comparing, replacing in files, „Ausführen“ (safety rules) and the MCP interface.
- **Translations**: every visible text of the program is marked in the source
  (`crate::i18n::t("…")`, `crate::tr!("…", …)` for format strings; menu entries, the
  action table and a few tables are translated where they are shown). `tools/i18n_extract.py`
  writes `po/POTFILES`, `po/kladde.pot` and merges into every `po/<lang>.po` of `po/LINGUAS`;
  `tools/check-po.sh` fails on any missing, fuzzy or wrongly formatted entry (placeholders,
  mnemonics). The Flatpak installs `kladde.mo` for every language; a development build
  reads the .po files built into the program, so no system locale is needed. A check in
  English (`ROUND21EN`) opens the main window, all menus, the preferences and 13 dialogs
  and finds no German text left. Round 23: a static check, `tools/i18n_untranslated.py`
  (also a unit test), finds every literal in the source that looks German or stands where
  text is shown (labels, titles, tooltips, toasts, dialogs, accessible names, banner
  buttons …) and is not marked; known non-texts are listed in `tools/i18n_allow.txt`.
  Before round 23 it found 20 (among them „Gehe zu“, the banner buttons, accessible names);
  now none. The extractor and the check read a file up to its test MODULE (a single
  `#[cfg(test)]` item no longer hides the rest of the file).
- **Accessibility**: every button that shows only an icon gets its tooltip as accessible
  name (also in dialogs, when they open), so a screen reader names it; checked for the main
  window, the preferences, the help and the UDL dialog. Question dialogs have a default
  (Enter) and a close answer (Esc); the help puts the keyboard focus into its list.
- **HiDPI**: checked at scale 2 (`tools/check-hidpi21.sh`: a 2800×1800 virtual monitor of the
  headless compositor switched to scale 2) – Kladde++'s own drawing (indentation guides,
  line end and wrap symbols, comparison gaps, extra cursors) is drawn in logical units and
  stays sharp; the picture mode then saves the window in device pixels.
- **Start time** (`tools/measure-startup.sh`, from main() to the first drawn frame, inside
  the isolated environment, picture mode without session): median about 340 ms for the
  debug and the release build (5 runs each, 319–389 ms) – most of it is GTK, fonts and the
  first frame.
- Builds (debug, release, tests) have no compiler warnings.

### Look and keys
- **Settings per language** (Preferences → „Sprachen“, like Notepad++ Language → Tab
  Settings): tab width, spaces instead of tabs, auto indent, right margin and own comment
  characters (line, block) per language; without own values the global ones apply. A
  search field filters the list; a change applies at once to the open tabs of that
  language.
- **.editorconfig** (on by default, can be switched off): indent_style, indent_size,
  tab_width, end_of_line (round 23: only for a new or empty file – an existing file keeps
  the line ending of its content; when it differs, the status bar shows „.editorconfig:
  crlf“ with a button „Umwandeln“, which converts all line endings in one undo step;
  before, an LF file got CRLF for new lines and became mixed), charset (only for a
  file that is still empty), and – only when saving and only when switched on („Beim
  Speichern anwenden“, **off by default** since round 21) – trim_trailing_whitespace and
  insert_final_newline: only for documents with changes, never for Markdown (two spaces
  are a line break there), as small edits (cursor, bookmarks and folds stay), with the
  document's own line ending, after every question of saving (a cancelled save changes
  nothing), and with the rules of the target folder for „Speichern unter“. The status bar
  shows „.editorconfig“ while rules apply (the rules and files in its tooltip). Limits
  (round 21; a 90 KB file of `{1..1000}` ran 25 s and grew the memory): number ranges are
  checked as numbers, never written out; a file has at most 64 KB („.editorconfig
  ignoriert“ otherwise, shown once) and 1000 sections, a pattern 4096 characters and a
  size limit, parsing stops after 0.5 s; parsed files are kept per size and modification
  time. Round 23 (30 folders with a 63 KB file each took 18 s and 1 GB): one search – all
  folders together – has at most 300 ms, 500 translated patterns and about 24 MB; the
  nearest files come first, what is left out is named („Suche nach .editorconfig …
  abgebrochen“); the search ends by itself (no worker thread runs on after a time-out);
  the cache of parsed files is limited to 16 MB (oldest first out); „Speichern unter“
  reads the rules of the new folder in a worker thread. Measured: 30 × 63 KB in well under
  a second, +19 MB. The files are read from
  the file's folder up to `root = true` (globs `*`, `**`, `?`, `[…]`, `{a,b}`, `{1..3}`;
  `unset`), again after „Speichern unter“. Order: global → language → .editorconfig. The
  status bar shows where the indentation comes from („Leerzeichen: 4 · Python“ /
  „· .editorconfig“, the files in the tooltip). The indentation menu of the status bar
  changes the global values.
- **Indentation guides** (Ansicht → „Einrückungshilfslinien“, on by default like Notepad++):
  dotted lines at every indentation step, drawn on Kladde++'s own layer; an empty line keeps
  the guides of its block; a wrapped line has them only in its first row; folded lines
  have none; each view (also the clone) draws its own; colour from the scheme
  („draw-spaces“). **Line endings** as small symbols (CR LF / LF / CR / PS) on their own
  switch („Zeilenenden anzeigen“), separate from spaces and tabs; a **wrap symbol** ↩ at the
  end of each row a wrapped line continues after („Umbruchsymbol anzeigen“).
- **„Stil-Konfigurator …“** (Paket H; Einstellungen and Ansicht menu; before „Farbschema
  anpassen“ – see „Paket H“ below for what it does now). Originally, for the scheme in
  use – Standard, Kommentar, Schlüsselwort, Zeichenkette, Zahl, Operator, Typ, Funktion,
  Präprozessor, Auswahl, Aktuelle Zeile, Zeilennummern, Klammer-Hervorhebung, Suchtreffer,
  Stil-Markierung 1–5 and the comparison colours – own foreground and background colour
  and bold/italic/underline („wie im Schema“, ja, nein). Every change shows at once in a
  preview and in all tabs; „Abbrechen“ goes back, „Zurücksetzen“ removes the
  customisation. It is stored as a GtkSourceView scheme „<Name> (angepasst)“ in
  `~/.local/share/kladde/styles/` (inside Flatpak the app's data folder) with
  `parent-scheme` = the original, so only the changed styles are in it. Light and dark
  schemes (Kladde++ Klassisch hell/dunkel, or the chosen one) are customised separately – the
  one the tabs show now. „Notepad++-Theme importieren …“ converts a stylers.model.xml or
  theme file with Kladde++'s converter into a scheme of the person and selects it.
- **Key mapper** (Preferences → „Tastenkürzel“): every command of the command table, the
  saved macros and the saved „Ausführen“ commands with a search field. A key is set by
  pressing it; a conflict shows at once („Schon vergeben für …“) with „Dem anderen Befehl
  wegnehmen“; reserved keys are refused (clipboard and undo keys, the tab bar's
  Ctrl+Page/Tab keys, Alt+digit, Ctrl+Q, F10, the rectangle keys …). Own keys are a layer
  over the chosen profile (Notepad++ or GNOME) – „Zurücksetzen“ gives back the profile's
  key, „Kein Kürzel“ removes one; export/import as a JSON file (unknown commands, reserved
  and doubled keys are left out with a message). The layer applies everywhere: window
  keys, editing keys, menu labels, the shortcuts window, the macro recorder. A
  settings.json edited by hand can't create doubled keys (they are dropped at start with
  a message). The duplicate-key test covers the own layer, commands and macros.
- Code colours: "Kladde++ Klassisch" light/dark from the Notepad++ default themes plus 97
  themes shipped with the app (22 from Notepad++ `PowerEditor/installer/themes`, 75 from
  nppThemes), in their own sections of the colour scheme list. The converter maps the
  C++, Rust, Python, HTML/XML and CSS lexers of the themes; other languages use the
  generic colours of a theme.
- Keyboard shortcut profile **Notepad++** (default, after `PowerEditor/src/Parameters.cpp`)
  or **GNOME** (Preferences → Allgemein). Notepad++ profile e.g. Ctrl+Q comment, Ctrl+K /
  Ctrl+Shift+K comment/uncomment, Ctrl+Shift+Q block comment, Ctrl+G go to line, Ctrl+I
  split lines, Ctrl+L cut line, Ctrl+T swap lines, Ctrl+Shift+↑/↓ move lines, Ctrl+Alt+S
  save as, Ctrl+Shift+S save all, Ctrl+R reload, Ctrl+B matching bracket, Ctrl+Y redo,
  Alt+U proper case, Ctrl+Shift+F find in files, F4 next result, F8 switch view, Ctrl+M „Markieren …“.
  - Editing shortcuts only act while the text view has the focus (a capture-phase
    controller on each text view); window-wide ones (open, save, find …) are paused while
    a dialog is open.
  - In the GNOME profile Alt+1…9/Alt+0 switch tabs (AdwTabView); the Notepad++ profile uses
    them for folding. A test makes sure no profile uses a key twice or a key of the tab bar.
  - AdwTabView's Ctrl+Home/End (first/last tab) are switched off: they move to the start
    and end of the text.
  - Ctrl+Shift+U (upper case): IBus uses this key for Unicode input. Under GNOME on
    Wayland it can take the key before Kladde++ sees it. The GNOME profile therefore also
    has **Ctrl+Alt+U** for UPPER CASE; the Notepad++ profile keeps Notepad++'s keys
    (Ctrl+Alt+U = Satzanfang) – there free the key with `gsettings set
    org.freedesktop.ibus.panel.emoji unicode-hotkey "[]"` or use the menu/palette.
  - Shortcuts window (`adw::ShortcutsDialog`) and **command palette** (Notepad++ profile
    Ctrl+Alt+P – Ctrl+Shift+P plays the macro there; GNOME profile Ctrl+Shift+P; fuzzy
    search; arrow keys select while typing keeps filtering; commands that can't run now
    are dimmed) are built from the real actions.
- Command palette: also lists the open tabs (name and folder) – typing a file name and
  Enter switches to it.
- Notepad++ keys of the new commands: Ctrl+M Markieren, Ctrl+F3 / Ctrl+Shift+F3, Ctrl+Alt+B
  between brackets, Ctrl+Alt+I invert case, Ctrl+Alt+U Satzanfang, Ctrl+Alt+Shift+U
  Satzanfang (Rest unverändert, Notepad++ "blend"). Random case has no key (Ctrl+Alt+R is
  "text direction RTL" in Notepad++ and stays free). The tools, bookmark line commands,
  monitoring and the summary have no key, as in Notepad++.
- Commands that don't apply are greyed out (undo/redo, save without changes, copy path
  without a file, reload, print, reopen closed tab …).
- Accessibility: a tab shows changes with an indicator icon (with tooltip) instead of a
  "•" in its name; each tab page and text view has an accessible label with the file name.
  A click on that indicator saves the tab's document like „Speichern“ (also a tab that is
  not selected, and the clone's tab; a new document: „Speichern unter“) – issue #86; the
  indicator of a file that could not be read is not clickable.

### Ausführen (Notepad++ „Ausführen“ plus the essentials of NppExec) – off by default
Switched on in Preferences → Ausführen (see **Security** below). Then:
- **„Ausführen …“ (F5 in the Notepad++ profile)**: a command line with history (last 30)
  and the variables `$(FULL_CURRENT_PATH)`, `$(CURRENT_DIRECTORY)`, `$(FILE_NAME)`,
  `$(NAME_PART)`, `$(EXT_PART)` (with the dot), `$(CURRENT_WORD)`, `$(CURRENT_LINE)`,
  `$(CURRENT_COLUMN)` (click one to insert it; the dialog shows their current values).
  `$(NPP_DIRECTORY)` doesn't exist. The command runs with `sh -c` in the file's folder (the
  home folder for unsaved documents).
- **Saved commands**: name, command, optional shortcut (checked against every key of the
  profile, the editor's fixed keys and the other commands; without Ctrl/Alt/Super only
  F1–F12); they appear in the Ausführen menu; „Gespeicherte Befehle verwalten …“ changes or
  deletes them. With unsaved changes Kladde++ asks first: Speichern / Trotzdem ausführen /
  Abbrechen.
- **Output panel** below the tabs (like the NppExec console): stdout and stderr (red) live,
  exit code or signal and the time, „Stoppen“ (ends the whole process group – on the host
  too), „Ausgabe leeren“; at most 5 MB, then cut off with one notice (the command keeps
  running). Lines like `datei:zeile[:spalte]` (gcc, grep -n, rustc `-->`, Python `File "…",
  line n`) are underlined; a click opens the file there (relative to the command's folder).
- Closing Kladde++ while a command runs asks („Stoppen und beenden“) and stops it with
  everything it started; the end of the program (also SIGTERM) stops it as well.
- **„Im Terminal öffnen“**: the default terminal (`xdg-terminal-exec`, else Console `kgx`,
  Ptyxis, GNOME Terminal, `x-terminal-emulator`) in the file's folder. Directly and on the
  host alike it starts as a plain `sh -c` in its own process group – never through the
  watcher of „Ausführen“ (round 17: outside Flatpak it used to, and the watcher ended it
  at once).
- **„Im Browser öffnen“** (Datei menu and tab menu – works without „Ausführen“): an
  http(s) address at the cursor in the browser, otherwise the file with its default
  program (an HTML file: the browser), through the desktop portal.

### An Agent übergeben (issue #71) – a local coding agent for the current file
A button next to the search (only when there is an entry): every agent found plus the own
command (Preferences → Ausführen → „An Agent übergeben“: name and command line with the
placeholders of Ausführen and `$(PROJECT_DIRECTORY)`; „Vor der Übergabe immer speichern“).
One entry: the button hands over at once; several: a menu, made again each time it opens.
Works without „Ausführen“ being switched on; the action `run-agent` is never recorded in a
macro, never played and never reachable through MCP.
- **Finding** (`src/agents.rs`): the session's `PATH`, the login shell's `PATH` (`$SHELL
  -lic`, once per run, 3 s limit, its own process group; fish too), then `~/.local/bin`,
  `~/bin`, `~/.npm-global/bin`, `~/.opencode/bin`, `~/.bun/bin`, `~/.cargo/bin`,
  `~/.deno/bin`, `~/.claude/local`, `~/.volta/bin`, `~/.local/share/pnpm`, `~/.yarn/bin`,
  `/usr/local/bin`, `/usr/bin`. An executable regular file counts.
- **Calls** (from each agent's own `--help`: claude 2.1, codex-cli 0.166, opencode 1.19,
  qwen 0.18, codewhale 0.10): `claude <msg> [--mcp-config <json>]`, `codex [-c …] <msg>`,
  `opencode <project> --prompt <msg>`, `qwen -i <msg> [--mcp-config <json>]`,
  `codewhale <msg>`; Gemini CLI, Aider, Goose, Crush without arguments (their help was not
  read: no guessed options), the message into the clipboard. The message is one line and
  starts with „Kladde++:“ (never read as an option or a subcommand); it names the file
  relative to the project folder (Git root – `.git` folder or file – else the file's folder;
  issue #80: never $HOME itself, a dotfiles repository there gives the file's folder).
  A unit test checks that no call contains an option that skips confirmations.
- **MCP:** when the server is on, `--mcp-config {"mcpServers":{"kladde":{"command":…,"args":
  ["--mcp"]}}}` for Claude Code and Qwen Code, and for Codex (issue #82) `-c
  mcp_servers.kladde.command="…" -c mcp_servers.kladde.args=["--mcp"]` before the message
  (`-c` overrides config.toml for this run, its value is TOML – `agents::toml_string`);
  this session only; OpenCode and Codewhale get the command in the message. The connection is confirmed as always; read-only mode says
  „lesen“ in the message.
- **Terminal:** `sh -c` of a fixed script that takes the first of `xdg-terminal-exec`,
  `ptyxis --new-window --`, `kgx --`, `gnome-terminal --`, `konsole -e`, `xterm -e` (only
  Ptyxis' syntax was checked against its `--help` on the development machine); inside, a
  fixed script changes into the project folder and runs the agent – every value an argument
  (`"$@"`). Its own process group; on a failure the window stays until Enter; no terminal:
  a message. A terminal that ends with a status other than 0 is followed by the next one
  (its own stderr goes to /dev/null); when all found fail, the script reports them
  (status 125) and Kladde++ shows them (issue #78). The own command: `sh -c` with the placeholders as variables set from the
  arguments (`runner::expand_vars`).
- **Saving first:** a new document → „Speichern unter“; changes → „Änderungen vor der
  Übergabe speichern?“ („Speichern und übergeben“ default, „Abbrechen“, „Nicht mehr fragen,
  immer speichern“). Greyed while a job holds the document.
- **Flatpak:** every known agent in the menu (the host can't be looked at); the button
  copies `cd <project> && <call>` into the clipboard and says why (quoted so that bash, zsh
  and fish read it literally – issue #73; a file from the document portal by its host path –
  #75). Agents without a message argument: a dialog shows the command and copies the first
  message with „Nachricht kopieren“ (#76).
- Checks: unit tests in `agents.rs` (finding with fake agents in a temp HOME and folders,
  login shell with a fake shell and its time limit, project folder, calls, quoting, own
  command, terminal order); ROUND47 `menu71`, `start71`, `unsaved71`, `flatpak71` with fake
  agents and a fake terminal only (an isolated check run never starts a terminal without
  its own fake folder).

## Security

- **„Ausführen“ is OFF by default** – and inside Flatpak it can't even be switched on
  until the person grants the permission themselves: the Flatpak manifest does **not** ship
  `--talk-name=org.freedesktop.Flatpak` (since round 15). Preferences → Ausführen explains
  why („Aus Sicherheitsgründen – Kladde++ ist über MCP auch für KI-Assistenten erreichbar –
  darf Kladde++ ab Werk keine Programme außerhalb der Sandbox starten …“), shows whether the
  permission is there now, and offers both commands with a copy button:
  `flatpak override --user --talk-name=org.freedesktop.Flatpak app.kladde.Kladde` and, to
  take it back, `flatpak override --user --no-talk-name=org.freedesktop.Flatpak app.kladde.Kladde`
  (Kladde++ must be restarted afterwards). Without the permission the switch can't be turned
  on, and nothing can run: the keys of saved commands and „Im Terminal öffnen“ stay
  inactive. When „Ausführen“ was switched on and the permission is missing (taken back),
  F5 and the menu entry show the same explanation as the preferences in a dialog with
  „Einstellungen öffnen“ (round 17; before, F5 did nothing and the menu jumped to the
  preferences without a word). Outside Flatpak no permission is needed. While switched off the Ausführen
  menu shows only „Ausführen aktivieren …“ and the command palette none of it.
- **No D-Bus access to any window command** (round 15): GtkApplicationWindow exports its
  actions over D-Bus (`org.gtk.Actions` on `/app/kladde/Kladde/window/N`), so any program
  on the session bus could have activated „Ausführen“, a saved command, „Speichern“,
  „Alle ersetzen“, „Schließen“ … Kladde++'s window actions now live in an action group that
  is inserted into the window under the name `win` – menus, keys and the palette reach it,
  D-Bus doesn't (the exported list is empty; checked with `gdbus`). Exported remains only
  `app.quit`: closing asks about unsaved documents and running commands like the window's
  close button. (`org.gtk.Application` Open/CommandLine stay exported: they only open files,
  like starting `kladde datei`.)
- **MCP can never use it**: no MCP tool for it, `run_command` only allows editing commands
  (issue #12: an explicit list of its own, `mcp_tools::MCP_COMMANDS`, without any command
  that reads or writes the clipboard; issue #27: selections made by MCP never reach the
  middle-click selection PRIMARY – `primary.rs` takes GTK's own PRIMARY handling off the
  document views and copies only the person's selections there, never while an MCP call
  runs)
  (a test checks every tool against a block list), no MCP code reads or writes the switch,
  the history or the saved commands (also a test).
- **Macros never record or play it**: its actions don't go through the macro recorder,
  and playing a stored macro skips any such step.
- **Nothing runs by itself**: only a menu entry, a key or a button starts a command –
  never opening a file, a session or the preferences.
- **Variables can't inject code**: `$(FILE_NAME)` & co. become a reference to an
  environment variable that holds the value – `"${KLADDE_FILE_NAME}"` outside quotes,
  `${…}` inside double quotes and in heredoc bodies, `'"${…}"'` inside single quotes,
  `'"${…}"$'` inside `$'…'`. In comments and in heredocs with a quoted delimiter
  (`<<'EOF'`) nothing is replaced (the shell doesn't expand there either). A value is
  always ONE argument and never shell code (checked with a file called
  ``a b;rm -rf x$(id).txt``). File names that start with „-“ get „./“ in front
  ($(FILE_NAME), $(NAME_PART)), so `sort $(FILE_NAME)` with a file `-ovictim.txt` can't
  overwrite `victim.txt`. `<<` inside arithmetic (`$(( 1<<2 ))`, `(( x <<= 3 ))`) is a
  shift, not a heredoc (round 17: the line after it was taken for a heredoc body and the
  variable lost its quotes). **But**: programs still read their arguments – a value can
  be an option for words like $(CURRENT_WORD), and shell arithmetic `$(( ))` and `[[ ]]`
  evaluate the content of variables: don't use the variables there.
- **No orphans** (round 15): every command runs in a process group of its own (on the host
  in a new session via `setsid -w`) together with a small watcher that reads a pipe Kladde++
  holds open on its stdin. When the pipe closes – the command ended, or Kladde++ died, also
  by SIGKILL or a crash – the watcher ends the whole group (TERM, after 1 s KILL). This
  works directly and through `flatpak-spawn --host` (checked: `sleep 300 & sleep 300`,
  Kladde++ killed with SIGKILL → after 2 s nothing left). „Stoppen“ acts at once (not in an
  idle callback that heavy output could starve), sends TERM to the group (after 2 s KILL)
  and waits in a worker thread; the panel then says „durch Signal beendet (gestoppt)“.
  setsid's own message goes to /dev/null. Terminals are not watched – they stay open.
  - What ends with the command and what doesn't: `prog &` (a background job) stays in
    the group and ends with the command (checked). A process that leaves the group –
    `setsid prog &`, a double fork, a daemon – survives the command, like in a terminal.
    If it keeps the output open, the panel still reports the end at most 2 s after the
    command itself ended („Ein abgelöster Prozess hält die Ausgabe offen …“); its later
    output is not shown (round 17: before, the panel stayed at „läuft …“ and „Stoppen“
    did nothing until that process ended).
- **Shortcuts of saved commands** never take a key that Kladde++ or GTK uses: every key of
  the profile, „Beenden“ (Ctrl+Q in the GNOME profile), Alt+0…9 of the tab bar (GNOME
  profile), GTK's own keys (clipboard, select all, undo, emoji Ctrl+. / Ctrl+;, F10,
  Shift+F10, F7, Insert …) and the other saved commands. They are checked again at every
  start, after a profile change and for a settings.json changed from outside; a key with
  a conflict is dropped with a message – built-in commands always win.
- **Links in the output** open only normal files (no devices, FIFOs, /proc, /sys, /dev)
  of at most 16 MB – and then go through the rules of every opening (see Data safety).
- **„Erst speichern?“** also says „Von KI geändert – Inhalt vor dem Ausführen prüfen.“ when
  an AI client (MCP) changed the text since the last save.
- **Private files**: settings.json (it holds the run history, which may contain secrets)
  and the session files (unsaved text) are written with mode 0600 from the first byte on;
  the run dialog has „Verlauf löschen“.

## Encodings

- Every encoding of encoding_rs (39), grouped like Notepad++ in the status-bar menu:
  Unicode, Westeuropäisch, Mitteleuropäisch, Südost-/Süd-/Nordeuropäisch, Keltisch,
  Kyrillisch, Griechisch, Türkisch, Hebräisch, Arabisch, Baltisch, Vietnamesisch,
  Thailändisch, Asiatisch (Shift_JIS, EUC-JP, ISO-2022-JP, GBK, GB18030, Big5, EUC-KR); each
  group with „Speichern als“ and „Mit Kodierung neu laden“. Sessions store the name.
- Without a BOM and when the bytes aren't valid UTF-8 the encoding is **guessed with
  chardetng** (as in Firefox; Windows-1252 when it can't tell); the status bar then shows
  e.g. „Shift_JIS (erkannt)“, and (issue #28) a notice names the guessed encoding. For a
  legacy encoding its button is „Als UTF-8 neu laden (kaputte Bytes behalten)“; for UTF-16
  without BOM „Neu laden als …“.
- Issue #16/#28: bytes that are valid UTF-8 apart from a few broken bytes (one or two broken
  bytes next to a valid non-ASCII character, or at least one valid non-ASCII character per
  two broken bytes) open as **UTF-8**, not as a guessed legacy encoding. Each broken byte
  is shown as a private-use character (U+EF80–U+EFFF, a box with EFxx) and written back as
  exactly that byte; a notice says so and offers „Neu laden als …“. „Mit Kodierung neu
  laden → UTF-8“ keeps broken bytes the same way. Typed text is UTF-8, so the file never
  mixes two encodings.
- Issue #29: in such a document a character of U+EF80–U+EFFF only comes from the file
  itself (loading, undo/redo, text the same edit step took out – sorting, moving lines,
  replacing). Typed, pasted, dropped or from MCP, it becomes U+FFFD and a message says so –
  a Nerd Font icon is never saved as a raw byte. Copying out of the document (clipboard,
  middle-click selection, Kladde++'s copy commands) gives U+FFFD for the broken bytes, so no
  other document gets a placeholder. Choosing another encoding warns; saving in it asks
  (like any character the encoding can't hold). Issue #35: the same rule everywhere outside
  the document – the lines of „Alle finden“ and „In Dateien suchen“ (and their copy) and
  MCP (`read_document`, `get_selection`, `find`, the removed text of `replace_range`) show
  U+FFFD; MCP `find` for U+FFFD finds the broken bytes; `set_document_text` keeps the bytes
  of every line sent back unchanged; cut and paste inside the same document moves the
  bytes (only while the clipboard still holds that cut or copy).
- Saving into an encoding that can't hold a character: nothing is written; the message
  names the first such character with line and column („Zur Stelle springen“ selects it)
  and offers UTF-8 – never a silent replacement.

### Macros (Makro menu)
- Record/play as before (one undo step); **„Aktuelles Makro speichern …“** with a name and
  optionally a key (pressed, checked like every key); saved macros are listed in the
  Makro menu and in the key mapper.
- **„Makro mehrfach ausführen …“**: the current or a saved macro n times or „bis zum
  Dateiende“, in short slices (the window stays usable) with „Abbrechen“. It stops by
  itself when a run changes nothing and the cursor stays, and – up to the end of the
  file – when a run brings the cursor no closer to the end (a macro that only inserts);
  at most a million runs.
- **„Makros verwalten …“**: play, rename, set the key, delete; import/export of all
  macros as a file (`"kladde_macros": 1`, each macro in the versioned macro format).
  Importing checks every macro (format version), keeps names unique and drops keys that
  are taken.
- „Ausführen“ steps are never stored or played: they are removed when saving and
  importing, and skipped when playing (as before).

## Command line

`kladde [OPTIONEN] [DATEIEN …]` – `datei:zeile[:spalte]`, `-n<zeile>`, `-c<spalte>`,
`-l<sprache>` (GtkSourceView id or name; Notepad++ names like `python`, `bash`,
`javascript` are mapped), `-ro`, `-nosession` (the last session is neither restored nor
overwritten – also not by a signal or a crash; closing then asks about unsaved
documents), `-multiInst` (an own Kladde++ without a session, like Notepad++; it never
touches the session of the main Kladde++),
`-openSession DATEI` (a named session of Kladde++ or a Notepad++ session.xml; an own Kladde++
like `-nosession` – the automatic session stays untouched),
`--` (only file names follow), `--help`. Paket F: `-p<position>` (byte position, like
Notepad++), `-fullReadOnly` (every document of the run read-only, also ones opened later;
it can't be switched off), `-fullReadOnlySavingForbidden` (also no saving at all – save,
save as, save copy and the shipped macro refuse), `-udl=<Name>` (an imported language by
its name), `-titleAdd=<Text>` (added to the window title), `-settingsDir=<Ordner>` (the
whole configuration – settings, session, data, cache – below that folder, for portable
use; an own instance that never touches the session of a running Kladde++ – round 30:
when another Kladde++ already uses that configuration folder, also through a link, this
one is a further instance), `-r` (the file
arguments are patterns with `*`, `?`, `[…]`, searched in subfolders too; hidden folders are
left out; from 50 files on Kladde++ asks, at most 1000), `-monitor` (the files open with
„Überwachen (tail -f)“), `-quickPrint` (prints without the dialog when a printer was chosen
in an earlier print – the printer is remembered; else the print dialog comes),
`-notabbar` (no tab bar for this run), `-loadingTime` (how long each file took, as a note).
When Kladde++ already runs, the command line goes to
it (`HANDLES_COMMAND_LINE`): the files open there with their position, language and
read-only state. Inside Flatpak the desktop file starts `kladde` with
`--file-forwarding … @@ %F @@` (added by Flatpak when exporting).

## Data safety (`src/fileio.rs`, `src/textio.rs`, `src/settings.rs`)

- **Round 21**: settings.json is loaded field by field – one invalid value (e.g.
  `tab_width: -1`) gets its default, everything else stays, the file is kept as
  `settings.json.bad-<UTC time>` and a message names the field (JSON that can't be read at
  all is never overwritten without consent, see round 20). Names typed for new files,
  folders and renames: control characters (line breaks, escape sequences) are refused,
  spaces at the start or end are asked about instead of removed. Imported colour schemes
  get distinct ids („Dark+“ and „Dark-“ stay two), a second import of the same name asks
  (replace / keep both). „In den Papierkorb“ for a tab with unsaved changes keeps its
  text for „Zuletzt geschlossenen Tab öffnen“ (Ctrl+Shift+T).
- **Round 23**: settings.json – field by field also inside maps and lists (one bad entry
  of `custom_keys`, `lang_settings`, `recent`, the run commands … drops only that entry);
  fields of a later version that this one doesn't know are kept when saving; numbers are
  brought into their range (zoom −8…40, tab width 1…16, margin 40…200, window size …;
  named in a message). The write block of a damaged settings.json belongs to its folder.
  Names with invisible characters that turn the writing direction (U+202A–U+202E,
  U+2066–U+2069, U+200E/U+200F, U+061C – „rechnung<U+202E>fdp.exe“ looks like
  „rechnungexe.pdf“) are refused for new files, folders and renames. The list of closed
  tabs keeps every entry whose text is nowhere else (unsaved changes, a file moved to the
  trash, a new document) – only the plain entries are limited to 20 – so the promise of
  the trash dialog holds; the list is part of the session.

- Loading and saving go asynchronously through `gio::File` (`load_contents`,
  `replace_contents`: temporary file → fsync → rename, permissions kept); for a symbolic
  link the target file is saved. File states are looked at asynchronously with a 5-second
  limit, so a dead network mount never blocks the window.
- After an asynchronous save the tab counts as saved only when the text did not change
  while the file was written (change counter). Saves of one document run one after the
  other: a second Ctrl+S waits until the first one has finished. Resolving a symbolic
  link runs in a worker thread (5 s limit); when it doesn't answer in time or the link
  points nowhere, the save stops with an error (it never writes over the link). Writing
  has a 60 s limit, a background session save 20 s.
- **Damaged settings.json** (round 20): if it can't be read, it is copied to
  `settings.json.bad-<UTC time>`, the last good generation (`settings.json.1`/`.2`, kept
  like the session's) is used, and a message asks: „Nicht überschreiben“ (default – the
  damaged file stays as it is, nothing is written back, also not on quit, so macros,
  run commands, keys and MCP folders can be repaired by hand) or „Einstellungen neu
  speichern“. Checked with real runs (`tools/check-settings20.sh`). Round 22: after
  „Nicht überschreiben“ the changes of the session are not dropped – they go to
  `settings.json.ungespeichert` next to it (only for the person), the dialog says so and
  a note names the file. Field-wise loading now also goes into lists and groups: one bad
  entry of e.g. the run commands drops only that entry.
- **Named sessions** (round 20): an entry with a control character (NUL …) is refused
  before any tab is closed, at most 500 entries and 4 MB, duplicates are dropped, entries
  that are not local files (sftp://, http://) are only opened after a question („Nur lokale
  Dateien“ / „Alle öffnen“), and a second load while one is running is refused.
- **Round 19 – opening budget**: all open and loading documents together may take 256 MB
  (raw size) – a further file above that asks first („Noch eine Datei öffnen?“), also when
  another program hands it over on the bus; more than 20 files at once ask first („25
  Dateien öffnen?“); the same file under another name (hard link, same device and inode)
  only activates its open tab. „Trotzdem öffnen“ has the same questions and counts three
  bytes of memory per byte of the file (U+FFFD). Measured with a fresh editor
  (`tools/check-mem19.sh`, debug build): one 60 MB text file takes about +170 MB after
  loading (GtkTextBuffer), the peak while loading went from 476 to 416 MB (the raw bytes
  are freed after decoding; the check „buffer = file“ compares in 1 MB pieces instead of a
  full copy).
- Every local file is read through one function that opens with O_NONBLOCK and checks the
  OPENED file (fstat): a FIFO or device that took the file's place after the first look is
  refused instead of blocking a worker – also for „In Dateien suchen“ (with its 16 MB limit)
  and for monitoring.
- **Opening has limits – for every way a file comes in** (round 17): the file dialog,
  the command line, a later start handed over on the session bus
  (`org.freedesktop.Application.Open` / `org.gtk.Application.CommandLine`, which any
  program of the session may call), drag and drop, the session, reload, „Trotzdem
  öffnen“, „Mit gespeicherter Version vergleichen“. Only regular files are read:
  devices, FIFOs, sockets, folders and everything below /proc, /sys and /dev (also through
  a symbolic link) are refused with a message before anything is opened. The size is
  looked at first: above 64 MB Kladde++ asks („Große Datei öffnen?“ – also for files handed
  over on the bus, never without the question), above 512 MB it refuses. Reading is
  streamed with a hard limit (64 MB, or 512 MB after the question): a file that grows
  while it is read is refused, never read without end. Checked with real processes
  (`tools/check-open17.sh`): `/dev/zero` and a FIFO through
  `org.freedesktop.Application.Open`, `/dev/urandom` and `/proc/self/environ` through a
  second start – before, `/dev/zero` grew to over 550 MB within seconds (the check stops
  the editor at 400 MB) and a FIFO hung without a message; now each is refused with a
  message, the memory stays below 190 MB. MCP keeps its own, lower limit (16 MB, shared
  folders). „Prüfsummen von Dateien“ refuses devices and FIFOs too (before, `/dev/zero`
  was hashed without end).
- While a file is being read the tab is read-only (typed text would be replaced); a
  second load of the same tab is refused and "Neu laden" (menu, tab menu, banner button)
  is disabled meanwhile. A tab closed while its file was read is simply left alone.
- A save also stops when its MCP call expired while the symbolic link was looked up.
- Session saves: the sequence number is checked and reserved under a short lock;
  writing and fsync of the temporary file happen without it; the last "still the newest?"
  check and the rename run under the lock again, so a save that a newer one overtook
  never renames its file.
- A document that is read-only because its file couldn't be read completely keeps its
  banner (no "Ausblenden" button).
- No synchronous file system calls on the main thread for the recent files menu (shown
  unchecked), the sidebar folder at start, files from the command line / file manager and
  drag and drop (looked up in a worker thread, 5 s limit), and MCP path checks.
- Before saving, mtime and size are compared with the state at load/save time; if another
  program changed the file: "Überschreiben / Neu laden / Abbrechen" (also after a session
  restore and for "Speichern unter" onto a file open in another tab).
- Files with NUL bytes, or with at least 8 and more than 2 % other control characters in
  their first 64 KiB, count as binary (not counted: Tab, LF, CR, VT, form feed, ESC, SOH of
  FIX logs, backspace overstrike of man pages, BEL, unit separator). The message says
  which (NUL bytes or control characters) and offers „Trotzdem öffnen“: the file then
  opens as text (bytes that aren't text become U+FFFD), read-only until the person
  switches that off; saving first asks „Ursprünglichen Inhalt überschreiben?“ and says that
  the file's original content is lost (it is then written as UTF-8). UTF-16 files without
  a BOM are recognised by their zero-byte pattern (round 18; before: „binary“); after loading, the buffer is compared with what was read
  (mismatch → read only). Text with NUL never reaches the buffer: MCP refuses it, the
  tools (e.g. Hex → ASCII of "00") check their result BEFORE anything is deleted and
  leave the text unchanged with a message, macro steps with NUL are skipped.
- Byte sequences of legacy encodings that would be written back as other bytes (GBK
  A2E3/A3A0, the NEC/IBM duplicates of Shift_JIS, EUC-JP …) are found while loading (the
  text is encoded again and compared) and handled like lossy decoding: a notice, and
  saving asks first.
- Encodings: characters the target encoding can't hold stop the save and offer UTF-8 –
  but when the encoding was only guessed, UTF-8 is not the suggestion: the message says
  „Kodierung wurde nur geschätzt – bitte prüfen“ and offers „Mit anderer Kodierung neu
  laden“;
  lossy decoding (U+FFFD) is reported, kept in the session, and saving needs a
  confirmation; a forced encoding is used as is; a BOM is written only if the file had one.
- **Line endings stay as they are** (like Notepad++): the buffer holds the real line
  endings (CRLF, LF, single CR, U+2029), so every line break keeps its own ending when
  saving – also through undo/redo, deleting and joining lines, moving lines (the ending
  goes with its line), sorting, removing empty lines, trimming and case changes over
  several lines (these commands give every line its old ending back), and in the session.
  Newly typed or pasted line breaks get the document's ending. Statusleiste → Zeilenende
  makes all of them the same. Never `\r\r\n`; a CR that arrives a while before its LF in
  a monitored file makes no extra line.
- "Neu laden" / "Mit Kodierung neu laden" ask when there are unsaved changes; the old text
  stays reachable with Ctrl+Z; "Neu laden" (banner, menu, tab menu) keeps the document's
  encoding. "Alle speichern" skips placeholder tabs silently.
- Session: saved 3 s after a change and at least every 30 s while something changed
  (collected on the main thread, serialized and written with fsync in a worker thread),
  synchronously when closing and at shutdown, and as an **emergency save** on
  SIGTERM/SIGINT and from a panic hook (never while a session is being restored; nothing
  overwrites it afterwards). **Emergency copies** (round 27) for ends no handler sees
  (SIGKILL by the out-of-memory killer, SIGSEGV/SIGABRT/SIGBUS in a C library): every
  unsaved document that changed gets a private file of its own in `rescue/` next to the
  session – 3 s after its last change and at the latest every 5 s while typing goes on
  (only changed documents; one worker thread writes them in order). A lock (flock) marks
  the files of a running Kladde++; a clean end removes them; the next start puts the files
  of a Kladde++ that is gone into the session (also with "Sitzung wiederherstellen" off) –
  a copy older than the session never replaces the session's text. Round 28: no copy
  when nothing changed since the last one (change counter, and the content's checksum in
  the writer thread); documents over 5 million characters at most every 30 s – round 30:
  away from the session's writes (at least 12 s after the last session write began and
  12 s before the session clock's next one; 15 s after the last session write when that
  fits – while typing goes on, half way between two of the clock's writes), so the two
  big writes never come together;
  temporary files of a copy cut short by a crash go at the next start. With "Sitzung wiederherstellen" off, an emergency save still
  keeps the unsaved tabs and they are restored once. Every save has a sequence number;
  under a lock an older background save never overwrites a newer state or the emergency
  save. Three generations (`session.json`, `.1`, `.2`): `.1` is rotated when the session
  shrank clearly or is older than 30 min, and `.2` keeps the biggest session of the last
  24 hours, so a big session doesn't disappear after two smaller ones; the old `.prev` is
  removed. A damaged file is kept as `session.json.bad`. Write errors are shown, and
  closing stops and offers to save the documents.
- Unsaved tabs are always restored, even when their file is unreachable (path kept, marked
  as modified, banner). Tabs of files **without** changes that can't be read (for any
  error: missing, EIO, host down, permission …) stay as a read-only placeholder tab
  ("Erneut versuchen" reads with the encoding stored in the session); a placeholder can
  never be saved over the file.
- Bookmarks are collected by walking the source marks (not every line).

## MCP interface

**Off by default.** Switch it on in Preferences → Allgemein and choose what an AI client
may do:

| Mode | Tools offered (`tools/list` only lists these) |
|---|---|
| Nur lesen (default) | `list_documents`, `read_document`, `get_selection`, `find`, `list_languages`, `list_views`, `compare_documents` |
| Offene Tabs bearbeiten | + `set_document_text`, `insert_text`, `replace_range`, `replace_selection`, `replace_all`, `goto_line`, `new_document`, `activate_document`, `set_language`, `run_command`, `close_document` |
| Dateien öffnen und speichern | + `list_shared_folders`, `list_directory`, `open_file`, `save_document` |

- Issue #37: a text tool (`set_document_text`, `insert_text`, `replace_range`,
  `replace_selection`, `new_document`) that would leave a line above the long-line limit
  (Einstellungen → Dateien, 1024 KB) asks the person first, like opening such a file;
  declined, nothing changes. `find` uses the engine of „Alle ersetzen“: an expression
  PCRE2 gives up on is an error („too costly“, as for `replace_all`) instead of 0 matches,
  and very long lines cost no more memory than the text itself.
- `list_views` lists the two views with their tabs (which is selected, which are clones),
  the active view and a running comparison. Text that MCP inserts (`insert_text`,
  `replace_range`, `set_document_text`, the replacement of `replace_all`, also `\n` of a
  regular expression) gets the document's line ending before it goes in, and the reported
  end position is computed from the inserted text (round 18: in a CRLF document
  `replace_all` with a line break made the editor loop forever, the end of `insert_text`
  was wrong). `compare_documents` returns a unified diff of
  two open documents (default: the active tab and the other view's tab), or of a document
  and a file inside a shared folder (`other_path`, only in the mode „Dateien öffnen und
  speichern“, through the same path checks as `open_file`); options: context lines,
  ignore whitespace, ignore case. Both only read: MCP can't start, change or end a
  comparison in the editor, and no tab opens.
- Issue #19: every MCP answer – also an error – is **English**, whatever the interface
  language: the path checks of `open_file`, `save_document`, `list_directory` and
  `compare_documents`, decoding errors, the limits of `replace_all` and the comparison,
  invalid regular expressions. The dialogs the person sees stay in the person's language.
- `kladde --mcp` only bridges stdio to a running Kladde++; it never starts the editor (no
  window appears when MCP is off).
- Socket `$XDG_RUNTIME_DIR/app/app.kladde.Kladde/mcp.sock` (folder 0700, socket 0600); no
  `XDG_RUNTIME_DIR` → no MCP. `KLADDE_MCP_SOCKET` overrides the path in debug builds only.
- Only the same user may connect (`SO_PEERCRED`), at most 4 connections, 10 s write
  timeout, 1 h idle timeout. Every connecting **program** (its executable and process) must
  be allowed in the editor; the approval ends with the program's last connection. A
  banner shows connected assistants with the last action; "Trennen" closes all
  connections at once (closing never waits for a stuck client), answers open MCP
  questions (including the editor's save questions of a running call) with "no" and
  closes them, cancels running calls, and forgets the approvals. While a call or the
  approval question waits, the socket is watched: a client that hangs up (or whose socket
  breaks) cancels the call, and an approval for a client that already left doesn't count.
  A client that only closed its writing side (the bridge after the end of its input)
  still gets its answers. The bridge
  (`kladde --mcp`) exits as soon as the editor closes the connection.
- Protocol: JSON-RPC 2.0, one message per line, versions 2025-06-18 / 2025-03-26 /
  2024-11-05 negotiated, no batches (-32600), invalid requests answered with -32600,
  unknown tools and invalid arguments (types, ranges, NUL in any string) with -32602.
  Tool annotations are complete (`readOnlyHint`, `destructiveHint`, `idempotentHint`,
  `openWorldHint: false`). Document text appears once per answer (no duplicate
  `structuredContent`) and is marked as untrusted data, not instructions. An answer that
  would exceed 16 MB after serializing is replaced by an error with the request's id.
- Files: `open_file` / `save_document` work without asking only inside the shared folders
  (Preferences → Allgemein → "Ordner freigeben …"; folders opened in the sidebar or by drag
  and drop are **not** shared automatically – a hint with a "Freigeben" button appears).
  Inside a shared folder files are read with `openat2(RESOLVE_BENEATH |
  RESOLVE_NO_SYMLINKS)`; before saving, the target folder is checked the same way (the
  write itself then goes through GIO). Symlinked system folders above (e.g. /home →
  /var/home on Silverblue) are fine. Outside the shares, saving under a new name,
  overwriting another file and discarding changes need a confirmation. Always refused:
  relative paths, `..`, hidden files, a symlink as the file, /proc, /sys, /dev, non-regular
  files (files are opened with `O_NONBLOCK|O_NOCTTY` and checked with `fstat`, so a FIFO
  can't block), files over 16 MB. `list_directory` checks the canonical path and reads the
  entries through the descriptor opened below the share (`fdopendir`, `fstatat` without
  following links). Only inside Flatpak, a host path below a shared folder is mapped onto
  its portal path, using the document portal's `GetHostPaths`; `list_shared_folders`
  names the usable paths. All these checks run in a worker thread with a 10 s limit.
  `open_file` takes mtime and size from `fstat` on the descriptor it read (a file that
  changes while being read is refused).
  The "Freigeben" hint is a plain button callback (no window action with a path).
- Every editor dialog of an MCP request (confirmation, encoding, changed file, other tab)
  closes at the call's 120 s deadline; afterwards nothing is executed.
- Edits to open documents are single undo steps (Ctrl+Z). **Saving to disk cannot be undone.**

Client configuration (Menu → *KI-Schnittstelle (MCP)* shows it with a copy button):

```json
{ "mcpServers": { "kladde": { "command": "flatpak", "args": ["run", "app.kladde.Kladde", "--mcp"] } } }
```

## Internals

- **One way to change text**: `Document::edit_in(view, selection, origin, |buffer| …)`
  (and `edit` for the active view and its selection) refuses read-only documents, makes
  the change one undo step and marks its origin (command or program) so the macro
  recorder never takes it for typing. With several cursors it is a bulk edit: the
  per-change handlers (session, function list, word count, fold regions) run once at the
  end. A program change (MCP, reload) ends the extra cursors. Line operations, automatic
  brackets, replace, macro playback, multi-cursor edits and MCP edits use it; loading uses
  the unchecked variant (the tab is read only then) and undo/redo a variant without a
  user action.
- **Macro recorder as a state machine** (`src/macro_rec.rs`: idle / recording with
  free input, key, command or completion / playing) instead of separate flags; the step
  format is versioned (`{"version": 3, "steps": [...]}`) and every step has a scope
  (primary cursor, all carets, rectangle). Version 3 adds steps for building a selection
  (rectangle grows, next/skip/all occurrences, Ctrl+click, clear) with their parameters,
  typing/keys at all cursors (one step for any number of cursors), paste (with its
  text) and the column editor. A recorded key's deletions
  belong to it until the next key press; navigation and deletion keys are recorded also
  while the completion popup is open; a popup that is shown again before its "hidden"
  arrives keeps its completion (generation number).
- **Selection as a list of ranges** (`src/selection.rs`; ranges have virtual space like
  Scintilla's `virtualSpace`; the rectangle is its own selection type in
  `src/multicursor.rs`): the
  line and text operations, the search, the status bar and MCP `get_selection` (which
  answers with a `ranges` list) ask it instead of `selection_bounds()` or the GTK cursor.
  Overlapping ranges merge; a caret inside or at the edge of a range melts into it.
- **Active view** per document (the view that had the focus last): commands, macro
  playback and jumps use it, so the focus stays in the second view (F8).
- **One input pipeline** per view with a fixed, documented order: recorder → editing
  shortcuts → several cursors / rectangle → automatic brackets (one cursor).
- **Visual columns** (`src/columns.rs`): tabs to the next stop, wide characters as two
  cells, counted in grapheme clusters (a letter with its accents, an emoji ZWJ sequence,
  a flag or an emoji with skin tone is one unit; no position lies inside one), in the
  buffer line (wrapping and folding don't change it); column ↔ position both ways; the
  status bar uses it (very long lines are checked before anything is copied).
- **`KladdeView`** (`src/kview.rs`), a subclass of GtkSourceView's view for both views:
  it keeps the view's cursors and draws them in `snapshot_layer` after GtkSourceView's
  own layer.
- **`src/blockops.rs`** (tested without GTK): rectangle rows in cells (tabs, short lines),
  planning an edit at many cursors (from the back), block copy/paste, the column
  editor's number series.

## Build (development)

```sh
cargo build
./target/debug/kladde            # starts the editor
./target/debug/kladde --screenshot shots/now.png
cargo test --bin kladde-gtk      # unit tests without GTK
sh tools/mcp-selftest.sh         # MCP end-to-end test in a temporary sandbox
```

Translations: `python3 tools/i18n_extract.py` (texts → `po/kladde.pot` and every
`po/<lang>.po`), `sh tools/check-po.sh` (complete and well-formed),
`python3 tools/check-translations.py` (msgfmt, placeholders, mnemonics, markup; see
[TRANSLATING.md](../TRANSLATING.md)); `tools/i18n_wrap.py` marked
the texts of the source once (round 21). Metainfo screenshots: `sh tools/make-screenshots.sh`.
Further checks of round 21: `tools/check-desktop21.sh`, `tools/check-hidpi21.sh`,
`tools/measure-startup.sh`, ROUND21/ROUND21EN in `tools/regress.sh`.

Two programs are built: `kladde-gtk` (the editor) and `kladde`, a small starter without
GTK (runs the editor directly, or on the host through `flatpak-spawn --host` when started
in another Flatpak sandbox without GTK 4; hands only a fixed list of variables to the host;
serves `--mcp`). On systems without the GTK `-devel` packages, `tools/make-sysdeps.sh`
writes pkg-config stubs that `.cargo/config.toml` uses.

The self-test never touches the real editor: separate editors in screenshot mode with
their own socket, config, data and cache folders in a temporary directory; it aborts if
the normal socket answers. Its switches (`KLADDE_MCP_*`, `KLADDE_TEST_CHOOSE`,
`KLADDE_SCREENSHOT_*`) are read by debug builds only. In screenshot mode the window
ignores keyboard and mouse. When the compositor sends no frames (hidden or locked
screen) it tries again after about 5 s and takes the picture on the second try anyway.
Checks are run with `timeout --foreground -k5 …` and their output goes to a file.
GUI checks run through `tools/isolated.sh`: their own XDG folders (in `.tmp/i.*`, deleted
at the end), a short runtime folder `/tmp/kl.XXXXXX` (Wayland socket) and their own D-Bus
session bus on a fixed short socket path (`unix:path=/tmp/kb.XXXXXX/b`)
**without any activatable services** (no portal, no gvfs, no document portal of the
person can be started or unmounted), `GIO_USE_VFS=local`, `GDK_DEBUG=no-portals`, and
their **own headless compositor** (`mutter --headless --wayland`, virtual monitor
1400×900) – so the checks touch neither the person's desktop nor their clipboard. If the
compositor does not start, the run STOPS with an error (round 19: before, a too long
socket path made mutter crash and the checks silently used the real display – test windows
appeared on the desktop); only `KLADDE_ISOLATED_DISPLAY=real` uses the real display, on
purpose. Everything of a run lives in its own process group; when the run is stopped
(e.g. by `timeout`) the whole group (editor, compositor, bus) stops and the folders are
removed (round 20; `tools/check-tools20.sh` checks this and a project path longer than a
socket path may be). The check scripts count only their own editors (same `KLADDE_ISOLATED`). `tools/regress.sh` runs all GUI checks
that way, `tools/check-session.sh` (inside `isolated.sh`) checks the session rules with
real processes (SIGTERM, a crash).

## Flatpak

```sh
cd flatpak
flatpak-builder --user --install --force-clean build app.kladde.Kladde.json
flatpak run app.kladde.Kladde
flatpak run --file-forwarding app.kladde.Kladde @@ datei.txt @@   # open a file from a terminal
```

Runtime permissions: Wayland, `fallback-x11`, `--device=dri`, `--share=ipc` (needed by
the X11 fallback). **Not** `--talk-name=org.freedesktop.Flatpak`: „Ausführen“ needs it, and
only the person grants it (`flatpak override --user --talk-name=org.freedesktop.Flatpak
app.kladde.Kladde`, see Security). No filesystem access and no network: files and folders come through
the file chooser portal. A plain `flatpak run app.kladde.Kladde datei.txt` cannot see the
file; Kladde++ then explains how to open it instead of showing an empty tab. Needs
`org.gnome.Sdk//50` and `org.freedesktop.Sdk.Extension.rust-stable//25.08`; cargo
downloads crates while *building*.

- **Repository and updates** (issues #39, #40): the signed repository on GitHub Pages
  (`tools/publish-flatpak-repo.sh`, remote `kladde`, branch `stable`, the runtime from
  Flathub). Installed from there, Kladde++ asks the **Flatpak portal**
  (`org.freedesktop.portal.Flatpak`: `CreateUpdateMonitor`, `UpdateAvailable`, `Update`,
  `Spawn`) – no network permission and no `org.freedesktop.Flatpak` talk right. A quiet
  message „Eine neue Version von Kladde++ ist verfügbar – Aktualisieren“ (closing it is
  „later“ for this run), the progress of the portal's update, then „Neu starten“: the whole
  session – also unsaved tabs, also with „Sitzung wiederherstellen“ off – is written for
  the new version, which the portal starts (`--after-update` waits until this one has
  ended); never a restart on its own. Silent outside the Flatpak, without the portal and
  when installed from a bundle without a repository (the portal refuses). Einstellungen →
  „Auf neue Versionen hinweisen“ switches it off. No window action: MCP and macros cannot
  reach it. Checked with a mock portal on the isolated bus (`tools/run-r40.sh`). The portal
  says no version number, so the message names none.

## Other packages (issue #41)

RPM/COPR (Fedora 43+), AUR and AppImage – see `packaging/README.md`. They build offline
from the release tarball and the tarball of vendored crates and use the system's GNOME
libraries (libadwaita ≥ 1.8). Outside the Flatpak the folders are those of any GNOME
application (`~/.config/kladde`, `~/.local/share/kladde`, translations in
`<prefix>/share/locale` next to the program); `kladde --paths` shows them; from an
AppImage the MCP command is the AppImage file itself.

## Bundled themes and licenses

`data/npp-themes/` holds GtkSourceView schemes converted from Notepad++ theme files of
github.com/notepad-plus-plus/notepad-plus-plus (`PowerEditor/installer/themes`) and
github.com/notepad-plus-plus/nppThemes (`themes/`). Both are GPL-3.0 like Kladde++ (see
`COPYING`); commits and original files are listed in `data/npp-themes/SOURCES.md`, and the
About dialog shows the notice. Refresh: `cargo test --bin kladde-gtk vendor_themes -- --ignored`.
