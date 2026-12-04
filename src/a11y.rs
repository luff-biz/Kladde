// SPDX-License-Identifier: GPL-3.0-or-later
//! Accessibility (round 21): every button that shows only an icon gets an
//! accessible name (its tooltip – what a sighted person reads when hovering),
//! so Orca reads "Neuer Tab" instead of "Knopf". `walk` collects the widgets
//! of a tree for the checks (icon buttons without a name, visible texts).

use adw::prelude::*;

/// The text a button shows (its label, or a label inside it).
fn button_text(w: &gtk::Widget) -> Option<String> {
    if let Some(b) = w.downcast_ref::<gtk::Button>() {
        if let Some(l) = b.label().filter(|l| !l.is_empty()) {
            return Some(l.to_string());
        }
    }
    if let Some(b) = w.downcast_ref::<gtk::MenuButton>() {
        if let Some(l) = b.label().filter(|l| !l.is_empty()) {
            return Some(l.to_string());
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(l) = x.downcast_ref::<gtk::Label>() {
            if !l.label().is_empty() && l.is_visible() {
                return Some(l.label().to_string());
            }
        }
        if let Some(t) = button_text(&x) {
            return Some(t);
        }
        c = x.next_sibling();
    }
    None
}

fn is_button(w: &gtk::Widget) -> bool {
    w.is::<gtk::Button>() || w.is::<gtk::MenuButton>() || w.is::<gtk::ToggleButton>()
}

/// Gives every icon-only button below `root` its tooltip as accessible name.
/// Returns how many got one.
pub fn name_icon_buttons(root: &gtk::Widget) -> usize {
    let mut n = 0;
    walk(root, &mut |w| {
        if is_button(w) && button_text(w).is_none() {
            if let Some(t) = w.tooltip_text() {
                // the tooltip without the key hint in brackets
                let name = t.split(" (").next().unwrap_or(&t).to_string();
                w.update_property(&[gtk::accessible::Property::Label(&name)]);
                n += 1;
            }
        }
    });
    n
}

/// Calls `f` for `root` and every widget below it.
pub fn walk(root: &gtk::Widget, f: &mut dyn FnMut(&gtk::Widget)) {
    f(root);
    let mut c = root.first_child();
    while let Some(x) = c {
        walk(&x, f);
        c = x.next_sibling();
    }
}

/// (checks) icon-only buttons below `root` without a tooltip (so without a
/// name for screen readers): a description of each.
pub fn unnamed_icon_buttons(root: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, &mut |w| {
        if is_button(w) && w.is_visible() && button_text(w).is_none() && w.tooltip_text().is_none() {
            // GTK's and libadwaita's own buttons (window and sheet controls,
            // spin buttons) are named by them; the toggle inside a menu button
            // is named through the menu button (checked itself)
            let mut internal = false;
            let mut p = w.parent();
            while let Some(x) = p {
                let n = x.type_().name();
                if n == "GtkWindowControls" || n == "AdwSheetControls" || x.is::<gtk::SpinButton>() || x.is::<gtk::MenuButton>() {
                    internal = true;
                    break;
                }
                p = x.parent();
            }
            if !internal {
                let icon = w.downcast_ref::<gtk::Button>().and_then(|b| b.icon_name()).or_else(|| w.downcast_ref::<gtk::MenuButton>().and_then(|b| b.icon_name()));
                out.push(format!("{} {:?} in {}", w.type_().name(), icon, w.parent().map(|p| p.type_().name().to_string()).unwrap_or_default()));
            }
        }
    });
    out
}

/// (checks) the visible texts below `root` (labels, button labels, titles of
/// preference rows, tooltips).
pub fn visible_texts(root: &gtk::Widget) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, &mut |w| {
        if !w.is_visible() {
            return;
        }
        if let Some(l) = w.downcast_ref::<gtk::Label>() {
            out.push(l.text().to_string());
        }
        if let Some(r) = w.downcast_ref::<adw::PreferencesRow>() {
            out.push(r.title().to_string());
        }
        if let Some(r) = w.downcast_ref::<adw::ActionRow>() {
            if let Some(s) = r.subtitle() {
                out.push(s.to_string());
            }
        }
        if let Some(g) = w.downcast_ref::<adw::PreferencesGroup>() {
            out.push(g.title().to_string());
            if let Some(d) = g.description() {
                out.push(d.to_string());
            }
        }
        if let Some(t) = w.tooltip_text() {
            out.push(t.to_string());
        }
        if let Some(e) = w.downcast_ref::<gtk::Entry>() {
            if let Some(p) = e.placeholder_text() {
                out.push(p.to_string());
            }
        }
        if let Some(e) = w.downcast_ref::<gtk::SearchEntry>() {
            if let Some(p) = e.placeholder_text() {
                out.push(p.to_string());
            }
        }
    });
    out.retain(|s| !s.trim().is_empty());
    out
}

/// (checks) every label of a menu model (recursively).
pub fn menu_labels(m: &gtk::gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(l) = m.item_attribute_value(i, "label", None).and_then(|v| v.get::<String>()) {
            out.push(l);
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                menu_labels(&sub, out);
            }
        }
    }
}
