// SPDX-License-Identifier: GPL-3.0-or-later
//! The folder sidebar as a workspace (like Notepad++ "Folder as Workspace"):
//! several root folders (kept in the session), a context menu – new file, new
//! folder, rename (inline), to the trash (with a question; NEVER deleted for
//! good), show in the file manager (portal), copy path/name, "In Dateien
//! suchen" here, refresh, remove the root –, hidden files on/off and a name
//! filter. The folders are watched (GtkDirectoryList), so changes by other
//! programs appear. Open tabs follow a rename (path updated, the text – also
//! unsaved – stays). No operation follows a symbolic link out of a root: such
//! links are not expanded, and every target is checked against the roots.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;

thread_local! {
    static ROOTS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
    static FILTER: RefCell<String> = const { RefCell::new(String::new()) };
    /// the filters of all folder lists (to apply a new filter / hidden switch)
    static FILTERS: RefCell<Vec<glib::WeakRef<gtk::CustomFilter>>> = const { RefCell::new(Vec::new()) };
    /// the name label of the row the context menu was opened for (inline rename)
    static MENU_LABEL: RefCell<Option<glib::WeakRef<gtk::EditableLabel>>> = const { RefCell::new(None) };
}

pub fn roots() -> Vec<PathBuf> {
    ROOTS.with(|r| r.borrow().clone())
}

/// The real path – for a path that doesn't exist (yet) its longest existing
/// part is resolved (links included) and the rest appended, so a new name
/// behind a link out of a root is outside too.
fn canon(p: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(p) {
        return c;
    }
    let mut rest = Vec::new();
    let mut cur = p.to_path_buf();
    while let Some(name) = cur.file_name().map(|n| n.to_os_string()) {
        rest.push(name);
        if !cur.pop() {
            break;
        }
        if let Ok(c) = std::fs::canonicalize(&cur) {
            return rest.iter().rev().fold(c, |acc, n| acc.join(n));
        }
    }
    p.to_path_buf()
}

/// Inside one of the roots (the folder resolved – links out of a root are outside).
pub fn inside_roots(p: &Path) -> bool {
    let c = canon(p);
    roots().iter().any(|r| c.starts_with(canon(r)))
}

/// A path whose last part is not followed (rename/trash act on the link itself):
/// its folder must be inside a root.
fn parent_inside(p: &Path) -> bool {
    p.parent().is_some_and(inside_roots) && p.file_name().is_some()
}

/// A name as given (round 21: never trimmed silently – see `check_name`).
pub fn valid_name(n: &str) -> Result<String, String> {
    let shown: String = n.chars().map(|c| if c.is_control() { '�' } else { c }).collect();
    if n.trim().is_empty() || n == "." || n == ".." || n.contains('/') {
        return Err(crate::tr!("„{shown}“ ist kein gültiger Name"));
    }
    if n.chars().any(|c| c.is_control()) {
        return Err(crate::tr!("„{shown}“ enthält Steuerzeichen (z. B. einen Zeilenumbruch) – solche Namen legt Kladde++ nicht an"));
    }
    // round 23: characters that turn the writing direction around ("rechnung<U+202E>fdp.exe"
    // looks like "rechnungexe.pdf")
    if n.chars().any(is_bidi_control) {
        let shown: String = n.chars().map(|c| if is_bidi_control(c) { '�' } else { c }).collect();
        return Err(crate::tr!("„{shown}“ enthält unsichtbare Steuerzeichen für die Schreibrichtung (� markiert sie) – solche Namen legt Kladde++ nicht an"));
    }
    if n.len() > 255 {
        return Err(crate::i18n::t("Der Name ist zu lang (höchstens 255 Bytes)").into());
    }
    Ok(n.to_string())
}

/// Round 23: the invisible characters that change the writing direction.
pub fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub enum NameError {
    /// not usable (the message)
    Invalid(String),
    /// spaces at the start or end: the name without them (ask first)
    Spaces(String),
}

/// Checks a typed name: invalid names are refused; spaces at the start or
/// end are not removed silently – the caller asks (round 21).
pub fn check_name(n: &str) -> Result<String, NameError> {
    valid_name(n).map_err(NameError::Invalid)?;
    if n.trim() != n {
        return Err(NameError::Spaces(n.trim().to_string()));
    }
    Ok(n.to_string())
}

