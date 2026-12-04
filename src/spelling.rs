// SPDX-License-Identifier: GPL-3.0-or-later
//! Rechtschreibprüfung (Paket G, like Notepad++'s DSpellCheck) with
//! libspelling – the spell checker made for GtkSourceView 5 (GNOME Text
//! Editor uses it). libspelling is loaded when the program runs (dlopen of
//! libspelling-1.so.2: the Flatpak builds it as a module of its own; on other
//! systems the package "libspelling" provides it); without it the commands
//! say so clearly. The dictionaries come from enchant (hunspell, nuspell).
//!
//! In code only comments and strings are checked: libspelling leaves out
//! every text that GtkSourceView marks with the context class
//! "no-spell-check" (the language files do that for code). Suggestions,
//! "Zum Wörterbuch hinzufügen" and "Ignorieren" are in the context menu (the
//! menu and actions of libspelling); a word is only replaced when the person
//! picks a suggestion. Checking runs in small steps while the window is idle
//! (libspelling), so a big document never blocks the window.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::rc::Rc;
use std::sync::OnceLock;

use gtk::glib::translate::{from_glib_full, from_glib_none, ToGlibPtr};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::document::Document;
use crate::editor::Editor;

type P = *mut c_void;

struct Lib {
    adapter_new: unsafe extern "C" fn(P, P) -> P,
    adapter_set_enabled: unsafe extern "C" fn(P, c_int),
    adapter_get_enabled: unsafe extern "C" fn(P) -> c_int,
    adapter_set_language: unsafe extern "C" fn(P, *const c_char),
    adapter_get_tag: unsafe extern "C" fn(P) -> P,
    adapter_get_menu_model: unsafe extern "C" fn(P) -> P,
    adapter_update_corrections: unsafe extern "C" fn(P),
    checker_get_default: unsafe extern "C" fn() -> P,
    checker_check_word: unsafe extern "C" fn(P, *const c_char, isize) -> c_int,
    provider_get_default: unsafe extern "C" fn() -> P,
    provider_list_languages: unsafe extern "C" fn(P) -> P,
    provider_get_default_code: unsafe extern "C" fn(P) -> *const c_char,
    language_get_code: unsafe extern "C" fn(P) -> *const c_char,
    language_get_name: unsafe extern "C" fn(P) -> *const c_char,
}

// SAFETY: only function pointers into a library that stays loaded
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

static LIB: OnceLock<Option<Lib>> = OnceLock::new();

fn lib() -> Option<&'static Lib> {
    LIB.get_or_init(|| {
        if std::env::var("KLADDE_TEST_NO_SPELLING").is_ok() {
            return None;
        }
        // SAFETY: dlopen/dlsym with valid names; the symbols have the C types declared above
        unsafe {
            let h = ["libspelling-1.so.2", "libspelling-1.so"].iter().find_map(|n| {
                let c = CString::new(*n).ok()?;
                let h = libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
                (!h.is_null()).then_some(h)
            })?;
            macro_rules! sym {
                ($n:literal) => {{
                    let c = CString::new($n).ok()?;
                    let s = libc::dlsym(h, c.as_ptr());
                    if s.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*mut c_void, _>(s)
                }};
            }
            let init: unsafe extern "C" fn() = sym!("spelling_init");
            init();
            Some(Lib {
                adapter_new: sym!("spelling_text_buffer_adapter_new"),
                adapter_set_enabled: sym!("spelling_text_buffer_adapter_set_enabled"),
                adapter_get_enabled: sym!("spelling_text_buffer_adapter_get_enabled"),
                adapter_set_language: sym!("spelling_text_buffer_adapter_set_language"),
                adapter_get_tag: sym!("spelling_text_buffer_adapter_get_tag"),
                adapter_get_menu_model: sym!("spelling_text_buffer_adapter_get_menu_model"),
                adapter_update_corrections: sym!("spelling_text_buffer_adapter_update_corrections"),
                checker_get_default: sym!("spelling_checker_get_default"),
                checker_check_word: sym!("spelling_checker_check_word"),
                provider_get_default: sym!("spelling_provider_get_default"),
                provider_list_languages: sym!("spelling_provider_list_languages"),
                provider_get_default_code: sym!("spelling_provider_get_default_code"),
                language_get_code: sym!("spelling_language_get_code"),
                language_get_name: sym!("spelling_language_get_name"),
            })
        }
    })
    .as_ref()
}

