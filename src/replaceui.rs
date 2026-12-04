// SPDX-License-Identifier: GPL-3.0-or-later
//! The window part of "In Dateien ersetzen": the preview (every file and
//! every change, each can be switched off), the progress while writing with
//! "Abbrechen", the result in the results panel, and "Letztes Ersetzen in
//! Dateien rückgängig machen". The safe work happens in `replacefiles`.
//! Not reachable through MCP.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::document::Document;
use crate::editor::Editor;
use crate::findui::Target;
use crate::macro_rec::Origin;
use crate::replacefiles::{self, Plan, Report, What};
use crate::searchcore::{self, FolderOptions, Hit, Query};

/// Changes shown per file in the preview (the others are replaced with the file).
const ROWS_PER_FILE: usize = 300;

/// The open preview (also for the checks).
struct Preview {
    plan: Rc<RefCell<Plan>>,
    /// tabs planned from their text: change counter at that time
    edits: HashMap<PathBuf, (Rc<Document>, u64)>,
    dialog: adw::Dialog,
    replace: gtk::Button,
    progress: gtk::ProgressBar,
    cancel: Arc<AtomicBool>,
    list: gtk::ListView,
}

thread_local! {
    static OPEN: RefCell<Option<Rc<Preview>>> = const { RefCell::new(None) };
    /// the last result (checks)
    static LAST: RefCell<Option<Report>> = const { RefCell::new(None) };
}

/// (checks) the plan of the open preview
pub fn preview_plan() -> Option<Plan> {
    OPEN.with(|o| o.borrow().as_ref().map(|p| p.plan.borrow().clone()))
}
/// (checks) switch one change (or with `change` None the whole file) off/on
pub fn preview_select(label: &str, change: Option<usize>, on: bool) {
    OPEN.with(|o| {
        if let Some(p) = o.borrow().as_ref() {
            let mut plan = p.plan.borrow_mut();
            if let Some(f) = plan.files.iter_mut().find(|f| f.label == label) {
                match change {
                    Some(i) => {
                        if let Some(c) = f.changes.get_mut(i) {
                            c.selected = on;
                        }
                    }
                    None => f.selected = on,
                }
            }
        }
    });
}
/// (checks) press "Ersetzen"
pub fn preview_replace(ed: &Rc<Editor>) {
    if let Some(p) = OPEN.with(|o| o.borrow().clone()) {
        run_replace(ed, &p);
    }
}
/// (checks) the last result
pub fn last_report() -> Option<Report> {
    LAST.with(|l| l.borrow().clone())
}

