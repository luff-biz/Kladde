// SPDX-License-Identifier: GPL-3.0-or-later
//! One open document: buffer, view, file information, encoding and line endings.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

pub use crate::textio::{normalize_eol, Decoded, Enc, Eol};

/// The state of a file on disk: modification time (µs) and size (bytes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp {
    pub mtime_us: i64,
    pub size: i64,
}

impl Stamp {
    pub fn from_info(info: &gio::FileInfo) -> Stamp {
        let mtime_us = info.modification_date_time().map(|t| t.to_unix() * 1_000_000 + t.microsecond() as i64).unwrap_or(0);
        Stamp { mtime_us, size: info.size() }
    }
}

/// Result of looking at a file on disk (asynchronously, with a time limit).
#[derive(Clone, Debug, PartialEq)]
pub enum Probe {
    Exists(Stamp),
    Missing,
    /// e.g. a network share that is not mounted or does not answer
    Unreachable(String),
}

/// Looks at `file` without ever blocking the main thread (a dead mount only
/// makes this future wait – at most 5 seconds).
pub async fn probe(file: &gio::File) -> Probe {
    let fut = file.query_info_future(
        "time::modified,time::modified-usec,standard::size",
        gio::FileQueryInfoFlags::NONE,
        glib::Priority::DEFAULT,
    );
    match glib::future_with_timeout(std::time::Duration::from_secs(5), fut).await {
        Ok(Ok(info)) => Probe::Exists(Stamp::from_info(&info)),
        Ok(Err(e)) if e.matches(gio::IOErrorEnum::NotFound) => Probe::Missing,
        Ok(Err(e)) => Probe::Unreachable(e.message().to_string()),
        Err(_) => Probe::Unreachable(crate::i18n::t("Zeitüberschreitung – der Speicherort antwortet nicht").into()),
    }
}

/// Why a document can't be changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditBlock {
    Placeholder,
    Loading,
    ReadOnly,
    /// round 30 (Korrekturrunde K, 5): sorting runs in the background
    Busy,
    /// issue #34: "Alle ersetzen" runs (with progress) in a big document
    Replacing,
}

impl EditBlock {
    pub fn de(self) -> &'static str {
        match self {
            EditBlock::Placeholder => crate::i18n::t("Die Datei konnte nicht gelesen werden; dieser Tab hält nur ihren Platz."),
            EditBlock::Loading => crate::i18n::t("Das Dokument wird gerade geladen."),
            EditBlock::ReadOnly => crate::i18n::t("Das Dokument ist schreibgeschützt."),
            EditBlock::Busy => crate::i18n::t("Das Dokument wird gerade sortiert."),
            EditBlock::Replacing => crate::i18n::t("Im Dokument wird gerade ersetzt."),
        }
    }
    pub fn en(self) -> &'static str {
        match self {
            EditBlock::Placeholder => "This tab is a placeholder for a file that could not be read; it cannot be changed or saved.",
            EditBlock::Loading => "The document is still loading; try again in a moment.",
            EditBlock::ReadOnly => "The document is read-only in the editor; it cannot be changed or saved.",
            EditBlock::Busy => "The document is being sorted; try again in a moment.",
            EditBlock::Replacing => "A replacement runs in the document; try again in a moment.",
        }
    }
}

/// Round 28: lines longer than this (characters) switch the syntax highlighting of a document off.
pub const HIGHLIGHT_MAX_LINE: i32 = 100_000;

/// What the banner above the text currently tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    None,
    /// the file changed on disk – button "Neu laden"
    ChangedOnDisk,
    /// restored from the session, file not reachable
    Missing,
    /// characters lost while decoding
    Lossy,
    /// mixed line endings found while loading
    MixedEol,
    /// buffer content could not be verified – read only
    ReadOnly,
    /// the file could not be reached; the tab is kept – button "Erneut versuchen"
    Unreachable,
    /// issue #14: no write permission – opened read-only, button "Trotzdem bearbeiten"
    NoWrite,
    /// issue #16: UTF-8 with a few invalid bytes (kept) – button "Neu laden als …"
    RawBytes,
    /// issue #28: the encoding was guessed (a legacy encoding) – button "Als
    /// UTF-8 neu laden (kaputte Bytes behalten)"
    Guessed,
    /// issue #28: guessed as UTF-16 without BOM – button "Neu laden als …"
    GuessedUtf16,
}

