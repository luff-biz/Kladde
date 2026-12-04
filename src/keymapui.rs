// SPDX-License-Identifier: GPL-3.0-or-later
//! The key mapper (Preferences → Tastenkürzel) and the dialog that takes a
//! key press: every command of the ACTIONS table, the saved macros and the
//! saved "Ausführen" commands, with search; a key is assigned by pressing it,
//! a conflict is shown at once ("Dem anderen Befehl wegnehmen"), reserved keys
//! are refused. The own keys are a layer over the chosen profile; export and
//! import as a file.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;
use crate::keymap::{self, Owner};

/// Applies changed keys everywhere (window, editor, menus) and saves.
pub fn changed(ed: &Rc<Editor>) {
    crate::shortcuts::apply(ed);
    if !ed.screenshot_mode {
        ed.settings.borrow().save();
    }
}

/// What a pressed key means for `who`.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Free(String),
    /// taken by another – it can be taken away
    Taken(String, Owner),
    Refused(String),
}

pub fn judge(ed: &Editor, accel: &str, who: &Owner) -> Verdict {
    let s = ed.settings.borrow();
    match keymap::check(&s, accel, who) {
        Ok(k) => Verdict::Free(k),
        Err(e) => match keymap::holder(&s, accel, Some(who)) {
            Some(o) if keymap::reserved_why(&s, accel).is_none() => Verdict::Taken(keymap::canon(accel).unwrap_or_default(), o),
            _ => Verdict::Refused(e),
        },
    }
}

/// Sets `accel` for `who` (taking it from another one first when `take`).
pub fn commit(ed: &Rc<Editor>, who: &Owner, accel: &str, take: bool) -> bool {
    {
        let mut s = ed.settings.borrow_mut();
        if let Some(other) = keymap::holder(&s, accel, Some(who)) {
            if !take {
                return false;
            }
            keymap::take_away(&mut s, &other, accel);
        }
        keymap::assign(&mut s, who, accel, true);
    }
    changed(ed);
    true
}

/// The name of a pressed key (None: only a modifier, or nothing usable).
fn accel_of(key: gdk::Key, state: gdk::ModifierType) -> Option<String> {
    use gdk::ModifierType as M;
    let mods = state & (M::CONTROL_MASK | M::SHIFT_MASK | M::ALT_MASK | M::SUPER_MASK);
    let name = key.name()?;
    if ["Control_L", "Control_R", "Shift_L", "Shift_R", "Alt_L", "Alt_R", "Super_L", "Super_R", "Meta_L", "Meta_R", "ISO_Level3_Shift"].contains(&name.as_str()) {
        return None;
    }
    Some(gtk::accelerator_name(key.to_lower(), mods).to_string())
}

