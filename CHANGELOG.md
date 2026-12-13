# Changelog

Kladde++ was built in numbered work packages ("Paket A–I") and correction rounds. Each
round below lists what it added and – honestly – what it did not do or did not check. The
newest round comes first.

## 0.4.1 – 2026-12-13

Release 0.4.1 – a small release after 0.4.0 (the GitHub issues #84–#86): a click on the
round unsaved indicator of a tab saves that document; a third screenshot shows the hand-over
to an agent; the README's comparison table names MCP and the hand-over to an agent. The
rounds that led to it follow.

Korrekturrunde AH – the GitHub issue #86 (one commit); its test fails on origin/main of
13 December 2026 (d11a2cc): ROUND50 part indicator86 (`tools/run-r50.sh`).

- #86 A click on the round unsaved indicator of a tab saves that document, the way of
  „Speichern“ (also a tab that is not selected, and the clone's tab; a new document opens
  „Speichern unter“); its tooltip says so (all 26 languages). The indicator of a file that
  could not be read stays not clickable. The tab looks as before (libadwaita's own
  `indicator-activatable` / `indicator-activated`).
- Not tried with a real mouse click in a desktop session – the check sends libadwaita's
  signal in the isolated session.

Runde AG – the GitHub issue #85 (one commit): `tools/check-shot85.sh` (in the regression).

- #85 A third screenshot shows the hand-over to an agent: dark style, the classic menu bar,
  the agent menu open (Claude Code, Codex, OpenCode, Qwen Code, Codewhale, the own command),
  a small Rust project in the editor – made by `tools/make-screenshots.sh agents` in the new
  picture mode `KLADDE_SCREENSHOT_AGENTS` inside `tools/isolated.sh` (the agents are scripts
  that do nothing; nothing is started), shown in both READMEs and in the metainfo with a
  caption in all 26 languages. The two existing screenshots are unchanged.
- Not checked: appstreamcli's check that the image is online (it is not pushed yet); the
  picture is not optimised (no oxipng/optipng on the machine).

## 0.4.0 – 2026-12-07

Release 0.4.0 – a new function: „An Agent übergeben“ hands the current file to a local
coding agent (every agent found plus a command of your own) in a terminal, with Kladde++'s
MCP server for the session; in the Flatpak the command line is copied. Then the audit of it
(#72–#82): the tests can never reach a real terminal, safe quoting for bash, zsh and fish,
the login shell's PATH, host paths in the Flatpak. The rounds that led to it follow.

Korrekturrunde AF – the audit of the hand-over to an agent (#71/#72), the GitHub issues #73–#82,
one commit per issue (#79 first); each has a test that fails on origin/main of 7 December 2026
(a6abf96): ROUND49 (`tools/run-r49.sh`, parts guard79, login74, flatpak75, flatpak76,
terminal78, home80, bytes81, codex82) or a unit test in `src/agents.rs` (#73, #77).

- #79 The guard of the tests: `KLADDE_ISOLATED` alone switches it on too; in a test run agents
  come only from the test's folders (never /usr/bin/claude); a link in the folder of fake
  terminals, or a program there that is no script, never starts.
- #73 The command line the Flatpak copies is literal and safe in bash, zsh and fish (a name
  like `a\'; touch …` ran `touch` in fish; zsh expanded a leading `=`) – checked with the
  real shells in a throwaway container.
- #74 The agent starts with the login shell's PATH it was found with (an npm agent under nvm
  finds its `node`).
- #75 In the Flatpak a file from the document portal is named by its host path, not by
  /run/user/…/doc/….
- #76 In the Flatpak the first message for Gemini CLI, Aider, Goose and Crush is no longer
  lost: a dialog copies it after the command.
- #77 The look at the login shell's PATH can't hang any more (a background process of an rc
  file kept it waiting).
- #78 A terminal that fails is followed by the next one; when all fail, a message names them.
- #80 A Git repository in the home folder itself (dotfiles) no longer makes the whole home
  the project folder.
- #81 Folders whose name is no UTF-8 are passed exactly; a file name that can't be text is
  refused with a message instead of naming a file that does not exist.
- #82 Codex gets Kladde++'s MCP server for the session too (`-c mcp_servers.kladde.…`).
- Limits: Codex's keys `command` and `args` come from its documentation and were not tried
  with the real Codex (never started); the terminals other than Ptyxis and the agents are
  fakes in every check; fish and zsh were checked in a container, not on a desktop. Every run
  of this round: no Ptyxis window in the person's journal.

Korrekturrunde AE – the GitHub issue #72 (high), one commit; its test fails on origin/main of
7 December 2026 (e49256d): ROUND48 part guard72 (`tools/run-r48.sh`) and two unit tests.

- #72 Tests can never reach a real terminal: the unit tests of the hand-over to an agent
  (#71) and of „Im Terminal öffnen“ ran the terminal scripts with `/usr/bin` and `/bin` in
  PATH and the developer's session bus and display – a real terminal found before the fake
  would have opened a window on the desktop (a test of the same pattern outside this
  project opened hundreds). Both terminal scripts now start, in a test run, only a terminal
  from the test's folder of fakes (`KLADDE_TEST_TERMINAL_DIR`), anything else not at all;
  without that folder a test run starts no terminal. Tests clear the environment and use a
  PATH of their own folders only; CONTRIBUTING says it.
- Checked in every run of this round: no Ptyxis window in the person's journal. Not
  checked: the calls of the terminals other than Ptyxis (fakes only, as before).

Runde AD – a new function, the GitHub issue #71 (one commit): ROUND47 (`tools/run-r47.sh`,
parts menu71, start71, unsaved71, flatpak71) and unit tests in `src/agents.rs`.

- #71 „An Agent übergeben“: a button next to the search hands the current file to a local
  coding agent – every agent found (Claude Code, Codex, OpenCode, Qwen Code, Codewhale,
  Gemini CLI, Aider, Goose, Crush) plus a command of your own, in a terminal, in the
  project folder of the file, with a short first message. The call of each agent comes from
  its own `--help` (Qwen Code needs `-i` to stay interactive); with MCP switched on, Claude
  Code and Qwen Code get Kladde++'s server for that session only, the others are told the
  command. Unsaved changes are saved first (with a question); in the Flatpak the button
  copies the command line instead – explained in the README and in the preferences.
- Limits: Gemini CLI, Aider, Goose and Crush were not installed here – they start without
  arguments (the first message goes to the clipboard). Of the terminals only Ptyxis was
  there; the calls of xdg-terminal-exec, GNOME Console, GNOME Terminal, Konsole and xterm
  follow their documentation and were tried only with fakes. No real agent and no real
  terminal window was started in the checks (fakes only); not tried in a real Wayland
  session.

## 0.3.2 – 2026-12-07

Release 0.3.2 – the findings of the third and fourth audit before and after 0.3.1 (the
GitHub issues #65, #66 and #68): the remaining actions are greyed while a job holds the
document; an encoding or line ending changed and changed back is unchanged again; „Alle
Vorkommen auswählen“ finds the same places at every document size. The rounds that led to
it follow.

Korrekturrunde AC – the findings of the third audit (low), the GitHub issues #65 and #66, one
commit per issue; each has a test that fails on origin/main of 7 December 2026 (8583667):
ROUND46 (`tools/run-r46.sh`, parts held65, multi65, sp66).

- #65 While „Alle ersetzen“, „Zeilenende umwandeln“ or the undo of a big conversion holds
  the document, also „Mit Kodierung neu laden“, „Kopie speichern unter“, trim and save,
  replace in all documents, indent and unindent, „Alle Vorkommen auswählen“, spaces to tabs
  (all), undo the last cursor, the hex view and „In die andere Ansicht“ are greyed (the tab
  menu too, for its own tab); tried anyway they do nothing.
- #66 An encoding, a BOM or the line ending of a text without line breaks changed and
  changed back is unchanged again (before only after typing and Ctrl+Z); „Überschreiben“
  and „Als UTF-8 speichern“ note the save point too, so a failed write followed by Ctrl+Z
  keeps the document changed.
- #68 „Alle Vorkommen auswählen“ uses GTK's search again in big documents too: the faster
  search of „Alle ersetzen“ (from #65) found other places than in small documents (case
  folding like „straße“/„STRASSE“, decomposed accents, ligatures, „_“ in whole words, CRLF
  in multi-line selections). Same places at every size; with very many places (hundreds of
  thousands) it takes a few seconds again, as in 0.3.1.
- Not tried in a real Wayland session.

## 0.3.1 – 2026-12-07

Release 0.3.1 – everything since 0.3.0 (the GitHub issues #47–#49 and #51–#64, found in two
audits): „Alle ersetzen“ and „Zeilenende umwandeln“ keep the window drawing in big files,
also when cancelled or undone; the search in big files runs in the background; „geändert“
follows undo and redo exactly (also encoding and line ending); no reload into a running
job; a narrower left margin like Notepad++; the AppImage is built on Debian 13. The rounds
that led to it follow.

Korrekturrunde AA – the findings of the second audit before 0.3.1, the GitHub issues
#62–#64, one commit per issue; each has a test that fails on origin/main of 7 December 2026
(9acee0d): ROUND45 (`tools/run-r45.sh`, parts reload62, savepoint63, busy64).

- #62 „Neu laden“ is refused while a background job („Zeilenende umwandeln“, „Alle
  ersetzen“) or the undo of a big conversion runs on the document – from the menu, the tab
  menu, the banner „geändert“ and every other way that reads the file again; the menu
  items are greyed meanwhile and „Überwachen“ waits. Before, the job went on with its rest
  on the newly read text (mixed line endings, matches left unreplaced), and during the
  undo the reload was taken back again.
- #63 An undo back to the saved text no longer forgets a changed encoding, BOM or line
  ending of a text without line breaks (since #60): the document stays changed and closing
  asks; changed back, it is unchanged again.
- #64 During the undo of a big conversion the same actions are greyed as during „Alle
  ersetzen“ (undo, save, reload, line ending, encoding, line commands …) and also „In
  andere Ansicht klonen“; tried anyway they are refused at once. Before they were enabled,
  were refused only after a pause, and line ending and encoding were set without a
  conversion.
- Checked also in a release build (profile `releasechk`) with 20 MB: all ROUND45 checks
  pass; the undo of the conversion 1.27–1.36 s, longest pause 39–45 ms.
- Not checked: a real Wayland session (only the isolated test session); the auditor's own
  module was not run again – its cases are in ROUND45, adapted.

Korrekturrunde Z – the GitHub issue #61 (found in round Y); its test fails on origin/main of
7 December 2026 (bad7bc5): ROUND44 part eol61 (`tools/run-r44.sh`).

- #61 „Zeilenende umwandeln“ in big files no longer freezes the window – neither the
  conversion nor its undo and redo: it goes in blocks, in the background with a message and
  „Abbrechen“ (like „Alle ersetzen“), and undo/redo let the window draw between their
  steps. Measured in a real release build: 3 MB undo 0.18 s (longest pause 33 ms; before
  5.8 s, a second one 64 s), 50 MB undo 3.49 s (longest pause 55 ms), at most 588 MB.
- New: the build profile `releasechk` with the feature `release-checks` – the developer
  checks in a release build (no debug assertions) for time limits; normal builds and the
  packages do not have it.
- Limits: the undo of a big bulk step (replacement or conversion) takes longer in total
  than before because the window draws in between (debug build, 50 MB replacement: about
  3 s instead of 1.1 s); the document is held meanwhile. Not tried with a real Wayland
  session at 50 MB – only in the isolated test session.

Korrekturrunde Y – the findings of the audit before 0.3.1, the GitHub issues #55–#60, one
commit per issue; each has a test that fails on origin/main of 7 December 2026 (efbd527):
the audit's module, adapted, as ROUND43 (`tools/run-r43.sh`, parts eol, redoempty, modsmall,
modflag, modflag2, undo, find, gutter, persist).

- #55 The line ending follows an undo or redo in big documents also when typing at once: it
  is looked for right away in a worker thread, and a line break typed before the answer
  decides it at once (since #53 it was looked for 300 ms later and dropped after typing).
- #60 „Geändert“ follows the save point in both directions: GTK forgets it at the first
  change after saving, so an undo past it showed the document unchanged (also in 0.3.0;
  closing asked nothing). Kladde++ now compares the text with a checksum of the saved one
  after every undo and redo.
- #56 A cancelled „Alle ersetzen“ leaves no step behind: no redo step that changes nothing,
  no Ctrl+Z without effect at the bottom of the history, the right „geändert“ state.
- #57 A bookmark on the line of another symbol of the shared column (hidden block,
  comparison) shows as a small badge on it – the column stays 16 px wide.
- #58 The search bar of a big document sees the whole text again: `\A` and look-behinds
  work from any cursor position.
- #59 … and searches in a worker thread in every direction: longest pause 13–15 ms at 50 MB
  backward, at the wrap and when nothing is found (optimised build; before up to 270 ms);
  58 ms the first time (the copy of the text).
- Limits: undoing „Zeilenende umwandeln“ in a big file is very slow (3 MB: 64 s in the
  optimised build, the same on origin/main and in 0.3.0 by the audit) – not changed in
  this round; the badge was checked by its logic and in the picture, not pixel by pixel.

Korrekturrunde X – the GitHub issues #52 and #53, one commit per issue; the bug #53 has tests
that fail on origin/main of 6 December 2026 (7adc663): ROUND42 parts cancel53 and redo53.

- #52 README and README.de.md: right under the title the preferred way to install (the two
  `dnf` lines for COPR), then one line each for Flatpak, Arch and the AppImage; the intro
  names all four ways; the screenshot placeholder comment is gone.
- #53 Cancelling „Alle ersetzen“ keeps the window drawing: the replacement is recorded in
  small steps that a cancel takes back one per turn (a done replacement stays one undo
  step); in big documents the line ending is no longer looked for in the whole text after
  every undo and redo. Measured at 50 MB (optimised build): longest pause while cancelling
  26 and 28 ms at 50 % and 95 % (before 646 and 1110 ms). Typing (or deleting) right after
  a redo is a step of its own again – GTK had put it into the redone step.
- Limits: the AppImage and the packages were not rebuilt in this round (their recipes did
  not change); the Flatpak was built and checked, not installed.

Korrekturrunde W – the GitHub issues #47–#49 and #51, one commit per issue; each has a test
that fails on origin/main of 5 December 2026 (943df4a): ROUND42 parts in `tools/run-r42.sh`
(gutter51 at scale 1 and 2, seq47, end48) and `tools/check-appimage46.sh --start`.

- #51 The left margin is as narrow as in Notepad++: one column for bookmarks, the markers of
  hidden lines and the symbols of a comparison (before: an extra, almost always empty column, and GtkSourceView's
  own mark column that drew every bookmark a second time), 4 px instead of 6 px on each side
  of the line numbers. Measured (156 lines, scale 1): 113 px before, 73 px now; at scale 2:
  146 device pixels. New setting „Lesezeichenspalte“ (view menu and preferences, all 26
  languages); „Änderungsverlauf“ in the preferences, and switched off its bar leaves too.
  The second view (F8) had an 8 px wide number column until the number of digits changed.
  `tools/i18n_add.py` and `i18n_lang.py` no longer empty plural entries or put English over
  translated help texts.
- #48 „Alle ersetzen“ froze 2.7 s at its start in 50 MB – not because of the cancelled
  replacements, but because the cursor was near the end: setting the search searched from
  there with GtkSourceView (2.7 s) and counted the place of the match (0.76 s). In big
  documents the search bar now uses Kladde++'s own engine from the cursor and counts the
  place in a worker thread: 58 ms.
- #47 A cancelled replacement is taken back with GTK's undo, and a small marked step drops
  its redo step; undo and redo pass over that step whatever comes between (before: only
  while no real edit lay in between, and each empty step cost about a second). Also when
  typing right after a redo, one undo takes back only the typed text.
- #49 The AppImage is built on Debian 13 with GTK 4.20, libadwaita 1.8 and wayland 1.24
  built from their release tarballs: it needs glibc 2.39 (before 2.42) and starts in fresh
  Debian 13 and Ubuntu 24.04 containers.
- Limits: a cancel now holds the window while GTK takes the pieces back (debug build, 50 MB:
  0.74 s at 50 %, 1.24 s at 95 %; before, with the empty step, about 70 ms); the AppImage
  was not tried on a real Debian or Ubuntu desktop – only in containers under Xvfb (X11);
  the widths were not compared with a running Notepad++.

## 0.3.0 – 2026-12-05

Release 0.3.0 – everything since 0.2.0 (the GitHub issues #24–#46): packages for Fedora
(COPR, RPM), Arch Linux (AUR) and an AppImage, a signed Flatpak repository with updates
inside the app, safer saving of shared files, fast „Alle ersetzen“ in big files, and many
fixes. The rounds that led to it follow.

Korrekturrunde U – the GitHub issues #42–#46, one commit per issue; each has a test that
fails on origin/main of 5 December 2026 (70de266): ROUND41 parts in `tools/run-r41.sh`,
the scenario `restart44` of `tools/run-r40.sh`, `tools/check-copr42.sh`,
`tools/check-packages41.sh`, `tools/check-appimage46.sh`.

- #42 COPR's `make srpm` works in a clean Fedora builder: `tools/make-release.sh` creates its
  work folder and takes cargo from the system when there is no rustup. `tools/check-copr42.sh`
  runs it exactly like COPR in a fresh container and rebuilds the SRPM without network
  (release checklist).
- #43 „Alle ersetzen“ with „In Auswahl“ takes the background way of #34 (progress,
  „Abbrechen“); undo and redo of a bulk step are quiet whichever way they come (GTK's own
  Ctrl+Z, MCP, macros). Measured in the optimised build: 50 MB in a selection 1.97 s, its
  undo 1.09 s; the undo in 10 MB 0.23 s (+2 MB) – before 6.9 s frozen and more than 1.5 GB.
- #44 „Neu starten“ after an update asks the questions of ending first (running command,
  unsaved hex windows and project panels; „Abbrechen“ offers it again) and cancels a running
  replacement before the session is written – also when the program ends.
