// SPDX-License-Identifier: GPL-3.0-or-later
//! Colour scheme choice in the preferences ("Stil-Konfigurator"): one dropdown
//! with visibly separate sections – standard themes, then the additional themes
//! shipped from Notepad++ and from the nppThemes collection.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::editor::Editor;
use crate::npp_themes::{self, Source};

/// Paket I: the name of a colour scheme as shown – our own two schemes in the
/// language of the interface, every other one with the name from its file.
pub fn scheme_name(sm: &sourceview5::StyleSchemeManager, id: &str) -> String {
    match id {
        "kladde-classic" => crate::i18n::t("Kladde++ Klassisch (hell)").to_string(),
        "kladde-classic-dark" => crate::i18n::t("Kladde++ Klassisch (dunkel)").to_string(),
        _ => sm.scheme(id).map(|s| s.name().to_string()).unwrap_or_else(|| id.to_string()),
    }
}

/// the first entry: the scheme that follows the light/dark style
fn auto_label() -> &'static str {
    crate::i18n::t("Automatisch (Kladde++ Klassisch hell/dunkel, wie Notepad++)")
}

fn header_for(source: Source) -> &'static str {
    match source {
        Source::Standard => crate::i18n::t("Standard-Themes"),
        Source::NotepadPlusPlus => crate::i18n::t("Zusätzlich: Themes aus Notepad++"),
        Source::Collection => crate::i18n::t("Zusätzlich: nppThemes-Sammlung"),
    }
}

struct SchemeChooser {
    row: adw::ComboRow,
    /// index in the dropdown -> scheme id ("" = automatic)
    ids: RefCell<Vec<String>>,
    /// first index of each section with its source
    sections: Rc<RefCell<Vec<(u32, Source)>>>,
    rebuilding: Cell<bool>,
}

impl SchemeChooser {
    fn section_of(sections: &[(u32, Source)], pos: u32) -> Source {
        sections.iter().rev().find(|(start, _)| pos >= *start).map(|(_, s)| *s).unwrap_or(Source::Standard)
    }

    fn rebuild(&self, selected_id: &str) {
        let sm = sourceview5::StyleSchemeManager::default();
        let name_of = |id: &str| scheme_name(&sm, id);
        let mut groups: Vec<(Source, Vec<(String, String)>)> =
            vec![(Source::Standard, vec![]), (Source::NotepadPlusPlus, vec![]), (Source::Collection, vec![])];
        for id in sm.scheme_ids().iter().map(|s| s.to_string()) {
            // the generated schemes with the colours of imported languages are no choice of their own
            if id.ends_with(crate::udlui::SCHEME_SUFFIX) {
                continue;
            }
            let src = npp_themes::source_of(&id);
            if let Some(g) = groups.iter_mut().find(|(s, _)| *s == src) {
                g.1.push((name_of(&id), id));
            }
        }
        for (src, list) in groups.iter_mut() {
            if *src == Source::Standard {
                // our "Kladde++ Klassisch" schemes first
                list.sort_by_key(|(n, id)| (!id.starts_with("kladde-"), n.to_lowercase()));
            } else {
                list.sort_by_key(|(n, _)| n.to_lowercase());
            }
        }

        let mut ids = vec![String::new()];
        let mut sections = Vec::new();
        let store = gio::ListStore::new::<gio::ListModel>();
        let mut count = 0u32;
        for (src, list) in &groups {
            let names = if *src == Source::Standard { gtk::StringList::new(&[auto_label()]) } else { gtk::StringList::new(&[]) };
            for (n, id) in list {
                names.append(n);
                ids.push(id.clone());
            }
            if names.n_items() == 0 {
                continue;
            }
            sections.push((count, *src));
            count += names.n_items();
            store.append(&names);
        }
        *self.sections.borrow_mut() = sections;
        let model = gtk::FlattenListModel::new(Some(store));
        let selected = ids.iter().position(|i| i == selected_id).unwrap_or(0) as u32;
        *self.ids.borrow_mut() = ids;
        self.rebuilding.set(true);
        self.row.set_model(Some(&model));
        self.row.set_selected(selected);
        self.rebuilding.set(false);
    }
}

