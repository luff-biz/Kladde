// SPDX-License-Identifier: GPL-3.0-or-later
//! The main window: header bar, tabs, sidebar, search bar and status bar.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::settings::Settings;

pub struct Editor {
    pub app: adw::Application,
    pub window: adw::ApplicationWindow,
    /// every window action ("win.*"): a group inserted into the window, NOT the
    /// window's own action map – GtkApplicationWindow exports that one over D-Bus
    /// (org.gtk.Actions), so any program could save, close, replace or run there
    pub actions: gio::SimpleActionGroup,
    /// the main view's tabs (Notepad++ "main view")
    pub tab_view: adw::TabView,
    /// the other view's tabs ("sub view"); hidden while it has no tab
    pub tab_view2: adw::TabView,
    /// the two views side by side (or one above the other) and their boxes
    pub views_paned: gtk::Paned,
    pub pane_boxes: [gtk::Box; 2],
    /// which view has the focus (0 main, 1 other): commands act there
    pub active_pane: Cell<usize>,
    /// pages being closed (not moved): their page-detached means "closed"
    pub closing_children: RefCell<Vec<gtk::Widget>>,
    pub toasts: adw::ToastOverlay,
    pub title: adw::WindowTitle,
    pub split: adw::OverlaySplitView,
    pub docs: RefCell<Vec<Rc<Document>>>,
    pub settings: RefCell<Settings>,
    pub search_settings: sourceview5::SearchSettings,
    pub next_id: Cell<u32>,
    pub untitled_counter: Cell<u32>,
    pub font_css: gtk::CssProvider,
    // search bar
    pub search_revealer: gtk::Revealer,
    pub search_entry: gtk::SearchEntry,
    pub replace_entry: gtk::Entry,
    pub replace_box: gtk::Box,
    pub search_info: gtk::Label,
    // status bar
    pub st_position: gtk::Label,
    pub st_counts: gtk::Label,
    pub st_language: gtk::MenuButton,
    pub st_encoding: gtk::MenuButton,
    pub st_eol: gtk::MenuButton,
    pub st_indent: gtk::MenuButton,
    pub st_mode: gtk::Label,
    pub st_zoom: gtk::Label,
    pub st_macro: gtk::Label,
    /// round 21: ".editorconfig" while a tab follows .editorconfig rules
    pub st_ec: gtk::Label,
    /// round 23: ".editorconfig: crlf" + "Umwandeln" when the file's line
    /// ending differs from the rule (the file itself is never changed silently)
    pub st_ec_eol: gtk::Box,
    pub st_ec_eol_label: gtk::Label,
    pub language_list: gtk::ListBox,
    pub language_search: gtk::SearchEntry,
    pub language_popover: gtk::Popover,
    // sidebar
    pub folder: RefCell<Option<gio::File>>,
    pub folder_stack: gtk::Stack,
    pub folder_view: gtk::ListView,
    pub folder_title: gtk::Label,
    pub side_stack: adw::ViewStack,
    pub func_list: gtk::ListView,
    pub func_empty: adw::StatusPage,
    pub func_timer: RefCell<Option<glib::SourceId>>,
    /// word count of a document (id, words) and the timer that refreshes it
    pub word_cache: Cell<Option<(u32, usize)>>,
    /// words of a big selection: (doc id, start, end, edits, count)
    pub sel_word_cache: Cell<Option<(u32, i32, i32, u64, usize)>>,
    pub word_timer: RefCell<Option<glib::SourceId>>,
    // misc
    pub recent_menu: gio::Menu,
    pub menu_page: RefCell<Option<adw::TabPage>>,
    /// macro recording and playback (a state machine, see macro_rec.rs)
    pub recorder: RefCell<crate::macro_rec::Recorder>,
    /// text that macro playback put into the search field (see search-changed)
    pub search_set_by_program: RefCell<Option<String>>,
    pub updating_actions: Cell<bool>,
    pub closing: Cell<bool>,
    /// editing shortcuts of the current profile, shared by the controllers of all text views
    pub shortcut_model: gio::ListStore,
    pub main_menu_button: gtk::MenuButton,
    /// round 21: the classic menu bar (hidden unless switched on)
    pub menubar: gtk::PopoverMenuBar,
    /// the session is being restored (no autosave meanwhile)
    pub restoring: Cell<bool>,
    pub session_timer: RefCell<Option<glib::SourceId>>,
    pub session_error_shown: Cell<bool>,
    /// something changed since the session was written last
    pub session_dirty: Cell<bool>,
    pub session_saving: Cell<bool>,
    /// the emergency save ran (signal/crash): nothing may overwrite it anymore
    pub emergency_done: Cell<bool>,
    /// issue #40: the restart after an update runs – its session is written
    pub restarting: Cell<bool>,
    /// document ids, most recently used first (Ctrl+Tab)
    pub mru: RefCell<Vec<u32>>,
    pub results: crate::findui::Panel,
    /// "Ausführen": output panel and the running command
    pub run: crate::runui::OutputPanel,
    /// search bar: "Erweitert" mode (\n, \t …) and "In Auswahl"
    pub search_extended: Cell<bool>,
    /// regular expressions: "." also finds line breaks
    pub search_dotall: Cell<bool>,
    /// -nosession: no session restored or written
    pub nosession: Cell<bool>,
    pub search_in_selection: Cell<bool>,
    pub search_history_pos: Cell<Option<usize>>,
    /// "In Auswahl": document id and the selected range
    pub search_selection: RefCell<Option<(u32, gtk::TextMark, gtk::TextMark)>>,
    /// while Ctrl+Tab is held: position in the MRU list
    pub mru_switching: Cell<Option<usize>>,
    /// recently closed tabs (Ctrl+Shift+T)
    pub closed_tabs: RefCell<Vec<crate::settings::SessionTab>>,
    pub mcp_path: RefCell<Option<PathBuf>>,
    pub mcp_server: RefCell<Option<crate::mcp::Server>>,
    /// connections the person allowed and that are still open
    pub mcp_conns: RefCell<std::collections::HashSet<u64>>,
    /// the person allowed a connection in this session
    pub mcp_approved: RefCell<std::collections::HashSet<String>>,
    /// which program (identity) each connection belongs to
    pub mcp_conn_owner: RefCell<std::collections::HashMap<u64, String>>,
    /// cancel flags of running MCP calls (per connection)
    pub mcp_running: RefCell<Vec<(u64, std::sync::Arc<std::sync::atomic::AtomicBool>)>>,
    /// issue #34: the editor itself (for the answers of background work)
    pub me: RefCell<std::rc::Weak<Editor>>,
    /// issue #34: the count of the search bar – (key, result) of the last one
    /// started; the result is None while it runs in a worker thread
    pub search_count: RefCell<Option<(String, Option<Result<usize, String>>)>>,
    /// open MCP confirmation dialogs with their "answer no" function ("Trennen" closes them)
    #[allow(clippy::type_complexity)]
    pub mcp_dialogs: RefCell<Vec<(glib::WeakRef<adw::AlertDialog>, Rc<dyn Fn(bool)>)>>,
    pub mcp_banner: adw::Banner,
    pub mcp_last: RefCell<String>,
    pub screenshot_mode: bool,
}