pub struct Document {
    pub id: u32,
    pub buffer: sourceview5::Buffer,
    pub view: sourceview5::View,
    pub map: sourceview5::Map,
    #[allow(dead_code)]
    pub scroller: gtk::ScrolledWindow,
    pub banner: adw::Banner,
    /// round 27: the warning about direction characters ("Trojan Source") –
    /// a banner of its own below `banner`, so a notice about the encoding or
    /// the line endings never hides it (both stay visible)
    pub bidi_banner: adw::Banner,
    pub root: gtk::Box,
    pub search: sourceview5::SearchContext,
    /// the file on disk (portal, local or remote); None for new documents
    pub file: RefCell<Option<gio::File>>,
    pub untitled: String,
    /// never `Enc::Utf8Bom`; the BOM is the separate `bom` flag.
    /// Korrekturrunde M (N1): encoding, BOM and line ending are `Watched` –
    /// every change of one of them counts in `format` (see `generation`)
    pub encoding: Watched<Enc>,
    pub bom: Watched<bool>,
    /// (N1) the changes of encoding, BOM and line ending and who waits for them
    pub format: std::rc::Rc<FormatWatch>,
    /// the encoding was guessed while loading (no BOM, not UTF-8)
    pub enc_guessed: Cell<bool>,
    /// issue #16: the text holds invalid bytes of its UTF-8 file (U+EF80–U+EFFF), written back as they were
    pub raw_bytes: Cell<bool>,
    /// issue #13: the person moved the file to the trash from this tab – closing it then
    /// doesn't ask (the text stays in the closed tabs, round 21)
    pub trashed: Cell<bool>,
    pub eol: Watched<Eol>,
    /// mtime/size of the file when it was loaded or saved last
    pub stamp: Cell<Option<Stamp>>,
    /// characters were lost when decoding (U+FFFD); saving needs a confirmation
    pub lossy: Cell<bool>,
    /// a temporary tab of a comparison (saved / committed version): never in
    /// the session or the emergency save
    pub temp: Cell<bool>,
    /// opened with "Trotzdem öffnen" although it is no text file
    pub lenient: Cell<bool>,
    /// device and inode of the loaded file (round 19: a hard link to an open file
    /// opens no second tab)
    pub file_id: Cell<Option<(u64, u64)>>,
    /// tab colour 0 (none) … 5 (round 19, kept in the session)
    pub tab_colour: Cell<u8>,
    /// .editorconfig of the file (round 19)
    pub editorconfig: RefCell<Option<crate::editorconfig::Props>>,
    /// where the indentation comes from (status bar)
    pub indent_source: RefCell<crate::langsettings::Source>,
    /// comment characters of the language settings (instead of the language's own)
    pub comment_override: RefCell<Option<String>>,
    pub block_comment_override: RefCell<Option<(String, String)>>,
    /// restored from the session while its file was not reachable
    pub missing: Cell<bool>,
    pub notice: Cell<Notice>,
    /// counts every change of the buffer (to know whether it changed while saving)
    pub edits: std::rc::Rc<Cell<u64>>,
    /// Issue #7: opened "eingeschränkt" because of a very long line – no line
    /// wrapping whatever the preferences say (and read-only)
    pub no_wrap: Cell<bool>,
    /// Issue #7: the question about a very long line was answered for this tab
    pub long_line_answered: Cell<bool>,
    /// the file could not be read (e.g. NAS not mounted): the tab only keeps
    /// its place; nothing in it may ever be saved over the file
    pub placeholder: Cell<bool>,
    /// the file is being read; typing would be replaced by the loaded text
    pub loading: Cell<bool>,
    /// where the change that is running comes from (see `edit`)
    pub edit_origin: Cell<Option<crate::macro_rec::Origin>>,
    /// an edit at many cursors is running: per-change handlers wait for its end
    pub bulk: Cell<bool>,
    /// what those handlers do once after such an edit
    #[allow(clippy::type_complexity)]
    pub after_bulk: RefCell<Vec<Box<dyn Fn()>>>,
    /// issue #34: how many `docreplace::quiet` steps hold `bulk` now
    pub bulk_owner: Cell<u32>,
    /// cursors of multi edits for undo/redo (see multicursor.rs)
    pub multi_undo: RefCell<Vec<crate::multicursor::UndoCarets>>,
    pub multi_redo: RefCell<Vec<crate::multicursor::UndoCarets>>,
    /// round 20: the change history (margin bar)
    pub ch: crate::changehist::DocHistory,
    /// round 20: hidden lines ("Zeilen ausblenden")
    pub hidden_lines: RefCell<Vec<(gtk::TextMark, gtk::TextMark)>>,
    /// the view that had the focus last (main view or F8)
    pub active_view: RefCell<gtk::glib::WeakRef<sourceview5::View>>,
    /// a save of this document is running; further saves wait in `pending_saves`
    pub saving: Cell<bool>,
    #[allow(clippy::type_complexity)]
    pub pending_saves: RefCell<std::collections::VecDeque<Box<dyn FnOnce(&std::rc::Rc<crate::editor::Editor>)>>>,
    pub monitor: RefCell<Option<gio::FileMonitor>>,
    pub folds: RefCell<Vec<crate::folding::Fold>>,
    /// foldable blocks: first line -> last line
    pub regions: RefCell<std::collections::BTreeMap<i32, i32>>,
    /// hidden-line cache, background computation, further fold margins
    pub fold: crate::folding::FoldState,
    /// the fold margin left of the text
    pub fold_margin: sourceview5::GutterRendererPixbuf,
    /// Kladde++'s own line numbers (hidden lines stay empty)
    pub line_numbers: RefCell<Option<sourceview5::GutterRendererText>>,
    /// second view of the same text (F8), when open
    /// the clone in the other view: its page child (a box) and its editor view
    pub clone_view: RefCell<Option<(gtk::Box, sourceview5::View)>>,
    /// line numbers of the second view, and buffer handlers to disconnect when it closes
    pub clone_numbers: RefCell<Option<sourceview5::GutterRendererText>>,
    pub clone_handlers: RefCell<Vec<gtk::glib::SignalHandlerId>>,
    /// word completion for this buffer (when switched on)
    pub completion_words: RefCell<Option<sourceview5::CompletionWords>>,
    /// read-only switched on by the person (Bearbeiten → Schreibschutz)
    pub user_readonly: Cell<bool>,
    /// "Überwachen (tail -f)" is on: read-only, follows the file
    pub monitoring: Cell<bool>,
    /// round 30 (Korrekturrunde K, 5): sorting runs in the background – the
    /// document is held (a state of its own: `sync_editable` keeps it)
    pub sorting: Cell<bool>,
    /// issue #34: "Alle ersetzen" runs with progress – the document is held
    pub replacing: Cell<bool>,
    /// issue #34: states (edit counter) whose undo or redo is a bulk step – it
    /// runs without the search contexts and per-change work (docreplace::quiet)
    pub big_steps: RefCell<std::collections::HashSet<u64>>,
    /// monitoring: bytes of the file shown so far, the timer, a read is running
    pub tail_known: Cell<u64>,
    pub tail_timer: RefCell<Option<glib::SourceId>>,
    pub tail_busy: Cell<bool>,
    /// monitoring: identity and last bytes of the shown file (monitor.rs)
    pub tail: RefCell<crate::monitor::TailState>,
    /// changed by an AI client (MCP) since the last save/load
    pub ai_changed: std::rc::Rc<Cell<bool>>,
    /// text goes in exactly as given (loading, monitoring): its line breaks are
    /// not turned into the document's ending
    pub raw_insert: Cell<bool>,
}