pub fn scheme_rows(ed: &Rc<Editor>, group: &adw::PreferencesGroup) {
    let row = adw::ComboRow::builder()
        .title(crate::i18n::t("Farbschema für Code"))
        // Korrekturrunde N (10): the chosen scheme as the (wrapping) subtitle – a long
        // name (the automatic entry in Russian or Japanese) was cut off at the right
        .use_subtitle(true)
        .enable_search(true)
        .expression(gtk::PropertyExpression::new(
            gtk::StringObject::static_type(),
            None::<&gtk::Expression>,
            "string",
        ))
        .build();

    let sections: Rc<RefCell<Vec<(u32, Source)>>> = Rc::new(RefCell::new(Vec::new()));

    // section headers with a separator line above the additional sections
    let headers = gtk::SignalListItemFactory::new();
    headers.connect_setup(|_, obj| {
        let Some(h) = obj.downcast_ref::<gtk::ListHeader>() else { return };
        let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.set_margin_top(6);
        let label = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["heading", "dimmed"])
            .margin_top(6)
            .margin_bottom(3)
            .build();
        b.append(&sep);
        b.append(&label);
        h.set_child(Some(&b));
    });
    let secs = sections.clone();
    headers.connect_bind(move |_, obj| {
        let Some(h) = obj.downcast_ref::<gtk::ListHeader>() else { return };
        let Some(b) = h.child() else { return };
        let (Some(sep), Some(label)) = (b.first_child(), b.last_child().and_downcast::<gtk::Label>()) else { return };
        let src = SchemeChooser::section_of(&secs.borrow(), h.start());
        sep.set_visible(src != Source::Standard);
        label.set_label(header_for(src));
    });
    row.set_header_factory(Some(&headers));

    // additional themes carry a small source tag on the right
    let items = gtk::SignalListItemFactory::new();
    items.connect_setup(|_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let label = gtk::Label::builder().xalign(0.0).hexpand(true).build();
        let tag = gtk::Label::builder().css_classes(["dimmed", "caption"]).build();
        b.append(&label);
        b.append(&tag);
        item.set_child(Some(&b));
    });
    let secs = sections.clone();
    items.connect_bind(move |_, obj| {
        let Some(item) = obj.downcast_ref::<gtk::ListItem>() else { return };
        let Some(b) = item.child().and_downcast::<gtk::Box>() else { return };
        let (Some(label), Some(tag)) = (b.first_child().and_downcast::<gtk::Label>(), b.last_child().and_downcast::<gtk::Label>())
        else {
            return;
        };
        let text = item.item().and_downcast::<gtk::StringObject>().map(|s| s.string().to_string()).unwrap_or_default();
        label.set_label(&text);
        let src = SchemeChooser::section_of(&secs.borrow(), item.position());
        tag.set_label(match src {
            Source::Standard => "",
            Source::NotepadPlusPlus => "Notepad++",
            Source::Collection => "nppThemes",
        });
        tag.set_visible(src != Source::Standard);
    });
    row.set_list_factory(Some(&items));

    let chooser = Rc::new(SchemeChooser { row: row.clone(), ids: RefCell::new(Vec::new()), sections, rebuilding: Cell::new(false) });
    chooser.rebuild(&ed.settings.borrow().scheme);

    let w = Rc::downgrade(ed);
    let c = Rc::downgrade(&chooser);
    row.connect_selected_notify(move |r| {
        let (Some(ed), Some(c)) = (w.upgrade(), c.upgrade()) else { return };
        if c.rebuilding.get() {
            return;
        }
        let id = c.ids.borrow().get(r.selected() as usize).cloned().unwrap_or_default();
        ed.settings.borrow_mut().scheme = id;
        ed.apply_scheme();
        ed.settings.borrow().save();
    });
    group.add(&row);

    let info = adw::ActionRow::builder()
        .title(crate::i18n::t("Herkunft der zusätzlichen Themes"))
        .subtitle(format!(
            "{} {}",
            crate::tr!("{} zusätzliche Themes stehen in eigenen Abschnitten unter den Standard-Themes", npp_themes::count()),
            crate::i18n::t("Mitgeliefert aus Notepad++ (PowerEditor/installer/themes) und der nppThemes-Sammlung – beide GPL-3.0. Kladde++ lädt nichts aus dem Internet.")
        ))
        .subtitle_lines(0)
        .build();
    info.add_prefix(&gtk::Image::from_icon_name("dialog-information-symbolic"));
    group.add(&info);
}
