# Translating Kladde++

Kladde++ uses gettext catalogs in `po/`. The source texts (msgids) are **German**; English
is a translation like every other language. The languages are listed in `po/LINGUAS`.

**The first version of every translation except German and English was made by machine.**
It was checked automatically (format, placeholders, mnemonics, markup – see below) and in
the running program, but not by native speakers. Corrections from native speakers are very
welcome – a single fixed word helps. The Klingon translation (`tlh`) is a non-canonical fan
translation; it describes words that Klingon has no term for. In every machine-translated
language the About dialog says so (its translator credits).

The 26 languages: `de`, `en`, `fr`, `es`, `it`, `nl`, `pl`, `pt`, `pt_BR`, `cs`, `hu`, `sv`,
`da`, `nb`, `fi`, `tr`, `el`, `ru`, `uk`, `ja`, `zh_CN`, `zh_TW`, `ko`, `hi`, `ar` and `tlh`
(issue #21 added Arabic, Chinese Traditional, Hungarian and Greek).

## Correcting a translation

1. Open `po/<language>.po` in a PO editor (Poedit, GNOME Translation Editor, Lokalize) or a
   text editor. Each entry has the German `msgid` and your language's `msgstr`; the English
   text is in `po/en.po` if German is unfamiliar.
2. Change the `msgstr`. Keep:
   - **placeholders** exactly: `{}`, `{n}`, `{name}`, `{e}`, `{:04X}` … Named placeholders
     (`{name}`) may move; unnamed ones (`{}`) must stay in the **same order** as in the
     source text, because Kladde++ fills them by position.
   - **the mnemonic**: one `_` before the letter that is used with Alt. Inside one dialog
     and inside the classic menu bar every letter may be used only once. Languages without
     Latin letters write the letter of the English text in brackets, like `保存(_S)` (also
     Arabic, Greek and Chinese Traditional); Russian and Ukrainian use Cyrillic letters. The menu bar letters must not be `c`, `h`, `u` or `z`
     (Alt+C, Alt+H, Alt+U and Alt+Z are shortcuts of Kladde++).
   - **key names** as GTK shows them in your language (French Maj/Suppr/Échap, Spanish
     Mayús/Supr, Italian Maiusc/Canc, Swedish and Danish Skift, Finnish Vaihto; elsewhere
     Shift; Ctrl and Alt everywhere).
   - **markup and literal tags** (`<b>`, `&amp;`, `<NotepadPlus>`) and file, option and
     program names (`.editorconfig`, `-settingsDir`, `UTF-8`, `Notepad++`, `Kladde++`).
3. Run the checks (below) and open a pull request at <https://github.com/luff-biz/Kladde>.
   If you prefer, open an issue with the wrong and the right text instead.

Terminology follows the GNOME translation teams of your language and the words Notepad++
uses (tab, session, macro, encoding, line ending, user defined language, …).

## Adding a language

1. Add the code to `po/LINGUAS` and to `LANGUAGES` in `src/i18n.rs` (with the language's own
   name), and a line `"<code>" => include_str!("../po/<code>.po")` in `built_in()`.
2. Add its plural rule to `PLURAL` in `tools/i18n_extract.py` and to `plural_index` in
   `src/i18n.rs` (Arabic has six forms: zero, one, two, few, many, other). A language
   written right to left goes into `is_rtl` in `src/i18n.rs`: the interface turns round, the
   text views stay left to right.
3. `python3 tools/i18n_extract.py` creates `po/<code>.po` with every text; translate them.
4. Add the language to the table in `tools/gen_appdata.py` (summary, description, keywords
   of the metainfo and the desktop file) and run `python3 tools/gen_appdata.py`.

## Checks

```sh
python3 tools/i18n_extract.py           # texts from the source → po/kladde.pot and every po/<lang>.po
python3 tools/i18n_extract.py --check   # every text translated, placeholders and mnemonics kept
python3 tools/check-translations.py     # msgfmt --check, placeholders, markup, unique mnemonics
python3 tools/gen_appdata.py --check    # metainfo and desktop file up to date
cargo test --bin kladde-gtk             # among others: menu bar letters in every language
```

To see a language in the program: `KLADDE_LANG=<code> cargo run`. The GUI check of every
language (`KLADDE_SCREENSHOT_ROUND32=1`, run by `tools/regress.sh`) opens the menus, the
preferences and the dialogs and reports untranslated texts and cut-off buttons. For Arabic
the check `KLADDE_SCREENSHOT_ROUND37=rtl` (`tools/run-r37.sh rtl` with `KLADDE_LANG=ar`)
checks the right-to-left layout: header bar, sidebar, status bar, tab bar and dialogs
mirrored, the text view left to right.

## What stays untranslated

- The longer help pages (`src/help.rs`) are written in German and English only; the other
  languages show the English text.
- Texts that come from GTK and libadwaita themselves (the search button of the
  preferences, the file chooser) come from their own catalogs; Kladde++ passes the chosen
  language on to them, but they appear in it only when the runtime has that catalog.
- Page titles of the preferences have to be short (about 12 characters): eight of them
  share the switcher at the bottom of the dialog.
- The `--help` text of the command line is translated like every other text.