- #45 „Abbrechen“ of a replacement is always in sight (a message of high priority and a button
  in the search bar); a cancelled replacement leaves no step that redo could bring back.
- #46 The RPM leaves a repository file of `dnf copr enable` alone (it only writes its own copy
  where there is none, and only removes that, unchanged); its `%changelog` comes from this
  file (`tools/rpm-changelog.py`), COPYING is in it; PKGBUILD with a maintainer line; the
  AppImage uses the system's style. README: what the AppImage needs from the system (glibc
  2.42 or newer and the graphics, display and font libraries), the bundle's remote
  `kladde-origin`.
- Limits: the window pauses about 0.3–0.4 s (optimised build) when „In Auswahl“ is switched on
  or the search runs over a 50 MB selection – not part of #43, not changed; GTK cannot drop a
  history entry, so a cancelled replacement leaves an empty step that undo and redo pass over
  (also several in a row); the AppImage needs glibc 2.42 (built on Fedora 43) – older systems
  such as Debian 13 use the Flatpak; the live `.flatpakrepo` on gh-pages and the COPR build
  itself were not touched (no uploads).

Runde T – distribution and updates, the GitHub issues #39–#41, one commit per issue.

- #41 Packages besides the Flatpak: an RPM for Fedora 43+ (COPR `lufi77/kladde`; the RPM
  brings the COPR repository file, so a downloaded RPM gets updates too), an AUR package
  and an AppImage (Wayland and X11, update information for AppImageUpdate, about 50 MB) –
  all built offline from the release tarball and a tarball of vendored crates.
  `tools/make-release.sh` makes every artifact of a version reproducibly in one folder;
  `kladde --paths` shows the folders of an installation. README: Fedora with COPR first.