fn canon(p: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// "Ersetzen …" of the dialog: plans in a worker thread and shows the preview.
pub fn preview(ed: &Rc<Editor>, root: PathBuf, q: Query, replacement: String, opts: FolderOptions) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let pattern = match searchcore::build_regex(&q) {
        Ok(p) => p,
        Err(e) => {
            ed.show_error(crate::i18n::t("Ersetzen nicht möglich"), &e);
            return;
        }
    };
    if q.mode == searchcore::Mode::Extended && searchcore::unescape_search(&replacement).contains('\0') || replacement.contains('\0') {
        ed.show_error(crate::i18n::t("Ersetzen nicht möglich"), crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden."));
        return;
    }
    ed.remember_search(&q.text);
    let what = What { pattern, mode: q.mode, replacement };
    // files open in Kladde++: planned from their tab
    let mut open = HashMap::new();
    let mut edits = HashMap::new();
    for d in ed.docs_in_tab_order() {
        if d.temp.get() {
            continue;
        }
        if let Some(p) = d.path() {
            let c = canon(&p);
            open.insert(c.clone(), (d.text(), d.eol.get()));
            edits.insert(c, (d.clone(), d.edits.get()));
        }
    }
    // ---- the dialog (filled when the plan is there)
    let status = gtk::Label::builder().label(crate::tr!("Suche „{}“ in {} …", q.text, root.display())).xalign(0.0).wrap(true).build();
    status.add_css_class("dim-label");
    // round 22: a clear warning when the replacement takes final line breaks away
    let eol_warn = gtk::Label::builder().xalign(0.0).wrap(true).selectable(true).visible(false).build();
    eol_warn.add_css_class("warning");
    eol_warn.add_css_class("heading");
    let spinner = adw::Spinner::new();
    let pv_slot: Rc<RefCell<Option<Rc<Preview>>>> = Rc::new(RefCell::new(None));
    let list = new_list(&pv_slot);
    list.set_visible(false);
    let list_scroller = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    list_scroller.add_css_class("card");
    let progress = gtk::ProgressBar::builder().show_text(true).visible(false).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    for w in [status.upcast_ref::<gtk::Widget>(), eol_warn.upcast_ref(), spinner.upcast_ref(), progress.upcast_ref(), list_scroller.upcast_ref()] {
        content.append(w);
    }
    let cancel_btn = gtk::Button::builder().label(crate::i18n::t("Abbrechen")).build();
    let replace = gtk::Button::builder().label(crate::i18n::t("Ersetzen")).css_classes(["destructive-action"]).sensitive(false).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&cancel_btn);
    header.pack_end(&replace);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&content));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Vorschau: In Dateien ersetzen")).content_width(760).content_height(640).child(&tv).build();
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = Rc::new(RefCell::new(Plan::default()));
    let pv = Rc::new(Preview { plan: plan.clone(), edits, dialog: dialog.clone(), replace: replace.clone(), progress: progress.clone(), cancel: cancel.clone(), list: list.clone() });
    OPEN.with(|o| *o.borrow_mut() = Some(pv.clone()));
    *pv_slot.borrow_mut() = Some(pv.clone());
    let c2 = cancel.clone();
    cancel_btn.connect_clicked(move |_| {
        c2.store(true, Ordering::SeqCst);
    });
    let d2 = dialog.clone();
    let c3 = cancel.clone();
    dialog.connect_closed(move |_| {
        c3.store(true, Ordering::SeqCst);
        OPEN.with(|o| {
            if o.borrow().as_ref().is_some_and(|p| p.dialog == d2) {
                *o.borrow_mut() = None;
            }
        });
    });
    let (w, pv2) = (Rc::downgrade(ed), pv.clone());
    replace.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            run_replace(&ed, &pv2);
        }
    });
    {
        let dl = dialog.clone();
        cancel_btn.connect_clicked(move |_| {
            // before writing: closes; while writing: stops after the current file
            if !dl.is_sensitive() {
                return;
            }
            dl.close();
        });
    }
    dialog.present(Some(&ed.window));

    // ---- plan in a worker thread
    let (tx, rx) = async_channel::bounded(1);
    let (root2, c4) = (root.clone(), cancel.clone());
    std::thread::spawn(move || {
        let r = replacefiles::plan(&root2, &what, &opts, &open, &c4);
        let _ = tx.send_blocking(r);
    });
    let w = Rc::downgrade(ed);
    glib::spawn_future_local(async move {
        let Ok(r) = rx.recv().await else { return };
        let Some(ed) = w.upgrade() else { return };
        spinner.set_visible(false);
        let p = match r {
            Ok(p) => p,
            Err(e) => {
                dialog.close();
                ed.show_error(crate::i18n::t("Ersetzen nicht möglich"), &e);
                return;
            }
        };
        if p.cancelled {
            return;
        }
        let total = p.total();
        let mut text = crate::tr!(
            "{hits} {in_files} – nichts ist geschrieben. Abgewählte Treffer und Dateien bleiben, wie sie sind.",
            hits = crate::trn!(total, "{} Treffer", "{} Treffer", total),
            in_files = crate::trn!(p.files_searched, "in {} von {} Datei", "in {} von {} Dateien", p.files.len(), p.files_searched)
        );
        if p.limit_reached {
            text.push_str(&crate::trn!(replacefiles::MAX_CHANGES, " Nach {} Treffer beendet.", " Nach {} Treffern beendet.", replacefiles::MAX_CHANGES));
        }
        if !p.skipped.is_empty() {
            text.push_str(&crate::tr!(" {} übersprungen (unten).", p.skipped.len()));
        }
        status.set_label(&text);
        if p.lose_final_eol > 0 {
            let n = p.lose_final_eol;
            let msg = crate::trn!(
                n,
                "Achtung: {n} Datei verliert ihren letzten Zeilenumbruch – „\\s“ passt auch auf Zeilenumbrüche. Nur Leerzeichen und Tabs am Zeilenende entfernt das Muster [ \\t]+$",
                "Achtung: {n} Dateien verlieren ihren letzten Zeilenumbruch – „\\s“ passt auch auf Zeilenumbrüche. Nur Leerzeichen und Tabs am Zeilenende entfernt das Muster [ \\t]+$"
            );
            eol_warn.set_label(&msg);
            eol_warn.set_visible(true);
        }
        *plan.borrow_mut() = p;
        fill(&list, &pv);
        update_button(&pv);
    });
}

