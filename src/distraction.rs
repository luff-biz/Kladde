// SPDX-License-Identifier: GPL-3.0-or-later
//! "Ablenkungsfreier Modus" like Notepad++'s Distraction Free mode (round
//! 20): full screen without header bar, tab bars, status bar, side panel and
//! result panels; the text stands in a centred column of adjustable width
//! (Einstellungen → Allgemein → Ablenkungsfreier Modus). Esc (in the text;
//! round 22: after extra cursors and popups are gone) or the same command again (Umschalt+F11, menu, palette) ends it and puts
//! everything back as it was.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::editor::Editor;

struct State {
    was_fullscreen: bool,
    sidebar: bool,
    results: bool,
    run: bool,
    tab_bars: Vec<(gtk::Widget, bool)>,
    tick: gtk::TickCallbackId,
    keys: gtk::EventControllerKey,
    /// views whose margins were changed: (view, left, right)
    views: Rc<RefCell<Vec<(glib::WeakRef<sourceview5::View>, i32, i32)>>>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub fn active() -> bool {
    STATE.with(|s| s.borrow().is_some())
}

fn toolbar_view(ed: &Editor) -> Option<adw::ToolbarView> {
    // window → tab overview → toast overlay → toolbar view
    let overview = ed.window.content().and_downcast::<adw::TabOverview>()?;
    let toasts = overview.child().and_downcast::<adw::ToastOverlay>()?;
    toasts.child().and_downcast::<adw::ToolbarView>()
}

pub fn tab_bars(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    let mut c = w.first_child();
    while let Some(x) = c {
        if x.is::<adw::TabBar>() {
            out.push(x.clone());
        } else {
            tab_bars(&x, out);
        }
        c = x.next_sibling();
    }
}

/// The left/right margin that centres a column of `chars` characters.
pub fn margin_for(view_width: i32, char_width: i32, chars: u32) -> i32 {
    let text = char_width.max(1) * chars as i32;
    ((view_width - text) / 2).max(12)
}

pub fn toggle(ed: &Rc<Editor>) {
    if active() {
        leave(ed);
    } else {
        enter(ed);
    }
}

fn enter(ed: &Rc<Editor>) {
    let Some(tv) = toolbar_view(ed) else { return };
    tv.set_reveal_top_bars(false);
    tv.set_reveal_bottom_bars(false);
    let mut bars = Vec::new();
    tab_bars(ed.window.upcast_ref(), &mut bars);
    let tab_bars: Vec<(gtk::Widget, bool)> = bars.into_iter().map(|b| {
        let v = b.is_visible();
        b.set_visible(false);
        (b, v)
    }).collect();
    let sidebar = ed.split.shows_sidebar();
    ed.split.set_show_sidebar(false);
    let results = ed.results.root.is_visible();
    ed.results.root.set_visible(false);
    let run = ed.run.root.is_visible();
    ed.run.root.set_visible(false);
    ed.hide_search();
    let was_fullscreen = ed.window.is_fullscreen();
    ed.window.set_fullscreened(true);
    // the centred column: margins follow the width of the view in use
    let views: Rc<RefCell<Vec<(glib::WeakRef<sourceview5::View>, i32, i32)>>> = Rc::new(RefCell::new(Vec::new()));
    let (w, vs) = (Rc::downgrade(ed), views.clone());
    let tick = ed.window.add_tick_callback(move |_, _| {
        let Some(ed) = w.upgrade() else { return glib::ControlFlow::Break };
        let chars = ed.settings.borrow().df_width.clamp(40, 400);
        for d in ed.docs_in_tab_order() {
            for v in d.views() {
                if !v.is_mapped() {
                    continue;
                }
                let width = v.width();
                if width <= 0 {
                    continue;
                }
                let cw = v.create_pango_layout(Some("M")).pixel_size().0;
                let m = margin_for(width, cw, chars);
                if v.left_margin() != m || v.right_margin() != m {
                    let mut list = vs.borrow_mut();
                    if !list.iter().any(|(x, _, _)| x.upgrade().as_ref() == Some(&v)) {
                        list.push((v.downgrade(), v.left_margin(), v.right_margin()));
                    }
                    v.set_left_margin(m);
                    v.set_right_margin(m);
                }
            }
        }
        glib::ControlFlow::Continue
    });
    // Esc in the text ends the mode (Esc elsewhere keeps its own meaning)
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = Rc::downgrade(ed);
    keys.connect_key_pressed(move |_, key, _, state| {
        if key != gdk::Key::Escape || state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SHIFT_MASK) {
            return glib::Propagation::Proceed;
        }
        let Some(ed) = w.upgrade() else { return glib::Propagation::Proceed };
        let focus = gtk::prelude::GtkWindowExt::focus(&ed.window);
        let Some(view) = focus.and_downcast::<sourceview5::View>() else { return glib::Propagation::Proceed };
        // round 22: Esc first ends what it ends elsewhere – extra cursors, a
        // column selection, the completion or path list, a call tip
        if crate::acui::calltip_state().is_some() || crate::acui::path_state().is_some() || crate::multicursor::is_multi(&view) || crate::multicursor::has_rect(&view) || popup_shown(view.upcast_ref()) {
            return glib::Propagation::Proceed;
        }
        let w2 = Rc::downgrade(&ed);
        glib::idle_add_local_once(move || {
            if let Some(ed) = w2.upgrade() {
                leave(&ed);
            }
        });
        glib::Propagation::Stop
    });
    ed.window.add_controller(keys.clone());
    STATE.with(|s| *s.borrow_mut() = Some(State { was_fullscreen, sidebar, results, run, tab_bars, tick, keys, views }));
    ed.toast(crate::i18n::t("Ablenkungsfreier Modus – Esc beendet ihn"));
    if let Some(d) = ed.current() {
        d.active_view().grab_focus();
    }
}

