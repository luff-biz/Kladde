// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like the JSON Viewer plugin of Notepad++): a page of the sidebar
//! with the tree of the current JSON document – objects, arrays and values
//! with a type symbol; a click jumps to the place; a filter (keys and
//! values); „Pfad kopieren“ copies the JSONPath ($.a.b[2]). The document is
//! read again 0.5 s after a change, in a worker thread, with limits (200 000
//! nodes, depth 200, 2 s); invalid JSON shows the place of the error.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

pub const MAX_NODES: usize = 200_000;
pub const MAX_DEPTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Object,
    Array,
    Str,
    Num,
    Bool,
    Null,
}

impl Kind {
    pub fn symbol(self) -> &'static str {
        match self {
            Kind::Object => "{}",
            Kind::Array => "[]",
            Kind::Str => "\"\"",
            Kind::Num => "#",
            Kind::Bool => "✓",
            Kind::Null => "∅",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    /// the key in its object, or the index in its array (None: the root)
    pub key: Option<String>,
    pub index: Option<usize>,
    pub kind: Kind,
    /// the value as text (shortened), "" for objects and arrays
    pub value: String,
    /// byte offset of the value in the text
    pub start: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JsonError {
    pub pos: usize,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// stopped at a limit (nodes, depth, time)
    pub cut: bool,
}

struct P<'a> {
    b: &'a [u8],
    s: &'a str,
    i: usize,
    tree: Tree,
    until: Option<Instant>,
    steps: u32,
}

fn err_at(s: &str, pos: usize, message: impl Into<String>) -> JsonError {
    let pos = pos.min(s.len());
    let mut p = pos;
    while !s.is_char_boundary(p) {
        p -= 1;
    }
    let before = &s[..p];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map(|l| l.chars().count()).unwrap_or(0) + 1;
    JsonError { pos, line, column, message: message.into() }
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn fail(&self, m: &str) -> JsonError {
        err_at(self.s, self.i, m)
    }
    fn string(&mut self) -> Result<String, JsonError> {
        // at the opening quote
        self.i += 1;
        let mut out = String::new();
        loop {
            let Some(&c) = self.b.get(self.i) else { return Err(self.fail(crate::i18n::t("Zeichenkette ohne Ende"))) };
            match c {
                b'"' => {
                    self.i += 1;
                    return Ok(out);
                }
                b'\\' => {
                    let Some(&e) = self.b.get(self.i + 1) else { return Err(self.fail(crate::i18n::t("Zeichenkette ohne Ende"))) };
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = self.s.get(self.i + 2..self.i + 6).ok_or_else(|| self.fail(crate::i18n::t("Ungültige \\u-Folge")))?;
                            let v = u32::from_str_radix(hex, 16).map_err(|_| self.fail(crate::i18n::t("Ungültige \\u-Folge")))?;
                            out.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                            self.i += 4;
                        }
                        _ => return Err(self.fail(crate::i18n::t("Ungültige Escape-Folge"))),
                    }
                    self.i += 2;
                }
                c if c < 0x20 => return Err(self.fail(crate::i18n::t("Steuerzeichen in einer Zeichenkette"))),
                _ => {
                    // a whole UTF-8 character
                    let start = self.i;
                    self.i += 1;
                    while self.i < self.b.len() && (self.b[self.i] & 0xC0) == 0x80 {
                        self.i += 1;
                    }
                    if out.len() < 4096 {
                        out.push_str(&self.s[start..self.i]);
                    }
                }
            }
        }
    }
    /// Reads over a whole object/array (at its "{" or "[") – iteratively,
    /// checking brackets and strings.
    fn skip_nested(&mut self) -> Result<(), JsonError> {
        let mut stack: Vec<u8> = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.i) else { return Err(self.fail(crate::i18n::t("Unerwartetes Ende"))) };
            match c {
                b'{' => stack.push(b'}'),
                b'[' => stack.push(b']'),
                b'}' | b']' => {
                    if stack.pop() != Some(c) {
                        return Err(self.fail(crate::i18n::t("Klammer passt nicht")));
                    }
                    if stack.is_empty() {
                        self.i += 1;
                        return Ok(());
                    }
                }
                b'"' => {
                    self.string()?;
                    continue;
                }
                _ => {}
            }
            self.i += 1;
        }
    }

    fn add(&mut self, n: Node) -> Option<usize> {
        if self.tree.nodes.len() >= MAX_NODES {
            self.tree.cut = true;
            return None;
        }
        let k = self.tree.nodes.len();
        if let Some(p) = n.parent {
            self.tree.nodes[p].children.push(k);
        }
        self.tree.nodes.push(n);
        Some(k)
    }
    fn value(&mut self, key: Option<String>, index: Option<usize>, parent: Option<usize>, depth: usize) -> Result<(), JsonError> {
        self.steps += 1;
        if self.steps % 4096 == 0 && self.until.is_some_and(|u| Instant::now() > u) {
            self.tree.cut = true;
        }
        self.ws();
        let start = self.i;
        let Some(&c) = self.b.get(self.i) else { return Err(self.fail(crate::i18n::t("Wert erwartet"))) };
        let keep = !self.tree.cut;
        let mk = |kind, value: String| Node { key: key.clone(), index, kind, value, start, parent, children: Vec::new() };
        match c {
            b'{' | b'[' => {
                let obj = c == b'{';
                if depth >= MAX_DEPTH {
                    // deeper than the limit: read over it without going deeper (no
                    // recursion – hostile nesting can't overflow the stack)
                    self.tree.cut = true;
                    return self.skip_nested();
                }
                let me = if keep && depth < MAX_DEPTH { self.add(mk(if obj { Kind::Object } else { Kind::Array }, String::new())) } else { None };
                self.i += 1;
                self.ws();
                let close = if obj { b'}' } else { b']' };
                if self.b.get(self.i) == Some(&close) {
                    self.i += 1;
                    return Ok(());
                }
                let mut n = 0;
                loop {
                    self.ws();
                    if obj {
                        if self.b.get(self.i) != Some(&b'"') {
                            return Err(self.fail(crate::i18n::t("Schlüssel (in Anführungszeichen) erwartet")));
                        }
                        let k = self.string()?;
                        self.ws();
                        if self.b.get(self.i) != Some(&b':') {
                            return Err(self.fail(crate::i18n::t("„:“ erwartet")));
                        }
                        self.i += 1;
                        self.value(Some(k), None, me, depth + 1)?;
                    } else {
                        self.value(None, Some(n), me, depth + 1)?;
                    }
                    n += 1;
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(&x) if x == close => {
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(self.fail(if obj { crate::i18n::t("„,“ oder „}“ erwartet") } else { crate::i18n::t("„,“ oder „]“ erwartet") })),
                    }
                }
            }
            b'"' => {
                let v = self.string()?;
                if keep {
                    let shown: String = v.chars().take(200).collect();
                    self.add(mk(Kind::Str, shown));
                }
                Ok(())
            }
            b't' | b'f' | b'n' => {
                let (word, kind) = match c {
                    b't' => ("true", Kind::Bool),
                    b'f' => ("false", Kind::Bool),
                    _ => ("null", Kind::Null),
                };
                if !self.s[self.i..].starts_with(word) {
                    return Err(self.fail(crate::i18n::t("Unbekanntes Wort")));
                }
                self.i += word.len();
                if keep {
                    self.add(mk(kind, word.to_string()));
                }
                Ok(())
            }
            b'-' | b'0'..=b'9' => {
                while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let t = &self.s[start..self.i];
                if t.parse::<f64>().is_err() {
                    return Err(err_at(self.s, start, crate::i18n::t("Ungültige Zahl")));
                }
                if keep {
                    self.add(mk(Kind::Num, t.chars().take(60).collect()));
                }
                Ok(())
            }
            _ => Err(self.fail(crate::i18n::t("Wert erwartet"))),
        }
    }
}

