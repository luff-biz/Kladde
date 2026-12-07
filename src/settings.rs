// SPDX-License-Identifier: GPL-3.0-or-later
//! User settings and the saved session, stored as JSON in the config folder.

use std::path::{Path, PathBuf};

use gtk::glib;
use serde::{Deserialize, Serialize};

use crate::document::{Enc, Eol};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub font: String,
    pub zoom: i32,
    /// 0 = follow system, 1 = light, 2 = dark
    pub color_mode: u32,
    /// empty = automatic (Adwaita / Adwaita-dark)
    pub scheme: String,
    pub tab_width: u32,
    pub insert_spaces: bool,
    pub auto_indent: bool,
    pub show_line_numbers: bool,
    pub highlight_line: bool,
    pub wrap: bool,
    pub show_whitespace: bool,
    pub show_map: bool,
    /// round 20: the change history bar in the margin
    pub show_change_history: bool,
    /// issue #51: the bookmark column (Notepad++: Display bookmark)
    pub show_bookmark_margin: bool,
    /// round 21: the classic menu bar (off by default)
    pub classic_menubar: bool,
    /// round 20: width of the text column in the distraction free mode (characters)
    pub df_width: u32,
    pub show_margin: bool,
    pub margin_column: u32,
    /// round 19: indentation guides, line ending symbols, wrap symbol
    pub show_indent_guides: bool,
    pub show_eol: bool,
    pub show_wrap_symbol: bool,
    /// round 19: customised colour schemes: original id → own scheme id, and its styles
    pub custom_schemes: std::collections::BTreeMap<String, String>,
    pub custom_styles: std::collections::BTreeMap<String, std::collections::BTreeMap<String, SavedStyle>>,
    /// round 19: values per language (GtkSourceView id), over the global ones
    pub lang_settings: std::collections::BTreeMap<String, crate::langsettings::LangSettings>,
    /// .editorconfig: respected (indent, end of line); applied when saving
    pub editorconfig: bool,
    pub editorconfig_on_save: bool,
    pub show_sidebar: bool,
    /// two views (Notepad++ main/sub view): one above the other instead of side by side
    pub split_vertical: bool,
    /// position of the divider between the two views (pixels, 0: half)
    pub split_position: i32,
    /// "Ansicht synchronisieren": scroll both views together
    pub sync_vscroll: bool,
    pub sync_hscroll: bool,
    /// compare options
    pub compare_ignore_space: bool,
    pub compare_ignore_case: bool,
    pub compare_ignore_eol: bool,
    pub restore_session: bool,
    /// Paket I: the language of the interface ("" = the system's; a code of i18n::LANGUAGES)
    #[serde(default)]
    pub ui_language: String,
    /// MCP interface on/off. Stored under a new key so that the old default
    /// ("on") of earlier versions is not carried over: off unless switched on.
    #[serde(rename = "mcp_on")]
    pub mcp_enabled: bool,
    /// 0 = read only, 1 = edit open tabs, 2 = open and save files
    pub mcp_mode: u32,
    /// Folders the person chose (file portal); MCP may open/save there without asking.
    pub mcp_folders: Vec<String>,
    /// 0 = Notepad++ shortcuts (default), 1 = GNOME shortcuts
    pub shortcut_profile: u32,
    /// word completion from the document (Ctrl+Space, and while typing)
    pub autocomplete: bool,
    /// round 20: proposals from this many typed characters on
    pub ac_min_chars: u32,
    /// round 20: 0 words of the document, 1 functions/keywords of the language, 2 both
    pub ac_mode: u32,
    /// round 20: proposals regardless of upper/lower case
    pub ac_ignore_case: bool,
    /// round 20: parameter hints at "("
    pub calltips: bool,
    /// type "(" and get "()" (also [ { " ')
    pub auto_close: bool,
    /// Strg+Klick adds cursors ("Mehrfachbearbeitung")
    pub multi_edit: bool,
    /// Mehrfachauswahl: match case / whole word
    pub multi_case: bool,
    pub multi_word: bool,
    /// last searches, newest first
    pub search_history: Vec<String>,
    // "In Dateien suchen": last choices
    pub fif_filter: String,
    pub fif_folder: Option<String>,
    pub fif_mode: u32,
    pub fif_subfolders: bool,
    pub fif_case: bool,
    pub fif_word: bool,
    pub fif_gitignore: bool,
    /// round 18: hidden files too; the last replacement
    pub fif_hidden: bool,
    pub fif_replace: String,
    pub recent: Vec<String>,
    /// "Datum/Uhrzeit einfügen (eigenes Format)": strftime-like (GLib)
    pub date_format: String,
    /// "Ausführen": OFF by default; only the person switches it on (Preferences)
    pub run_enabled: bool,
    /// last commands of the "Ausführen" dialog, newest first
    pub run_history: Vec<String>,
    /// saved commands (Ausführen menu)
    pub run_commands: Vec<SavedCommand>,
    /// issue #71 "An Agent übergeben": the person's own agent (name and command
    /// line with the placeholders of "Ausführen" and $(PROJECT_DIRECTORY))
    pub agent_command_name: String,
    pub agent_command: String,
    /// "Nicht mehr fragen, immer speichern" before handing over
    pub agent_always_save: bool,
    /// the last recorded macro (versioned, see macro_rec.rs)
    pub last_macro: Option<serde_json::Value>,
    /// saved macros with name and key (round 18; each in the versioned format)
    pub saved_macros: Vec<SavedMacro>,
    /// the person's own keys over the profile (Preferences → Tastenkürzel):
    /// command → keys (an empty list: no key)
    pub custom_keys: std::collections::BTreeMap<String, Vec<String>>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    // ---- Paket F ----
    /// links in the text underlined and openable (Ctrl+click, double click)
    pub clickable_links: bool,
    /// "Im Internet suchen": address with %s (https only)
    pub search_engine: String,
    /// backup when saving: 0 off, 1 simple (.bak), 2 verbose (with time, backup folder)
    pub backup_mode: u32,
    /// the backup folder (empty: ~/.local/share/kladde/backup)
    pub backup_dir: String,
    /// verbose backups: copies per file, and days (0: no age limit)
    pub backup_keep: u32,
    pub backup_days: u32,
    /// new documents: line ending (0 LF, 1 CRLF, 2 CR), encoding, language id
    pub new_eol: u32,
    pub new_encoding: String,
    pub new_language: String,
    /// open/save dialogs: 0 follow the current document, 1 fixed folder, 2 last used
    pub dir_mode: u32,
    pub dir_fixed: String,
    pub dir_last: String,
    /// "Zuletzt geöffnet": length (0–30) and full paths instead of names
    pub recent_max: u32,
    pub recent_full_path: bool,
    /// extra characters that belong to words
    pub word_chars: String,
    /// width of the text cursor (pixels, 1–4)
    pub caret_width: u32,
    /// scroll so far that the last line can stand at the top
    pub scroll_past_end: bool,
    /// further edge lines (columns) next to the margin line
    pub extra_edges: Vec<u32>,
    /// smart highlighting on/off, with case, whole words only
    pub smart_highlight: bool,
    pub smart_case: bool,
    pub smart_word: bool,
    /// the printer of the last print through the dialog (-quickPrint)
    pub print_printer: String,
    // ---- Paket G ----
    /// spell checking for new documents (off by default) and its language (empty: the system's)
    pub spell_check: bool,
    pub spell_language: String,
    /// XML/HTML: insert the closing tag after ">" (off by default, like Notepad++)
    pub auto_close_tags: bool,
    /// XML/HTML: the matching tags light up; with attributes (the whole tags)
    pub tag_match: bool,
    pub tag_match_attributes: bool,
    /// show control characters and invisible Unicode characters as symbols
    pub show_nonprint: bool,
    /// export: with line numbers
    pub export_line_numbers: bool,
    /// round 27: the clipboard history takes texts copied in OTHER programs
    /// too (off by default – only Kladde++'s own copies)
    pub clip_foreign: bool,
    /// issue #40: a notice when the Flatpak portal knows a newer version
    pub update_notice: bool,
    // ---- Paket H ----
    /// printing: header and footer (left, centre, right – with $(…) variables),
    /// margins in mm (top, bottom, left, right), colours (0 as on screen,
    /// 1 black on white, 2 without background), line numbers
    pub print_header: [String; 3],
    pub print_footer: [String; 3],
    pub print_margins: [f64; 4],
    pub print_colour_mode: u32,
    pub print_line_numbers: bool,
    /// the context menu of the text (None: Kladde++'s own)
    pub context_menu: Option<Vec<crate::ctxmenu::Item>>,
    /// the project files of "Projekt 1–3"
    pub project_files: [String; 3],
    /// further file extensions per language (GtkSourceView id → extensions)
    pub lang_exts: std::collections::BTreeMap<String, Vec<String>>,
    /// per customised scheme: use the default foreground / background for every style
    pub custom_global: std::collections::BTreeMap<String, (bool, bool)>,
    /// hex view: bytes per row (8, 16, 32)
    pub hex_width: u32,
    /// Issue #7: a file with a line longer than this (KB) asks how to open it (0: never)
    pub long_line_warn_kb: u32,
    /// round 23: fields of later versions (unknown here) – kept when saving
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font: "Monospace 11".into(),
            zoom: 0,
            color_mode: 0,
            scheme: String::new(),
            tab_width: 4,
            insert_spaces: true,
            auto_indent: true,
            show_line_numbers: true,
            highlight_line: true,
            wrap: false,
            show_whitespace: false,
            show_map: false,
            show_change_history: true,
            show_bookmark_margin: true,
            classic_menubar: false,
            df_width: 90,
            show_margin: false,
            margin_column: 80,
            show_indent_guides: true,
            show_eol: false,
            show_wrap_symbol: false,
            lang_settings: std::collections::BTreeMap::new(),
            custom_schemes: std::collections::BTreeMap::new(),
            custom_styles: std::collections::BTreeMap::new(),
            editorconfig: true,
            // round 21: off by default (it changes files the person did not touch)
            editorconfig_on_save: false,
            show_sidebar: false,
            split_vertical: false,
            split_position: 0,
            sync_vscroll: false,
            sync_hscroll: false,
            compare_ignore_space: false,
            compare_ignore_case: false,
            compare_ignore_eol: true,
            restore_session: true,
            ui_language: String::new(),
            mcp_enabled: false,
            mcp_mode: 0,
            mcp_folders: Vec::new(),
            shortcut_profile: 0,
            autocomplete: true,
            ac_min_chars: 2,
            ac_mode: 2,
            ac_ignore_case: false,
            calltips: true,
            auto_close: true,
            multi_edit: true,
            multi_case: true,
            multi_word: true,
            date_format: "%Y-%m-%d %H:%M:%S".into(),
            run_enabled: false,
            run_history: Vec::new(),
            run_commands: Vec::new(),
            agent_command_name: String::new(),
            agent_command: String::new(),
            agent_always_save: false,
            search_history: Vec::new(),
            fif_filter: String::new(),
            fif_folder: None,
            fif_mode: 0,
            fif_subfolders: true,
            fif_case: false,
            fif_word: false,
            fif_gitignore: true,
            fif_hidden: false,
            fif_replace: String::new(),
            recent: Vec::new(),
            last_macro: None,
            saved_macros: Vec::new(),
            custom_keys: std::collections::BTreeMap::new(),
            width: 1100,
            height: 720,
            maximized: false,
            clickable_links: true,
            search_engine: crate::links::DEFAULT_ENGINE.to_string(),
            backup_mode: 0,
            backup_dir: String::new(),
            backup_keep: 10,
            backup_days: 30,
            new_eol: 0,
            new_encoding: "UTF-8".into(),
            new_language: String::new(),
            dir_mode: 0,
            dir_fixed: String::new(),
            dir_last: String::new(),
            recent_max: 10,
            recent_full_path: false,
            word_chars: String::new(),
            caret_width: 1,
            scroll_past_end: false,
            extra_edges: Vec::new(),
            smart_highlight: true,
            smart_case: true,
            smart_word: true,
            print_printer: String::new(),
            spell_check: false,
            spell_language: String::new(),
            auto_close_tags: false,
            tag_match: true,
            tag_match_attributes: false,
            show_nonprint: false,
            export_line_numbers: false,
            clip_foreign: false,
            update_notice: true,
            print_header: [String::new(), "$(FILE_NAME)".into(), String::new()],
            print_footer: [String::new(), crate::i18n::t("Seite $(CURRENT_PRINTING_PAGE) von $(TOTAL_PAGES)").into(), "$(SHORT_DATE)".into()],
            print_margins: [15.0, 15.0, 15.0, 15.0],
            print_colour_mode: 0,
            print_line_numbers: true,
            context_menu: None,
            project_files: [String::new(), String::new(), String::new()],
            lang_exts: std::collections::BTreeMap::new(),
            custom_global: std::collections::BTreeMap::new(),
            hex_width: 16,
            long_line_warn_kb: 1024,
            extra: serde_json::Map::new(),
        }
    }
}

