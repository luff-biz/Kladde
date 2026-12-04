// SPDX-License-Identifier: GPL-3.0-or-later
//! The tab context menu like Notepad++ (round 19): save, save as, rename the
//! file on disk (asks), move it to the trash (asks, closes the tab – never
//! deleted for good), reload, read-only, copy path/name/folder, show in the
//! file manager, move/clone to the other view, tab colour (5 colours like
//! Notepad++ 8.x, kept in the session), pin, close variants, reopen.
//! "In neuem Fenster öffnen" is left out: Kladde++ has one window with two views.
//! The same functions serve the document list (docpanel.rs).

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::document::Document;
use crate::editor::Editor;

/// The five tab colours (Notepad++ 8.x: yellow, green, blue, orange, pink) – GNOME palette.
pub const COLOURS: [(&str, &str); 5] = [("Gelb", "#e5a50a"), ("Grün", "#2ec27e"), ("Blau", "#3584e4"), ("Orange", "#ff7800"), ("Rosa", "#c061cb")];

/// The icon of a tab: its colour as a dot; with a lock (read-only) or an eye
/// (monitored) as a white mark inside.
pub fn colour_icon(colour: u8, mark: Option<&str>) -> Option<gio::Icon> {
    let (_, hex) = COLOURS.get((colour as usize).checked_sub(1)?)?;
    let inner = match mark {
        Some("lock") => "<rect x='5' y='7' width='6' height='5' rx='1' fill='white'/><path d='M6 7V5.5a2 2 0 0 1 4 0V7' stroke='white' fill='none' stroke-width='1.2'/>",
        Some("eye") => "<circle cx='8' cy='8' r='2.2' fill='white'/>",
        _ => "",
    };
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><circle cx='8' cy='8' r='7' fill='{hex}'/>{inner}</svg>");
    Some(gio::BytesIcon::new(&glib::Bytes::from_owned(svg.into_bytes())).upcast())
}

/// The document the tab menu was opened for.
fn menu_doc(ed: &Editor) -> Option<Rc<Document>> {
    let page = ed.menu_page.borrow().clone();
    page.and_then(|p| ed.doc_for_page(&p)).or_else(|| ed.current())
}

pub fn set_colour(ed: &Rc<Editor>, d: &Rc<Document>, c: u8) {
    d.tab_colour.set(c.min(COLOURS.len() as u8));
    ed.update_tab(d);
    ed.schedule_session_save();
}

/// "Umbenennen": the file on disk gets a new name (asks first); the tab keeps
/// its text (also unsaved changes) and follows.
pub fn rename_dialog(ed: &Rc<Editor>, d: &Rc<Document>) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let Some(path) = d.path() else {
        ed.toast(crate::i18n::t("Das Dokument hat noch keine Datei – „Speichern unter …“"));
        return;
    };
    let old_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let entry = adw::EntryRow::builder().title(crate::i18n::t("Neuer Name")).text(old_name.as_str()).build();
    let g = adw::PreferencesGroup::new();
    g.add(&entry);
    let dl = adw::AlertDialog::new(
        Some(crate::i18n::t("Datei umbenennen?")),
        Some(&crate::tr!("„{old_name}“ wird auf der Platte umbenannt (im selben Ordner). Der Tab behält seinen Inhalt{}.", if d.is_modified() { crate::i18n::t(" mit den ungespeicherten Änderungen") } else { "" })),
    );
    dl.set_extra_child(Some(&g));
    dl.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("rename", crate::i18n::t("_Umbenennen"))]);
    dl.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dl.set_default_response(Some("rename"));
    dl.set_close_response("cancel");
    let (w, d2) = (Rc::downgrade(ed), d.clone());
    dl.connect_response(Some("rename"), move |_, _| {
        let Some(ed) = w.upgrade() else { return };
        let d3 = d2.clone();
        crate::workspace::with_checked_name(&ed, &entry.text(), move |ed, n| {
            if let Err(e) = rename(ed, &d3, &n) {
                ed.show_error(crate::i18n::t("Nicht umbenannt"), &e);
            }
        });
    });
    dl.present(Some(&ed.window));
}

pub fn rename(ed: &Rc<Editor>, d: &Rc<Document>, new_name: &str) -> Result<std::path::PathBuf, String> {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    let path = d.path().ok_or(crate::i18n::t("Keine Datei"))?;
    let name = crate::workspace::valid_name(new_name)?;
    let new = path.with_file_name(&name);
    if new == path {
        return Ok(new);
    }
    // never over an existing file (round 21: atomic, also against a file that appears meanwhile)
    let moving = crate::workspace::tabs_below(ed, &path);
    crate::workspace::rename_noreplace(&path, &new).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { crate::tr!("„{name}“ gibt es dort schon") } else { e.to_string() })?;
    crate::workspace::follow_tabs(ed, moving, &new);
    Ok(new)
}