/// Commands a macro records (and MCP's run_command may run).
pub const RECORDABLE: &[&str] = &[
    "duplicate-line", "delete-line", "cut-line", "transpose-line", "split-lines", "join-lines",
    "move-line-up", "move-line-down", "blank-line-above", "blank-line-below",
    "sort-lines", "sort-lines-desc", "sort-lines-nocase", "sort-lines-nocase-desc", "sort-lines-number",
    "sort-lines-number-desc", "sort-lines-length", "sort-lines-length-desc", "reverse-lines", "shuffle-lines",
    // round 26: the orders of Paket F are recorded too
    "sort-lines-locale", "sort-lines-locale-desc", "sort-lines-integer", "sort-lines-integer-desc", "sort-lines-decimal-comma",
    "sort-lines-decimal-comma-desc", "sort-lines-decimal-dot", "sort-lines-decimal-dot-desc", "spaces-to-tabs-all",
    "remove-duplicates", "remove-consecutive-duplicates", "remove-empty-lines", "remove-blank-lines",
    "trim-trailing", "trim-leading", "uppercase", "lowercase", "titlecase",
    "toggle-comment", "comment-add", "comment-remove", "block-comment",
    "tabs-to-spaces", "spaces-to-tabs", "insert-date", "find-next", "find-previous", "goto-brace",
    "bookmark-toggle", "mark-1", "mark-2", "mark-3", "mark-4", "mark-5", "clear-marks",
    "bookmark-next", "bookmark-previous", "undo", "redo",
    // round 12 (Notepad++ records these menu commands too)
    "unmark-1", "unmark-2", "unmark-3", "unmark-4", "unmark-5", "mark-next", "mark-previous",
    "sentencecase", "sentencecase-blend", "invertcase", "randomcase", "trim-both", "eol-to-space", "remove-unneeded-blanks",
    "select-between-braces", "select-find-next", "select-find-previous", "insert-date-long", "insert-date-custom",
    "bookmark-cut", "bookmark-copy", "bookmark-delete", "bookmark-paste", "bookmark-delete-unmarked", "bookmark-invert",
    "json-format", "json-minify", "xml-format", "xml-minify", "base64-encode", "base64-decode",
    "base64url-encode", "base64url-decode", "url-encode", "url-decode", "hex-encode", "hex-decode",
    "fold", "unfold", "fold-all", "unfold-all",
    "fold-level-1", "fold-level-2", "fold-level-3", "fold-level-4", "fold-level-5", "fold-level-6", "fold-level-7", "fold-level-8",
    "unfold-level-1", "unfold-level-2", "unfold-level-3", "unfold-level-4", "unfold-level-5", "unfold-level-6", "unfold-level-7", "unfold-level-8",
];

fn flat_menu_button(label: &str, tooltip: &str) -> gtk::MenuButton {
    gtk::MenuButton::builder()
        .label(label)
        .direction(gtk::ArrowType::Up)
        .tooltip_text(tooltip)
        .css_classes(["flat"])
        .build()
}

impl Editor {
    /// Before the main window closes (Korrekturrunde M, N3): a running command
    /// is asked about (and stopped); hex windows with bytes not applied or saved
    /// and unsaved project panels ask like documents. true: nothing to ask, go
    /// on; false: a question is open – `again` runs when it allows closing.
    pub fn ask_before_close(self: &Rc<Self>, again: impl Fn() + 'static) -> bool {
        self.ask_before_close_or(again, || {})
    }