/// Asks for names with spaces at the ends ("behalten" / "entfernen"), refuses
/// invalid ones; `then` gets the name to use.
pub fn with_checked_name(ed: &Rc<Editor>, raw: &str, then: impl FnOnce(&Rc<Editor>, String) + 'static) {
    match check_name(raw) {
        Ok(n) => then(ed, n),
        Err(NameError::Invalid(e)) => ed.show_error(crate::i18n::t("Ungültiger Name"), &e),
        Err(NameError::Spaces(trimmed)) => {
            let (raw, w) = (raw.to_string(), Rc::downgrade(ed));
            ed.choose(
                crate::i18n::t("Leerzeichen am Anfang oder Ende?"),
                &crate::tr!("Der Name „{raw}“ beginnt oder endet mit Leerzeichen. Solche Namen sind leicht zu übersehen."),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("keep", crate::i18n::t("Leerzeichen _behalten"), None), ("trim", crate::i18n::t("Leerzeichen _entfernen"), Some(adw::ResponseAppearance::Suggested))],
                move |r| {
                    let Some(ed) = w.upgrade() else { return };
                    match r.as_str() {
                        "keep" => then(&ed, raw),
                        "trim" => then(&ed, trimmed),
                        _ => {}
                    }
                },
            );
        }
    }
}

/// Renames without ever replacing an existing file (renameat2 with
/// RENAME_NOREPLACE; where the system has no such call: a hard link plus
/// removing the old name for files, a check right before for folders).
pub fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()> {
    // write-check(routine): renaming without replacing
    use std::os::unix::ffi::OsStrExt;
    let (Ok(a), Ok(b)) = (std::ffi::CString::new(from.as_os_str().as_bytes()), std::ffi::CString::new(to.as_os_str().as_bytes())) else {
        return Err(std::io::Error::other(crate::i18n::t("Nullzeichen im Pfad")));
    };
    // SAFETY: renameat2 with valid C strings
    let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_NOREPLACE) };
    if r == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    if !matches!(e.raw_os_error(), Some(libc::EINVAL) | Some(libc::ENOSYS) | Some(libc::EPERM)) {
        return Err(e);
    }
    let m = std::fs::symlink_metadata(from)?;
    if m.is_file() {
        std::fs::hard_link(from, to)?;
        return std::fs::remove_file(from);
    }
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    }
    std::fs::rename(from, to)
}

/// Where `p` lies inside `old` (a file: "" for the file itself), compared by
/// the real paths – a root reached through a link or the same file under
/// another path still match (round 21; before: compared as text).
pub fn relative_to(p: &Path, old: &Path) -> Option<PathBuf> {
    if p == old {
        return Some(PathBuf::new());
    }
    if let Ok(r) = p.strip_prefix(old) {
        return Some(r.to_path_buf());
    }
    use std::os::unix::fs::MetadataExt;
    if let (Ok(a), Ok(b)) = (std::fs::metadata(p), std::fs::metadata(old)) {
        if a.dev() == b.dev() && a.ino() == b.ino() {
            return Some(PathBuf::new());
        }
    }
    let (cp, co) = (canon(p), canon(old));
    if cp == co {
        return Some(PathBuf::new());
    }
    cp.strip_prefix(&co).ok().map(Path::to_path_buf)
}