/// The tree of `text` (Err: the first error with its place).
pub fn parse(text: &str, until: Option<Instant>) -> Result<Tree, JsonError> {
    let mut p = P { b: text.as_bytes(), s: text, i: 0, tree: Tree::default(), until, steps: 0 };
    // a byte order mark
    if text.starts_with('\u{feff}') {
        p.i = 3;
    }
    p.value(None, None, None, 0)?;
    p.ws();
    if p.i < p.b.len() {
        return Err(p.fail(crate::i18n::t("Text nach dem Ende des JSON-Werts")));
    }
    Ok(p.tree)
}

/// The JSONPath of node `k` ($.a.b[2]['x y']).
pub fn path(tree: &Tree, k: usize) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = Some(k);
    while let Some(i) = cur {
        let n = &tree.nodes[i];
        if let Some(key) = &n.key {
            let plain = !key.is_empty() && key.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && key.chars().all(|c| c.is_alphanumeric() || c == '_');
            parts.push(if plain { format!(".{key}") } else { format!("['{}']", key.replace('\\', "\\\\").replace('\'', "\\'")) });
        } else if let Some(ix) = n.index {
            parts.push(format!("[{ix}]"));
        }
        cur = n.parent;
    }
    parts.reverse();
    format!("${}", parts.concat())
}