    /// `ask_before_close`; `cancelled` when a question is answered with
    /// "Abbrechen" (issue #44: the restart after an update offers itself again).
    pub fn ask_before_close_or(self: &Rc<Self>, again: impl Fn() + 'static, cancelled: impl Fn() + 'static) -> bool {
        let again: Rc<dyn Fn()> = Rc::new(again);
        let cancelled: Rc<dyn Fn()> = Rc::new(cancelled);
        // a running command: ask first, then stop it (no orphans on the host)
        let (a, c) = (again.clone(), cancelled.clone());
        if !crate::runui::confirm_close(self, move |ok| if ok { a() } else { c() }) {
            return false;
        }
        let hexes = crate::hexview::unsaved(None);
        if !hexes.is_empty() {
            let c = cancelled.clone();
            crate::hexview::confirm_unsaved(self, hexes, move |ok| {
                if ok {
                    again();
                } else {
                    c();
                }
            });
            return false;
        }
        // round 31 (Korrekturrunde L, 9): unsaved project panels are saved
        // (with a file) or asked about – never dropped without a word
        if !crate::projects::unsaved_panels().is_empty() {
            crate::projects::confirm_quit(self, move |ok| {
                if ok {
                    again();
                } else {
                    cancelled();
                }
            });
            return false;
        }
        // issue #44: a running "Alle ersetzen" is cancelled (its text goes back)
        // and finished before the session is written – never half-replaced text
        // in it
        if crate::docreplace::any_running() {
            crate::docreplace::cancel_all();
            glib::timeout_add_local(std::time::Duration::from_millis(20), move || {
                if crate::docreplace::any_running() {
                    return glib::ControlFlow::Continue;
                }
                again();
                glib::ControlFlow::Break
            });
            return false;
        }
        true
    }

