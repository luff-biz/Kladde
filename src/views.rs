// SPDX-License-Identifier: GPL-3.0-or-later
//! Action states (greyed out when not applicable), tab order by use (Ctrl+Tab)
//! and the cloned second view of a document (F8).

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;

fn set_enabled(ed: &Editor, name: &str, on: bool) {
    if let Some(a) = ed.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
        a.set_enabled(on);
    }
}

/// Commands that change the text (or how it is saved).
pub const MUTATING: &[&str] = &[
    "duplicate-line", "delete-line", "cut-line", "transpose-line", "split-lines", "join-lines",
    "move-line-up", "move-line-down", "blank-line-above", "blank-line-below", "uppercase",
    "lowercase", "titlecase", "toggle-comment", "comment-add", "comment-remove", "block-comment",
    "insert-date", "sort-lines", "sort-lines-desc", "sort-lines-nocase", "sort-lines-nocase-desc",
    "sort-lines-number", "sort-lines-number-desc", "sort-lines-length", "sort-lines-length-desc",
    "reverse-lines", "shuffle-lines", "remove-duplicates", "remove-consecutive-duplicates",
    "remove-empty-lines", "remove-blank-lines", "trim-trailing", "trim-leading",
    "tabs-to-spaces", "spaces-to-tabs", "replace", "replace-one", "replace-all", "macro-play",
    "eol", "encoding",
    "sentencecase", "sentencecase-blend", "invertcase", "randomcase", "trim-both", "eol-to-space", "remove-unneeded-blanks",
    "insert-date-long", "insert-date-custom", "bookmark-cut", "bookmark-delete", "bookmark-paste",
    "bookmark-delete-unmarked", "json-format", "json-minify", "xml-format", "xml-minify", "base64-encode",
    "base64-decode", "base64url-encode", "base64url-decode", "url-encode", "url-decode", "hex-encode", "hex-decode",
    // issue #65: they change the text too
    "indent", "unindent", "spaces-to-tabs-all", "macro-trim-save",
];

/// Issue #65: greyed while a job or a big undo holds the current document (they
/// read it as it is then, save it, or change its views) – not for read-only ones.
pub const HELD: &[&str] = &[
    "clone-view", "reopen-encoding", "save-copy-as", "replace-all-docs", "hex-view", "move-to-other-view",
    "undo-last-multi", "multi-all", "run-agent",
];

impl Editor {
    /// Enables or disables actions that depend on the current document.
    pub fn update_action_states(&self) {
        let d = self.current();
        let has_doc = d.is_some();
        let (can_undo, can_redo, modified, has_file, placeholder, editable) = match &d {
            Some(d) => (
                d.buffer.can_undo(),
                d.buffer.can_redo(),
                d.is_modified(),
                d.file.borrow().is_some(),
                d.placeholder.get(),
                d.can_edit(),
            ),
            None => (false, false, false, false, false, false),
        };
        set_enabled(self, "undo", can_undo && editable);
        set_enabled(self, "redo", can_redo && editable);
        // saving a file without changes does nothing; new documents can always be saved
        // read-only (e.g. not completely read), placeholders and loading tabs are never saved
        set_enabled(self, "save", has_doc && editable && (modified || !has_file));
        set_enabled(self, "save-as", has_doc && editable);
        set_enabled(self, "save-all", self.docs.borrow().iter().any(|d| d.unsaved() && d.can_edit()));
        set_enabled(self, "copy-path", has_file);
        // not while the file is being read (a second load would be refused), nor
        // while a job or a big undo runs on the document (issue #62)
        let loading = d.as_ref().is_some_and(|d| d.loading.get() || d.replacing.get());
        set_enabled(self, "reload", has_file && !loading);
        set_enabled(self, "tab-reload", !loading);
        set_enabled(self, "print", has_doc && !placeholder);
        // issue #64: no new view while a job or a big undo holds the document (a
        // view made then is drawn on every turn of the undo)
        let held = d.as_ref().is_some_and(|d| d.replacing.get());
        for a in HELD {
            set_enabled(self, a, !held);
        }
        set_enabled(self, "reopen-closed", !self.closed_tabs.borrow().is_empty());
        // read-only documents: every command that changes the text is dimmed
        for a in MUTATING {
            set_enabled(self, a, editable);
        }
        crate::runui::update_states(self);
        crate::compareui::update_states(self);
    }

