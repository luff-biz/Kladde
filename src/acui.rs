// SPDX-License-Identifier: GPL-3.0-or-later
//! The window side of the Notepad++-like completion (round 20):
//! * a GtkSourceView completion provider with the language's functions and
//!   keywords (API list, .lang keywords, imported UDL words) – next to the
//!   document words; "ab n Zeichen", "Wörter / Funktionen / beides" and
//!   "Groß-/Kleinschreibung ignorieren" from the settings;
//! * the parameter hint (calltip) at "(" with overloads (↑/↓ or the arrows),
//!   the current parameter in [ ]; Esc or ")" closes it; Strg+Umschalt+Leer
//!   shows it for the call at the cursor;
//! * the path completion (Strg+Alt+Leer, like Notepad++): the folder entries
//!   for the path before the cursor.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;
use sourceview5::subclass::prelude::*;
use gtk::glib::subclass::prelude::ObjectSubclassIsExt;

use crate::autocomplete::{self, Candidate};
use crate::document::Document;
use crate::editor::Editor;

/// The completion settings the provider reads (set by `configure`).
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub min_chars: u32,
    /// 0 words of the document, 1 language (functions/keywords), 2 both
    pub mode: u32,
    pub ignore_case: bool,
    pub calltips: bool,
}

thread_local! {
    static CONFIG: Cell<Config> = const { Cell::new(Config { min_chars: 2, mode: 2, ignore_case: false, calltips: true }) };
    static PROVIDER: RefCell<Option<KladdeProvider>> = const { RefCell::new(None) };
    static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) };
}

pub fn config() -> Config {
    CONFIG.with(|c| c.get())
}

pub fn configure(c: Config) {
    CONFIG.with(|x| x.set(c));
}

// ---------------------------------------------------------------------------
// the provider and its proposals
// ---------------------------------------------------------------------------

mod imp {
    use super::*;
    use gtk::glib::subclass::prelude::*;

    #[derive(Default)]
    pub struct KladdeProposal {
        pub cand: RefCell<Option<Candidate>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for KladdeProposal {
        const NAME: &'static str = "KladdeProposal";
        type Type = super::KladdeProposal;
        type ParentType = glib::Object;
        type Interfaces = (sourceview5::CompletionProposal,);
    }
    impl ObjectImpl for KladdeProposal {}
    impl CompletionProposalImpl for KladdeProposal {}

    #[derive(Default)]
    pub struct KladdeProvider {}

    #[glib::object_subclass]
    impl ObjectSubclass for KladdeProvider {
        const NAME: &'static str = "KladdeLanguageProvider";
        type Type = super::KladdeProvider;
        type ParentType = glib::Object;
        type Interfaces = (sourceview5::CompletionProvider,);
    }
    impl ObjectImpl for KladdeProvider {}

    impl CompletionProviderImpl for KladdeProvider {
        fn title(&self) -> Option<glib::GString> {
            Some(crate::i18n::t("Sprache").into())
        }
        fn priority(&self, _context: &sourceview5::CompletionContext) -> i32 {
            // before the words of the document
            100
        }
        fn populate(&self, context: &sourceview5::CompletionContext) -> Result<gio::ListModel, glib::Error> {
            let store = gio::ListStore::new::<super::KladdeProposal>();
            fill(&store, context);
            Ok(store.upcast())
        }
        fn refilter(&self, context: &sourceview5::CompletionContext, model: &gio::ListModel) {
            if let Some(store) = model.downcast_ref::<gio::ListStore>() {
                fill(store, context);
            }
        }
        fn display(&self, _context: &sourceview5::CompletionContext, proposal: &sourceview5::CompletionProposal, cell: &sourceview5::CompletionCell) {
            let Some(c) = proposal.downcast_ref::<super::KladdeProposal>().and_then(|p| p.imp().cand.borrow().clone()) else { return };
            match cell.column() {
                sourceview5::CompletionColumn::Icon => cell.set_icon_name(if c.func { "lang-function-symbolic" } else { "lang-define-symbolic" }),
                sourceview5::CompletionColumn::TypedText => cell.set_text(Some(&c.word)),
                sourceview5::CompletionColumn::Comment => cell.set_text(Some(if c.detail.is_empty() { if c.func { crate::i18n::t("Funktion") } else { crate::i18n::t("Schlüsselwort") } } else { &c.detail })),
                sourceview5::CompletionColumn::Details => cell.set_text(if c.detail.is_empty() { None } else { Some(&c.detail) }),
                _ => cell.set_text(None),
            }
        }
        fn activate(&self, context: &sourceview5::CompletionContext, proposal: &sourceview5::CompletionProposal) {
            let Some(c) = proposal.downcast_ref::<super::KladdeProposal>().and_then(|p| p.imp().cand.borrow().clone()) else { return };
            let Some(buf) = context.buffer() else { return };
            let Some((mut b, mut e)) = context.bounds() else { return };
            buf.begin_user_action();
            buf.delete(&mut b, &mut e);
            buf.insert(&mut b, &c.word);
            buf.end_user_action();
        }
    }

