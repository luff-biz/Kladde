// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like Notepad++'s contextMenu.xml): the context menu of the text
//! is the person's choice – Einstellungen → Kontextmenü. Entries are commands
//! of the command table, saved macros and saved commands of „Ausführen“ (only
//! while Ausführen is switched on, and then only through Ausführen's own
//! action with its own checks), separators and submenus; order freely,
//! „Zurücksetzen“ brings Kladde++'s own menu back. One menu object is shared by
//! every view and filled anew on a change. Commands that change the security
//! rules themselves (switching Ausführen on, the AI interface) are not offered.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde::{Deserialize, Serialize};

use crate::editor::Editor;

/// One entry of the menu.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Item {
    Command { action: String },
    Macro { index: usize },
    Run { index: usize },
    Separator,
    Submenu { label: String, items: Vec<Item> },
}

/// At most this many entries (all levels) and levels of submenus.
pub const MAX_ITEMS: usize = 300;
pub const MAX_DEPTH: usize = 3;

/// Whether `action` may stand in the context menu (never the commands that
/// change Ausführen or the AI interface, never Ausführen's commands directly).
pub fn allowed(action: &str) -> bool {
    !crate::runner::is_run_action(action) && !action.starts_with("mcp") && crate::shortcuts::ACTIONS.iter().any(|(a, _, _)| *a == action)
}

fn cmd(a: &str) -> Item {
    Item::Command { action: a.to_string() }
}

/// Kladde++'s own menu (as before Paket H).
pub fn default_items() -> Vec<Item> {
    vec![
        Item::Submenu { label: "Stil-Markierung setzen".into(), items: (1..=5).map(|i| cmd(&format!("mark-{i}"))).collect() },
        Item::Submenu { label: "Stil-Markierung entfernen".into(), items: (1..=5).map(|i| cmd(&format!("unmark-{i}"))).collect() },
        cmd("clear-marks"),
        Item::Separator,
        cmd("toggle-comment"),
        cmd("block-comment"),
        cmd("uppercase"),
        cmd("lowercase"),
        Item::Separator,
        Item::Submenu { label: "Bei Auswahl".into(), items: vec![cmd("open-selected-file"), cmd("open-containing-folder"), cmd("search-internet")] },
        Item::Separator,
        cmd("find"),
        cmd("mark-dialog"),
    ]
}

/// How many entries `items` has (all levels).
pub fn count(items: &[Item]) -> usize {
    items.iter().map(|i| 1 + if let Item::Submenu { items, .. } = i { count(items) } else { 0 }).sum()
}

/// The label of a command (translated).
pub fn command_label(action: &str) -> String {
    crate::shortcuts::ACTIONS.iter().find(|(a, _, _)| *a == action).map(|(_, l, _)| crate::i18n::t_owned(l)).unwrap_or_else(|| action.to_string())
}

/// The menu for `items`: separators start a new section. `macros`/`runs`:
/// the names of the saved macros / commands; `run_on`: Ausführen switched on.
pub fn build(items: &[Item], macros: &[String], runs: &[String], run_on: bool, depth: usize) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    for it in items {
        match it {
            Item::Separator => {
                if section.n_items() > 0 {
                    menu.append_section(None, &section);
                    section = gio::Menu::new();
                }
            }
            Item::Command { action } if allowed(action) => section.append(Some(&command_label(action)), Some(&format!("win.{action}"))),
            Item::Command { .. } => {}
            Item::Macro { index } => {
                if let Some(n) = macros.get(*index) {
                    let mi = gio::MenuItem::new(Some(n), None);
                    mi.set_action_and_target_value(Some("win.macro-saved"), Some(&(*index as i32).to_variant()));
                    section.append_item(&mi);
                }
            }
            Item::Run { index } => {
                if let (true, Some(n)) = (run_on, runs.get(*index)) {
                    let mi = gio::MenuItem::new(Some(n), None);
                    mi.set_action_and_target_value(Some("win.run-saved"), Some(&(*index as i32).to_variant()));
                    section.append_item(&mi);
                }
            }
            Item::Submenu { label, items } => {
                if depth < MAX_DEPTH {
                    let sub = build(items, macros, runs, run_on, depth + 1);
                    if sub.n_items() > 0 {
                        section.append_submenu(Some(&crate::i18n::t_owned(label)), &sub);
                    }
                }
            }
        }
    }
    if section.n_items() > 0 {
        menu.append_section(None, &section);
    }
    menu
}

thread_local! {
    /// the one menu every view shows (filled anew on a change)
    static SHARED: RefCell<Option<gio::Menu>> = const { RefCell::new(None) };
}