- #39 `tools/publish-flatpak-repo.sh` builds the signed Flatpak repository for GitHub Pages
  (branch `stable`, static deltas, old builds pruned), a bundle that adds the repository,
  and the `.flatpakrepo`/`.flatpakref` files. README: install with one click or one command.
- #40 Installed from that repository, Kladde++ offers updates through the Flatpak portal:
  a quiet notice, the update with progress, then „Neu starten“ – the session with unsaved
  tabs survives. No network permission; silent outside the Flatpak; a setting switches it
  off; MCP and macros cannot trigger it.
- Tests: `tools/check-packages41.sh` (Fedora 43/45 and Arch in rootless podman containers:
  offline rebuild, rpmlint, install, upgrade, removal, makepkg), `tools/check-paths41.sh`
  (/usr and AppImage), `tools/check-flatpak-repo39.sh` (throwaway key, local repository,
  own Flatpak folders), `tools/run-r40.sh` (a mock portal on the isolated bus).
  `tools/isolated.sh` can add an X11 display (`KLADDE_ISOLATED_X11=1`).
- Limits: the packages need a release tag that contains `packaging/` (v0.2.0 does not); the
  COPR build itself, the AUR upload and GitHub Pages were not run (no uploads); the update
  through a real Flatpak portal and remote was not tried – only with the mock portal; the
  portal gives no version number, so the notice names none.

Korrekturrunde S – the GitHub issues #32–#38, one commit per issue; each bug has a test that
fails on origin/main of 4 December 2026 (ROUND39 parts in `tools/run-r39.sh`, unit tests in
`src/audit39.rs`, `tools/check-owner39.sh`, `tools/check-env37.sh`, `tools/check-writes33.py`,
`tools/mcp-selftest.sh`).

- #32 One write path for the person's files (`textio::write_user_file`): saving, „Kopie
  speichern“, the hex view, „In Dateien ersetzen“ and its undo, export and session/project
  files keep owner and group of another user's group-writable file and leave a file intact
  on a full disk. `check-writes33.py` finds any other direct writer.
- #33 The single „Ersetzen“ (also as a macro step) expands `$1`, `$&` and `${name}` like
  „Alle ersetzen“, MCP and „In Dateien ersetzen“ – one preparation, one engine.
- #34 „Alle ersetzen“ in big documents: no rescans of the search contexts per change, blocks
  of neighbouring changes, progress and „Abbrechen“, one undo step, counting in a worker
  thread. Measured on 50 MB with 783 726 lines (checkopt build): 8 080 replacements 0.37 s,
  783 726 regex replacements 1.9 s, each undo below 2 s, longest pause 62 ms.
- #35 Broken bytes are U+FFFD everywhere outside their document (results, their copy, MCP
  read/find); MCP write-back keeps them in unchanged lines; cut and paste in the same
  document keeps them.
- #36 compare_documents names the mode in English; an invalid expression is told apart from
  a cancelled search by its error code; „In Dateien suchen“ names its real limit (20 000);
  replace_range with the end before the start is an error; the debug info placeholder is
  translated.
- #37 MCP find reports when PCRE2 gives up and needs memory for the text only; MCP text
  tools ask before writing a line above the long-line limit (like opening a file, #7).
- #38 HOME, XDG folders and TMPDIR with „..“ are normalised at the start; the colour scheme
  check looks at the name only.
- Tests: the MCP self test expects the English mode name of #36; `write_in_place` (unused
  since #32) is gone.
- Limits: #34's limits are measured in the checkopt build (release optimisation with the
  checks), not in a plain release build; the progress message and its „Abbrechen“ button
  are checked through the same cancel function, not by clicking. #38: renaming a tab and
  the backup folder with „..“ in the XDG folders (failures of the audit) are not tested on
  their own.

Korrekturrunde R – the GitHub issues #24–#31, one commit per issue; each bug has a test that
fails on v0.2.0 (ROUND38 parts in `tools/run-r38.sh`, two of them with real keys through
mutter's RemoteDesktop API; unit tests in `src/audit38.rs`; `tools/check-owner38.sh`;
`tools/mcp-selftest.sh`).

- #24 Saving a group-writable file of another user keeps its owner and group: Kladde++ then
  writes in place like GIO – only after the new content was written completely to a
  temporary file, so a full disk still leaves the file intact (#11).
- #25 Every visible label is translated (the save question's "Discard", the MCP permission
  and confirmation dialogs, 56 more texts); the check for untranslated texts also finds
  dialog answers, labelled fields and German words outside its old word list.
- #26 A macro with a search step no longer moves to the next match while it plays: playing
  it twice replaces the next two matches, "until the end of the file" replaces all of them
  (a=1 … e=5 → a->1 … e->5, like Notepad++).
- #27 Text an MCP client selects never reaches the middle-click selection (PRIMARY); only the
  person's own selections do.
- #28 Every guessed encoding is announced; a guessed legacy encoding offers "Reload as UTF-8
  (keep broken bytes)". Mostly-UTF-8 files open as UTF-8 already with one valid character per
  two broken bytes (before: three per one).
- #29 The placeholders of broken bytes (U+EF80–U+EFFF) stay apart from real text: typed or
  pasted characters of that range become U+FFFD instead of raw bytes, copying gives U+FFFD,
  another encoding warns and saving in it asks, the hex view counts a placeholder as one byte.
- #30 A refused MCP connection and the tool titles of `tools/list` are English.
- #31 F1 opens "About Kladde++" in the Notepad++ profile (as in Notepad++) and the help in the
  GNOME profile; the help page and FEATURES say so.
- Tests: the MCP self test works again inside `tools/isolated.sh` (its socket path was too
  long and lay below a hidden folder – it had ended with a traceback that `regress.sh` did not
  count); a self test without "ALL PASSED" now counts as a failure.
- Limits: copying lines of the search results panel and MCP reading a document with broken
  bytes still give the placeholders (#29). The MCP approval dialog's heading is checked only
  statically, not in the GUI (#25).

## 0.2.0 – 2026-12-04

Korrekturrunde P – the GitHub issues #11–#21, one commit per issue; each bug has a test that
fails on v0.1.0 (ROUND37 parts in `tools/run-r37.sh`, unit tests `i11_`–`i21_` in
`src/audit37.rs`, `tools/check-appdata37.sh`, `tools/check-env37.sh`).

- #11 Saving on a full disk never empties or half-overwrites a file any more: one safe write
  (atomic, or in place for hard links after the new content was written to a temporary file
  and room reserved; the old content is put back if writing still breaks off) for saving,
  "Save a Copy" and the hex view. The message says the truth – unchanged, incomplete
  (save elsewhere), or unclear after a time-out.
- #12 MCP `run_command` has an explicit allow-list without any clipboard command
  (`cut-line`, `bookmark-cut/-copy/-paste` left out); a test tries every command of the
  window through MCP and compares the clipboard.
- #13 A file deleted outside Kladde++ counts as unsaved: notice, closing and quitting ask
  ("file deleted or moved"), the session and closed tabs keep the text.
- #14 Write-protected files open read-only with a notice and "Edit Anyway"; every save error
  offers "Save As…"; a write-protected file is never replaced by a rename.
- #15 `$&` in a regex replacement is the whole match (like Notepad++).
- #16 A UTF-8 file with a few broken bytes opens as UTF-8 (not Windows-1252); the broken
  bytes stay byte for byte when saving, a notice offers "Reload As…".
- #17 `tools/gen_appdata.py` takes version and date from Cargo.toml and CHANGELOG.md and
  refuses unknown arguments (before, `--help` rewrote the files).
- #18 The tests no longer depend on where the cache folder lies (below /tmp, with ".."),
  regress.sh runs `cargo test --no-fail-fast` and ends with 1 on any failure, no real user
  name in the code, the guard checks work with a cache below /tmp.
- #19 MCP answers are English throughout (path checks, decoding, limits, invalid regular
  expressions); the interface stays localised.
- #20 README/README.de: a comparison with Notepadqq 2.1.1 and NotepadNext 0.15, every cell
  linked to its source; rows that could not be backed are left out and named.
- #21 New interface languages Arabic (right to left; the text area stays left to right),
  Chinese (Traditional), Hungarian and Greek – 26 in total, machine translated and marked as
  such (also in the About dialog).
- Limits: the comparison table (#20) is a snapshot of 4 December 2026. The four new
  catalogues (#21) were checked automatically and in the GUI (untranslated texts, cut-off
  buttons, right-to-left layout), not by native speakers.

## 0.1.0 – 2026-12-04 (first public release)

Since the project is on GitHub, every change goes through an issue
(<https://github.com/luff-biz/Kladde/issues>), one commit per issue ("Fix #N: …").

- #1 Reload and "Reload with encoding" work again for open files (the hard-link check found
  the tab itself); internal markers never reach the person.
- #2 Bytes typed in a hex window while its file is being saved stay "modified".
- #3 A background "Übernehmen" of the hex view is discarded when the bytes changed meanwhile
  (a change counter instead of the length of the undo list).
- #4 Quitting with "Save" during a hex "Übernehmen" waits for it and then quits; closing the
  tab with "Discard" cancels the running job.
- #5 "Trotzdem übernehmen" after a change of the line ending gives the bytes the document's
  line ending (no CRLF under an LF state).
- #6 MCP `close_document` answers only after the tab really closed (the hex question comes
  first); "modified" is cleared only right before closing.
- #7 A file with a very long line (default above 1024 KB, Preferences → Files) asks before it
  opens: restricted (read-only, no line wrapping), as hex only, or normally.
- #8 UDL comment codes 01 (continuation) and 02 (end of the line comment) are read, used and
  written back.
- #9 Interrupted runs leave nothing behind (SIGTERM to the tests, SIGKILL to
  tools/isolated.sh); exports never contain the highlighted bracket pair at the cursor (the
  cause of the flaky ROUND30 colour comparison).