    /// The proposals for the word at the cursor.
    fn fill(store: &gio::ListStore, context: &sourceview5::CompletionContext) {
        store.remove_all();
        let cfg = super::config();
        if cfg.mode == 0 {
            return;
        }
        let word = context.word().to_string();
        if (word.chars().count() as u32) < cfg.min_chars.max(1) {
            return;
        }
        let Some(lang) = context.language().map(|l| l.id().to_string()) else { return };
        let v: Vec<super::KladdeProposal> = super::candidates_for(&lang, &word).into_iter().map(super::KladdeProposal::new).collect();
        store.extend_from_slice(&v);
    }
}

glib::wrapper! {
    pub struct KladdeProposal(ObjectSubclass<imp::KladdeProposal>) @implements sourceview5::CompletionProposal;
}

impl KladdeProposal {
    fn new(c: Candidate) -> Self {
        let p: Self = glib::Object::new();
        *p.imp().cand.borrow_mut() = Some(c);
        p
    }
}

glib::wrapper! {
    pub struct KladdeProvider(ObjectSubclass<imp::KladdeProvider>) @implements sourceview5::CompletionProvider;
}

/// The candidates for `word` in language `lang` (also for the checks).
pub fn candidates_for(lang: &str, word: &str) -> Vec<Candidate> {
    let cfg = config();
    let api = autocomplete::api_for(lang);
    let path: Vec<String> = crate::udl::manager().search_path().iter().map(|s| s.to_string()).collect();
    let kw = autocomplete::keywords_for(lang, &path);
    autocomplete::candidates(api.as_deref(), &kw, word, cfg.ignore_case || api.as_ref().is_some_and(|a| a.ignore_case), 300)
}

/// The one provider (shared by every view).
pub fn provider() -> KladdeProvider {
    PROVIDER.with(|p| p.borrow_mut().get_or_insert_with(glib::Object::new).clone())
}

// ---------------------------------------------------------------------------
// calltip
// ---------------------------------------------------------------------------

struct Tip {
    view: glib::WeakRef<sourceview5::View>,
    popover: gtk::Popover,
    label: gtk::Label,
    counter: gtk::Label,
    arrows: gtk::Box,
    name: String,
    which: usize,
}

/// (checks) the text of the open calltip and the number of overloads.
pub fn calltip_state() -> Option<(String, String)> {
    TIP.with(|t| t.borrow().as_ref().filter(|t| t.popover.is_visible()).map(|t| (t.label.text().to_string(), t.counter.text().to_string())))
}

pub fn hide_calltip() {
    TIP.with(|t| {
        if let Some(t) = t.borrow().as_ref() {
            t.popover.popdown();
        }
    });
}

/// The calltip leaves a view that goes away (a closed tab).
pub fn forget_view(view: &sourceview5::View) {
    TIP.with(|t| {
        let mut t = t.borrow_mut();
        if t.as_ref().is_some_and(|x| x.view.upgrade().as_ref() == Some(view)) {
            if let Some(x) = t.take() {
                x.popover.popdown();
                if x.popover.parent().is_some() {
                    x.popover.unparent();
                }
            }
        }
    });
}

fn tip_visible_for(view: &sourceview5::View) -> bool {
    TIP.with(|t| t.borrow().as_ref().is_some_and(|t| t.popover.is_visible() && t.view.upgrade().as_ref() == Some(view)))
}

fn line_before_cursor(buf: &gtk::TextBuffer) -> (String, gtk::TextIter) {
    let it = buf.iter_at_mark(&buf.get_insert());
    let mut s = it;
    s.set_line_offset(0);
    (buf.text(&s, &it, false).to_string(), it)
}

fn rect_at(view: &sourceview5::View, it: &gtk::TextIter) -> gdk::Rectangle {
    let r = view.iter_location(it);
    let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
    gdk::Rectangle::new(x, y, 1, r.height().max(1))
}

/// Shows or updates the hint for the call at the cursor of `view`; hides it
/// when the cursor is in no known call. `step`: switch overload by ±1.
pub fn update_calltip(view: &sourceview5::View, step: i32, force: bool) {
    let buf = view.buffer();
    let Some(lang) = buf.downcast_ref::<sourceview5::Buffer>().and_then(|b| b.language()).map(|l| l.id().to_string()) else {
        hide_calltip();
        return;
    };
    let Some(api) = autocomplete::api_for(&lang) else {
        hide_calltip();
        return;
    };
    let (before, it) = line_before_cursor(&buf);
    let Some((name, param)) = autocomplete::call_at(&before, &api) else {
        hide_calltip();
        return;
    };
    if !force && !tip_visible_for(view) {
        return;
    }
    TIP.with(|t| {
        let mut t = t.borrow_mut();
        let tip = t.get_or_insert_with(new_tip);
        if tip.view.upgrade().as_ref() != Some(view) {
            tip.popover.popdown();
            if tip.popover.parent().is_some() {
                tip.popover.unparent();
            }
            tip.popover.set_parent(view);
            tip.view = view.downgrade();
            tip.which = 0;
        }
        if tip.name != name {
            tip.name = name.clone();
            tip.which = 0;
        }
        let n = api.function(&name).map(|w| w.overloads.len()).unwrap_or(0).max(1);
        tip.which = ((tip.which as i32 + step).rem_euclid(n as i32)) as usize;
        let Some((text, n)) = autocomplete::calltip(&api, &name, tip.which, param) else {
            tip.popover.popdown();
            return;
        };
        tip.label.set_text(&text);
        tip.counter.set_text(&format!("{}/{n}", tip.which + 1));
        tip.arrows.set_visible(n > 1);
        // the start of the call, so the hint does not wander while typing
        let mut start = it;
        let back = before.chars().count() - before.rfind(api.start).map(|i| before[..i].chars().count()).unwrap_or(0);
        start.backward_chars(back as i32);
        tip.popover.set_pointing_to(Some(&rect_at(view, &start)));
        if !tip.popover.is_visible() {
            tip.popover.popup();
        }
    });
}

fn new_tip() -> Tip {
    let label = gtk::Label::builder().xalign(0.0).wrap(true).max_width_chars(80).css_classes(["monospace"]).build();
    label.set_selectable(false);
    let counter = gtk::Label::builder().css_classes(["dim-label", "caption", "numeric"]).build();
    let up = gtk::Button::builder().icon_name("go-up-symbolic").css_classes(["flat", "circular"]).tooltip_text(crate::i18n::t("Vorherige Variante (↑)")).focusable(false).build();
    let down = gtk::Button::builder().icon_name("go-down-symbolic").css_classes(["flat", "circular"]).tooltip_text(crate::i18n::t("Nächste Variante (↓)")).focusable(false).build();
    up.connect_clicked(|_| step_tip(-1));
    down.connect_clicked(|_| step_tip(1));
    let arrows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    arrows.append(&up);
    arrows.append(&counter);
    arrows.append(&down);
    arrows.set_valign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&arrows);
    row.append(&label);
    let popover = gtk::Popover::builder().child(&row).autohide(false).has_arrow(false).position(gtk::PositionType::Bottom).focusable(false).can_focus(false).build();
    popover.add_css_class("kladde-calltip");
    popover.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Parameterhinweis"))]);
    Tip { view: glib::WeakRef::new(), popover, label, counter, arrows, name: String::new(), which: 0 }
}

