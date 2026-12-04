// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like Notepad++'s Project Panels): „Projekt 1–3“ are pages of the
//! sidebar, each with a workspace of its own – virtual folders with files,
//! independent of the folders on disk. A workspace is read from and written
//! to Notepad++'s .workspace XML (<NotepadPlus><Project name><Folder name>
//! <File name/>…; file names relative to the workspace file, as Notepad++
//! writes them). Add projects, virtual folders, files (the current document
//! or chosen ones) and whole folders of the file system; rename (only in the
//! project – the files on disk stay as they are), remove, drag rows onto a
//! folder to move them, drop files from the file manager; a double click
//! opens a file. Written only when the person saves (her file: the rule of
//! the person's configuration files, links of her own are followed).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;

#[derive(Clone, Debug, PartialEq)]
pub enum PNode {
    Project { name: String, children: Vec<PNode> },
    Folder { name: String, children: Vec<PNode> },
    File { path: PathBuf },
}

impl PNode {
    pub fn name(&self) -> String {
        match self {
            PNode::Project { name, .. } | PNode::Folder { name, .. } => name.clone(),
            PNode::File { path } => path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string()),
        }
    }
    pub fn children(&self) -> Option<&Vec<PNode>> {
        match self {
            PNode::Project { children, .. } | PNode::Folder { children, .. } => Some(children),
            PNode::File { .. } => None,
        }
    }
    fn children_mut(&mut self) -> Option<&mut Vec<PNode>> {
        match self {
            PNode::Project { children, .. } | PNode::Folder { children, .. } => Some(children),
            PNode::File { .. } => None,
        }
    }
}

/// At most this many entries in a workspace (and files taken from a folder).
pub const MAX_NODES: usize = 20_000;

/// Round 31 (12): how many file names of the workspace are no UTF-8.
pub fn count_not_utf8(v: &[PNode]) -> usize {
    v.iter()
        .map(|n| match n {
            PNode::File { path } => usize::from(path.to_str().is_none()),
            _ => n.children().map(|c| count_not_utf8(c)).unwrap_or(0),
        })
        .sum()
}

fn count(v: &[PNode]) -> usize {
    v.iter().map(|n| 1 + n.children().map(|c| count(c)).unwrap_or(0)).sum()
}

fn read_children(e: &crate::xmlmini::Element, base: &Path, budget: &mut usize) -> Vec<PNode> {
    let mut out = Vec::new();
    for c in &e.children {
        if *budget == 0 {
            break;
        }
        match c.name.as_str() {
            "Folder" => {
                *budget -= 1;
                let name = c.attr("name").unwrap_or("").to_string();
                out.push(PNode::Folder { name, children: read_children(c, base, budget) });
            }
            "File" => {
                let Some(n) = c.attr("name").filter(|n| !n.is_empty()) else { continue };
                *budget -= 1;
                // round 31 (12): a name that is no UTF-8 was written as a file:// address
                if let Some(uri) = n.strip_prefix("file://").map(|_| n) {
                    if let Ok((p, _)) = glib::filename_from_uri(uri) {
                        out.push(PNode::File { path: p });
                        continue;
                    }
                }
                // Notepad++ on Windows writes "\"
                let n = n.replace('\\', "/");
                let p = PathBuf::from(&n);
                out.push(PNode::File { path: if p.is_absolute() { p } else { base.join(p) } });
            }
            _ => {}
        }
    }
    out
}

/// A workspace from Notepad++'s XML (`base`: the folder of the workspace file).
pub fn parse(xml: &str, base: &Path) -> Result<Vec<PNode>, String> {
    let root = crate::xmlmini::parse(xml)?;
    if root.name != "NotepadPlus" {
        return Err(crate::i18n::t("Keine Notepad++-Arbeitsbereichsdatei (<NotepadPlus> fehlt)").into());
    }
    let mut budget = MAX_NODES;
    Ok(root
        .all("Project")
        .map(|p| {
            budget = budget.saturating_sub(1);
            PNode::Project { name: p.attr("name").unwrap_or("").to_string(), children: read_children(p, base, &mut budget) }
        })
        .collect())
}

