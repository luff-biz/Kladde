// SPDX-License-Identifier: GPL-3.0-or-later
//! The document list (Ansicht → „Dokumentenliste“, like Notepad++'s Document
//! List Panel): every open document of both views in a sidebar page, columns
//! Name / Pfad / Erweiterung (sortable), marks for unsaved, read-only and
//! monitored; a click activates, right click opens the tab menu, several can
//! be selected to save or close them. „Fenster …“ (like Notepad++ Window →
//! Windows…) shows the same list in a dialog with Aktivieren / Speichern /
//! Schließen.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::document::Document;
use crate::editor::Editor;

thread_local! {
    /// the lists that show documents (sidebar page, open dialogs)
    static STORES: RefCell<Vec<glib::WeakRef<gio::ListStore>>> = const { RefCell::new(Vec::new()) };
}

fn id_of(o: &glib::Object) -> Option<u32> {
    o.downcast_ref::<glib::BoxedAnyObject>().map(|b| *b.borrow::<u32>())
}

fn ext_of(d: &Document) -> String {
    d.path().and_then(|p| p.extension().map(|e| e.to_string_lossy().to_string())).unwrap_or_default()
}

fn folder_of(d: &Document) -> String {
    d.folder().unwrap_or_else(|| crate::i18n::t("nicht gespeichert").into())
}

fn status_of(d: &Document) -> String {
    let mut s = String::new();
    if d.is_modified() {
        s.push('●');
    }
    if d.user_readonly.get() {
        s.push('🔒');
    }
    if d.monitoring.get() {
        s.push('👁');
    }
    s
}

/// The documents again (ids in tab order); the rows are bound again when nothing was added or removed.
pub fn refresh(ed: &Editor) {
    let ids: Vec<u32> = ed.docs_in_tab_order().iter().filter(|d| !d.temp.get()).map(|d| d.id).collect();
    STORES.with(|s| {
        let mut s = s.borrow_mut();
        s.retain(|w| w.upgrade().is_some());
        for w in s.iter() {
            let Some(store) = w.upgrade() else { continue };
            let now: Vec<u32> = (0..store.n_items()).filter_map(|i| store.item(i).as_ref().and_then(id_of)).collect();
            if now == ids {
                let n = store.n_items();
                store.items_changed(0, n, n);
            } else {
                let items: Vec<glib::BoxedAnyObject> = ids.iter().map(|i| glib::BoxedAnyObject::new(*i)).collect();
                store.splice(0, store.n_items(), &items);
            }
        }
    });
}

fn label_column(ed: &Rc<Editor>, title: &str, text: fn(&Document) -> String, expand: bool) -> gtk::ColumnViewColumn {
    let f = gtk::SignalListItemFactory::new();
    let w = Rc::downgrade(ed);
    f.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let l = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).build();
        context_click(&w, &l);
        item.set_child(Some(&l));
    });
    let w = Rc::downgrade(ed);
    f.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(ed), Some(id)) = (w.upgrade(), item.item().as_ref().and_then(id_of)) else { return };
        let Some(l) = item.child().and_downcast::<gtk::Label>() else { return };
        l.set_widget_name(&id.to_string());
        match ed.doc_by_id(id) {
            Some(d) => {
                l.set_label(&text(&d));
                l.set_tooltip_text(d.path().map(|p| p.display().to_string()).as_deref());
            }
            None => l.set_label(""),
        }
    });
    let col = gtk::ColumnViewColumn::new(Some(title), Some(f));
    col.set_expand(expand);
    col.set_resizable(true);
    let w = Rc::downgrade(ed);
    let sorter = gtk::CustomSorter::new(move |a, b| {
        let Some(ed) = w.upgrade() else { return gtk::Ordering::Equal };
        let get = |o: &glib::Object| id_of(o).and_then(|i| ed.doc_by_id(i)).map(|d| text(&d).to_lowercase()).unwrap_or_default();
        get(a).cmp(&get(b)).into()
    });
    col.set_sorter(Some(&sorter));
    col
}

/// Right click on a row: the tab menu of that document.
fn context_click(w: &Weak<Editor>, widget: &impl IsA<gtk::Widget>) {
    let click = gtk::GestureClick::builder().button(3).build();
    let (w, wid) = (w.clone(), widget.clone().upcast::<gtk::Widget>());
    click.connect_pressed(move |g, _, x, y| {
        g.set_state(gtk::EventSequenceState::Claimed);
        let (Some(ed), Ok(id)) = (w.upgrade(), wid.widget_name().parse::<u32>()) else { return };
        let Some(d) = ed.doc_by_id(id) else { return };
        *ed.menu_page.borrow_mut() = ed.page_for(&d);
        let pop = gtk::PopoverMenu::from_model(Some(&crate::tabmenu::menu()));
        pop.set_parent(&wid);
        pop.set_has_arrow(false);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    });
    widget.add_controller(click);
}

