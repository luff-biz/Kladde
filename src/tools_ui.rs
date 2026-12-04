// SPDX-License-Identifier: GPL-3.0-or-later
//! The "Werkzeuge" menu in the window: the conversions of `tools` on the
//! selection (or the whole document) as one undo step, the checks with a
//! jump to the error, and the hash dialogs.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::Origin;
use crate::tools::{self, Hash, PosError};

/// A conversion of the "Werkzeuge" menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    JsonFormat,
    JsonMinify,
    XmlFormat,
    XmlMinify,
    Base64Encode,
    Base64Decode,
    Base64UrlEncode,
    Base64UrlDecode,
    UrlEncode,
    UrlDecode,
    HexEncode,
    HexDecode,
}

impl Tool {
    pub const ALL: [(Tool, &'static str); 12] = [
        (Tool::JsonFormat, "json-format"),
        (Tool::JsonMinify, "json-minify"),
        (Tool::XmlFormat, "xml-format"),
        (Tool::XmlMinify, "xml-minify"),
        (Tool::Base64Encode, "base64-encode"),
        (Tool::Base64Decode, "base64-decode"),
        (Tool::Base64UrlEncode, "base64url-encode"),
        (Tool::Base64UrlDecode, "base64url-decode"),
        (Tool::UrlEncode, "url-encode"),
        (Tool::UrlDecode, "url-decode"),
        (Tool::HexEncode, "hex-encode"),
        (Tool::HexDecode, "hex-decode"),
    ];
}

/// The indentation of one level as set for the document (Tab or spaces).
pub fn indent_unit(d: &Document) -> String {
    if d.view.is_insert_spaces_instead_of_tabs() {
        " ".repeat(d.view.tab_width().max(1) as usize)
    } else {
        "\t".to_string()
    }
}

/// The selection, or the whole document: (start offset, end offset, text, is selection).
fn target(d: &Document) -> (i32, i32, String, bool) {
    match d.buffer.selection_bounds() {
        Some((s, e)) => (s.offset(), e.offset(), d.buffer.text(&s, &e, true).to_string(), true),
        None => {
            let (s, e) = d.buffer.bounds();
            (s.offset(), e.offset(), d.buffer.text(&s, &e, true).to_string(), false)
        }
    }
}

/// The result of a conversion of `text` (pure; for the checks too).
pub fn convert(tool: Tool, text: &str, indent: &str) -> Result<String, String> {
    if matches!(tool, Tool::JsonFormat | Tool::JsonMinify | Tool::XmlFormat | Tool::XmlMinify) {
        // blanks and line breaks around the JSON/XML stay (e.g. the final line break)
        let core = text.trim();
        if core.is_empty() {
            return Ok(text.to_string());
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        let trail = &text[text.trim_end().len()..];
        return convert_core(tool, core, indent).map(|c| format!("{lead}{c}{trail}"));
    }
    convert_core(tool, text, indent)
}

fn convert_core(tool: Tool, text: &str, indent: &str) -> Result<String, String> {
    let pos = |e: PosError| e.to_string();
    match tool {
        Tool::JsonFormat => tools::json_format(text, indent).map_err(pos),
        Tool::JsonMinify => tools::json_minify(text).map_err(pos),
        Tool::XmlFormat => tools::xml_format(text, indent).map_err(pos),
        Tool::XmlMinify => tools::xml_minify(text).map_err(pos),
        Tool::Base64Encode => Ok(tools::base64_encode(text.as_bytes(), false)),
        Tool::Base64UrlEncode => Ok(tools::base64_encode(text.as_bytes(), true)),
        Tool::Base64Decode | Tool::Base64UrlDecode => tools::base64_decode(text).and_then(tools::utf8_result),
        Tool::UrlEncode => Ok(tools::url_encode(text)),
        Tool::UrlDecode => tools::url_decode(text).and_then(tools::utf8_result),
        Tool::HexEncode => Ok(tools::hex_encode(text.as_bytes())),
        Tool::HexDecode => tools::hex_decode(text).and_then(tools::utf8_result),
    }
}

/// Runs a conversion on the selection or the whole document as ONE undo
/// step. An error (invalid input) leaves the text unchanged and is shown.
/// Returns whether the text changed.
pub fn apply(ed: &Rc<Editor>, d: &Rc<Document>, tool: Tool) -> bool {
    if let Some(b) = d.edit_block() {
        ed.toast(b.de());
        return false;
    }
    let (so, eo, text, was_sel) = target(d);
    // JSON/XML errors with a position: offer the jump
    let checked = match tool {
        Tool::JsonFormat | Tool::JsonMinify => tools::json_check(&text).err(),
        Tool::XmlFormat | Tool::XmlMinify => tools::xml_check(&text).err(),
        _ => None,
    };
    if let Some(e) = checked {
        show_check_error(ed, d, so, &text, &e, if matches!(tool, Tool::JsonFormat | Tool::JsonMinify) { "JSON" } else { "XML" });
        return false;
    }
    let new = match convert(tool, &text, &indent_unit(d)) {
        Ok(t) => t,
        Err(e) => {
            ed.show_error(crate::i18n::t("Umwandlung nicht möglich"), &e);
            return false;
        }
    };
    if new == text {
        return false;
    }
    // new line breaks of the result: the document's ending
    let new = if new.contains(['\n', '\r']) { crate::textio::with_eol(&crate::textio::normalize_eol(&new), d.eol.get()) } else { new };
    if new == text {
        return false;
    }
    // first: can the result go into the text at all? (then delete + insert in one step)
    if let Err(e) = crate::textops::check_insertable(&new) {
        ed.show_error(crate::i18n::t("Umwandlung nicht möglich"), &e);
        return false;
    }
    let done = d.edit(Origin::Command, |buf| {
        let mut s = buf.iter_at_offset(so);
        buf.delete(&mut s, &mut buf.iter_at_offset(eo));
        buf.insert(&mut s, &new);
    });
    if done.is_err() {
        return false;
    }
    if was_sel {
        let end = so + new.chars().count() as i32;
        d.buffer.select_range(&d.buffer.iter_at_offset(so), &d.buffer.iter_at_offset(end));
    }
    true
}

/// Character index of a 1-based line/column inside `text`.
pub fn char_index(text: &str, line: usize, column: usize) -> usize {
    let mut idx = 0usize;
    let mut cur = 1usize;
    for c in text.chars() {
        if cur == line {
            break;
        }
        idx += 1;
        if c == '\n' {
            cur += 1;
        }
    }
    idx + column.saturating_sub(1)
}

/// The place of a check error in the document (absolute line/column, 1-based).
pub fn error_place(d: &Document, start: i32, text: &str, e: &PosError) -> (i32, i32) {
    let it = d.buffer.iter_at_offset(start + char_index(text, e.line, e.column) as i32);
    (it.line() + 1, it.line_offset() + 1)
}

fn show_check_error(ed: &Rc<Editor>, d: &Rc<Document>, start: i32, text: &str, e: &PosError, what: &str) {
    let (line, col) = error_place(d, start, text, e);
    let off = start + char_index(text, e.line, e.column) as i32;
    let dd = d.clone();
    ed.choose(
        &crate::tr!("{what} ist nicht gültig"),
        &crate::tr!("Zeile {line}, Spalte {col}: {}", e.message),
        &[("close", crate::i18n::t("_Schließen"), None), ("jump", crate::i18n::t("_Zur Stelle springen"), Some(adw::ResponseAppearance::Suggested))],
        move |r| {
            if r == "jump" {
                let it = dd.buffer.iter_at_offset(off);
                dd.unfold_containing(it.line());
                dd.buffer.place_cursor(&it);
                dd.scroll_to_cursor();
                dd.active_view().grab_focus();
            }
        },
    );
}

/// "JSON prüfen" / "XML prüfen": a message either way.
pub fn check(ed: &Rc<Editor>, d: &Rc<Document>, xml: bool) {
    let (so, _, text, sel) = target(d);
    let what = if xml { "XML" } else { "JSON" };
    let r = if xml { tools::xml_check(&text) } else { tools::json_check(&text) };
    match r {
        Ok(()) => ed.toast(&crate::tr!("{what} ist gültig ({})", if sel { crate::i18n::t("Auswahl") } else { crate::i18n::t("ganzes Dokument") })),
        Err(e) => show_check_error(ed, d, so, &text, &e, what),
    }
}

/// The bytes a hash is computed over: the selection or the whole document,
/// in the document's encoding and line endings (the whole document as on
/// disk, with its BOM – the same hash as of the saved file).
pub fn hash_bytes(d: &Document) -> Result<(Vec<u8>, bool), String> {
    match d.buffer.selection_bounds() {
        Some((s, e)) => {
            // the selection exactly as it is (its lines keep their own endings)
            let t = d.buffer.text(&s, &e, true).to_string();
            crate::textio::encode(&t, d.encoding.get(), false).map(|b| (b, true)).map_err(|e| e.to_string())
        }
        None => d.disk_bytes().map(|b| (b, false)).map_err(|e| e.to_string()),
    }
}

/// A small dialog with a result, its explanation and a "Kopieren" button.
fn result_dialog(ed: &Rc<Editor>, title: &str, subtitle: &str, value: &str) -> adw::Dialog {
    let label = gtk::Label::builder()
        .label(value)
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::Char)
        .xalign(0.0)
        .css_classes(["monospace"])
        .build();
    let info = gtk::Label::builder().label(subtitle).wrap(true).xalign(0.0).css_classes(["dimmed"]).build();
    let copy = gtk::Button::builder().label(crate::i18n::t("_Kopieren")).use_underline(true).css_classes(["suggested-action", "pill"]).halign(gtk::Align::Center).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&info);
    content.append(&label);
    content.append(&copy);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&content));
    let dialog = adw::Dialog::builder().title(title).content_width(520).child(&tv).build();
    let (w, v) = (Rc::downgrade(ed), value.to_string());
    copy.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            crate::cliphist::copy_text(&ed.window, &v);
            ed.toast(crate::i18n::t("In die Zwischenablage kopiert"));
        }
    });
    dialog
}