impl SessionTab {
    /// The unsaved text with its line endings: sessions before round 16 stored
    /// "\n" only (plus marks for mixed files) – converted to the real endings.
    pub fn restored_text(&self, text: &str) -> String {
        if self.raw_eol {
            text.to_string()
        } else {
            crate::textio::to_disk_text_marked(text, self.eol, &self.eol_marks)
        }
    }
}

/// A saved command of "Ausführen": name, command line, optional shortcut.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct SavedStyle {
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// Paket H: size relative to the font (GtkSourceView's "scale")
    #[serde(default)]
    pub scale: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct SavedMacro {
    pub name: String,
    /// GTK accelerator, empty: none
    pub accel: String,
    /// the macro in the versioned format of macro_rec.rs
    pub steps: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct SavedCommand {
    pub name: String,
    pub command: String,
    /// GTK accelerator ("<Ctrl><Alt>1"), empty: none
    pub accel: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct SessionTab {
    /// local path (older sessions; still written for readability)
    pub path: Option<String>,
    /// the file as URI (works for portal and remote files too)
    pub uri: Option<String>,
    /// Unsaved content (for new documents or documents with changes)
    pub text: Option<String>,
    pub title: Option<String>,
    pub language: Option<String>,
    pub cursor: i32,
    pub encoding: Enc,
    pub bom: bool,
    pub eol: Eol,
    pub bookmarks: Vec<i32>,
    /// state of the file on disk the unsaved text is based on (µs, bytes)
    pub disk_mtime: Option<i64>,
    pub disk_size: Option<i64>,
    /// the file was read with replacement characters (saving needs a confirmation)
    pub lossy: bool,
    pub pinned: bool,
    /// header lines (0-based) of folded blocks
    pub folds: Vec<i32>,
    /// round 20: hidden line blocks (first, last line, 0-based)
    #[serde(default)]
    pub hidden: Vec<(i32, i32)>,
    /// line breaks with their own ending (unsaved text of mixed files)
    pub eol_marks: Vec<(usize, crate::textio::Eol)>,
    /// read-only switched on by the person
    pub readonly: bool,
    /// `text` holds the real line endings (round 16); older sessions stored "\n" only
    pub raw_eol: bool,
    /// the view the tab is in (0 main, 1 other – older sessions: 0)
    pub view: u8,
    /// tab colour 0…5 (round 19)
    pub tab_colour: u8,
    /// also shown in the other view (clone)
    pub cloned: bool,
    /// issue #16: `text` holds invalid bytes of the UTF-8 file (U+EF80–U+EFFF)
    pub raw_bytes: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    pub folder: Option<String>,
    /// recently closed tabs (Ctrl+Shift+T)
    pub closed: Vec<SessionTab>,
    /// written by the emergency save (signal or crash): restore the unsaved tabs
    /// even when "Sitzung wiederherstellen" is off
    pub emergency: bool,
    /// issue #40: written for the restart after an update – the new version
    /// restores every tab, also when "Sitzung wiederherstellen" is off
    pub restart: bool,
    /// the tab selected in the other view (index into `tabs`) and the active view
    pub active2: Option<usize>,
    pub active_pane: usize,
    /// round 19: the root folders of the workspace (`folder` stays the first, for older Kladde++)
    pub folders: Vec<String>,
    /// the views one above the other, and the divider position (None: older sessions)
    pub split_vertical: Option<bool>,
    pub split_position: Option<i32>,
}

impl SessionTab {
    /// Round 28: the content of an emergency copy (for "unchanged since the last copy").
    pub fn hash_content(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.text.hash(h);
        self.uri.hash(h);
        self.title.hash(h);
        self.cursor.hash(h);
    }
}

impl Session {
    /// How much a session holds: tabs and unsaved text.
    pub fn weight(&self) -> (usize, usize) {
        (self.tabs.len(), self.tabs.iter().map(|t| t.text.as_ref().map_or(0, |s| s.len())).sum())
    }

    /// True when `self` holds clearly less than `other` – then `other` is kept
    /// as an older generation instead of being overwritten.
    pub fn clearly_smaller_than(&self, other: &Session) -> bool {
        let (tabs, bytes) = self.weight();
        let (otabs, obytes) = other.weight();
        tabs < otabs || (obytes > 1024 && bytes * 4 < obytes * 3)
    }
}

pub fn config_dir() -> PathBuf {
    glib::user_config_dir().join("kladde")
}

/// What loading the settings found (round 20).
pub struct LoadedSettings {
    pub settings: Settings,
    pub warning: Option<String>,
}

/// A damaged settings.json is never overwritten until the person agrees.
/// round 22: where the changes of a session go while settings.json is damaged
pub const SESSION_COPY: &str = "settings.json.ungespeichert";
/// round 23: the folders whose settings.json is damaged and waits for the
/// person's answer (per folder – checks and tests in parallel don't meet)
static WRITES_BLOCKED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn block_writes_in(dir: &Path) {
    if let Ok(mut v) = WRITES_BLOCKED.lock() {
        if !v.iter().any(|d| d == dir) {
            v.push(dir.to_path_buf());
        }
    }
}

/// Whether settings.json of `dir` may not be written now.
pub fn settings_writes_blocked_in(dir: &Path) -> bool {
    WRITES_BLOCKED.lock().is_ok_and(|v| v.iter().any(|d| d == dir))
}
/// The generations (.1, .2) are moved once per run, before the first save.
/// (Paket G: per folder – tests that save in parallel don't meet)
static ROTATED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Marks `dir` as rotated in this run; true when it was not yet.
fn first_rotation(dir: &Path) -> bool {
    ROTATED.lock().map(|mut v| if v.iter().any(|d| d == dir) { false } else { v.push(dir.to_path_buf()); true }).unwrap_or(false)
}

fn forget_rotation(dir: &Path) {
    if let Ok(mut v) = ROTATED.lock() {
        v.retain(|d| d != dir);
    }
}
static LOAD_WARNING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
/// round 28: the person was told once that settings.json could not be written
static CONFIG_WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn allow_settings_writes_in(dir: &Path) {
    if let Ok(mut v) = WRITES_BLOCKED.lock() {
        v.retain(|d| d != dir);
    }
}

/// The person agreed: Kladde++'s settings.json may be written again.
pub fn allow_settings_writes() {
    allow_settings_writes_in(&config_dir());
}

/// Whether Kladde++'s own settings.json may not be written now.
pub fn settings_writes_blocked() -> bool {
    settings_writes_blocked_in(&config_dir())
}

/// The message of the last load (taken once, for the window).
pub fn take_settings_warning() -> Option<String> {
    LOAD_WARNING.lock().ok().and_then(|mut w| w.take())
}

fn utc_stamp() -> String {
    glib::DateTime::now_utc().ok().and_then(|d| d.format("%Y%m%dT%H%M%SZ").ok()).map(|s| s.to_string()).unwrap_or_else(|| "0".into())
}

/// Reads settings.json of `dir`. A damaged file is copied to
/// settings.json.bad-<UTC time>, the newest good generation (.1, .2) is used,
/// and writing stays blocked until the person agrees (round 20: before, the
/// defaults silently replaced the file – macros, commands, keys gone).
pub fn load_settings_from(dir: &Path) -> LoadedSettings {
    let mut l = load_unchecked(dir);
    // round 23: values outside their range are brought into it (named)
    let fixed = l.settings.clamp_ranges();
    if !fixed.is_empty() {
        let note = crate::tr!("Werte außerhalb des erlaubten Bereichs wurden angepasst: {}.", fixed.join(", "));
        l.warning = Some(match l.warning.take() {
            Some(w) => format!("{w}\n\n{note}"),
            None => note,
        });
    }
    l
}

fn load_unchecked(dir: &Path) -> LoadedSettings {
    // write-check(settings): copies of a damaged settings.json – never by a further instance
    let main = dir.join("settings.json");
    let parse = |p: &Path| -> Result<Option<Settings>, String> {
        match std::fs::read_to_string(p) {
            Ok(s) => serde_json::from_str(&s).map(Some).map_err(|e| e.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    };
    let good_generation = || ["settings.json.1", "settings.json.2"].iter().find_map(|g| parse(&dir.join(g)).ok().flatten().map(|s| (s, *g)));
    // round 21: valid JSON with a few invalid values: those get their default,
    // everything else stays; the file is kept as .bad-<time>
    let tolerant = || -> Option<(Settings, Vec<String>)> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&main).ok()?).ok()?;
        let obj = v.as_object()?;
        let mut base = serde_json::to_value(Settings::default()).ok()?;
        let mut bad = Vec::new();
        for (k, val) in obj {
            let mut cand = base.clone();
            cand.as_object_mut()?.insert(k.clone(), val.clone());
            if serde_json::from_value::<Settings>(cand.clone()).is_ok() {
                base = cand;
                continue;
            }
            // round 22: a list or a group with a few bad entries: only those go
            let ok = |v: &serde_json::Value, base: &serde_json::Value| -> bool {
                let mut c = base.clone();
                c.as_object_mut().map(|o| o.insert(k.clone(), v.clone()));
                serde_json::from_value::<Settings>(c).is_ok()
            };
            match val {
                serde_json::Value::Array(items) => {
                    let mut kept: Vec<serde_json::Value> = Vec::new();
                    for it in items {
                        let mut next = kept.clone();
                        next.push(it.clone());
                        if ok(&serde_json::Value::Array(next.clone()), &base) {
                            kept = next;
                        }
                    }
                    let dropped = items.len() - kept.len();
                    if ok(&serde_json::Value::Array(kept.clone()), &base) && !kept.is_empty() {
                        cand = base.clone();
                        cand.as_object_mut()?.insert(k.clone(), serde_json::Value::Array(kept));
                        base = cand;
                        bad.push(crate::trn!(dropped, "{k} ({dropped} Eintrag)", "{k} ({dropped} Einträge)"));
                        continue;
                    }
                }
                serde_json::Value::Object(fields) => {
                    let mut cur = base.get(k).cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::Value::Object(Default::default()));
                    let mut dropped = Vec::new();
                    for (fk, fv) in fields {
                        let mut next = cur.clone();
                        next.as_object_mut().map(|o| o.insert(fk.clone(), fv.clone()));
                        if ok(&next, &base) {
                            cur = next;
                        } else {
                            dropped.push(format!("{k}.{fk}"));
                        }
                    }
                    if ok(&cur, &base) {
                        cand = base.clone();
                        cand.as_object_mut()?.insert(k.clone(), cur);
                        base = cand;
                        bad.extend(dropped);
                        continue;
                    }
                }
                _ => {}
            }
            bad.push(k.clone());
        }
        Some((serde_json::from_value(base).ok()?, bad))
    };
    match parse(&main) {
        Ok(Some(s)) => LoadedSettings { settings: s, warning: None },
        Err(e) if tolerant().is_some() => {
            let (s, bad) = tolerant().unwrap_or_default();
            let copy = dir.join(format!("settings.json.bad-{}", utc_stamp()));
            // Korrekturrunde M (N6): a further instance leaves the main one's folder alone
            let kept = (!crate::instance::is_further()).then(|| std::fs::copy(&main, &copy)).unwrap_or(Err(std::io::ErrorKind::PermissionDenied.into())).map(|_| crate::tr!(" Die ursprüngliche Datei liegt in „{}“.", copy.display())).unwrap_or_default();
            LoadedSettings {
                settings: s,
                warning: Some(crate::tr!(
                    "Ungültige Werte in den Einstellungen ({}) wurden auf den Standard gesetzt; alle anderen Einstellungen bleiben.{kept} ({e})",
                    bad.join(", ")
                )),
            }
        }
        Ok(None) => LoadedSettings { settings: Settings::default(), warning: None },
        Err(e) => {
            block_writes_in(dir);
            let bad = dir.join(format!("settings.json.bad-{}", utc_stamp()));
            let kept = (!crate::instance::is_further()).then(|| std::fs::copy(&main, &bad)).unwrap_or(Err(std::io::ErrorKind::PermissionDenied.into())).map(|_| crate::tr!(" Eine Kopie liegt in „{}“.", bad.display())).unwrap_or_default();
            match good_generation() {
                Some((s, g)) => LoadedSettings {
                    settings: s,
                    warning: Some(crate::tr!("Die Einstellungen (settings.json) sind beschädigt ({e}).{kept} Die Sicherung „{g}“ wird verwendet. Die beschädigte Datei wird erst überschrieben, wenn Sie zustimmen.")),
                },
                None => LoadedSettings {
                    settings: Settings::default(),
                    warning: Some(crate::tr!("Die Einstellungen (settings.json) sind beschädigt ({e}).{kept} Es gelten vorerst die Standardwerte; die beschädigte Datei wird erst überschrieben, wenn Sie zustimmen.")),
                },
            }
        }
    }
}