/// Round 21: GtkDirectoryList (GTK 4.24) stops following a folder after a
/// burst of changes. Its own monitor counts the changes; after a burst (more
/// than 15 within a second) the list is read again once things are quiet.
fn watch_bursts(list: &gtk::DirectoryList, folder: &gio::File) {
    let Ok(mon) = folder.monitor_directory(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>) else { return };
    let wl = list.downgrade();
    let state: Rc<RefCell<(std::time::Instant, u32, Option<glib::SourceId>)>> = Rc::new(RefCell::new((std::time::Instant::now(), 0, None)));
    mon.connect_changed(move |_, _, _, _| {
        let mut st = state.borrow_mut();
        if st.0.elapsed() > std::time::Duration::from_secs(1) {
            st.0 = std::time::Instant::now();
            st.1 = 0;
        }
        st.1 += 1;
        if st.1 < 15 && st.2.is_none() {
            return;
        }
        if let Some(id) = st.2.take() {
            id.remove();
        }
        let (wl2, s2) = (wl.clone(), state.clone());
        st.2 = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            s2.borrow_mut().2 = None;
            if let Some(l) = wl2.upgrade() {
                // round 23: the open folders below are opened again after reading
                let ed = crate::fileio::the_editor();
                let open = ed.as_ref().map(|e| expanded_paths(e)).unwrap_or_default();
                let f = l.file();
                l.set_file(None::<&gio::File>);
                l.set_file(f.as_ref());
                BURST_RELOADS.with(|c| c.set(c.get() + 1));
                if let Some(ed) = ed {
                    restore_expanded(&ed, open);
                }
            }
        }));
    });
    // the monitor lives as long as the list
    // SAFETY: the key is only used with this type
    unsafe { list.set_data("kladde-burst-monitor", mon) };
}

thread_local! {
    /// (checks) how often a folder list was read again after a burst
    static BURST_RELOADS: Cell<u32> = const { Cell::new(0) };
}

pub fn burst_reloads() -> u32 {
    BURST_RELOADS.with(|c| c.get())
}

fn name_matches(name: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let (n, f) = (name.to_lowercase(), filter.to_lowercase());
    if f.contains(['*', '?']) {
        let re = format!("^{}$", regex::escape(&f).replace("\\*", ".*").replace("\\?", "."));
        return regex::Regex::new(&re).is_ok_and(|r| r.is_match(&n));
    }
    n.contains(&f)
}

fn dir_model(folder: &gio::File) -> gio::ListModel {
    let list = gtk::DirectoryList::new(
        Some("standard::name,standard::display-name,standard::type,standard::symbolic-icon,standard::is-hidden,standard::is-symlink"),
        Some(folder),
    );
    list.set_monitored(true);
    watch_bursts(&list, folder);
    let filter = gtk::CustomFilter::new(|o| {
        let Some(info) = o.downcast_ref::<gio::FileInfo>() else { return false };
        let hidden = info.is_hidden() || info.name().to_string_lossy().starts_with('.');
        if hidden && !HIDDEN.with(|h| h.get()) {
            return false;
        }
        if info.file_type() == gio::FileType::Directory {
            return true;
        }
        FILTER.with(|f| name_matches(&info.display_name(), &f.borrow()))
    });
    FILTERS.with(|f| {
        let mut f = f.borrow_mut();
        f.retain(|w| w.upgrade().is_some());
        f.push(filter.downgrade());
    });
    let filtered = gtk::FilterListModel::new(Some(list), Some(filter));
    let sorter = gtk::CustomSorter::new(|a, b| {
        let (Some(a), Some(b)) = (a.downcast_ref::<gio::FileInfo>(), b.downcast_ref::<gio::FileInfo>()) else {
            return gtk::Ordering::Equal;
        };
        let ad = a.file_type() == gio::FileType::Directory;
        let bd = b.file_type() == gio::FileType::Directory;
        if ad != bd {
            return if ad { gtk::Ordering::Smaller } else { gtk::Ordering::Larger };
        }
        a.display_name().to_lowercase().cmp(&b.display_name().to_lowercase()).into()
    });
    gtk::SortListModel::new(Some(filtered), Some(sorter)).upcast()
}

fn tree_model(ed: &Editor) -> Option<gtk::TreeListModel> {
    ed.folder_view.model().and_downcast::<gtk::SingleSelection>().and_then(|s| s.model()).and_downcast::<gtk::TreeListModel>()
}

/// Round 23: the folders that are open in the sidebar now.
pub fn expanded_paths(ed: &Editor) -> Vec<PathBuf> {
    let Some(t) = tree_model(ed) else { return Vec::new() };
    (0..t.n_items())
        .filter_map(|i| t.row(i))
        .filter(|r| r.is_expanded())
        .filter_map(|r| r.item().and_downcast::<gio::FileInfo>().and_then(|i| file_of(&i)).and_then(|f| f.path()))
        .collect()
}

