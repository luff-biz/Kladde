// SPDX-License-Identifier: GPL-3.0-or-later
//! Zwischenablage-Verlauf (Paket G, like Notepad++'s Clipboard History
//! panel): a page of the sidebar with the last 30 texts copied or cut in
//! Kladde++. A double click (or Enter) inserts the entry at the cursor;
//! entries can be removed one by one or all. Nothing of it is written to
//! the session or anywhere else (privacy); an entry has at most 1 MB.
//!
//! Round 27: texts of OTHER programs only when the person switches it on
//! (Einstellungen; off by default) – and then only when Kladde++ gets the focus
//! (Wayland gives the clipboard only to the focused window). Before anything
//! is read, the offered formats are looked at: content a password manager
//! marks as secret (x-kde-passwordManagerHint and the like) is never read.
//! The text is read as a stream and dropped after 1 MB (a copy of 300 MB is
//! never read whole).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::editor::Editor;

pub const MAX_ENTRIES: usize = 30;
pub const MAX_BYTES: usize = 1024 * 1024;

thread_local! {
    static ENTRIES: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
    static LIST: RefCell<Option<gtk::ListBox>> = const { RefCell::new(None) };
    /// the text Kladde++ itself put on the clipboard last (not taken twice)
    static OWN: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Adds `text` at the top (an equal entry moves up); false when not kept.
pub fn add(text: &str) -> bool {
    if text.is_empty() || text.len() > MAX_BYTES || text.trim().is_empty() {
        return false;
    }
    ENTRIES.with(|e| {
        let mut e = e.borrow_mut();
        e.retain(|x| x != text);
        e.push_front(text.to_string());
        e.truncate(MAX_ENTRIES);
    });
    refill();
    true
}

/// Kladde++ copied or cut `text` itself (round 27: noted here, where the text
/// is at hand – Kladde++ never reads its own clipboard back).
pub fn note_own(text: &str) {
    if text.len() > MAX_BYTES {
        OWN.with(|o| o.borrow_mut().clear());
        return;
    }
    OWN.with(|o| *o.borrow_mut() = text.to_string());
    add(text);
}

/// Puts `text` on the clipboard (Kladde++'s own copy) and into the history.
pub fn copy_text(w: &impl IsA<gtk::Widget>, text: &str) {
    // issue #29: from a document with invalid bytes, their placeholders go as U+FFFD
    let text = match w.as_ref().downcast_ref::<gtk::TextView>() {
        Some(v) => crate::rawbytes::visible_from(&v.buffer(), text),
        None => std::borrow::Cow::Borrowed(text),
    };
    w.clipboard().set_text(&text);
    note_own(&text);
}

/// Copy and cut in a text view go into the history (the selection is
/// looked at before GTK copies it – only up to 1 MB is taken).
pub fn attach_view(view: &sourceview5::View) {
    let note = |v: &sourceview5::View| {
        let b = v.buffer();
        if let Some((s, e)) = b.selection_bounds() {
            if ((e.offset() - s.offset()) as usize) <= MAX_BYTES {
                note_own(&crate::rawbytes::visible_from(&b, &b.text(&s, &e, true)));
            }
        }
    };
    view.connect_copy_clipboard(move |v| note(v));
    view.connect_cut_clipboard(move |v| note(v));
}

pub fn entries() -> Vec<String> {
    ENTRIES.with(|e| e.borrow().iter().cloned().collect())
}

pub fn remove(i: usize) {
    ENTRIES.with(|e| {
        e.borrow_mut().remove(i);
    });
    refill();
}

pub fn clear() {
    ENTRIES.with(|e| e.borrow_mut().clear());
    refill();
}

/// One line for the list: the first line, shortened, and the size.
pub fn preview(text: &str) -> String {
    let first: String = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(80).collect();
    let lines = text.lines().count();
    if lines > 1 {
        crate::trn!(lines, "{first} … ({lines} Zeile)", "{first} … ({lines} Zeilen)")
    } else {
        first
    }
}

fn refill() {
    let Some(list) = LIST.with(|l| l.borrow().clone()) else { return };
    while let Some(c) = list.first_child() {
        list.remove(&c);
    }
    let all = entries();
    if all.is_empty() {
        list.append(&adw::ActionRow::builder().title(crate::i18n::t("Noch nichts kopiert")).subtitle(crate::i18n::t("Kopierter und ausgeschnittener Text erscheint hier (nur in dieser Sitzung)")).activatable(false).build());
        return;
    }
    for (i, t) in all.iter().enumerate() {
        let row = adw::ActionRow::builder().title(glib::markup_escape_text(&preview(t)).as_str()).activatable(true).build();
        row.set_title_lines(1);
        row.set_tooltip_text(Some(&t.chars().take(400).collect::<String>()));
        let del = gtk::Button::builder().icon_name("edit-delete-symbolic").valign(gtk::Align::Center).css_classes(["flat"]).tooltip_text(crate::i18n::t("Eintrag entfernen")).build();
        del.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Eintrag entfernen"))]);
        del.connect_clicked(move |_| remove(i));
        row.add_suffix(&del);
        row.set_widget_name(&i.to_string());
        list.append(&row);
    }
}

/// Inserts entry `i` at the cursor of the current document.
pub fn insert(ed: &Rc<Editor>, i: usize) {
    let Some(t) = entries().get(i).cloned() else { return };
    let Some(d) = ed.current() else { return };
    let t = crate::textio::with_eol(&crate::textio::normalize_eol(&t), d.eol.get());
    let _ = d.edit(crate::macro_rec::Origin::Command, |b| {
        b.delete_selection(true, true);
        b.insert_at_cursor(&t);
    });
    d.active_view().grab_focus();
}

/// The sidebar page.
pub fn build_page(ed: &Rc<Editor>) -> gtk::Box {
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).selection_mode(gtk::SelectionMode::Single).build();
    list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Zwischenablage-Verlauf"))]);
    let w = Rc::downgrade(ed);
    list.connect_row_activated(move |_, row| {
        if let (Some(ed), Ok(i)) = (w.upgrade(), row.widget_name().parse::<usize>()) {
            insert(&ed, i);
        }
    });
    let clear_btn = gtk::Button::builder().label(crate::i18n::t("Alle entfernen")).css_classes(["flat"]).halign(gtk::Align::End).build();
    clear_btn.connect_clicked(|_| clear());
    let hint = gtk::Label::builder().label(crate::i18n::t("Doppelklick fügt ein")).css_classes(["dimmed", "caption"]).xalign(0.0).hexpand(true).build();
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    top.set_margin_start(12);
    top.set_margin_end(6);
    top.append(&hint);
    top.append(&clear_btn);
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&top);
    page.append(&scroll);
    LIST.with(|l| *l.borrow_mut() = Some(list));
    refill();
    page
}