impl Settings {
    /// Round 23: every number into its range (the same ranges as the
    /// preferences); returns the names of the fields that were changed.
    pub fn clamp_ranges(&mut self) -> Vec<String> {
        fn c<T: PartialOrd + Copy>(v: &mut T, lo: T, hi: T, name: &str, out: &mut Vec<String>) {
            if *v < lo || *v > hi {
                *v = if *v < lo { lo } else { hi };
                out.push(name.to_string());
            }
        }
        let mut out = Vec::new();
        c(&mut self.zoom, -8, 40, "zoom", &mut out);
        c(&mut self.tab_width, 1, 16, "tab_width", &mut out);
        c(&mut self.margin_column, 40, 200, "margin_column", &mut out);
        c(&mut self.df_width, 40, 300, "df_width", &mut out);
        c(&mut self.ac_min_chars, 1, 9, "ac_min_chars", &mut out);
        c(&mut self.ac_mode, 0, 2, "ac_mode", &mut out);
        c(&mut self.color_mode, 0, 2, "color_mode", &mut out);
        c(&mut self.mcp_mode, 0, 2, "mcp_mode", &mut out);
        c(&mut self.shortcut_profile, 0, 1, "shortcut_profile", &mut out);
        c(&mut self.width, 200, 20_000, "width", &mut out);
        c(&mut self.height, 200, 20_000, "height", &mut out);
        c(&mut self.split_position, 0, 100_000, "split_position", &mut out);
        c(&mut self.backup_mode, 0, 2, "backup_mode", &mut out);
        c(&mut self.backup_keep, 1, 1000, "backup_keep", &mut out);
        c(&mut self.backup_days, 0, 3650, "backup_days", &mut out);
        c(&mut self.new_eol, 0, 2, "new_eol", &mut out);
        c(&mut self.dir_mode, 0, 2, "dir_mode", &mut out);
        c(&mut self.recent_max, 0, 30, "recent_max", &mut out);
        c(&mut self.caret_width, 1, 4, "caret_width", &mut out);
        let before = self.extra_edges.len();
        self.extra_edges.retain(|c| (1..=1000).contains(c));
        self.extra_edges.truncate(10);
        if self.extra_edges.len() != before {
            out.push("extra_edges".into());
        }
        for (lang, ls) in self.lang_settings.iter_mut() {
            if let Some(t) = ls.tab_width.as_mut() {
                c(t, 1, 16, &format!("lang_settings.{lang}.tab_width"), &mut out);
            }
            if let Some(m) = ls.margin.as_mut() {
                c(m, 0, 200, &format!("lang_settings.{lang}.margin"), &mut out);
            }
        }
        out
    }