- #10 The static write check finds OpenOptions, rename, remove_file and more, and accepts only
  typed, verified exceptions; two session writes refuse in further instances themselves.
- Limits: a hex change in a 2 MB line opened "normally" still pauses the window about 460 ms
  (the text view lays the line out again) – the question of #7 is the protection. A 3 MB
  CRLF document with the hex view open, switched to LF and then "Trotzdem übernehmen", made
  the test compositor drop the connection (also before these changes; not solved).

## Korrekturrunde N – temporary files, and the audit of Paket I

- Temporary and build files never in the project (it may lie in a synced folder such as
  Nextcloud): `tools/cargo.sh` builds into `$XDG_CACHE_HOME/kladde-target` and gives the tests
  `$XDG_CACHE_HOME/kladde-tmp` (default `~/.cache/…`, the local disk); `.cargo/config.toml` no
  longer points TMPDIR at `app/.tmp`; isolated runs, the check scripts and the unit tests put
  their folders there with the PID in the name; a folder whose process is gone (killed by
  `timeout -k` or SIGKILL) is deleted at the next start; isolated.sh and regress.sh clean up in
  traps; the 25 000-file tree of a unit test is deleted right after it (a drop guard);
  regress.sh fails on any new `kladde-*` in TMPDIR, /tmp, /var/tmp or the project. The Flatpak is
  built with `tools/flatpak-install.sh` (flatpak-builder's folders in the cache). The old files
  in `app/.tmp` were left alone (another session cleans them up).
- `cargo test` of every target builds again (the launcher's tests used the test folder module it
  did not have); regress.sh runs `cargo test` without `--bin`.
- README: the facts about Notepadqq and NotepadNext as their release pages show them (as of
  4 December 2026) instead of "slowed down or stopped".
- Exact provenance instead of "contains no Notepad++ code": the program code was written
  independently (clean room with respect to NotepadNext), no Notepad++ program code; the default
  colours and some schemes are converted from Notepad++ and nppThemes – README, THIRD-PARTY,
  CONTRIBUTING and the About dialog in every language.
- "Kladde++ Klassisch (dunkel)" has an own palette (no colour of Notepad++'s GPL-2-only dark mode
  theme / Zenburn, every text colour at least 4.5:1).
- About dialog: the colour schemes' licence is GPL-3.0-only. The licence texts of the 177 crates
  of the Linux build are shipped (`THIRD-PARTY-LICENSES.md`, also in the Flatpak); crates built
  only for other targets are no longer listed.
- Reporting ways: GitHub's private vulnerability reporting and issues only; a release checklist
  reminds to switch private reporting on. SPDX lines in the two wrapper scripts.
- Translations: Russian "missing tabs", the UDL fold fields as start/end (ru, fr, es, it, pt,
  pt_BR, nl). Plural forms (ngettext, `crate::trn!`) for 42 counting texts in all 22 languages,
  with the plural rules of each language (Russian, Ukrainian, Polish, Czech: three forms).
- The chosen colour scheme is shown as the row's wrapping subtitle (it was cut off in Russian
  and Japanese).
- Checks: `tools/check-tmp34.py`, `check-round35.py`, `check-scheme35.py`,
  `gen_crate_licenses.py --check`, `check-license.py` (wrappers, crate texts), ROUND35
  (scheme in ru/ja/de/en, langpref), `tools/check-lang35.sh` (language chosen in the preferences
  → the next start speaks it), unit tests `n9_*` (plural rules against the catalogue headers,
  the forms, the .mo files) and `testdir`. Before the changes (a copy of the sources before this
  round): the static checks failed (13 of 14 in check-round35, 3 in check-scheme35, 5 in
  check-license), the scheme value was cut off.
- Limits: the counts in the colon style of the earlier Slavic translations ("файлов: 3") were
  kept – they fit every count. Machine translations, not read by native speakers. The facts
  about the other editors can change; they carry their date.

## Korrekturrunde M – audit of Korrekturrunde L

- Hex view of a document: a change of encoding, BOM or line ending (menu, status bar,
  .editorconfig, „Als UTF-8 speichern“, reloading – every way, through one counter of the
  document's format) marks the bytes as old like a text change; „Trotzdem übernehmen“ reads
  them in the encoding they were made in. Before, the bytes were read in the new encoding
  (garbled text) and the program could stop.
- Quitting with a project panel whose file can't be written asks („Speichern unter …“,
  „Verwerfen und beenden“, „Abbrechen“) instead of refusing to quit.
- Hex windows belong to the application; quitting, closing the main window and closing the
  document's tab ask for bytes not applied or saved (like documents). A hex window of a
  file says that its unsaved bytes have no emergency copy.
- Hex files are saved in the background with the time limit of saving; a failed backup
  asks („Ohne Sicherung speichern“); a file saved anew by another program (new inode)
  offers „Überschreiben“ besides „Neu einlesen“.
- Big „Übernehmen“ of a document (changes far apart, „Trotzdem übernehmen“ of 100 MB) is
  prepared in the background (line comparison) and applied as the changed lines only –
  longest pause of the window 23–56 ms (before 1.1 s and 2.2 s), one step of undo.
- „Alles einklappen“ with very many blocks folds in portions (outermost first): the MCP call
  returns in a few ms, longest pause 35 ms (before 340 ms in a debug build).
- UDL export in Notepad++'s own coding (values with blanks and leading quotes in quotes,
  "((" quoted, one code per value, end of line as "((EOL))"); a file without the private
  "kladdeExact" attribute comes back the same; Notepad++'s `00" 01\ 02"` stays readable.
- Unit tests write only below one folder of the test process (deleted at its end), never
  at a fixed /tmp path; every isolated run has its own TMPDIR (deleted with it); the MCP
  self-test deletes its folder; `tools/regress.sh` fails on a new /tmp/kladde-*.
- The guard of the checks ignores sync clients' temporary and log files and never watches
  /tmp, /var/tmp, /dev/shm or the runtime folder; its limits are in the README.
- Debug info: folders outside the home folder only as a placeholder, bus names of
  non-public services as "<Name>", user and computer names replaced only as whole words.
- Writing is checked centrally: the switches of -fullReadOnly/-fullReadOnlySavingForbidden
  are process-wide (a worker thread saw "allowed" before – the autocompletion import
  stored files in such a run); every function that writes asks the central check or names
  who does (`tools/check-writes33.py`). A -fullReadOnly run that is the only window says
  "-fullReadOnly", not "weiteres Fenster".
- Name: the name check reads the decoded text of every catalogue (22 languages); the MCP
  title is "Kladde++ Texteditor" (server name "kladde" unchanged).
- Corrected: hex and normal saving keep the inode of a file with hard links (GIO writes it
  in place) – the earlier note said otherwise.
- The load check of „Nächste Änderung“ waits for the change history of the edit before it
  measures, waits for the cursor instead of a fixed 400 ms and takes the best of five.
- Checks: `ROUND33_<part>` (hexenc, wsquit, hexquit, hexsave, hexbig, fold, ro),
  `tools/check-tmp33.py`, `check-writes33.py`, `check-docs33.py`, `check-guard33.sh`, the
  name-check fixture `tools/testdata/name33`, unit tests in `src/audit33.rs` and
  `debuginfo.rs`. Before the changes (a copy of the sources before this round): hexenc 9
  failures and a crash, wsquit 3, hexquit 7, hexsave 4, the static checks failed.
- Limits: hex bytes of a file still have no emergency copy (only the hint). A big
  „Übernehmen“ compares lines – a 100 MB file of one single line is replaced as a whole.
  The guard sees only new names. Values that Notepad++'s coding can't hold (a quote
  followed by a blank inside a word) still use "kladdeExact".

## Paket I – project description for GitHub and translations

- README in English (start page) and German, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT,
  TRANSLATING, THIRD-PARTY, LICENSE (GPL-3.0-or-later), SPDX headers in the sources; this
  changelog and `docs/FEATURES.md` were split off the old README.
- All project addresses point to https://github.com/luff-biz/Kladde (kept in one place:
  `repository` in `Cargo.toml`, read by the program through `CARGO_PKG_REPOSITORY`).
- Interface translated into 20 more languages (fr, es, it, nl, pl, pt, pt_BR, cs, sv, da,
  nb, fi, tr, ru, uk, ja, zh_CN, ko, hi) plus a non-canonical Klingon fan translation (tlh).
  The first version of every translation was made by machine; the long help pages stay
  English outside German and English.
- Language choice in the preferences (default: the system language). A language chosen
  there (or with `KLADDE_LANG`) is passed on to GTK and libadwaita too (`LANGUAGE`), so
  their own texts follow it where the runtime has their catalogs.
- The preferences dialog is wider (800 px) and the page titles "Keyboard Shortcuts" and
  "Context menu" got shorter translations where they did not fit the page switcher.
- The names of the own colour schemes, the "automatic" scheme entry and the MCP mode line
  are translated.
- Twelve bundled Notepad++ themes were removed because their licence is not GPL-3.0
  compatible or not provable (see THIRD-PARTY.md).