fn step_tip(d: i32) {
    let v = TIP.with(|t| t.borrow().as_ref().and_then(|t| t.view.upgrade()));
    if let Some(v) = v {
        update_calltip(&v, d, true);
    }
}

// ---------------------------------------------------------------------------
// path completion
// ---------------------------------------------------------------------------

thread_local! {
    static PATHS: RefCell<Option<(gtk::Popover, gtk::ListBox, Vec<String>)>> = const { RefCell::new(None) };
}

/// (checks) the shown entries of the path completion.
pub fn path_state() -> Option<Vec<String>> {
    PATHS.with(|p| p.borrow().as_ref().filter(|(pop, _, _)| pop.is_visible()).map(|(_, l, _)| {
        let mut v = Vec::new();
        let mut c = l.first_child();
        while let Some(w) = c {
            if let Some(r) = w.downcast_ref::<adw::ActionRow>() {
                v.push(r.title().to_string());
            }
            c = w.next_sibling();
        }
        v
    }))
}

/// (checks) choose entry `i` of the path completion.
pub fn path_choose(i: usize) {
    let row = PATHS.with(|p| p.borrow().as_ref().and_then(|(_, l, _)| l.row_at_index(i as i32)));
    if let Some(r) = row {
        r.activate();
    }
}

/// Strg+Alt+Leer: the entries of the folder of the path before the cursor.
pub fn complete_path(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    if d.edit_block().is_some() {
        return;
    }
    let buf = d.buffer.clone().upcast::<gtk::TextBuffer>();
    let (before, _) = line_before_cursor(&buf);
    let typed = autocomplete::path_before(&before).to_string();
    let base = d.path().and_then(|p| p.parent().map(|x| x.to_path_buf())).or_else(|| std::env::current_dir().ok());
    let home = glib::home_dir();
    // round 22: the folder is read in a worker thread with a time limit (a
    // network folder that does not answer never stops the window)
    let (w, dw, edits) = (Rc::downgrade(ed), Rc::downgrade(&d), d.edits.get());
    glib::spawn_future_local(async move {
        let job = gio::spawn_blocking(move || autocomplete::path_entries(&typed, base.as_deref(), Some(&home), 300));
        let r = glib::future_with_timeout(std::time::Duration::from_secs(3), job).await;
        let (Some(ed), Some(d)) = (w.upgrade(), dw.upgrade()) else { return };
        match r {
            Ok(Ok(entries)) => {
                // only when the text and the tab are still the same
                if d.edits.get() != edits || !ed.current().is_some_and(|c| Rc::ptr_eq(&c, &d)) {
                    return;
                }
                show_paths(&ed, &d, entries);
            }
            Ok(Err(_)) => {}
            Err(_) => ed.toast(crate::i18n::t("Der Ordner antwortet nicht – keine Pfadvorschläge")),
        }
    });
}