/// Round 23: opens these folders again as soon as their rows are there (the
/// folder lists are read in the background; deeper ones appear after their
/// parent was opened). Gives up after 5 s.
pub fn restore_expanded(ed: &Rc<Editor>, want: Vec<PathBuf>) {
    let Some(t) = tree_model(ed) else { return };
    if want.is_empty() {
        return;
    }
    let want: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(want));
    let pass = {
        let (want, tw) = (want.clone(), t.downgrade());
        move || {
            let Some(t) = tw.upgrade() else { return };
            let mut i = 0;
            while i < t.n_items() {
                if let Some(r) = t.row(i) {
                    let p = r.item().and_downcast::<gio::FileInfo>().and_then(|x| file_of(&x)).and_then(|f| f.path());
                    if let Some(p) = p {
                        let hit = want.borrow().iter().position(|w| *w == p);
                        if let Some(k) = hit {
                            if !r.is_expanded() {
                                r.set_expanded(true);
                            }
                            want.borrow_mut().remove(k);
                        }
                    }
                }
                i += 1;
            }
        }
    };
    let pass = Rc::new(pass);
    let p2 = pass.clone();
    let handler = t.connect_items_changed(move |_, _, _, added| {
        if added > 0 {
            let p3 = p2.clone();
            glib::idle_add_local_once(move || p3());
        }
    });
    pass();
    let (tw, h) = (t.downgrade(), Rc::new(RefCell::new(Some(handler))));
    let h2 = h.clone();
    let want2 = want.clone();
    let stop = move || {
        if let (Some(t), Some(id)) = (tw.upgrade(), h2.borrow_mut().take()) {
            t.disconnect(id);
        }
    };
    let stop = Rc::new(stop);
    // stop when everything is open again, at the latest after 5 s
    let s2 = stop.clone();
    let ticks = std::cell::Cell::new(0u32);
    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        ticks.set(ticks.get() + 1);
        if want2.borrow().is_empty() || ticks.get() >= 25 {
            s2();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    glib::timeout_add_local_once(std::time::Duration::from_secs(5), move || stop());
}

fn file_of(info: &gio::FileInfo) -> Option<gio::File> {
    info.attribute_object("standard::file").and_downcast::<gio::File>()
}

