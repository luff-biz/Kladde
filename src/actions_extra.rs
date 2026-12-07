// SPDX-License-Identifier: GPL-3.0-or-later
//! Window actions of round 12: tools, style marks, the mark dialog,
//! bookmark line commands, monitoring, read-only per tab, more case and
//! blank commands, "select and find", dates, the summary and "Gehe zu".

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::actions::{act, with_doc};
use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::Origin;
use crate::tools::{BookmarkOp, Hash};
use crate::tools_ui::Tool;

/// The current time in a GLib (strftime-like) format; None for an invalid format.
pub fn format_now(fmt: &str) -> Option<String> {
    glib::DateTime::now_local().ok().and_then(|t| t.format(fmt).ok()).map(|s| s.to_string())
}

/// The document a tab context menu was opened for (or the current one).
fn menu_doc(ed: &Rc<Editor>) -> Option<Rc<Document>> {
    let page = ed.menu_page.borrow().clone();
    page.and_then(|p| ed.doc_for_page(&p)).or_else(|| ed.current())
}

fn copy_name(ed: &Rc<Editor>, d: &Document, dir: bool) {
    let Some(file) = d.file.borrow().clone() else {
        ed.toast(crate::i18n::t("Dieses Dokument ist noch nicht gespeichert"));
        return;
    };
    let text = if dir {
        file.parent().map(|p| p.path().map(|x| x.display().to_string()).unwrap_or_else(|| p.uri().to_string()))
    } else {
        file.basename().map(|b| b.to_string_lossy().to_string())
    };
    if let Some(t) = text {
        crate::cliphist::copy_text(&ed.window, &t);
        ed.toast(if dir { crate::i18n::t("Verzeichnis kopiert") } else { crate::i18n::t("Dateiname kopiert") });
    }
}

/// Read-only on or off for one tab (also refuses MCP writes: `Document::edit_block`).
pub fn toggle_readonly(ed: &Rc<Editor>, d: &Rc<Document>) {
    // Paket F: -fullReadOnly can't be switched off
    if crate::document::full_readonly() {
        ed.toast(crate::i18n::t("Schreibschutz für diesen Lauf (-fullReadOnly) – nicht abschaltbar"));
        return;
    }
    d.user_readonly.set(!d.user_readonly.get());
    for v in d.views() {
        crate::multicursor::clear(&v);
    }
    d.sync_editable();
    ed.update_tab(d);
    ed.update_action_states();
    sync_states(ed);
    ed.toast(if d.user_readonly.get() { crate::i18n::t("Schreibschutz an") } else { crate::i18n::t("Schreibschutz aus") });
}

/// The check marks of "Schreibschutz" and "Überwachen" follow the current tab.
pub fn sync_states(ed: &Editor) {
    let d = ed.current();
    for (name, on) in [
        ("toggle-readonly", d.as_ref().is_some_and(|d| d.user_readonly.get())),
        ("monitor", d.as_ref().is_some_and(|d| d.monitoring.get())),
    ] {
        if let Some(a) = ed.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            a.set_state(&on.to_variant());
        }
    }
}

/// A checkbox action whose state is the current tab's (set by `sync_states`).
fn tab_toggle(ed: &Rc<Editor>, name: &'static str, f: impl Fn(&Rc<Editor>, &Rc<Document>) + 'static) {
    let a = gio::SimpleAction::new_stateful(name, None, &false.to_variant());
    let w = Rc::downgrade(ed);
    a.connect_change_state(move |_, _| {
        let Some(ed) = w.upgrade() else { return };
        if let Some(d) = ed.current() {
            f(&ed, &d);
        }
        sync_states(&ed);
    });
    ed.actions.add_action(&a);
}

/// Ctrl+F3 / Ctrl+Shift+F3: the selection (or the word at the cursor) as
/// search text, then the next/previous occurrence.
fn select_and_find(ed: &Rc<Editor>, forward: bool) {
    let Some(d) = ed.current() else { return };
    let (s, e) = crate::textops::selection_or_word(&d);
    if s.offset() == e.offset() {
        ed.toast(crate::i18n::t("Kein Wort am Cursor"));
        return;
    }
    let token = d.buffer.text(&s, &e, true).to_string();
    if token.contains('\n') {
        ed.toast(crate::i18n::t("Die Auswahl geht über mehrere Zeilen"));
        return;
    }
    let case = ed.search_settings.is_case_sensitive();
    crate::actions::set_search_state(ed, &token, false, case, false, false, false);
    // from the end of the word forward, from its start backwards
    d.buffer.select_range(&s, &e);
    if !forward {
        d.buffer.place_cursor(&s);
    } else {
        d.buffer.place_cursor(&e);
    }
    let w = Rc::downgrade(ed);
    ed.find_then(
        forward,
        false,
        Some(Box::new(move |found| {
            if let (false, Some(ed)) = (found, w.upgrade()) {
                ed.toast(crate::i18n::t("Nicht gefunden"));
            }
        })),
    );
}