    pub fn load() -> Settings {
        let l = load_settings_from(&config_dir());
        if let Some(w) = l.warning {
            eprintln!("kladde: {w}");
            if let Ok(mut lw) = LOAD_WARNING.lock() {
                *lw = Some(w);
            }
        }
        l.settings
    }
    /// Writes settings.json of `dir` – not while a damaged file waits for the
    /// person's answer; before the first save of a run the good file becomes
    /// .1 (and .1 becomes .2), like the session's generations.
    pub fn save_to(&self, dir: &Path) {
        // write-check(settings): settings.json of the main instance
        if settings_writes_blocked_in(dir) {
            // round 22: the session's changes are not dropped silently – they
            // go to a file of their own next to the damaged one
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::create_dir_all(dir);
                let _ = crate::textio::atomic_write_private(&dir.join(SESSION_COPY), s.as_bytes());
            }
            return;
        }
        let _ = std::fs::create_dir_all(dir);
        let main = dir.join("settings.json");
        if first_rotation(dir) {
            let ok = std::fs::read_to_string(&main).ok().is_some_and(|s| serde_json::from_str::<Settings>(&s).is_ok());
            if ok {
                let _ = std::fs::rename(dir.join("settings.json.1"), dir.join("settings.json.2"));
                if let Ok(b) = std::fs::read(&main) {
                    let _ = crate::textio::atomic_write_private(&dir.join("settings.json.1"), &b);
                }
            } else {
                forget_rotation(dir);
            }
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            // only for the person: the run history may hold secrets
            // round 28: a settings.json the person linked (dotfiles) gets the
            // change at its target; an unsafe link is kept and not written – said once
            if let Err(e) = crate::textio::atomic_write_config(&main, s.as_bytes(), true) {
                eprintln!("kladde: settings not saved: {e}");
                if !CONFIG_WARNED.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    let msg = e.to_string();
                    gtk::glib::idle_add_once(move || {
                        if let Some(ed) = crate::fileio::the_editor() {
                            ed.show_error(crate::i18n::t("Einstellungen nicht gespeichert"), &msg);
                        }
                    });
                }
            }
        }
    }
    pub fn save(&self) {
        // round 28: a further Kladde++ (instance.rs) never writes the settings
        if crate::instance::is_further() {
            return;
        }
        self.save_to(&config_dir());
    }
    pub fn add_mcp_folder(&mut self, path: &str) {
        if !self.mcp_folders.iter().any(|p| p == path) {
            self.mcp_folders.push(path.to_string());
        }
    }
    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_string());
        // Paket F: the length chosen in the preferences (0–30)
        self.recent.truncate(self.recent_max.min(30) as usize);
    }
}