/// A visible popover (the completion list) belongs to `w`.
fn popup_shown(w: &gtk::Widget) -> bool {
    let mut c = w.first_child();
    while let Some(x) = c {
        if x.is::<gtk::Popover>() && x.is_visible() {
            return true;
        }
        c = x.next_sibling();
    }
    false
}

fn leave(ed: &Rc<Editor>) {
    let Some(st) = STATE.with(|s| s.borrow_mut().take()) else { return };
    st.tick.remove();
    ed.window.remove_controller(&st.keys);
    for (v, l, r) in st.views.borrow().iter() {
        if let Some(v) = v.upgrade() {
            v.set_left_margin(*l);
            v.set_right_margin(*r);
        }
    }
    if let Some(tv) = toolbar_view(ed) {
        tv.set_reveal_top_bars(true);
        tv.set_reveal_bottom_bars(true);
    }
    for (b, vis) in &st.tab_bars {
        b.set_visible(*vis);
    }
    ed.split.set_show_sidebar(st.sidebar);
    ed.results.root.set_visible(st.results);
    ed.run.root.set_visible(st.run);
    ed.window.set_fullscreened(st.was_fullscreen);
    // apply the normal margins of the settings again
    ed.apply_settings_to_all();
}

/// Einstellungen: the width of the text column.
pub fn preferences(ed: &Rc<Editor>, page: &adw::PreferencesPage) {
    let g = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Ablenkungsfreier Modus"))
        .description(crate::i18n::t("Vollbild nur mit dem Text in einer Spalte in der Mitte (Ansicht → Ablenkungsfreier Modus, Umschalt+F11; Esc beendet ihn)."))
        .build();
    let w = adw::SpinRow::with_range(40.0, 300.0, 5.0);
    w.set_title(crate::i18n::t("Breite der Textspalte (Zeichen)"));
    w.set_value(ed.settings.borrow().df_width as f64);
    let ew = Rc::downgrade(ed);
    w.connect_value_notify(move |r| {
        if let Some(ed) = ew.upgrade() {
            ed.settings.borrow_mut().df_width = r.value() as u32;
            ed.settings.borrow().save();
        }
    });
    g.add(&w);
    page.add(&g);
}

#[cfg(test)]
mod tests {
    #[test]
    fn centred_margins() {
        assert_eq!(super::margin_for(1000, 10, 80), 100);
        // never below a small margin
        assert_eq!(super::margin_for(500, 10, 80), 12);
    }
}