fn show_paths(ed: &Rc<Editor>, d: &Rc<Document>, entries: Vec<(String, String, bool)>) {
    let view = d.active_view();
    let buf = d.buffer.clone().upcast::<gtk::TextBuffer>();
    let (_, it) = line_before_cursor(&buf);
    if entries.is_empty() {
        ed.toast(crate::i18n::t("Keine passenden Dateien oder Ordner"));
        return;
    }
    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Browse).css_classes(["navigation-sidebar"]).build();
    for (_, shown, dir) in &entries {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(shown).as_str()).activatable(true).build();
        row.add_prefix(&gtk::Image::from_icon_name(if *dir { "folder-symbolic" } else { "text-x-generic-symbolic" }));
        list.append(&row);
    }
    let scroller = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(320).min_content_width(280).build();
    let popover = gtk::Popover::builder().child(&scroller).has_arrow(false).position(gtk::PositionType::Bottom).build();
    popover.add_css_class("kladde-paths");
    popover.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Pfad vervollständigen"))]);
    popover.set_parent(&view);
    popover.set_pointing_to(Some(&rect_at(&view, &it)));
    let inserts: Vec<String> = entries.iter().map(|e| e.0.clone()).collect();
    let (dw, pw, vw) = (Rc::downgrade(d), popover.downgrade(), view.downgrade());
    let ins = inserts.clone();
    list.connect_row_activated(move |_, row| {
        let (Some(d), Some(p)) = (dw.upgrade(), pw.upgrade()) else { return };
        if let Some(text) = ins.get(row.index() as usize) {
            let t = text.clone();
            let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert_at_cursor(&t));
        }
        p.popdown();
        if let Some(v) = vw.upgrade() {
            v.grab_focus();
        }
    });
    let vw = view.downgrade();
    popover.connect_closed(move |p| {
        let p = p.clone();
        glib::idle_add_local_once(move || {
            if p.parent().is_some() {
                p.unparent();
            }
        });
        if let Some(v) = vw.upgrade() {
            v.grab_focus();
        }
    });
    PATHS.with(|p| *p.borrow_mut() = Some((popover.clone(), list.clone(), inserts)));
    popover.popup();
    if let Some(r) = list.row_at_index(0) {
        list.select_row(Some(&r));
        r.grab_focus();
    }
}