/// The folder tree of all roots.
pub fn rebuild(ed: &Rc<Editor>) {
    let store = gio::ListStore::new::<gio::FileInfo>();
    for r in roots() {
        let info = gio::FileInfo::new();
        let f = gio::File::for_path(&r);
        info.set_name(&r);
        info.set_display_name(&r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| r.display().to_string()));
        info.set_file_type(gio::FileType::Directory);
        info.set_attribute_object("standard::file", &f);
        info.set_attribute_boolean("kladde::root", true);
        store.append(&info);
    }
    let tree = gtk::TreeListModel::new(store, false, false, |item| {
        let info = item.downcast_ref::<gio::FileInfo>()?;
        if info.file_type() != gio::FileType::Directory {
            return None;
        }
        let file = file_of(info)?;
        // a link to a folder outside the roots is not opened
        if info.boolean("standard::is-symlink") && !file.path().is_some_and(|p| inside_roots(&p)) {
            return None;
        }
        Some(dir_model(&file))
    });
    let factory = gtk::SignalListItemFactory::new();
    let wed = Rc::downgrade(ed);
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let img = gtk::Image::new();
        let label = gtk::EditableLabel::builder().editable(false).hexpand(true).build();
        b.append(&img);
        b.append(&label);
        let exp = gtk::TreeExpander::new();
        exp.set_child(Some(&b));
        item.set_child(Some(&exp));
        // right click: the context menu of this entry
        let click = gtk::GestureClick::builder().button(3).build();
        let (bx, lb) = (b.clone(), label.clone());
        click.connect_pressed(move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            let path = bx.widget_name().to_string();
            if path.is_empty() {
                return;
            }
            MENU_LABEL.with(|m| *m.borrow_mut() = Some(lb.downgrade()));
            let root = bx.has_css_class("kladde-root");
            let dir = bx.has_css_class("kladde-dir");
            let menu = context_menu(&path, dir, root);
            let pop = gtk::PopoverMenu::from_model(Some(&menu));
            pop.set_parent(&bx);
            pop.set_has_arrow(false);
            pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            pop.connect_closed(|p| {
                let p = p.clone();
                glib::idle_add_local_once(move || p.unparent());
            });
            pop.popup();
        });
        b.add_controller(click);
        // inline rename: the new name when editing ends
        let (bx, wed) = (b.clone(), wed.clone());
        // round 21: the path of the row when editing BEGAN (the row may show
        // another file by the time editing ends)
        let started: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        label.connect_editing_notify(move |l| {
            if l.is_editing() {
                *started.borrow_mut() = Some(PathBuf::from(bx.widget_name().as_str()));
                return;
            }
            l.set_editable(false);
            let Some(old) = started.borrow_mut().take() else { return };
            let new_name = l.text().to_string();
            let old_name = old.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if old_name == new_name {
                return;
            }
            let Some(ed) = wed.upgrade() else { return };
            l.set_text(&old_name);
            with_checked_name(&ed, &new_name, move |ed, n| {
                if let Err(e) = rename(ed, &old, &n) {
                    ed.show_error(crate::i18n::t("Nicht umbenannt"), &e);
                }
            });
        });
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(row) = item.item().and_downcast::<gtk::TreeListRow>() else { return };
        let Some(exp) = item.child().and_downcast::<gtk::TreeExpander>() else { return };
        exp.set_list_row(Some(&row));
        let Some(info) = row.item().and_downcast::<gio::FileInfo>() else { return };
        let Some(b) = exp.child().and_downcast::<gtk::Box>() else { return };
        let Some(img) = b.first_child().and_downcast::<gtk::Image>() else { return };
        let Some(label) = b.last_child().and_downcast::<gtk::EditableLabel>() else { return };
        label.set_text(&info.display_name());
        let path = file_of(&info).and_then(|f| f.path()).map(|p| p.display().to_string()).unwrap_or_default();
        b.set_widget_name(&path);
        let root = info.boolean("kladde::root");
        let dir = info.file_type() == gio::FileType::Directory;
        for (c, on) in [("kladde-root", root), ("kladde-dir", dir)] {
            if on {
                b.add_css_class(c);
            } else {
                b.remove_css_class(c);
            }
        }
        if root {
            img.set_icon_name(Some("folder-open-symbolic"));
            b.set_tooltip_text(Some(&path));
        } else if info.boolean("standard::is-symlink") {
            img.set_icon_name(Some(if dir { "folder-remote-symbolic" } else { "emblem-symbolic-link-symbolic" }));
            b.set_tooltip_text(Some(crate::i18n::t("Verknüpfung")));
        } else if dir {
            img.set_icon_name(Some("folder-symbolic"));
            b.set_tooltip_text(None);
        } else {
            match info.symbolic_icon() {
                Some(icon) => img.set_from_gicon(&icon),
                None => img.set_icon_name(Some("text-x-generic-symbolic")),
            }
            b.set_tooltip_text(None);
        }
    });
    let sel = gtk::SingleSelection::new(Some(tree));
    sel.set_autoselect(false);
    sel.set_can_unselect(true);
    ed.folder_view.set_factory(Some(&factory));
    ed.folder_view.set_model(Some(&sel));
    let n = roots().len();
    ed.folder_stack.set_visible_child_name(if n == 0 { "empty" } else { "tree" });
    ed.folder_title.set_label(match n {
        0 => crate::i18n::t("Ordner").to_string(),
        1 => roots()[0].file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
        n => crate::trn!(n, "Arbeitsbereich ({n} Ordner)", "Arbeitsbereich ({n} Ordner)"),
    }
    .as_str());
    ed.folder_title.set_tooltip_text(Some(&roots().iter().map(|r| r.display().to_string()).collect::<Vec<_>>().join("\n")));
}