/// One line of the preview list (round 20: a virtualised GtkListView – only
/// the visible rows exist; a file's changes are made when it is opened).
#[derive(Clone, Copy, Debug)]
enum Item {
    File(usize),
    Change(usize, usize),
    /// a file's changes after `ROWS_PER_FILE` (replaced with the file)
    More(usize),
    Skipped,
    SkippedFile(usize),
}

fn item_of(o: &glib::Object) -> Option<Item> {
    let o = o.downcast_ref::<gtk::TreeListRow>().and_then(|r| r.item()).unwrap_or_else(|| o.clone());
    o.downcast_ref::<glib::BoxedAnyObject>().map(|b| *b.borrow::<Item>())
}

fn boxed(items: impl IntoIterator<Item = Item>) -> gio::ListStore {
    let s = gio::ListStore::new::<glib::BoxedAnyObject>();
    let v: Vec<glib::BoxedAnyObject> = items.into_iter().map(glib::BoxedAnyObject::new).collect();
    s.splice(0, 0, &v);
    s
}

/// The list widget of the preview; its model is set by `fill`.
fn new_list(pv: &Rc<RefCell<Option<Rc<Preview>>>>) -> gtk::ListView {
    let factory = gtk::SignalListItemFactory::new();
    let pvs = pv.clone();
    factory.connect_setup(move |_, li| {
        let Some(li) = li.downcast_ref::<gtk::ListItem>() else { return };
        let check = gtk::CheckButton::builder().valign(gtk::Align::Center).build();
        let title = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let sub = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["dim-label", "caption"]).build();
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.append(&title);
        texts.append(&sub);
        texts.set_hexpand(true);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_margin_top(6);
        row.set_margin_bottom(6);
        row.set_margin_end(6);
        row.append(&check);
        row.append(&texts);
        let ex = gtk::TreeExpander::builder().child(&row).build();
        li.set_child(Some(&ex));
        let (pvs, li2) = (pvs.clone(), li.clone());
        check.connect_toggled(move |c| {
            let Some(pv) = pvs.borrow().clone() else { return };
            let Some(item) = li2.item().and_then(|o| item_of(&o)) else { return };
            // (binding a row sets the button to the plan's value: nothing to do then)
            let now = {
                let Ok(plan) = pv.plan.try_borrow() else { return };
                match item {
                    Item::File(fi) => plan.files.get(fi).map(|f| f.selected),
                    Item::Change(fi, ci) => plan.files.get(fi).and_then(|f| f.changes.get(ci)).map(|ch| ch.selected),
                    _ => None,
                }
            };
            if now.is_none() || now == Some(c.is_active()) {
                return;
            }
            {
                let Ok(mut plan) = pv.plan.try_borrow_mut() else { return };
                match item {
                    Item::File(fi) => {
                        if let Some(f) = plan.files.get_mut(fi) {
                            f.selected = c.is_active();
                        }
                    }
                    Item::Change(fi, ci) => {
                        if let Some(ch) = plan.files.get_mut(fi).and_then(|f| f.changes.get_mut(ci)) {
                            ch.selected = c.is_active();
                        }
                    }
                    _ => {}
                }
            }
            update_button(&pv);
        });
    });
    let pvs = pv.clone();
    factory.connect_bind(move |_, li| {
        let Some(li) = li.downcast_ref::<gtk::ListItem>() else { return };
        let (Some(ex), Some(obj)) = (li.child().and_downcast::<gtk::TreeExpander>(), li.item()) else { return };
        ex.set_list_row(obj.downcast_ref::<gtk::TreeListRow>());
        let Some(row) = ex.child() else { return };
        let Some(check) = row.first_child().and_downcast::<gtk::CheckButton>() else { return };
        let Some(texts) = check.next_sibling() else { return };
        let (Some(title), Some(sub)) = (texts.first_child().and_downcast::<gtk::Label>(), texts.last_child().and_downcast::<gtk::Label>()) else { return };
        let Some(pv) = pvs.borrow().clone() else { return };
        let Some(item) = item_of(&obj) else { return };
        let plan = pv.plan.borrow();
        let (t, s, active, mono) = match item {
            Item::File(fi) => {
                let Some(f) = plan.files.get(fi) else { return };
                let s = if f.in_editor() {
                    crate::trn!(f.changes.len(), "{} Treffer · offen in Kladde++: wird im Tab ersetzt (ein Rückgängig-Schritt, nicht gespeichert)", "{} Treffer · offen in Kladde++: wird im Tab ersetzt (ein Rückgängig-Schritt, nicht gespeichert)", f.changes.len())
                } else {
                    crate::trn!(f.changes.len(), "{} Treffer · {}{} · {}", "{} Treffer · {}{} · {}", f.changes.len(), f.enc.label(), if f.bom { crate::i18n::t(" mit BOM") } else { "" }, f.eol.short())
                };
                (f.label.clone(), s, Some(f.selected), false)
            }
            Item::Change(fi, ci) => {
                let Some(c) = plan.files.get(fi).and_then(|f| f.changes.get(ci)) else { return };
                (crate::tr!("Zeile {}: {}", c.line + 1, c.before), format!("→ {}", c.after), Some(c.selected), true)
            }
            Item::More(fi) => {
                let n = plan.files.get(fi).map_or(0, |f| f.changes.len().saturating_sub(ROWS_PER_FILE));
                (crate::tr!("… und {n} weitere"), crate::i18n::t("werden mit der Datei ersetzt").into(), None, false)
            }
            Item::Skipped => (crate::tr!("Übersprungen ({})", plan.skipped.len()), crate::i18n::t("Diese Dateien werden nicht geändert").into(), None, false),
            Item::SkippedFile(i) => {
                let Some((p, why)) = plan.skipped.get(i) else { return };
                (p.strip_prefix(&plan.root).map(|x| x.display().to_string()).unwrap_or_else(|_| p.display().to_string()), why.clone(), None, false)
            }
        };
        drop(plan);
        title.set_label(&t);
        title.set_tooltip_text(Some(&t));
        sub.set_label(&s);
        for l in [&title, &sub] {
            if mono {
                l.add_css_class("monospace");
            } else {
                l.remove_css_class("monospace");
            }
        }
        check.set_visible(active.is_some());
        if let Some(a) = active {
            check.set_active(a);
            check.set_tooltip_text(Some(if matches!(item, Item::File(_)) { "Diese Datei ersetzen" } else { "Diesen Treffer ersetzen" }));
        }
    });
    let lv = gtk::ListView::builder().factory(&factory).single_click_activate(false).css_classes(["navigation-sidebar"]).build();
    lv.set_vexpand(true);
    lv.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Vorschau der Änderungen"))]);
    lv
}

