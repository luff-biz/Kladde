// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like Notepad++'s „User Defined Language“ dialog): Sprache →
//! „Benutzerdefinierte Sprache definieren …“. Languages are made, renamed,
//! removed and exported as Notepad++ XML (the format the import reads); the
//! pages are those of Notepad++: Ordner & Standard (fold words, case),
//! Schlüsselwörter 1–8 (with prefix mode), Kommentare & Zahlen (line/block
//! comments, number prefixes, extras, suffixes, ranges), Operatoren &
//! Begrenzer (8 pairs with escape), Stile (colour, bold, italic, underline
//! per style) and the file extensions. Every change is checked (limits, the
//! regular expressions of the generated GtkSourceView language), written
//! 0.4 s later and – with „Vorschau im aktuellen Dokument“ – shown at once in
//! the current tab. Written only into Kladde++'s language folder (Kladde++'s own
//! files) and, for an export, into the file the person chose.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;
use crate::udl::{self, Udl};

fn words_of(s: &str) -> Vec<String> {
    udl::words(s)
}

fn join(v: &[String]) -> String {
    v.iter().map(|w| if w.chars().any(char::is_whitespace) { format!("\"{w}\"") } else { w.clone() }).collect::<Vec<_>>().join(" ")
}

/// The editor's state: the definition and the id it is stored under.
struct State {
    u: Udl,
    id: Option<String>,
    /// a change waits to be written
    generation: Cell<u64>,
}