/// Formats that mark content as secret or as "not for a history"
/// (KDE/KeePassXC, macOS-style concealed types, Windows-style flags some
/// programs also offer on Linux).
const SENSITIVE: &[&str] = &[
    "x-kde-passwordManagerHint",
    "application/x-nspasteboard-concealed-type",
    "org.nspasteboard.ConcealedType",
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
    "Clipboard Viewer Ignore",
];

/// Whether the offered formats mark the content as secret.
pub fn sensitive<S: AsRef<str>>(mimes: &[S]) -> bool {
    mimes.iter().any(|m| SENSITIVE.iter().any(|s| m.as_ref().eq_ignore_ascii_case(s)))
}

/// Watches the clipboard: Kladde++'s own copies (always) and – when switched
/// on – another program's text when the window gets the focus.
pub fn watch(ed: &Rc<Editor>) {
    let clip = ed.window.clipboard();
    let w = Rc::downgrade(ed);
    clip.connect_changed(move |c| {
        let Some(ed) = w.upgrade() else { return };
        if PAUSED.with(|p| p.get()) {
            return;
        }
        // Kladde++'s own copies were noted where they were made (note_own):
        // its own clipboard is never read back (GTK would convert all of it)
        if c.is_local() {
            note("own");
            return;
        }
        if ed.settings.borrow().clip_foreign && ed.window.is_active() {
            read_into_history(c);
        }
    });
    let w = Rc::downgrade(ed);
    ed.window.connect_is_active_notify(move |win| {
        if win.is_active() {
            if let Some(ed) = w.upgrade() {
                let c = ed.window.clipboard();
                if ed.settings.borrow().clip_foreign && !c.is_local() {
                    read_into_history(&c);
                }
            }
        }
    });
}

