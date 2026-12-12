// SPDX-License-Identifier: GPL-3.0-or-later
//! Two views like Notepad++ (main view and other view): two AdwTabViews in a
//! GtkPaned. A document is in one view; "In andere Ansicht klonen" shows it in
//! the other view too (a second editor view on the same buffer – changes are
//! the same at once). The other view disappears when it has no tab.
//!
//! * the active view (focus) is where menu, search, macro and MCP commands act;
//!   it is marked (its tab bar gets the accent line);
//! * closing one of two pages of a cloned document never asks – the document
//!   stays in the other view; the question about unsaved changes comes with the
//!   last page;
//! * tabs can be dragged between the views (AdwTabBar);
//! * "Ansicht synchronisieren": vertical and horizontal scrolling of the two
//!   visible documents coupled (by line, during a comparison by pixel row).

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;


use crate::document::Document;
use crate::editor::Editor;

const CSS: &str = r#"
.kladde-pane-active tabbar .box { box-shadow: inset 0 -2px var(--accent-bg-color, @accent_bg_color); }
.kladde-cmp-bar { padding: 4px 8px; border-bottom: 1px solid alpha(currentColor, 0.12); }
"#;

thread_local! {
    /// scrolling is being synchronised right now (no echo back)
    static SYNCING: Cell<bool> = const { Cell::new(false) };
}

impl Editor {
    pub fn tab_views(&self) -> [&adw::TabView; 2] {
        [&self.tab_view, &self.tab_view2]
    }

    /// The view (0/1) that holds `page`.
    pub fn view_of_page(&self, page: &adw::TabPage) -> Option<usize> {
        let child = page.child();
        self.tab_views().iter().position(|tv| (0..tv.n_pages()).any(|i| tv.nth_page(i).child() == child))
    }

    /// The page (and its view) whose child is `w`.
    pub fn page_of_widget(&self, w: &gtk::Widget) -> Option<(usize, adw::TabPage)> {
        for (k, tv) in self.tab_views().iter().enumerate() {
            for i in 0..tv.n_pages() {
                let p = tv.nth_page(i);
                if p.child() == *w {
                    return Some((k, p));
                }
            }
        }
        None
    }

    /// The selected page of the active view (or of the other one when the active is empty).
    pub fn current_page(&self) -> Option<adw::TabPage> {
        let a = self.active_pane.get().min(1);
        let tvs = self.tab_views();
        tvs[a].selected_page().or_else(|| tvs[1 - a].selected_page())
    }

    pub fn current(&self) -> Option<Rc<Document>> {
        let page = self.current_page()?;
        self.doc_for_page(&page)
    }

    /// The document of a page: its main page or the page of its clone.
    pub fn doc_for_page(&self, page: &adw::TabPage) -> Option<Rc<Document>> {
        let child = page.child();
        self.docs.borrow().iter().find(|d| d.root.upcast_ref::<gtk::Widget>() == &child || d.clone_root().is_some_and(|c| c == child)).cloned()
    }

    /// Whether `page` shows the clone (the second view) of its document.
    pub fn is_clone_page(&self, page: &adw::TabPage) -> bool {
        let child = page.child();
        self.docs.borrow().iter().any(|d| d.clone_root().is_some_and(|c| c == child))
    }

    /// The main page of a document.
    pub fn page_for(&self, doc: &Document) -> Option<adw::TabPage> {
        doc.root.parent()?;
        self.page_of_widget(doc.root.upcast_ref()).map(|(_, p)| p)
    }

    /// Every page of a document (main page and clone page).
    pub fn pages_for(&self, doc: &Document) -> Vec<adw::TabPage> {
        let mut v: Vec<adw::TabPage> = self.page_for(doc).into_iter().collect();
        if let Some(c) = doc.clone_root() {
            if let Some((_, p)) = self.page_of_widget(&c) {
                v.push(p);
            }
        }
        v
    }

    pub fn doc_by_id(&self, id: u32) -> Option<Rc<Document>> {
        self.docs.borrow().iter().find(|d| d.id == id).cloned()
    }

    /// The documents in tab order: the main view's, then the other view's (each once).
    pub fn docs_in_tab_order(&self) -> Vec<Rc<Document>> {
        let mut out: Vec<Rc<Document>> = Vec::new();
        for tv in self.tab_views() {
            for i in 0..tv.n_pages() {
                if let Some(d) = self.doc_for_page(&tv.nth_page(i)) {
                    if !out.iter().any(|o| o.id == d.id) {
                        out.push(d);
                    }
                }
            }
        }
        out
    }