// ---------------------------------------------------------------------------
// session file: never lose it
// ---------------------------------------------------------------------------

pub const SESSION: &str = "session.json";
pub const SESSION_PREV: &str = "session.json.prev";

/// What loading the session found (with a message when something was wrong).
pub struct LoadedSession {
    pub session: Session,
    pub warning: Option<String>,
}

fn parse_session(path: &Path) -> Result<Option<Session>, String> {
    match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).map(Some).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Moves a damaged file aside as `<name>.bad` (or `.bad.1`, …), never over an older one.
fn keep_bad(path: &Path) -> Option<PathBuf> {
    // write-check(settings): a damaged file moved aside – never by a further instance
    // (issue #10) a further instance leaves the main one's files where they are
    if crate::instance::is_further() {
        return None;
    }
    let name = path.file_name()?.to_string_lossy().to_string();
    for n in 0..100 {
        let bad = path.with_file_name(if n == 0 { format!("{name}.bad") } else { format!("{name}.bad.{n}") });
        if !bad.exists() {
            return std::fs::rename(path, &bad).ok().map(|_| bad);
        }
    }
    None
}

/// Older generations, newest first (`.prev` is the name used by earlier versions).
pub const GENERATIONS: [&str; 3] = ["session.json.1", "session.json.2", SESSION_PREV];
/// An older generation is also kept at least this often.
const GENERATION_AGE: std::time::Duration = std::time::Duration::from_secs(30 * 60);