/// Whether spell checking can work here (libspelling found).
pub fn available() -> bool {
    lib().is_some()
}

/// The message when it can't.
pub fn missing_text() -> &'static str {
    crate::i18n::t("Die Rechtschreibprüfung braucht libspelling (Paket „libspelling“) – sie wurde nicht gefunden.")
}

fn cstr(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        // SAFETY: a NUL-terminated string owned by libspelling
        unsafe { CStr::from_ptr(p) }.to_string_lossy().to_string()
    }
}

/// The dictionaries enchant knows: (code, name), sorted by name.
pub fn languages() -> Vec<(String, String)> {
    let Some(l) = lib() else { return Vec::new() };
    // SAFETY: libspelling calls; the list is a GListModel we own
    unsafe {
        let prov = (l.provider_get_default)();
        if prov.is_null() {
            return Vec::new();
        }
        let model: gio::ListModel = from_glib_full((l.provider_list_languages)(prov) as *mut gio::ffi::GListModel);
        let mut v: Vec<(String, String)> = (0..model.n_items())
            .filter_map(|i| model.item(i))
            .map(|o| {
                let p = o.as_ptr() as P;
                (cstr((l.language_get_code)(p)), cstr((l.language_get_name)(p)))
            })
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v.dedup_by(|a, b| a.0 == b.0);
        v
    }
}

/// The language enchant would take (from the system language).
pub fn default_language() -> String {
    let Some(l) = lib() else { return String::new() };
    // SAFETY: libspelling calls
    unsafe { cstr((l.provider_get_default_code)((l.provider_get_default)())) }
}

/// Whether `word` is spelled right for the default checker.
pub fn check_word(word: &str) -> Option<bool> {
    let l = lib()?;
    let c = CString::new(word).ok()?;
    // SAFETY: libspelling call with a valid string and its length
    Some(unsafe { (l.checker_check_word)((l.checker_get_default)(), c.as_ptr(), word.len() as isize) } != 0)
}

/// The adapter of a document (made on first use).
fn adapter(d: &Document) -> Option<glib::Object> {
    let l = lib()?;
    // SAFETY: the key is only used with a glib::Object
    if let Some(a) = unsafe { d.buffer.data::<glib::Object>("kladde-spelling") } {
        return Some(unsafe { a.as_ref() }.clone());
    }
    // SAFETY: a GtkSourceBuffer and the default checker; the new object is ours
    let a: glib::Object = unsafe {
        let buf: *mut sourceview5::ffi::GtkSourceBuffer = d.buffer.to_glib_none().0;
        from_glib_full((l.adapter_new)(buf as P, (l.checker_get_default)()) as *mut glib::gobject_ffi::GObject)
    };
    unsafe { d.buffer.set_data("kladde-spelling", a.clone()) };
    // the actions (add, ignore, correct …) for the context menu of every
    // view: Kladde++'s own group in front of libspelling's (round 27)
    let group = wrapper(d, &a);
    for v in d.views() {
        v.insert_action_group("spelling", Some(&group));
    }
    Some(a)
}

/// Spell checking of `d` on or off, with `language` (empty: the default).
pub fn set(d: &Document, on: bool, language: &str) -> bool {
    let Some(l) = lib() else { return false };
    if !on {
        // SAFETY: the key is only used with a glib::Object
        if let Some(a) = unsafe { d.buffer.data::<glib::Object>("kladde-spelling") } {
            unsafe { (l.adapter_set_enabled)(a.as_ref().as_ptr() as P, 0) };
        }
        return true;
    }
    let Some(a) = adapter(d) else { return false };
    let p = a.as_ptr() as P;
    // SAFETY: libspelling calls on our adapter
    unsafe {
        if !language.is_empty() {
            if let Ok(c) = CString::new(language) {
                (l.adapter_set_language)(p, c.as_ptr());
            }
        }
        (l.adapter_set_enabled)(p, 1);
    }
    true
}

