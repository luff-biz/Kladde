// SPDX-License-Identifier: GPL-3.0-or-later
//! The window side of the imported languages (round 20): "Benutzerdefinierte
//! Sprachen …" (list, import, remove), the language list, and the colour
//! scheme with the languages' colours on top. The work is in `udl`.

use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sourceview5::prelude::*;

use crate::editor::Editor;

/// Generated schemes (scheme in use + colours of the imported languages).
pub const SCHEME_SUFFIX: &str = "-kladde-udl";

fn scheme_dir() -> std::path::PathBuf {
    glib::user_cache_dir().join("kladde").join("udl-schemes")
}

fn hex(c: &str) -> Option<String> {
    let c = gdk::RGBA::parse(c).ok()?;
    Some(format!("#{:02x}{:02x}{:02x}", (c.red() * 255.0).round() as u8, (c.green() * 255.0).round() as u8, (c.blue() * 255.0).round() as u8))
}

/// The scheme to use for `id`: `id` itself, or – when imported languages have
/// colours – a generated scheme with `id` as parent and those colours (only
/// the readable ones on its background).
pub fn scheme_with_udl(id: &str) -> String {
    // write-path(own): a colour scheme in Kladde++'s data folder
    // write-check(cache): a scheme made from the stored languages
    let sm = sourceview5::StyleSchemeManager::default();
    let Some(scheme) = sm.scheme(id) else { return id.to_string() };
    let dark = adw::StyleManager::default().is_dark();
    let bg = scheme.style("text").and_then(|s| s.background()).and_then(|c| hex(&c)).unwrap_or_else(|| if dark { "#1e1e1e".into() } else { "#ffffff".into() });
    let styles = crate::udl::scheme_styles(Some(&bg));
    if styles.is_empty() {
        return id.to_string();
    }
    let new_id = format!("{id}{SCHEME_SUFFIX}");
    let xml = crate::stylecfg::scheme_xml(&new_id, &format!("{} + Benutzersprachen", scheme.name()), id, &styles);
    let dir = scheme_dir();
    let _ = std::fs::create_dir_all(&dir);
    let ds = dir.to_string_lossy().to_string();
    if !sm.search_path().iter().any(|p| p.as_str() == ds) {
        sm.append_search_path(&ds);
    }
    let path = dir.join(format!("{new_id}.xml"));
    if std::fs::read_to_string(&path).ok().as_deref() != Some(xml.as_str()) {
        if crate::textio::atomic_write(&path, xml.as_bytes()).is_err() {
            return id.to_string();
        }
        sm.force_rescan();
    }
    if sm.scheme(&new_id).is_some() { new_id } else { id.to_string() }
}

/// After an import or removal: new language manager, the language list, the
/// colours, and the open tabs (their language object; a removed language goes,
/// a tab whose extension now belongs to an imported language gets it).
pub fn refresh(ed: &Rc<Editor>, removed: Option<&str>) {
    crate::udl::reload();
    while let Some(c) = ed.language_list.first_child() {
        ed.language_list.remove(&c);
    }
    ed.fill_languages();
    let lm = crate::udl::manager();
    for d in ed.docs_in_tab_order() {
        let cur = d.language_id();
        if removed.is_some() && cur.as_deref() == removed {
            d.buffer.set_language(None);
            continue;
        }
        let by_ext = d.path().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).and_then(|n| crate::udl::language_for_file(&n));
        let want = by_ext.or(cur.filter(|c| c.starts_with("udl-")));
        if let Some(id) = want {
            if let Some(l) = lm.language(&id) {
                d.buffer.set_language(Some(&l));
            }
        }
        d.recompute_regions();
    }
    ed.apply_scheme();
    ed.update_status();
}

/// Imports a UDL file (checks, the language menu). Ok(imported names).
pub fn import_path(ed: &Rc<Editor>, path: &Path) -> Result<Vec<String>, String> {
    let (bytes, _) = crate::safeopen::read_regular(path, crate::xmlmini::MAX_BYTES as u64).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|_| crate::i18n::t("Keine UTF-8-Textdatei").to_string())?;
    let source = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let names = crate::udl::import_text(&text, &source)?;
    refresh(ed, None);
    Ok(names)
}

/// Removes an imported language (checks, the dialog).
pub fn remove(ed: &Rc<Editor>, id: &str) -> Result<(), String> {
    crate::udl::remove_in(&crate::udl::dir(), id)?;
    refresh(ed, Some(id));
    Ok(())
}