/// "Tastenkürzel festlegen": waits for a key press, shows at once whether the
/// key is free, taken (with "Dem anderen Befehl wegnehmen") or reserved.
/// `done` gets the key that was set (None: cancelled).
pub fn capture(ed: &Rc<Editor>, title: &str, who: Owner, done: impl Fn(Option<String>) + 'static) {
    let dialog = adw::AlertDialog::new(Some(&crate::tr!("Tastenkürzel für {title}")), Some(crate::i18n::t("Jetzt die gewünschte Tastenkombination drücken.")));
    let shown = gtk::Label::builder().label(crate::i18n::t("–")).css_classes(["title-1"]).build();
    let info = gtk::Label::builder().wrap(true).justify(gtk::Justification::Center).build();
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 12);
    bx.append(&shown);
    bx.append(&info);
    dialog.set_extra_child(Some(&bx));
    dialog.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("take", crate::i18n::t("Dem anderen _Befehl wegnehmen")), ("set", crate::i18n::t("_Übernehmen"))]);
    dialog.set_response_appearance("set", adw::ResponseAppearance::Suggested);
    dialog.set_response_appearance("take", adw::ResponseAppearance::Destructive);
    dialog.set_response_enabled("set", false);
    dialog.set_response_enabled("take", false);
    dialog.set_close_response("cancel");
    let pending: Rc<std::cell::RefCell<Option<String>>> = Rc::new(std::cell::RefCell::new(None));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (w, dl, shown, info, pending, who) = (Rc::downgrade(ed), dialog.clone(), shown.clone(), info.clone(), pending.clone(), who.clone());
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(ed) = w.upgrade() else { return glib::Propagation::Proceed };
            // Esc alone cancels (it is reserved anyway)
            if key == gdk::Key::Escape && (state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK)).is_empty() {
                return glib::Propagation::Proceed;
            }
            let Some(accel) = accel_of(key, state) else { return glib::Propagation::Stop };
            shown.set_label(&keymap::label(&accel));
            match judge(&ed, &accel, &who) {
                Verdict::Free(k) => {
                    info.set_label(crate::i18n::t("Frei."));
                    *pending.borrow_mut() = Some(k);
                    dl.set_response_enabled("set", true);
                    dl.set_response_enabled("take", false);
                }
                Verdict::Taken(k, o) => {
                    info.set_label(&crate::tr!("Schon vergeben für {}.", o.describe(&ed.settings.borrow())));
                    *pending.borrow_mut() = Some(k);
                    dl.set_response_enabled("set", false);
                    dl.set_response_enabled("take", true);
                }
                Verdict::Refused(why) => {
                    info.set_label(&why);
                    *pending.borrow_mut() = None;
                    dl.set_response_enabled("set", false);
                    dl.set_response_enabled("take", false);
                }
            }
            glib::Propagation::Stop
        });
    }
    dialog.add_controller(keys);
    let (w, done) = (Rc::downgrade(ed), Rc::new(done));
    dialog.connect_response(None, move |_, r| {
        let Some(ed) = w.upgrade() else { return };
        let key = pending.borrow().clone();
        match (r, key) {
            ("set", Some(k)) => {
                commit(&ed, &who, &k, false);
                done(Some(k));
            }
            ("take", Some(k)) => {
                commit(&ed, &who, &k, true);
                done(Some(k));
            }
            _ => done(None),
        }
    });
    dialog.present(Some(&ed.window));
}

fn keys_text(keys: &[String]) -> String {
    if keys.is_empty() {
        crate::i18n::t("kein Kürzel").into()
    } else {
        keys.iter().map(|k| keymap::label(k)).collect::<Vec<_>>().join(", ")
    }
}

