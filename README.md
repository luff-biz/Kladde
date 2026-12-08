# Kladde++

*Deutsch: [README.de.md](README.de.md)*

Kladde++ is a native GNOME text and code editor inspired by Notepad++ – written in Rust
with GTK 4, libadwaita and GtkSourceView 5; available for Fedora (COPR), as Flatpak, for Arch
and as AppImage.

## Install

Fedora 43 or newer (preferred – updates come with the system's updates):

```sh
sudo dnf copr enable lufi77/kladde
sudo dnf install kladde
```

- Flatpak (any distribution): [app.kladde.Kladde.flatpakref](https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref) – [details](#flatpak)
- Arch Linux: build the package from the PKGBUILD with `makepkg` – [details](#arch-linux)
- AppImage (other distributions, glibc 2.39 or newer): from the [release page](https://github.com/luff-biz/Kladde/releases) – [details](#appimage-other-distributions)

All ways and what they need: [Installation](#installation).

![Kladde++ with folding, function list, change history and search results](data/screenshots/kladde-light.png)

Kladde++ is an independent clone of Notepad++ for the GNOME desktop. It is not affiliated
with, endorsed by or connected to the Notepad++ project (see [Trademark and
origin](#trademark-and-origin)). The program code was written independently (clean room with
respect to its model NotepadNext: that code was not read); it contains no Notepad++ program
code. The default colours (from PowerEditor/src/stylers.model.xml) and some colour schemes
are converted from Notepad++ and nppThemes – licences in [THIRD-PARTY.md](THIRD-PARTY.md).

## Installation

Kladde++ needs **libadwaita 1.8 or newer** (GNOME 49 and later): Fedora 43+, Arch Linux,
current openSUSE Tumbleweed. Ubuntu 24.04 and other older systems are too old for the
RPM and Arch packages – use the Flatpak there (it brings its own GNOME runtime) or the
AppImage (it brings GTK and libadwaita and needs glibc 2.39).

### Fedora (preferred)

```sh
sudo dnf copr enable lufi77/kladde
sudo dnf install kladde
```

Updates then come with `dnf upgrade` and in GNOME Software. Prefer a double-click? Download
the RPM from the [release page](https://github.com/luff-biz/Kladde/releases) and open it –
it brings the same update source (the repository file `dnf copr enable` writes), so later
updates arrive the same way. The package only writes that file when there is none yet, and
removes it again only if it wrote it and nobody changed it: a file of `dnf copr enable`
stays when the package goes.

The RPM (like the Arch package and the AppImage) runs as a normal program: it finds the
coding agents installed on your computer and hands the current file to them directly
([Hand over to a coding agent](#hand-over-to-a-coding-agent)). The Flatpak can't do that –
see below.

### Arch Linux

There is no package in the AUR yet. Build and install the package from
`packaging/aur/PKGBUILD` with `makepkg -si`; it downloads the release tarball itself.

### AppImage (other distributions)

Download `Kladde-<version>-x86_64.AppImage` from the release page (about 45 MB: GTK 4.20,
libadwaita 1.8, GtkSourceView 5, libspelling and Wayland's client library are inside),
make it executable and start it – Wayland and X11 both work, with the style of your system.
[AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) finds new versions
through the `.zsync` file of the latest release.

It needs **glibc 2.39 or newer** (the C library always comes from the system; the
AppImage is built on Debian 13). Checked: it starts in fresh Debian 13 and Ubuntu 24.04
containers (`tools/check-appimage46.sh --start …`). On a system with an older C library
use the Flatpak. Like every AppImage it takes some libraries from the system – those
that belong to the graphics driver, the display server and the fonts
(`tools/check-appimage46.sh` lists them from bare containers); every desktop system has
them, a minimal container needs them installed:

- graphics: `libEGL.so.1`, `libGLESv2.so.2` (Fedora: `libglvnd-egl libglvnd-gles`;
  Debian/Ubuntu: `libegl1 libgles2`)
- display: `libX11.so.6`, `libxcb.so.1` (Fedora: `libX11 libxcb`; Debian/Ubuntu:
  `libx11-6 libxcb1`)
- fonts and text: `libfontconfig.so.1`, `libfreetype.so.6`, `libharfbuzz.so.0`,
  `libfribidi.so.0` (Fedora: `fontconfig freetype harfbuzz fribidi`; Debian/Ubuntu:
  `libfontconfig1 libfreetype6 libharfbuzz0b libfribidi0`)
- the C library and `libcom_err.so.2` (Fedora: `libcom_err`; Debian/Ubuntu: `libcom-err2`),
  and FUSE 2 (`libfuse.so.2`) to mount the AppImage – without it:
  `./Kladde-*.AppImage --appimage-extract-and-run`

```sh
chmod +x Kladde-*-x86_64.AppImage
./Kladde-*-x86_64.AppImage
```

### Flatpak

Kladde++ has a Flatpak repository of its own (signed, branch `stable`; the GNOME runtime
comes from Flathub). Click
[app.kladde.Kladde.flatpakref](https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref)
to install it with GNOME Software, or:

```sh
flatpak install --user https://luff-biz.github.io/Kladde/app.kladde.Kladde.flatpakref
```

Updates then come with `flatpak update` and in GNOME Software (the remote is called
`kladde`). Only the repository:
`flatpak remote-add --user --if-not-exists kladde https://luff-biz.github.io/Kladde/kladde.flatpakrepo`.
The `.flatpak` file on the release page adds the same repository when it is installed –
under the name `kladde-origin` (Flatpak names the remote of a bundle itself). If you already
added the remote `kladde`, install from it instead of the file
(`flatpak install --user kladde app.kladde.Kladde`), so there is only one.

To build the Flatpak yourself from this repository:

```sh
git clone https://github.com/luff-biz/Kladde.git kladde
cd kladde/flatpak          # the folder with app.kladde.Kladde.json
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50 \
    org.freedesktop.Sdk.Extension.rust-stable//25.08
flatpak-builder --user --install --force-clean build app.kladde.Kladde.json
flatpak run app.kladde.Kladde
```

Open a file from a terminal (the sandbox only sees files that are handed to it):

```sh
flatpak run --file-forwarding app.kladde.Kladde @@ notes.txt @@
```

The build downloads the Rust crates (network access while *building* only). The finished
app has no network access and no access to your files except through the file chooser.

**Limit of the Flatpak:** the sandbox can neither see nor start programs on your computer
(that would need the permission `org.freedesktop.Flatpak`, which practically removes the
sandbox – Kladde++ does not ask for it). „An Agent übergeben“ therefore copies the ready
command line to the clipboard instead of starting the agent; paste it into a terminal. The
RPM (COPR), the Arch package and the AppImage start the agent directly.

## Features

**Documents and tabs** – tabs with pinning and colours, reopen closed tabs, two views side
by side or stacked (with clones of a document), a session that keeps every tab including
unsaved text (also after a crash), named sessions (Notepad++ `session.xml` loads too),
document list, folders as a workspace, project panels (Notepad++ workspaces).

**Editing** – syntax highlighting for over 150 languages (GtkSourceView), Notepad++ user
defined languages (UDL import and editor), folding, hide lines, change history, column mode
and multiple cursors, column editor (number series), line tools (sort in many ways,
duplicates, trim, join, split), case conversion, comments, autocompletion with API lists
and parameter hints, closing brackets, smart highlighting, clickable links, bookmarks,
style marks, macros (record, save, run many times), distraction-free mode, zoom.

**Search** – find and replace with regular expressions and the Notepad++ "extended" mode,
mark, find in all tabs, find and replace in files with a preview, backups and undo, a
results panel.

**Tools** – compare two documents, hex view and editing, JSON tree and formatting, XML
check and formatting, Base64/URL encoding, checksums (MD5, SHA), export as HTML/RTF,
printing with header and footer, spell checking (libspelling), clipboard history, a
command palette, monitoring a file (`tail -f`), "Run" with saved commands (the essentials of
NppExec, off by default).

**Files** – encodings with detection and conversion, line endings, safe saving that checks
encodings and changes by other programs, backups on save, `.editorconfig`, a binary-file
guard, write-protected files opened read-only (with "Edit Anyway"), large-file limits, a question before opening a file with a very long line (restricted,
as hex or normally), the Notepad++ command line options (`-n`, `-c`, `-l`, `-ro`,
`-multiInst`, `-openSession`, …).

**Look and keys** – Notepad++ or GNOME keyboard shortcuts with your own shortcuts on top,
an optional classic menu bar (Alt+letter), 85 bundled colour themes from Notepad++ and
nppThemes plus Notepad++ theme import, a style configurator, light and dark style, built-in
help, the interface in 26 languages (Arabic right to left).

**AI interface (MCP)** – an optional Model Context Protocol server for AI assistants, off by
default, with explicit permission per connection and per access mode (see
[Security](#security-and-mcp)).

**Hand over to a coding agent** – a button next to the search hands the current file to a
coding agent installed on your computer (Claude Code, Codex, OpenCode, Qwen Code, Codewhale,
Gemini CLI, Aider, Goose, Crush, or a command of your own): in a terminal, in the project
folder of the file, with a short first message. In the Flatpak it copies the command line
instead ([details](#hand-over-to-a-coding-agent)).

The complete, detailed reference is [docs/FEATURES.md](docs/FEATURES.md); what changed in
each development round, including its known limits, is in [CHANGELOG.md](CHANGELOG.md).

## Notepad++ coverage

The text-editing core of Notepad++ – tabs and sessions, search and replace in all its
forms, column mode, macros, folding, user defined languages, encodings, line tools, the
command line and the keyboard shortcuts – is covered practically completely. Taken as a
whole, Kladde++ covers **about 90 % of Notepad++** (an estimate, not a measurement). The
remaining part either cannot be done under GNOME, Wayland and Flatpak, or is solved
differently on purpose:

- **Plugins, DLLs, PythonScript** – Kladde++ has no plugin interface for native code. The most used plugin functions are built in (compare, JSON/XML tools, hex, checksums, Base64, spell checking), "Run" covers the essentials of NppExec, and the MCP interface lets external tools and AI assistants work with the editor in a controlled way.
- **Always on top, Post-it mode, window position (**`-x`**/**`-y`**)** – Wayland does not let an application place its own window or keep it above others.
- **Tray icon** – GNOME has no system tray.
- **Global clipboard history** – Wayland gives an application the clipboard of other programs only while it has the focus. Kladde++ keeps a history of what is copied in Kladde++ and, if you switch it on, of other programs' copies when Kladde++ gets the focus.
- **Toolbar, vertical tabs, multi-line tabs** – Kladde++ follows the GNOME Human Interface Guidelines: a header bar, the main menu, an optional classic menu bar, a command palette and the AdwTabBar with its tab overview.
- **Windows specifics** – file associations through the registry, the auto-updater, DirectWrite rendering, pasting binary data or RTF, the Windows read-only file attribute. On Linux the desktop file, Flatpak updates and GTK's text rendering take their place; Kladde++ has its own read-only mode.
- **New instances** – Kladde++ keeps one window and opens files in it; `-multiInst` and a separate settings folder (`-settingsDir`) give an independent window when you need one.
- **Run is off by default** – for the safety of the sandbox and because AI assistants can reach Kladde++ through MCP, Kladde++ may not start programs outside the sandbox until you allow it yourself: `flatpak override --user --talk-name=org.freedesktop.Flatpak app.kladde.Kladde` (take it back with `--no-talk-name=…`). Neither macros nor MCP can ever start a program.
- **A font per style** – colours and styles come from GtkSourceView style schemes, which have one editor font; bold, italic and underline per style are kept, a font family or size per style is not.

### Why another clone?

For years Linux had no steadily developed native alternative to Notepad++. Notepadqq
published no new version between its 2.0 beta (October 2019) and version 2.1.0 (July
2026); NotepadNext (Qt, cross-platform) is actively developed – version 0.15 came out in
September 2026 – and is still before version 1.0. Both did a lot of good work. (As of
4 December 2026, from the projects' GitHub release pages.) Kladde++ is a modern, native
GNOME rebuild on a current base – Rust, GTK 4,
libadwaita, GtkSourceView 5, Flatpak – that keeps the Notepad++ way of working and adds
things of its own, such as the MCP interface for AI assistants and a session that never
loses unsaved text.

#### Kladde++, Notepadqq and NotepadNext compared

As of 4 December 2026 (MCP and agents: 8 December 2026), against **Notepadqq 2.1.1** (3 July 2026) and **NotepadNext 0.15**
(22 September 2026). Every cell of the other two editors is backed by an issue, a release
note or a commit of the project (linked); the Kladde++ column follows [docs/FEATURES.md](docs/FEATURES.md).
✔ yes · ◐ partly · ✘ no

| Feature | Notepadqq 2.1.1 | NotepadNext 0.15 | Kladde++ |
|---|---|---|---|
| Macros (record, play, save) | ✘ ([#1062](https://github.com/notepadqq/notepadqq/issues/1062)) | ✔ ([#193](https://github.com/dail8859/NotepadNext/issues/193)) | ✔ |
| Column mode | ◐ mouse only ([#758](https://github.com/notepadqq/notepadqq/issues/758)) | ✔ mouse and keyboard ([#1008](https://github.com/dail8859/NotepadNext/issues/1008)) | ✔ with column editor |
| Compare files | ✘ ([#944](https://github.com/notepadqq/notepadqq/issues/944)) | ✘ ([#173](https://github.com/dail8859/NotepadNext/issues/173)) | ✔ also with the saved version and git |
| User defined languages, Notepad++ UDL import | ✘ ([#321](https://github.com/notepadqq/notepadqq/issues/321)) | ✘ ([#142](https://github.com/dail8859/NotepadNext/issues/142)) | ✔ |
| Find/replace in files | ✔ ([#870](https://github.com/notepadqq/notepadqq/issues/870)) | ✘ ([#48](https://github.com/dail8859/NotepadNext/issues/48)) | ✔ with preview and undo |
| Mark lines of a search with bookmarks | ✘ ([#734](https://github.com/notepadqq/notepadqq/issues/734)) | ✔ (release notes [0.15](https://github.com/dail8859/NotepadNext/releases/tag/v0.15)) | ✔ |
| Encodings beyond UTF-8 (Windows-1252 …) | ✔ ([#730](https://github.com/notepadqq/notepadqq/issues/730)) | ◐ UTF-16 since 0.15, others open ([#49](https://github.com/dail8859/NotepadNext/issues/49)) | ✔ |
| Unsaved tabs survive a crash | ✔ (release notes [2.1.0](https://github.com/notepadqq/notepadqq/releases/tag/v2.1.0), [#1183](https://github.com/notepadqq/notepadqq/issues/1183)) | ◐ ([#302](https://github.com/dail8859/NotepadNext/issues/302)) | ✔ |
| Dark style of the whole window | ◐ editor themes only ([#1061](https://github.com/notepadqq/notepadqq/issues/1061)) | ✘ ([#407](https://github.com/dail8859/NotepadNext/issues/407)) | ✔ |
| Plugins | ◐ extensions, experimental ([#686](https://github.com/notepadqq/notepadqq/issues/686)) | ✘ ([#736](https://github.com/dail8859/NotepadNext/issues/736), [#422](https://github.com/dail8859/NotepadNext/issues/422)) | ✘ on purpose (built-in tools instead) |
| AI interface (MCP) for assistants | ✘ (nothing about it, [search](https://github.com/notepadqq/notepadqq/issues?q=MCP)) | ✘ (nothing about it, [search](https://github.com/dail8859/NotepadNext/issues?q=MCP)) | ✔ [controlled, off by default](#security-and-mcp) |
| Hand the file over to a coding agent (Claude Code, Codex …) | ✘ (nothing about it, [search](https://github.com/notepadqq/notepadqq/issues?q=agent)) | ✘ (nothing about it, [search](https://github.com/dail8859/NotepadNext/issues?q=agent)) | ✔ [every agent found plus your own command](#hand-over-to-a-coding-agent) |

Not in the table, because the other projects' issues and release notes don't settle it for
both of them: hex view (NotepadNext removed its hex viewer in March 2026,
[25783a27](https://github.com/dail8859/NotepadNext/commit/25783a27)), function list, document map, change history, spell
checking, clipboard history and the number of interface languages.
Kladde++ has all of them (Kladde++: 26 languages). Corrections are welcome – the state of the
other projects changes.

## Security and MCP

- **MCP is off by default.** When you switch it on (Preferences → General), every first connection of a program in a session has to be confirmed in a dialog, a banner shows while an assistant is connected, and "Disconnect" ends it at any time.
- **Access modes**: read only, edit open tabs, or open and save files. Outside the folders you share, opening and saving always asks. Hidden files, links, `/proc`, `/sys` and `/dev` are always blocked.
- **MCP can never trigger, change or read "Run"**, and macros never record or play run steps. Nothing runs without an explicit action of yours.
- **MCP never reads or writes the clipboard – nor the selection that a middle click pastes (PRIMARY).** `run_command` has an allow-list of its own with editing commands only – without "Cut line" and the bookmark commands that copy, cut or paste through the clipboard. Text that an assistant selects does not become the middle-click selection; only your own selections do. Tests try every command of the window and every MCP tool and compare the clipboard and the middle-click selection before and after.
- The Flatpak has no network access, no filesystem permission and no access to the host (`org.freedesktop.Flatpak`) unless you grant it for "Run".

Please report security problems privately – see [SECURITY.md](SECURITY.md).

### Hand over to a coding agent

The button with the arrow next to the search icon appears when Kladde++ finds a coding agent
or when you set a command of your own (Preferences → Ausführen → „An Agent übergeben“). With
one entry it hands over at once, with several it shows a menu.

![The agent menu next to the search: Claude Code, Codex, OpenCode, Qwen Code, Codewhale and an own command – dark style with the classic menu bar](data/screenshots/kladde-agents-dark.png)

- **Where Kladde++ looks:** the `PATH` of the session, the `PATH` of your login shell (asked
  once, with a time limit – programs started from the GNOME menu don't see entries made in
  `~/.bashrc`) and the usual install folders (`~/.local/bin`, `~/.npm-global/bin`,
  `~/.opencode/bin`, `~/.bun/bin`, `~/.cargo/bin`, `~/.deno/bin`, `~/.claude/local`,
  `/usr/local/bin` …). The menu looks again each time it opens.
- **How each agent starts** (taken from each agent's own `--help`, not guessed):
  `claude "<message>"`, `codex "<message>"`, `opencode <project> --prompt "<message>"`,
  `qwen -i "<message>"` (without `-i` Qwen Code answers once and ends), `codewhale
  "<message>"`. Gemini CLI, Aider, Goose and Crush start without arguments; the first message
  is then in the clipboard. Never an option that skips the agent's own confirmations.
- **Where:** in the default terminal (`xdg-terminal-exec`, Ptyxis, GNOME Console, GNOME
  Terminal, Konsole, xterm – the first one found), in the project folder of the file (its Git
  root, otherwise its folder – never the home folder itself, also with a dotfiles repository
  there). The first message names the file relative to that folder.
  The terminal stays visible; when the agent fails, it stays open until Enter. A terminal
  that can't start (e.g. `xdg-terminal-exec` without a configured terminal) is followed by
  the next one; when all fail, a message names them.
- **Unsaved changes:** Kladde++ asks „Änderungen vor der Übergabe speichern?“ („Speichern
  und übergeben“, „Abbrechen“, and „Nicht mehr fragen, immer speichern“); a new document is
  saved with „Speichern unter“ first. When the agent changes the file, the usual banner
  „changed by another program – reload“ appears.
- **With MCP switched on:** Claude Code, Codex and Qwen Code get Kladde++'s MCP server for
  this session only (Claude Code and Qwen Code: `--mcp-config` with `kladde --mcp`; Codex:
  `-c mcp_servers.kladde.command="…" -c mcp_servers.kladde.args=["--mcp"]`, which overrides
  `~/.codex/config.toml` for this run only; your own configuration of the agent is not
  changed) and can then work on the open document live – every change visible and undoable
  step by step, with the usual confirmation of the connection. OpenCode and Codewhale have
  no such option in their `--help`: the first message names the command (`kladde --mcp`)
  and asks the agent not to set it up permanently without your consent.
- **Your own command:** a name and a command line with the placeholders of „Ausführen“ plus
  `$(PROJECT_DIRECTORY)`, e.g. `aider --file $(FULL_CURRENT_PATH)`. Every placeholder becomes
  one argument – a file name never becomes shell code.
- **Safety:** paths and arguments are passed as separate arguments (spaces, quotes, `$`,
  line breaks stay as they are); macros and MCP can never hand over. Files on mounted network
  drives work like local ones – only the path is passed.
- **Flatpak:** see [the limit of the Flatpak](#flatpak) – the button copies the command
  line (`cd <project> && claude '<message>'`), every known agent is in the menu. For Gemini
  CLI, Aider, Goose and Crush (no message argument) a dialog shows the command and copies
  the first message with „Nachricht kopieren“ once the agent runs.

## Privacy

- Kladde++ sends nothing anywhere: no telemetry, no network access of its own. Installed as a Flatpak from its repository, it asks your system's Flatpak portal whether a newer version is there – the system does the checking (as GNOME Software does), and updating only starts when you click "Update". Preferences → "Tell me about new versions" switches the notice off; outside the Flatpak there is none.
- The clipboard history is kept **only in memory** – never in the session or a file – and skips content that a password manager marks as secret.
- The debug information (? → Debug info) contains versions, permissions and settings, but no document content, no file or folder names, no user name and no computer name.
- The session (open tabs, unsaved text) is stored in your own data folder of the Flatpak.

## Languages

The interface is available in 26 languages: English, German, French, Spanish, Italian, Dutch,
Polish, Portuguese (Portugal and Brazil), Czech, Hungarian, Swedish, Danish, Norwegian Bokmål,
Finnish, Turkish, Greek, Russian, Ukrainian, Japanese, Chinese (Simplified and Traditional),
Korean, Hindi, Arabic and – as a non-canonical fan translation – Klingon. In Arabic the whole
interface runs right to left; the text area stays left to right for code. It follows the system language; "Interface language" in the preferences chooses
another one (after a restart).

The first version of every translation except German and English was made by machine;
corrections by native speakers are very welcome – see [TRANSLATING.md](TRANSLATING.md).
The longer help pages are English in those languages.

## Building and testing

`tools/cargo.sh` runs cargo with its build folder in `$XDG_CACHE_HOME/kladde-target` and the
temporary files of the tests in `$XDG_CACHE_HOME/kladde-tmp` (default `~/.cache/…`: the local
disk – not the RAM-backed `/tmp`, and not the project folder, which may lie in a synced folder
such as Nextcloud). `target/debug/kladde` and `kladde-gtk` in the project point at the built
programs. `tools/flatpak-install.sh` builds and installs the Flatpak with flatpak-builder's
folders in `$XDG_CACHE_HOME/kladde-flatpak`.

```sh
tools/cargo.sh build                 # debug build (cargo with the folders below)
tools/cargo.sh test                  # unit tests of every target (no display needed)
python3 tools/check-translations.py  # catalogs: msgfmt, placeholders, mnemonics, markup
python3 tools/check-urls.py          # project addresses in one place
sh tools/regress.sh                  # all GUI checks (on the host, see below)
```

The GUI checks run through `tools/isolated.sh`: each check gets its own headless
compositor, its own D-Bus without services, its own XDG folders and a time limit, so it
touches neither your desktop nor your files. Needs `mutter`, `dbus-run-session` and the GTK
development packages; see [CONTRIBUTING.md](CONTRIBUTING.md).

Temporary files of the unit tests and the checks never stay behind: the unit tests write
below one folder of the test process (deleted when it ends), every isolated run gets its
own `TMPDIR` inside its folder (deleted with it), and `tools/regress.sh` fails when a new
`/tmp/kladde-*` appears. A guard stops a run that creates a new entry in the folders above
the project. Its limits: it only sees new names (not changes to existing files), it never
watches `/tmp`, `/var/tmp`, `/dev/shm` or the runtime folder, and it ignores the temporary
and log files of sync clients such as Nextcloud (`.~*`, `*.part`, `.sync_*`, `._sync_*`,
`.owncloudsync.log*`).

## Trademark and origin

"Notepad++" is a trademark of its owner. It is used here only to describe what Kladde++ is
inspired by. Kladde++ is not affiliated with, endorsed by or connected to the Notepad++
project, and it uses no Notepad++ logo or artwork.

The program code was written independently (clean room with respect to its model
NotepadNext: that code was not read); it contains no Notepad++ program code. The default
colours (from PowerEditor/src/stylers.model.xml) and some colour schemes are converted from
Notepad++ and nppThemes – licences in [THIRD-PARTY.md](THIRD-PARTY.md).

## Contributing and reporting bugs

Bugs and ideas: <https://github.com/luff-biz/Kladde/issues>. How to contribute, and how
the code was made (with AI help), is described in [CONTRIBUTING.md](CONTRIBUTING.md);
please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

Project page: <https://github.com/luff-biz/Kladde>

Security problems: privately through GitHub's private vulnerability reporting (see
[SECURITY.md](SECURITY.md)) – the maintainers must have switched it on in the repository
(release checklist in [CONTRIBUTING.md](CONTRIBUTING.md#release-checklist-maintainers)).

## License

Kladde++ is free software under the [GNU General Public License, version 3 or later](LICENSE)
(GPL-3.0-or-later). Third-party parts and their licences: [THIRD-PARTY.md](THIRD-PARTY.md).