// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket F: the everyday commands of Notepad++ that were missing – "Bei
//! Auswahl" (open file, containing folder, internet search), "Kopie speichern
//! unter …", "Alle zuletzt geöffneten öffnen", the shipped macro "Leerraum am
//! Zeilenende entfernen und speichern", rename/trash in the file menu,
//! "Auswahl beginnen/beenden" (also as a column), "Letzte Mehrfachauswahl
//! zurücknehmen", spaces → tabs (all), indent/outdent, switching to tab 1–9.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::actions::{act, with_doc};
use crate::editor::Editor;

thread_local! {
    /// "Auswahl beginnen/beenden": (document id, start mark, as a column)
    static BEGIN: RefCell<Option<(u32, gtk::TextMark, bool)>> = const { RefCell::new(None) };
}

/// "Auswahl beginnen/beenden": the first call remembers the cursor, the second
/// selects from there to the cursor – as a rectangle with `column`.
pub fn begin_end_select(ed: &Rc<Editor>, column: bool) {
    let Some(d) = ed.current() else { return };
    let buf = &d.buffer;
    let cur = crate::selection::cursor(&d);
    let begun = BEGIN.with(|b| b.borrow_mut().take()).filter(|(id, m, _)| *id == d.id && !m.is_deleted());
    let Some((_, mark, col)) = begun else {
        let m = buf.create_mark(None, &cur, true);
        BEGIN.with(|b| *b.borrow_mut() = Some((d.id, m, column)));
        ed.toast(if column { crate::i18n::t("Spaltenauswahl beginnt hier – noch einmal zum Beenden") } else { crate::i18n::t("Auswahl beginnt hier – noch einmal zum Beenden") });
        return;
    };
    let start = buf.iter_at_mark(&mark);
    buf.delete_mark(&mark);
    if !(col || column) {
        buf.select_range(&start, &cur);
        return;
    }
    // a rectangle between the two positions (their visual columns)
    let v = d.active_view();
    crate::multicursor::select_rect_between(&v, &d, &start, &cur);
}

/// "Letzte Mehrfachauswahl zurücknehmen": the selection added last goes.
pub fn undo_last_multi(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let v = d.active_view();
    let (mut list, primary) = crate::multicursor::ranges(&v, &d);
    if list.len() < 2 {
        ed.toast(crate::i18n::t("Keine weitere Auswahl zum Zurücknehmen"));
        return;
    }
    list.remove(primary.min(list.len() - 1));
    let p = primary.saturating_sub(1).min(list.len() - 1);
    crate::multicursor::set_ranges(&v, &d, list, p);
}

/// "Kopie speichern unter …": the text is written to another file; the tab
/// keeps its own file and its "changed" state.
pub fn save_copy_as(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let base = if d.file.borrow().is_some() { d.title() } else { format!("{}.txt", d.untitled) };
    let name = crate::tr!("Kopie – {base}");
    let dialog = gtk::FileDialog::builder().title(crate::i18n::t("Kopie speichern unter")).modal(true).initial_name(name.as_str()).build();
    if let Some(dir) = crate::prefs24::dialog_folder(ed) {
        dialog.set_initial_folder(Some(&dir));
    }
    let ed2 = ed.clone();
    dialog.save(Some(&ed.window), None::<&gio::Cancellable>, move |res| {
        let Ok(f) = res else { return };
        crate::prefs24::note_dialog_folder(&ed2, &f);
        write_copy(&ed2, &d, &f);
    });
}

/// Writes the text of `d` to `f` (atomically, the tab stays as it is). Round
/// 26: the tab's own file as target is a normal save (backup, the checks of
/// saving, the tab's "changed" state) – never a copy behind its back.
pub fn write_copy(ed: &Rc<Editor>, d: &Rc<crate::document::Document>, f: &gio::File) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let own = d.file.borrow().as_ref().is_some_and(|mine| crate::fileio::same_file(mine, f));
    if own {
        ed.toast(crate::i18n::t("Das Ziel ist die Datei dieses Tabs – sie wird normal gespeichert"));
        ed.save_doc(d, |_| {});
        return;
    }
    let bytes = match d.disk_bytes() {
        Ok(b) => b,
        Err(e) => {
            ed.show_error(crate::i18n::t("Kopie nicht gespeichert"), &e.to_string());
            return;
        }
    };
    let (ed2, f2) = (ed.clone(), f.clone());
    glib::spawn_future_local(async move {
        // issue #11: the one safe write of saving (a link stays, its target gets
        // the copy; never a half-written or empty file)
        let real = match crate::fileio::resolve_symlink_async(&f2).await {
            Ok(r) => r,
            Err(e) => {
                ed2.show_error(crate::i18n::t("Kopie nicht gespeichert"), &e);
                return;
            }
        };
        match crate::fileio::write_bytes(&real, bytes).await {
            Ok(()) => ed2.toast(&crate::tr!("Kopie gespeichert: {}", f2.parse_name())),
            Err(f) => ed2.show_error(crate::i18n::t("Kopie nicht gespeichert"), &f.text(&f2.parse_name())),
        }
    });
}