fn first_good_generation(dir: &Path) -> Option<(Session, &'static str)> {
    GENERATIONS
        .iter()
        .find_map(|g| parse_session(&dir.join(g)).ok().flatten().map(|s| (s, *g)))
}

pub fn load_session_from(dir: &Path) -> LoadedSession {
    let main = dir.join(SESSION);
    match parse_session(&main) {
        Ok(Some(s)) => LoadedSession { session: s, warning: None },
        Ok(None) => match first_good_generation(dir) {
            Some((s, g)) => LoadedSession {
                session: s,
                warning: Some(crate::tr!("Die Sitzungsdatei fehlte; die Sicherung „{g}“ wurde wiederhergestellt.")),
            },
            None => LoadedSession { session: Session::default(), warning: None },
        },
        Err(e) => {
            let kept = keep_bad(&main)
                .map(|b| crate::tr!(" Sie wurde als „{}“ aufgehoben.", b.display()))
                .unwrap_or_default();
            match first_good_generation(dir) {
                Some((s, g)) => LoadedSession {
                    session: s,
                    warning: Some(crate::tr!("Die Sitzungsdatei war beschädigt ({e}).{kept} Die Sicherung „{g}“ wurde geladen.")),
                },
                None => LoadedSession {
                    session: Session::default(),
                    warning: Some(crate::tr!("Die Sitzungsdatei war beschädigt ({e}).{kept}")),
                },
            }
        }
    }
}