/// The row text of a node.
pub fn label(n: &Node) -> String {
    let name = match (&n.key, n.index) {
        (Some(k), _) => k.clone(),
        (None, Some(i)) => format!("[{i}]"),
        _ => "$".to_string(),
    };
    match n.kind {
        Kind::Object | Kind::Array => format!("{} {name} ({})", n.kind.symbol(), n.children.len()),
        _ => format!("{} {name}: {}", n.kind.symbol(), n.value.replace('\n', "⏎")),
    }
}

// ---------------------------------------------------------------------------
// the sidebar page
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    tree: Option<Rc<Tree>>,
    /// the text the tree was made of (for byte → character offsets)
    text: Rc<String>,
    doc: Option<u32>,
    generation: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct Page {
    root: gtk::Box,
    info: gtk::Label,
    filter: gtk::SearchEntry,
    selection: gtk::SingleSelection,
}

fn whether_json(d: &crate::document::Document) -> bool {
    d.language_id().as_deref() == Some("json") || d.title().to_lowercase().ends_with(".json")
}

/// The model of the tree (or of the filtered flat list).
fn model(tree: &Rc<Tree>, filter: &str) -> gio::ListModel {
    let f = filter.to_lowercase();
    if !f.is_empty() {
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        for (k, n) in tree.nodes.iter().enumerate() {
            if n.key.as_deref().is_some_and(|x| x.to_lowercase().contains(&f)) || n.value.to_lowercase().contains(&f) {
                store.append(&glib::BoxedAnyObject::new(k));
                if store.n_items() >= 5000 {
                    break;
                }
            }
        }
        return store.upcast();
    }
    let root = gio::ListStore::new::<glib::BoxedAnyObject>();
    if !tree.nodes.is_empty() {
        root.append(&glib::BoxedAnyObject::new(0usize));
    }
    let t = tree.clone();
    let tl = gtk::TreeListModel::new(root, false, false, move |item| {
        let k = *item.downcast_ref::<glib::BoxedAnyObject>()?.borrow::<usize>();
        let n = t.nodes.get(k)?;
        if n.children.is_empty() {
            return None;
        }
        let s = gio::ListStore::new::<glib::BoxedAnyObject>();
        for c in &n.children {
            s.append(&glib::BoxedAnyObject::new(*c));
        }
        Some(s.upcast())
    });
    tl.upcast()
}

/// The node of a row of the list (tree or filtered).
fn node_of(obj: &glib::Object) -> Option<usize> {
    let o = match obj.downcast_ref::<gtk::TreeListRow>() {
        Some(r) => r.item()?,
        None => obj.clone(),
    };
    let b = o.downcast_ref::<glib::BoxedAnyObject>()?;
    let k = *b.borrow::<usize>();
    Some(k)
}

fn show(tree: Option<Rc<Tree>>) {
    let Some(p) = PAGE.with(|p| p.borrow().clone()) else { return };
    let m: gio::ListModel = match &tree {
        Some(t) => model(t, &p.filter.text()),
        None => gio::ListStore::new::<glib::BoxedAnyObject>().upcast(),
    };
    p.selection.set_model(Some(&m));
}