/// Korrekturrunde M (N1): how often encoding, BOM or line ending of a document
/// changed, and the callbacks that want to know it at once (the hex view).
#[derive(Default)]
pub struct FormatWatch {
    pub gen: Cell<u64>,
    listeners: RefCell<Vec<(u64, std::rc::Rc<dyn Fn()>)>>,
    next: Cell<u64>,
}

impl FormatWatch {
    fn bump(&self) {
        self.gen.set(self.gen.get() + 1);
        let ls: Vec<std::rc::Rc<dyn Fn()>> = self.listeners.borrow().iter().map(|(_, f)| f.clone()).collect();
        for f in ls {
            f();
        }
    }

    /// Calls `f` after every change of encoding, BOM or line ending; the id
    /// goes to `disconnect`.
    pub fn connect(&self, f: impl Fn() + 'static) -> u64 {
        let id = self.next.get() + 1;
        self.next.set(id);
        self.listeners.borrow_mut().push((id, std::rc::Rc::new(f)));
        id
    }

    pub fn disconnect(&self, id: u64) {
        self.listeners.borrow_mut().retain(|(i, _)| *i != id);
    }
}

/// (N1) A property of the file format of a document: like a `Cell`, but every
/// change (a different value) counts in the document's `FormatWatch`.
pub struct Watched<T: Copy + PartialEq> {
    v: Cell<T>,
    w: std::rc::Rc<FormatWatch>,
}

impl<T: Copy + PartialEq> Watched<T> {
    pub fn new(v: T, w: &std::rc::Rc<FormatWatch>) -> Self {
        Watched { v: Cell::new(v), w: w.clone() }
    }

    pub fn get(&self) -> T {
        self.v.get()
    }

    pub fn set(&self, v: T) {
        if self.v.get() != v {
            self.v.set(v);
            self.w.bump();
        }
    }
}

impl Document {
    /// Korrekturrunde M (N1): one number for every change of the document's
    /// bytes – its text and its encoding, BOM and line ending.
    pub fn generation(&self) -> u64 {
        self.edits.get() + self.format.gen.get()
    }

    pub fn new(id: u32, untitled: String, settings: &sourceview5::SearchSettings) -> Document {
        let buffer = sourceview5::Buffer::new(None);
        buffer.set_highlight_matching_brackets(true);
        buffer.set_highlight_syntax(true);
        buffer.set_implicit_trailing_newline(false);

        let view = crate::kview::KladdeView::for_buffer(&buffer);
        view.add_css_class("kladde-editor");
        view.set_monospace(true);
        view.set_show_line_numbers(true);
        view.set_show_line_marks(true);
        view.set_highlight_current_line(true);
        view.set_auto_indent(true);
        view.set_smart_backspace(true);
        view.set_smart_home_end(sourceview5::SmartHomeEndType::Before);
        view.set_indent_on_tab(true);
        view.set_top_margin(6);
        view.set_bottom_margin(120);
        view.set_left_margin(6);
        view.set_vexpand(true);
        view.set_hexpand(true);
        view.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Texteditor"))]);
        // the context menu: GTK's cut/copy/paste/delete/select all plus Kladde++'s entries
        // (Paket H: the person's own, Einstellungen → Kontextmenü)
        view.set_extra_menu(Some(&crate::ctxmenu::menu()));

        let bookmark = sourceview5::MarkAttributes::new();
        bookmark.set_icon_name("user-bookmarks-symbolic");
        bookmark.set_background(&gtk::gdk::RGBA::new(0.21, 0.52, 0.89, 0.18));
        view.set_mark_attributes("bookmark", &bookmark, 10);
        // fold margin (after line numbers and marks)
        let fold_margin = crate::kview::new_pixbuf_renderer();
        fold_margin.set_width_request(16);
        sourceview5::prelude::ViewExt::gutter(&view, gtk::TextWindowType::Left).insert(&fold_margin, 50);

        let scroller = gtk::ScrolledWindow::builder()
            .child(&view)
            .hexpand(true)
            .vexpand(true)
            .build();

        let map = sourceview5::Map::new();
        // (issue #21: like the text, the document map stays left to right)
        map.set_direction(gtk::TextDirection::Ltr);
        map.set_view(&view);
        map.set_visible(false);
        // issue #27: the map shares the buffer – it must not hand it to PRIMARY either
        crate::primary::detach(&map);

        let banner = adw::Banner::new("");
        let bidi_banner = adw::Banner::new("");
        bidi_banner.set_button_label(Some(crate::i18n::t("Ausblenden")));
        bidi_banner.connect_button_clicked(|b| b.set_revealed(false));

        let hbox = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        hbox.append(&scroller);
        hbox.append(&map);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&banner);
        root.append(&bidi_banner);
        root.append(&hbox);

        crate::marks::create_tags(&buffer);
        let edits = std::rc::Rc::new(Cell::new(0u64));
        let format = std::rc::Rc::new(FormatWatch::default());
        let e2 = edits.clone();
        buffer.connect_changed(move |_| e2.set(e2.get() + 1));

        // "changed by an AI client" ends with the next save or load (unmodified)
        let ai_changed = std::rc::Rc::new(Cell::new(false));
        let a2 = ai_changed.clone();
        buffer.connect_modified_changed(move |b| {
            if !b.is_modified() {
                a2.set(false);
            }
        });
        let search = sourceview5::SearchContext::new(&buffer, Some(settings));
        search.set_highlight(false);

