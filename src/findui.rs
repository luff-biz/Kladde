// SPDX-License-Identifier: GPL-3.0-or-later
//! "In Dateien suchen" (Ctrl+Shift+F), "Alle finden" and the results panel
//! below the editor. Paket G (like Notepad++'s search results window): every
//! search stays as a group of its own (a header with pattern, options and
//! the number of matches), searches and files can be folded, a context menu
//! (copy lines / paths, select all, fold/unfold all, clear, keep only the
//! current search, search in the results, line wrapping), the match is
//! highlighted, F4 / Shift+F4 walk through the matches of all searches. The
//! list is virtual (only visible rows have widgets; their text is made when
//! they are shown), so 100 000 matches stay small.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::editor::Editor;
use crate::searchcore::{self, FileHits, FolderOptions, Hit, Mode, Query, Summary};

#[derive(Clone, Debug)]
pub enum Target {
    File(PathBuf),
    Doc(u32),
}

pub struct Entry {
    pub target: Target,
    pub hit: Hit,
    /// position of the row in the list model (u32::MAX: folded away / filtered)
    pub pos: u32,
    /// the search and the file group it belongs to
    pub search: usize,
    pub group: usize,
}

/// One file (or document) of a search.
pub struct FileGroup {
    pub label: String,
    pub target: Target,
    pub hits: std::ops::Range<usize>,
    pub folded: bool,
}

/// One search: its header and its files.
pub struct SearchGroup {
    pub title: String,
    pub summary: String,
    pub files: Vec<FileGroup>,
    pub folded: bool,
}

/// A row of the results list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Search(usize),
    File(usize, usize),
    Hit(usize),
}

/// At most this many matches per search; all kept searches together at most `MAX_KEPT`.
pub const MAX_RESULTS: usize = 100_000;
pub const MAX_KEPT: usize = 200_000;

/// The results panel under the tabs (a list view: only visible rows exist as widgets).
pub struct Panel {
    pub paned: gtk::Paned,
    pub root: gtk::Box,
    pub list: gtk::ListView,
    model: gio::ListStore,
    selection: gtk::MultiSelection,
    factory: gtk::SignalListItemFactory,
    pub info: gtk::Label,
    pub stop: gtk::Button,
    pub filter: gtk::SearchEntry,
    pub entries: RefCell<Vec<Entry>>,
    pub searches: RefCell<Vec<SearchGroup>>,
    pub index: Cell<Option<usize>>,
    pub cancel: RefCell<Option<Arc<AtomicBool>>>,
    /// increases with every search; late results of an older search are dropped
    pub generation: Cell<u64>,
    /// matches were left out because of MAX_RESULTS
    pub truncated: Cell<bool>,
    pub wrap: Cell<bool>,
}