fn import_dialog(ed: &Rc<Editor>, then: impl Fn() + 'static) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(crate::i18n::t("Notepad++-Sprachen (UDL, XML)")));
    filter.add_pattern("*.xml");
    filter.add_pattern("*.XML");
    let all = gtk::FileFilter::new();
    all.set_name(Some(crate::i18n::t("Alle Dateien")));
    all.add_pattern("*");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    filters.append(&all);
    let fd = gtk::FileDialog::builder().title(crate::i18n::t("Benutzerdefinierte Sprache importieren")).filters(&filters).modal(true).build();
    let w = Rc::downgrade(ed);
    fd.open(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
        let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
        // round 22: a local file is read in the worker thread; anything else
        // (a portal or remote file) is read first, with the limit
        if let Some(p) = f.path() {
            let ed2 = ed.clone();
            import_in_background(&ed, &p, move |r| {
                report(&ed2, r);
                then();
            });
            return;
        }
        let ed2 = ed.clone();
        glib::spawn_future_local(async move {
            let bytes = crate::safeopen::read_capped(&f, crate::udl::MAX_IMPORT as u64 + 1, std::time::Duration::from_secs(10)).await;
            let source = f.basename().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let text = match bytes.and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine UTF-8-Textdatei").to_string())) {
                Ok(t) => t,
                Err(e) => {
                    report(&ed2, Err(e));
                    then();
                    return;
                }
            };
            let dir = crate::udl::dir();
            let ed3 = ed2.clone();
            in_background(
                &ed2,
                crate::i18n::t("Sprache wird importiert …"),
                move |cancel, progress| {
                    let r = crate::udl::import_work(&text, &source, &dir, cancel, progress);
                    if r.is_ok() {
                        crate::udl::preload(&dir);
                    }
                    r
                },
                move |r| {
                    if r.is_ok() {
                        refresh(&ed3, None);
                    }
                    report(&ed3, r);
                    then();
                },
            );
        });
    });
}

/// "Benutzerdefinierte Sprachen …": the imported languages, import, remove.
pub fn dialog(ed: &Rc<Editor>) {
    let group = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Importierte Sprachen"))
        .description(crate::i18n::t("Benutzerdefinierte Sprachen von Notepad++ (userDefineLang.xml oder einzelne UDL-Dateien). Sie erscheinen in der Sprachauswahl und werden für ihre Dateiendungen automatisch gewählt."))
        .build();
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    group.add(&list);
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let import_btn = gtk::Button::builder().label(crate::i18n::t("_Importieren …")).use_underline(true).css_classes(["suggested-action"]).build();
    let header = adw::HeaderBar::new();
    header.pack_start(&import_btn);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Benutzerdefinierte Sprachen")).content_width(560).content_height(520).child(&tv).build();
    let fill: Rc<dyn Fn()> = {
        let (list, w) = (list.clone(), Rc::downgrade(ed));
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let langs = crate::udl::stored();
            if langs.is_empty() {
                list.append(&adw::ActionRow::builder().title(crate::i18n::t("Noch keine Sprache importiert")).subtitle(crate::i18n::t("„Importieren …“ liest eine UDL-Datei von Notepad++")).build());
                return;
            }
            for s in langs.iter() {
                let exts: Vec<String> = s.exts.iter().map(|e| format!(".{e}")).collect();
                let sub = format!(
                    "{}{}",
                    if exts.is_empty() { crate::i18n::t("keine Dateiendungen").to_string() } else { exts.join(" ") },
                    if s.source.is_empty() { String::new() } else { crate::tr!(" · aus {}", s.source) }
                );
                let row = adw::ActionRow::builder().title(glib::markup_escape_text(&s.name).as_str()).subtitle(glib::markup_escape_text(&sub).as_str()).build();
                let del = gtk::Button::builder().icon_name("user-trash-symbolic").valign(gtk::Align::Center).tooltip_text(crate::i18n::t("Entfernen")).css_classes(["flat"]).build();
                del.update_property(&[gtk::accessible::Property::Label(&crate::tr!("{} entfernen", s.name))]);
                let (id, name, w2) = (s.id.clone(), s.name.clone(), w.clone());
                let list2 = list.clone();
                del.connect_clicked(move |_| {
                    let Some(ed) = w2.upgrade() else { return };
                    let (id, ed2, list3) = (id.clone(), ed.clone(), list2.clone());
                    ed.choose(
                        &crate::tr!("„{name}“ entfernen?"),
                        crate::i18n::t("Die Sprache verschwindet aus der Sprachauswahl; offene Tabs mit dieser Sprache werden zu normalem Text. Die importierte Datei selbst bleibt unberührt."),
                        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("remove", crate::i18n::t("_Entfernen"), Some(adw::ResponseAppearance::Destructive))],
                        move |r| {
                            if r == "remove" {
                                match remove(&ed2, &id) {
                                    Ok(()) => ed2.toast(crate::i18n::t("Sprache entfernt")),
                                    Err(e) => ed2.show_error(crate::i18n::t("Nicht entfernt"), &e),
                                }
                                // the list is rebuilt by the dialog's own refresh
                                list3.activate_action("udl.refill", None).ok();
                            }
                        },
                    );
                });
                row.add_suffix(&del);
                list.append(&row);
            }
        })
    };
    let group_actions = gio::SimpleActionGroup::new();
    let refill = gio::SimpleAction::new("refill", None);
    let f2 = fill.clone();
    refill.connect_activate(move |_, _| f2());
    group_actions.add_action(&refill);
    dialog.insert_action_group("udl", Some(&group_actions));
    fill();
    let (w, f3) = (Rc::downgrade(ed), fill.clone());
    import_btn.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            let f4 = f3.clone();
            import_dialog(&ed, move || f4());
        }
    });
    dialog.present(Some(&ed.window));
}