    /// Tabs in both views.
    pub fn total_pages(&self) -> i32 {
        self.tab_view.n_pages() + self.tab_view2.n_pages()
    }

    /// Shows a document: its page in the active view when it has one there.
    pub fn select_doc(&self, doc: &Document) {
        let pages = self.pages_for(doc);
        let active = self.active_pane.get();
        let pick = pages.iter().find(|p| self.view_of_page(p) == Some(active)).or(pages.first()).cloned();
        if let Some(p) = pick {
            if let Some(k) = self.view_of_page(&p) {
                self.tab_views()[k].set_selected_page(&p);
                self.set_active_pane(k);
            }
        }
    }

    /// Closes a document completely (its clone page first, without asking).
    pub fn close_doc(&self, doc: &Document) {
        if let Some(c) = doc.clone_root() {
            if let Some((k, p)) = self.page_of_widget(&c) {
                self.tab_views()[k].close_page(&p);
            }
        }
        if let Some(p) = self.page_for(doc) {
            if let Some(k) = self.view_of_page(&p) {
                self.tab_views()[k].close_page(&p);
            }
        }
    }

    /// Closes the selected tab of the active view (only this page of a clone).
    pub fn close_current_page(&self) {
        if let Some(p) = self.current_page() {
            if let Some(k) = self.view_of_page(&p) {
                self.tab_views()[k].close_page(&p);
            }
        }
    }

    pub fn set_active_pane(&self, k: usize) {
        let k = k.min(1);
        let changed = self.active_pane.replace(k) != k;
        let split = self.tab_view2.n_pages() > 0;
        for (i, b) in self.pane_boxes.iter().enumerate() {
            if split && i == k {
                b.add_css_class("kladde-pane-active");
            } else {
                b.remove_css_class("kladde-pane-active");
            }
        }
        if changed {
            self.on_tab_switched();
        }
    }

    /// The other view appears with its first tab and disappears with its last.
    pub fn update_panes(&self) {
        let has2 = self.tab_view2.n_pages() > 0;
        // (get_visible: the box's own flag; is_visible also needs a shown window)
        if self.pane_boxes[1].get_visible() != has2 {
            self.pane_boxes[1].set_visible(has2);
            if has2 {
                let pos = self.settings.borrow().split_position;
                let total = if self.views_paned.orientation() == gtk::Orientation::Horizontal { self.views_paned.width() } else { self.views_paned.height() };
                self.views_paned.set_position(if pos > 0 { pos } else { total / 2 });
            }
        }
        if !has2 && self.active_pane.get() == 1 {
            self.set_active_pane(0);
        } else {
            self.set_active_pane(self.active_pane.get());
        }
    }