fn write_children(v: &[PNode], base: &Path, depth: usize, out: &mut String) {
    let pad = "    ".repeat(depth);
    for n in v {
        match n {
            PNode::Folder { name, children } | PNode::Project { name, children } => {
                let tag = if matches!(n, PNode::Project { .. }) { "Project" } else { "Folder" };
                out.push_str(&format!("{pad}<{tag} name=\"{}\">\n", crate::xmlmini::escape(name)));
                write_children(children, base, depth + 1, out);
                out.push_str(&format!("{pad}</{tag}>\n"));
            }
            PNode::File { path } => {
                let shown = path.strip_prefix(base).map(|p| p.to_path_buf()).unwrap_or_else(|_| path.clone());
                // round 31 (Korrekturrunde L, 12): a name that is no UTF-8 can't
                // stand in the XML as it is – it is kept as a file:// address
                // (its bytes percent-coded; Kladde++ reads it back exactly)
                let text = match shown.to_str() {
                    Some(t) => t.to_string(),
                    None => glib::filename_to_uri(path, None).map(|u| u.to_string()).unwrap_or_else(|_| path.to_string_lossy().to_string()),
                };
                out.push_str(&format!("{pad}<File name=\"{}\" />\n", crate::xmlmini::escape(&text)));
            }
        }
    }
}

/// Notepad++'s XML of a workspace (file names relative to `base` where they lie below it).
pub fn to_xml(ws: &[PNode], base: &Path) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<NotepadPlus>\n");
    write_children(ws, base, 1, &mut out);
    out.push_str("</NotepadPlus>\n");
    out
}

/// The node at `path` (indices from the top).
pub fn node_at<'a>(ws: &'a [PNode], path: &[usize]) -> Option<&'a PNode> {
    let (first, rest) = path.split_first()?;
    let mut n = ws.get(*first)?;
    for i in rest {
        n = n.children()?.get(*i)?;
    }
    Some(n)
}

fn list_at<'a>(ws: &'a mut Vec<PNode>, path: &[usize]) -> Option<&'a mut Vec<PNode>> {
    let mut cur = ws;
    for i in path {
        cur = cur.get_mut(*i)?.children_mut()?;
    }
    Some(cur)
}

/// Adds `n` into the container at `path` (a file: into its folder; empty
/// path: a project at the top – anything else at the top goes into a new project).
pub fn add(ws: &mut Vec<PNode>, path: &[usize], n: PNode) -> bool {
    if count(ws) >= MAX_NODES {
        return false;
    }
    if path.is_empty() {
        if matches!(n, PNode::Project { .. }) {
            ws.push(n);
        } else {
            if ws.is_empty() {
                ws.push(PNode::Project { name: crate::i18n::t("Projekt").to_string(), children: Vec::new() });
            }
            if let Some(c) = ws.last_mut().and_then(|p| p.children_mut()) {
                c.push(n);
            }
        }
        return true;
    }
    // a file chosen: into the folder it is in
    let target: Vec<usize> = match node_at(ws, path) {
        Some(PNode::File { .. }) => path[..path.len() - 1].to_vec(),
        Some(_) => path.to_vec(),
        None => return false,
    };
    if matches!(n, PNode::Project { .. }) {
        ws.push(n);
        return true;
    }
    match list_at(ws, &target) {
        Some(l) => {
            l.push(n);
            true
        }
        None => false,
    }
}

/// Removes the node at `path`.
pub fn remove(ws: &mut Vec<PNode>, path: &[usize]) -> Option<PNode> {
    let (last, parent) = path.split_last()?;
    let l = list_at(ws, parent)?;
    (*last < l.len()).then(|| l.remove(*last))
}

/// Renames a project or folder (files keep their names on disk).
pub fn rename(ws: &mut [PNode], path: &[usize], new: &str) -> bool {
    let (first, rest) = match path.split_first() {
        Some(x) => x,
        None => return false,
    };
    let Some(mut n) = ws.get_mut(*first) else { return false };
    for i in rest {
        let Some(c) = n.children_mut().and_then(|c| c.get_mut(*i)) else { return false };
        n = c;
    }
    match n {
        PNode::Project { name, .. } | PNode::Folder { name, .. } => {
            *name = new.to_string();
            true
        }
        PNode::File { .. } => false,
    }
}

/// Moves the node at `from` into the container at `to` (not into itself).
pub fn move_into(ws: &mut Vec<PNode>, from: &[usize], to: &[usize]) -> bool {
    if to.starts_with(from) || from.is_empty() {
        return false;
    }
    if !matches!(node_at(ws, to), Some(PNode::Project { .. } | PNode::Folder { .. })) {
        return false;
    }
    if matches!(node_at(ws, from), Some(PNode::Project { .. })) {
        return false;
    }
    // the target path after taking `from` out
    let mut to2 = to.to_vec();
    if from.len() <= to.len() && to[..from.len() - 1] == from[..from.len() - 1] && to[from.len() - 1] > from[from.len() - 1] {
        to2[from.len() - 1] -= 1;
    }
    let Some(n) = remove(ws, from) else { return false };
    match list_at(ws, &to2) {
        Some(l) => {
            l.push(n);
            true
        }
        None => false,
    }
}