/// Writes the session atomically. The current file becomes an older generation
/// (`.1` → `.2`) when the new session holds clearly less (fewer tabs or much
/// less unsaved text) or the last generation is older than 30 minutes – so a
/// smaller session never replaces the bigger one in all three places.
#[cfg(test)]
pub fn save_session_to(dir: &Path, session: &Session) -> std::io::Result<()> {
    save_session_if(dir, session, &|| true).map(|_| ())
}

/// `save_session_to`, asking `still_wanted()` before rotating and before the
/// final rename (a newer save may have started meanwhile).
fn save_session_if(dir: &Path, session: &Session, still_wanted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    // write-path(own): the session file in the configuration folder
    // write-check(settings): the session of the main instance – never by a further instance
    // (issue #10) the session belongs to the main instance (its callers decide too)
    if crate::instance::is_further() {
        return Ok(false);
    }
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(session)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let main = dir.join(SESSION);
    if let Ok(Some(current)) = parse_session(&main) {
        let g1 = dir.join(GENERATIONS[0]);
        let g2 = dir.join(GENERATIONS[1]);
        let age = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        let g1_old = age(&g1).is_none_or(|a| a > GENERATION_AGE);
        if !still_wanted() {
            return Ok(false);
        }
        if session.clearly_smaller_than(&current) || g1_old {
            // ".2" keeps the biggest session of the last day: the previous ".1" only
            // moves there when it is at least as big, or ".2" is old or missing –
            // so a big session never disappears after a few smaller ones
            if let Ok(Some(prev1)) = parse_session(&g1) {
                let keep_g2 = match parse_session(&g2) {
                    Ok(Some(old2)) => {
                        age(&g2).is_some_and(|a| a <= BIGGEST_AGE) && prev1.clearly_smaller_than(&old2)
                    }
                    _ => false,
                };
                if !keep_g2 {
                    std::fs::copy(&g1, &g2)?;
                }
            }
            std::fs::copy(&main, &g1)?;
        }
        // the single ".prev" of older versions is replaced by the generations
        if g1.exists() {
            let _ = std::fs::remove_file(dir.join(SESSION_PREV));
        }
    }
    // the last check and the rename under the (short) reservation lock: a newer
    // save can't reserve between "still wanted?" and the rename
    // the session holds unsaved text: only for the person (0600)
    crate::textio::with_private(|| crate::textio::atomic_write_if(&main, json.as_bytes(), still_wanted, Some(&RESERVE_LOCK)))
}

/// How long ".2" keeps the biggest session.
const BIGGEST_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Sequence numbers of session saves: a save collected earlier never overwrites
/// a newer one (or the emergency save), even when its worker thread finishes later.
static NEXT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
/// The newest sequence number that may write; only checked and reserved under
/// the lock – writing, fsync and rename happen without it.
static RESERVED_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RESERVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn next_session_seq() -> u64 {
    NEXT_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
}

/// Whether the save was written (false: a newer one was written already).
pub fn save_session_seq(dir: &Path, session: &Session, seq: u64) -> std::io::Result<bool> {
    use std::sync::atomic::Ordering;
    {
        let _guard = RESERVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if seq <= RESERVED_SEQ.load(Ordering::SeqCst) {
            return Ok(false);
        }
        RESERVED_SEQ.store(seq, Ordering::SeqCst);
    }
    // a newer save that reserved meanwhile wins: this one then doesn't rename
    save_session_if(dir, session, &|| RESERVED_SEQ.load(Ordering::SeqCst) == seq)
}