    /// Signals of one tab view.
    pub fn connect_tab_view(self: &Rc<Self>, k: usize) {
        let tv = self.tab_views()[k].clone();
        let ed = Rc::downgrade(self);
        tv.connect_selected_page_notify(move |tv| {
            let Some(ed) = ed.upgrade() else { return };
            if tv.selected_page().is_some() && tv.n_pages() > 0 && ed.active_pane.get() != k && tv.is_mapped() && tv.has_focus() {
                ed.set_active_pane(k);
            }
            ed.on_tab_switched();
        });
        // issue #86: a click on the unsaved indicator of a tab saves that document –
        // the way of the action "save" (save_doc: Save as for a new or a moved
        // file, the conflict check, errors), also for a tab that is not selected
        let ed = Rc::downgrade(self);
        tv.connect_indicator_activated(move |_, page| {
            let Some(ed) = ed.upgrade() else { return };
            let Some(d) = ed.doc_for_page(page) else { return };
            if d.placeholder.get() {
                return;
            }
            // (the action "save" is greyed then: read only, a job runs …)
            if let Some(b) = d.edit_block() {
                ed.toast(b.de());
                return;
            }
            ed.save_doc(&d, |_| {});
        });
        let ed = Rc::downgrade(self);
        tv.connect_close_page(move |tv, page| {
            let Some(ed) = ed.upgrade() else { return glib::Propagation::Stop };
            ed.on_close_page(tv, page);
            glib::Propagation::Stop
        });
        let ed = Rc::downgrade(self);
        tv.connect_page_detached(move |_, page, _| {
            if let Some(ed) = ed.upgrade() {
                ed.on_page_detached(page);
            }
        });
        let ed = Rc::downgrade(self);
        tv.connect_page_attached(move |_, page, _| {
            if let Some(ed) = ed.upgrade() {
                ed.update_panes();
                ed.schedule_session_save();
                // a document and its clone never in the same view (a drag there
                // goes back to the other view – round 18)
                if let Some(d) = ed.doc_for_page(page) {
                    let pages = ed.pages_for(&d);
                    if pages.len() == 2 && pages.iter().all(|p| ed.view_of_page(p) == Some(k)) {
                        let (w, page) = (Rc::downgrade(&ed), page.clone());
                        glib::idle_add_local_once(move || {
                            let Some(ed) = w.upgrade() else { return };
                            if ed.view_of_page(&page) == Some(k) {
                                let tvs = ed.tab_views();
                                tvs[k].transfer_page(&page, tvs[1 - k], tvs[1 - k].n_pages());
                                tvs[1 - k].set_selected_page(&page);
                                ed.toast(crate::i18n::t("Ein Dokument und sein Klon stehen immer in verschiedenen Ansichten"));
                            }
                        });
                    }
                }
            }
        });
        let ed = Rc::downgrade(self);
        tv.connect_setup_menu(move |_, page| {
            let Some(ed) = ed.upgrade() else { return };
            *ed.menu_page.borrow_mut() = page.cloned();
            // "Neu laden" in the tab menu: not while that tab's file is being read
            // or a job runs on it (issue #62)
            let loading = page.and_then(|p| ed.doc_for_page(p)).is_some_and(|d| d.loading.get() || d.replacing.get());
            if let Some(a) = ed.actions.lookup_action("tab-reload").and_downcast::<gtk::gio::SimpleAction>() {
                a.set_enabled(!loading);
            }
            // issue #65: that tab's views stay as they are while a job holds it
            let held = page.and_then(|p| ed.doc_for_page(p)).is_some_and(|d| d.replacing.get());
            for name in ["tab-clone-view", "tab-move-to-other-view"] {
                if let Some(a) = ed.actions.lookup_action(name).and_downcast::<gtk::gio::SimpleAction>() {
                    a.set_enabled(!held);
                }
            }
        });
    }

    fn on_close_page(self: &Rc<Self>, tv: &adw::TabView, page: &adw::TabPage) {
        let Some(doc) = self.doc_for_page(page) else {
            tv.close_page_finish(page, true);
            return;
        };
        let child = page.child();
        if doc.clone_root().is_some_and(|c| c == child) {
            // the clone's page: the document stays in its main page, no question
            self.closing_children.borrow_mut().push(child);
            tv.close_page_finish(page, true);
            return;
        }
        if doc.clone_attached() {
            // the main page of a cloned document: it goes where the clone is,
            // the clone goes – the document stays, no question
            tv.close_page_finish(page, false);
            let (ed, d) = (self.clone(), doc.clone());
            glib::idle_add_local_once(move || ed.swap_clone_into_place(&d));
            return;
        }
        // Korrekturrunde M (N3): the document's hex window has bytes not applied yet
        let hexes = crate::hexview::unsaved(Some(&doc));
        if !hexes.is_empty() {
            let (ed, tv2, page2) = (self.clone(), tv.clone(), page.clone());
            crate::hexview::confirm_unsaved(self, hexes, move |ok| {
                if ok {
                    // (then the document's own question, if it has changes)
                    tv2.close_page_finish(&page2, false);
                    let _ = &ed;
                    tv2.close_page(&page2);
                } else {
                    tv2.close_page_finish(&page2, false);
                }
            });
            return;
        }
        if doc.unsaved() && !(doc.file.borrow().is_none() && doc.buffer.char_count() == 0) {
            let (ed, tv2, page2) = (self.clone(), tv.clone(), page.clone());
            self.ask_save_then(vec![doc.clone()], move |ok| {
                if ok {
                    ed.closing_children.borrow_mut().push(page2.child());
                }
                tv2.close_page_finish(&page2, ok);
            });
        } else {
            self.closing_children.borrow_mut().push(child);
            tv.close_page_finish(page, true);
        }
    }