pub fn enabled(d: &Document) -> bool {
    let Some(l) = lib() else { return false };
    // SAFETY: the key is only used with a glib::Object
    unsafe { d.buffer.data::<glib::Object>("kladde-spelling").is_some_and(|a| (l.adapter_get_enabled)(a.as_ref().as_ptr() as P) != 0) }
}

/// (checks) the actions of the spelling menu of `d` (add, ignore, correct …).
pub fn action_names(d: &Document) -> Vec<String> {
    // SAFETY: the key is only used with a glib::Object
    let a = unsafe { d.buffer.data::<glib::Object>("kladde-spelling") }.map(|a| unsafe { a.as_ref() }.clone());
    a.and_then(|a| a.dynamic_cast::<gio::ActionGroup>().ok()).map(|g| g.list_actions().iter().map(|x| x.to_string()).collect()).unwrap_or_default()
}

/// (checks) the state of the spelling menu of `d`: ("add" enabled, "ignore" enabled, the word).
#[allow(dead_code)]
pub fn menu_state(d: &Document) -> Option<(bool, bool, String)> {
    // SAFETY: the key is only used with a gio::SimpleActionGroup
    let g = unsafe { d.buffer.data::<gio::SimpleActionGroup>("kladde-spelling-actions") }.map(|g| unsafe { g.as_ref() }.clone())?;
    let word = unsafe { d.buffer.data::<String>("kladde-spelling-word") }.map(|w| unsafe { w.as_ref() }.clone()).unwrap_or_default();
    Some((g.is_action_enabled("add"), g.is_action_enabled("ignore"), word))
}

/// The actions that need a word under the cursor.
const WORD_ACTIONS: &[&str] = &["add", "ignore", "correct"];

/// The misspelled word at the cursor of `d`, if any (asked from the spell
/// checker like libspelling's own menu does – libspelling leaves the word
/// the cursor stands in unmarked; text GtkSourceView marks as code is left
/// out).
fn word_at_cursor(d: &Document) -> Option<String> {
    let it = crate::selection::cursor(d);
    if sourceview5::prelude::BufferExt::iter_has_context_class(&d.buffer, &it, "no-spell-check") {
        return None;
    }
    let (mut s, mut e) = (it, it);
    if !s.starts_word() {
        if !s.inside_word() && !s.ends_word() {
            return None;
        }
        s.backward_word_start();
    }
    if !e.ends_word() {
        e.forward_word_end();
    }
    if e.offset() <= s.offset() || e.offset() - s.offset() > 100 {
        return None;
    }
    let w = d.buffer.text(&s, &e, true).to_string();
    if w.trim().is_empty() || w.chars().all(|c| c.is_numeric()) {
        return None;
    }
    (check_word(&w) == Some(false)).then_some(w)
}

/// Brings libspelling's suggestions and Kladde++'s menu actions up to the
/// word at the cursor now: "Hinzufügen", "Ignorieren" and the suggestions
/// only while a misspelled word is there.
pub fn refresh(d: &Document) {
    let Some(l) = lib() else { return };
    // SAFETY: the key is only used with a glib::Object
    let Some(a) = (unsafe { d.buffer.data::<glib::Object>("kladde-spelling") }).map(|a| unsafe { a.as_ref() }.clone()) else { return };
    let word = if enabled(d) { word_at_cursor(d) } else { None };
    if word.is_some() {
        // SAFETY: libspelling call on our adapter (a word is under the cursor)
        unsafe { (l.adapter_update_corrections)(a.as_ptr() as P) };
    }
    unsafe { d.buffer.set_data("kladde-spelling-word", word.clone().unwrap_or_default()) };
    let Some(g) = (unsafe { d.buffer.data::<gio::SimpleActionGroup>("kladde-spelling-actions") }).map(|g| unsafe { g.as_ref() }.clone()) else { return };
    let inner = a.dynamic_cast::<gio::ActionGroup>().ok();
    for n in WORD_ACTIONS {
        if let Some(act) = g.lookup_action(n).and_downcast::<gio::SimpleAction>() {
            act.set_enabled(word.is_some() && inner.as_ref().is_some_and(|i| i.has_action(n)));
        }
    }
}