// ---------------------------------------------------------------------------
// per view
// ---------------------------------------------------------------------------

/// The keys of the calltip in a view: "(" / "," / ")" update it, ↑/↓ switch
/// overloads while it is open, Esc closes it; moving the cursor updates it.
pub fn attach(doc: &Rc<Document>, view: &sourceview5::View) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let vw = view.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(view) = vw.upgrade() else { return glib::Propagation::Proceed };
        let plain = !state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK);
        if tip_visible_for(&view) && plain {
            match key {
                gdk::Key::Up => {
                    update_calltip(&view, -1, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Down => {
                    update_calltip(&view, 1, true);
                    return glib::Propagation::Stop;
                }
                gdk::Key::Escape => {
                    hide_calltip();
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if config().calltips && key.to_unicode().is_some_and(|c| matches!(c, '(' | ',' | ')' | ' ')) {
            let typed = key.to_unicode();
            let v = view.downgrade();
            glib::idle_add_local_once(move || {
                if let Some(v) = v.upgrade() {
                    // the start character of a call opens the hint: "(" – or the
                    // space after a command in the shell list
                    let start = v.buffer().downcast_ref::<sourceview5::Buffer>().and_then(|b| b.language()).and_then(|l| autocomplete::api_for(l.id().as_str())).map(|a| a.start);
                    update_calltip(&v, 0, typed.is_some() && typed == start);
                }
            });
        }
        glib::Propagation::Proceed
    });
    view.add_controller(keys);
    let vw = view.downgrade();
    doc.buffer.connect_notify_local(Some("cursor-position"), move |_, _| {
        if let Some(v) = vw.upgrade() {
            if tip_visible_for(&v) {
                let v2 = v.downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(v) = v2.upgrade() {
                        update_calltip(&v, 0, false);
                    }
                });
            }
        }
    });
    let focus = gtk::EventControllerFocus::new();
    let vw = view.downgrade();
    focus.connect_leave(move |_| {
        if let Some(v) = vw.upgrade() {
            if tip_visible_for(&v) {
                hide_calltip();
            }
        }
    });
    view.add_controller(focus);
    view.connect_unrealize(forget_view);
}

/// Ctrl+Shift+Space: the hint for the call at the cursor.
pub fn show_calltip(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let v = d.active_view();
    update_calltip(&v, 0, true);
    if calltip_state().is_none() {
        ed.toast(crate::i18n::t("Kein Funktionsaufruf mit bekannten Parametern an der Schreibmarke"));
    }
}

/// Adds or removes the language provider of a view's completion.
pub fn set_provider(view: &sourceview5::View, on: bool) {
    let c = view.completion();
    let p = provider();
    // SAFETY: the key is only ever used with a bool value
    let has = unsafe { c.data::<bool>("kladde-lang").is_some() };
    if on && !has {
        c.add_provider(&p);
        unsafe { c.set_data("kladde-lang", true) };
    } else if !on && has {
        c.remove_provider(&p);
        // SAFETY: same key and type as above
        unsafe {
            c.steal_data::<bool>("kladde-lang");
        }
    }
}