/// A folder of the file system as a virtual folder (its files and folders,
/// hidden ones left out; at most `MAX_NODES` entries, links to folders not followed).
pub fn from_dir(dir: &Path, budget: &mut usize) -> PNode {
    let mut children = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        if *budget == 0 {
            break;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(t) = e.file_type() else { continue };
        *budget -= 1;
        if t.is_dir() {
            children.push(from_dir(&e.path(), budget));
        } else if t.is_file() || t.is_symlink() {
            children.push(PNode::File { path: e.path() });
        }
    }
    PNode::Folder { name: dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), children }
}

// ---------------------------------------------------------------------------
// the pages
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Panel {
    pub ws: Vec<PNode>,
    pub file: Option<PathBuf>,
    pub dirty: bool,
}

thread_local! {
    static PANELS: RefCell<Vec<(Rc<RefCell<Panel>>, gtk::SingleSelection, gtk::Label)>> = const { RefCell::new(Vec::new()) };
}

/// (checks) the panel `i` (0–2).
#[allow(dead_code)]
pub fn panel(i: usize) -> Option<Rc<RefCell<Panel>>> {
    PANELS.with(|p| p.borrow().get(i).map(|x| x.0.clone()))
}

fn path_of(obj: &glib::Object) -> Option<Vec<usize>> {
    let o = match obj.downcast_ref::<gtk::TreeListRow>() {
        Some(r) => r.item()?,
        None => obj.clone(),
    };
    let b = o.downcast_ref::<glib::BoxedAnyObject>()?;
    let v = b.borrow::<Vec<usize>>().clone();
    Some(v)
}

/// The tree model of a panel (rows carry their path).
fn model(p: &Rc<RefCell<Panel>>) -> gio::ListModel {
    let root = gio::ListStore::new::<glib::BoxedAnyObject>();
    for i in 0..p.borrow().ws.len() {
        root.append(&glib::BoxedAnyObject::new(vec![i]));
    }
    let p2 = p.clone();
    gtk::TreeListModel::new(root, false, true, move |item| {
        let path = item.downcast_ref::<glib::BoxedAnyObject>()?.borrow::<Vec<usize>>().clone();
        let panel = p2.borrow();
        let n = node_at(&panel.ws, &path)?;
        let c = n.children()?;
        let s = gio::ListStore::new::<glib::BoxedAnyObject>();
        for i in 0..c.len() {
            let mut q = path.clone();
            q.push(i);
            s.append(&glib::BoxedAnyObject::new(q));
        }
        Some(s.upcast())
    })
    .upcast()
}

/// Shows the panel's tree again (after a change).
pub fn redraw(i: usize) {
    let Some((p, sel, title)) = PANELS.with(|x| x.borrow().get(i).cloned()) else { return };
    sel.set_model(Some(&model(&p)));
    let pb = p.borrow();
    let name = pb.file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| crate::i18n::t("(nicht gespeichert)").to_string());
    title.set_label(&format!("{}{name}", if pb.dirty { "• " } else { "" }));
}

fn changed(i: usize) {
    if let Some(p) = panel(i) {
        p.borrow_mut().dirty = true;
    }
    redraw(i);
}

thread_local! {
    /// per panel: the number of the latest load (an older one that ends later is dropped)
    static LOADS: std::cell::Cell<[u64; 3]> = const { std::cell::Cell::new([0; 3]) };
}

/// Loads a workspace file into panel `i`. Round 31 (Korrekturrunde L, 9):
/// reading and parsing (up to 8 MB) run in a worker thread – the window
/// never waits; an error is shown when it comes. Ok: the load has begun.
pub fn load(ed: &Rc<Editor>, i: usize, file: &Path) -> Result<(), String> {
    panel(i).ok_or("no panel")?;
    let n = LOADS.with(|l| {
        let mut v = l.get();
        v[i % 3] += 1;
        l.set(v);
        v[i % 3]
    });
    let (w, f) = (Rc::downgrade(ed), file.to_path_buf());
    glib::spawn_future_local(async move {
        let f2 = f.clone();
        let r = gio::spawn_blocking(move || -> Result<Vec<PNode>, String> {
            let (bytes, _) = crate::safeopen::read_regular(&f2, 8 * 1024 * 1024).map_err(|e| e.to_string())?;
            let base = f2.parent().map(Path::to_path_buf).unwrap_or_default();
            parse(&String::from_utf8_lossy(&bytes), &base)
        })
        .await
        .unwrap_or_else(|_| Err("thread".into()));
        let Some(ed) = w.upgrade() else { return };
        if LOADS.with(|l| l.get()[i % 3]) != n {
            return;
        }
        match r {
            Ok(ws) => {
                let Some(p) = panel(i) else { return };
                *p.borrow_mut() = Panel { ws, file: Some(f.clone()), dirty: false };
                ed.settings.borrow_mut().project_files[i] = f.display().to_string();
                redraw(i);
            }
            Err(e) => ed.show_error(crate::i18n::t("Arbeitsbereich nicht geöffnet"), &format!("{}\n\n{e}", f.display())),
        }
    });
    Ok(())
}