thread_local! {
    /// (checks) the open editor's state
    static OPEN: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

/// (checks) the definition in the open editor.
#[allow(dead_code)]
pub fn current() -> Option<(Udl, Option<String>)> {
    OPEN.with(|o| o.borrow().as_ref().map(|s| (s.borrow().u.clone(), s.borrow().id.clone())))
}

/// (checks) changes the open editor's definition as the pages do, then writes it.
#[allow(dead_code)]
pub fn change(ed: &Rc<Editor>, f: impl FnOnce(&mut Udl)) -> Result<String, String> {
    let st = OPEN.with(|o| o.borrow().clone()).ok_or("no editor")?;
    f(&mut st.borrow_mut().u);
    write_now(ed, &st, true)
}

/// Writes the definition (checked) and shows it; Ok(id).
fn write_now(ed: &Rc<Editor>, st: &Rc<RefCell<State>>, preview: bool) -> Result<String, String> {
    let u = st.borrow().u.clone();
    udl::validate(&u)?;
    let old = st.borrow().id.clone();
    let dir = udl::dir();
    let id = match &old {
        Some(o) if *o != udl::id_for(&u.name) => udl::rename_in(&dir, o, &u.name).and_then(|_| udl::store_in(&dir, &u, "Kladde++"))?,
        _ => udl::store_in(&dir, &u, "Kladde++")?,
    };
    st.borrow_mut().id = Some(id.clone());
    crate::udlui::refresh(ed, None);
    if preview {
        if let (Some(d), Some(l)) = (ed.current(), udl::manager().language(&id)) {
            d.set_language_checked(Some(&l));
            ed.update_status();
        }
    }
    Ok(id)
}

/// Sprache → „Benutzerdefinierte Sprache definieren …“ (`id`: one to edit).
pub fn dialog(ed: &Rc<Editor>, id: Option<String>) {
    let start = id.clone().or_else(|| ed.current().and_then(|d| d.language_id()).filter(|l| l.starts_with("udl-"))).or_else(|| udl::stored().first().map(|s| s.id.clone()));
    let u = start.as_deref().and_then(udl::load_full).unwrap_or_else(|| Udl { name: crate::i18n::t("Neue Sprache").to_string(), ..Default::default() });
    let warnings = u.warnings.clone();
    let st = Rc::new(RefCell::new(State { u, id: start.filter(|i| udl::dir().join(format!("{i}.lang")).exists()), generation: Cell::new(0) }));
    OPEN.with(|o| *o.borrow_mut() = Some(st.clone()));
    let preview = Rc::new(Cell::new(true));
    let msg = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["caption"]).margin_start(12).margin_end(12).build();
    if !warnings.is_empty() {
        msg.set_label(&warnings.join("\n"));
    }
    // a change: written 0.4 s later (the last of several)
    let changed: Rc<dyn Fn()> = {
        let (w, st, preview, msg) = (Rc::downgrade(ed), st.clone(), preview.clone(), msg.clone());
        Rc::new(move || {
            let g = st.borrow().generation.get() + 1;
            st.borrow().generation.set(g);
            let (w, st, preview, msg) = (w.clone(), st.clone(), preview.clone(), msg.clone());
            glib::timeout_add_local_once(Duration::from_millis(400), move || {
                if st.borrow().generation.get() != g {
                    return;
                }
                let Some(ed) = w.upgrade() else { return };
                match write_now(&ed, &st, preview.get()) {
                    Ok(_) => {
                        msg.remove_css_class("error");
                        msg.set_label(crate::i18n::t("Gespeichert – die Vorschau zeigt den Stand."));
                    }
                    Err(e) => {
                        msg.add_css_class("error");
                        msg.set_label(&crate::tr!("Nicht übernommen: {e}"));
                    }
                }
            });
        })
    };
    // helpers for the rows: an entry bound to a word list of the definition
    type Get = fn(&Udl) -> String;
    type Set = fn(&mut Udl, &str);
    let entry = |title: &str, get: Get, set: Set| -> adw::EntryRow {
        let r = adw::EntryRow::builder().title(glib::markup_escape_text(title).as_str()).text(get(&st.borrow().u).as_str()).build();
        let (st, ch) = (st.clone(), changed.clone());
        r.connect_changed(move |r| {
            let t: String = r.text().chars().take(200_000).collect();
            set(&mut st.borrow_mut().u, &t);
            ch();
        });
        r
    };
    let switch = |title: &str, get: fn(&Udl) -> bool, set: fn(&mut Udl, bool)| -> adw::SwitchRow {
        let r = adw::SwitchRow::builder().title(glib::markup_escape_text(title).as_str()).active(get(&st.borrow().u)).build();
        let (st, ch) = (st.clone(), changed.clone());
        r.connect_active_notify(move |r| {
            set(&mut st.borrow_mut().u, r.is_active());
            ch();
        });
        r
    };
    let pages = adw::ViewStack::new();
    // ---- Ordner & Standard
    let p1 = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Sprache")).build();
    g.add(&entry(crate::i18n::t("Name"), |u| u.name.clone(), |u, t| u.name = t.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string()));
    g.add(&entry(crate::i18n::t("Dateiendungen (mit Leerzeichen getrennt, ohne Punkt)"), |u| u.exts.join(" "), |u, t| {
        u.exts = t.split_whitespace().map(|x| x.trim_start_matches("*.").trim_start_matches('.').to_string()).filter(|x| !x.is_empty() && x.len() <= 32 && x.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+' | '.'))).take(50).collect()
    }));
    g.add(&switch(crate::i18n::t("Groß-/Kleinschreibung ignorieren"), |u| u.case_ignored, |u, v| {
        u.case_ignored = v;
        u.fold.case_ignored = v;
    }));
    p1.add(&g);
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Faltung")).description(crate::i18n::t("Code 1: auch mitten im Text; Code 2: nur ganze Wörter")).build();
    g.add(&entry(crate::i18n::t("Code 1 – öffnen"), |u| join(&u.fold.open1), |u, t| u.fold.open1 = words_of(t)));
    g.add(&entry(crate::i18n::t("Code 1 – schließen"), |u| join(&u.fold.close1), |u, t| u.fold.close1 = words_of(t)));
    g.add(&entry(crate::i18n::t("Code 2 – öffnen"), |u| join(&u.fold.open2), |u, t| u.fold.open2 = words_of(t)));
    g.add(&entry(crate::i18n::t("Code 2 – schließen"), |u| join(&u.fold.close2), |u, t| u.fold.close2 = words_of(t)));
    g.add(&entry(crate::i18n::t("Im Kommentar – öffnen"), |u| join(&u.fold_comment_open), |u, t| u.fold_comment_open = words_of(t)));
    g.add(&entry(crate::i18n::t("Im Kommentar – schließen"), |u| join(&u.fold_comment_close), |u, t| u.fold_comment_close = words_of(t)));
    p1.add(&g);
    pages.add_titled_with_icon(&p1, Some("folder"), crate::i18n::t("Ordner & Standard"), "folder-symbolic");
    // ---- Schlüsselwörter
    let p2 = adw::PreferencesPage::new();
    for i in 0..8usize {
        let g = adw::PreferencesGroup::builder().title(glib::markup_escape_text(&crate::tr!("Schlüsselwörter {}", i + 1)).as_str()).build();
        let tv = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).monospace(true).top_margin(6).bottom_margin(6).left_margin(6).right_margin(6).build();
        tv.update_property(&[gtk::accessible::Property::Label(&crate::tr!("Schlüsselwörter {}", i + 1))]);
        tv.buffer().set_text(&join(&st.borrow().u.keywords[i]));
        let (st2, ch) = (st.clone(), changed.clone());
        tv.buffer().connect_changed(move |b| {
            let t = b.text(&b.start_iter(), &b.end_iter(), false);
            st2.borrow_mut().u.keywords[i] = words_of(&t);
            ch();
        });
        let frame = gtk::Frame::builder().child(&gtk::ScrolledWindow::builder().child(&tv).min_content_height(70).max_content_height(160).propagate_natural_height(true).build()).build();
        g.add(&frame);
        let pre = adw::SwitchRow::builder().title(crate::i18n::t("Präfix-Modus (das Wort am Anfang genügt)")).active(st.borrow().u.prefix[i]).build();
        let (st2, ch) = (st.clone(), changed.clone());
        pre.connect_active_notify(move |r| {
            st2.borrow_mut().u.prefix[i] = r.is_active();
            ch();
        });
        g.add(&pre);
        p2.add(&g);
    }
    pages.add_titled_with_icon(&p2, Some("keywords"), crate::i18n::t("Schlüsselwörter"), "format-text-bold-symbolic");
    // ---- Kommentare & Zahlen
    let p3 = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Kommentare")).build();
    g.add(&entry(crate::i18n::t("Zeilenkommentar (Anfänge)"), |u| join(&u.line_comments), |u, t| u.line_comments = words_of(t)));
    let pos = adw::ComboRow::builder()
        .title(crate::i18n::t("Zeilenkommentar steht"))
        .model(&gtk::StringList::new(&[crate::i18n::t("überall"), crate::i18n::t("nur am Zeilenanfang"), crate::i18n::t("am Zeilenanfang nach Leerraum")]))
        .selected(st.borrow().u.line_comment_pos as u32)
        .build();
    {
        let (st2, ch) = (st.clone(), changed.clone());
        pos.connect_selected_notify(move |r| {
            st2.borrow_mut().u.line_comment_pos = r.selected().min(2) as u8;
            ch();
        });
    }
    g.add(&pos);
    g.add(&entry(crate::i18n::t("Blockkommentar – Anfänge"), |u| join(&u.block_comments.iter().map(|b| b.0.clone()).collect::<Vec<_>>()), |u, t| {
        let opens = words_of(t);
        let closes: Vec<String> = u.block_comments.iter().map(|b| b.1.clone()).collect();
        u.block_comments = opens.into_iter().enumerate().map(|(i, o)| (o, closes.get(i).or(closes.last()).cloned().unwrap_or_default())).filter(|(_, c)| !c.is_empty()).collect();
    }));
    g.add(&entry(crate::i18n::t("Blockkommentar – Enden (in derselben Reihenfolge)"), |u| join(&u.block_comments.iter().map(|b| b.1.clone()).collect::<Vec<_>>()), |u, t| {
        let closes = words_of(t);
        let opens: Vec<String> = u.block_comments.iter().map(|b| b.0.clone()).collect();
        let opens = if opens.is_empty() { vec!["/*".to_string()] } else { opens };
        u.block_comments = opens.into_iter().enumerate().filter_map(|(i, o)| closes.get(i).or(closes.last()).map(|c| (o, c.clone()))).collect();
    }));
    p3.add(&g);
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Zahlen")).build();
    g.add(&entry(crate::i18n::t("Präfixe (z. B. 0x 0b)"), |u| join(&u.num_prefix), |u, t| u.num_prefix = words_of(t)));
    g.add(&entry(crate::i18n::t("Weitere Zeichen (z. B. A B C D E F)"), |u| join(&u.num_extras), |u, t| u.num_extras = words_of(t)));
    g.add(&entry(crate::i18n::t("Suffixe (z. B. L U f)"), |u| join(&u.num_suffix), |u, t| u.num_suffix = words_of(t)));
    g.add(&entry(crate::i18n::t("Bereiche (z. B. : für 1:10)"), |u| join(&u.num_range), |u, t| u.num_range = words_of(t)));
    p3.add(&g);
    pages.add_titled_with_icon(&p3, Some("comments"), crate::i18n::t("Kommentare & Zahlen"), "user-available-symbolic");
    // ---- Operatoren & Begrenzer
    let p4 = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Operatoren")).build();
    g.add(&entry(crate::i18n::t("Operatoren 1 (auch ohne Abstand)"), |u| join(&u.operators1), |u, t| u.operators1 = words_of(t)));
    g.add(&entry(crate::i18n::t("Operatoren 2 (nur mit Abstand)"), |u| join(&u.operators2), |u, t| u.operators2 = words_of(t)));
    p4.add(&g);
    for k in 0..8usize {
        let g = adw::PreferencesGroup::builder().title(glib::markup_escape_text(&crate::tr!("Begrenzer {}", k + 1)).as_str()).build();
        for (what, title) in [(0, crate::i18n::t("Anfang")), (1, crate::i18n::t("Escape")), (2, crate::i18n::t("Ende (leer: Zeilenende)"))] {
            let cur = {
                let d = &st.borrow().u.delimiters[k];
                join(match what {
                    0 => &d.open,
                    1 => &d.escape,
                    _ => &d.close,
                })
            };
            let r = adw::EntryRow::builder().title(glib::markup_escape_text(title).as_str()).text(cur.as_str()).build();
            let (st2, ch) = (st.clone(), changed.clone());
            r.connect_changed(move |r| {
                let v = words_of(&r.text());
                let mut s = st2.borrow_mut();
                let d = &mut s.u.delimiters[k];
                match what {
                    0 => d.open = v,
                    1 => d.escape = v,
                    _ => d.close = if v.is_empty() && !d.open.is_empty() { vec![String::new()] } else { v },
                }
                drop(s);
                ch();
            });
            g.add(&r);
        }
        p4.add(&g);
    }
    pages.add_titled_with_icon(&p4, Some("operators"), crate::i18n::t("Operatoren & Begrenzer"), "insert-text-symbolic");
    // ---- Stile
    let p5 = adw::PreferencesPage::new();
    let g = adw::PreferencesGroup::builder().title(crate::i18n::t("Stile")).description(crate::i18n::t("Ohne eigene Farbe: die Farbe des Farbschemas für diese Art (Kommentar, Schlüsselwort …).")).build();
    for (_, sid, _, label) in udl::STYLES {
        let sid = sid.to_string();
        let cur = st.borrow().u.styles.get(&sid).cloned().unwrap_or_default();
        let row = adw::ExpanderRow::builder().title(crate::i18n::t(label)).build();
        for bg in [false, true] {
            let own = if bg { cur.bg.clone() } else { cur.fg.clone() };
            let btn = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::builder().with_alpha(false).build()));
            btn.set_rgba(&own.as_deref().and_then(|c| gdk::RGBA::parse(c).ok()).unwrap_or(if bg { gdk::RGBA::WHITE } else { gdk::RGBA::BLACK }));
            btn.set_valign(gtk::Align::Center);
            let sw = adw::SwitchRow::builder().title(if bg { crate::i18n::t("Eigener Hintergrund") } else { crate::i18n::t("Eigene Schriftfarbe") }).active(own.is_some()).build();
            sw.add_suffix(&btn);
            let set = {
                let (st2, ch, sid, btn) = (st.clone(), changed.clone(), sid.clone(), btn.clone());
                Rc::new(move |on: bool| {
                    let c = btn.rgba();
                    let v = on.then(|| format!("#{:02x}{:02x}{:02x}", (c.red() * 255.0).round() as u8, (c.green() * 255.0).round() as u8, (c.blue() * 255.0).round() as u8));
                    let mut s = st2.borrow_mut();
                    let e = s.u.styles.entry(sid.clone()).or_default();
                    if bg {
                        e.bg = v;
                    } else {
                        e.fg = v;
                    }
                    drop(s);
                    ch();
                })
            };
            let s2 = set.clone();
            sw.connect_active_notify(move |r| s2(r.is_active()));
            let (s3, sw2) = (set.clone(), sw.clone());
            btn.connect_rgba_notify(move |_| {
                if sw2.is_active() {
                    s3(true);
                } else {
                    sw2.set_active(true);
                }
            });
            row.add_row(&sw);
        }
        for (k, title) in [(0, crate::i18n::t("Fett")), (1, crate::i18n::t("Kursiv")), (2, crate::i18n::t("Unterstrichen"))] {
            let on = match k {
                0 => cur.bold,
                1 => cur.italic,
                _ => cur.underline,
            };
            let r = adw::SwitchRow::builder().title(title).active(on).build();
            let (st2, ch, sid) = (st.clone(), changed.clone(), sid.clone());
            r.connect_active_notify(move |r| {
                let mut s = st2.borrow_mut();
                let e = s.u.styles.entry(sid.clone()).or_default();
                match k {
                    0 => e.bold = r.is_active(),
                    1 => e.italic = r.is_active(),
                    _ => e.underline = r.is_active(),
                }
                drop(s);
                ch();
            });
            row.add_row(&r);
        }
        g.add(&row);
    }
    p5.add(&g);
    pages.add_titled_with_icon(&p5, Some("styles"), crate::i18n::t("Stile"), "applications-graphics-symbolic");
    // ---- the bar: language, new, rename, remove, export
    let names: Vec<(String, String)> = udl::stored().iter().map(|s| (s.id.clone(), s.name.clone())).collect();
    let header = adw::HeaderBar::new();
    let menu = gio::Menu::new();
    let sec = gio::Menu::new();
    sec.append(Some(crate::i18n::t("Neue Sprache")), Some("udl.new"));
    sec.append(Some(crate::i18n::t("Als Notepad++-XML exportieren …")), Some("udl.export"));
    sec.append(Some(crate::i18n::t("Sprache entfernen")), Some("udl.remove"));
    menu.append_section(None, &sec);
    let langs = gio::Menu::new();
    for (id, name) in &names {
        let mi = gio::MenuItem::new(Some(name), None);
        mi.set_action_and_target_value(Some("udl.open"), Some(&id.to_variant()));
        langs.append_item(&mi);
    }
    menu.append_section(Some(crate::i18n::t("Bearbeiten")), &langs);
    let mb = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).tooltip_text(crate::i18n::t("Sprachen")).build();
    mb.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Sprachen"))]);
    header.pack_start(&mb);
    let prev = gtk::ToggleButton::builder().label(crate::i18n::t("Vorschau")).active(true).tooltip_text(crate::i18n::t("Vorschau im aktuellen Dokument")).build();
    {
        let p = preview.clone();
        prev.connect_toggled(move |b| p.set(b.is_active()));
    }
    header.pack_end(&prev);
    let switcher = adw::ViewSwitcher::builder().stack(&pages).policy(adw::ViewSwitcherPolicy::Wide).build();
    header.set_title_widget(Some(&switcher));
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&pages));
    tv.add_bottom_bar(&msg);
    let d = adw::Dialog::builder().title(crate::i18n::t("Benutzerdefinierte Sprache")).content_width(860).content_height(720).child(&tv).build();
    let actions = gio::SimpleActionGroup::new();
    {
        let (w, d2) = (Rc::downgrade(ed), d.clone());
        let a = gio::SimpleAction::new("new", None);
        a.connect_activate(move |_, _| {
            let Some(ed) = w.upgrade() else { return };
            d2.close();
            // a free name
            let mut n = 1;
            let name = loop {
                let cand = crate::tr!("Neue Sprache {n}");
                if !udl::dir().join(format!("{}.lang", udl::id_for(&cand))).exists() {
                    break cand;
                }
                n += 1;
            };
            let u = Udl { name, ..Default::default() };
            match udl::store_in(&udl::dir(), &u, "Kladde++") {
                Ok(id) => {
                    crate::udlui::refresh(&ed, None);
                    dialog(&ed, Some(id));
                }
                Err(e) => ed.show_error(crate::i18n::t("Benutzerdefinierte Sprache"), &e),
            }
        });
        actions.add_action(&a);
    }
    {
        let (w, d2) = (Rc::downgrade(ed), d.clone());
        let a = gio::SimpleAction::new("open", Some(glib::VariantTy::STRING));
        a.connect_activate(move |_, v| {
            let (Some(ed), Some(id)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) else { return };
            d2.close();
            dialog(&ed, Some(id));
        });
        actions.add_action(&a);
    }
    {
        let (w, st2) = (Rc::downgrade(ed), st.clone());
        let a = gio::SimpleAction::new("export", None);
        a.connect_activate(move |_, _| {
            let Some(ed) = w.upgrade() else { return };
            let u = st2.borrow().u.clone();
            let dlg = gtk::FileDialog::builder().title(crate::i18n::t("Als Notepad++-XML exportieren")).initial_name(format!("{}.xml", u.name)).modal(true).build();
            let ed2 = ed.clone();
            dlg.save(Some(&ed.window), None::<&gio::Cancellable>, move |r| {
                let Some(p) = r.ok().and_then(|f| f.path()) else { return };
                if let Some(why) = crate::fileio::fs_writes_blocked() {
                    ed2.toast(why);
                    return;
                }
                match crate::textio::atomic_write_config(&p, udl::to_xml(&u).as_bytes(), false) {
                    Ok(()) => ed2.toast(&crate::tr!("Exportiert: {}", p.display())),
                    Err(e) => ed2.show_error(crate::i18n::t("Export fehlgeschlagen"), &e.to_string()),
                }
            });
        });
        actions.add_action(&a);
    }
    {
        let (w, st2, d2) = (Rc::downgrade(ed), st.clone(), d.clone());
        let a = gio::SimpleAction::new("remove", None);
        a.connect_activate(move |_, _| {
            let Some(ed) = w.upgrade() else { return };
            let Some(id) = st2.borrow().id.clone() else { return };
            let (ed2, d3) = (ed.clone(), d2.clone());
            ed.choose(
                crate::i18n::t("Sprache entfernen?"),
                &crate::tr!("„{}“ wird aus Kladde++ entfernt (Tabs mit dieser Sprache zeigen dann normalen Text).", st2.borrow().u.name),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("remove", crate::i18n::t("_Entfernen"), Some(adw::ResponseAppearance::Destructive))],
                move |r| {
                    if r == "remove" {
                        match crate::udlui::remove(&ed2, &id) {
                            Ok(()) => {
                                d3.close();
                            }
                            Err(e) => ed2.show_error(crate::i18n::t("Benutzerdefinierte Sprache"), &e),
                        }
                    }
                },
            );
        });
        actions.add_action(&a);
    }
    d.insert_action_group("udl", Some(&actions));
    d.connect_closed(|_| OPEN.with(|o| *o.borrow_mut() = None));
    d.present(Some(&ed.window));
}