/// (checks) how many rows the preview list holds right now (opened files'
/// changes included) – with a virtualised list only the visible ones are built.
pub fn preview_rows() -> Option<u32> {
    OPEN.with(|o| o.borrow().as_ref().and_then(|p| p.list.model()).map(|m| m.n_items()))
}

/// (checks) opens row `i` of the preview list (a file: its changes appear).
pub fn preview_expand(i: u32) {
    let m = OPEN.with(|o| o.borrow().as_ref().and_then(|p| p.list.model()));
    let tree = m.and_downcast::<gtk::NoSelection>().and_then(|n| n.model()).and_downcast::<gtk::TreeListModel>();
    if let Some(row) = tree.and_then(|t| t.row(i)) {
        row.set_expanded(true);
    }
}

/// The rows of the preview: files (their changes when opened), then the skipped ones.
fn fill(list: &gtk::ListView, pv: &Rc<Preview>) {
    let plan = pv.plan.borrow();
    let mut top: Vec<Item> = (0..plan.files.len()).map(Item::File).collect();
    if !plan.skipped.is_empty() {
        top.push(Item::Skipped);
    }
    let root = boxed(top);
    let pvw = Rc::downgrade(pv);
    let tree = gtk::TreeListModel::new(root, false, false, move |o| {
        let pv = pvw.upgrade()?;
        let plan = pv.plan.borrow();
        match item_of(o)? {
            Item::File(fi) => {
                let n = plan.files.get(fi)?.changes.len();
                let mut v: Vec<Item> = (0..n.min(ROWS_PER_FILE)).map(|ci| Item::Change(fi, ci)).collect();
                if n > ROWS_PER_FILE {
                    v.push(Item::More(fi));
                }
                Some(boxed(v).upcast())
            }
            Item::Skipped => Some(boxed((0..plan.skipped.len()).map(Item::SkippedFile)).upcast()),
            _ => None,
        }
    });
    let visible = !plan.files.is_empty() || !plan.skipped.is_empty();
    // the rows are bound right away: no borrow of the plan may be held here
    drop(plan);
    list.set_model(Some(&gtk::NoSelection::new(Some(tree))));
    list.set_visible(visible);
}