impl Session {
    pub fn load() -> LoadedSession {
        load_session_from(&config_dir())
    }
    /// Writes with a sequence number taken when the session was collected.
    pub fn save_seq(&self, seq: u64) -> std::io::Result<bool> {
        save_session_seq(&config_dir(), self, seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-session-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in [SESSION, SESSION_PREV, "session.json.1", "session.json.2", "session.json.bad", "session.json.bad.1"] {
            let _ = std::fs::remove_file(d.join(f));
        }
        d
    }

    #[test]
    fn sessions_before_two_views_still_load() {
        // a session of round 15: no view, no clone, "\n" text with marks
        let old = r#"{"tabs":[{"uri":"file:///tmp/a.txt","text":"a\nb\nc","encoding":"Windows1252","eol":"CrLf","eol_marks":[[1,"Lf"]]}],"active":0,"folder":null,"closed":[],"emergency":false}"#;
        let s: Session = serde_json::from_str(old).unwrap();
        let t = &s.tabs[0];
        assert_eq!((t.view, t.cloned, t.raw_eol), (0, false, false));
        assert_eq!(t.restored_text(t.text.as_deref().unwrap()), "a\r\nb\nc");
        assert_eq!((s.active2, s.active_pane), (None, 0));
    }

    fn sample() -> Session {
        Session {
            tabs: vec![
                SessionTab {
                    uri: Some("file:///tmp/a.txt".into()),
                    text: Some("unsaved\ntext".into()),
                    encoding: Enc::Windows1252,
                    eol: Eol::CrLf,
                    disk_mtime: Some(123),
                    disk_size: Some(9),
                    ..Default::default()
                },
                SessionTab { title: Some("Neu 1".into()), text: Some("Grüße 😀".into()), bom: true, ..Default::default() },
            ],
            active: 1,
            folder: Some("/tmp".into()),
            closed: vec![SessionTab { uri: Some("file:///tmp/closed.txt".into()), ..Default::default() }],
            emergency: false,
            restart: false,
            active2: None,
            active_pane: 0,
            split_vertical: Some(true),
            split_position: Some(333),
            folders: vec!["/tmp".into()],
        }
    }

    #[test]
    fn save_and_restore() {
        let d = tmp("roundtrip");
        save_session_to(&d, &sample()).unwrap();
        let back = load_session_from(&d);
        assert!(back.warning.is_none());
        assert_eq!(back.session, sample());
        let mut s2 = sample();
        s2.active = 0;
        save_session_to(&d, &s2).unwrap();
        // the first save after start keeps a generation
        assert_eq!(parse_session(&d.join("session.json.1")).unwrap().unwrap(), sample());
        assert_eq!(load_session_from(&d).session, s2);
    }

    #[test]
    fn smaller_session_never_replaces_all_generations() {
        let d = tmp("generations");
        let big = sample();
        save_session_to(&d, &big).unwrap();
        save_session_to(&d, &big).unwrap(); // .1 = big (first rotation)
        // many saves of a session that lost a tab
        let mut small = big.clone();
        small.tabs.pop();
        for _ in 0..5 {
            save_session_to(&d, &small).unwrap();
        }
        // same-size saves don't rotate, so the big session survives in a generation
        let gens: Vec<Session> = ["session.json.1", "session.json.2"]
            .iter()
            .filter_map(|g| parse_session(&d.join(g)).ok().flatten())
            .collect();
        assert!(gens.iter().any(|g| *g == big), "big session lost");
        assert!(small.clearly_smaller_than(&big));
        assert!(!big.clearly_smaller_than(&small));
    }

    #[test]
    fn big_session_survives_a_shrinking_series() {
        let d = tmp("shrinking");
        let mut big = sample();
        for i in 0..6 {
            big.tabs.push(SessionTab { title: Some(format!("T{i}")), text: Some("x".repeat(2000)), ..Default::default() });
        }
        save_session_to(&d, &big).unwrap();
        // the session gets smaller step by step (tabs closed one by one)
        let mut cur = big.clone();
        for _ in 0..6 {
            cur.tabs.pop();
            save_session_to(&d, &cur).unwrap();
        }
        let gens: Vec<Session> = GENERATIONS
            .iter()
            .filter_map(|g| parse_session(&d.join(g)).ok().flatten())
            .collect();
        assert!(gens.iter().any(|g| *g == big), "the biggest session must stay in a generation");
    }

    #[test]
    fn older_save_never_overwrites_newer() {
        let d = tmp("sequence");
        let mut newer = sample();
        newer.emergency = true;
        let old_seq = next_session_seq();
        let new_seq = next_session_seq();
        assert!(save_session_seq(&d, &newer, new_seq).unwrap());
        // the older background save finishes later: skipped
        assert!(!save_session_seq(&d, &sample(), old_seq).unwrap());
        assert!(load_session_from(&d).session.emergency);
    }

    #[test]
    fn damaged_session_is_kept_and_previous_used() {
        let d = tmp("damaged");
        save_session_to(&d, &sample()).unwrap();
        save_session_to(&d, &sample()).unwrap(); // now there is a generation
        std::fs::write(d.join(SESSION), "{ not json").unwrap();
        let back = load_session_from(&d);
        assert_eq!(back.session, sample());
        assert!(back.warning.unwrap().contains("beschädigt"));
        assert_eq!(std::fs::read_to_string(d.join("session.json.bad")).unwrap(), "{ not json");
        std::fs::write(d.join(SESSION), "also broken").unwrap();
        load_session_from(&d);
        assert_eq!(std::fs::read_to_string(d.join("session.json.bad")).unwrap(), "{ not json");
        assert_eq!(std::fs::read_to_string(d.join("session.json.bad.1")).unwrap(), "also broken");
    }

    #[test]
    fn old_sessions_still_load() {
        let d = tmp("old");
        std::fs::write(
            d.join(SESSION),
            r#"{"tabs":[{"path":"/x/y.txt","text":"t","encoding":"Utf8Bom","eol":"Lf","cursor":3}],"active":0}"#,
        )
        .unwrap();
        let back = load_session_from(&d).session;
        assert_eq!(back.tabs[0].path.as_deref(), Some("/x/y.txt"));
        assert_eq!(back.tabs[0].encoding, Enc::Utf8Bom);
    }
}