fn fill(target: &gio::Menu) {
    target.remove_all();
    let (items, macros, runs, run_on) = match crate::fileio::the_editor() {
        Some(ed) => {
            let s = ed.settings.borrow();
            (
                s.context_menu.clone().unwrap_or_else(default_items),
                s.saved_macros.iter().map(|m| m.name.clone()).collect::<Vec<_>>(),
                s.run_commands.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                s.run_enabled,
            )
        }
        None => (default_items(), Vec::new(), Vec::new(), false),
    };
    let built = build(&items, &macros, &runs, run_on, 0);
    for i in 0..built.n_items() {
        if let Some(sec) = built.item_link(i, "section") {
            target.append_section(None, &sec);
        }
    }
}

/// The menu of the views (Kladde++'s part of the text's context menu).
pub fn menu() -> gio::Menu {
    SHARED.with(|s| {
        if let Some(m) = s.borrow().as_ref() {
            return m.clone();
        }
        let m = gio::Menu::new();
        fill(&m);
        *s.borrow_mut() = Some(m.clone());
        m
    })
}

/// After a change of the menu, the macros or Ausführen.
pub fn refresh() {
    if let Some(m) = SHARED.with(|s| s.borrow().clone()) {
        fill(&m);
    }
}

// ---------------------------------------------------------------------------
// the preferences page
// ---------------------------------------------------------------------------

/// Where an entry is: indices from the top level down.
type PathIx = Vec<usize>;

fn flatten(items: &[Item], depth: usize, prefix: &PathIx, out: &mut Vec<(PathIx, usize, String)>) {
    for (i, it) in items.iter().enumerate() {
        let mut p = prefix.clone();
        p.push(i);
        let label = match it {
            Item::Command { action } => command_label(action),
            Item::Macro { index } => crate::tr!("Makro {}", index + 1),
            Item::Run { index } => crate::tr!("Ausführen: gespeicherter Befehl {}", index + 1),
            Item::Separator => "──────────".to_string(),
            Item::Submenu { label, .. } => format!("▸ {}", crate::i18n::t_owned(label)),
        };
        out.push((p.clone(), depth, label));
        if let Item::Submenu { items, .. } = it {
            flatten(items, depth + 1, &p, out);
        }
    }
}

fn list_at<'a>(items: &'a mut Vec<Item>, path: &[usize]) -> Option<&'a mut Vec<Item>> {
    let mut cur = items;
    for i in path {
        match cur.get_mut(*i) {
            Some(Item::Submenu { items, .. }) => cur = items,
            _ => return None,
        }
    }
    Some(cur)
}

/// Inserts `item` after the selected entry (into a selected submenu: at its end).
pub fn insert_at(items: &mut Vec<Item>, selected: Option<&[usize]>, item: Item) -> bool {
    if count(items) >= MAX_ITEMS {
        return false;
    }
    match selected {
        None => {
            items.push(item);
            true
        }
        Some(p) if p.is_empty() => {
            items.push(item);
            true
        }
        Some(p) => {
            let (last, parent) = (p[p.len() - 1], &p[..p.len() - 1]);
            let Some(list) = list_at(items, parent) else { return false };
            if let Some(Item::Submenu { items: sub, .. }) = list.get_mut(last) {
                if p.len() < MAX_DEPTH {
                    sub.push(item);
                    return true;
                }
            }
            let at = (last + 1).min(list.len());
            list.insert(at, item);
            true
        }
    }
}

/// Removes the entry at `p`.
pub fn remove_at(items: &mut Vec<Item>, p: &[usize]) -> bool {
    let Some((last, parent)) = p.split_last() else { return false };
    let Some(list) = list_at(items, parent) else { return false };
    if *last < list.len() {
        list.remove(*last);
        true
    } else {
        false
    }
}

/// Moves the entry at `p` up (-1) or down (+1) within its list; the new path.
pub fn move_at(items: &mut Vec<Item>, p: &[usize], by: i32) -> Option<PathIx> {
    let (last, parent) = p.split_last()?;
    let list = list_at(items, parent)?;
    let to = *last as i32 + by;
    if to < 0 || to as usize >= list.len() {
        return None;
    }
    list.swap(*last, to as usize);
    let mut n = parent.to_vec();
    n.push(to as usize);
    Some(n)
}