fn update_button(pv: &Preview) {
    let plan = pv.plan.borrow();
    let n: usize = plan.files.iter().map(|f| f.chosen()).sum();
    let files = plan.files.iter().filter(|f| f.chosen() > 0).count();
    pv.replace.set_sensitive(n > 0);
    pv.replace.set_label(&if n > 0 { crate::tr!("{hits} {in_files} ersetzen", hits = crate::trn!(n, "{} Treffer", "{} Treffer", n), in_files = crate::trn!(files, "in {} Datei", "in {} Dateien", files)) } else { crate::i18n::t("Ersetzen").to_string() });
}

/// Replaces in the tabs (one undo step each) and, in a worker thread, on disk.
fn run_replace(ed: &Rc<Editor>, pv: &Rc<Preview>) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    if !pv.replace.is_sensitive() {
        return;
    }
    pv.replace.set_sensitive(false);
    let plan = pv.plan.borrow().clone();
    let mut report = Report::default();
    // 1. tabs: only if unchanged since the preview
    for f in plan.files.iter().filter(|f| f.in_editor() && f.chosen() > 0) {
        let Some((d, edits)) = pv.edits.get(&canon(&f.path)) else { continue };
        if d.edits.get() != *edits || ed.doc_by_id(d.id).is_none() {
            report.skipped.push((f.path.clone(), crate::i18n::t("im Tab seit der Vorschau geändert – übersprungen").into()));
            continue;
        }
        let text = d.text();
        let mut chosen: Vec<&replacefiles::Change> = f.changes.iter().filter(|c| c.selected).collect();
        chosen.sort_by_key(|c| std::cmp::Reverse(c.start));
        let spans: Vec<(i32, i32, String)> = chosen
            .iter()
            .map(|c| (text[..c.start].chars().count() as i32, text[..c.end].chars().count() as i32, c.new.clone()))
            .collect();
        let r = d.edit(Origin::Command, |buf| {
            for (s, e, new) in &spans {
                let mut a = buf.iter_at_offset(*s);
                let mut b = buf.iter_at_offset(*e);
                buf.delete(&mut a, &mut b);
                let mut a = buf.iter_at_offset(*s);
                buf.insert(&mut a, new);
            }
        });
        match r {
            Ok(()) => {
                report.written.push(f.path.clone());
                report.changes += f.chosen();
            }
            Err(b) => report.skipped.push((f.path.clone(), b.de().to_string())),
        }
    }
    // 2. files on disk
    let disk = plan.files.iter().any(|f| !f.in_editor() && f.chosen() > 0);
    if !disk {
        finish(ed, pv, &plan, report);
        return;
    }
    let bar = pv.progress.clone();
    bar.set_text(Some(crate::i18n::t("Schreibe …")));
    bar.set_visible(true);
    let (tx, rx) = async_channel::unbounded::<Result<Report, (usize, usize)>>();
    let (plan2, cancel) = (plan.clone(), pv.cancel.clone());
    let root = replacefiles::backup_root();
    std::thread::spawn(move || {
        let tx2 = tx.clone();
        let r = replacefiles::apply(&plan2, &root, &cancel, &move |done, total| {
            let _ = tx2.send_blocking(Err((done, total)));
        });
        let _ = tx.send_blocking(Ok(r));
    });
    let (w, pv2) = (Rc::downgrade(ed), pv.clone());
    let done_here = Cell::new(Some(report));
    glib::spawn_future_local(async move {
        while let Ok(m) = rx.recv().await {
            match m {
                Err((d, t)) => {
                    bar.set_fraction(d as f64 / t.max(1) as f64);
                    bar.set_text(Some(&crate::trn!(t, "{d} von {t} Datei geschrieben", "{d} von {t} Dateien geschrieben")));
                }
                Ok(r) => {
                    let Some(ed) = w.upgrade() else { return };
                    let mut all = done_here.take().unwrap_or_default();
                    all.written.extend(r.written);
                    all.changes += r.changes;
                    all.skipped.extend(r.skipped);
                    all.backup = r.backup;
                    all.cancelled = r.cancelled;
                    finish(&ed, &pv2, &plan, all);
                    return;
                }
            }
        }
    });
}