    pub fn new(app: &adw::Application, screenshot_mode: bool) -> Rc<Editor> {
        // issue #21: the whole interface right to left for Arabic (GTK takes it from
        // its own catalog too – set here so that it never depends on that); the
        // text views stay left to right for code (kview.rs)
        gtk::Widget::set_default_direction(if crate::i18n::is_rtl() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
        let settings = if screenshot_mode { Settings::default() } else { Settings::load() };
        let stored_macro = settings.last_macro.clone();

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(crate::i18n::t("Kladde++"))
            .default_width(settings.width.max(480))
            .default_height(settings.height.max(360))
            .icon_name(crate::APP_ID)
            .width_request(360)
            .height_request(294)
            .build();
        // replaces the window's exported "win" group in the widget tree: menus,
        // shortcuts and activate_action("win.…") reach these actions, D-Bus can't
        let actions = gio::SimpleActionGroup::new();
        window.insert_action_group("win", Some(&actions));
        if settings.maximized && !screenshot_mode {
            window.maximize();
        }

        // ---- header bar -------------------------------------------------
        let header = adw::HeaderBar::new();
        let title = adw::WindowTitle::new("Kladde++", "");
        header.set_title_widget(Some(&title));

        let recent_menu = gio::Menu::new();
        let open_btn = adw::SplitButton::builder()
            .label(crate::i18n::t("Öffnen"))
            .action_name("win.open")
            .menu_model(&recent_menu)
            .tooltip_text(crate::i18n::t("Datei öffnen (Strg+O)"))
            .dropdown_tooltip(crate::i18n::t("Zuletzt geöffnet"))
            .build();
        header.pack_start(&open_btn);
        let new_btn = gtk::Button::builder()
            .icon_name("tab-new-symbolic")
            .action_name("win.new")
            .tooltip_text(crate::i18n::t("Neuer Tab (Strg+N)"))
            .build();
        header.pack_start(&new_btn);
        let side_btn = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text(crate::i18n::t("Ordner-Seitenleiste (F9)"))
            .build();
        header.pack_start(&side_btn);

        let menu_btn = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&crate::menus::main_menu(settings.shortcut_profile))
            .primary(true)
            .tooltip_text(crate::i18n::t("Hauptmenü"))
            .build();
        header.pack_end(&menu_btn);
        let save_btn = gtk::Button::builder()
            .label(crate::i18n::t("Speichern"))
            .action_name("win.save")
            .tooltip_text(crate::i18n::t("Speichern (Strg+S)"))
            .build();
        header.pack_end(&save_btn);
        let search_btn = gtk::ToggleButton::builder()
            .icon_name("edit-find-symbolic")
            .tooltip_text(crate::i18n::t("Suchen und Ersetzen (Strg+F)"))
            .build();
        header.pack_end(&search_btn);
        // issue #71: "An Agent übergeben" next to the search (only when there is an agent)
        header.pack_end(&crate::agentui::header_slot());

        // ---- tabs: two views (main and other), like Notepad++ --------------
        let tab_view = adw::TabView::new();
        tab_view.set_menu_model(Some(&crate::menus::tab_menu()));
        let tab_bar = adw::TabBar::builder().view(&tab_view).autohide(false).build();
        let tab_view2 = adw::TabView::new();
        tab_view2.set_menu_model(Some(&crate::menus::tab_menu()));
        tab_view2.set_vexpand(true);
        let tab_bar2 = adw::TabBar::builder().view(&tab_view2).autohide(false).build();
        // narrow windows: the tab bar gives way to a tab overview button
        let tab_button = adw::TabButton::builder().view(&tab_view).action_name("overview.open").visible(false).build();
        tab_button.set_tooltip_text(Some(crate::i18n::t("Alle Tabs anzeigen")));
        header.pack_end(&tab_button);

        // ---- search bar ---------------------------------------------------
        let search_settings = sourceview5::SearchSettings::new();
        search_settings.set_wrap_around(true);
        let search_entry = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Suchen")).hexpand(true).build();
        let search_info = gtk::Label::builder().css_classes(["dimmed", "numeric"]).width_chars(10).build();
        let prev_btn = gtk::Button::builder()
            .icon_name("go-up-symbolic")
            .action_name("win.find-previous")
            .tooltip_text(crate::i18n::t("Vorheriger Treffer (Umschalt+F3)"))
            .build();
        let next_btn = gtk::Button::builder()
            .icon_name("go-down-symbolic")
            .action_name("win.find-next")
            .tooltip_text(crate::i18n::t("Nächster Treffer (F3)"))
            .build();
        let nav = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        nav.add_css_class("linked");
        nav.append(&prev_btn);
        nav.append(&next_btn);
        let replace_toggle = gtk::ToggleButton::builder()
            .icon_name("edit-find-replace-symbolic")
            .tooltip_text(crate::i18n::t("Ersetzen anzeigen (Strg+H)"))
            .build();
        let options_btn = gtk::MenuButton::builder()
            .icon_name("emblem-system-symbolic")
            .menu_model(&crate::menus::search_options_menu())
            .tooltip_text(crate::i18n::t("Suchoptionen"))
            .build();
        let close_search = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .action_name("win.hide-search")
            .tooltip_text(crate::i18n::t("Suche schließen (Esc)"))
            .css_classes(["flat", "circular"])
            .build();
        let search_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        search_row.append(&search_entry);
        search_row.append(&search_info);
        search_row.append(&nav);
        search_row.append(&replace_toggle);
        search_row.append(&options_btn);
        search_row.append(&close_search);

        let replace_entry = gtk::Entry::builder().placeholder_text(crate::i18n::t("Ersetzen durch")).hexpand(true).build();
        let replace_btn = gtk::Button::builder().label(crate::i18n::t("Ersetzen")).action_name("win.replace-one").build();
        let replace_all_btn = gtk::Button::builder().label(crate::i18n::t("Alle ersetzen")).action_name("win.replace-all").build();
        let replace_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        replace_box.append(&replace_entry);
        replace_box.append(&replace_btn);
        replace_box.append(&replace_all_btn);
        replace_box.set_visible(false);
        replace_toggle.bind_property("active", &replace_box, "visible").sync_create().bidirectional().build();

        let search_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        search_box.add_css_class("kladde-search");
        search_box.append(&search_row);
        search_box.append(&replace_box);
        let search_revealer = gtk::Revealer::builder()
            .child(&search_box)
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .reveal_child(false)
            .build();
        search_btn.bind_property("active", &search_revealer, "reveal-child").sync_create().bidirectional().build();

        // ---- sidebar (folder) ----------------------------------------------
        let folder_title = gtk::Label::builder()
            .label(crate::i18n::t("Ordner"))
            .css_classes(["heading"])
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .hexpand(true)
            .xalign(0.0)
            .build();
        let folder_open_btn = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .action_name("win.open-folder")
            .tooltip_text(crate::i18n::t("Ordner öffnen"))
            .css_classes(["flat"])
            .build();
        let side_header_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        side_header_box.set_margin_start(12);
        side_header_box.set_margin_end(6);
        side_header_box.set_margin_top(6);
        side_header_box.set_margin_bottom(6);
        side_header_box.append(&folder_title);
        let hidden_btn = gtk::ToggleButton::builder()
            .icon_name("view-reveal-symbolic")
            .action_name("win.ws-hidden")
            .tooltip_text(crate::i18n::t("Versteckte Dateien zeigen"))
            .css_classes(["flat"])
            .build();
        side_header_box.append(&hidden_btn);
        folder_open_btn.set_tooltip_text(Some(crate::i18n::t("Ordner zum Arbeitsbereich hinzufügen")));
        folder_open_btn.set_icon_name("list-add-symbolic");
        side_header_box.append(&folder_open_btn);
        let ws_filter = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Dateien filtern (z. B. *.rs)")).margin_start(6).margin_end(6).margin_bottom(6).build();
        ws_filter.connect_search_changed(|e| crate::workspace::set_filter(&e.text()));
        let folder_view = gtk::ListView::builder()
            .single_click_activate(false)
            .css_classes(["navigation-sidebar"])
            .build();
        let folder_scroll = gtk::ScrolledWindow::builder()
            .child(&folder_view)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let empty = adw::StatusPage::builder()
            .icon_name("folder-symbolic")
            .title(crate::i18n::t("Kein Ordner"))
            .description(crate::i18n::t("Öffnen Sie einen Ordner, um seine Dateien hier zu sehen."))
            .vexpand(true)
            .build();
        empty.add_css_class("compact");
        let empty_btn = gtk::Button::builder()
            .label(crate::i18n::t("Ordner öffnen …"))
            .action_name("win.open-folder")
            .halign(gtk::Align::Center)
            .css_classes(["pill", "suggested-action"])
            .build();
        empty.set_child(Some(&empty_btn));
        let folder_stack = gtk::Stack::new();
        folder_stack.add_named(&empty, Some("empty"));
        folder_stack.add_named(&folder_scroll, Some("tree"));
        folder_stack.set_visible_child_name("empty");
        let folder_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        folder_page.append(&side_header_box);
        folder_page.append(&ws_filter);
        folder_page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        folder_page.append(&folder_stack);

        // function list (second page of the sidebar)
        // (Paket G: a tree with filter and sorting)
        let (func_page, func_list, func_empty) = crate::funclist::build_page();

        let side_stack = adw::ViewStack::new();
        side_stack.add_titled_with_icon(&folder_page, Some("folder"), crate::i18n::t("Ordner"), "folder-symbolic");
        side_stack.add_titled_with_icon(&func_page, Some("functions"), crate::i18n::t("Funktionen"), "view-list-symbolic");
        // Korrekturrunde N: eight pages don't fit as words (they were cut to "…"): symbols,
        // the page titles stay as their names (tooltip, screen reader)
        let switcher = adw::InlineViewSwitcher::builder()
            .stack(&side_stack)
            .display_mode(adw::InlineViewSwitcherDisplayMode::Icons)
            .homogeneous(true)
            .margin_start(6)
            .margin_end(6)
            .margin_top(6)
            .build();
        let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        sidebar.append(&switcher);
        sidebar.append(&side_stack);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&search_revealer);
        tab_view.set_vexpand(true);
        // the two views: each with its own tab bar; the other one appears with its first tab
        let pane1 = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pane1.add_css_class("kladde-pane");
        pane1.append(&tab_bar);
        pane1.append(&tab_view);
        let pane2 = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pane2.add_css_class("kladde-pane");
        pane2.append(&tab_bar2);
        pane2.append(&tab_view2);
        pane2.set_visible(false);
        let views_paned = gtk::Paned::builder()
            .orientation(if settings.split_vertical { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal })
            .start_child(&pane1)
            .end_child(&pane2)
            .resize_start_child(true)
            .resize_end_child(true)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .wide_handle(true)
            .vexpand(true)
            .hexpand(true)
            .build();
        // results of "Alle finden" / "In Dateien suchen" below the tabs
        let results = crate::findui::Panel::new(&views_paned);
        // "Ausführen": the output of a command below that
        let run = crate::runui::OutputPanel::new(&results.paned);
        content.append(&run.paned);