fn insert_date(ed: &Rc<Editor>, kind: &str) {
    let fmt = match kind {
        "long" => "%A, %e. %B %Y %H:%M:%S".to_string(),
        "custom" => ed.settings.borrow().date_format.clone(),
        _ => "%d.%m.%Y %H:%M".to_string(),
    };
    let Some(now) = format_now(&fmt) else {
        ed.toast(crate::i18n::t("Ungültiges Datumsformat (Einstellungen → Allgemein)"));
        return;
    };
    with_doc(ed, |d| {
        let _ = crate::textops::insert_text_at_cursor(d, now.trim(), Origin::Command);
    });
}

/// "Ansicht → Zusammenfassung": path, sizes, counts and the date of change.
pub fn summary_rows(d: &Document) -> Vec<(&'static str, String)> {
    let text = d.text();
    let bytes = d.disk_bytes().map(|b| format!("{} Bytes", b.len())).unwrap_or_else(|e| crate::tr!("– ({e})"));
    let chars = text.chars().count();
    let no_blank = text.chars().filter(|c| !c.is_whitespace()).count();
    let changed = d
        .stamp
        .get()
        .and_then(|s| glib::DateTime::from_unix_local(s.mtime_us / 1_000_000).ok())
        .and_then(|t| t.format("%d.%m.%Y %H:%M:%S").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| crate::i18n::t("– (nicht gespeichert)").into());
    let on_disk = d.stamp.get().map(|s| format!("{} Bytes", s.size)).unwrap_or_else(|| crate::i18n::t("–").into());
    vec![
        (crate::i18n::t("Pfad"), if d.file.borrow().is_some() { d.location() } else { crate::i18n::t("– (noch nicht gespeichert)").into() }),
        (crate::i18n::t("Größe beim Speichern"), format!("{bytes} ({}, {})", d.encoding.get().display(d.bom.get()), d.eol.get().short())),
        (crate::i18n::t("Größe auf dem Datenträger"), on_disk),
        (crate::i18n::t("Zeichen"), crate::tr!("{chars} (ohne Leerraum: {no_blank})")),
        (crate::i18n::t("Wörter"), crate::lineops::word_count(&text).to_string()),
        (crate::i18n::t("Zeilen"), d.buffer.line_count().to_string()),
        (crate::i18n::t("Geändert"), changed),
    ]
}

fn summary(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let group = adw::PreferencesGroup::new();
    for (k, v) in summary_rows(&d) {
        let row = adw::ActionRow::builder().title(k).subtitle(glib::markup_escape_text(&v).as_str()).subtitle_selectable(true).build();
        row.add_css_class("property");
        group.add(&row);
    }
    let page = adw::PreferencesPage::new();
    page.add(&group);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&page));
    let dialog = adw::Dialog::builder().title(crate::tr!("Zusammenfassung – {}", d.title())).content_width(520).content_height(520).child(&tv).build();
    dialog.present(Some(&ed.window));
}

/// Where "Gehe zu" goes: line[:column], or a character / byte position.
pub fn goto_target(d: &Document, input: &str, mode: u32) -> Option<gtk::TextIter> {
    let t = input.trim();
    match mode {
        1 => t.parse::<i32>().ok().map(|n| d.buffer.iter_at_offset(n.clamp(0, d.buffer.char_count()))),
        2 => t.parse::<usize>().ok().map(|b| {
            // the text holds the real line endings: every character counts its own bytes
            let idx = crate::tools::char_at_byte(&d.text(), b, 1);
            d.buffer.iter_at_offset(idx as i32)
        }),
        _ => {
            let mut parts = t.split([':', ',']);
            let line = parts.next().and_then(|s| s.trim().parse::<i32>().ok())?;
            let col = parts.next().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(1);
            Some(d.iter_at(line.clamp(1, d.buffer.line_count()), col))
        }
    }
}