/// The preferences page "Tastenkürzel".
pub fn preferences_page(ed: &Rc<Editor>, dialog: &adw::PreferencesDialog) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Tastenkürzel")).icon_name("preferences-desktop-keyboard-shortcuts-symbolic").name("keys").build();
    let top = adw::PreferencesGroup::builder()
        .description(crate::i18n::t("Eigene Kürzel liegen als Schicht über dem gewählten Profil (Notepad++ oder GNOME). Reservierte Tasten (Zwischenablage, Tab-Leiste, Alt+Ziffer, Strg+Q, F10 …) sind nicht vergebbar."))
        .build();
    let search = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Befehl suchen …")).hexpand(true).build();
    let export = gtk::Button::builder().label(crate::i18n::t("Exportieren …")).build();
    let import = gtk::Button::builder().label(crate::i18n::t("Importieren …")).build();
    let reset_all = gtk::Button::builder().label(crate::i18n::t("Alle eigenen zurücksetzen")).css_classes(["destructive-action"]).build();
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.append(&search);
    bar.append(&export);
    bar.append(&import);
    bar.append(&reset_all);
    top.add(&bar);
    page.add(&top);
    let rows: Rc<std::cell::RefCell<Vec<(adw::ActionRow, String)>>> = Rc::new(std::cell::RefCell::new(Vec::new()));
    let groups: Rc<std::cell::RefCell<Vec<adw::PreferencesGroup>>> = Rc::new(std::cell::RefCell::new(Vec::new()));
    let build: Rc<dyn Fn()> = {
        let (w, page, rows, groups, search) = (Rc::downgrade(ed), page.clone(), rows.clone(), groups.clone(), search.clone());
        Rc::new(move || {
            let Some(ed) = w.upgrade() else { return };
            for g in groups.borrow_mut().drain(..) {
                page.remove(&g);
            }
            rows.borrow_mut().clear();
            let s = ed.settings.borrow().clone();
            let mut sections: Vec<&str> = Vec::new();
            for (_, _, sec) in crate::shortcuts::ACTIONS {
                if !sections.contains(sec) {
                    sections.push(sec);
                }
            }
            let mut entries: Vec<(String, Vec<(Owner, String, Vec<String>, bool)>)> = sections
                .iter()
                .map(|sec| {
                    let list = crate::shortcuts::ACTIONS
                        .iter()
                        .filter(|(_, _, x)| x == sec)
                        .map(|(a, l, _)| (Owner::Action(a.to_string()), crate::i18n::t(l).to_string(), keymap::keys_of(&s, a), s.custom_keys.contains_key(*a)))
                        .collect();
                    (crate::i18n::t(sec).to_string(), list)
                })
                .collect();
            entries.push((
                crate::i18n::t("Gespeicherte Makros").into(),
                s.saved_macros.iter().enumerate().map(|(i, m)| (Owner::Macro(i), m.name.clone(), (!m.accel.is_empty()).then(|| vec![m.accel.clone()]).unwrap_or_default(), !m.accel.is_empty())).collect(),
            ));
            entries.push((
                crate::i18n::t("Ausführen-Befehle").into(),
                s.run_commands.iter().enumerate().map(|(i, c)| (Owner::Run(i), c.name.clone(), (!c.accel.is_empty()).then(|| vec![c.accel.clone()]).unwrap_or_default(), !c.accel.is_empty())).collect(),
            ));
            for (sec, list) in entries {
                if list.is_empty() {
                    continue;
                }
                let g = adw::PreferencesGroup::builder().title(glib::markup_escape_text(&sec).as_str()).build();
                for (who, label, keys, own) in list {
                    let row = adw::ActionRow::builder()
                        .title(glib::markup_escape_text(&label).as_str())
                        .subtitle(glib::markup_escape_text(&format!("{}{}", keys_text(&keys), if own && matches!(who, Owner::Action(_)) { " · eigene Belegung" } else { "" })).as_str())
                        .build();
                    let set = gtk::Button::builder().icon_name("input-keyboard-symbolic").tooltip_text(crate::i18n::t("Kürzel festlegen (Taste drücken)")).valign(gtk::Align::Center).css_classes(["flat"]).build();
                    let clear = gtk::Button::builder().icon_name("edit-clear-symbolic").tooltip_text(crate::i18n::t("Kein Kürzel")).valign(gtk::Align::Center).css_classes(["flat"]).sensitive(!keys.is_empty()).build();
                    let reset = gtk::Button::builder().icon_name("edit-undo-symbolic").tooltip_text("Zurücksetzen (Profil)").valign(gtk::Align::Center).css_classes(["flat"]).visible(own && matches!(who, Owner::Action(_))).build();
                    for b in [&set, &clear, &reset] {
                        row.add_suffix(b);
                    }
                    row.set_activatable_widget(Some(&set));
                    let (w2, who2, label2) = (Rc::downgrade(&ed), who.clone(), label.clone());
                    let rb = REBUILD.with(|r| r.borrow().clone());
                    let rb2 = rb.clone();
                    set.connect_clicked(move |_| {
                        let Some(ed) = w2.upgrade() else { return };
                        let rb = rb.clone();
                        capture(&ed, &crate::tr!("„{label2}“"), who2.clone(), move |_| {
                            if let Some(f) = rb.as_ref().and_then(|f| f.upgrade()) {
                                f();
                            }
                        });
                    });
                    let (w3, who3) = (Rc::downgrade(&ed), who.clone());
                    let rb3 = rb2.clone();
                    clear.connect_clicked(move |_| {
                        let Some(ed) = w3.upgrade() else { return };
                        {
                            let mut s = ed.settings.borrow_mut();
                            match &who3 {
                                Owner::Action(a) => {
                                    s.custom_keys.insert(a.clone(), Vec::new());
                                }
                                o => keymap::reset(&mut s, o),
                            }
                        }
                        changed(&ed);
                        if let Some(f) = rb3.as_ref().and_then(|f| f.upgrade()) {
                            f();
                        }
                    });
                    let (w4, who4) = (Rc::downgrade(&ed), who.clone());
                    reset.connect_clicked(move |_| {
                        let Some(ed) = w4.upgrade() else { return };
                        let profile_keys = match &who4 {
                            Owner::Action(a) => crate::shortcuts::accels_for(ed.settings.borrow().shortcut_profile, a).iter().map(|k| k.to_string()).collect(),
                            _ => Vec::new(),
                        };
                        // the profile's key may have been given to another command meanwhile
                        let taken: Vec<String> = profile_keys.iter().filter(|k| keymap::holder(&ed.settings.borrow(), k, Some(&who4)).is_some()).cloned().collect();
                        if !taken.is_empty() {
                            ed.toast(&crate::tr!("Zurücksetzen nicht möglich: {} ist jetzt anders vergeben", taken.iter().map(|k| keymap::label(k)).collect::<Vec<_>>().join(", ")));
                            return;
                        }
                        keymap::reset(&mut ed.settings.borrow_mut(), &who4);
                        changed(&ed);
                        if let Some(f) = rb2.as_ref().and_then(|f| f.upgrade()) {
                            f();
                        }
                    });
                    rows.borrow_mut().push((row.clone(), format!("{label} {sec} {}", keys_text(&keys)).to_lowercase()));
                    g.add(&row);
                }
                page.add(&g);
                groups.borrow_mut().push(g);
            }
            filter(&rows.borrow(), &search.text());
        })
    };
    REBUILD.with(|r| *r.borrow_mut() = Some(Rc::downgrade(&build)));
    // the builder lives as long as the newest page
    KEEP.with(|k| *k.borrow_mut() = Some(build.clone()));
    build();
    {
        let rows = rows.clone();
        search.connect_search_changed(move |e| filter(&rows.borrow(), &e.text()));
    }
    {
        let (w, dl) = (Rc::downgrade(ed), dialog.clone());
        export.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            // Korrekturrunde M (N6): an export is a file of the person – not in a run that writes nothing
            if let Some(why) = crate::fileio::fs_writes_blocked() {
                ed.toast(why);
                return;
            }
            let fd = gtk::FileDialog::builder().title(crate::i18n::t("Kürzel exportieren")).initial_name("kladde-tastenkuerzel.json").modal(true).build();
            let parent = dl.root().and_downcast::<gtk::Window>();
            let text = keymap::export(&ed.settings.borrow());
            let w = Rc::downgrade(&ed);
            fd.save(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
                let Some(p) = f.path() else { return };
                match crate::textio::atomic_write_config(&p, text.as_bytes(), false) {
                    Ok(()) => ed.toast(crate::i18n::t("Kürzel exportiert")),
                    Err(e) => ed.show_error(crate::i18n::t("Export fehlgeschlagen"), &e.to_string()),
                }
            });
        });
    }
    {
        let (w, dl, b) = (Rc::downgrade(ed), dialog.clone(), Rc::downgrade(&build));
        import.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            let fd = gtk::FileDialog::builder().title(crate::i18n::t("Kürzel importieren")).modal(true).build();
            let parent = dl.root().and_downcast::<gtk::Window>();
            let (w, b) = (Rc::downgrade(&ed), b.clone());
            fd.open(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
                let b = b.clone();
                glib::spawn_future_local(async move {
                    let bytes = match crate::safeopen::inspect(&f).await {
                        Ok(_) => crate::safeopen::read_capped(&f, 1024 * 1024, std::time::Duration::from_secs(10)).await,
                        Err(r) => Err(r.message()),
                    };
                    let r = bytes.and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine Textdatei").to_string())).and_then(|t| import_keys(&ed, &t));
                    match r {
                        Ok(problems) if problems.is_empty() => ed.toast(crate::i18n::t("Kürzel importiert")),
                        Ok(problems) => ed.show_error(crate::i18n::t("Kürzel importiert – nicht alles übernommen"), &problems.join("\n")),
                        Err(e) => ed.show_error(crate::i18n::t("Import fehlgeschlagen"), &e),
                    }
                    if let Some(f) = b.upgrade() {
                        f();
                    }
                });
            });
        });
    }
    {
        let (w, b) = (Rc::downgrade(ed), Rc::downgrade(&build));
        reset_all.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            ed.settings.borrow_mut().custom_keys.clear();
            changed(&ed);
            if let Some(f) = b.upgrade() {
                f();
            }
        });
    }
    page
}

thread_local! {
    static REBUILD: std::cell::RefCell<Option<std::rc::Weak<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
    static KEEP: std::cell::RefCell<Option<Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

fn filter(rows: &[(adw::ActionRow, String)], q: &str) {
    let q = q.to_lowercase();
    for (r, text) in rows {
        r.set_visible(q.is_empty() || q.split_whitespace().all(|w| text.contains(w)));
    }
}

/// Imports an exported layer (problems are returned, the rest is applied).
pub fn import_keys(ed: &Rc<Editor>, json: &str) -> Result<Vec<String>, String> {
    let mut s = ed.settings.borrow().clone();
    let problems = keymap::import(&mut s, json)?;
    ed.settings.borrow_mut().custom_keys = s.custom_keys;
    changed(ed);
    Ok(problems)
}