/// Round 28 (N8): whether the personal word list of the language in use
/// may be written (see `textio::config_target`); Err: why not. enchant
/// keeps it as `<config>/enchant/<language>.dic` (in the Flatpak the app's
/// own config folder).
fn personal_dictionary_ok(inner: &gio::ActionGroup) -> Result<(), String> {
    let lang = inner.action_state("language").and_then(|v| v.get::<String>()).filter(|l| !l.is_empty()).unwrap_or_else(default_language);
    if lang.is_empty() || lang.contains('/') {
        return Ok(());
    }
    let p = glib::user_config_dir().join("enchant").join(format!("{lang}.dic"));
    crate::textio::config_target(&p).map(|_| ()).map_err(|e| crate::tr!("Das persönliche Wörterbuch „{}“ ist eine Verknüpfung, deren Ziel nicht sicher ist: {e}. Es wurde nichts hineingeschrieben.", p.display()))
}

/// Round 27: Kladde++'s "spelling" action group for the context menu. It has
/// libspelling's actions (same names, parameters and states) and passes
/// them on – "add", "ignore" and "correct" only when a misspelled word is
/// under the cursor and it is still the word the menu was made for (before,
/// "Ignorieren" without a word ended the program in libspelling).
fn wrapper(d: &Document, a: &glib::Object) -> gio::SimpleActionGroup {
    // SAFETY: the key is only used with a gio::SimpleActionGroup
    if let Some(g) = unsafe { d.buffer.data::<gio::SimpleActionGroup>("kladde-spelling-actions") } {
        return unsafe { g.as_ref() }.clone();
    }
    let group = gio::SimpleActionGroup::new();
    let Ok(inner) = a.clone().dynamic_cast::<gio::ActionGroup>() else { return group };
    for name in inner.list_actions() {
        let name = name.to_string();
        let ptype = inner.action_parameter_type(&name);
        let act = match inner.action_state(&name) {
            Some(st) => gio::SimpleAction::new_stateful(&name, ptype.as_deref(), &st),
            None => gio::SimpleAction::new(&name, ptype.as_deref()),
        };
        let needs_word = WORD_ACTIONS.contains(&name.as_str());
        act.set_enabled(!needs_word && inner.is_action_enabled(&name));
        let (wi, n2) = (inner.downgrade(), name.clone());
        let buf = d.buffer.downgrade();
        act.connect_activate(move |_, p| {
            let (Some(inner), Some(buf)) = (wi.upgrade(), buf.upgrade()) else { return };
            if needs_word {
                // the word now must be the one the menu was made for
                let Some(d) = crate::fileio::the_editor().and_then(|ed| ed.docs.borrow().iter().find(|d| d.buffer == buf).cloned()) else { return };
                let shown = unsafe { d.buffer.data::<String>("kladde-spelling-word") }.map(|w| unsafe { w.as_ref() }.clone()).unwrap_or_default();
                let now = word_at_cursor(&d);
                if shown.is_empty() || now.as_deref() != Some(shown.as_str()) || !inner.is_action_enabled(&n2) {
                    refresh(&d);
                    return;
                }
            }
            // round 28: "Zum Wörterbuch hinzufügen" writes the personal word list
            // (enchant appends to it and follows a link there) – only when it is
            // no link, or a link of the person to a file of the person in a
            // folder nobody else may write to (the rule of Kladde++'s settings)
            if n2 == "add" {
                if let Err(why) = personal_dictionary_ok(&inner) {
                    if let Some(ed) = crate::fileio::the_editor() {
                        ed.show_error(crate::i18n::t("Nicht zum Wörterbuch hinzugefügt"), &why);
                    }
                    return;
                }
            }
            inner.activate_action(&n2, p);
        });
        let (wi, n2) = (inner.downgrade(), name.clone());
        act.connect_change_state(move |_, v| {
            if let (Some(inner), Some(v)) = (wi.upgrade(), v) {
                inner.change_action_state(&n2, v);
            }
        });
        group.add_action(&act);
    }
    // libspelling's states (on/off, language) and the enabled flag of the others follow
    let wg = group.downgrade();
    inner.connect_action_state_changed(None, move |_, name, st| {
        if let Some(act) = wg.upgrade().and_then(|g| g.lookup_action(name)).and_downcast::<gio::SimpleAction>() {
            act.set_state(st);
        }
    });
    let wg = group.downgrade();
    inner.connect_action_enabled_changed(None, move |_, name, on| {
        if WORD_ACTIONS.contains(&name) {
            return;
        }
        if let Some(act) = wg.upgrade().and_then(|g| g.lookup_action(name)).and_downcast::<gio::SimpleAction>() {
            act.set_enabled(on);
        }
    });
    unsafe { d.buffer.set_data("kladde-spelling-actions", group.clone()) };
    // the cursor settles: the menu follows it (also for the keyboard)
    let timer: Rc<std::cell::RefCell<Option<glib::SourceId>>> = Rc::new(std::cell::RefCell::new(None));
    let buf = d.buffer.downgrade();
    d.buffer.connect_mark_set(move |_, _, mark| {
        if mark.name().as_deref() != Some("insert") {
            return;
        }
        if let Some(id) = timer.borrow_mut().take() {
            id.remove();
        }
        let (t2, buf) = (timer.clone(), buf.clone());
        *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            t2.borrow_mut().take();
            let Some(buf) = buf.upgrade() else { return };
            if let Some(d) = crate::fileio::the_editor().and_then(|ed| ed.docs.borrow().iter().find(|d| d.buffer == buf).cloned()) {
                refresh(&d);
            }
        }));
    });
    group
}