/// Round 31 (9): before the content of panel `i` goes (new, open): unsaved
/// changes are never dropped without a question – save (when it has a file),
/// drop, or stay. `then` runs when it may go on.
pub fn confirm_drop(ed: &Rc<Editor>, i: usize, then: impl FnOnce() + 'static) {
    let Some(p) = panel(i) else { return };
    if !p.borrow().dirty || p.borrow().ws.is_empty() {
        then();
        return;
    }
    let has_file = p.borrow().file.is_some();
    let mut answers = vec![("cancel", crate::i18n::t("_Abbrechen"), None), ("discard", crate::i18n::t("_Verwerfen"), Some(adw::ResponseAppearance::Destructive))];
    if has_file {
        answers.push(("save", crate::i18n::t("_Speichern"), Some(adw::ResponseAppearance::Suggested)));
    }
    let ed2 = ed.clone();
    ed.choose(
        crate::i18n::t("Arbeitsbereich nicht gespeichert"),
        &crate::tr!("Projektbereich {}: die Änderungen am Arbeitsbereich sind noch nicht gespeichert.", i + 1),
        &answers,
        move |r| match r.as_str() {
            "discard" => then(),
            "save" => match save(&ed2, i, None) {
                Ok(()) => then(),
                Err(e) => ed2.show_error(crate::i18n::t("Arbeitsbereich nicht gespeichert"), &e),
            },
            _ => {}
        },
    );
}

/// Round 31 (9): whether quitting has to ask about a project panel.
pub fn unsaved_panels() -> Vec<usize> {
    (0..3).filter(|i| panel(*i).is_some_and(|p| p.borrow().dirty && !p.borrow().ws.is_empty())).collect()
}

/// Round 31 (9): quitting with unsaved project panels – like Notepad++, a
/// workspace with a file is saved; one without a file is asked about (drop
/// it or stay). `then(true)`: the window may close.
pub fn confirm_quit(ed: &Rc<Editor>, then: impl FnOnce(bool) + 'static) {
    let mut ask = Vec::new();
    // Korrekturrunde M (N2): a file that can't be written asks too (it never
    // keeps the program from quitting)
    let mut failed: Vec<(usize, String)> = Vec::new();
    for i in unsaved_panels() {
        // (a run that writes nothing asks instead)
        let has_file = panel(i).is_some_and(|p| p.borrow().file.is_some()) && crate::fileio::fs_writes_blocked().is_none();
        if has_file {
            if let Err(e) = save(ed, i, None) {
                failed.push((i, e));
            }
        } else {
            ask.push(i);
        }
    }
    if ask.is_empty() && failed.is_empty() {
        then(true);
        return;
    }
    let mut lines: Vec<String> = failed.iter().map(|(i, e)| crate::tr!("Projektbereich {}: {}", i + 1, e)).collect();
    if !ask.is_empty() {
        let names: Vec<String> = ask.iter().map(|i| crate::tr!("Projektbereich {}", i + 1)).collect();
        lines.push(crate::tr!("{} hat Änderungen, aber noch keine Datei.", names.join(", ")));
    }
    let body = crate::tr!("{}\n\nBeim Beenden gehen die Änderungen verloren. „Speichern unter …“ speichert sie in eine andere Datei.", lines.join("\n"));
    let all: Vec<usize> = failed.iter().map(|(i, _)| *i).chain(ask.iter().copied()).collect();
    let first = all[0];
    let ed2 = ed.clone();
    ed.choose(
        crate::i18n::t("Arbeitsbereich nicht gespeichert"),
        &body,
        &[
            ("cancel", crate::i18n::t("_Abbrechen"), None),
            ("discard", crate::i18n::t("_Verwerfen und beenden"), Some(adw::ResponseAppearance::Destructive)),
            ("save-as", crate::i18n::t("_Speichern unter …"), Some(adw::ResponseAppearance::Suggested)),
        ],
        move |r| match r.as_str() {
            "discard" => {
                for i in all {
                    if let Some(p) = panel(i) {
                        p.borrow_mut().dirty = false;
                    }
                }
                then(true);
            }
            "save-as" => {
                // the first one into a new file – then the question again for the rest
                let dlg = gtk::FileDialog::builder().title(crate::i18n::t("Arbeitsbereich speichern")).initial_name(format!("projekt{}.workspace", first + 1)).modal(true).build();
                let ed3 = ed2.clone();
                let picked = move |path: Option<PathBuf>| match path {
                    Some(path) => {
                        if let Err(e) = save(&ed3, first, Some(path)) {
                            ed3.show_error(crate::i18n::t("Arbeitsbereich nicht gespeichert"), &e);
                            then(false);
                        } else {
                            confirm_quit(&ed3, then);
                        }
                    }
                    None => then(false),
                };
                // (checks: a file name instead of the file dialog)
                if let Some(p) = test_save_as_path() {
                    picked(Some(p));
                    return;
                }
                dlg.save(Some(&ed2.window), None::<&gio::Cancellable>, move |r| picked(r.ok().and_then(|f| f.path())));
            }
            _ => then(false),
        },
    );
}