/// MD5/SHA-1/SHA-256/SHA-512 of the selection or the document, in a dialog.
pub fn hash_text(ed: &Rc<Editor>, d: &Rc<Document>, h: Hash) {
    let (bytes, sel) = match hash_bytes(d) {
        Ok(r) => r,
        Err(e) => {
            ed.show_error(crate::i18n::t("Prüfsumme nicht möglich"), &e);
            return;
        }
    };
    let value = h.of(&bytes);
    let what = if sel { crate::i18n::t("der Auswahl") } else { crate::i18n::t("des Dokuments") };
    let enc = d.encoding.get().display(d.bom.get() && !sel);
    let dialog = result_dialog(ed, h.label(), &crate::tr!("{} {what} ({bytes}, {enc}, Zeilenende {})", h.label(), d.eol.get().short(), bytes = crate::trn!(bytes.len(), "{} Byte", "{} Bytes", bytes.len())), &value);
    dialog.present(Some(&ed.window));
}

/// Hashes of chosen files (several at once), with a list to copy.
pub fn hash_files(ed: &Rc<Editor>) {
    let algo = adw::ComboRow::builder()
        .title(crate::i18n::t("Verfahren"))
        .model(&gtk::StringList::new(&Hash::ALL.map(|h| h.label())))
        .selected(2)
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&algo);
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    list.set_placeholder(Some(&gtk::Label::builder().label(crate::i18n::t("Noch keine Dateien gewählt")).css_classes(["dimmed"]).margin_top(12).margin_bottom(12).build()));
    let choose = gtk::Button::builder().label(crate::i18n::t("Dateien _wählen …")).use_underline(true).css_classes(["suggested-action"]).build();
    let copy = gtk::Button::builder().label(crate::i18n::t("_Kopieren")).use_underline(true).sensitive(false).build();
    let header = adw::HeaderBar::new();
    header.pack_start(&choose);
    header.pack_end(&copy);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&group);
    content.append(&list);
    let scroller = gtk::ScrolledWindow::builder().child(&content).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&scroller));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Prüfsummen von Dateien")).content_width(620).content_height(460).child(&tv).build();
    let results: Rc<std::cell::RefCell<Vec<(String, String)>>> = Rc::default();

    let (w, d2, list2, algo2, res2, copy2) = (Rc::downgrade(ed), dialog.clone(), list.clone(), algo.clone(), results.clone(), copy.clone());
    choose.connect_clicked(move |_| {
        let Some(ed) = w.upgrade() else { return };
        let fd = gtk::FileDialog::builder().title(crate::i18n::t("Dateien für die Prüfsumme")).modal(true).build();
        let (list, algo, res, copy) = (list2.clone(), algo2.clone(), res2.clone(), copy2.clone());
        let parent = d2.root().and_downcast::<gtk::Window>().unwrap_or_else(|| ed.window.clone().upcast());
        fd.open_multiple(Some(&parent), None::<&gio::Cancellable>, move |r| {
            let Ok(files) = r else { return };
            let h = Hash::ALL[algo.selected().min(3) as usize];
            let paths: Vec<std::path::PathBuf> =
                (0..files.n_items()).filter_map(|i| files.item(i).and_downcast::<gio::File>()).filter_map(|f| f.path()).collect();
            let (tx, rx) = async_channel::unbounded::<(String, Result<String, String>)>();
            std::thread::spawn(move || {
                for p in paths {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| p.display().to_string());
                    let r = h.of_file(&p).map_err(|e| e.to_string());
                    if tx.send_blocking((name, r)).is_err() {
                        return;
                    }
                }
            });
            glib::spawn_future_local(async move {
                while let Ok((name, r)) = rx.recv().await {
                    let row = adw::ActionRow::builder().title(glib::markup_escape_text(&name).as_str()).build();
                    match r {
                        Ok(v) => {
                            row.set_subtitle(&format!("{}: {v}", h.label()));
                            row.set_subtitle_selectable(true);
                            row.add_css_class("property");
                            res.borrow_mut().push((name, v));
                        }
                        Err(e) => row.set_subtitle(&glib::markup_escape_text(&crate::tr!("Fehler: {e}"))),
                    }
                    list.append(&row);
                    copy.set_sensitive(!res.borrow().is_empty());
                }
            });
        });
    });
    let (w, res3) = (Rc::downgrade(ed), results.clone());
    copy.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            // the format of sha256sum & co.: "<hash>  <name>"
            let text: String = res3.borrow().iter().map(|(n, v)| format!("{v}  {n}\n")).collect();
            crate::cliphist::copy_text(&ed.window, &text);
            ed.toast(crate::i18n::t("Prüfsummen kopiert"));
        }
    });
    dialog.present(Some(&ed.window));
}