/// The tag libspelling puts on misspelled words.
pub fn error_tag(d: &Document) -> Option<gtk::TextTag> {
    let l = lib()?;
    let a = unsafe { d.buffer.data::<glib::Object>("kladde-spelling") }.map(|a| unsafe { a.as_ref() }.clone())?;
    // SAFETY: the tag belongs to the adapter's buffer
    let t: gtk::TextTag = unsafe { from_glib_none((l.adapter_get_tag)(a.as_ptr() as P) as *mut gtk::ffi::GtkTextTag) };
    Some(t)
}

/// The misspelled ranges found so far (char offsets).
pub fn errors(d: &Document) -> Vec<(i32, i32)> {
    let Some(t) = error_tag(d) else { return Vec::new() };
    let mut out = Vec::new();
    let mut it = d.buffer.start_iter();
    if it.has_tag(&t) {
        let mut e = it;
        e.forward_to_tag_toggle(Some(&t));
        out.push((it.offset(), e.offset()));
        it = e;
    }
    while it.forward_to_tag_toggle(Some(&t)) {
        if it.starts_tag(Some(&t)) {
            let mut e = it;
            e.forward_to_tag_toggle(Some(&t));
            out.push((it.offset(), e.offset()));
            it = e;
        }
    }
    out
}

/// "Nächster Rechtschreibfehler": the next marked word after the cursor (wraps).
pub fn next_error(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    if !available() {
        ed.toast(missing_text());
        return;
    }
    if !enabled(&d) {
        ed.toast(crate::i18n::t("Die Rechtschreibprüfung ist für dieses Dokument aus (Ansicht → Rechtschreibprüfung)"));
        return;
    }
    let cur = crate::selection::cursor(&d).offset();
    let all = errors(&d);
    let next = all.iter().find(|(s, _)| *s > cur).or(all.first());
    match next {
        Some((s, e)) => {
            d.unfold_containing(d.buffer.iter_at_offset(*s).line());
            d.buffer.select_range(&d.buffer.iter_at_offset(*s), &d.buffer.iter_at_offset(*e));
            d.active_view().scroll_to_mark(&d.buffer.get_insert(), 0.15, false, 0.0, 0.35);
        }
        None => ed.toast(crate::i18n::t("Keine Rechtschreibfehler gefunden")),
    }
}