    /// Remembers the order in which tabs were used (for Ctrl+Tab).
    pub fn note_tab_used(&self, id: u32) {
        if self.mru_switching.get().is_some() {
            return;
        }
        let mut m = self.mru.borrow_mut();
        m.retain(|x| *x != id);
        m.insert(0, id);
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab: like Notepad++, the tabs in the order they were
    /// used; the order is updated when Ctrl is released.
    pub fn mru_step(&self, forward: bool) {
        let order: Vec<u32> = {
            let docs = self.docs.borrow();
            self.mru.borrow().iter().copied().filter(|id| docs.iter().any(|d| d.id == *id)).collect()
        };
        if order.len() < 2 {
            return;
        }
        let pos = self.mru_switching.get().unwrap_or(0) as i64;
        let n = order.len() as i64;
        let next = ((pos + if forward { 1 } else { -1 }) % n + n) % n;
        self.mru_switching.set(Some(next as usize));
        if let Some(d) = self.doc_by_id(order[next as usize]) {
            self.select_doc(&d);
        }
    }

    pub fn mru_commit(&self) {
        if self.mru_switching.take().is_some() {
            if let Some(d) = self.current() {
                self.note_tab_used(d.id);
            }
        }
    }

    /// Installs Ctrl+Tab handling on the window (AdwTabView's own Ctrl+Tab is switched off).
    pub fn install_mru_keys(self: &Rc<Self>) {
        // Ctrl+Tab is handled here; Ctrl+Home/End (with Shift) belong to the
        // text (start/end of the document), not to "first/last tab"
        for tv in [&self.tab_view2] {
            tv.remove_shortcuts(
                adw::TabViewShortcuts::CONTROL_TAB
                    | adw::TabViewShortcuts::CONTROL_SHIFT_TAB
                    | adw::TabViewShortcuts::CONTROL_HOME
                    | adw::TabViewShortcuts::CONTROL_END
                    | adw::TabViewShortcuts::CONTROL_SHIFT_HOME
                    | adw::TabViewShortcuts::CONTROL_SHIFT_END,
            );
        }
        self.tab_view.remove_shortcuts(
            adw::TabViewShortcuts::CONTROL_TAB
                | adw::TabViewShortcuts::CONTROL_SHIFT_TAB
                | adw::TabViewShortcuts::CONTROL_HOME
                | adw::TabViewShortcuts::CONTROL_END
                | adw::TabViewShortcuts::CONTROL_SHIFT_HOME
                | adw::TabViewShortcuts::CONTROL_SHIFT_END,
        );
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ed = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(ed) = ed.upgrade() else { return glib::Propagation::Proceed };
            if ed.window.visible_dialog().is_some() || !state.contains(gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            match key {
                gdk::Key::Tab | gdk::Key::KP_Tab => {
                    ed.mru_step(!state.contains(gdk::ModifierType::SHIFT_MASK));
                    glib::Propagation::Stop
                }
                gdk::Key::ISO_Left_Tab => {
                    ed.mru_step(false);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        let ed = Rc::downgrade(self);
        keys.connect_key_released(move |_, key, _, _| {
            if matches!(key, gdk::Key::Control_L | gdk::Key::Control_R) {
                if let Some(ed) = ed.upgrade() {
                    ed.mru_commit();
                }
            }
        });
        self.window.add_controller(keys);
    }

    /// "In andere Ansicht klonen" (F8 in the GNOME profile): the document also in
    /// the other view – a second editor view on the same buffer (changes at
    /// once in both), with its own cursor, line numbers and fold margin. Called
    /// again (or closing that tab), the clone goes; the document stays.
    pub fn toggle_clone_view(self: &Rc<Self>, doc: &Rc<Document>) {
        // issue #64 (also from the tab menu of another tab)
        if doc.replacing.get() {
            self.toast(crate::document::EditBlock::Replacing.de());
            return;
        }
        // The second view is created once and then only detached and attached
        // again (it keeps Kladde++'s gutter renderers).
        if doc.clone_attached() {
            if let Some(c) = doc.clone_root() {
                for tv in self.tab_views() {
                    for i in 0..tv.n_pages() {
                        let p = tv.nth_page(i);
                        if p.child() == c {
                            tv.close_page(&p);
                            return;
                        }
                    }
                }
            }
            return;
        }
        let existing = doc.clone_view.borrow().clone();
        let (root, second) = match existing {
            Some((root, second)) => {
                second.set_buffer(Some(&doc.buffer));
                doc.sync_editable();
                if let Some(sc) = second.parent() {
                    sc.set_visible(true);
                }
                let handlers = crate::multicursor::watch_buffer(doc, &second);
                doc.clone_handlers.borrow_mut().extend(handlers);
                if let Some(n) = doc.clone_numbers.borrow().as_ref() {
                    let h = crate::folding::watch_number_width(doc, n);
                    doc.clone_handlers.borrow_mut().push(h);
                }
                (root, second)
            }
            None => {
                let second = crate::kview::KladdeView::for_buffer(&doc.buffer);
                // read only exactly when the main view is (one source of truth)
                doc.view.bind_property("editable", &second, "editable").sync_create().build();
                second.add_css_class("kladde-editor");
                second.set_monospace(true);
                // own line numbers, bookmark column and fold margin; the same key
                // handling and settings as the main view (one shared setup)
                let (numbers, resize_handler) = crate::folding::attach_gutter(doc, &second, true);
                *doc.clone_numbers.borrow_mut() = Some(numbers);
                doc.clone_handlers.borrow_mut().push(resize_handler);
                crate::folding::attach_extra_margin(doc, &second);
                crate::changehist::attach_bar(doc, &second);
                crate::links::attach_view(self, &second);
                crate::wordchars::attach_view(&second);
                second.set_smart_backspace(true);
                second.set_smart_home_end(sourceview5::SmartHomeEndType::Before);
                second.set_indent_on_tab(true);
                second.set_left_margin(6);
                second.set_top_margin(6);
                second.set_bottom_margin(120);
                second.set_show_line_marks(true);
                crate::folding::show_builtin_marks(&second, false);
                // the buffer watch of this view goes when it closes (and comes back)
                let handlers = self.attach_view_controllers(doc, &second);
                doc.clone_handlers.borrow_mut().extend(handlers);
                second.set_editable(doc.view.is_editable());
                // (Paket G: with the spelling suggestions on top)
                crate::spelling::attach_view(doc, &second);
                second.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label(&crate::tr!("Zweite Ansicht – {}", doc.title()))]);
                let sc = gtk::ScrolledWindow::builder().child(&second).hexpand(true).vexpand(true).build();
                let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
                root.append(&sc);
                *doc.clone_view.borrow_mut() = Some((root.clone(), second.clone().upcast()));
                (root, second.upcast())
            }
        };
        // into the OTHER view than the document's main page
        let main_view = self.page_for(doc).and_then(|p| self.view_of_page(&p)).unwrap_or(0);
        let other = 1 - main_view;
        let tv = self.tab_views()[other].clone();
        let page = tv.append(&root);
        page.set_live_thumbnail(false);
        self.update_tab(doc);
        tv.set_selected_page(&page);
        self.update_panes();
        self.set_active_pane(other);
        self.configure_view(doc);
        *doc.active_view.borrow_mut() = second.downgrade();
        second.grab_focus();
    }

    /// The clone's page went: its cursors (marks in the shared buffer) and all
    /// its buffer handlers go; the hidden view gets an empty buffer of its own;
    /// the main view gets its cursor back.
    pub fn hide_clone(&self, doc: &Rc<Document>) {
        let Some(second) = doc.clone_view_widget() else { return };
        crate::multicursor::forget_view(&second);
        for h in doc.clone_handlers.borrow_mut().drain(..) {
            doc.buffer.disconnect(h);
        }
        if let Some(sc) = second.parent() {
            sc.set_visible(false);
        }
        second.set_buffer(Some(&sourceview5::Buffer::new(None)));
        *doc.active_view.borrow_mut() = doc.view.downgrade();
        crate::multicursor::restore_primary(&doc.view);
        if !self.closing.get() {
            doc.view.grab_focus();
        }
    }
}
