// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H: the commands of the big remaining pieces of Notepad++ – the UDL
//! editor, the style configurator, the hex view, the JSON tree, the project
//! panels, the context menu, the print settings and the debug info.

use std::rc::Rc;

use crate::actions::act;
use crate::editor::Editor;

/// Shows (or hides, when shown already) a page of the sidebar.
pub fn toggle_page(ed: &Rc<Editor>, name: &str) {
    let on_page = ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some(name);
    if on_page {
        ed.split.set_show_sidebar(false);
    } else {
        ed.split.set_show_sidebar(true);
        ed.side_stack.set_visible_child_name(name);
    }
}

pub fn install(ed: &Rc<Editor>) {
    act(ed, "udl-editor", |ed| crate::udleditor::dialog(ed, None));
    act(ed, "hex-view", |ed| {
        let _ = crate::hexview::open_doc(ed);
    });
    act(ed, "json-tree", |ed| toggle_page(ed, "json"));
    act(ed, "project-panel-1", |ed| toggle_page(ed, "project1"));
    act(ed, "project-panel-2", |ed| toggle_page(ed, "project2"));
    act(ed, "project-panel-3", |ed| toggle_page(ed, "project3"));
    act(ed, "context-menu-config", |ed| crate::dialogs::preferences_at(ed, Some("context-menu")));
    act(ed, "print-settings", |ed| crate::dialogs::preferences_at(ed, Some("print")));
    act(ed, "debug-info", crate::debuginfo::dialog);
}

/// The sidebar pages of Paket H (after the clipboard page).
pub fn add_pages(ed: &Rc<Editor>) {
    ed.side_stack.add_titled_with_icon(&crate::jsontree::build_page(ed), Some("json"), crate::i18n::t("JSON"), "text-x-generic-symbolic");
    for i in 0..3 {
        let page = crate::projects::build_page(ed, i);
        ed.side_stack.add_titled_with_icon(&page, Some(&format!("project{}", i + 1)), &crate::tr!("Projekt {}", i + 1), "view-grid-symbolic");
    }
}