fn context_menu(path: &str, dir: bool, root: bool) -> gio::Menu {
    let m = gio::Menu::new();
    let item = |label: &str, action: &str| {
        let i = gio::MenuItem::new(Some(label), None);
        i.set_action_and_target_value(Some(action), Some(&path.to_variant()));
        i
    };
    let a = gio::Menu::new();
    if !dir {
        a.append_item(&item(crate::i18n::t("Öffnen"), "win.ws-open"));
    }
    a.append_item(&item(crate::i18n::t("Neue Datei …"), "win.ws-new-file"));
    a.append_item(&item(crate::i18n::t("Neuer Ordner …"), "win.ws-new-folder"));
    m.append_section(None, &a);
    let b = gio::Menu::new();
    if !root {
        b.append_item(&item(crate::i18n::t("Umbenennen"), "win.ws-rename"));
        b.append_item(&item(crate::i18n::t("In den Papierkorb …"), "win.ws-trash"));
    }
    b.append_item(&item(crate::i18n::t("Im Dateimanager zeigen"), "win.ws-show"));
    b.append_item(&item(crate::i18n::t("Pfad kopieren"), "win.ws-copy-path"));
    b.append_item(&item(crate::i18n::t("Namen kopieren"), "win.ws-copy-name"));
    m.append_section(None, &b);
    let c = gio::Menu::new();
    if dir {
        c.append_item(&item(crate::i18n::t("In Dateien suchen …"), "win.ws-find"));
    }
    c.append_item(&item(crate::i18n::t("Aktualisieren"), "win.ws-refresh"));
    if root {
        c.append_item(&item(crate::i18n::t("Aus dem Arbeitsbereich entfernen"), "win.ws-remove-root"));
    }
    m.append_section(None, &c);
    m
}

/// Adds a root folder (from "Ordner öffnen", the command line, the session).
pub fn add_root(ed: &Rc<Editor>, folder: &Path) {
    let added = ROOTS.with(|r| {
        let mut r = r.borrow_mut();
        if r.iter().any(|x| canon(x) == canon(folder)) {
            false
        } else {
            r.push(folder.to_path_buf());
            true
        }
    });
    if added {
        *ed.folder.borrow_mut() = roots().first().map(gio::File::for_path);
        rebuild(ed);
    }
}

pub fn remove_root(ed: &Rc<Editor>, folder: &Path) {
    ROOTS.with(|r| r.borrow_mut().retain(|x| canon(x) != canon(folder)));
    *ed.folder.borrow_mut() = roots().first().map(gio::File::for_path);
    rebuild(ed);
}

pub fn set_hidden(on: bool) {
    HIDDEN.with(|h| h.set(on));
    refilter();
}

pub fn set_filter(text: &str) {
    FILTER.with(|f| *f.borrow_mut() = text.trim().to_string());
    refilter();
}

fn refilter() {
    FILTERS.with(|f| {
        for w in f.borrow().iter() {
            if let Some(f) = w.upgrade() {
                f.changed(gtk::FilterChange::Different);
            }
        }
    });
}

/// Rename (inside a root only); open tabs follow.
pub fn rename(ed: &Rc<Editor>, old: &Path, new_name: &str) -> Result<PathBuf, String> {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    let name = valid_name(new_name)?;
    if !parent_inside(old) {
        return Err(crate::i18n::t("Nur innerhalb der Ordner des Arbeitsbereichs").into());
    }
    let new = old.with_file_name(&name);
    if new == old {
        return Ok(new);
    }
    // a different case only ("a.txt" → "A.txt") on a case-insensitive file system is the same file
    let same_file = {
        use std::os::unix::fs::MetadataExt;
        matches!((std::fs::symlink_metadata(old), std::fs::symlink_metadata(&new)), (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino())
    };
    if !same_file && std::fs::symlink_metadata(&new).is_ok() {
        return Err(crate::tr!("„{name}“ gibt es dort schon"));
    }
    // which tabs move – found BEFORE the rename (afterwards the old path is gone)
    let moving = tabs_below(ed, old);
    if same_file {
        std::fs::rename(old, &new).map_err(|e| e.to_string())?;
    } else {
        rename_noreplace(old, &new).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { crate::tr!("„{name}“ gibt es dort schon") } else { e.to_string() })?;
    }
    follow_tabs(ed, moving, &new);
    Ok(new)
}

/// The open tabs inside `old` (a file or folder) with their place in it.
pub fn tabs_below(ed: &Rc<Editor>, old: &Path) -> Vec<(Rc<crate::document::Document>, PathBuf)> {
    ed.docs_in_tab_order().into_iter().filter_map(|d| d.path().and_then(|p| relative_to(&p, old)).map(|r| (d, r))).collect()
}