/// (debug builds, checks) the file „Speichern unter …“ takes without a dialog.
fn test_save_as_path() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("KLADDE_TEST_SAVE_AS").map(PathBuf::from)
}

/// Saves panel `i` to its file (or `to`).
pub fn save(ed: &Rc<Editor>, i: usize, to: Option<PathBuf>) -> Result<(), String> {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.to_string());
    }
    let p = panel(i).ok_or("no panel")?;
    let file = to.or_else(|| p.borrow().file.clone()).ok_or_else(|| crate::i18n::t("Kein Dateiname").to_string())?;
    let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let xml = to_xml(&p.borrow().ws, &base);
    crate::textio::atomic_write_config(&file, xml.as_bytes(), false).map_err(|e| e.to_string())?;
    let odd = count_not_utf8(&p.borrow().ws);
    if odd > 0 {
        ed.toast(&crate::trn!(odd, "{odd} Dateiname ist kein UTF-8: als file://-Adresse gespeichert (Notepad++ kann ihn so nicht öffnen)", "{odd} Dateinamen sind kein UTF-8: als file://-Adresse gespeichert (Notepad++ kann sie so nicht öffnen)"));
    }
    {
        let mut pb = p.borrow_mut();
        pb.file = Some(file.clone());
        pb.dirty = false;
    }
    ed.settings.borrow_mut().project_files[i] = file.display().to_string();
    redraw(i);
    Ok(())
}

fn ask_name(ed: &Rc<Editor>, title: &str, initial: &str, then: impl Fn(String) + 'static) {
    let entry = gtk::Entry::builder().text(initial).activates_default(true).build();
    let d = adw::AlertDialog::builder().heading(title).extra_child(&entry).build();
    d.add_response("cancel", crate::i18n::t("_Abbrechen"));
    d.add_response("ok", crate::i18n::t("_OK"));
    d.set_default_response(Some("ok"));
    d.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    d.connect_response(None, move |_, r| {
        let n: String = entry.text().trim().chars().filter(|c| !c.is_control()).take(120).collect();
        if r == "ok" && !n.is_empty() {
            then(n);
        }
    });
    d.present(Some(&ed.window));
}