/// The result: results panel, a summary, the preview closes.
fn finish(ed: &Rc<Editor>, pv: &Preview, plan: &Plan, report: Report) {
    pv.dialog.close();
    let p = &ed.results;
    p.cancel_running();
    p.generation.set(p.generation.get() + 1);
    p.begin_search(&crate::trn!(report.written.len(), "Ersetzt in {} Datei", "Ersetzt in {} Dateien", report.written.len()));
    for f in plan.files.iter().filter(|f| report.written.contains(&f.path)) {
        let hits: Vec<Hit> = f
            .changes
            .iter()
            .filter(|c| c.selected && f.selected)
            .map(|c| Hit { line: c.line, column: c.column, length: c.new.chars().count(), line_text: c.after.clone(), text_col: c.column })
            .collect();
        let target = match ed.docs_in_tab_order().into_iter().find(|d| d.path().is_some_and(|x| canon(&x) == canon(&f.path))) {
            Some(d) if f.in_editor() => Target::Doc(d.id),
            _ => Target::File(f.path.clone()),
        };
        ed.add_results(&crate::tr!("{} (ersetzt)", f.label), target, hits);
    }
    let mut msg = crate::tr!(
        "{repl} {in_files}",
        repl = crate::trn!(report.changes, "{} Ersetzung", "{} Ersetzungen", report.changes),
        in_files = crate::trn!(report.written.len(), "in {} Datei", "in {} Dateien", report.written.len())
    );
    if !report.skipped.is_empty() {
        msg.push_str(&crate::tr!(" · {} übersprungen", report.skipped.len()));
    }
    if report.cancelled {
        msg.push_str(crate::i18n::t(" · abgebrochen (bereits geschriebene Dateien sind vollständig)"));
    }
    if report.backup.is_some() {
        msg.push_str(crate::i18n::t(" · rückgängig: Suchen → „Letztes Ersetzen in Dateien rückgängig machen“"));
    }
    p.info.set_label(&msg);
    p.info.set_tooltip_text((!report.skipped.is_empty()).then(|| report.skipped.iter().map(|(p, w)| format!("{}: {w}", p.display())).collect::<Vec<_>>().join("\n")).as_deref());
    p.stop.set_visible(false);
    p.show();
    if !report.skipped.is_empty() {
        let lines: Vec<String> = report.skipped.iter().take(20).map(|(p, w)| format!("• {}: {w}", p.strip_prefix(&plan.root).unwrap_or(p).display())).collect();
        let more = if report.skipped.len() > 20 { crate::tr!("\n… und {} weitere", report.skipped.len() - 20) } else { String::new() };
        ed.show_error(crate::i18n::t("Nicht alle Dateien wurden geändert"), &format!("{msg}.\n\n{}{more}", lines.join("\n")));
    } else {
        ed.toast(&msg);
    }
    LAST.with(|l| *l.borrow_mut() = Some(report));
}