        Document {
            id,
            buffer,
            view,
            map,
            scroller,
            banner,
            bidi_banner,
            root,
            search,
            file: RefCell::new(None),
            untitled,
            encoding: Watched::new(Enc::Utf8, &format),
            bom: Watched::new(false, &format),
            format: format.clone(),
            enc_guessed: Cell::new(false),
            raw_bytes: Cell::new(false),
            trashed: Cell::new(false),
            eol: Watched::new(Eol::Lf, &format),
            stamp: Cell::new(None),
            lossy: Cell::new(false),
            temp: Cell::new(false),
            lenient: Cell::new(false),
            file_id: Cell::new(None),
            tab_colour: Cell::new(0),
            editorconfig: RefCell::new(None),
            indent_source: RefCell::new(crate::langsettings::Source::Global),
            comment_override: RefCell::new(None),
            block_comment_override: RefCell::new(None),
            missing: Cell::new(false),
            notice: Cell::new(Notice::None),
            edits,
            no_wrap: Cell::new(false),
            long_line_answered: Cell::new(false),
            placeholder: Cell::new(false),
            loading: Cell::new(false),
            edit_origin: Cell::new(None),
            bulk: Cell::new(false),
            after_bulk: RefCell::new(Vec::new()),
            bulk_owner: Cell::new(0),
            multi_undo: RefCell::new(Vec::new()),
            multi_redo: RefCell::new(Vec::new()),
            ch: Default::default(),
            hidden_lines: RefCell::new(Vec::new()),
            active_view: RefCell::new(gtk::glib::WeakRef::new()),
            saving: Cell::new(false),
            pending_saves: RefCell::new(std::collections::VecDeque::new()),
            monitor: RefCell::new(None),
            folds: RefCell::new(Vec::new()),
            regions: RefCell::new(std::collections::BTreeMap::new()),
            fold: Default::default(),
            fold_margin,
            line_numbers: RefCell::new(None),
            clone_view: RefCell::new(None),
            clone_numbers: RefCell::new(None),
            clone_handlers: RefCell::new(Vec::new()),
            completion_words: RefCell::new(None),
            user_readonly: Cell::new(false),
            monitoring: Cell::new(false),
            sorting: Cell::new(false),
            replacing: Cell::new(false),
            big_steps: RefCell::new(std::collections::HashSet::new()),
            tail_known: Cell::new(0),
            tail_timer: RefCell::new(None),
            tail_busy: Cell::new(false),
            tail: RefCell::new(Default::default()),
            ai_changed,
            raw_insert: Cell::new(false),
        }
    }

    /// Local path of the file (also for portal files), if it has one.
    pub fn path(&self) -> Option<PathBuf> {
        self.file.borrow().as_ref().and_then(|f| f.path())
    }

    /// A readable name of the file location for messages.
    pub fn location(&self) -> String {
        match &*self.file.borrow() {
            Some(f) => f.path().map(|p| p.display().to_string()).unwrap_or_else(|| f.uri().to_string()),
            None => self.untitled.clone(),
        }
    }

    pub fn set_file(&self, file: Option<gio::File>) {
        *self.file.borrow_mut() = file;
        self.file_id.set(None);
    }

    pub fn title(&self) -> String {
        match &*self.file.borrow() {
            Some(f) => f
                .basename()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| f.uri().to_string()),
            None => self.untitled.clone(),
        }
    }

    pub fn folder(&self) -> Option<String> {
        if let Some(f) = self.file.borrow().as_ref() {
            if f.path().is_none() {
                return f.parent().map(|p| p.uri().to_string());
            }
        }
        self.path().and_then(|p| {
            p.parent().map(|d| {
                let home = glib::home_dir();
                let d = d.to_path_buf();
                match d.strip_prefix(&home) {
                    Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
                    Ok(rest) => format!("~/{}", rest.display()),
                    Err(_) => d.display().to_string(),
                }
            })
        })
    }

    pub fn is_modified(&self) -> bool {
        self.buffer.is_modified()
    }

    /// Issue #13: whether closing would lose text – changed, or its file was
    /// deleted or moved outside Kladde++ (then the text is only here, like
    /// Notepad++'s "Keep non existing file in editor?").
    pub fn unsaved(&self) -> bool {
        // issue #60: a comparison with the saved text after an undo is made now
        crate::savepoint::settle_now(self);
        self.is_modified() || (self.missing.get() && !self.trashed.get() && !self.placeholder.get() && self.file.try_borrow().is_ok_and(|f| f.is_some()))
    }

    pub fn text(&self) -> String {
        let (s, e) = self.buffer.bounds();
        self.buffer.text(&s, &e, true).to_string()
    }

    pub fn is_empty_untitled(&self) -> bool {
        self.file.borrow().is_none() && !self.is_modified() && self.buffer.char_count() == 0
    }

    pub fn language_name(&self) -> String {
        self.buffer
            .language()
            .map(|l| l.name().to_string())
            .unwrap_or_else(|| crate::i18n::t("Normaler Text").to_string())
    }

    pub fn language_id(&self) -> Option<String> {
        self.buffer.language().map(|l| l.id().to_string())
    }

    pub fn guess_language(&self) {
        let lm = crate::udl::manager();
        let Some(name) = self.file.borrow().as_ref().and_then(|f| f.basename()).map(|b| b.to_string_lossy().to_string())
        else {
            return;
        };
        let (s, mut e) = self.buffer.bounds();
        if e.offset() > 4096 {
            e = self.buffer.iter_at_offset(4096);
        }
        let head = self.buffer.text(&s, &e, true);
        let (ctype, _) = gio::content_type_guess(Some(&name), head.as_bytes());
        // an imported language (round 20) wins for its extensions, like in Notepad++
        // Paket H: further extensions of the person (Stil-Konfigurator) first
        let lang = crate::fileio::the_editor()
            .and_then(|ed| crate::stylecfg::language_for_ext(&ed, &name))
            .or_else(|| crate::udl::language_for_file(&name))
            .and_then(|id| lm.language(&id))
            .or_else(|| lm.guess_language(Some(&name), Some(&ctype)));
        self.set_language_checked(lang.as_ref());
    }

    /// Round 28: whether a line is longer than `HIGHLIGHT_MAX_LINE` characters.
    pub fn has_long_line(&self) -> bool {
        (0..self.buffer.line_count()).any(|l| self.buffer.iter_at_line(l).is_some_and(|it| it.chars_in_line() > HIGHLIGHT_MAX_LINE))
    }

    /// Sets the language – but not for a document with a line of more than
    /// `HIGHLIGHT_MAX_LINE` characters: GtkSourceView analyses the text of a
    /// language at once and line by line (also with the highlighting off) –
    /// a line of megabytes stalled the window for half a second, took a
    /// quarter of a gigabyte and ended with a CRITICAL. A note says so.
    pub fn set_language_checked(&self, lang: Option<&sourceview5::Language>) {
        if let Some(l) = lang.filter(|_| self.has_long_line()) {
            self.buffer.set_language(None::<&sourceview5::Language>);
            if let Some(ed) = crate::fileio::the_editor() {
                ed.toast(&crate::tr!("Eine Zeile hat über 100 000 Zeichen: die Sprache „{}“ wird für dieses Dokument nicht angewendet (sonst stockt das Fenster)", l.name()));
            }
            return;
        }
        self.buffer.set_language(lang);
    }

    /// Why this document may not be changed right now (None: it may). The one
    /// check for every way of changing text: keys, menus, macros, second view, MCP, saving.
    pub fn edit_block(&self) -> Option<EditBlock> {
        if self.placeholder.get() {
            Some(EditBlock::Placeholder)
        } else if self.loading.get() {
            Some(EditBlock::Loading)
        } else if self.sorting.get() {
            Some(EditBlock::Busy)
        } else if self.replacing.get() {
            Some(EditBlock::Replacing)
        } else if !self.view.is_editable() || self.notice.get() == Notice::ReadOnly || self.locked() {
            Some(EditBlock::ReadOnly)
        } else {
            None
        }
    }

    /// Issue #16/#29: the document holds invalid bytes of its UTF-8 file (as
    /// U+EF80–U+EFFF); its buffer knows it too (rawbytes.rs).
    pub fn set_raw_bytes(&self, raw: bool) {
        self.raw_bytes.set(raw);
        crate::rawbytes::set_raw(&self.buffer, raw);
    }

    /// Read-only by the person's choice or because the file is monitored.
    pub fn locked(&self) -> bool {
        self.user_readonly.get() || self.monitoring.get() || full_readonly()
    }

    /// Typing allowed in the views only when nothing blocks it (Paket F: also
    /// -fullReadOnly for the whole run).
    pub fn sync_editable(&self) {
        let editable = !(self.locked() || self.placeholder.get() || self.loading.get() || self.sorting.get() || self.replacing.get() || self.notice.get() == Notice::ReadOnly);
        self.view.set_editable(editable);
        if let Some((_, second)) = self.clone_view.borrow().as_ref() {
            second.set_editable(editable);
        }
    }

    /// Appends text at the end without an undo step (monitoring a file).
    pub fn append_irreversibly(&self, text: &str) {
        let prev = self.edit_origin.replace(Some(crate::macro_rec::Origin::Program));
        let raw = self.raw_insert.replace(true);
        self.buffer.begin_irreversible_action();
        // a CR at the end and an LF that comes later are ONE line break: GTK
        // only sees "\r\n" as one when both go in together
        let mut end = self.buffer.end_iter();
        let mut before = end;
        if text.starts_with('\n') && before.backward_char() && before.char() == '\r' {
            self.buffer.delete(&mut before, &mut end);
            self.buffer.insert(&mut before, &format!("\r{text}"));
        } else {
            self.buffer.insert(&mut end, text);
        }
        self.buffer.end_irreversible_action();
        self.raw_insert.set(raw);
        self.edit_origin.set(prev);
        self.buffer.set_modified(false);
    }

    /// The page child of the clone (when one was made).
    pub fn clone_root(&self) -> Option<gtk::Widget> {
        self.clone_view.borrow().as_ref().map(|(b, _)| b.clone().upcast())
    }

    /// The clone's editor view (when one was made).
    pub fn clone_view_widget(&self) -> Option<sourceview5::View> {
        self.clone_view.borrow().as_ref().map(|(_, v)| v.clone())
    }

    /// Whether the clone is shown in the other view now.
    pub fn clone_attached(&self) -> bool {
        self.clone_view.borrow().as_ref().is_some_and(|(b, _)| b.parent().is_some())
    }

    /// The main view and, when shown, the second view (the clone).
    pub fn views(&self) -> Vec<sourceview5::View> {
        let mut v = vec![self.view.clone()];
        if let Some((root, second)) = self.clone_view.borrow().as_ref() {
            if root.parent().is_some() && second.parent().is_some_and(|p| p.is_visible()) {
                v.push(second.clone());
            }
        }
        v
    }

    pub fn can_edit(&self) -> bool {
        self.edit_block().is_none()
    }

    /// The one way Kladde++ changes text itself: refuses read-only documents
    /// (`edit_block`), groups everything into one undo step and marks the
    /// change with its origin, so the macro recorder doesn't take it for typing.
    pub fn edit<R>(&self, origin: crate::macro_rec::Origin, f: impl FnOnce(&sourceview5::Buffer) -> R) -> Result<R, EditBlock> {
        let view = self.active_view();
        let sel = crate::selection::of(self);
        self.edit_in(&view, &sel, origin, f)
    }

    /// `edit` for a view and its selection (all its cursors). With more than
    /// one cursor the change is a bulk edit: per-change handlers (session,
    /// function list, word count, fold regions) run once at the end. A change
    /// by the program (MCP, reload) ends the extra cursors of every view.
    pub fn edit_in<R>(
        &self,
        view: &sourceview5::View,
        sel: &crate::selection::Ranges,
        origin: crate::macro_rec::Origin,
        f: impl FnOnce(&sourceview5::Buffer) -> R,
    ) -> Result<R, EditBlock> {
        if let Some(b) = self.edit_block() {
            return Err(b);
        }
        if origin == crate::macro_rec::Origin::Program {
            // (Origin::Program in `edit` comes from MCP)
            self.ai_changed.set(true);
            for v in self.views() {
                crate::multicursor::clear(&v);
            }
        }
        let bulk = sel.len() > 1 && !self.bulk.get();
        if bulk {
            self.bulk.set(true);
        }
        let r = self.edit_unchecked(origin, f);
        if bulk {
            self.bulk.set(false);
            for cb in self.after_bulk.borrow().iter() {
                cb();
            }
        }
        let _ = view;
        Ok(r)
    }

    /// `edit` without the check – only for loading a file into the document
    /// (it is read only while that runs).
    pub fn edit_unchecked<R>(&self, origin: crate::macro_rec::Origin, f: impl FnOnce(&sourceview5::Buffer) -> R) -> R {
        let prev = self.edit_origin.replace(Some(origin));
        self.buffer.begin_user_action();
        let r = f(&self.buffer);
        self.buffer.end_user_action();
        self.edit_origin.set(prev);
        r
    }

    /// Like `edit`, but without opening a user action – for undo and redo,
    /// which the buffer can't do inside one.
    pub fn edit_undo<R>(&self, f: impl FnOnce(&sourceview5::Buffer) -> R) -> Result<R, EditBlock> {
        if let Some(b) = self.edit_block() {
            return Err(b);
        }
        let prev = self.edit_origin.replace(Some(crate::macro_rec::Origin::Command));
        let r = f(&self.buffer);
        self.edit_origin.set(prev);
        Ok(r)
    }

    /// Replaces the whole text without an undo step (loading, session restore).
    fn replace_irreversibly(&self, text: &str) {
        let prev = self.edit_origin.replace(Some(crate::macro_rec::Origin::Program));
        // the text exactly as given (its line endings stay)
        let raw = self.raw_insert.replace(true);
        self.buffer.begin_irreversible_action();
        self.buffer.set_text(text);
        self.buffer.end_irreversible_action();
        self.raw_insert.set(raw);
        self.edit_origin.set(prev);
        self.guard_long_lines();
    }

    /// Round 28: after the text came (loading, restoring), a language set
    /// before it goes again when a line is too long (see `set_language_checked`).
    pub fn guard_long_lines(&self) {
        if let Some(l) = self.buffer.language() {
            self.set_language_checked(Some(&l));
        }
    }

    /// The view that had the focus last (the main view when F8 is closed).
    pub fn active_view(&self) -> sourceview5::View {
        let v = self.active_view.borrow().upgrade();
        match v {
            // a hidden second view (F8 closed) is never the active one
            Some(v) if v.root().is_some() && v.parent().is_some_and(|p| p.is_visible()) => v,
            _ => self.view.clone(),
        }
    }

    /// Replaces the buffer content without creating an undo step.
    pub fn set_initial_text(&self, text: &str) {
        self.replace_irreversibly(text);
        self.buffer.set_modified(false);
        let start = self.buffer.start_iter();
        self.buffer.place_cursor(&start);
    }

    /// Puts decoded file content into the buffer. With `undoable` the old text
    /// stays reachable with Ctrl+Z (reload). Afterwards the buffer is compared
    /// with what was read; on a mismatch the document becomes read only.
    /// Whether the buffer holds exactly `text` (compared in pieces of ~1 MB).
    pub fn buffer_equals(&self, text: &str) -> bool {
        let buf = &self.buffer;
        if buf.char_count() as usize != text.chars().count() {
            return false;
        }
        let mut rest = text;
        let mut it = buf.start_iter();
        while !it.is_end() {
            let mut e = it;
            e.forward_chars(1 << 20);
            let part = buf.text(&it, &e, true);
            match rest.strip_prefix(part.as_str()) {
                Some(r) => rest = r,
                None => return false,
            }
            it = e;
        }
        rest.is_empty()
    }

    pub fn apply_decoded(&self, d: &Decoded, undoable: bool) -> Result<(), String> {
        self.unfold_all();
        // the extra cursors don't survive a new text
        for v in self.views() {
            crate::multicursor::clear(&v);
        }
        // the document is read only while it loads: the unchecked way, never recorded
        if undoable {
            let raw = self.raw_insert.replace(true);
            self.edit_unchecked(crate::macro_rec::Origin::Program, |buf| {
                let (mut s, mut e) = buf.bounds();
                buf.delete(&mut s, &mut e);
                buf.insert(&mut s, &d.text);
            });
            self.raw_insert.set(raw);
        } else {
            self.replace_irreversibly(&d.text);
        }
        let start = self.buffer.start_iter();
        self.buffer.place_cursor(&start);
        self.encoding.set(d.enc.split().0);
        self.bom.set(d.bom || d.enc == Enc::Utf8Bom);
        self.enc_guessed.set(d.guessed);
        self.set_raw_bytes(d.raw_bytes > 0);
        self.eol.set(d.eol);
        self.lossy.set(d.lossy);
        self.missing.set(false);
        // make sure the buffer really holds what was read – compared in pieces
        // (round 19: a full copy of a big text made the memory peak higher)
        if !self.buffer_equals(&d.text) {
            // read only first, then "unmodified" (handlers of modified-changed see the final state)
            self.view.set_editable(false);
            self.buffer.set_modified(false);
            self.show_notice(
                Notice::ReadOnly,
                crate::i18n::t("Der Inhalt konnte nicht vollständig übernommen werden – das Dokument ist schreibgeschützt, damit nichts verloren geht."),
            );
            return Err(crate::i18n::t("Der Inhalt der Datei konnte nicht vollständig in den Editor übernommen werden.").into());
        }
        self.view.set_editable(!self.locked());
        self.placeholder.set(false);
        self.buffer.set_modified(false);
        // round 20: the text as opened is the origin of the change history
        self.change_reset();
        if d.raw_bytes > 0 {
            // issue #16: UTF-8 with a few invalid bytes – they stay as they are
            self.show_notice(
                Notice::RawBytes,
                &crate::trn!(
                    d.raw_bytes,
                    "Als UTF-8 geöffnet, obwohl {} Byte kein gültiges UTF-8 ist (angezeigt als Kästchen mit EFxx). Es bleibt beim Speichern unverändert. Ist die Datei in einer anderen Kodierung, laden Sie sie damit neu.",
                    "Als UTF-8 geöffnet, obwohl {} Bytes kein gültiges UTF-8 sind (angezeigt als Kästchen mit EFxx). Sie bleiben beim Speichern unverändert. Ist die Datei in einer anderen Kodierung, laden Sie sie damit neu.",
                    d.raw_bytes
                ),
            );
        } else if d.ambiguous {
            self.show_notice(
                Notice::Lossy,
                &crate::tr!(
                    "Einige Bytefolgen dieser Datei würden in {} beim Speichern anders geschrieben (mehrdeutige Zeichen). Speichern verändert die Datei – erst nach Rückfrage.",
                    d.enc.label()
                ),
            );
        } else if d.lossy {
            self.show_notice(
                Notice::Lossy,
                &crate::tr!(
                    "Beim Lesen als {} ließen sich Zeichen nicht umwandeln (ersetzt durch �). Speichern würde die Datei verändern – erst nach Rückfrage.",
                    d.enc.label()
                ),
            );
        } else if d.guessed {
            // issue #28: every guess is announced (before, a wrong guess showed
            // garbled text without a word)
            let mut text = crate::tr!(
                "Die Kodierung {} wurde erraten – die Datei hat keine BOM und ist kein gültiges UTF-8. Sieht der Text falsch aus, laden Sie sie mit der richtigen Kodierung neu.",
                d.enc.label()
            );
            if d.eol_counts.mixed() {
                // (the hint about mixed line endings stays)
                text.push(' ');
                text.push_str(&crate::tr!(
                    "Gemischte Zeilenenden ({}). Sie bleiben beim Speichern erhalten; neue Zeilen bekommen {}. Vereinheitlichen: Statusleiste → Zeilenende.",
                    d.eol_counts.describe(),
                    d.eol.short()
                ));
            }
            self.show_notice(if d.enc.is_utf16() { Notice::GuessedUtf16 } else { Notice::Guessed }, &text);
        } else if d.eol_counts.mixed() {
            self.show_notice(
                Notice::MixedEol,
                &crate::tr!(
                    "Gemischte Zeilenenden ({}). Sie bleiben beim Speichern erhalten; neue Zeilen bekommen {}. Vereinheitlichen: Statusleiste → Zeilenende.",
                    d.eol_counts.describe(),
                    d.eol.short()
                ),
            );
        } else {
            self.show_notice(Notice::None, "");
        }
        self.warn_bidi(&d.text);
        Ok(())
    }

    /// Round 27: shows (or hides) the warning about direction characters in `text`.
    pub fn warn_bidi(&self, text: &str) {
        match bidi_controls(text) {
            Some((n, line)) => {
                self.bidi_banner.set_title(&glib::markup_escape_text(&crate::tr!(
                    "Achtung: Die Datei enthält {n} unsichtbare Steuerzeichen für die Schreibrichtung (das erste in Zeile {line}). Sie können Text und Code anders aussehen lassen, als er ist („Trojan Source“). Sichtbar machen: Ansicht → Symbol anzeigen → Nicht druckbare Zeichen."
                )));
                self.bidi_banner.set_revealed(true);
            }
            None => self.bidi_banner.set_revealed(false),
        }
    }

    pub fn show_notice(&self, kind: Notice, text: &str) {
        self.notice.set(kind);
        if kind == Notice::None {
            self.banner.set_revealed(false);
            return;
        }
        self.banner.set_title(&glib::markup_escape_text(text));
        // a read-only document keeps its notice: no "Ausblenden" button
        self.banner.set_button_label(match kind {
            Notice::ChangedOnDisk => Some(crate::i18n::t("Neu laden")),
            Notice::Unreachable => Some(crate::i18n::t("Erneut versuchen")),
            Notice::NoWrite => Some(crate::i18n::t("Trotzdem bearbeiten")),
            Notice::RawBytes | Notice::GuessedUtf16 => Some(crate::i18n::t("Neu laden als …")),
            Notice::Guessed => Some(crate::i18n::t("Als UTF-8 neu laden (kaputte Bytes behalten)")),
            Notice::ReadOnly => None,
            _ => Some(crate::i18n::t("Ausblenden")),
        });
        self.banner.set_revealed(true);
    }

    /// The document's line break for new lines ("\n", "\r\n" or "\r").
    pub fn nl(&self) -> &'static str {
        self.eol.get().as_str()
    }

    /// The EOL command: every line break becomes `eol` (mixed endings too),
    /// one undo step; bookmarks and marks stay (only the breaks are replaced).
    pub fn convert_line_endings(&self, eol: Eol) -> bool {
        let text = self.text();
        // (char offset, length) of every line break that is not `eol` yet
        let mut breaks: Vec<(i32, i32)> = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            let (len, kind) = match chars[i] {
                '\r' if chars.get(i + 1) == Some(&'\n') => (2, Some(Eol::CrLf)),
                '\r' => (1, Some(Eol::Cr)),
                '\n' => (1, Some(Eol::Lf)),
                // U+2029 (paragraph separator) is a line break for GTK: converted too (round 18)
                '\u{2029}' => (1, None),
                _ => {
                    i += 1;
                    continue;
                }
            };
            if kind != Some(eol) {
                breaks.push((i as i32, len));
            }
            i += len as usize;
        }
        if breaks.is_empty() {
            return false;
        }
        let nl = eol.as_str();
        // round 23: the smallest change per line break (LF→CRLF: only "\r" in
        // front; CRLF→LF: only the "\r" out) – a delete and insert of the whole
        // break confused GTK's undo for "\r\n" (one undo gave garbled text)
        self.edit_unchecked(crate::macro_rec::Origin::Command, |buf| {
            for (at, len) in breaks.iter().rev() {
                let old: String = chars[*at as usize..(*at + *len) as usize].iter().collect();
                match (old.as_str(), nl) {
                    ("\n", "\r\n") => buf.insert(&mut buf.iter_at_offset(*at), "\r"),
                    ("\r", "\r\n") => buf.insert(&mut buf.iter_at_offset(at + 1), "\n"),
                    ("\r\n", "\n") => buf.delete(&mut buf.iter_at_offset(*at), &mut buf.iter_at_offset(at + 1)),
                    ("\r\n", "\r") => buf.delete(&mut buf.iter_at_offset(at + 1), &mut buf.iter_at_offset(at + 2)),
                    _ => {
                        let mut s = buf.iter_at_offset(*at);
                        let mut e = buf.iter_at_offset(at + len);
                        buf.delete(&mut s, &mut e);
                        buf.insert(&mut s, nl);
                    }
                }
            }
        });
        true
    }

    /// The bytes to write: the text exactly as it is (every line keeps its own
    /// ending – new lines got the document's ending when they were made);
    /// encoding errors are reported.
    pub fn disk_bytes(&self) -> Result<Vec<u8>, crate::textio::EncodeError> {
        let text = self.text();
        crate::textio::encode_raw(&text, self.encoding.get(), self.bom.get(), self.raw_bytes.get())
    }

    /// Whether a probe result means "changed by someone else".
    pub fn differs_from(&self, probe: &Probe) -> bool {
        match (self.stamp.get(), probe) {
            (Some(old), Probe::Exists(now)) => old != *now,
            (Some(_), Probe::Missing) => true,
            _ => false,
        }
    }

    /// Turns the tab into a placeholder for a file that cannot be reached.
    pub fn make_placeholder(&self, why: &str) {
        self.placeholder.set(true);
        self.view.set_editable(false);
        self.show_notice(
            Notice::Unreachable,
            &crate::tr!("„{}“ ist zurzeit nicht erreichbar ({why}). Der Tab bleibt erhalten; nichts wird überschrieben.", self.location()),
        );
    }

    pub fn cursor_iter(&self) -> gtk::TextIter {
        self.buffer.iter_at_mark(&self.buffer.get_insert())
    }

    pub fn iter_at(&self, line: i32, column: i32) -> gtk::TextIter {
        // line and column are 1-based
        let line = (line - 1).max(0);
        let mut it = match self.buffer.iter_at_line(line) {
            Some(it) => it,
            None => self.buffer.end_iter(),
        };
        let col = (column - 1).max(0);
        let mut line_end = it;
        if !line_end.ends_line() {
            line_end.forward_to_line_end();
        }
        let max = line_end.line_offset();
        it.set_line_offset(col.min(max));
        it
    }

    pub fn scroll_to_cursor(&self) {
        let mark = self.buffer.get_insert();
        self.active_view().scroll_to_mark(&mark, 0.15, false, 0.0, 0.35);
    }

    pub fn line_text(&self, line: i32) -> String {
        let Some(s) = self.buffer.iter_at_line(line) else { return String::new() };
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        self.buffer.text(&s, &e, true).to_string()
    }

    // ----- bookmarks -----------------------------------------------------

    pub fn toggle_bookmark(&self, line: i32) {
        let marks = self.buffer.source_marks_at_line(line, Some("bookmark"));
        if marks.is_empty() {
            let it = self.buffer.iter_at_line(line).unwrap_or_else(|| self.buffer.start_iter());
            self.buffer.create_source_mark(None, "bookmark", &it);
            self.paint_bookmark_line(line, true);
        } else {
            for m in marks {
                self.buffer.delete_mark(&m);
            }
            self.paint_bookmark_line(line, false);
        }
    }

    /// Lines with a bookmark – walks only from mark to mark (runs with every session save).
    pub fn bookmark_lines(&self) -> Vec<i32> {
        use gtk::glib::translate::{ToGlibPtr, ToGlibPtrMut};
        let mut lines = Vec::new();
        if !self.buffer.source_marks_at_line(0, Some("bookmark")).is_empty() {
            lines.push(0);
        }
        let mut it = self.buffer.start_iter();
        loop {
            // SAFETY: valid buffer, iterator of this buffer and a NUL-terminated category.
            let found = unsafe {
                sourceview5::ffi::gtk_source_buffer_forward_iter_to_source_mark(
                    self.buffer.to_glib_none().0,
                    it.to_glib_none_mut().0,
                    c"bookmark".as_ptr(),
                )
            };
            if found == 0 {
                break;
            }
            let l = it.line();
            if lines.last() != Some(&l) {
                lines.push(l);
            }
        }
        lines
    }

    pub fn goto_bookmark(&self, forward: bool) -> bool {
        let lines = self.bookmark_lines();
        if lines.is_empty() {
            return false;
        }
        let cur = self.cursor_iter().line();
        let target = if forward {
            lines.iter().copied().find(|l| *l > cur).unwrap_or(lines[0])
        } else {
            lines.iter().rev().copied().find(|l| *l < cur).unwrap_or(*lines.last().unwrap())
        };
        self.unfold_containing(target);
        let it = self.buffer.iter_at_line(target).unwrap_or_else(|| self.buffer.start_iter());
        self.buffer.place_cursor(&it);
        self.scroll_to_cursor();
        true
    }

    pub fn clear_bookmarks(&self) {
        for l in self.bookmark_lines() {
            self.paint_bookmark_line(l, false);
        }
        let (s, e) = self.buffer.bounds();
        self.buffer.remove_source_marks(&s, &e, Some("bookmark"));
    }
}