        let split = adw::OverlaySplitView::builder()
            .sidebar(&sidebar)
            .content(&content)
            .show_sidebar(settings.show_sidebar && !screenshot_mode)
            .min_sidebar_width(200.0)
            .max_sidebar_width(320.0)
            .build();
        side_btn.bind_property("active", &split, "show-sidebar").sync_create().bidirectional().build();

        // ---- status bar ---------------------------------------------------
        let st_position = gtk::Label::builder().css_classes(["numeric"]).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let st_counts = gtk::Label::builder().css_classes(["numeric", "dimmed"]).xalign(0.0).build();
        let st_macro = gtk::Label::builder().label(crate::i18n::t("● Aufnahme")).css_classes(["error"]).visible(false).build();
        let st_ec = gtk::Label::builder().label(".editorconfig").css_classes(["dimmed", "caption"]).visible(false).build();
        let st_ec_eol_label = gtk::Label::builder().css_classes(["caption", "warning"]).build();
        let st_ec_eol_btn = gtk::Button::builder().label(crate::i18n::t("Umwandeln")).css_classes(["flat", "caption"]).tooltip_text(crate::i18n::t("Alle Zeilenenden so, wie .editorconfig es verlangt (ein Rückgängig-Schritt)")).build();
        let st_ec_eol = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        st_ec_eol.append(&st_ec_eol_label);
        st_ec_eol.append(&st_ec_eol_btn);
        st_ec_eol.set_visible(false);
        let st_mode = gtk::Label::builder()
            .label(crate::i18n::t("EINF"))
            .css_classes(["dimmed"])
            .tooltip_text(crate::i18n::t("Einfügen/Überschreiben (Einfg)"))
            .build();
        let st_zoom = gtk::Label::builder()
            .label("100 %")
            .css_classes(["numeric", "dimmed"])
            .tooltip_text(crate::i18n::t("Zoom (Strg+Mausrad)"))
            .build();