/// One page „Projekt N“.
pub fn build_page(ed: &Rc<Editor>, i: usize) -> gtk::Box {
    let p = Rc::new(RefCell::new(Panel::default()));
    let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).hexpand(true).css_classes(["caption", "dimmed"]).build();
    let factory = gtk::SignalListItemFactory::new();
    let pf = p.clone();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.append(&gtk::Image::new());
        row.append(&gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build());
        let exp = gtk::TreeExpander::new();
        exp.set_child(Some(&row));
        // dragging a row: its path; dropping onto a folder moves it there
        let drag = gtk::DragSource::new();
        let it = item.downgrade();
        drag.connect_prepare(move |_, _, _| {
            let path = it.upgrade()?.item().as_ref().and_then(path_of)?;
            let s = path.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("/");
            Some(gdk::ContentProvider::for_value(&format!("kladde-project:{i}:{s}").to_value()))
        });
        exp.add_controller(drag);
        let drop = gtk::DropTarget::new(String::static_type(), gdk::DragAction::MOVE | gdk::DragAction::COPY);
        let (it, p3) = (item.downgrade(), pf.clone());
        drop.connect_drop(move |_, v, _, _| {
            let Some(to) = it.upgrade().and_then(|x| x.item()).as_ref().and_then(path_of) else { return false };
            let Ok(s) = v.get::<String>() else { return false };
            let Some(rest) = s.strip_prefix(&format!("kladde-project:{i}:")) else { return false };
            let from: Vec<usize> = rest.split('/').filter_map(|x| x.parse().ok()).collect();
            let ok = move_into(&mut p3.borrow_mut().ws, &from, &to);
            if ok {
                glib::idle_add_local_once(move || changed(i));
            }
            ok
        });
        exp.add_controller(drop);
        item.set_child(Some(&exp));
    });
    let pb2 = p.clone();
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(exp) = item.child().and_downcast::<gtk::TreeExpander>() else { return };
        let obj = item.item();
        exp.set_list_row(obj.as_ref().and_then(|o| o.downcast_ref::<gtk::TreeListRow>()));
        let Some(path) = obj.as_ref().and_then(path_of) else { return };
        let panel = pb2.borrow();
        let Some(n) = node_at(&panel.ws, &path) else { return };
        let Some(row) = exp.child().and_downcast::<gtk::Box>() else { return };
        if let Some(img) = row.first_child().and_downcast::<gtk::Image>() {
            img.set_icon_name(Some(match n {
                PNode::Project { .. } => "view-grid-symbolic",
                PNode::Folder { .. } => "folder-symbolic",
                PNode::File { .. } => "text-x-generic-symbolic",
            }));
        }
        if let Some(l) = row.last_child().and_downcast::<gtk::Label>() {
            l.set_text(&n.name());
            if let PNode::File { path } = n {
                l.set_tooltip_text(Some(&path.display().to_string()));
            }
        }
    });
    let selection = gtk::SingleSelection::new(None::<gio::ListModel>);
    let list = gtk::ListView::builder().model(&selection).factory(&factory).css_classes(["navigation-sidebar"]).build();
    list.update_property(&[gtk::accessible::Property::Label(&crate::tr!("Projekt {}", i + 1))]);
    {
        let (w, p2) = (Rc::downgrade(ed), p.clone());
        list.connect_activate(move |lv, pos| {
            let (Some(ed), Some(m)) = (w.upgrade(), lv.model()) else { return };
            let Some(path) = m.item(pos).as_ref().and_then(path_of) else { return };
            let file = match node_at(&p2.borrow().ws, &path) {
                Some(PNode::File { path }) => Some(path.clone()),
                _ => None,
            };
            if let Some(f) = file {
                ed.open_path(&f);
            }
        });
    }
    // files dropped from the file manager
    {
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let (p2, sel) = (p.clone(), selection.clone());
        drop.connect_drop(move |_, v, _, _| {
            let Ok(files) = v.get::<gdk::FileList>() else { return false };
            let at = sel.selected_item().as_ref().and_then(path_of).unwrap_or_default();
            let mut budget = 2000;
            for f in files.files() {
                let Some(path) = f.path() else { continue };
                let n = if path.is_dir() { from_dir(&path, &mut budget) } else { PNode::File { path } };
                add(&mut p2.borrow_mut().ws, &at, n);
            }
            changed(i);
            true
        });
        list.add_controller(drop);
    }
    let sel_path = {
        let sel = selection.clone();
        move || sel.selected_item().as_ref().and_then(path_of).unwrap_or_default()
    };
    // the menu of the page
    let actions = gio::SimpleActionGroup::new();
    let add_action = |name: &str, f: Box<dyn Fn()>| {
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| f());
        actions.add_action(&a);
    };
    {
        let (w, p2) = (Rc::downgrade(ed), p.clone());
        add_action("new", Box::new(move || {
            if let Some(ed) = w.upgrade() {
                let (ed2, p3) = (ed.clone(), p2.clone());
                confirm_drop(&ed, i, move || {
                    *p3.borrow_mut() = Panel::default();
                    ed2.settings.borrow_mut().project_files[i] = String::new();
                    redraw(i);
                });
            }
        }));
    }
    {
        let w = Rc::downgrade(ed);
        add_action("open", Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let f = gtk::FileFilter::new();
            f.set_name(Some(crate::i18n::t("Arbeitsbereiche (*.workspace, *.xml)")));
            f.add_pattern("*.workspace");
            f.add_pattern("*.xml");
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&f);
            let dlg = gtk::FileDialog::builder().title(crate::i18n::t("Arbeitsbereich öffnen")).filters(&filters).modal(true).build();
            let ed2 = ed.clone();
            confirm_drop(&ed, i, move || {
                let ed3 = ed2.clone();
                dlg.open(Some(&ed2.window), None::<&gio::Cancellable>, move |r| {
                    if let Some(path) = r.ok().and_then(|f| f.path()) {
                        if let Err(e) = load(&ed3, i, &path) {
                            ed3.show_error(crate::i18n::t("Arbeitsbereich nicht geöffnet"), &e);
                        }
                    }
                });
            });
        }));
    }
    for (name, as_new) in [("save", false), ("save-as", true)] {
        let (w, p2) = (Rc::downgrade(ed), p.clone());
        add_action(name, Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            if !as_new && p2.borrow().file.is_some() {
                if let Err(e) = save(&ed, i, None) {
                    ed.show_error(crate::i18n::t("Arbeitsbereich nicht gespeichert"), &e);
                }
                return;
            }
            let dlg = gtk::FileDialog::builder().title(crate::i18n::t("Arbeitsbereich speichern")).initial_name(format!("projekt{}.workspace", i + 1)).modal(true).build();
            let ed2 = ed.clone();
            dlg.save(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
                if let Some(path) = r.ok().and_then(|f| f.path()) {
                    if let Err(e) = save(&ed2, i, Some(path)) {
                        ed2.show_error(crate::i18n::t("Arbeitsbereich nicht gespeichert"), &e);
                    }
                }
            });
        }));
    }
    {
        let (w, p2) = (Rc::downgrade(ed), p.clone());
        add_action("add-project", Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let p3 = p2.clone();
            ask_name(&ed, crate::i18n::t("Neues Projekt"), crate::i18n::t("Projekt"), move |n| {
                add(&mut p3.borrow_mut().ws, &[], PNode::Project { name: n, children: Vec::new() });
                changed(i);
            });
        }));
    }
    {
        let (w, p2, sp) = (Rc::downgrade(ed), p.clone(), sel_path.clone());
        add_action("add-folder", Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let (p3, at) = (p2.clone(), sp());
            ask_name(&ed, crate::i18n::t("Neuer Ordner (nur im Projekt)"), crate::i18n::t("Ordner"), move |n| {
                add(&mut p3.borrow_mut().ws, &at, PNode::Folder { name: n, children: Vec::new() });
                changed(i);
            });
        }));
    }
    {
        let (w, p2, sp) = (Rc::downgrade(ed), p.clone(), sel_path.clone());
        add_action("add-current", Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let Some(path) = ed.current().and_then(|d| d.file.borrow().as_ref().and_then(|f| f.path())) else {
                ed.toast(crate::i18n::t("Das Dokument hat noch keine Datei"));
                return;
            };
            add(&mut p2.borrow_mut().ws, &sp(), PNode::File { path });
            changed(i);
        }));
    }
    for (name, folder) in [("add-files", false), ("add-dir", true)] {
        let (w, p2, sp) = (Rc::downgrade(ed), p.clone(), sel_path.clone());
        add_action(name, Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let (p3, at) = (p2.clone(), sp());
            let dlg = gtk::FileDialog::builder().title(if folder { crate::i18n::t("Ordner hinzufügen") } else { crate::i18n::t("Dateien hinzufügen") }).modal(true).build();
            if folder {
                dlg.select_folder(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
                    if let Some(path) = r.ok().and_then(|f| f.path()) {
                        let mut budget = 5000;
                        add(&mut p3.borrow_mut().ws, &at, from_dir(&path, &mut budget));
                        changed(i);
                    }
                });
            } else {
                dlg.open_multiple(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
                    if let Ok(files) = r {
                        for f in (0..files.n_items()).filter_map(|k| files.item(k).and_downcast::<gio::File>()) {
                            if let Some(path) = f.path() {
                                add(&mut p3.borrow_mut().ws, &at, PNode::File { path });
                            }
                        }
                        changed(i);
                    }
                });
            }
        }));
    }
    {
        let (w, p2, sp) = (Rc::downgrade(ed), p.clone(), sel_path.clone());
        add_action("rename", Box::new(move || {
            let Some(ed) = w.upgrade() else { return };
            let at = sp();
            let cur = node_at(&p2.borrow().ws, &at).cloned();
            match cur {
                Some(PNode::File { .. }) | None => ed.toast(crate::i18n::t("Nur Projekte und Ordner lassen sich hier umbenennen (Dateien bleiben, wie sie sind)")),
                Some(n) => {
                    let p3 = p2.clone();
                    ask_name(&ed, crate::i18n::t("Umbenennen (nur im Projekt)"), &n.name(), move |new| {
                        rename(&mut p3.borrow_mut().ws, &at, &new);
                        changed(i);
                    });
                }
            }
        }));
    }
    {
        let (p2, sp) = (p.clone(), sel_path.clone());
        add_action("remove", Box::new(move || {
            let at = sp();
            if !at.is_empty() && remove(&mut p2.borrow_mut().ws, &at).is_some() {
                changed(i);
            }
        }));
    }
    let menu = gio::Menu::new();
    let s1 = gio::Menu::new();
    s1.append(Some(crate::i18n::t("Neuer Arbeitsbereich")), Some("project.new"));
    s1.append(Some(crate::i18n::t("Arbeitsbereich öffnen …")), Some("project.open"));
    s1.append(Some(crate::i18n::t("Speichern")), Some("project.save"));
    s1.append(Some(crate::i18n::t("Speichern unter …")), Some("project.save-as"));
    menu.append_section(None, &s1);
    let s2 = gio::Menu::new();
    s2.append(Some(crate::i18n::t("Projekt hinzufügen …")), Some("project.add-project"));
    s2.append(Some(crate::i18n::t("Ordner hinzufügen (nur im Projekt) …")), Some("project.add-folder"));
    s2.append(Some(crate::i18n::t("Aktuelles Dokument hinzufügen")), Some("project.add-current"));
    s2.append(Some(crate::i18n::t("Dateien hinzufügen …")), Some("project.add-files"));
    s2.append(Some(crate::i18n::t("Ordner des Dateisystems hinzufügen …")), Some("project.add-dir"));
    menu.append_section(None, &s2);
    let s3 = gio::Menu::new();
    s3.append(Some(crate::i18n::t("Umbenennen …")), Some("project.rename"));
    s3.append(Some(crate::i18n::t("Aus dem Projekt entfernen")), Some("project.remove"));
    menu.append_section(None, &s3);
    let button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).css_classes(["flat"]).tooltip_text(crate::i18n::t("Projekt-Menü")).build();
    button.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Projekt-Menü"))]);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    top.set_margin_start(12);
    top.set_margin_end(6);
    top.append(&title);
    top.append(&button);
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
    root.append(&top);
    root.append(&scroll);
    root.insert_action_group("project", Some(&actions));
    // right click: the same menu
    let pop = gtk::PopoverMenu::from_model(Some(&menu));
    pop.set_parent(&list);
    pop.set_has_arrow(false);
    let click = gtk::GestureClick::builder().button(3).build();
    let (pop2, sel2) = (pop.clone(), selection.clone());
    let lv = list.downgrade();
    click.connect_pressed(move |_, _, x, y| {
        // (the menu acts on the selected row)
        let _ = (&lv, &sel2);
        pop2.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop2.popup();
    });
    list.add_controller(click);
    PANELS.with(|x| {
        let mut v = x.borrow_mut();
        while v.len() < i {
            v.push((Rc::new(RefCell::new(Panel::default())), gtk::SingleSelection::new(None::<gio::ListModel>), gtk::Label::new(None)));
        }
        if v.len() == i {
            v.push((p.clone(), selection.clone(), title.clone()));
        } else {
            v[i] = (p.clone(), selection.clone(), title.clone());
        }
    });
    // the workspace of the last run
    let last = ed.settings.borrow().project_files[i].clone();
    if !last.is_empty() {
        let (w, f) = (Rc::downgrade(ed), PathBuf::from(last));
        glib::idle_add_local_once(move || {
            if let Some(ed) = w.upgrade() {
                let _ = load(&ed, i, &f);
            }
        });
    }
    redraw(i);
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_roundtrip_and_editing() {
        let base = Path::new("/home/x/proj");
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<NotepadPlus>\n  <Project name=\"Demo &amp; Test\">\n    <Folder name=\"src\">\n      <File name=\"src\\main.c\" />\n      <File name=\"/etc/hosts\" />\n    </Folder>\n    <File name=\"README.md\" />\n  </Project>\n</NotepadPlus>\n";
        let mut ws = parse(xml, base).unwrap();
        assert_eq!(ws.len(), 1);
        assert_eq!(node_at(&ws, &[0, 0, 0]), Some(&PNode::File { path: PathBuf::from("/home/x/proj/src/main.c") }));
        assert_eq!(node_at(&ws, &[0]).unwrap().name(), "Demo & Test");
        let out = to_xml(&ws, base);
        assert!(out.contains("<File name=\"src/main.c\" />") && out.contains("<File name=\"/etc/hosts\" />") && out.contains("name=\"Demo &amp; Test\""), "{out}");
        assert_eq!(parse(&out, base).unwrap(), ws);
        // editing: add a folder, move a file into it, rename, remove
        assert!(add(&mut ws, &[0], PNode::Folder { name: "neu".into(), children: vec![] }));
        assert!(move_into(&mut ws, &[0, 1], &[0, 2]));
        assert_eq!(node_at(&ws, &[0, 1, 0]).unwrap().name(), "README.md");
        assert!(!move_into(&mut ws, &[0, 0], &[0, 0, 0]));
        assert!(rename(&mut ws, &[0, 1], "Dokumente") && !rename(&mut ws, &[0, 1, 0], "x"));
        assert!(remove(&mut ws, &[0, 0]).is_some());
        assert_eq!(node_at(&ws, &[0, 0]).unwrap().name(), "Dokumente");
        assert!(parse("<x/>", base).is_err());
    }
}

/// (checks) what quitting asks about the project panels (round 31).
#[allow(dead_code)]
pub fn confirm_quit_for_checks(ed: &Rc<Editor>) {
    confirm_quit(ed, |_| {});
}