/// Ctrl+G: line (optionally line:column), character position or byte position.
pub fn goto_dialog(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let total = d.buffer.line_count();
    let dialog = adw::AlertDialog::new(Some(crate::i18n::t("Gehe zu")), None);
    let modes = adw::ToggleGroup::new();
    for (name, label) in [("line", crate::i18n::t("Zeile")), ("char", crate::i18n::t("Zeichen-Position")), ("byte", crate::i18n::t("Byte-Position"))] {
        modes.add(adw::Toggle::builder().name(name).label(label).build());
    }
    modes.set_active(0);
    let entry = gtk::Entry::builder()
        .input_purpose(gtk::InputPurpose::Number)
        .activates_default(true)
        .text((d.cursor_iter().line() + 1).to_string())
        .build();
    let hint = gtk::Label::builder().wrap(true).css_classes(["dimmed", "caption"]).build();
    let bytes_total = d.disk_bytes().map(|b| b.len()).unwrap_or(0);
    let set_hint = {
        let (hint, d, entry) = (hint.clone(), d.clone(), entry.clone());
        move |mode: u32| {
            hint.set_label(&match mode {
                1 => crate::tr!("Zeichen 0 bis {} (wie Notepad++: ab 0 gezählt)", d.buffer.char_count()),
                2 => crate::tr!("Byte 0 bis {bytes_total} – in der Datei ({}, Zeilenende {})", d.encoding.get().display(d.bom.get()), d.eol.get().short()),
                _ => crate::tr!("Zeile 1 bis {total} (optional „Zeile:Spalte“)"),
            });
            entry.set_text(&match mode {
                1 => d.cursor_iter().offset().to_string(),
                2 => String::new(),
                _ => (d.cursor_iter().line() + 1).to_string(),
            });
        }
    };
    set_hint(0);
    let sh = set_hint.clone();
    modes.connect_active_notify(move |g| sh(g.active()));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&modes);
    content.append(&entry);
    content.append(&hint);
    dialog.set_extra_child(Some(&content));
    dialog.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("go", crate::i18n::t("_Springen"))]);
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("go"));
    dialog.set_close_response("cancel");
    let (e2, m2) = (entry.clone(), modes.clone());
    dialog.connect_response(Some("go"), move |_, _| {
        if let Some(it) = goto_target(&d, &e2.text(), m2.active()) {
            d.unfold_containing(it.line());
            d.buffer.place_cursor(&it);
            d.scroll_to_cursor();
            d.active_view().grab_focus();
        }
    });
    dialog.present(Some(&ed.window));
    entry.grab_focus();
    entry.select_region(0, -1);
}