## Earlier rounds (limits noted per round)


- Round 21 (Paket E and the audit of Paket C) – limits:
  - The source language is German (the msgids are German, `po/de.po` is complete with
    msgstr = msgid); English is the translation. Other languages get English. Kladde++ reads
    the .mo files itself (GNU format) instead of calling gettext() through gettext-rs, so it
    works without an installed system locale; the files and tools are the usual gettext
    ones (xgettext-style .pot, msgfmt, msgmerge-compatible .po).
  - Texts that come from GTK and libadwaita themselves (e.g. the clear button of a search
    field, the close button of a tab) follow the system language through GTK's own
    catalogs, not Kladde++'s choice.
  - The English check opens 13 dialogs and all menus; dialogs that need a special state
    (e.g. the replace preview, the session questions) were checked in German only.
  - Accessibility: names are given to icon buttons and checked; the reading with a real
    Orca and the complete tab order of every dialog were not tested with a screen reader.
  - HiDPI was checked at scale 2 in the headless compositor, not on a real HiDPI screen;
    fractional scales (1.25, 1.5) were not checked.
  - The classic menu bar: the menus Kodierung, Sprache, Einstellungen, Fenster and Hilfe
    were added to the main menu too (so both offer the same commands).
  - Teil 0: 0a–0h have unit tests that failed before (.tmp/before21-unit.txt, 7 of 7; the
    90 KB bomb took 25 s) and GUI checks (ROUND21, 19 of 19); 0i: the ROUND19 checks now
    work in the data folder (same file system as the trash), the MCP half-close test waits
    for the final state, `tools/isolated.sh` shows the compositor's last messages when it
    stops; the order independence of the cancel test was done in round 20. A damaged
    settings.json was already handled in round 20; new is the field-wise loading (one
    invalid value keeps all others).
  - Renaming: a rename onto an existing name is refused atomically (renameat2
    RENAME_NOREPLACE; without it a hard link plus removing the old name for files); tabs
    are found by device and inode or the real path (roots reached through a link) and are
    watched at the new place. The folder sidebar reads a folder again after a burst of
    outside changes (GtkDirectoryList stops following it otherwise); round 23: the folders
    that were open are opened again afterwards.
- Round 22 (correction round after Paket E: audit of Paket D) – limits:
  - Every item has a test that failed before (.tmp/before22-unit.txt: 7 of 7 unit tests;
    .tmp/before22-gui.log: 20 GUI checks) and passes now (`audit22` 8 unit tests,
    `ROUND22` 25 of 25 GUI checks; the run has a memory guard, `tools/memguard.sh`). Two
    scaffold mistakes were corrected in the tests: the hard-link test looked for „Done“
    while the manifest writes „done“, and the change-history test changed the empty piece
    after the last line break as a 5001st line.
  - Hidden lines: Kladde++ reveals a block before an edit touches it; Notepad++ in some
    cases (Ctrl+Rück) stops at the block border instead – Kladde++ shows the block and
    lets the edit happen (the person sees what changed, undo brings it back).
  - The UDL import checks the patterns with GRegex; GtkSourceView additionally combines all
    patterns of a context into one for speed – when that combined pattern is too large it
    warns on the terminal and highlights a little slower, but correctly.
  - Saving no longer waits for the change history; the half-written-file recognition
    covers in-place writes (files with several hard links) – atomic writes never leave
    half files.
  - Path completion: a worker thread that hangs on a dead network folder stays until the
    folder answers (the window does not wait; a note is shown after 3 s).
- Round 23 (Korrekturrunde G: audit of Paket E) – limits:
  - Every item has a test that failed before: `audit23` (10 unit tests,
    .tmp/before23-unit.txt and .tmp/before23-p9.txt – the old .editorconfig search took
    18.7 s and 1 GB), `ROUND23` (10 GUI checks; before: .tmp/before23-gui.txt – the memory
    guard stopped the old build at 2 GB – and .tmp/before23-gui-b.txt), the static
    translation check (.tmp/before23-untranslated.txt: 20 texts) and
    `tools/check-tmpfs23.sh` (.tmp/before23-tmpfs.txt: C4/C5/0h failed on a tmpfs). The
    sidebar check expanded „inner“ too early at first; with the corrected check the old
    behaviour fails (.tmp/before23-sidebar.txt) and the new one passes.
  - Memory leak: a new menu model on the main menu button made a new popover each time
    that GTK never freed (≈ 370 KB per `shortcuts::apply`). The main menu and the menu bar
    are now built again only when something they show changed (profile, keys, macros,
    commands, language); 200 calls: +0.4 MB (before +74 MB). Filling the same menu object
    again was tried and is worse (GTK keeps the pages of the old submenus).
  - „Umwandeln“/the EOL command: the conversion now changes only what differs (LF→CRLF
    inserts „\r“, CRLF→LF removes it); the old delete-and-insert of every break made
    one undo step give garbled text. After undo/redo the tab's line ending follows the
    text again when all its breaks are of one kind.
  - Menu mnemonics: Alt+letter of every menu of the classic menu bar (in the language in
    use, also „Alt+?“) is reserved – also for saved commands and macros (their key is
    dropped with a note).
  - Tests and tmpfs: `tools/isolated.sh` now gives each run its own HOME on the same file
    system as the test files (GLib uses the home trash only for files on the device of
    HOME); `KLADDE_ISOLATED_BASE` places a run elsewhere (the tmpfs check). The unit test
    of round 22 no longer depends on a process-wide write block (the block is per folder).
  - The check E4 of ROUND21 (shortcut window per profile) used to pass unconditionally; it
    now compares the overview of both profiles with the real accelerators (as ROUND23).
  - The key test `keymap_with_gtk` checks German messages and is run in German only.
  - Not done: the closed-tab entries with text have no size limit of their own (many
    large closed unsaved tabs make the session file large); the bidi rule refuses names –
    it does not offer to remove the characters.