/// The tabs found by `tabs_below` get their new path – their text, also
/// unsaved, stays; their file is watched at the new place (round 21).
pub fn follow_tabs(ed: &Rc<Editor>, moving: Vec<(Rc<crate::document::Document>, PathBuf)>, new: &Path) {
    for (d, rel) in moving {
        let np = if rel.as_os_str().is_empty() { new.to_path_buf() } else { new.join(rel) };
        let modified = d.is_modified();
        let id = d.file_id.get();
        d.set_file(Some(gio::File::for_path(&np)));
        d.file_id.set(id);
        d.buffer.set_modified(modified);
        ed.update_tab(&d);
        ed.refresh_editorconfig(&d);
        ed.watch(&d);
    }
    ed.update_title();
    ed.schedule_session_save();
}

pub fn new_file(ed: &Rc<Editor>, dir: &Path, name: &str) -> Result<PathBuf, String> {

    // write-path(new): a new, empty file the person named – create_new, nothing existing is overwritten
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    let name = valid_name(name)?;
    if !inside_roots(dir) {
        return Err(crate::i18n::t("Nur innerhalb der Ordner des Arbeitsbereichs").into());
    }
    let p = dir.join(&name);
    std::fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|e| format!("{name}: {e}"))?;
    ed.open_path(&p);
    Ok(p)
}

pub fn new_folder(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    let name = valid_name(name)?;
    if !inside_roots(dir) {
        return Err(crate::i18n::t("Nur innerhalb der Ordner des Arbeitsbereichs").into());
    }
    let p = dir.join(&name);
    std::fs::create_dir(&p).map_err(|e| format!("{name}: {e}"))?;
    Ok(p)
}

/// To the trash – never deleted for good (no trash: an error, nothing happens).
pub fn trash(path: &Path) -> Result<(), String> {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    if !parent_inside(path) && !crate::workspace::roots().is_empty() {
        return Err(crate::i18n::t("Nur innerhalb der Ordner des Arbeitsbereichs").into());
    }
    gio::File::for_path(path)
        .trash(None::<&gio::Cancellable>)
        .map_err(|e| crate::tr!("Nicht in den Papierkorb verschoben (es wird nie endgültig gelöscht): {}", e.message()))
}

/// The file manager with the entry selected (portal / FileManager1).
pub fn show_in_file_manager(ed: &Editor, path: &Path) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    let w = ed.window.downgrade();
    launcher.open_containing_folder(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        if let (Err(e), Some(win)) = (r, w.upgrade()) {
            let _ = win;
            eprintln!("kladde: file manager not opened: {e}");
        }
    });
}

fn ask_name(ed: &Rc<Editor>, heading: &str, initial: &str, then: impl Fn(&Rc<Editor>, String) + 'static) {
    let entry = adw::EntryRow::builder().title(crate::i18n::t("Name")).text(initial).build();
    let g = adw::PreferencesGroup::new();
    g.add(&entry);
    let dl = adw::AlertDialog::new(Some(heading), None);
    dl.set_extra_child(Some(&g));
    dl.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("ok", crate::i18n::t("An_legen"))]);
    dl.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dl.set_default_response(Some("ok"));
    dl.set_close_response("cancel");
    let w = Rc::downgrade(ed);
    dl.connect_response(Some("ok"), move |_, _| {
        if let Some(ed) = w.upgrade() {
            then(&ed, entry.text().to_string());
        }
    });
    dl.present(Some(&ed.window));
    // the entry takes the focus
    let e2 = g.clone();
    glib::idle_add_local_once(move || {
        e2.grab_focus();
    });
}