/// Jumps to node `k` in the current document.
fn jump(ed: &Rc<Editor>, k: usize) {
    let (tree, text, doc) = STATE.with(|s| {
        let s = s.borrow();
        (s.tree.clone(), s.text.clone(), s.doc)
    });
    let (Some(tree), Some(d)) = (tree, ed.current()) else { return };
    if Some(d.id) != doc {
        return;
    }
    let Some(n) = tree.nodes.get(k) else { return };
    let mut at = n.start.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let chars = text[..at].chars().count() as i32;
    d.buffer.place_cursor(&d.buffer.iter_at_offset(chars));
    d.scroll_to_cursor();
}

/// Reads the current document again (0.5 s after a change, in a thread).
pub fn schedule(ed: &Rc<Editor>) {
    let Some(p) = PAGE.with(|p| p.borrow().clone()) else { return };
    if !p.root.is_mapped() {
        return;
    }
    let Some(d) = ed.current() else { return };
    if !whether_json(&d) {
        STATE.with(|s| *s.borrow_mut() = State::default());
        p.info.set_label(crate::i18n::t("Kein JSON-Dokument (Sprache JSON oder Endung .json)"));
        show(None);
        return;
    }
    let gen = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.generation += 1;
        s.generation
    });
    let (id, w) = (d.id, Rc::downgrade(ed));
    glib::timeout_add_local_once(Duration::from_millis(500), move || {
        if STATE.with(|s| s.borrow().generation) != gen {
            return;
        }
        let Some(ed) = w.upgrade() else { return };
        let Some(d) = ed.current().filter(|d| d.id == id) else { return };
        let text = Rc::new(d.text());
        let t2 = text.to_string();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let _ = tx.send_blocking(parse(&t2, Some(Instant::now() + Duration::from_secs(2))));
        });
        glib::spawn_future_local(async move {
            let Ok(r) = rx.recv().await else { return };
            if STATE.with(|s| s.borrow().generation) != gen {
                return;
            }
            let Some(p) = PAGE.with(|p| p.borrow().clone()) else { return };
            match r {
                Ok(tree) => {
                    let tree = Rc::new(tree);
                    p.info.set_label(&if tree.cut {
                        crate::tr!("{} Knoten – gekürzt (Grenze: {} Knoten, Tiefe {}, 2 s)", tree.nodes.len(), MAX_NODES, MAX_DEPTH)
                    } else {
                        crate::trn!(tree.nodes.len(), "{} Knoten", "{} Knoten", tree.nodes.len())
                    });
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.tree = Some(tree.clone());
                        s.text = text;
                        s.doc = Some(id);
                    });
                    show(Some(tree));
                }
                Err(e) => {
                    p.info.set_label(&crate::tr!("Ungültiges JSON in Zeile {}, Spalte {}: {}", e.line, e.column, e.message));
                    STATE.with(|s| {
                        let mut s = s.borrow_mut();
                        s.tree = Some(Rc::new(Tree { nodes: vec![Node { key: None, index: None, kind: Kind::Null, value: crate::tr!("Fehler: {}", e.message), start: e.pos, parent: None, children: Vec::new() }], cut: false }));
                        s.text = text;
                        s.doc = Some(id);
                    });
                    show(STATE.with(|s| s.borrow().tree.clone()));
                }
            }
        });
    });
}

/// (checks) the tree shown now.
#[allow(dead_code)]
pub fn current_tree() -> Option<Rc<Tree>> {
    STATE.with(|s| s.borrow().tree.clone())
}

/// (checks) the rows of the list now.
#[allow(dead_code)]
pub fn rows() -> u32 {
    PAGE.with(|p| p.borrow().as_ref().map(|p| p.selection.n_items()).unwrap_or(0))
}

/// (checks) jumps to node `k`.
#[allow(dead_code)]
pub fn jump_to(ed: &Rc<Editor>, k: usize) {
    jump(ed, k);
}