- Paket F – limits:
  - Tests: unit tests in `links`, `backup`, `wordchars`, `cmdline` and `audit24`; the GUI
    checks `ROUND24` (38 checks, nothing is handed to the desktop: `tools/isolated.sh`
    sets `KLADDE_TEST_NO_LAUNCH`) and `tools/check-cli24.sh` (13 checks with real starts of
    Kladde++). The opening of a link by the portal itself, the file manager of „Enthaltenden
    Ordner öffnen“ and a real print were not run (no portal in the isolated runs); the
    Ctrl+click/double click gesture is attached and its target checked through the same
    function, not by a synthetic mouse event.
  - `-udl=` is covered by the parser test and the code path, not by a run with an imported
    language; `-quickPrint` was not run (a print dialog would wait for a person).
  - New commands have no default keys (Notepad++ defaults for them were not taken over
    without being able to check them); they can be given keys in Einstellungen →
    Tastenkürzel (with the conflict check, including the menu mnemonics).
  - Word characters change double click, Ctrl+←/→, smart highlighting and whole-word
    search; GTK's own word movements elsewhere (e.g. Ctrl+Backspace) keep GTK's rules.
  - ISO-8859-1 is read as Windows-1252 (the WHATWG rule of encoding_rs), so the new
    document encodings offered are UTF-8, UTF-8 with BOM, Windows-1252 and ISO-8859-15.
  - Undo/redo now insert the text exactly as it was (also when GTK's own Ctrl+Z runs) –
    before, undoing a change of a mixed CRLF/LF text could turn CRLF into the document's
    ending.
- Paket G – limits:
  - Tests: unit tests in `spelling`, `tags`, `funclist` (26 languages, nesting, time
    limit), `export`, `cliphist`, `viewdraw`; the GUI checks `ROUND25` (32 checks, with
    the memory guard: highest about 435–570 MB with the 100 000-line documents).
  - libspelling is loaded at run time (`dlopen`), not linked: the system has no
    development files of it here. A suggestion or „Ignorieren“ can only be picked from the
    context menu (libspelling's own rule: its actions are enabled only with a word under
    the cursor). The Flatpak builds libspelling 0.4.10; its dictionaries are those of the
    GNOME runtime (hunspell) – other languages need a dictionary package on the system, or
    in the Flatpak an extension, which Kladde++ does not ship.
  - The clipboard history takes another program's text (when switched on) only when Kladde++
    gets the focus; copies made in another program while Kladde++ keeps the focus are not
    seen (Wayland).
  - The function list parsers are patterns per line (like Notepad++'s), not real parsers:
    unusual formatting (a function signature over several lines, macros) can be missed.
  - Export: the colours are those GtkSourceView applied (the colour scheme); Kladde++'s own
    marks (search, style marks, spelling) are not exported. The RTF uses one font.
  - Auto-closing tags is off by default (like Notepad++); the tag pair is looked for within
    256 KB around the cursor; the context of a typed `>` is read from 64 K characters
    before it.
  - Two older internal limits fell on the way: the extractor of the translations now also
    finds submenu titles (e.g. „Mehrfachauswahl“ was not translated before), and the
    one-time rotation of settings.json is remembered per folder (tests in parallel).
- Round 26 (Korrekturrunde H: audit of Paket F) – what changed and its limits:
  - **No write through symbolic links**: every file Kladde++ writes itself – backups
    (simple and verbose), settings.json, the session, the manifest and copies of „In
    Dateien ersetzen“, copies, keys/macro/theme files – goes through one atomic
    routine that never follows a link: a link at the target is replaced by a file of its
    own, its target is never touched (before, a planted `datei.bak` link overwrote its
    target with the backup). Only saving a document the person opened goes to a link's
    target (unchanged). (Round 28 changes this for the person's configuration files: see
    there – a settings.json linked into a dotfiles folder gets the change at its target.)
  - **Verbose backups never overwrite**: the stamp has milliseconds
    (`datei.YYYY-MM-DD_HHMMSS.mmm.bak`), the copy is created with „no replace“ (renameat2
    RENAME_NOREPLACE) and gets a counter (`…mmm-2.bak`) when the name is taken; the
    cleanup knows the old and the new names and sorts by stamp and counter.
  - **-fullReadOnly / -fullReadOnlySavingForbidden are tight**: one check
    (`fileio::fs_writes_blocked`) is asked by saving, save as, „Kopie speichern unter“,
    export, backups, rename and trash (tab menu, Datei menu, sidebar), new file/folder in
    the sidebar, „In Dateien ersetzen“ (preview, writing and `replacefiles::apply` itself)
    and its undo, and saving a session file. Checked by running all ~275 commands of the
    table plus the tab commands on a read-only tab: no file changes, nothing goes to the
    trash (the print dialog is left out of that run – it waits for a person).
  - **Options of a whole run start an own Kladde++**: -fullReadOnly,
    -fullReadOnlySavingForbidden, -notabbar and -titleAdd (like -nosession, -multiInst,
    -openSession, -settingsDir) never go to a running main Kladde++; `--help` says so.
  - **Sorting is n log n**: the line endings are given back through a map of the old
    lines (before: a search per line – 100 000 lines took 73 s); the lines of the range are
    read with one call. 100 000 lines: 143 ms with release optimisation (checked with the
    profile `checkopt`: release optimisation with the developer checks), 478 ms in the
    debug build.
  - **Links**: invisible and direction characters (U+200B–U+200F, U+202A–U+202E, U+2060,
    U+2066–U+2069, U+FEFF) end a link, and a link that contains one is not opened (a note
    says why); `mailto:` keeps only the address, `subject` and `body` (`attach`,
    `attachment` and everything else go); `file://` only for this computer (empty host or
    `localhost`); at most 8 KB for a link and for the address of „Im Internet suchen“; the
    tooltip of a link shows the address as it is opened – a host with non-ASCII letters in
    punycode (`xn--…`).
  - **-r**: at most 20 000 folders and 5 s (besides 1000 files), never into links to
    folders (no loops) or onto another file system; runs in a worker thread, the question
    for many files and a note when it stopped early come afterwards.
  - **Command line values**: -titleAdd without control, invisible and direction
    characters; an empty `-settingsDir=` is an error; `~` at its start is expanded; `-p`
    with a value that is no number from 0 says so.
  - „Kopie speichern unter“ onto the tab's own file is a normal save (backup, the checks
    of saving, the tab is then saved).
  - The new orders of sorting and „Leerzeichen in Tabs (alle)“ are recorded in macros
    (and may be run by MCP's run_command like the other text commands).
  - `tools/check-tmpfs23.sh` leaves nothing in /tmp (its pictures go to .tmp) and removes
    older `/tmp/kladde-tmpfs.*` folders of this user.
  - Tests: `audit26` (7 unit tests that failed before, .tmp/before26-unit.txt), `ROUND26`
    (3 GUI checks; before: .tmp/before26-gui.log), `tools/check-cli26.sh` (before:
    .tmp/before26-cli.txt), the tmpfs check (before: 6 folders left, .tmp/before26-tmpfs.txt).
  - Not done in round 26 (done in round 27): the backup folder's subfolders were created
    with `create_dir_all`, which followed a link to a folder put inside the backup folder.
    (The README of round 26 also counted exports among these files – they used GIO's
    replace, which follows a link like saving; round 27 makes that the rule for exports.)
- Round 27 (Korrekturrunde I: audit of Paket G) – what changed and its limits:
  - **Closing tags only when typed**, only in markup (see XML/HTML tags above); the list of
    typed `>` belongs to each document (two documents typed into at once mixed them up).
  - **Export with little memory**: 11 MB of Rust – before the export itself took about
    +460 MB on top of GtkSourceView's highlighting, now +0 MB; GtkSourceView's own
    highlighting of the whole document (needed for the colours, it stays) costs about
    +350 MB in the debug build. A 1 MB line: longest pause 20 ms (the progress is a toast
    – a dialog took the focus, and giving it back made GTK lay out the long line again).
  - **Emergency copies** every 3–5 s (see the session above): after SIGKILL, SIGSEGV,
    SIGABRT and SIGBUS during non-stop typing 2–3 s were lost (before: everything since
    the last session save, up to 30 s – with "Sitzung wiederherstellen" off all unsaved
    tabs). No handler for SIGSEGV/SIGABRT/SIGBUS: it could only write bytes prepared
    beforehand (async-signal-safe: no allocation, no locks, no GTK); keeping every text
    prepared would mean a second copy after every key press, and the heap may be broken
    then – the copies written every few seconds are those prepared buffers.
  - **Export targets**: the source and files open in Kladde++ are refused (also through a
    link or another path: same device and inode); CR-only line ends are lines; NUL becomes
    U+FFFD in HTML.
  - **Tags and function list linear** with a time limit that really stops the work (546 KB
    of hostile XML: function list 68 ms, the tag commands 53 ms; before 73 s and 13 s).
  - **Clipboard history**: own copies noted at the source, other programs only when
    switched on, secret markers looked at before reading, reading stops after 1 MB. A
    300 MB copy: the history reads nothing of it (before: +300 MB); GTK and the
    compositor's clipboard manager still read the offered text (+600 MB in the check, with
    or without the history).
  - **Symbols** only for the visible part of a line, the direction characters always.
  - **Spelling**: the context menu's „spelling“ actions are Kladde++'s own; „Ignorieren“,
    „Hinzufügen“ and the suggestions work only while a misspelled word is under the cursor
    and it is still the word the menu was made for (before, „Ignorieren“ without a word
    ended Kladde++ in libspelling); the menu follows the cursor (also moved by keyboard,
    Shift+F10 and the menu key).
  - **Bidi warning**: LRM/RLM/ALM alone no warning; checked after pasting/typing too; a
    banner of its own next to the other notices.
  - **Results window**: hard limit before a search starts; filled in steps; the summary
    redraws only its header row; the document's lines are prepared in the search thread
    (100 000 matches: longest pause 15 ms, before 350 ms).
  - **ROUND22's timing check** measures the pause right after „Nächste Änderung“, best of
    three tries (under full load before: 412 ms by unrelated work; `tools/check-load22.sh`
    runs ROUND22 while every processor is busy).
  - **Backup folder** (rest of round 26): the folders below the backup folder are made
    and walked with `openat(O_NOFOLLOW|O_DIRECTORY)`/`mkdirat`, the copy is written and
    old copies are removed through that open folder – a link to a folder inside the backup
    tree is refused with a message (saving then asks, as with every failed backup).
  - Tests: `audit27` (5 unit tests that failed before, .tmp/before27-unit.txt),
    `ROUND27_<part>` (tags, tagsbig, export, exportbig, clip, nonprint, spell, bidi,
    results – before: .tmp/before27_<part>.log; the spelling part ended the old Kladde++),
    `tools/check-rescue27.sh` (before: .tmp/before27_rescue.log), `tools/check-load22.sh`
    (before: .tmp/before27-load22.txt).
  - Limits: a password manager's copy from ANOTHER program could not be produced in the
    isolated checks (no second program owns the clipboard there) – the format check is
    tested on its own and with Kladde++'s own clipboard. A macro that recorded a typed `>`
    plays back only the `>` (the closing tag was Kladde++'s, not recorded). The emergency
    copies are not written for -nosession/-multiInst runs (like the session).
- Round 28 (Korrekturrunde J: final audit of rounds 26 and 27) – what changed and its limits:
  - **One instance profile** (`instance.rs`, decided once at the start): a Kladde++ started
    with -multiInst, -nosession, -openSession, -fullReadOnly, -fullReadOnlySavingForbidden,
    -notabbar or -titleAdd is a FURTHER instance – it takes no later starts and never reads
    or writes the session, the emergency copies, the recent list or the settings of its
    configuration folder (it reads the preferences once as a copy; a toast says so).
    Before, the four run options restored the main session and wrote it when they ended
    (unsaved tabs of the main Kladde++ could be lost) and kept emergency copies next to the
    main ones. `tools/check-inst28.sh`: all four options, both orders of ending – the main
    state stays byte-identical.
  - **Export** with a highlighting buffer of its own (see Export above); **a document with
    a line over 100 000 characters gets no language** (a note says so): GtkSourceView
    analyses the text of a language at once and line by line – also with the
    highlighting off – and a line of 4 MB stalled the window for over half a second,
    took about 240 MB and ended with a CRITICAL. A 4 MB line: export +0 MB, longest
    pause 23 ms. (Checked when a document is loaded and when its language is set; a line
    that grows that long by typing is not checked.)
  - **Configuration files of the person through a link** (settings.json, exported keys
    and macros, named sessions, imported word lists): written at the link's target when
    every link on the way belongs to the person, the target is a regular file of the person
    and nobody else may write in its folder (owner the person or root, no group/other
    write); any other link stays as it is and nothing is written – with a message, never
    silently replaced. Backups, emergency copies, caches and temporary files never follow a
    link.
  - **Backup names with „.bak“ inside** (`x.bak.txt`, `x.bak`, `.bak`, names with
    stamp-like parts): the counter goes before the last „.bak“, and a new copy's counter is
    above every one already used in that millisecond (a name the cleanup freed was used
    again, sorted as the oldest and removed at once). 30 quick copies with „keep 2“: 2 left
    (before: 28).
  - **Emergency copies of big documents**: see the session above (50 MB typed into for
    30 s: 104 MB of copies instead of about 300 MB).
  - **Preferences' texts are plain text**: „<br>, <img>“ in a subtitle made GTK drop it,
    and the shortcut field of saved run commands had no title for the same reason;
    `tools/markup_check.py` finds such texts.
  - **Sorting**: by the locale with g_utf8_collate_key once per line (100 000 lines: 0.55 s
    in the debug build, before 1.6 s and a pause of 1.1 s); more than 50 000 lines are
    sorted in a worker thread (the document is read-only meanwhile; changed meanwhile –
    nothing is put in, a note says so); MCP and macro playback sort at once. ROUND26's
    limit is 200 ms also in the debug build (longest pause 64 ms).
  - **„Zum Wörterbuch hinzufügen“** checks the personal word list (`enchant/<Sprache>.dic`)
    with the rule of the configuration files: a link into a folder others may write to is
    refused with a message (enchant would append through it).
  - **Checks**: `audit27::p5` compares the time for 4 times the text with the time for the
    text (linear about 4, quadratic about 16) instead of an absolute time – it failed under
    load. ROUND26's command sweep lets GTK's file chooser finish setting itself up and
    cancels it like a person (destroyed in the same turn it gave 7 Gtk-CRITICALs);
    `tools/regress.sh` fails every run whose log has a Gtk-/GtkSourceView-CRITICAL or text
    GTK could not read as markup. `tools/isolated.sh` arms its cleanup before it makes
    anything, notes owner and process group in its /tmp folders, and every run first
    clears what a hard-killed run left (only this user's folders whose owner is gone, and
    only process groups that still run that run's own scripts; old unmarked folders after
    6 h).
  - Tests: `audit28` (4 unit tests, 3 failed before – .tmp/before28-unit.txt; the
    merge-age test uses the new `merge` parameter), `ROUND28_<part>` (exportline,
    exportbig, spelladd, sortlocale, prefs – before: .tmp/before28_<part>.log),
    `tools/check-inst28.sh`, `tools/check-rescue28.sh` (before 417 MB in all),
    `tools/check-isolated28.sh`, `tools/markup_check.py` (before:
    .tmp/before28-markup.txt), p5 under full load (.tmp/before28-p5-load.txt), ROUND26's
    CRITICALs (.tmp/before28-r26-critical.log).
  - Limits: the 10 MB export still takes about 50 s in the debug build (the colour buffer
    is fed in small steps so the window never waits). The further instance's preferences
    changes are not kept. A symlink check can't rule out a change between the check and the
    write by someone who may write to the person's own folders.
- Round 31 (Korrekturrunde L: audit of Paket H, and the name) – what changed and its limits:
  - **The name is Kladde++** (window title „Datei – Kladde++“, desktop file, GNOME overview,
    About, help, metainfo, debug info, messages, `--help`, translations, the colour
    schemes' names, the print header). Unchanged on purpose: the app id
    `app.kladde.Kladde`, the command `kladde`, the D-Bus names, every folder (settings,
    session, data, emergency copies, backups), the MCP server's name, the Flatpak override
    command – nothing moves, settings and session of before load unchanged
    (`tools/check-rename31.sh` with the binary of before). `tools/check-name31.py`: no
    visible text has „Kladde“ without „++“ (before: 497 places). <!-- name-check: keep -->
  - **Hex view** (see Hex-Ansicht above): no old snapshot overwrites the document, one
    window per document, only the changed characters, the byte order mark, the index,
    the checks of saving for files, undo.
  - **Debug info** without folder names, user and computer name (see Debug-Info above).
  - **Style configurator**: the id of a customised scheme keeps only letters, digits, „-“
    and „_“ (any other sign as its code; the ids so far stay the same) and its file must
    lie in the style folder – a scheme id with „../“ wrote outside before. „Als eigenes
    Schema kopieren“ with a name of the same letters as an existing copy gets „-2“, „-3“ …
    (before the other copy was overwritten).
  - **Fold words of user defined languages**: at most 1000 (the editor and the import say
    so); matched with a tree of characters instead of every word at every place (2 MB
    with 4000 words: 93 s before; 1000 words on 1.7 MB: fold-all without a pause over
    52 ms); a document over 200 000 characters gets its regions for a fold command in the
    worker thread (the command – also through MCP – runs when they are there); a newer
    computation stops the one before.
  - **A further instance and a run that writes nothing** write no languages or colour
    schemes of the main Kladde++ (one check for the language folder and the style
    configurator).
  - **Language export and import are lossless**: what Notepad++'s lists can't hold
    (words and delimiters with blanks, quotes around words, „EOL“ or „((“ as values,
    unusual extensions) is also written exactly in an attribute `kladdeExact` that
    Notepad++ ignores; import → export → import gives the same definition.
  - **Projects**: see Projekt 1–3 above.
  - **Checks may never write outside**: `tools/isolated.sh` watches the folders above the
    project (up to the home folder) and stops a run that makes an entry there (exit code
    9; `tools/check-guard31.sh`); the check scripts quote every path (the project path has
    a space).
  - Tests: `audit31` (6 unit tests, all failed before – .tmp/before31-unit.log),
    `ROUND31_<part>` (hexdoc, hexfile, hexbig, ws, wsquit, misc, fold – before:
    .tmp/before31-gui.txt), `tools/check-name31.py` (before: .tmp/before31-name.log),
    `tools/check-guard31.sh` (before: .tmp/before31-guard.log), `tools/check-rename31.sh`.
  - Limits: the hex window's undo ends with „Übernehmen“/„Speichern“ (the document's own
    undo has the applied change as one step). A hex file is saved like a document –
    through GIO's replace. (Corrected in Korrekturrunde M: GIO writes a file with several
    hard links in place, so it keeps its inode and every name sees the new bytes – for a
    hex file as for a saved document; the earlier note "gets a new inode" was wrong.)
    „Als Hex öffnen“ of a 300 MB file did not stall the window before
    either (80 ms) – it is read in a worker thread now all the same. The guard sees new
    entries in the watched folders, not changes inside existing ones; a file the person
    makes there during a run stops it too.
- Round 30 (Korrekturrunde K: audit of round 28) – what changed and its limits:
  - **One primary Kladde++ per configuration folder**: the primary Kladde++ holds an flock
    on `kladde.lock` in its configuration folder (links resolved) for its whole run; the
    system frees it when the process ends in any way (no stale lock after SIGKILL). A
    Kladde++ that doesn't get it is a further instance (it writes nothing there and says so
    in a toast that stays): -settingsDir on the main folder, the same portable folder
    twice, a folder reached through a link (like `~/.var/app/app.kladde.Kladde`), two
    plain starts without a session bus. At the start the primary Kladde++ removes
    temporary files of session and settings a crashed Kladde++ left
    (`.session.json….kladde-<pid>-<n>.tmp`, `.settings.json….kladde-<pid>-<n>.tmp`) – only
    these names, only regular files, only when that process no longer runs.
  - **Export and „Als … kopieren“**: colours from the document's start, long lines in
    pieces, a crash while writing leaves nothing (see Export above).
  - **Emergency copies of big documents** are made half way between two session writes
    (see the session above).
  - **Sorting in the background** is a state of the document of its own: switching
    read-only or the monitor no longer makes the document editable meanwhile; a result
    that can't go in (read-only switched on, changed meanwhile) is put aside with a note;
    a toast shows the progress. 150 000 lines: the result goes in in 129 ms in the debug
    build, longest pause 139 ms (insert handlers no longer copy or scan big inserts:
    macro recorder, line-ending check, direction characters, tag closing).
  - **Configuration files through a link**: the whole way is checked, name by name from
    „/“ – every folder belongs to the person or root and nobody else may write in it (or
    it is sticky like /tmp and the name in it belongs to the person or root); a link in
    a folder others may write to is refused; a missing folder of the target is named as
    such. The style configurator's schemes (customised, copied, imported) are written
    this way too.
  - **Checks**: `tools/check-isolated28.sh` looks only at the folders of the runs it
    started (their owner note) – runs of other checks at the same time no longer make it
    fail.
  - Tests: `audit30` (6 unit tests – config_target failed before:
    .tmp/before30-unit.log), `ROUND30_<part>` (colours, sortlock, sortdiscard, stylelink –
    before: .tmp/before30-gui.txt, .tmp/before30b-gui.txt, .tmp/before30c-gui.txt),
    `tools/check-lock30.sh`, `tools/check-export30.sh`, the timing part of
    `tools/check-rescue28.sh` and `tools/check-isolated28.sh` while another isolated run
    goes on (before: .tmp/before30-*.log).
  - Limits: the timing of copies and session is measured against the session's own
    30 s clock and its last write – a session write by a person's action in the window
    can still come close to a copy. Lines over 100 000 characters (the screen has no
    colours for them either) are exported without colours.
- Theme converter for all GtkSourceView lexers, and a style editor for colour/font per
  language and style.
- Folding is recomputed for the whole document (in a thread), not incrementally.
- Column mode and multiple cursors – what doesn't work like in Notepad++:
  - The extra cursors blink with their own timer (same desktop settings, restarted on
    every change); GTK's main cursor blinks on its own, so the phases can differ.
  - An input method that keeps a preedit (CJK) shows it only at the main cursor; the
    finished text then goes to every cursor.
  - Word completion and a middle-click paste work with one cursor: with several cursors
    they end the extra cursors first.
  - Up/Down with several cursors don't keep virtual space (only rectangles have it).
  - Line operations, comments, case and sorting act on the main cursor only.
  - Typing at 10 000 cursors takes about 0.7 s in a debug build (Notepad++ is faster);
    with bookmarks, marks or folds in the span it is slower (every cursor on its own).
  - Real mouse gestures and key events can't be simulated in the checks: Alt+drag is
    checked through its functions (start, drag after scrolling, edge scrolling stops at
    the start), the input method by emitting the view's own "commit" signal (as Wayland
    text input or IBus deliver it) but not with a real IBus or a real compositor;
    checks that need a laid-out window are skipped when the window gets no frames.
  - The duplicate-shortcut test needs a display and is reported as ignored by a plain
    `cargo test` (run with `cargo test -- --ignored`).
- Round 20 (Paket D and the audit of Paket B) – limits:
  - UDL: UDL 2.x files; the older UDL 1.0 layout is read the same way as far as the names
    match (not tested with real 1.0 files). Not taken over: „Folders in code, middle“
    (sonst/else does not split a fold), nesting of delimiters and comments (the
    `nesting` attribute), the decimal separator, „foldCompact“, the „Keywords in
    comments“ details. The UDL colours apply to every colour scheme (light and dark) with
    the readability rule; there is no editor for them in Kladde++ (re-import to change).
  - Completion: the shipped API lists are small hand-made selections (45–75 entries
    each), not the full Notepad++ lists; for the shell a hint starts after the command
    and a space. The proposal popup itself (GtkSourceView) and real key presses were not
    simulated in the checks – the provider, its candidates, the calltip functions and the
    path list were.
  - Change history: a deleted line is marked on the line after it (Notepad++ marks the
    place differently); the colours are fixed (not from the colour scheme); the history
    is not kept in the session (after a restart it starts again, like after opening).
  - Hide lines: a hidden block whose lines are deleted disappears; the marker is a
    separate margin column (an eye symbol), not Notepad++'s arrows in the line number
    margin.
  - Distraction free: the second view (F8) stays if it is open; checked in the headless
    compositor (no real full screen of a desktop).
  - Teil 0: the GUI parts (search bar and MCP with CRLF, preview, macro repetition,
    session loading, saving hard links/xattr) got checks that fail on the earlier
    behaviour by construction, but were only run after the fixes (the before-runs of
    round 20 are the unit tests in `src/audit20.rs`: 8 of 8 failed before). Saving now
    keeps extended attributes (ACLs, user.*) also for normal saves (GIO's replace dropped
    them – found by the new check).
  - `tools/isolated.sh` now runs everything in its own process group and stops the
    whole group when the run is stopped (`timeout --foreground` only signals its direct
    child – a hanging editor kept running before; found in this round, checked by
    `tools/check-tools20.sh`).
- Round 19 (Paket C and the audit of the correction round) – limits:
  - 0c (git blob size from the header, no copy) was already done in round 18 (test
    `p0e_git_size_and_symlink`); 0g (status „gestoppt“ only after the end) too – checked
    with three runs of ROUND15.
  - Memory: about 2.8 times the text size stays for a big document (GtkTextBuffer itself);
    the budget counts the text length, not the real memory.
  - „In neuem Fenster öffnen“ is not offered (one window).
  - Tab colours show as a coloured dot on the tab (AdwTabBar can't colour a whole tab).
  - The style configurator covers the listed style classes, not every style of every
    language; the comparison and mark colours come from the scheme when it has them
    (custom ids `kladde:mark1…5`, `kladde:cmp-*`), else the built-in ones.
  - .editorconfig: `max_line_length` and other properties are not used; `charset` only for
    empty files; `end_of_line` only for new lines (no conversion of existing ones).
  - Workspace: drag and drop inside the tree and moving files between folders are not
    offered (rename only within a folder); the expanded folders close when roots are added or
    removed.
  - Indentation guides use the tab width as the step (or the indent width when set).
- Round 18 (Paket B and the audit of Paket A) – limits:
  - Compare keys are now those of ComparePlus: Alt+Page Up/Down previous/next difference,
    Ctrl+Alt+Page Up/Down first/last, Ctrl+Alt+D saved version, Ctrl+Alt+G git; therefore
    „Mehrfachauswahl: nächstes Vorkommen“ moved from Ctrl+Alt+D to Ctrl+Alt+N.
  - Comparing very different texts stops after 4 s with a coarser result („zu
    unterschiedlich …“) instead of an exact one; a cancelled comparison stops inside the
    computation (no CPU work afterwards, checked).
  - „Übernehmen“ right after a change compares again at once for texts up to 40 000 lines
    together; bigger ones wait for the refresh (with a hint).
  - The column-mode check right after loading passed before the change too (not
    reproducible here). For 0i–0k the first check run hung earlier (the MCP replace-all
    loop it found), so they have no recorded failing run.
  - „In Dateien ersetzen“: the owner of a file can only be kept where the system allows
    it (not root); (round 20: hard links are kept – written in place); the undo
    covers the last replacement only (older backups stay until they are 14 days old);
    text replaced in tabs is undone there with Ctrl+Z.
  - The key mapper and macro key dialogs were checked through their functions (the key
    press itself was not simulated with a real keyboard).
  - Named sessions: a Notepad++ `startPos` is a byte position; it is mapped as UTF-8, so in
    files of other encodings the cursor can be a little off. N++ sessions with Windows
    paths can't open here (the files are reported missing). N++ tab colours, wrap and
    other view settings are not taken over.
- Round 17 (audit of round 15) – limits:
  - The size question above 64 MB also comes for files of the session and for „Neu
    laden“; a file between 64 and 512 MB needs memory for the text several times its
    size (GtkTextBuffer) – it can still be slow.
  - Files without a local path (sftp:// …, through gvfs) are checked by their type from
    GIO; the /proc, /sys, /dev rule needs a local path.
  - „In Dateien suchen“ skipped devices and FIFOs already (only regular files, no links);
    it was not changed.
  - The terminal start and `check-run15-flatpak.sh` / `kladde --run-selftest` (they need
    a Flatpak sandbox) were not run this round; the terminal is checked with a stub
    script that has to survive 1.5 s (before: ended at once).
  - A process that left the group (setsid) and keeps the output open keeps one reading
    thread of Kladde++ waiting until it closes the output (nothing is shown from it).
  - Test processes are named `sleep N.<token>` (unique per run: process id and time, or
    `KLADDE_TEST_TOKEN`); `tools/leftovers.sh` still counts all of them (any run).
- Round 16 (two views, Vergleichen) – limits:
  - Dragging a tab with the mouse from one view to the other was not done with a real
    mouse; the checks move the page the same way AdwTabView does on a drop
    (`transfer_page`) and check that the document survives and an empty view hides.
  - The gaps of a comparison are drawn per line; a line that is soft-wrapped or folded
    during a comparison would push the rows apart, so wrapping is switched off while
    comparing and folds are not unfolded automatically.
  - Changes inside a changed block are paired line by line (first with first …), not
    matched by similarity like the Compare plugin's „detect moves“; moved lines are shown
    as removed and added.
  - The colours of a comparison are fixed (green/red/orange with transparency) and not
    taken from the colour scheme; the gutter marks are capped at 20 000 per document.
  - „Mit letztem Commit vergleichen“ reads HEAD; staged changes (index), submodules and
    LFS files are not handled; a file outside the work tree is refused with a message.
  - The divider position and synchronised scrolling were checked in the headless
    compositor at 1400×900, not on a real HiDPI screen.
- Round 15 („Ausführen“ security audit) – limits:
  - The freezes of the audit (output up to 2.3 s, „Stoppen“ ~4 s) could not be reproduced
    here before the fix (longest pause 246 ms, stop 722 ms); after it: 27 ms and 20 ms.
    Output lines longer than 2000 characters are broken in the panel.
  - The permission flow was checked with a simulated `/.flatpak-info` (debug builds) and
    the host path with the debug launcher inside a Flatpak sandbox – not by running
    `flatpak override` on the installed app and restarting it.
  - $(CURRENT_WORD) (and other non-file values) starting with „-“ are not changed – see
    Security. The quote tracking of the variables is a small shell lexer: `$( … )` nested
    inside the command and backticks are treated as plain text.
- Round 14 (data-safety audit of round 12) – limits:
  - (Round 16: undo now brings back the own line ending; a monitored file rewritten in
    place with the same size is noticed by its ctime.)
  - The command-line URI fix (names with ":" are paths) was checked after the fix only;
    before, the parsing test failed.
  - `-nosession` / `-multiInst`: unsaved text is not kept after a signal or a crash
    (the main session is never touched – like Notepad++; the crash message says so).
    Since round 16 such an editor runs on its own (no single-instance registration), so
    later normal starts never go to it.
- „Ausführen“ limits:
  - No input to the command (stdin is empty); no interactive programs in the panel.
  - One command at a time.
  - „Im Terminal öffnen“ and „Im Browser öffnen“ were not started in the checks (they
    would open windows on the desktop); the terminal choice is checked with stub programs,
    the address detection with unit tests.
  - (Round 15: orphans after a crash/SIGKILL are now prevented by the watcher pipe,
    checked directly and through flatpak-spawn.) Previously: whether `--watch-bus` ends the whole host group after a crash of Kladde++ was not
    checked (Kladde++'s own stop on close/SIGTERM was).
- Round 12 limits:
  - Handing a command line to an already running Kladde++ could not be checked here (a
    test instance would talk to the person's real Kladde++ on the session bus); only the
    parsing and opening in a fresh instance are checked.
  - The context menu uses GTK's own cut/copy/paste: with several cursors they act on the
    main selection (the keys Ctrl+X/C/V work on every cursor).
  - „Durch Zwischenablage ersetzen“ reads the clipboard asynchronously; in a macro it is
    therefore not part of the macro's single undo step.
  - XML: entities of an external DTD are accepted by name without reading the DTD; no
    validation against a schema.
  - Monitoring is not stored in the session.
  - Alt+drag may be taken by the desktop (window move) when it uses Alt as its modifier.
  - The unit tests check the rectangle in cells; the editor measures in pixels.