/// The folder of a path: itself for folders, else its parent.
fn folder_of(p: &Path) -> PathBuf {
    if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

pub fn install(ed: &Rc<Editor>) {
    let act = |name: &str, f: fn(&Rc<Editor>, PathBuf)| {
        let a = gio::SimpleAction::new(name, Some(glib::VariantTy::STRING));
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, v| {
            let (Some(ed), Some(p)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
            f(&ed, PathBuf::from(p));
        });
        ed.actions.add_action(&a);
    };
    act("ws-open", |ed, p| ed.open_path(&p));
    act("ws-new-file", |ed, p| {
        let dir = folder_of(&p);
        ask_name(ed, crate::i18n::t("Neue Datei"), crate::i18n::t("neu.txt"), move |ed, n| {
            let dir = dir.clone();
            with_checked_name(ed, &n, move |ed, n| {
                if let Err(e) = new_file(ed, &dir, &n) {
                    ed.show_error(crate::i18n::t("Datei nicht angelegt"), &e);
                }
            });
        });
    });
    act("ws-new-folder", |ed, p| {
        let dir = folder_of(&p);
        ask_name(ed, crate::i18n::t("Neuer Ordner"), crate::i18n::t("Neuer Ordner"), move |ed, n| {
            let dir = dir.clone();
            with_checked_name(ed, &n, move |ed, n| {
                if let Err(e) = new_folder(&dir, &n) {
                    ed.show_error(crate::i18n::t("Ordner nicht angelegt"), &e);
                }
            });
        });
    });
    act("ws-rename", |_, _| {
        // inline: the row's name becomes editable
        if let Some(l) = MENU_LABEL.with(|m| m.borrow().as_ref().and_then(|w| w.upgrade())) {
            l.set_editable(true);
            l.start_editing();
        }
    });
    act("ws-trash", |ed, p| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let open: Vec<String> = ed.docs_in_tab_order().iter().filter(|d| d.path().is_some_and(|x| x == p || x.starts_with(&p))).map(|d| d.title()).collect();
        let w = Rc::downgrade(ed);
        let p2 = p.clone();
        ed.choose(
            &crate::tr!("„{name}“ in den Papierkorb verschieben?"),
            &crate::tr!(
                "{}\n\nSie lässt sich aus dem Papierkorb zurückholen – Kladde++ löscht nie endgültig.{}",
                p.display(),
                if open.is_empty() { String::new() } else { crate::tr!("\n\nOffene Tabs bleiben offen (mit ihrem Text): {}", open.join(", ")) }
            ),
            &[("cancel", crate::i18n::t("_Abbrechen"), None), ("trash", crate::i18n::t("In den _Papierkorb"), Some(adw::ResponseAppearance::Destructive))],
            move |r| {
                if let (Some(ed), "trash") = (w.upgrade(), r.as_str()) {
                    match trash(&p2) {
                        Ok(()) => ed.toast(&crate::tr!("„{name}“ ist im Papierkorb")),
                        Err(e) => ed.show_error(crate::i18n::t("Nicht verschoben"), &e),
                    }
                }
            },
        );
    });
    act("ws-show", |ed, p| show_in_file_manager(ed, &p));
    act("ws-copy-path", |ed, p| {
        crate::cliphist::copy_text(&ed.window, &p.display().to_string());
        ed.toast(crate::i18n::t("Pfad kopiert"));
    });
    act("ws-copy-name", |ed, p| {
        ed.window.clipboard().set_text(&p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        ed.toast(crate::i18n::t("Name kopiert"));
    });
    act("ws-find", |ed, p| ed.files_dialog_in(false, Some(folder_of(&p))));
    act("ws-refresh", |ed, _| rebuild(ed));
    act("ws-remove-root", |ed, p| remove_root(ed, &p));
    // switches of the sidebar
    let hidden = gio::SimpleAction::new_stateful("ws-hidden", None, &false.to_variant());
    hidden.connect_change_state(|a, v| {
        if let Some(on) = v.and_then(|v| v.get::<bool>()) {
            a.set_state(&on.to_variant());
            set_hidden(on);
        }
    });
    ed.actions.add_action(&hidden);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_filters() {
        assert!(valid_name("a/b").is_err() && valid_name("..").is_err() && valid_name(" ").is_err());
        // round 21: never trimmed silently (check_name asks)
        assert_eq!(valid_name(" neu.txt ").as_deref(), Ok(" neu.txt "));
        assert!(valid_name("a\nb").is_err());
        assert!(name_matches("Main.rs", "main") && name_matches("main.rs", "*.rs") && !name_matches("main.rs", "*.py"));
        assert!(name_matches("x", ""));
    }
}