/// "API-Liste importieren …": an autoCompletion file of Notepad++ for the
/// current tab's language.
pub fn import_dialog(ed: &Rc<Editor>) {
    let lang = ed.current().and_then(|d| d.language_id());
    let Some(lang) = lang else {
        ed.show_error(crate::i18n::t("Keine Sprache"), crate::i18n::t("Wählen Sie zuerst die Sprache des Tabs, für die die Liste gelten soll."));
        return;
    };
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(crate::i18n::t("Autovervollständigung von Notepad++ (XML)")));
    filter.add_pattern("*.xml");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let fd = gtk::FileDialog::builder().title(crate::tr!("API-Liste für „{lang}“ importieren")).filters(&filters).modal(true).build();
    let w = Rc::downgrade(ed);
    fd.open(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
        let lang = lang.clone();
        glib::spawn_future_local(async move {
            let r = crate::safeopen::read_capped(&f, crate::udl::MAX_IMPORT as u64 + 1, std::time::Duration::from_secs(10))
                .await
                .and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine UTF-8-Textdatei").to_string()));
            let text = match r {
                Ok(t) => t,
                Err(e) => return ed.show_error(crate::i18n::t("Liste nicht importiert"), &e),
            };
            // round 22: checking and storing in a worker thread
            let (l2, ed2) = (lang.clone(), ed.clone());
            crate::udlui::in_background(
                &ed,
                crate::i18n::t("API-Liste wird importiert …"),
                move |cancel, progress| {
                    progress(0.1);
                    if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        return Err(crate::i18n::t("Import abgebrochen").to_string());
                    }
                    autocomplete::store_api(&l2, &text)
                },
                move |r| match r {
                    Ok(n) => {
                        autocomplete::reload();
                        ed2.toast(&crate::trn!(n, "{n} Eintrag für „{lang}“ importiert", "{n} Einträge für „{lang}“ importiert"));
                    }
                    Err(e) => ed2.show_error(crate::i18n::t("Liste nicht importiert"), &e),
                },
            );
        });
    });
}

/// The completion part of the preferences ("Eingabe").
pub fn preferences(ed: &Rc<Editor>, group: &adw::PreferencesGroup) {
    let s = ed.settings.borrow().clone();
    let min = adw::SpinRow::with_range(1.0, 9.0, 1.0);
    min.set_title(crate::i18n::t("Vorschläge ab … Zeichen"));
    min.set_value(s.ac_min_chars as f64);
    let w = Rc::downgrade(ed);
    min.connect_value_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().ac_min_chars = r.value() as u32;
            ed.apply_settings_to_all();
        }
    });
    group.add(&min);
    let mode = adw::ComboRow::builder()
        .title(crate::i18n::t("Vorschläge"))
        .model(&gtk::StringList::new(&[crate::i18n::t("Wörter im Dokument"), crate::i18n::t("Funktionen und Schlüsselwörter der Sprache"), "Beides"]))
        .selected(s.ac_mode.min(2))
        .build();
    let w = Rc::downgrade(ed);
    mode.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().ac_mode = r.selected();
            ed.apply_settings_to_all();
        }
    });
    group.add(&mode);
    for (title, sub, get, set) in [
        (crate::i18n::t("Groß-/Kleinschreibung ignorieren"), crate::i18n::t("„pri“ schlägt auch „Print“ vor"), (|s: &crate::settings::Settings| s.ac_ignore_case) as fn(&crate::settings::Settings) -> bool, (|s: &mut crate::settings::Settings, v| s.ac_ignore_case = v) as fn(&mut crate::settings::Settings, bool)),
        ("Parameterhinweise", crate::i18n::t("Bei „(“ die Parameter der Funktion zeigen (↑/↓: weitere Varianten)"), |s| s.calltips, |s, v| s.calltips = v),
    ] {
        let row = adw::SwitchRow::builder().title(title).subtitle(sub).active(get(&s)).build();
        let w = Rc::downgrade(ed);
        row.connect_active_notify(move |r| {
            if let Some(ed) = w.upgrade() {
                set(&mut ed.settings.borrow_mut(), r.is_active());
                ed.apply_settings_to_all();
            }
        });
        group.add(&row);
    }
    let import = adw::ButtonRow::builder().title(crate::i18n::t("API-Liste importieren …")).build();
    import.set_tooltip_text(Some(crate::i18n::t("Eine Autovervollständigungs-Datei von Notepad++ (XML) für die Sprache des aktuellen Tabs")));
    let w = Rc::downgrade(ed);
    import.connect_activated(move |_| {
        if let Some(ed) = w.upgrade() {
            import_dialog(&ed);
        }
    });
    group.add(&import);
}