/// Einstellungen → Kontextmenü.
pub fn preferences_page(ed: &Rc<Editor>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Kontextmenü")).icon_name("open-menu-symbolic").name("context-menu").build();
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Kontextmenü des Textes"))
        .description(crate::i18n::t("Wie contextMenu.xml in Notepad++: Befehle, Makros, gespeicherte Ausführen-Befehle (nur wenn Ausführen an ist), Trenner und Untermenüs. Ein Eintrag wird hinter dem gewählten eingefügt – ist ein Untermenü gewählt, in das Untermenü."))
        .build();
    let items: Rc<RefCell<Vec<Item>>> = Rc::new(RefCell::new(ed.settings.borrow().context_menu.clone().unwrap_or_else(default_items)));
    let selected: Rc<RefCell<Option<PathIx>>> = Rc::new(RefCell::new(None));
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::Single).build();
    list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Einträge des Kontextmenüs"))]);
    let paths: Rc<RefCell<Vec<PathIx>>> = Rc::new(RefCell::new(Vec::new()));
    let redraw: Rc<dyn Fn()> = {
        let (list, items, paths, selected, w) = (list.clone(), items.clone(), paths.clone(), selected.clone(), Rc::downgrade(ed));
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let mut flat = Vec::new();
            flatten(&items.borrow(), 0, &Vec::new(), &mut flat);
            *paths.borrow_mut() = flat.iter().map(|(p, _, _)| p.clone()).collect();
            for (p, depth, label) in &flat {
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(label).as_str()).build();
                row.set_margin_start(*depth as i32 * 24);
                list.append(&row);
                if selected.borrow().as_ref() == Some(p) {
                    list.select_row(Some(&row));
                }
            }
            if let Some(ed) = w.upgrade() {
                ed.settings.borrow_mut().context_menu = Some(items.borrow().clone());
                if !ed.screenshot_mode {
                    ed.settings.borrow().save();
                }
                refresh();
            }
        })
    };
    {
        let (paths, selected) = (paths.clone(), selected.clone());
        list.connect_row_selected(move |_, row| {
            *selected.borrow_mut() = row.and_then(|r| paths.borrow().get(r.index() as usize).cloned());
        });
    }
    // what can be added
    let commands: Vec<(String, String)> = {
        let mut v: Vec<(String, String)> = crate::shortcuts::ACTIONS.iter().filter(|(a, _, _)| allowed(a)).map(|(a, l, _)| (a.to_string(), crate::i18n::t_owned(l))).collect();
        v.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        v.dedup_by(|a, b| a.0 == b.0);
        v
    };
    let labels: Vec<String> = commands.iter().map(|(_, l)| l.clone()).collect();
    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let pick = adw::ComboRow::builder().title(crate::i18n::t("Befehl")).model(&gtk::StringList::new(&refs)).enable_search(true).build();
    pick.set_expression(Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), None::<gtk::Expression>, "string")));
    let add_cmd = gtk::Button::builder().label(crate::i18n::t("Hinzufügen")).valign(gtk::Align::Center).build();
    pick.add_suffix(&add_cmd);
    {
        let (items, selected, redraw, pick) = (items.clone(), selected.clone(), redraw.clone(), pick.clone());
        add_cmd.connect_clicked(move |_| {
            if let Some((a, _)) = commands.get(pick.selected() as usize) {
                let ok = insert_at(&mut items.borrow_mut(), selected.borrow().as_deref(), cmd(a));
                if ok {
                    redraw();
                }
            }
        });
    }
    let (macros, runs, run_on) = {
        let s = ed.settings.borrow();
        (s.saved_macros.iter().map(|m| m.name.clone()).collect::<Vec<_>>(), s.run_commands.iter().map(|c| c.name.clone()).collect::<Vec<_>>(), s.run_enabled)
    };
    let others = adw::PreferencesGroup::new();
    let add_row = |title: String, choices: Vec<String>, make: fn(usize) -> Item| {
        let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
        let row = adw::ComboRow::builder().title(glib::markup_escape_text(&title).as_str()).model(&gtk::StringList::new(&refs)).build();
        let b = gtk::Button::builder().label(crate::i18n::t("Hinzufügen")).valign(gtk::Align::Center).sensitive(!choices.is_empty()).build();
        row.add_suffix(&b);
        let (items, selected, redraw, r2) = (items.clone(), selected.clone(), redraw.clone(), row.clone());
        b.connect_clicked(move |_| {
            if insert_at(&mut items.borrow_mut(), selected.borrow().as_deref(), make(r2.selected() as usize)) {
                redraw();
            }
        });
        row
    };
    others.add(&add_row(crate::i18n::t("Makro").to_string(), macros, |i| Item::Macro { index: i }));
    if run_on {
        others.add(&add_row(crate::i18n::t("Gespeicherter Ausführen-Befehl").to_string(), runs, |i| Item::Run { index: i }));
    }
    let sub_name = adw::EntryRow::builder().title(crate::i18n::t("Neues Untermenü (Name)")).build();
    let add_sub = gtk::Button::builder().label(crate::i18n::t("Hinzufügen")).valign(gtk::Align::Center).build();
    sub_name.add_suffix(&add_sub);
    {
        let (items, selected, redraw, e) = (items.clone(), selected.clone(), redraw.clone(), sub_name.clone());
        add_sub.connect_clicked(move |_| {
            let n: String = e.text().trim().chars().filter(|c| !c.is_control()).take(60).collect();
            if !n.is_empty() && insert_at(&mut items.borrow_mut(), selected.borrow().as_deref(), Item::Submenu { label: n, items: Vec::new() }) {
                e.set_text("");
                redraw();
            }
        });
    }
    others.add(&sub_name);
    // the buttons for the list
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_top(6);
    let mk = |icon: &str, tip: &str| {
        let b = gtk::Button::builder().icon_name(icon).tooltip_text(tip).build();
        b.update_property(&[gtk::accessible::Property::Label(tip)]);
        bar.append(&b);
        b
    };
    let up = mk("go-up-symbolic", crate::i18n::t("Nach oben"));
    let down = mk("go-down-symbolic", crate::i18n::t("Nach unten"));
    let sep = mk("list-add-symbolic", crate::i18n::t("Trenner einfügen"));
    let del = mk("user-trash-symbolic", crate::i18n::t("Entfernen"));
    bar.append(&gtk::Box::builder().hexpand(true).build());
    let reset = gtk::Button::builder().label(crate::i18n::t("Zurücksetzen")).build();
    bar.append(&reset);
    for (b, by) in [(up, -1), (down, 1)] {
        let (items, selected, redraw) = (items.clone(), selected.clone(), redraw.clone());
        b.connect_clicked(move |_| {
            let p = selected.borrow().clone();
            if let Some(p) = p {
                let n = move_at(&mut items.borrow_mut(), &p, by);
                if let Some(n) = n {
                    *selected.borrow_mut() = Some(n);
                    redraw();
                }
            }
        });
    }
    {
        let (items, selected, redraw) = (items.clone(), selected.clone(), redraw.clone());
        sep.connect_clicked(move |_| {
            if insert_at(&mut items.borrow_mut(), selected.borrow().as_deref(), Item::Separator) {
                redraw();
            }
        });
    }
    {
        let (items, selected, redraw) = (items.clone(), selected.clone(), redraw.clone());
        del.connect_clicked(move |_| {
            let p = selected.borrow_mut().take();
            if let Some(p) = p {
                if remove_at(&mut items.borrow_mut(), &p) {
                    redraw();
                }
            }
        });
    }
    {
        let (items, selected, redraw, w) = (items.clone(), selected.clone(), redraw.clone(), Rc::downgrade(ed));
        reset.connect_clicked(move |_| {
            *items.borrow_mut() = default_items();
            *selected.borrow_mut() = None;
            redraw();
            if let Some(ed) = w.upgrade() {
                ed.settings.borrow_mut().context_menu = None;
                if !ed.screenshot_mode {
                    ed.settings.borrow().save();
                }
                refresh();
            }
        });
    }
    let entries = adw::PreferencesGroup::new();
    entries.add(&pick);
    group.add(&list);
    group.add(&bar);
    page.add(&group);
    page.add(&entries);
    page.add(&others);
    // (the list as it is now; no save before a change)
    {
        let mut flat = Vec::new();
        flatten(&items.borrow(), 0, &Vec::new(), &mut flat);
        *paths.borrow_mut() = flat.iter().map(|(p, _, _)| p.clone()).collect();
        for (_, depth, label) in &flat {
            let row = adw::ActionRow::builder().title(glib::markup_escape_text(label).as_str()).build();
            row.set_margin_start(*depth as i32 * 24);
            list.append(&row);
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_and_build() {
        let mut v = default_items();
        let n = count(&v);
        assert!(insert_at(&mut v, Some(&[0]), cmd("save")));
        assert!(matches!(&v[0], Item::Submenu { items, .. } if items.last() == Some(&cmd("save"))));
        assert!(insert_at(&mut v, Some(&[2]), Item::Separator));
        assert!(matches!(v[3], Item::Separator));
        assert_eq!(move_at(&mut v, &[3], -1), Some(vec![2]));
        assert!(remove_at(&mut v, &[2]));
        assert_eq!(count(&v), n + 1);
        // forbidden commands never show; run entries only with Ausführen on
        assert!(!allowed("run-enable") && !allowed("run-dialog") && !allowed("mcp-info") && allowed("save"));
        let items = vec![cmd("run-enable"), cmd("save"), Item::Run { index: 0 }, Item::Macro { index: 0 }];
        let off = build(&items, &["M".into()], &["R".into()], false, 0);
        let on = build(&items, &["M".into()], &["R".into()], true, 0);
        let count_items = |m: &gio::Menu| (0..m.n_items()).filter_map(|i| m.item_link(i, "section")).map(|s| s.n_items()).sum::<i32>();
        assert_eq!(count_items(&off), 2);
        assert_eq!(count_items(&on), 3);
        // serialisation for the settings
        let j = serde_json::to_string(&default_items()).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Item>>(&j).unwrap(), default_items());
    }
}