/// The sidebar page.
pub fn build_page(ed: &Rc<Editor>) -> gtk::Box {
    let filter = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Schlüssel oder Wert filtern")).margin_start(6).margin_end(6).build();
    let info = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["dimmed", "caption"]).margin_start(12).margin_end(12).build();
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let label = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build();
        let exp = gtk::TreeExpander::new();
        exp.set_child(Some(&label));
        item.set_child(Some(&exp));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let Some(exp) = item.child().and_downcast::<gtk::TreeExpander>() else { return };
        let obj = item.item();
        exp.set_list_row(obj.as_ref().and_then(|o| o.downcast_ref::<gtk::TreeListRow>()));
        let Some(k) = obj.as_ref().and_then(node_of) else { return };
        let text = STATE.with(|s| s.borrow().tree.as_ref().and_then(|t| t.nodes.get(k).map(label))).unwrap_or_default();
        if let Some(l) = exp.child().and_downcast::<gtk::Label>() {
            l.set_text(&text);
        }
    });
    let selection = gtk::SingleSelection::new(None::<gio::ListModel>);
    let list = gtk::ListView::builder().model(&selection).factory(&factory).css_classes(["navigation-sidebar"]).build();
    list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("JSON-Baum"))]);
    let w = Rc::downgrade(ed);
    list.connect_activate(move |lv, pos| {
        let (Some(ed), Some(m)) = (w.upgrade(), lv.model()) else { return };
        if let Some(k) = m.item(pos).as_ref().and_then(node_of) {
            jump(&ed, k);
        }
    });
    let copy = gtk::Button::builder().icon_name("edit-copy-symbolic").tooltip_text(crate::i18n::t("Pfad kopieren (JSONPath)")).css_classes(["flat"]).build();
    copy.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Pfad kopieren (JSONPath)"))]);
    {
        let (w, sel) = (Rc::downgrade(ed), selection.clone());
        copy.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            let Some(k) = sel.selected_item().as_ref().and_then(node_of) else { return };
            if let Some(t) = STATE.with(|s| s.borrow().tree.clone()) {
                let p = path(&t, k);
                crate::cliphist::copy_text(&ed.window, &p);
                ed.toast(&crate::tr!("Kopiert: {p}"));
            }
        });
    }
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    top.append(&filter);
    filter.set_hexpand(true);
    top.append(&copy);
    top.set_margin_end(6);
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.append(&top);
    root.append(&info);
    root.append(&scroll);
    {
        let debounce: Rc<Cell<u64>> = Rc::new(Cell::new(0));
        filter.connect_search_changed(move |_| {
            debounce.set(debounce.get() + 1);
            let (d2, g) = (debounce.clone(), debounce.get());
            glib::timeout_add_local_once(Duration::from_millis(200), move || {
                if d2.get() == g {
                    show(STATE.with(|s| s.borrow().tree.clone()));
                }
            });
        });
    }
    {
        let w = Rc::downgrade(ed);
        root.connect_map(move |_| {
            if let Some(ed) = w.upgrade() {
                schedule(&ed);
            }
        });
    }
    PAGE.with(|p| *p.borrow_mut() = Some(Page { root: root.clone(), info, filter, selection }));
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_paths_and_errors() {
        let t = parse("{\"a\": {\"b\": [1, true, null, \"x\"]}, \"c d\": -1.5e3}", None).unwrap();
        assert_eq!(t.nodes.len(), 8);
        let x = t.nodes.iter().position(|n| n.value == "x").unwrap();
        assert_eq!(path(&t, x), "$.a.b[3]");
        let cd = t.nodes.iter().position(|n| n.key.as_deref() == Some("c d")).unwrap();
        assert_eq!(path(&t, cd), "$['c d']");
        assert_eq!(t.nodes[x].start, "{\"a\": {\"b\": [1, true, null, ".len());
        assert_eq!(label(&t.nodes[cd]), "# c d: -1.5e3");
        let e = parse("{\n  \"a\": 1,\n  \"b\" 2\n}", None).unwrap_err();
        assert_eq!((e.line, e.column), (3, 7), "{e:?}");
        assert!(parse("[1, 2] x", None).is_err() && parse("\"\\u00e4\"", None).is_ok());
        // limits: depth and nodes
        let deep = "[".repeat(1_000_000) + &"]".repeat(1_000_000);
        let t = parse(&deep, None).unwrap();
        assert!(t.cut && t.nodes.len() <= MAX_DEPTH + 1);
        let many = format!("[{}]", vec!["1"; MAX_NODES + 10].join(","));
        let t = parse(&many, None).unwrap();
        assert!(t.cut && t.nodes.len() == MAX_NODES);
    }
}