/// Paket F: -fullReadOnly – every document of this run is read-only.
/// Korrekturrunde M (N6): for the whole process (worker threads ask it too)
static FULL_READONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Paket F: -fullReadOnly (cannot be switched off during the run).
pub fn set_full_readonly() {
    FULL_READONLY.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn full_readonly() -> bool {
    FULL_READONLY.load(std::sync::atomic::Ordering::SeqCst)
}

/// Round 27: the characters that turn or embed the writing direction
/// (embeddings, overrides, isolates) – the "Trojan Source" ones. LRM, RLM
/// and ALM alone only mark a direction and are normal in right-to-left text.
pub fn is_bidi_override(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Paket G: how many bidi control characters `text` holds and the line of
/// the first (1-based; lines end with LF, CRLF or CR alone).
pub fn bidi_controls(text: &str) -> Option<(usize, usize)> {
    let mut n = 0;
    let mut first = None;
    let mut line = 1;
    let mut cr = false;
    for c in text.chars() {
        match c {
            '\n' => {
                if !cr {
                    line += 1;
                }
                cr = false;
                continue;
            }
            '\r' => {
                line += 1;
                cr = true;
                continue;
            }
            c if is_bidi_override(c) => {
                n += 1;
                first.get_or_insert(line);
            }
            _ => {}
        }
        cr = false;
    }
    first.map(|l| (n, l))
}