/// Round 22: work in a worker thread with a progress dialog (shown when it
/// takes longer than 300 ms) and a cancel button. `work` gets the cancel flag
/// and a progress function (0..1); `done` runs in the window's thread.
pub fn in_background<T: Send + 'static>(
    ed: &Rc<Editor>,
    title: &str,
    work: impl FnOnce(&AtomicBool, &dyn Fn(f64)) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(Result<T, String>) + 'static,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let prog = Arc::new(AtomicU32::new(0));
    let (c2, p2) = (cancel.clone(), prog.clone());
    let handle = gio::spawn_blocking(move || {
        let set = |f: f64| p2.store((f.clamp(0.0, 1.0) * 1000.0) as u32, Ordering::Relaxed);
        work(&c2, &set)
    });
    let bar = gtk::ProgressBar::builder().show_text(true).build();
    let dialog = adw::AlertDialog::builder().heading(title).body(crate::i18n::t("Das Fenster bleibt bedienbar.")).extra_child(&bar).build();
    dialog.add_response("cancel", crate::i18n::t("_Abbrechen"));
    dialog.set_close_response("cancel");
    {
        let c = cancel.clone();
        dialog.connect_response(None, move |_, _| c.store(true, Ordering::Relaxed));
    }
    let shown = Rc::new(std::cell::Cell::new(false));
    let finished = Rc::new(std::cell::Cell::new(false));
    {
        let (dialog, shown, finished, bar, w) = (dialog.clone(), shown.clone(), finished.clone(), bar.clone(), Rc::downgrade(ed));
        let start = std::time::Instant::now();
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if finished.get() {
                return glib::ControlFlow::Break;
            }
            bar.set_fraction(prog.load(Ordering::Relaxed) as f64 / 1000.0);
            if !shown.get() && start.elapsed() >= std::time::Duration::from_millis(300) {
                if let Some(ed) = w.upgrade() {
                    shown.set(true);
                    dialog.present(Some(&ed.window));
                }
            }
            glib::ControlFlow::Continue
        });
    }
    glib::spawn_future_local(async move {
        let r = handle.await.unwrap_or_else(|_| Err(crate::i18n::t("Interner Fehler beim Import").to_string()));
        finished.set(true);
        if shown.get() {
            dialog.force_close();
        }
        done(r);
    });
}

/// Round 22: imports a UDL file in a worker thread (reading, parsing, the
/// pattern check, writing); the language list and the tabs are refreshed in
/// the window's thread afterwards. `done` gets (names, warnings).
pub fn import_in_background(ed: &Rc<Editor>, path: &Path, done: impl FnOnce(Result<(Vec<String>, Vec<String>), String>) + 'static) {
    let path = path.to_path_buf();
    let dir = crate::udl::dir();
    let w = Rc::downgrade(ed);
    in_background(
        ed,
        crate::i18n::t("Sprache wird importiert …"),
        move |cancel, progress| {
            let (bytes, _) = crate::safeopen::read_regular(&path, crate::udl::MAX_IMPORT as u64 + 1).map_err(|e| e.to_string())?;
            let text = String::from_utf8(bytes).map_err(|_| crate::i18n::t("Keine UTF-8-Textdatei").to_string())?;
            let source = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let r = crate::udl::import_work(&text, &source, &dir, cancel, progress);
            if r.is_ok() {
                crate::udl::preload(&dir);
            }
            r
        },
        move |r| {
            if r.is_ok() {
                if let Some(ed) = w.upgrade() {
                    refresh(&ed, None);
                }
            }
            done(r);
        },
    );
}

/// What the person sees after an import: the names, and what was cut.
fn report(ed: &Rc<Editor>, r: Result<(Vec<String>, Vec<String>), String>) {
    match r {
        Ok((names, warnings)) if warnings.is_empty() => ed.toast(&crate::tr!("Importiert: {}", names.join(", "))),
        Ok((names, warnings)) => ed.show_error(&crate::tr!("Importiert: {}", names.join(", ")), &format!("{}\n\n{}", crate::i18n::t("Nicht alles wurde übernommen:"), warnings.join("\n"))),
        Err(e) => ed.show_error(crate::i18n::t("Sprache nicht importiert"), &e),
    }
}