/// "In den Papierkorb": asks, moves the file to the trash, closes the tab.
pub fn trash_dialog(ed: &Rc<Editor>, d: &Rc<Document>) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let Some(path) = d.path() else {
        ed.toast(crate::i18n::t("Das Dokument hat keine Datei"));
        return;
    };
    let w = Rc::downgrade(ed);
    let d2 = d.clone();
    ed.choose(
        &crate::tr!("„{}“ in den Papierkorb verschieben?", d.title()),
        &crate::tr!(
            "{}\n\nDie Datei lässt sich aus dem Papierkorb zurückholen – Kladde++ löscht nie endgültig. Der Tab wird geschlossen{}.",
            path.display(),
            if d.is_modified() { crate::i18n::t("; seine ungespeicherten Änderungen bleiben über „Zuletzt geschlossenen Tab öffnen“ (Strg+Umschalt+T) erreichbar") } else { "" }
        ),
        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("trash", crate::i18n::t("In den _Papierkorb"), Some(adw::ResponseAppearance::Destructive))],
        move |r| {
            let (Some(ed), "trash") = (w.upgrade(), r.as_str()) else { return };
            match gio::File::for_path(&path).trash(None::<&gio::Cancellable>) {
                Ok(()) => {
                    // round 21: the text (also unsaved) stays for "Zuletzt geschlossenen Tab öffnen"
                    d2.missing.set(true);
                    // (issue #13: a file the person trashed here is no "deleted outside")
                    d2.trashed.set(true);
                    d2.buffer.set_modified(false);
                    ed.close_doc(&d2);
                    ed.toast(crate::i18n::t("In den Papierkorb verschoben"));
                }
                Err(e) => ed.show_error(crate::i18n::t("Nicht verschoben"), &crate::tr!("{} (es wird nie endgültig gelöscht)", e.message())),
            }
        },
    );
}

pub fn install(ed: &Rc<Editor>) {
    let act = |name: &str, f: fn(&Rc<Editor>, &Rc<Document>)| {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, _| {
            if let Some(ed) = w.upgrade() {
                if let Some(d) = menu_doc(&ed) {
                    f(&ed, &d);
                }
            }
        });
        ed.actions.add_action(&a);
    };
    act("tab-save", |ed, d| {
        if d.file.borrow().is_some() {
            ed.save_doc(d, |_| {});
        } else {
            ed.save_doc_as(d, |_| {});
        }
    });
    act("tab-save-as", |ed, d| ed.save_doc_as(d, |_| {}));
    act("tab-rename", rename_dialog);
    act("tab-trash", trash_dialog);
    act("tab-show-in-file-manager", |ed, d| match d.path() {
        Some(p) => crate::workspace::show_in_file_manager(ed, &p),
        None => ed.toast(crate::i18n::t("Das Dokument hat keine Datei")),
    });
    let a = gio::SimpleAction::new("tab-colour", Some(glib::VariantTy::INT32));
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, v| {
        let (Some(ed), Some(c)) = (w.upgrade(), v.and_then(|v| v.get::<i32>())) else { return };
        if let Some(d) = menu_doc(&ed) {
            set_colour(&ed, &d, c.clamp(0, 5) as u8);
        }
    });
    ed.actions.add_action(&a);
}

/// The tab menu (complete, like Notepad++).
pub fn menu() -> gio::Menu {
    let m = gio::Menu::new();
    let sec = |items: &[(&str, &str)]| {
        let s = gio::Menu::new();
        for (l, a) in items {
            s.append(Some(&crate::i18n::t_owned(l)), Some(a));
        }
        s
    };
    m.append_section(None, &sec(&[(crate::i18n::t("Speichern"), "win.tab-save"), (crate::i18n::t("Speichern unter …"), "win.tab-save-as"), (crate::i18n::t("Umbenennen …"), "win.tab-rename"), (crate::i18n::t("In den Papierkorb …"), "win.tab-trash")]));
    m.append_section(None, &sec(&[(crate::i18n::t("Neu laden"), "win.tab-reload"), (crate::i18n::t("Schreibschutz ein/aus"), "win.tab-toggle-readonly"), (crate::i18n::t("Im Browser öffnen"), "win.tab-open-browser")]));
    m.append_section(
        None,
        &sec(&[
            ("Dateipfad kopieren", "win.tab-copy-path"),
            ("Dateinamen kopieren", "win.tab-copy-filename"),
            (crate::i18n::t("Verzeichnis kopieren"), "win.tab-copy-directory"),
            ("Im Dateimanager zeigen", "win.tab-show-in-file-manager"),
        ]),
    );
    m.append_section(None, &sec(&[(crate::i18n::t("In andere Ansicht verschieben"), "win.tab-move-to-other-view"), (crate::i18n::t("In andere Ansicht klonen"), "win.tab-clone-view")]));
    let colours = gio::Menu::new();
    for (i, (name, _)) in COLOURS.iter().enumerate() {
        let item = gio::MenuItem::new(Some(crate::i18n::t(name)), None);
        item.set_action_and_target_value(Some("win.tab-colour"), Some(&((i + 1) as i32).to_variant()));
        colours.append_item(&item);
    }
    let none = gio::MenuItem::new(Some(crate::i18n::t("Keine Farbe")), None);
    none.set_action_and_target_value(Some("win.tab-colour"), Some(&0i32.to_variant()));
    colours.append_item(&none);
    let c = gio::Menu::new();
    c.append_submenu(Some(crate::i18n::t("Tab-Farbe")), &colours);
    c.append(Some(crate::i18n::t("Anheften/Lösen")), Some("win.pin-tab"));
    m.append_section(None, &c);
    m.append_section(
        None,
        &sec(&[
            (crate::i18n::t("Schließen"), "win.tab-close"),
            (crate::i18n::t("Andere schließen"), "win.tab-close-others"),
            (crate::i18n::t("Links schließen"), "win.close-left"),
            (crate::i18n::t("Rechts schließen"), "win.close-right"),
            (crate::i18n::t("Unveränderte schließen"), "win.close-unchanged"),
        ]),
    );
    m.append_section(None, &sec(&[(crate::i18n::t("Zuletzt geschlossenen Tab öffnen"), "win.reopen-closed")]));
    m
}