thread_local! {
    /// (checks) the history does not look at the clipboard (a measurement without it)
    static PAUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// (checks) the last decision of the history: what it did with a clipboard
    static LAST_READ: RefCell<String> = const { RefCell::new(String::new()) };
}

/// (checks) what happened to the last clipboard content.
#[allow(dead_code)]
pub fn last_read() -> String {
    LAST_READ.with(|l| l.borrow().clone())
}

/// (checks) switches the watching off and on.
#[allow(dead_code)]
pub fn pause(on: bool) {
    PAUSED.with(|p| p.set(on));
}

/// (checks) reads the clipboard like for another program's text (at most 1 MB).
#[allow(dead_code)]
pub fn read_now(c: &gtk::gdk::Clipboard) {
    read_into_history(c);
}

fn note(s: &str) {
    LAST_READ.with(|l| *l.borrow_mut() = s.to_string());
}

/// Reads a text of at most MAX_BYTES (more: None – the stream is closed early).
async fn read_limited(c: &gtk::gdk::Clipboard) -> Option<String> {
    use gtk::gio::prelude::*;
    let (stream, _) = c.read_future(&["text/plain;charset=utf-8", "text/plain"], glib::Priority::DEFAULT).await.ok()?;
    let mut data: Vec<u8> = Vec::new();
    loop {
        let b = stream.read_bytes_future(64 * 1024, glib::Priority::DEFAULT).await.ok()?;
        if b.is_empty() {
            break;
        }
        data.extend_from_slice(&b);
        if data.len() > MAX_BYTES {
            let _ = stream.close_future(glib::Priority::DEFAULT).await;
            note("too big");
            return None;
        }
    }
    let _ = stream.close_future(glib::Priority::DEFAULT).await;
    String::from_utf8(data).ok()
}

fn read_into_history(c: &gtk::gdk::Clipboard) {
    let mimes: Vec<String> = c.formats().mime_types().iter().map(|m| m.to_string()).collect();
    if sensitive(&mimes) {
        note("secret");
        return;
    }
    let c = c.clone();
    glib::spawn_future_local(async move {
        if let Some(t) = read_limited(&c).await {
            let own = OWN.with(|o| *o.borrow() == t);
            if !own || entries().first() != Some(&t) {
                add(&t);
            }
            note("kept");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_rules() {
        clear();
        for i in 0..40 {
            add(&format!("eintrag {i}"));
        }
        let e = entries();
        assert_eq!(e.len(), MAX_ENTRIES);
        assert_eq!(e[0], "eintrag 39");
        // the same text again moves to the top, no double
        add("eintrag 20");
        assert_eq!(entries()[0], "eintrag 20");
        assert_eq!(entries().iter().filter(|x| *x == "eintrag 20").count(), 1);
        // too big / empty: not kept
        assert!(!add(&"x".repeat(MAX_BYTES + 1)));
        assert!(!add("   "));
        remove(0);
        assert_eq!(entries()[0], "eintrag 39");
        assert_eq!(preview("\n  erste Zeile\nzweite\n"), crate::tr!("{} … ({} Zeilen)", "erste Zeile", 3));
        clear();
        assert!(entries().is_empty());
        // round 27: secret content is recognised by its formats
        assert!(sensitive(&["text/plain;charset=utf-8", "x-kde-passwordManagerHint"]));
        assert!(sensitive(&["X-KDE-PASSWORDMANAGERHINT"]));
        assert!(!sensitive(&["text/plain", "UTF8_STRING"]));
    }
}