        let language_search = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Sprache suchen")).build();
        let language_list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
        let lang_scroll = gtk::ScrolledWindow::builder()
            .child(&language_list)
            .min_content_height(320)
            .max_content_height(420)
            .propagate_natural_height(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let lang_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        lang_box.append(&language_search);
        lang_box.append(&lang_scroll);
        let language_popover = gtk::Popover::builder().child(&lang_box).build();
        language_popover.set_size_request(260, -1);
        let st_language = flat_menu_button(crate::i18n::t("Normaler Text"), crate::i18n::t("Sprache für die Syntaxhervorhebung"));
        st_language.set_popover(Some(&language_popover));
        let st_encoding = flat_menu_button("UTF-8", crate::i18n::t("Zeichenkodierung"));
        st_encoding.set_menu_model(Some(&crate::menus::encoding_menu()));
        let st_eol = flat_menu_button("LF", crate::i18n::t("Zeilenende"));
        st_eol.set_menu_model(Some(&crate::menus::eol_menu()));
        let st_indent = flat_menu_button(crate::i18n::t("Leerzeichen: 4"), crate::i18n::t("Einrückung"));
        st_indent.set_menu_model(Some(&crate::menus::indent_menu()));

        // narrow windows: language, encoding, line ending and indentation move
        // into this overflow menu (the status bar buttons are hidden then)
        let status_more = gio::Menu::new();
        let more_first = gio::Menu::new();
        more_first.append(Some(crate::i18n::t("Sprache …")), Some("win.choose-language"));
        more_first.append(Some(crate::i18n::t("Benutzerdefinierte Sprachen …")), Some("win.udl-dialog"));
        status_more.append_section(None, &more_first);
        let more_sub = gio::Menu::new();
        more_sub.append_submenu(Some(crate::i18n::t("Kodierung")), &crate::menus::encoding_menu());
        more_sub.append_submenu(Some(crate::i18n::t("Zeilenende")), &crate::menus::eol_menu());
        more_sub.append_submenu(Some(crate::i18n::t("Einrückung")), &crate::menus::indent_menu());
        status_more.append_section(None, &more_sub);
        let st_more = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .direction(gtk::ArrowType::Up)
            .menu_model(&status_more)
            .tooltip_text(crate::i18n::t("Sprache, Kodierung, Zeilenende, Einrückung"))
            .css_classes(["flat"])
            .visible(false)
            .build();
        let status = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        status.add_css_class("kladde-status");
        status.append(&st_position);
        status.append(&st_counts);
        status.append(&st_macro);
        status.append(&st_ec);
        status.append(&st_ec_eol);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        status.append(&spacer);
        status.append(&st_mode);
        status.append(&st_zoom);
        let right = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        right.append(&st_indent);
        right.append(&st_eol);
        right.append(&st_encoding);
        right.append(&st_language);
        status.append(&right);
        status.append(&st_more);

        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&header);
        // round 21: the classic menu bar below the header bar (filled by menubar.rs)
        let menubar = gtk::PopoverMenuBar::from_model(None::<&gio::MenuModel>);
        menubar.set_visible(false);
        menubar.add_css_class("kladde-menubar");
        menubar.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Menüleiste"))]);
        toolbar_view.add_top_bar(&menubar);
        // always visible while an AI client is connected
        let mcp_banner = adw::Banner::builder()
            .title(crate::i18n::t("KI-Assistent verbunden"))
            .button_label(crate::i18n::t("Trennen"))
            .revealed(false)
            .build();
        mcp_banner.add_css_class("kladde-mcp-banner");
        toolbar_view.add_top_bar(&mcp_banner);
        toolbar_view.set_content(Some(&split));
        toolbar_view.add_bottom_bar(&status);
        toolbar_view.set_top_bar_style(adw::ToolbarStyle::Raised);
        toolbar_view.set_bottom_bar_style(adw::ToolbarStyle::Raised);

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&toolbar_view));
        let overview = adw::TabOverview::builder().view(&tab_view).child(&toasts).enable_new_tab(true).build();
        window.set_content(Some(&overview));

        // AdwBreakpoint: below 600 px the tab bar, the folder and "Neuer Tab"
        // buttons (F9 / Strg+N / menu still work) and parts of the status bar make room
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            600.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&tab_bar, "visible", Some(&false.to_value()));
        narrow.add_setter(&tab_button, "visible", Some(&true.to_value()));
        narrow.add_setter(&new_btn, "visible", Some(&false.to_value()));
        narrow.add_setter(&side_btn, "visible", Some(&false.to_value()));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        narrow.add_setter(&title, "visible", Some(&false.to_value()));
        // search stays in the main menu and on Strg+F
        narrow.add_setter(&search_btn, "visible", Some(&false.to_value()));
        narrow.add_setter(&search_info, "visible", Some(&false.to_value()));
        narrow.add_setter(&replace_all_btn, "label", Some(&crate::i18n::t("Alle").to_value()));
        narrow.add_setter(&st_mode, "visible", Some(&false.to_value()));
        narrow.add_setter(&st_zoom, "visible", Some(&false.to_value()));
        narrow.add_setter(&right, "visible", Some(&false.to_value()));
        narrow.add_setter(&st_more, "visible", Some(&true.to_value()));
        narrow.add_setter(&st_counts, "visible", Some(&false.to_value()));
        window.add_breakpoint(narrow);

        let font_css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("display"),
            &font_css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );

        let ed = Rc::new(Editor {
            app: app.clone(),
            window,
            actions,
            tab_view,
            tab_view2,
            views_paned,
            pane_boxes: [pane1, pane2],
            active_pane: Cell::new(0),
            closing_children: RefCell::new(Vec::new()),
            toasts,
            title,
            split,
            docs: RefCell::new(Vec::new()),
            settings: RefCell::new(settings),
            search_settings,
            next_id: Cell::new(1),
            untitled_counter: Cell::new(0),
            font_css,
            search_revealer,
            search_entry,
            replace_entry,
            replace_box,
            search_info,
            st_position,
            st_counts,
            st_language,
            st_encoding,
            st_eol,
            st_indent,
            st_mode,
            st_zoom,
            st_macro,
            st_ec,
            st_ec_eol: st_ec_eol.clone(),
            st_ec_eol_label,
            language_list,
            language_search,
            language_popover,
            folder: RefCell::new(None),
            folder_stack,
            folder_view,
            folder_title,
            side_stack,
            func_list,
            func_empty,
            func_timer: RefCell::new(None),
            word_cache: Cell::new(None),
            sel_word_cache: Cell::new(None),
            word_timer: RefCell::new(None),
            recent_menu,
            menu_page: RefCell::new(None),
            search_set_by_program: RefCell::new(None),
            recorder: RefCell::new({
                // the last recorded macro (any stored format version)
                let mut r = crate::macro_rec::Recorder::default();
                if let Some(steps) = stored_macro.as_ref().and_then(|v| crate::macro_rec::load(v).ok()) {
                    r.set_steps(steps);
                }
                r
            }),
            updating_actions: Cell::new(false),
            closing: Cell::new(false),
            shortcut_model: gio::ListStore::new::<gtk::Shortcut>(),
            main_menu_button: menu_btn,
            menubar,
            restoring: Cell::new(false),
            session_timer: RefCell::new(None),
            session_error_shown: Cell::new(false),
            session_dirty: Cell::new(false),
            session_saving: Cell::new(false),
            emergency_done: Cell::new(false),
            restarting: Cell::new(false),
            mru: RefCell::new(Vec::new()),
            results,
            run,
            search_extended: Cell::new(false),
            search_dotall: Cell::new(false),
            nosession: Cell::new(false),
            search_in_selection: Cell::new(false),
            search_history_pos: Cell::new(None),
            search_selection: RefCell::new(None),
            mru_switching: Cell::new(None),
            closed_tabs: RefCell::new(Vec::new()),
            mcp_path: RefCell::new(None),
            mcp_server: RefCell::new(None),
            mcp_conns: RefCell::new(std::collections::HashSet::new()),
            mcp_approved: RefCell::new(std::collections::HashSet::new()),
            mcp_conn_owner: RefCell::new(std::collections::HashMap::new()),
            mcp_running: RefCell::new(Vec::new()),
            me: RefCell::new(std::rc::Weak::new()),
            search_count: RefCell::new(None),
            mcp_dialogs: RefCell::new(Vec::new()),
            mcp_banner,
            mcp_last: RefCell::new(String::new()),
            screenshot_mode,
        });

        crate::actions::install(&ed);
        {
            // round 23: "Umwandeln" next to ".editorconfig: crlf"
            let w = Rc::downgrade(&ed);
            if let Some(btn) = ed.st_ec_eol.last_child().and_downcast::<gtk::Button>() {
                btn.connect_clicked(move |_| {
                    let Some(ed) = w.upgrade() else { return };
                    let Some(d) = ed.current() else { return };
                    let want = d.editorconfig.borrow().as_ref().and_then(|p| p.end_of_line);
                    if let Some(e) = want {
                        ed.set_eol(&d, e);
                    }
                });
            }
        }
        // Paket G: the clipboard history (a page of the sidebar)
        ed.side_stack.add_titled_with_icon(&crate::cliphist::build_page(&ed), Some("clipboard"), crate::i18n::t("Zwischenablage"), "edit-paste-symbolic");
        crate::cliphist::watch(&ed);
        // Paket H: the JSON tree and the project panels
        crate::actions29::add_pages(&ed);
        *ed.me.borrow_mut() = Rc::downgrade(&ed);
        ed.install_mru_keys();
        ed.setup_results_panel();
        ed.setup_function_list();
        let w = Rc::downgrade(&ed);
        ed.side_stack.connect_visible_child_name_notify(move |s| {
            if let Some(ed) = w.upgrade() {
                if s.visible_child_name().as_deref() == Some("functions") {
                    ed.refresh_function_list();
                }
            }
        });
        // "+" in the tab overview creates a new document
        let w = Rc::downgrade(&ed);
        overview.connect_create_tab(move |o| {
            let ed = w.upgrade().expect("editor alive while its window exists");
            let d = ed.new_document();
            ed.page_for(&d).unwrap_or_else(|| o.view().and_then(|v| v.selected_page()).expect("a page"))
        });
        ed.connect_signals();
        ed.fill_languages();
        ed.apply_font();
        ed.apply_color_mode();
        ed.update_recent_menu();
        ed.sync_toggle_states();
        ed
    }

    fn connect_signals(self: &Rc<Self>) {
        for i in 0..2 {
            self.connect_tab_view(i);
        }
        crate::splitview::setup(self);

        // window-wide shortcuts pause while a dialog is open
        let ed = Rc::downgrade(self);
        self.window.connect_visible_dialog_notify(move |w| {
            if let Some(ed) = ed.upgrade() {
                crate::shortcuts::set_window_accels(&ed, w.visible_dialog().is_none());
            }
        });

        let ed = Rc::downgrade(self);
        self.mcp_banner.connect_button_clicked(move |_| {
            if let Some(ed) = ed.upgrade() {
                ed.mcp_disconnect();
            }
        });

        // search bar
        let ed = self.clone();
        self.search_entry.connect_search_changed(move |e| {
            ed.apply_search_text();
            // a text put there by macro playback: no incremental search (it
            // would move the selection behind the macro's back)
            // issue #26: GTK passes through the empty text first (set_text deletes,
            // then inserts) – only the text the macro set uses up the guard; before,
            // the empty text used it up and the second change searched. Another
            // non-empty text (typed in between) ends the guard and searches.
            let by_program = {
                let mut g = ed.search_set_by_program.borrow_mut();
                let t = e.text();
                match g.as_deref() {
                    Some(want) if want == t.as_str() => {
                        g.take();
                        true
                    }
                    Some(_) if t.is_empty() => true,
                    Some(_) => {
                        g.take();
                        false
                    }
                    None => false,
                }
            };
            if !e.text().is_empty() && !by_program {
                ed.find(true, true);
            }
            ed.update_search_info();
        });
        // Up/Down: search history
        let hist = gtk::EventControllerKey::new();
        let ed2 = self.clone();
        hist.connect_key_pressed(move |_, key, _, _| match key {
            gdk::Key::Up => {
                ed2.search_history_step(true);
                glib::Propagation::Stop
            }
            gdk::Key::Down => {
                ed2.search_history_step(false);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        self.search_entry.add_controller(hist);
        let ed = self.clone();
        self.search_entry.connect_activate(move |e| {
            ed.remember_search(&e.text());
            let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.find-next", None);
        });
        let ed = self.clone();
        self.search_entry.connect_stop_search(move |_| ed.hide_search());
        let ed = self.clone();
        self.search_entry.connect_previous_match(move |_| {
            let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.find-previous", None);
        });
        let ed = self.clone();
        self.search_entry.connect_next_match(move |_| {
            let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.find-next", None);
        });
        // Enter in the replace field: the window action (dimmed for read-only
        // documents, recorded in macros)
        let ed = self.clone();
        self.replace_entry.connect_activate(move |_| {
            let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, "win.replace-one", None);
        });
        let esc = gtk::EventControllerKey::new();
        let ed = self.clone();
        esc.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                ed.hide_search();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.replace_entry.add_controller(esc);
        let ed = self.clone();
        self.search_revealer.connect_reveal_child_notify(move |r| {
            let on = r.reveals_child();
            for d in ed.docs.borrow().iter() {
                d.search.set_highlight(on);
            }
            if on {
                ed.search_entry.grab_focus();
            } else if let Some(d) = ed.current() {
                d.active_view().grab_focus();
            }
        });

        // language popover
        let ed = self.clone();
        self.language_search.connect_search_changed(move |_| ed.language_list.invalidate_filter());
        let ed = self.clone();
        self.language_list.set_filter_func(move |row| {
            let q = ed.language_search.text().to_lowercase();
            q.is_empty() || row.widget_name().to_lowercase().contains(&q)
        });
        let ed = self.clone();
        self.language_list.connect_row_activated(move |_, row| {
            let name = row.widget_name().to_string();
            let id = name.split('\u{1}').nth(1).unwrap_or("").to_string();
            ed.set_language(None, &id);
            ed.language_popover.popdown();
        });
        let ed = self.clone();
        self.language_popover.connect_show(move |_| {
            ed.language_search.set_text("");
            ed.language_search.grab_focus();
        });

        // drag and drop of files onto the window
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let ed = self.clone();
        drop.connect_drop(move |_, value, _, _| {
            if let Ok(list) = value.get::<gdk::FileList>() {
                ed.open_given(list.files(), true);
                return true;
            }
            false
        });
        self.window.add_controller(drop);

        // folder tree activation
        let ed = self.clone();
        self.folder_view.connect_activate(move |lv, pos| {
            let Some(model) = lv.model() else { return };
            let Some(row) = model.item(pos).and_downcast::<gtk::TreeListRow>() else { return };
            let Some(info) = row.item().and_downcast::<gio::FileInfo>() else { return };
            if info.file_type() == gio::FileType::Directory {
                row.set_expanded(!row.is_expanded());
            } else if let Some(file) = info.attribute_object("standard::file").and_downcast::<gio::File>() {
                if let Some(p) = file.path() {
                    ed.open_path(&p);
                }
            }
        });

        // follow dark mode
        let ed = self.clone();
        adw::StyleManager::default().connect_dark_notify(move |_| ed.apply_scheme());

        // window close
        let ed = self.clone();
        self.window.connect_close_request(move |_| {
            if ed.screenshot_mode || ed.closing.get() {
                return glib::Propagation::Proceed;
            }
            // a running command, hex windows, project panels: questions first
            let ed2 = ed.clone();
            if !ed.ask_before_close(move || ed2.window.close()) {
                return glib::Propagation::Stop;
            }
            ed.store_window_size();
            if let Some(id) = ed.session_timer.borrow_mut().take() {
                id.remove();
            }
            let dirty: Vec<Rc<Document>> = ed.docs.borrow().iter().filter(|d| d.unsaved()).cloned().collect();
            let keep_in_session = ed.settings.borrow().restore_session && !ed.nosession.get();
            match ed.save_session_now() {
                Ok(()) if keep_in_session || dirty.is_empty() => {
                    ed.closing.set(true);
                    return glib::Propagation::Proceed;
                }
                Ok(()) => {
                    let ed2 = ed.clone();
                    ed.ask_save_then(dirty, move |ok| {
                        if ok {
                            ed2.closing.set(true);
                            ed2.window.close();
                        }
                    });
                }
                Err(e) => {
                    // the session could not be written: never close silently
                    let ed2 = ed.clone();
                    ed.choose(
                        crate::i18n::t("Sitzung konnte nicht gesichert werden"),
                        &crate::tr!("{e}\n\nUngespeicherte Tabs würden beim Beenden verloren gehen. Speichern Sie die Dokumente jetzt einzeln oder brechen Sie ab."),
                        &[
                            ("cancel", crate::i18n::t("_Abbrechen"), None),
                            ("save", crate::i18n::t("Dokumente _speichern …"), Some(adw::ResponseAppearance::Suggested)),
                        ],
                        move |r| {
                            if r == "save" {
                                let dirty: Vec<Rc<Document>> =
                                    ed2.docs.borrow().iter().filter(|d| d.unsaved()).cloned().collect();
                                let ed3 = ed2.clone();
                                ed2.ask_save_then(dirty, move |ok| {
                                    if ok {
                                        ed3.closing.set(true);
                                        ed3.window.close();
                                    }
                                });
                            }
                        },
                    );
                }
            }
            glib::Propagation::Stop
        });
    }

    fn store_window_size(&self) {
        let mut s = self.settings.borrow_mut();
        s.maximized = self.window.is_maximized();
        if !s.maximized {
            s.width = self.window.width();
            s.height = self.window.height();
        }
        s.show_sidebar = self.split.shows_sidebar();
        s.save();
    }

    pub fn toast(&self, text: &str) {
        let text = &crate::safeopen::readable(text);
        crate::fileio::log_dialog("toast", text);
        // toasts parse markup: file names and keys like "<Ctrl>q" are plain text
        let t = adw::Toast::new(&glib::markup_escape_text(text));
        t.set_timeout(3);
        self.toasts.add_toast(t);
    }
}