    /// A page left a view: closed (then the document or its clone goes) or
    /// moved to the other view (then nothing happens to the document).
    fn on_page_detached(self: &Rc<Self>, page: &adw::TabPage) {
        let child = page.child();
        let closed = {
            let mut c = self.closing_children.borrow_mut();
            match c.iter().position(|w| *w == child) {
                Some(i) => {
                    c.remove(i);
                    true
                }
                None => false,
            }
        };
        if closed {
            let clone_of = self.docs.borrow().iter().find(|d| d.clone_root().is_some_and(|c| c == child)).cloned();
            if let Some(d) = clone_of {
                self.hide_clone(&d);
            } else {
                let gone = self.docs.borrow().iter().find(|d| d.root.upcast_ref::<gtk::Widget>() == &child).cloned();
                for d in self.docs.borrow().iter().filter(|d| d.root.upcast_ref::<gtk::Widget>() == &child) {
                    crate::savepoint::forget(d.id);
                }
                self.docs.borrow_mut().retain(|d| d.root.upcast_ref::<gtk::Widget>() != &child);
                if let Some(d) = gone {
                    crate::compareui::document_closed(self, &d);
                    if !self.closing.get() {
                        self.remember_closed(&d);
                    }
                }
            }
        }
        if !self.closing.get() {
            if self.tab_view.n_pages() == 0 && self.tab_view2.n_pages() > 0 {
                // the main view never stays empty while the other has tabs: they move over
                let tv2 = self.tab_view2.clone();
                let tv = self.tab_view.clone();
                glib::idle_add_local_once(move || {
                    // (only when it is still empty: a session restore fills it again)
                    if tv.n_pages() > 0 {
                        return;
                    }
                    while tv2.n_pages() > 0 {
                        let p = tv2.nth_page(0);
                        tv2.transfer_page(&p, &tv, tv.n_pages());
                    }
                });
            } else if self.total_pages() == 0 {
                self.new_document();
            }
        }
        self.update_panes();
        self.schedule_session_save();
        crate::docpanel::refresh(self);
    }

    /// "In andere Ansicht verschieben" (the selected tab of the active view).
    pub fn move_to_other_view(self: &Rc<Self>) {
        let Some(page) = self.current_page() else { return };
        let Some(k) = self.view_of_page(&page) else { return };
        let Some(doc) = self.doc_for_page(&page) else { return };
        let other = 1 - k;
        // the document is there already (cloned): this page simply goes
        if self.pages_for(&doc).iter().any(|p| self.view_of_page(p) == Some(other)) {
            self.tab_views()[k].close_page(&page);
            self.select_doc(&doc);
            return;
        }
        let tvs = self.tab_views();
        tvs[k].transfer_page(&page, tvs[other], tvs[other].n_pages());
        tvs[other].set_selected_page(&page);
        self.update_panes();
        self.set_active_pane(other);
        doc.active_view().grab_focus();
    }

    /// "Zur anderen Ansicht wechseln" (focus).
    pub fn switch_view(&self) {
        let other = 1 - self.active_pane.get();
        let Some(page) = self.tab_views()[other].selected_page() else {
            self.toast(crate::i18n::t("Die andere Ansicht ist leer"));
            return;
        };
        self.set_active_pane(other);
        if let Some(d) = self.doc_for_page(&page) {
            let child = page.child();
            let view = if d.clone_root().is_some_and(|c| c == child) { d.clone_view_widget() } else { Some(d.view.clone()) };
            if let Some(v) = view {
                *d.active_view.borrow_mut() = v.downgrade();
                v.grab_focus();
            }
        }
    }

    /// The main page of a cloned document moves to the clone's place; the clone goes.
    fn swap_clone_into_place(self: &Rc<Self>, d: &Rc<Document>) {
        let Some(c) = d.clone_root() else { return };
        let Some((k, cp)) = self.page_of_widget(&c) else { return };
        let Some(main) = self.page_for(d) else { return };
        let Some(m) = self.view_of_page(&main) else { return };
        let tvs = self.tab_views();
        let pos = tvs[k].page_position(&cp);
        self.closing_children.borrow_mut().push(c.clone());
        tvs[k].close_page(&cp);
        if m != k {
            tvs[m].transfer_page(&main, tvs[k], pos.min(tvs[k].n_pages()));
        }
        tvs[k].set_selected_page(&main);
        self.update_panes();
        self.set_active_pane(k);
    }