pub fn install(ed: &Rc<Editor>) {
    // ---- style marks and the mark dialog ----------------------------------------------
    for style in 1..=5usize {
        let name: &'static str = ["unmark-1", "unmark-2", "unmark-3", "unmark-4", "unmark-5"][style - 1];
        act(ed, name, move |ed| with_doc(ed, |d| d.clear_mark_style(style)));
    }
    act(ed, "mark-next", |ed| {
        with_doc(ed, |d| {
            if !d.goto_mark(true) {
                ed.toast(crate::i18n::t("Keine Markierung"));
            }
        })
    });
    act(ed, "mark-previous", |ed| {
        with_doc(ed, |d| {
            if !d.goto_mark(false) {
                ed.toast(crate::i18n::t("Keine Markierung"));
            }
        })
    });
    act(ed, "copy-marked", |ed| {
        let n = crate::markui::copy_marked(ed);
        if n > 0 {
            ed.toast(&crate::trn!(n, "{n} markierte Stelle kopiert", "{n} markierte Stellen kopiert"));
        }
    });
    act(ed, "mark-dialog", |ed| crate::markui::mark_dialog(ed));

    // ---- tools ----------------------------------------------------------------------
    for (tool, name) in Tool::ALL {
        act(ed, name, move |ed| {
            let ed2 = ed.clone();
            with_doc(ed, move |d| {
                crate::tools_ui::apply(&ed2, d, tool);
            })
        });
    }
    act(ed, "json-check", |ed| {
        if let Some(d) = ed.current() {
            crate::tools_ui::check(ed, &d, false);
        }
    });
    act(ed, "xml-check", |ed| {
        if let Some(d) = ed.current() {
            crate::tools_ui::check(ed, &d, true);
        }
    });
    for h in Hash::ALL {
        let name: &'static str = match h {
            Hash::Md5 => "hash-md5",
            Hash::Sha1 => "hash-sha1",
            Hash::Sha256 => "hash-sha256",
            Hash::Sha512 => "hash-sha512",
        };
        act(ed, name, move |ed| {
            if let Some(d) = ed.current() {
                crate::tools_ui::hash_text(ed, &d, h);
            }
        });
    }
    act(ed, "hash-files", |ed| crate::tools_ui::hash_files(ed));

    // ---- bookmark line commands -----------------------------------------------------
    for (name, op) in [
        ("bookmark-cut", BookmarkOp::Cut),
        ("bookmark-copy", BookmarkOp::Copy),
        ("bookmark-delete", BookmarkOp::Delete),
        ("bookmark-delete-unmarked", BookmarkOp::DeleteUnmarked),
        ("bookmark-invert", BookmarkOp::Invert),
    ] {
        act(ed, name, move |ed| {
            let ed2 = ed.clone();
            with_doc(ed, move |d| {
                crate::markui::bookmark_command(&ed2, d, op, "");
            })
        });
    }
    act(ed, "bookmark-paste", |ed| {
        let Some(d) = ed.current() else { return };
        let ed2 = ed.clone();
        ed.window.clipboard().read_text_async(None::<&gio::Cancellable>, move |r| {
            let clip = r.ok().flatten().map(|s| s.to_string()).unwrap_or_default();
            crate::markui::bookmark_command(&ed2, &d, BookmarkOp::Paste, &clip);
        });
    });

    // ---- view: monitoring, summary ---------------------------------------------------
    tab_toggle(ed, "monitor", |ed, d| crate::monitor::toggle(ed, d));
    act(ed, "summary", |ed| summary(ed));

    // ---- edit: case, blanks, brackets, names, read-only, dates ------------------------
    act(ed, "sentencecase", |ed| with_doc(ed, |d| crate::textops::change_case(d, "sentence")));
    act(ed, "sentencecase-blend", |ed| with_doc(ed, |d| crate::textops::change_case(d, "sentence-blend")));
    act(ed, "invertcase", |ed| with_doc(ed, |d| crate::textops::change_case(d, "invert")));
    act(ed, "randomcase", |ed| with_doc(ed, |d| crate::textops::change_case(d, "random")));
    act(ed, "trim-both", |ed| with_doc(ed, |d| crate::textops::trim_both(d)));
    act(ed, "eol-to-space", |ed| with_doc(ed, |d| crate::textops::eol_to_space(d)));
    act(ed, "remove-unneeded-blanks", |ed| with_doc(ed, |d| crate::textops::remove_unneeded_blanks(d)));
    act(ed, "select-between-braces", |ed| {
        with_doc(ed, |d| {
            if !crate::textops::select_between_brackets(d) {
                ed.toast(crate::i18n::t("Keine Klammer um den Cursor"));
            }
        })
    });
    act(ed, "select-find-next", |ed| select_and_find(ed, true));
    act(ed, "select-find-previous", |ed| select_and_find(ed, false));
    act(ed, "copy-filename", |ed| {
        if let Some(d) = ed.current() {
            copy_name(ed, &d, false);
        }
    });
    act(ed, "copy-directory", |ed| {
        if let Some(d) = ed.current() {
            copy_name(ed, &d, true);
        }
    });
    act(ed, "tab-copy-filename", |ed| {
        if let Some(d) = menu_doc(ed) {
            copy_name(ed, &d, false);
        }
    });
    act(ed, "tab-copy-directory", |ed| {
        if let Some(d) = menu_doc(ed) {
            copy_name(ed, &d, true);
        }
    });
    tab_toggle(ed, "toggle-readonly", toggle_readonly);
    act(ed, "tab-toggle-readonly", |ed| {
        if let Some(d) = menu_doc(ed) {
            toggle_readonly(ed, &d);
        }
    });
    act(ed, "insert-date-long", |ed| insert_date(ed, "long"));
    act(ed, "insert-date-custom", |ed| insert_date(ed, "custom"));
}


#[cfg(test)]
mod tests {
    #[test]
    fn date_formats() {
        assert!(super::format_now("%Y-%m-%d").is_some_and(|s| s.len() == 10));
    }
}

/// "Zur nächsten/vorherigen Änderung" (change history, round 20).
pub fn goto_change(ed: &Rc<Editor>, forward: bool) {
    let Some(d) = ed.current() else { return };
    if d.ch.off.get() {
        ed.toast(crate::i18n::t("Für sehr große Dokumente gibt es keinen Änderungsverlauf"));
        return;
    }
    let from = d.cursor_iter().line();
    // round 22: computed in the worker when the states are old
    let (w, d2) = (Rc::downgrade(ed), d.clone());
    d.next_change_async(from, forward, move |r| {
        let Some(ed) = w.upgrade() else { return };
        goto_change_found(&ed, &d2, r);
    });
}

fn goto_change_found(ed: &Rc<Editor>, d: &Rc<crate::document::Document>, r: Option<i32>) {
    match r {
        Some(l) => {
            crate::hidelines::reveal_line(&d, l);
            d.unfold_containing(l);
            let it = d.buffer.iter_at_line(l).unwrap_or_else(|| d.buffer.start_iter());
            d.buffer.place_cursor(&it);
            let v = d.active_view();
            let d2 = d.clone();
            glib::idle_add_local_once(move || d2.scroll_to_cursor());
            v.grab_focus();
        }
        None => ed.toast(crate::i18n::t("Keine Änderungen")),
    }
}