/// "Letztes Ersetzen in Dateien rückgängig machen" (asks first).
pub fn undo_last(ed: &Rc<Editor>) {
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        ed.toast(why);
        return;
    }
    let root = replacefiles::backup_root();
    let Some((_, m)) = replacefiles::last_backup(&root) else {
        ed.toast(crate::i18n::t("Es gibt kein Ersetzen in Dateien zum Rückgängigmachen"));
        return;
    };
    let when = glib::DateTime::from_unix_local(m.created as i64).ok().and_then(|d| d.format("%d.%m.%Y %H:%M").ok()).map(|s| s.to_string()).unwrap_or_default();
    let w = Rc::downgrade(ed);
    ed.choose(
        crate::i18n::t("Letztes Ersetzen in Dateien rückgängig machen?"),
        &crate::trn!(
            m.files.len(),
            "{} Datei in „{}“ (ersetzt am {when}) bekommt ihren vorherigen Inhalt zurück. Dateien, die seitdem weiter geändert wurden, bleiben, wie sie sind.\n\nIn Tabs ersetzter Text wird dort mit Strg+Z zurückgenommen.",
            "{} Dateien in „{}“ (ersetzt am {when}) bekommen ihren vorherigen Inhalt zurück. Dateien, die seitdem weiter geändert wurden, bleiben, wie sie sind.\n\nIn Tabs ersetzter Text wird dort mit Strg+Z zurückgenommen.",
            m.files.len(),
            m.root
        ),
        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("undo", crate::i18n::t("_Rückgängig machen"), Some(adw::ResponseAppearance::Destructive))],
        move |r| {
            let Some(ed) = w.upgrade() else { return };
            if r != "undo" {
                return;
            }
            let (tx, rx) = async_channel::bounded(1);
            let root2 = root.clone();
            std::thread::spawn(move || {
                let _ = tx.send_blocking(replacefiles::undo_last(&root2));
            });
            glib::spawn_future_local(async move {
                let Ok(r) = rx.recv().await else { return };
                match r {
                    Ok(rep) => {
                        let mut msg = crate::trn!(rep.written.len(), "{} Datei zurückgesetzt", "{} Dateien zurückgesetzt", rep.written.len());
                        if !rep.skipped.is_empty() {
                            let lines: Vec<String> = rep.skipped.iter().take(20).map(|(p, w)| format!("• {}: {w}", p.display())).collect();
                            msg.push_str(&crate::tr!(" · {} nicht", rep.skipped.len()));
                            ed.show_error(crate::i18n::t("Nicht alle Dateien wurden zurückgesetzt"), &format!("{msg}.\n\n{}", lines.join("\n")));
                        } else {
                            ed.toast(&msg);
                        }
                        LAST.with(|l| *l.borrow_mut() = Some(rep));
                    }
                    Err(e) => ed.show_error(crate::i18n::t("Rückgängig nicht möglich"), &e),
                }
            });
        },
    );
}