/// A list of all documents: (view, selection, store).
pub fn list(ed: &Rc<Editor>) -> (gtk::ColumnView, gtk::MultiSelection, gio::ListStore) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    STORES.with(|s| s.borrow_mut().push(store.downgrade()));
    let view = gtk::ColumnView::builder().show_column_separators(false).reorderable(false).build();
    view.add_css_class("data-table");
    view.append_column(&label_column(ed, "", status_of, false));
    view.append_column(&label_column(ed, crate::i18n::t("Name"), |d| d.title(), true));
    view.append_column(&label_column(ed, crate::i18n::t("Pfad"), folder_of, true));
    view.append_column(&label_column(ed, "Erw.", ext_of, false));
    let sorted = gtk::SortListModel::new(Some(store.clone()), view.sorter());
    let sel = gtk::MultiSelection::new(Some(sorted));
    view.set_model(Some(&sel));
    view.set_single_click_activate(true);
    let w = Rc::downgrade(ed);
    view.connect_activate(move |v, pos| {
        let Some(ed) = w.upgrade() else { return };
        if let Some(d) = v.model().and_then(|m| m.item(pos)).as_ref().and_then(id_of).and_then(|i| ed.doc_by_id(i)) {
            ed.select_doc(&d);
        }
    });
    refresh(ed);
    (view, sel, store)
}

/// The selected documents of a list.
pub fn selected(ed: &Editor, sel: &gtk::MultiSelection) -> Vec<Rc<Document>> {
    let set = sel.selection();
    let mut out = Vec::new();
    for i in 0..sel.n_items() {
        if set.contains(i) {
            if let Some(d) = sel.item(i).as_ref().and_then(id_of).and_then(|id| ed.doc_by_id(id)) {
                out.push(d);
            }
        }
    }
    out
}

pub fn save_docs(ed: &Rc<Editor>, docs: &[Rc<Document>]) {
    for d in docs {
        if d.file.borrow().is_some() {
            if d.is_modified() {
                ed.save_doc(d, |_| {});
            }
        } else {
            ed.save_doc_as(d, |_| {});
        }
    }
}

/// Closes the documents (the usual question for unsaved ones).
pub fn close_docs(ed: &Rc<Editor>, docs: &[Rc<Document>]) {
    for d in docs {
        ed.close_doc(d);
    }
}

fn buttons(ed: &Rc<Editor>, sel: &gtk::MultiSelection, with_activate: bool) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_top(6);
    bar.set_margin_bottom(6);
    bar.set_margin_start(6);
    bar.set_margin_end(6);
    if with_activate {
        let act = gtk::Button::with_label(crate::i18n::t("Aktivieren"));
        let (w, s) = (Rc::downgrade(ed), sel.clone());
        act.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                if let Some(d) = selected(&ed, &s).first() {
                    ed.select_doc(d);
                }
            }
        });
        bar.append(&act);
    }
    let save = gtk::Button::with_label(crate::i18n::t("Speichern"));
    let (w, s) = (Rc::downgrade(ed), sel.clone());
    save.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            save_docs(&ed, &selected(&ed, &s));
        }
    });
    let close = gtk::Button::with_label(crate::i18n::t("Schließen"));
    close.add_css_class("destructive-action");
    let (w, s) = (Rc::downgrade(ed), sel.clone());
    close.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            close_docs(&ed, &selected(&ed, &s));
        }
    });
    bar.append(&save);
    bar.append(&close);
    bar
}

/// The sidebar page "Dokumente".
pub fn sidebar_page(ed: &Rc<Editor>) -> gtk::Box {
    let (view, sel, _store) = list(ed);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
    page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let bar = buttons(ed, &sel, false);
    bar.prepend(&gtk::Label::builder().label(crate::i18n::t("Mehrere mit Strg/Umschalt wählen")).css_classes(["dim-label", "caption"]).hexpand(true).xalign(0.0).build());
    page.append(&bar);
    page
}

/// "Fenster …": the documents in a dialog.
pub fn windows_dialog(ed: &Rc<Editor>) {
    let (view, sel, _store) = list(ed);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&gtk::ScrolledWindow::builder().child(&view).vexpand(true).build()));
    tv.add_bottom_bar(&buttons(ed, &sel, true));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Fenster")).content_width(640).content_height(460).child(&tv).build();
    dialog.present(Some(&ed.window));
}

/// Ansicht → „Dokumentenliste“: the sidebar with this page (again: closes it).
pub fn toggle_sidebar_page(ed: &Rc<Editor>) {
    let showing = ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some("documents");
    if showing {
        ed.split.set_show_sidebar(false);
    } else {
        ed.side_stack.set_visible_child_name("documents");
        ed.split.set_show_sidebar(true);
    }
}

pub fn install(ed: &Rc<Editor>) {
    let page = sidebar_page(ed);
    ed.side_stack.add_titled_with_icon(&page, Some("documents"), crate::i18n::t("Dokumente"), "view-paged-symbolic");
    for (name, f) in [("doc-list", toggle_sidebar_page as fn(&Rc<Editor>)), ("windows-dialog", windows_dialog)] {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, _| {
            if let Some(ed) = w.upgrade() {
                f(&ed);
            }
        });
        ed.actions.add_action(&a);
    }
}