/// "Alle zuletzt geöffneten öffnen" (those that exist; files already open are only shown).
pub fn open_all_recent(ed: &Rc<Editor>) {
    let list = ed.settings.borrow().recent.clone();
    let mut n = 0;
    for p in list.iter().take(30) {
        let path = std::path::Path::new(p);
        if path.is_file() {
            ed.open_file(gio::File::for_path(path), |_| {});
            n += 1;
        }
    }
    if n == 0 {
        ed.toast(crate::i18n::t("Keine zuletzt geöffneten Dateien vorhanden"));
    }
}

/// The shipped macro "Leerraum am Zeilenende entfernen und speichern".
pub fn trim_and_save(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    // the whole document, not only a selection
    let c = crate::selection::cursor(&d);
    d.buffer.place_cursor(&c);
    crate::textops::trim_trailing(&d);
    if d.file.borrow().is_some() {
        ed.save_doc(&d, |_| {});
    } else {
        ed.save_doc_as(&d, |_| {});
    }
}

/// Indent / outdent the selected lines (like Tab / Shift+Tab).
fn indent(ed: &Rc<Editor>, more: bool) {
    with_doc(ed, |d| {
        let v = d.active_view();
        let (mut s, mut e) = crate::selection::primary_iters(d);
        let _ = d.edit(crate::macro_rec::Origin::Command, |_| {
            if more {
                v.indent_lines(&mut s, &mut e);
            } else {
                v.unindent_lines(&mut s, &mut e);
            }
        });
    });
}

/// Tab 1–9 of the active view (9: the last one, like in browsers and Notepad++).
pub fn goto_tab(ed: &Rc<Editor>, n: u32) {
    let tv = if ed.active_pane.get() == 1 && ed.tab_view2.n_pages() > 0 { ed.tab_view2.clone() } else { ed.tab_view.clone() };
    let count = tv.n_pages();
    if count == 0 {
        return;
    }
    let i = if n >= 9 { count - 1 } else { (n as i32 - 1).min(count - 1) };
    let page = tv.nth_page(i);
    tv.set_selected_page(&page);
}

pub fn install(ed: &Rc<Editor>) {
    act(ed, "open-selected-file", crate::links::open_selected_file);
    act(ed, "open-containing-folder", crate::links::open_containing_folder);
    act(ed, "search-internet", crate::links::search_internet);
    act(ed, "save-copy-as", save_copy_as);
    act(ed, "open-all-recent", open_all_recent);
    act(ed, "macro-trim-save", trim_and_save);
    act(ed, "rename-file", |ed| {
        if let Some(d) = ed.current() {
            if d.file.borrow().is_some() {
                crate::tabmenu::rename_dialog(ed, &d);
            } else {
                ed.toast(crate::i18n::t("Das Dokument hat keine Datei"));
            }
        }
    });
    act(ed, "trash-file", |ed| {
        if let Some(d) = ed.current() {
            if d.file.borrow().is_some() {
                crate::tabmenu::trash_dialog(ed, &d);
            } else {
                ed.toast(crate::i18n::t("Das Dokument hat keine Datei"));
            }
        }
    });
    act(ed, "begin-end-select", |ed| begin_end_select(ed, false));
    act(ed, "begin-end-select-column", |ed| begin_end_select(ed, true));
    act(ed, "undo-last-multi", undo_last_multi);
    act(ed, "spaces-to-tabs-all", |ed| {
        let w = ed.current().map(|d| d.view.tab_width()).unwrap_or(4);
        with_doc(ed, move |d| crate::textops::spaces_to_tabs_all(d, w));
    });
    act(ed, "indent", |ed| indent(ed, true));
    act(ed, "unindent", |ed| indent(ed, false));
    for n in 1..=9u32 {
        let name: &'static str = ["tab-1", "tab-2", "tab-3", "tab-4", "tab-5", "tab-6", "tab-7", "tab-8", "tab-9"][n as usize - 1];
        act(ed, name, move |ed| goto_tab(ed, n));
    }
    let _ = adw::ResponseAppearance::Suggested;
}