impl Panel {
    pub fn new(content: &impl IsA<gtk::Widget>) -> Panel {
        let info = gtk::Label::builder().xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["heading"]).build();
        let stop = gtk::Button::builder().label(crate::i18n::t("Abbrechen")).visible(false).css_classes(["flat"]).build();
        let filter = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("In Ergebnissen suchen …")).visible(false).width_chars(24).build();
        let menu_btn = gtk::MenuButton::builder().icon_name("view-more-symbolic").tooltip_text(crate::i18n::t("Ergebnis-Menü")).css_classes(["flat"]).menu_model(&results_menu()).build();
        menu_btn.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Ergebnis-Menü"))]);
        let close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text(crate::i18n::t("Ergebnisfenster schließen"))
            .css_classes(["flat", "circular"])
            .action_name("win.results-panel")
            .build();
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.set_margin_start(12);
        head.set_margin_end(6);
        head.set_margin_top(4);
        head.set_margin_bottom(4);
        head.append(&info);
        head.append(&filter);
        head.append(&stop);
        head.append(&menu_btn);
        head.append(&close);
        let model = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::MultiSelection::new(Some(model.clone()));
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            let label = gtk::Label::builder().xalign(0.0).use_markup(true).ellipsize(gtk::pango::EllipsizeMode::End).margin_start(6).build();
            item.set_child(Some(&label));
        });
        let list = gtk::ListView::builder().model(&selection).factory(&factory).css_classes(["navigation-sidebar"]).build();
        list.set_single_click_activate(true);
        list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Suchergebnisse"))]);
        // the context menu (the same entries as the menu button)
        let pop = gtk::PopoverMenu::from_model(Some(&results_menu()));
        pop.set_parent(&list);
        pop.set_has_arrow(false);
        let click = gtk::GestureClick::builder().button(3).build();
        let pw = pop.downgrade();
        click.connect_pressed(move |_, _, x, y| {
            if let Some(p) = pw.upgrade() {
                p.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                p.popup();
            }
        });
        list.add_controller(click);
        let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(&head);
        root.append(&scroll);
        root.set_visible(false);
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(content)
            .end_child(&root)
            .resize_start_child(true)
            .resize_end_child(false)
            .shrink_end_child(false)
            .vexpand(true)
            .build();
        Panel {
            paned,
            root,
            list,
            model,
            selection,
            factory,
            info,
            stop,
            filter,
            entries: RefCell::new(Vec::new()),
            searches: RefCell::new(Vec::new()),
            index: Cell::new(None),
            cancel: RefCell::new(None),
            generation: Cell::new(0),
            truncated: Cell::new(false),
            wrap: Cell::new(false),
        }
    }

    /// Everything goes ("Leeren").
    pub(crate) fn clear(&self) {
        let n = self.model.n_items();
        self.model.splice(0, n, &[] as &[glib::BoxedAnyObject]);
        self.entries.borrow_mut().clear();
        self.searches.borrow_mut().clear();
        self.index.set(None);
        self.truncated.set(false);
    }

    /// A new search group below the earlier ones (they stay, folded).
    pub(crate) fn begin_search(&self, title: &str) {
        self.truncated.set(false);
        // round 27: a hard limit – the oldest searches go BEFORE the new one
        // starts, so that it fits with its at most MAX_RESULTS matches (all
        // kept matches together never exceed MAX_KEPT, not even for a moment)
        while self.entries.borrow().len() + MAX_RESULTS > MAX_KEPT && !self.searches.borrow().is_empty() {
            self.drop_search(0);
        }
        {
            let mut s = self.searches.borrow_mut();
            for g in s.iter_mut() {
                g.folded = true;
            }
            s.push(SearchGroup { title: title.to_string(), summary: String::new(), files: Vec::new(), folded: false });
        }
        self.rebuild();
    }

    /// The summary of the newest search ("N Treffer in M Dateien").
    pub(crate) fn finish_search(&self, summary: &str) {
        let k = {
            let mut s = self.searches.borrow_mut();
            let Some(g) = s.last_mut() else { return };
            g.summary = summary.to_string();
            s.len() - 1
        };
        // round 27: only its header row is drawn anew (a rebuild of 100 000
        // rows stalled the window)
        let n = self.model.n_items();
        for i in 0..n {
            let Some(o) = self.model.item(i).and_downcast::<glib::BoxedAnyObject>() else { continue };
            let row = *o.borrow::<Row>();
            if row == Row::Search(k) {
                self.model.items_changed(i, 1, 1);
                break;
            }
            if matches!(row, Row::Hit(_) | Row::File(..)) && i > 64 {
                break;
            }
        }
    }

    fn drop_search(&self, k: usize) {
        let removed = {
            let mut s = self.searches.borrow_mut();
            if k >= s.len() {
                return;
            }
            s.remove(k)
        };
        let range = removed.files.first().map(|f| f.hits.start).unwrap_or(0)..removed.files.last().map(|f| f.hits.end).unwrap_or(0);
        let n = range.len();
        if n > 0 {
            self.entries.borrow_mut().drain(range.clone());
        }
        // later searches: indices move down
        for g in self.searches.borrow_mut().iter_mut().skip(k) {
            for f in g.files.iter_mut() {
                f.hits = f.hits.start - n..f.hits.end - n;
            }
        }
        for e in self.entries.borrow_mut().iter_mut() {
            if e.search > k {
                e.search -= 1;
            }
        }
        self.index.set(None);
    }

    /// "Nur aktuelle Suche behalten".
    pub(crate) fn keep_last(&self) {
        while self.searches.borrow().len() > 1 {
            self.drop_search(0);
        }
        if let Some(g) = self.searches.borrow_mut().last_mut() {
            g.folded = false;
        }
        self.rebuild();
    }

    /// Fold or unfold every search and file.
    pub(crate) fn fold_all(&self, folded: bool) {
        for g in self.searches.borrow_mut().iter_mut() {
            g.folded = folded;
            for f in g.files.iter_mut() {
                f.folded = folded;
            }
        }
        self.rebuild();
    }

    fn row_matches(&self, i: usize, f: &str) -> bool {
        f.is_empty() || self.entries.borrow().get(i).is_some_and(|e| e.hit.line_text.to_lowercase().contains(f))
    }

    /// The rows after folding and the filter (all positions anew).
    pub(crate) fn rebuild(&self) {
        let f = self.filter.text().to_lowercase();
        let mut rows: Vec<glib::BoxedAnyObject> = Vec::new();
        {
            let mut entries = self.entries.borrow_mut();
            for e in entries.iter_mut() {
                e.pos = u32::MAX;
            }
            drop(entries);
            let searches = self.searches.borrow();
            for (s, g) in searches.iter().enumerate() {
                let any = g.files.iter().any(|fg| fg.hits.clone().any(|i| self.row_matches(i, &f)));
                if !f.is_empty() && !any {
                    continue;
                }
                rows.push(glib::BoxedAnyObject::new(Row::Search(s)));
                if g.folded {
                    continue;
                }
                for (k, fg) in g.files.iter().enumerate() {
                    let hits: Vec<usize> = fg.hits.clone().filter(|i| self.row_matches(*i, &f)).collect();
                    if hits.is_empty() {
                        continue;
                    }
                    rows.push(glib::BoxedAnyObject::new(Row::File(s, k)));
                    if fg.folded {
                        continue;
                    }
                    let mut entries = self.entries.borrow_mut();
                    for i in hits {
                        entries[i].pos = rows.len() as u32;
                        rows.push(glib::BoxedAnyObject::new(Row::Hit(i)));
                    }
                }
            }
        }
        let n = self.model.n_items();
        self.model.splice(0, n, &rows);
    }

    /// Cancels a running search (find in files or find all).
    pub(crate) fn cancel_running(&self) {
        if let Some(c) = self.cancel.borrow_mut().take() {
            c.store(true, Ordering::SeqCst);
        }
    }

    pub fn show(&self) {
        if !self.root.is_visible() {
            self.root.set_visible(true);
            let h = self.paned.height();
            if h > 0 {
                self.paned.set_position(h * 62 / 100);
            }
        }
    }

    /// The rows the person selected (all rows when none is).
    fn selected_rows(&self) -> Vec<Row> {
        let sel = self.selection.selection();
        let n = self.model.n_items();
        let picked: Vec<u32> = if sel.is_empty() { (0..n).collect() } else { (0..n).filter(|i| sel.contains(*i)).collect() };
        picked.into_iter().filter_map(|i| self.model.item(i).and_downcast::<glib::BoxedAnyObject>().map(|o| *o.borrow::<Row>())).collect()
    }

    /// "Zeilen kopieren": the lines of the selected matches (a file or search: all of its).
    pub fn copy_lines(&self) -> String {
        let entries = self.entries.borrow();
        let searches = self.searches.borrow();
        // every match once, in the order of the list
        let mut picked = std::collections::BTreeSet::new();
        for r in self.selected_rows() {
            match r {
                Row::Hit(i) => {
                    picked.insert(i);
                }
                Row::File(s, k) => picked.extend(searches[s].files[k].hits.clone()),
                Row::Search(s) => picked.extend(searches[s].files.iter().flat_map(|f| f.hits.clone())),
            }
        }
        // one line once per file, even when it has several matches
        let mut out: Vec<String> = Vec::new();
        let mut last: Option<(usize, usize, usize)> = None;
        for i in picked {
            let Some(e) = entries.get(i) else { continue };
            let key = (e.search, e.group, e.hit.line);
            if last != Some(key) {
                out.push(e.hit.line_text.trim_end().to_string());
            }
            last = Some(key);
        }
        out.join("\n")
    }

    /// "Pfade kopieren": the files of the selected rows (each once).
    pub fn copy_paths(&self) -> String {
        let searches = self.searches.borrow();
        let entries = self.entries.borrow();
        let mut out: Vec<String> = Vec::new();
        let name = |t: &Target, label: &str| match t {
            Target::File(p) => p.display().to_string(),
            Target::Doc(_) => label.to_string(),
        };
        for r in self.selected_rows() {
            let items: Vec<String> = match r {
                Row::Hit(i) => entries.get(i).map(|e| name(&e.target, &searches[e.search].files[e.group].label)).into_iter().collect(),
                Row::File(s, k) => vec![name(&searches[s].files[k].target, &searches[s].files[k].label)],
                Row::Search(s) => searches[s].files.iter().map(|f| name(&f.target, &f.label)).collect(),
            };
            for p in items {
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        out.join("\n")
    }

    pub fn select_all(&self) {
        self.selection.select_all();
    }
}

/// The menu of the results panel (button and right click).
fn results_menu() -> gio::Menu {
    let m = gio::Menu::new();
    let a = gio::Menu::new();
    a.append(Some(crate::i18n::t("Zeilen kopieren")), Some("win.results-copy-lines"));
    a.append(Some(crate::i18n::t("Pfade kopieren")), Some("win.results-copy-paths"));
    a.append(Some(crate::i18n::t("Alles markieren")), Some("win.results-select-all"));
    m.append_section(None, &a);
    let b = gio::Menu::new();
    b.append(Some(crate::i18n::t("Alles einklappen")), Some("win.results-fold-all"));
    b.append(Some(crate::i18n::t("Alles aufklappen")), Some("win.results-unfold-all"));
    b.append(Some(crate::i18n::t("In Ergebnissen suchen")), Some("win.results-filter"));
    b.append(Some(crate::i18n::t("Zeilenumbruch")), Some("win.results-wrap"));
    m.append_section(None, &b);
    let c = gio::Menu::new();
    c.append(Some(crate::i18n::t("Nur aktuelle Suche behalten")), Some("win.results-keep-last"));
    c.append(Some(crate::i18n::t("Leeren")), Some("win.results-clear"));
    m.append_section(None, &c);
    m
}

fn f_text(p: &Panel) -> String {
    p.filter.text().to_lowercase()
}

fn escape(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

/// A result line with the match highlighted.
fn hit_markup(hit: &Hit) -> String {
    let chars: Vec<char> = hit.line_text.chars().collect();
    let start = hit.text_col.min(chars.len());
    let end = (hit.text_col + hit.length).min(chars.len());
    let before: String = chars[..start].iter().collect();
    let inner: String = chars[start..end].iter().collect();
    let after: String = chars[end..].iter().collect();
    format!(
        "<span font_family=\"monospace\"><span alpha=\"60%\">{:>8}:</span>  {}<span weight=\"bold\" bgcolor=\"#f6d32d\" bgalpha=\"55%\">{}</span>{}</span>",
        hit.line + 1,
        escape(before.trim_start()),
        escape(&inner),
        escape(&after)
    )
}

/// A short description of a query for the search header.
pub fn describe_query(q: &Query) -> String {
    let mut opts = Vec::new();
    opts.push(match q.mode {
        Mode::Regex => crate::i18n::t("regulärer Ausdruck"),
        Mode::Extended => crate::i18n::t("erweitert"),
        Mode::Normal => crate::i18n::t("normal"),
    });
    if q.case_sensitive {
        opts.push(crate::i18n::t("Groß/Klein"));
    }
    if q.whole_word {
        opts.push(crate::i18n::t("ganzes Wort"));
    }
    crate::tr!("Suche „{}“ ({})", q.text, opts.join(", "))
}

impl Editor {
    /// Adds the matches of one file/document to the newest search; returns how
    /// many were added (fewer when the limit of the search is reached).
    pub(crate) fn add_results(&self, label: &str, target: Target, hits: Vec<Hit>) -> usize {
        let p = &self.results;
        if p.searches.borrow().is_empty() {
            p.begin_search(crate::i18n::t("Ergebnisse"));
        }
        let s = p.searches.borrow().len() - 1;
        let in_search: usize = p.searches.borrow()[s].files.iter().map(|f| f.hits.len()).sum();
        let left = MAX_RESULTS.saturating_sub(in_search);
        if hits.len() > left {
            p.truncated.set(true);
        }
        let n = hits.len().min(left);
        if n == 0 {
            return 0;
        }
        let f = f_text(p);
        let mut items: Vec<glib::BoxedAnyObject> = Vec::with_capacity(n + 1);
        let folded = p.searches.borrow()[s].folded;
        {
            let mut entries = p.entries.borrow_mut();
            let mut searches = p.searches.borrow_mut();
            // round 27: the next part of the same file (added in steps) goes on in its group
            let same = |a: &Target, b: &Target| match (a, b) {
                (Target::File(x), Target::File(y)) => x == y,
                (Target::Doc(x), Target::Doc(y)) => x == y,
                _ => false,
            };
            let goes_on = searches[s].files.last().is_some_and(|g| g.label == label && same(&g.target, &target) && g.hits.end == entries.len());
            let group = if goes_on { searches[s].files.len() - 1 } else { searches[s].files.len() };
            let start = if goes_on { searches[s].files[group].hits.start } else { entries.len() };
            let mut pos = p.model.n_items();
            if !folded && !goes_on {
                items.push(glib::BoxedAnyObject::new(Row::File(s, group)));
                pos += 1;
            }
            for hit in hits.into_iter().take(n) {
                let visible = !folded && (f.is_empty() || hit.line_text.to_lowercase().contains(&f));
                let i = entries.len();
                entries.push(Entry { target: target.clone(), hit, pos: if visible { pos } else { u32::MAX }, search: s, group });
                if visible {
                    items.push(glib::BoxedAnyObject::new(Row::Hit(i)));
                    pos += 1;
                }
            }
            if goes_on {
                searches[s].files[group].hits = start..entries.len();
            } else {
                searches[s].files.push(FileGroup { label: label.to_string(), target, hits: start..entries.len(), folded: false });
            }
        }
        p.model.extend_from_slice(&items);
        n
    }

    /// Round 27: `add_results` in steps of 5000 matches with the main loop in
    /// between (100 000 matches never stall the window); stops when a newer
    /// search (`generation`) replaced this one.
    pub(crate) async fn add_results_stepwise(self: &Rc<Self>, label: &str, target: Target, hits: Vec<Hit>, generation: u64) -> usize {
        let mut total = 0;
        let mut rest = hits;
        loop {
            let tail = if rest.len() > 5000 { rest.split_off(5000) } else { Vec::new() };
            let t = std::time::Instant::now();
            total += self.add_results(label, target.clone(), rest);
            if cfg!(debug_assertions) && t.elapsed().as_millis() > 30 && std::env::var_os("KLADDE_DEBUG_RESULTS_TIMING").is_some() {
                eprintln!("kladde-results: add step {} ms", t.elapsed().as_millis());
            }
            if tail.is_empty() {
                break;
            }
            rest = tail;
            glib::timeout_future(std::time::Duration::from_millis(1)).await;
            if self.results.generation.get() != generation {
                break;
            }
        }
        total
    }

    pub fn setup_results_panel(self: &Rc<Self>) {
        // the factory makes the text of a row when it is shown
        let ed = Rc::downgrade(self);
        self.results.factory.connect_bind(move |_, item| {
            let Some(ed) = ed.upgrade() else { return };
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
            let Some(label) = item.child().and_downcast::<gtk::Label>() else { return };
            let Some(row) = item.item().and_downcast::<glib::BoxedAnyObject>().map(|o| *o.borrow::<Row>()) else { return };
            let p = &ed.results;
            let (text, indent, top) = match row {
                Row::Search(s) => {
                    let g = &p.searches.borrow()[s];
                    let arrow = if g.folded { "▸" } else { "▾" };
                    (format!("{arrow} <b>{}</b>  <span alpha=\"70%\">{}</span>", escape(&g.title), escape(&g.summary)), 0, 8)
                }
                Row::File(s, k) => {
                    let g = &p.searches.borrow()[s];
                    let f = &g.files[k];
                    let arrow = if f.folded { "▸" } else { "▾" };
                    (format!("{arrow} <b>{}</b>  ({})", escape(&f.label), f.hits.len()), 16, 4)
                }
                Row::Hit(i) => (p.entries.borrow().get(i).map(|e| hit_markup(&e.hit)).unwrap_or_default(), 32, 0),
            };
            label.set_markup(&text);
            label.set_margin_start(indent);
            label.set_margin_top(top);
            let wrap = p.wrap.get();
            label.set_wrap(wrap);
            label.set_ellipsize(if wrap { gtk::pango::EllipsizeMode::None } else { gtk::pango::EllipsizeMode::End });
        });
        let ed = Rc::downgrade(self);
        self.results.list.connect_activate(move |_, pos| {
            let Some(ed) = ed.upgrade() else { return };
            let Some(row) = ed.results.model.item(pos).and_downcast::<glib::BoxedAnyObject>().map(|o| *o.borrow::<Row>()) else { return };
            match row {
                Row::Hit(i) => {
                    ed.results.index.set(Some(i));
                    ed.goto_result(i, false);
                }
                // a header folds/unfolds its search or file
                Row::Search(s) => {
                    {
                        let mut ss = ed.results.searches.borrow_mut();
                        ss[s].folded = !ss[s].folded;
                    }
                    ed.results.rebuild();
                }
                Row::File(s, k) => {
                    {
                        let mut ss = ed.results.searches.borrow_mut();
                        ss[s].files[k].folded = !ss[s].files[k].folded;
                    }
                    ed.results.rebuild();
                }
            }
        });
        let ed = Rc::downgrade(self);
        self.results.stop.connect_clicked(move |_| {
            if let Some(ed) = ed.upgrade() {
                if let Some(c) = ed.results.cancel.borrow().as_ref() {
                    c.store(true, Ordering::SeqCst);
                }
            }
        });
        let ed = Rc::downgrade(self);
        self.results.filter.connect_search_changed(move |_| {
            if let Some(ed) = ed.upgrade() {
                ed.results.rebuild();
            }
        });
        // the actions of the menu
        let add = |name: &'static str, f: fn(&Rc<Editor>)| {
            let a = gio::SimpleAction::new(name, None);
            let w = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(ed) = w.upgrade() {
                    f(&ed);
                }
            });
            self.actions.add_action(&a);
        };
        add("results-copy-lines", |ed| {
            let t = ed.results.copy_lines();
            crate::cliphist::copy_text(&ed.window, &t);
        });
        add("results-copy-paths", |ed| {
            let t = ed.results.copy_paths();
            crate::cliphist::copy_text(&ed.window, &t);
        });
        add("results-select-all", |ed| ed.results.select_all());
        add("results-fold-all", |ed| ed.results.fold_all(true));
        add("results-unfold-all", |ed| ed.results.fold_all(false));
        add("results-clear", |ed| {
            ed.results.cancel_running();
            ed.results.clear();
            ed.results.info.set_label("");
        });
        add("results-keep-last", |ed| ed.results.keep_last());
        add("results-filter", |ed| {
            let f = &ed.results.filter;
            f.set_visible(!f.is_visible() || !f.text().is_empty());
            if f.is_visible() {
                f.grab_focus();
            }
        });
        add("results-wrap", |ed| {
            ed.results.wrap.set(!ed.results.wrap.get());
            ed.results.rebuild();
        });
    }

    /// Jumps to result `i` (opens the file when needed) and selects the match.
    /// With `focus_editor` (F4/Shift+F4) the keyboard focus goes to the text.
    pub fn goto_result(self: &Rc<Self>, i: usize, focus_editor: bool) {
        // a folded match: its search and file open first
        let folded = self.results.entries.borrow().get(i).is_some_and(|e| e.pos == u32::MAX);
        if folded {
            let (s, g) = {
                let e = &self.results.entries.borrow()[i];
                (e.search, e.group)
            };
            {
                let mut ss = self.results.searches.borrow_mut();
                ss[s].folded = false;
                ss[s].files[g].folded = false;
            }
            self.results.filter.set_text("");
            self.results.rebuild();
        }
        let (target, hit, pos) = {
            let entries = self.results.entries.borrow();
            let Some(e) = entries.get(i) else { return };
            (e.target.clone(), e.hit.clone(), e.pos)
        };
        if pos != u32::MAX {
            self.results.selection.select_item(pos, true);
            self.results.list.scroll_to(pos, gtk::ListScrollFlags::NONE, None);
        }
        let select = move |d: &Rc<crate::document::Document>| {
            let s = d.iter_at(hit.line as i32 + 1, hit.column as i32 + 1);
            let mut e = s;
            e.forward_chars(hit.length as i32);
            let (so, eo) = (s.offset(), e.offset());
            d.unfold_containing(s.line());
            d.unfold_containing(e.line());
            d.buffer.select_range(&d.buffer.iter_at_offset(so), &d.buffer.iter_at_offset(eo));
            d.scroll_to_cursor();
            if focus_editor {
                d.active_view().grab_focus();
            }
        };
        match target {
            Target::Doc(id) => {
                if let Some(d) = self.doc_by_id(id) {
                    self.select_doc(&d);
                    select(&d);
                }
            }
            Target::File(p) => {
                self.open_file(gio::File::for_path(&p), move |r| {
                    if let Ok(d) = r {
                        select(&d);
                    }
                });
            }
        }
    }

    /// F4 / Shift+F4: through the matches of all searches.
    pub fn step_result(self: &Rc<Self>, forward: bool) {
        let n = self.results.entries.borrow().len();
        if n == 0 {
            self.toast(crate::i18n::t("Keine Suchergebnisse"));
            return;
        }
        let i = match (self.results.index.get(), forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        };
        self.results.index.set(Some(i));
        self.results.show();
        self.goto_result(i, true);
    }

    pub fn toggle_results_panel(&self) {
        if self.results.root.is_visible() {
            self.results.root.set_visible(false);
        } else {
            self.results.show();
        }
    }

    /// The query of the search bar (text, mode and options).
    pub fn bar_query(&self) -> Query {
        let s = &self.search_settings;
        Query {
            text: self.search_entry.text().to_string(),
            mode: if s.is_regex_enabled() {
                Mode::Regex
            } else if self.search_extended.get() {
                Mode::Extended
            } else {
                Mode::Normal
            },
            case_sensitive: s.is_case_sensitive(),
            whole_word: s.is_at_word_boundaries(),
            dot_all: self.search_dotall.get(),
        }
    }

    /// "Alle finden" in the current document or in all open documents. The
    /// search runs in a worker thread; a new search cancels the running one.
    pub fn find_all(self: &Rc<Self>, all_docs: bool) {
        let t0 = std::time::Instant::now();
        let tm = |what: &str| {
            if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_RESULTS_TIMING").is_some() {
                eprintln!("kladde-results: {what} {} ms", t0.elapsed().as_millis());
            }
        };
        let q = self.bar_query();
        if q.text.is_empty() {
            self.show_search(false);
            return;
        }
        let re = match searchcore::build_regex(&q) {
            Ok(r) => r,
            Err(e) => {
                self.show_error(crate::i18n::t("Suche nicht möglich"), &e);
                return;
            }
        };
        self.remember_search(&q.text);
        self.results.cancel_running();
        let generation = self.results.generation.get() + 1;
        self.results.generation.set(generation);
        tm("start");
        self.results.begin_search(&describe_query(&q));
        tm("begin_search");
        let docs = if all_docs { self.docs_in_tab_order() } else { self.current().into_iter().collect() };
        // Paket F: "In Auswahl" (current document): only the matches inside the range
        let in_sel: Option<(u32, (usize, usize), (usize, usize))> = if all_docs {
            None
        } else {
            docs.first().and_then(|d| {
                self.search_range(d).map(|(a, b)| {
                    let (s, e) = (d.buffer.iter_at_offset(a), d.buffer.iter_at_offset(b));
                    (d.id, (s.line() as usize, s.line_offset() as usize), (e.line() as usize, e.line_offset() as usize))
                })
            })
        };
        // (id, label, text): copied here, searched in the thread
        let jobs: Vec<(u32, String, String)> = docs
            .iter()
            .filter(|d| !d.placeholder.get())
            // (issue #35: invalid bytes of a file are U+FFFD outside their document)
            .map(|d| (d.id, d.file.borrow().as_ref().map(|_| d.location()).unwrap_or_else(|| d.title()), crate::rawbytes::visible_from(&d.buffer, &d.text()).into_owned()))
            .collect();
        tm("texts copied");
        self.results.info.set_label(&crate::tr!("Suche „{}“ …", q.text));
        self.results.stop.set_visible(true);
        self.results.show();
        let cancel = Arc::new(AtomicBool::new(false));
        *self.results.cancel.borrow_mut() = Some(cancel.clone());

        enum Msg {
            Hits(u32, String, Vec<Hit>),
            Error(String),
            Done(bool),
        }
        let (tx, rx) = async_channel::unbounded::<Msg>();
        std::thread::spawn(move || {
            let re = re.matcher();
            let mut total = 0usize;
            for (id, label, text) in jobs {
                // (the lines as GTK counts them – made here, not in the window's thread)
                let text = crate::textio::gtk_lines(&text);
                let left = MAX_RESULTS.saturating_sub(total);
                if left == 0 {
                    break;
                }
                let (hits, stopped) = match searchcore::search_text_cancellable(&re, &text, left, &cancel) {
                    Ok((h, st)) => match in_sel {
                        Some((sid, a, b)) if sid == id => (h.into_iter().filter(|x| (x.line, x.column) >= a && (x.line, x.column + x.length) <= b).collect(), st),
                        _ => (h, st),
                    },
                    Err(e) => {
                        let _ = tx.send_blocking(Msg::Error(format!("{label}: {e}")));
                        continue;
                    }
                };
                if stopped {
                    let _ = tx.send_blocking(Msg::Done(true));
                    return;
                }
                total += hits.len();
                if !hits.is_empty() && tx.send_blocking(Msg::Hits(id, label, hits)).is_err() {
                    return;
                }
            }
            let _ = tx.send_blocking(Msg::Done(false));
        });
        let ed = Rc::downgrade(self);
        let text = q.text.clone();
        glib::spawn_future_local(async move {
            let (mut files, mut total) = (0usize, 0usize);
            let mut errors: Vec<String> = Vec::new();
            while let Ok(msg) = rx.recv().await {
                let Some(ed) = ed.upgrade() else { return };
                if ed.results.generation.get() != generation {
                    return; // a newer search replaced this one
                }
                match msg {
                    Msg::Error(e) => errors.push(e),
                    Msg::Hits(id, label, hits) => {
                        files += 1;
                        total += ed.add_results_stepwise(&label, Target::Doc(id), hits, generation).await;
                        ed.results.info.set_label(&crate::tr!("Suche „{text}“ … {total} Treffer"));
                    }
                    Msg::Done(cancelled) => {
                        ed.results.stop.set_visible(false);
                        ed.results.cancel.borrow_mut().take();
                        let mut msg = crate::tr!("„{text}“: {hits} {in_docs}", hits = crate::trn!(total, "{} Treffer", "{} Treffer", total), in_docs = crate::trn!(files, "in {} Dokument", "in {} Dokumenten", files));
                        if cancelled {
                            msg.push_str(crate::i18n::t(" · abgebrochen"));
                        }
                        if ed.results.truncated.get() || total >= MAX_RESULTS {
                            msg.push_str(&crate::tr!(" · nach {} Treffern beendet", MAX_RESULTS));
                        }
                        if !errors.is_empty() {
                            msg.push_str(&format!(" · {}", errors.join(" · ")));
                            ed.results.info.set_tooltip_text(Some(&errors.join("\n")));
                        } else {
                            ed.results.info.set_tooltip_text(None);
                        }
                        ed.results.info.set_label(&msg);
                        let t = std::time::Instant::now();
                        ed.results.finish_search(&msg);
                        if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_RESULTS_TIMING").is_some() {
                            eprintln!("kladde-results: finish {} ms", t.elapsed().as_millis());
                        }
                        return;
                    }
                }
            }
        });
    }

    /// Ctrl+Shift+F: the "In Dateien suchen" dialog. "Suchen" sits in the
    /// header bar and stays dimmed until a folder and a search text are given.
    pub fn find_in_files_dialog(self: &Rc<Self>) {
        self.files_dialog(false);
    }

    /// The dialog "In Dateien suchen / ersetzen" (`replace`: opened for replacing –
    /// the replacement field gets the focus). "Ersetzen …" only shows a preview.
    pub fn files_dialog(self: &Rc<Self>, replace: bool) {
        self.files_dialog_in(replace, None);
    }

    /// The dialog with a given folder (the workspace's "In Dateien suchen …").
    pub fn files_dialog_in(self: &Rc<Self>, replace: bool, in_folder: Option<PathBuf>) {
        let st = self.settings.borrow().clone();
        let what = adw::EntryRow::builder().title(crate::i18n::t("Suchen nach")).build();
        let with = adw::EntryRow::builder().title(crate::i18n::t("Ersetzen durch (für „Ersetzen …“)")).text(st.fif_replace.as_str()).build();
        let initial = self
            .current()
            .and_then(|d| d.buffer.selection_bounds().filter(|(s, e)| s.line() == e.line()).map(|(s, e)| d.buffer.text(&s, &e, true).to_string()))
            .filter(|t| !t.is_empty())
            .or_else(|| st.search_history.first().cloned())
            .unwrap_or_default();
        what.set_text(&initial);
        let filter = adw::EntryRow::builder().title(crate::i18n::t("Dateifilter (z. B. *.rs *.txt; leer = alle)")).text(st.fif_filter.as_str()).build();
        let start_folder = in_folder.or_else(|| self
            .folder
            .borrow()
            .as_ref()
            .and_then(|f| f.path())
            .or_else(|| self.current().and_then(|d| d.path()).and_then(|p| p.parent().map(|x| x.to_path_buf())))
            .or_else(|| st.fif_folder.as_ref().map(PathBuf::from)));
        let folder: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(start_folder));
        let folder_row = adw::ActionRow::builder()
            .title(crate::i18n::t("Ordner"))
            .subtitle(folder.borrow().as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| crate::i18n::t("– bitte wählen –").into()))
            .build();
        let pick = gtk::Button::builder().icon_name("folder-open-symbolic").valign(gtk::Align::Center).tooltip_text(crate::i18n::t("Ordner wählen")).build();
        pick.add_css_class("flat");
        folder_row.add_suffix(&pick);
        folder_row.set_activatable_widget(Some(&pick));
        let mode = adw::ComboRow::builder()
            .title(crate::i18n::t("Suchmodus"))
            .model(&gtk::StringList::new(&["Normal", crate::i18n::t("Erweitert (\\n, \\t, \\x…)"), crate::i18n::t("Regulärer Ausdruck")]))
            .selected(st.fif_mode.min(2))
            .build();
        let sub = adw::SwitchRow::builder().title(crate::i18n::t("Unterordner durchsuchen")).active(st.fif_subfolders).build();
        let case = adw::SwitchRow::builder().title(crate::i18n::t("Groß-/Kleinschreibung beachten")).active(st.fif_case).build();
        let word = adw::SwitchRow::builder().title(crate::i18n::t("Nur ganze Wörter")).active(st.fif_word).build();
        let dotall = adw::SwitchRow::builder()
            .title(crate::i18n::t("„.“ findet Zeilenumbruch"))
            .subtitle(crate::i18n::t("Nur bei regulären Ausdrücken"))
            .active(self.search_dotall.get())
            .build();
        let mode_now = mode.clone();
        let dot2 = dotall.clone();
        dot2.set_sensitive(mode_now.selected() == 2);
        mode.connect_selected_notify(move |m| dot2.set_sensitive(m.selected() == 2));
        let git = adw::SwitchRow::builder()
            .title(crate::i18n::t(".gitignore beachten"))
            .subtitle(crate::i18n::t("Ausgeschlossene Dateien überspringen; Binärdateien werden immer übersprungen"))
            .active(st.fif_gitignore)
            .build();
        let hidden = adw::SwitchRow::builder().title(crate::i18n::t("Versteckte Dateien und Ordner")).subtitle(crate::i18n::t("Namen, die mit „.“ beginnen")).active(st.fif_hidden).build();
        let group = adw::PreferencesGroup::new();
        for w in [what.upcast_ref::<gtk::Widget>(), with.upcast_ref(), filter.upcast_ref(), folder_row.upcast_ref(), mode.upcast_ref(), sub.upcast_ref(), hidden.upcast_ref(), case.upcast_ref(), word.upcast_ref(), dotall.upcast_ref(), git.upcast_ref()] {
            group.add(w);
        }
        filter.set_tooltip_text(Some(crate::i18n::t("Mehrere mit „;“ oder Leerzeichen trennen, „!“ schließt aus – z. B. *.txt;*.md;!*.min.js")));
        let page = adw::PreferencesPage::new();
        page.add(&group);
        // HIG: the main action as suggested button in the header bar
        let go = gtk::Button::builder().label(crate::i18n::t("Suchen")).build();
        // "Ersetzen …" never writes: it shows the preview first
        let rep = gtk::Button::builder().label(crate::i18n::t("Ersetzen …")).tooltip_text(crate::i18n::t("Zeigt zuerst eine Vorschau aller Änderungen")).build();
        if replace {
            rep.add_css_class("suggested-action");
        } else {
            go.add_css_class("suggested-action");
        }
        let cancel_btn = gtk::Button::builder().label(crate::i18n::t("Abbrechen")).build();
        let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
        header.pack_start(&cancel_btn);
        header.pack_end(&go);
        header.pack_end(&rep);
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&header);
        tv.set_content(Some(&page));
        let dialog = adw::Dialog::builder()
            .title(if replace { crate::i18n::t("In Dateien ersetzen") } else { crate::i18n::t("In Dateien suchen") })
            .content_width(560)
            .content_height(680)
            .child(&tv)
            .build();
        dialog.set_default_widget(Some(if replace { &rep } else { &go }));

        let update_go = {
            let (go, rep, what, folder) = (go.clone(), rep.clone(), what.clone(), folder.clone());
            Rc::new(move || {
                let ok = folder.borrow().is_some() && !what.text().is_empty();
                go.set_sensitive(ok);
                rep.set_sensitive(ok);
            })
        };
        update_go();
        let u = update_go.clone();
        what.connect_changed(move |_| u());
        let d2 = dialog.clone();
        cancel_btn.connect_clicked(move |_| {
            d2.close();
        });

        let (fr, w) = (folder_row.clone(), Rc::downgrade(self));
        let folder2 = folder.clone();
        let dialog2 = dialog.clone();
        let u = update_go.clone();
        pick.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            let fd = gtk::FileDialog::builder().title(crate::i18n::t("Ordner zum Durchsuchen")).modal(true).build();
            let (fr, folder3, u) = (fr.clone(), folder2.clone(), u.clone());
            let parent = dialog2.root().and_downcast::<gtk::Window>().unwrap_or_else(|| ed.window.clone().upcast());
            fd.select_folder(Some(&parent), None::<&gio::Cancellable>, move |r| {
                if let Some(p) = r.ok().and_then(|f| f.path()) {
                    fr.set_subtitle(&p.display().to_string());
                    *folder3.borrow_mut() = Some(p);
                    u();
                }
            });
        });
        let w = Rc::downgrade(self);
        let dialog3 = dialog.clone();
        let (what_signal, what_focus) = (what.clone(), what.clone());
        let with_focus = with.clone();
        let go2 = go.clone();
        let start = move |replacing: bool| {
            let Some(ed) = w.upgrade() else { return };
            if !go2.is_sensitive() {
                return;
            }
            let Some(root) = folder.borrow().clone() else { return };
            let q = Query {
                text: what.text().to_string(),
                mode: match mode.selected() {
                    1 => Mode::Extended,
                    2 => Mode::Regex,
                    _ => Mode::Normal,
                },
                case_sensitive: case.is_active(),
                whole_word: word.is_active(),
                dot_all: dotall.is_active(),
            };
            let opts = FolderOptions {
                subfolders: sub.is_active(),
                hidden: hidden.is_active(),
                gitignore: git.is_active(),
                filters: searchcore::parse_filters(&filter.text()),
            };
            {
                let mut s = ed.settings.borrow_mut();
                s.fif_filter = filter.text().to_string();
                s.fif_folder = Some(root.display().to_string());
                s.fif_mode = mode.selected();
                s.fif_subfolders = opts.subfolders;
                s.fif_case = q.case_sensitive;
                s.fif_word = q.whole_word;
                s.fif_gitignore = opts.gitignore;
                s.fif_hidden = opts.hidden;
                s.fif_replace = with.text().to_string();
            }
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            dialog3.close();
            if replacing {
                crate::replaceui::preview(&ed, root, q, with.text().to_string(), opts);
            } else {
                ed.run_find_in_files(root, q, opts);
            }
        };
        let s2 = start.clone();
        go.connect_clicked(move |_| s2(false));
        let s4 = start.clone();
        rep.connect_clicked(move |_| s4(true));
        let s3 = start.clone();
        what_signal.connect_entry_activated(move |_| s3(replace));
        dialog.present(Some(&self.window));
        if replace && !initial.is_empty() {
            with_focus.grab_focus();
        } else {
            what_focus.grab_focus();
        }
    }

    /// Runs the folder search in a worker thread; results arrive while it runs.
    pub fn run_find_in_files(self: &Rc<Self>, root: PathBuf, q: Query, opts: FolderOptions) {
        let re = match searchcore::build_regex(&q) {
            Ok(r) => r,
            Err(e) => {
                self.show_error(crate::i18n::t("Suche nicht möglich"), &e);
                return;
            }
        };
        self.remember_search(&q.text);
        self.results.cancel_running();
        let generation = self.results.generation.get() + 1;
        self.results.generation.set(generation);
        self.results.begin_search(&crate::tr!("{} in {}", describe_query(&q), root.display()));
        self.results.info.set_label(&crate::tr!("Suche „{}“ in {} …", q.text, root.display()));
        self.results.stop.set_visible(true);
        self.results.show();
        let cancel = Arc::new(AtomicBool::new(false));
        *self.results.cancel.borrow_mut() = Some(cancel.clone());

        enum Msg {
            Hits(FileHits),
            Done(Result<Summary, String>),
        }
        let (tx, rx) = async_channel::unbounded::<Msg>();
        let root2 = root.clone();
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let r = searchcore::search_folder(&root2, &re, &opts, &cancel, move |h| {
                let _ = tx2.send_blocking(Msg::Hits(h));
            });
            let _ = tx.send_blocking(Msg::Done(r));
        });
        let ed = Rc::downgrade(self);
        let text = q.text.clone();
        glib::spawn_future_local(async move {
            let (mut files, mut total) = (0usize, 0usize);
            while let Ok(msg) = rx.recv().await {
                let Some(ed) = ed.upgrade() else { return };
                if ed.results.generation.get() != generation {
                    return; // a newer search replaced this one
                }
                match msg {
                    Msg::Hits(h) => {
                        files += 1;
                        let label = h.path.strip_prefix(&root).map(|p| p.display().to_string()).unwrap_or_else(|_| h.path.display().to_string());
                        total += ed.add_results_stepwise(&label, Target::File(h.path), h.hits, generation).await;
                        ed.results.info.set_label(&crate::tr!("Suche „{text}“ … {hits} {in_files}", hits = crate::trn!(total, "{} Treffer", "{} Treffer", total), in_files = crate::trn!(files, "in {} Datei", "in {} Dateien", files)));
                    }
                    Msg::Done(r) => {
                        ed.results.stop.set_visible(false);
                        ed.results.cancel.borrow_mut().take();
                        match r {
                            Ok(s) => {
                                let mut msg = crate::tr!("„{text}“: {hits} {in_files}", hits = crate::trn!(total, "{} Treffer", "{} Treffer", total), in_files = crate::trn!(s.files_searched, "in {} von {} Datei", "in {} von {} Dateien", files, s.files_searched));
                                if s.files_skipped > 0 {
                                    msg.push_str(&crate::tr!(" · {} übersprungen (binär/zu groß)", s.files_skipped));
                                }
                                if s.cancelled {
                                    msg.push_str(crate::i18n::t(" · abgebrochen"));
                                }
                                // issue #36: the limit of the file search (20 000), not that of
                                // the result list (100 000)
                                if s.limit_reached {
                                    msg.push_str(&crate::tr!(" · nach {} Treffern beendet", searchcore::MAX_MATCHES));
                                } else if ed.results.truncated.get() {
                                    msg.push_str(&crate::tr!(" · nach {} Treffern beendet", MAX_RESULTS));
                                }
                                if !s.errors.is_empty() {
                                    msg.push_str(&crate::tr!(" · {} mit Fehler: {}", s.errors.len(), s.errors.join(" · ")));
                                    ed.results.info.set_tooltip_text(Some(&s.errors.join("\n")));
                                } else {
                                    ed.results.info.set_tooltip_text(None);
                                }
                                ed.results.info.set_label(&msg);
                                ed.results.finish_search(&msg);
                            }
                            Err(e) => ed.show_error(crate::i18n::t("Suche in Dateien fehlgeschlagen"), &e),
                        }
                        return;
                    }
                }
            }
        });
    }

    /// Search history (newest first, at most 20).
    pub fn remember_search(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut s = self.settings.borrow_mut();
        s.search_history.retain(|t| t != text);
        s.search_history.insert(0, text.to_string());
        s.search_history.truncate(20);
        self.search_history_pos.set(None);
    }

    /// Up/Down in the search field walk through the history.
    pub fn search_history_step(&self, older: bool) {
        let hist = self.settings.borrow().search_history.clone();
        if hist.is_empty() {
            return;
        }
        let pos = match (self.search_history_pos.get(), older) {
            (None, true) => Some(0),
            (None, false) => None,
            (Some(i), true) => Some((i + 1).min(hist.len() - 1)),
            (Some(0), false) => None,
            (Some(i), false) => Some(i - 1),
        };
        self.search_history_pos.set(pos);
        let text = pos.map(|i| hist[i].clone()).unwrap_or_default();
        self.search_entry.set_text(&text);
        self.search_entry.set_position(-1);
    }
}