    /// Orientation of the two views (side by side / one above the other).
    pub fn set_split_vertical(&self, vertical: bool) {
        self.views_paned.set_orientation(if vertical { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
        self.settings.borrow_mut().split_vertical = vertical;
        if let Some(a) = self.actions.lookup_action("split-vertical").and_downcast::<gtk::gio::SimpleAction>() {
            if a.state().and_then(|v| v.get::<bool>()) != Some(vertical) {
                a.set_state(&vertical.to_variant());
            }
        }
        let total = if vertical { self.views_paned.height() } else { self.views_paned.width() };
        if total > 0 {
            self.views_paned.set_position(total / 2);
        }
    }

    /// The editor view a page shows (main view or the clone's view).
    pub fn view_of(&self, page: &adw::TabPage) -> Option<sourceview5::View> {
        let d = self.doc_for_page(page)?;
        if d.clone_root().is_some_and(|c| c == page.child()) {
            d.clone_view_widget()
        } else {
            Some(d.view.clone())
        }
    }

    /// The visible editor view of each view (None for an empty view).
    pub fn visible_views(&self) -> [Option<sourceview5::View>; 2] {
        let tvs = self.tab_views();
        [tvs[0].selected_page().and_then(|p| self.view_of(&p)), tvs[1].selected_page().and_then(|p| self.view_of(&p))]
    }
}

/// Focus marks the active view; the divider position is kept; scrolling sync.
pub fn setup(ed: &Rc<Editor>) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    for k in 0..2 {
        let focus = gtk::EventControllerFocus::new();
        let w = Rc::downgrade(ed);
        focus.connect_enter(move |_| {
            if let Some(ed) = w.upgrade() {
                if ed.active_pane.get() != k {
                    ed.set_active_pane(k);
                }
            }
        });
        ed.pane_boxes[k].add_controller(focus);
    }
    let w = Rc::downgrade(ed);
    ed.views_paned.connect_position_notify(move |p| {
        if let Some(ed) = w.upgrade() {
            if ed.pane_boxes[1].get_visible() && p.position() > 0 {
                ed.settings.borrow_mut().split_position = p.position();
            }
        }
    });
}

/// Couples the scrolling of a view to the visible view of the other pane
/// (called for every editor view, main and clone).
pub fn watch_scrolling(ed: &Rc<Editor>, view: &sourceview5::View) {
    let (w, wv) = (Rc::downgrade(ed), view.downgrade());
    let on_v = move || {
        let (Some(ed), Some(view)) = (w.upgrade(), wv.upgrade()) else { return };
        sync_from(&ed, &view, true);
    };
    let on_v2 = on_v.clone();
    if let Some(a) = view.vadjustment() {
        a.connect_value_changed(move |_| on_v());
    }
    let (w, wv) = (Rc::downgrade(ed), view.downgrade());
    if let Some(a) = view.hadjustment() {
        a.connect_value_changed(move |_| {
            let (Some(ed), Some(view)) = (w.upgrade(), wv.upgrade()) else { return };
            sync_from(&ed, &view, false);
        });
    }
    // adjustments can be replaced when the view moves into another scrolled window
    view.connect_vadjustment_notify(move |v| {
        let on = on_v2.clone();
        if let Some(a) = v.vadjustment() {
            a.connect_value_changed(move |_| on());
        }
    });
}

/// Synchronises the other view to `view` (vertical: by line – during a
/// comparison by pixel row, the placeholders keep the rows aligned).
pub fn sync_from(ed: &Editor, view: &sourceview5::View, vertical: bool) {
    if SYNCING.with(|s| s.get()) {
        return;
    }
    let (sv, sh) = {
        let s = ed.settings.borrow();
        (s.sync_vscroll, s.sync_hscroll)
    };
    let comparing = crate::compareui::is_comparing(ed);
    if !(comparing || if vertical { sv } else { sh }) {
        return;
    }
    let vis = ed.visible_views();
    let (Some(a), Some(b)) = (vis[0].clone(), vis[1].clone()) else { return };
    let other = if a == *view {
        b
    } else if b == *view {
        a
    } else {
        return;
    };
    SYNCING.with(|s| s.set(true));
    if vertical {
        if let (Some(src), Some(dst)) = (view.vadjustment(), other.vadjustment()) {
            if comparing {
                dst.set_value(src.value().min(dst.upper() - dst.page_size()).max(0.0));
            } else {
                // the line at the top of this view goes to the top of the other one
                // (visible_rect is in buffer coordinates, the adjustment includes the top margin)
                let rect = view.visible_rect();
                let (line, line_top) = view.line_at_y(rect.y());
                let target = other.buffer().iter_at_line(line.line()).unwrap_or_else(|| other.buffer().end_iter());
                let (y, h) = other.line_yrange(&target);
                let within = (rect.y() - line_top).clamp(0, h.max(1) - 1);
                let value = (y + within + other.top_margin()) as f64;
                dst.set_value(value.min(dst.upper() - dst.page_size()).max(0.0));
            }
        }
    } else if let (Some(src), Some(dst)) = (view.hadjustment(), other.hadjustment()) {
        dst.set_value(src.value().min(dst.upper() - dst.page_size()).max(0.0));
    }
    SYNCING.with(|s| s.set(false));
}