/// The context menu of a view: the spelling part (suggestions, add, ignore)
/// on top of Kladde++'s entries; the suggestions follow the word under the
/// pointer (right click moves the cursor there when it is not in the selection).
pub fn attach_view(d: &Rc<Document>, view: &sourceview5::View) {
    let menu = gio::Menu::new();
    if let Some(l) = lib() {
        if let Some(a) = adapter(d) {
            // SAFETY: the menu model belongs to the adapter
            let m: gio::MenuModel = unsafe { from_glib_none((l.adapter_get_menu_model)(a.as_ptr() as P) as *mut gio::ffi::GMenuModel) };
            menu.append_section(None, &m);
            view.insert_action_group("spelling", Some(&wrapper(d, &a)));
            let click = gtk::GestureClick::builder().button(3).propagation_phase(gtk::PropagationPhase::Capture).build();
            let (wv, wa) = (view.downgrade(), a.downgrade());
            let d_click = Rc::downgrade(d);
            click.connect_pressed(move |_, _, x, y| {
                let (Some(v), Some(a)) = (wv.upgrade(), wa.upgrade()) else { return };
                let (bx, by) = v.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
                if let Some(it) = v.iter_at_location(bx, by) {
                    let buf = v.buffer();
                    let inside = buf.selection_bounds().is_some_and(|(s, e)| it.offset() >= s.offset() && it.offset() <= e.offset());
                    if !inside {
                        buf.place_cursor(&it);
                    }
                }
                let _ = a;
                if let Some(d) = d_click.upgrade() {
                    refresh(&d);
                }
            });
            view.add_controller(click);
            // round 27: the menu opened from the keyboard (Shift+F10, the menu
            // key) follows the word at the cursor too
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let wd = Rc::downgrade(d);
            keys.connect_key_pressed(move |_, key, _, state| {
                let menu_key = key == gtk::gdk::Key::Menu || (key == gtk::gdk::Key::F10 && state.contains(gtk::gdk::ModifierType::SHIFT_MASK));
                if menu_key {
                    if let Some(d) = wd.upgrade() {
                        refresh(&d);
                    }
                }
                glib::Propagation::Proceed
            });
            view.add_controller(keys);
        }
    }
    menu.append_section(None, &crate::ctxmenu::menu());
    view.set_extra_menu(Some(&menu));
}

/// Applies the settings to a document (global switch and language).
pub fn configure(s: &crate::settings::Settings, d: &Document) {
    if !available() {
        return;
    }
    // the per-document choice wins once made
    // SAFETY: the key is only used with a bool
    let own = unsafe { d.buffer.data::<bool>("kladde-spelling-own").map(|b| *b.as_ref()) };
    let on = own.unwrap_or(s.spell_check);
    if on || enabled(d) {
        set(d, on, &s.spell_language);
    }
}

/// The per-document switch (Ansicht → Rechtschreibprüfung).
pub fn toggle(ed: &Rc<Editor>, d: &Document) {
    if !available() {
        ed.toast(missing_text());
        return;
    }
    let on = !enabled(d);
    // SAFETY: the key is only used with a bool
    unsafe { d.buffer.set_data("kladde-spelling-own", on) };
    let lang = ed.settings.borrow().spell_language.clone();
    set(d, on, &lang);
    if on && languages().is_empty() {
        ed.toast(crate::i18n::t("Keine Wörterbücher gefunden (hunspell/enchant) – bitte ein Wörterbuch-Paket installieren"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn missing_library_is_reported_not_fatal() {
        // without libspelling everything says "not available" instead of failing
        if !super::available() {
            assert!(super::languages().is_empty());
            assert!(super::check_word("Haus").is_none());
        }
        assert!(super::missing_text().contains("libspelling"));
    }
}
