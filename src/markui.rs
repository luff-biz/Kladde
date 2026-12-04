// SPDX-License-Identifier: GPL-3.0-or-later
//! "Suchen → Markieren …" (Ctrl+M like Notepad++), the bookmark line
//! commands, the style-mark navigation and the context menu of the text.

use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::{Op, Origin, Step};
use crate::searchcore::{self, Mode, Query};
use crate::tools::{self, BookmarkOp};

/// What "Alle markieren" uses (also a macro step).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkQuery {
    pub find: String,
    pub mode: Mode,
    pub case: bool,
    pub word: bool,
    pub dotall: bool,
    pub bookmark: bool,
    pub purge: bool,
}

impl MarkQuery {
    pub fn op(&self) -> Op {
        Op::Mark {
            find: self.find.clone(),
            regex: self.mode == Mode::Regex,
            case: self.case,
            word: self.word,
            extended: self.mode == Mode::Extended,
            dotall: self.dotall,
            bookmark: self.bookmark,
            purge: self.purge,
        }
    }
    pub fn from_op(op: &Op) -> Option<MarkQuery> {
        let Op::Mark { find, regex, case, word, extended, dotall, bookmark, purge } = op else { return None };
        Some(MarkQuery {
            find: find.clone(),
            mode: if *regex {
                Mode::Regex
            } else if *extended {
                Mode::Extended
            } else {
                Mode::Normal
            },
            case: *case,
            word: *word,
            dotall: *dotall,
            bookmark: *bookmark,
            purge: *purge,
        })
    }
}

/// Marks every match in the document. Ok(number of matches).
pub fn mark_all(d: &Document, q: &MarkQuery) -> Result<usize, String> {
    let query = Query { text: q.find.clone(), mode: q.mode, case_sensitive: q.case, whole_word: q.word, dot_all: q.dotall };
    let pattern = searchcore::build_regex(&query)?;
    d.mark_matches(&pattern.matcher(), q.bookmark, q.purge)
}

/// The "Markieren" dialog.
pub fn mark_dialog(ed: &Rc<Editor>) {
    let Some(d) = ed.current() else { return };
    let initial = d
        .buffer
        .selection_bounds()
        .filter(|(s, e)| s.line() == e.line())
        .map(|(s, e)| d.buffer.text(&s, &e, true).to_string())
        .unwrap_or_else(|| ed.search_entry.text().to_string());
    let what = adw::EntryRow::builder().title(crate::i18n::t("Suchen nach")).text(initial.as_str()).build();
    let mode = adw::ComboRow::builder()
        .title(crate::i18n::t("Suchmodus"))
        .model(&gtk::StringList::new(&["Normal", crate::i18n::t("Erweitert (\\n, \\t, \\x…)"), crate::i18n::t("Regulärer Ausdruck")]))
        .selected(if ed.search_settings.is_regex_enabled() {
            2
        } else if ed.search_extended.get() {
            1
        } else {
            0
        })
        .build();
    let case = adw::SwitchRow::builder().title(crate::i18n::t("Groß-/Kleinschreibung beachten")).active(ed.search_settings.is_case_sensitive()).build();
    let word = adw::SwitchRow::builder().title(crate::i18n::t("Nur ganze Wörter")).active(ed.search_settings.is_at_word_boundaries()).build();
    let dotall = adw::SwitchRow::builder().title(crate::i18n::t("„.“ findet Zeilenumbruch")).subtitle(crate::i18n::t("Nur bei regulären Ausdrücken")).active(ed.search_dotall.get()).build();
    dotall.set_sensitive(mode.selected() == 2);
    let d2 = dotall.clone();
    mode.connect_selected_notify(move |m| d2.set_sensitive(m.selected() == 2));
    let bookmark = adw::SwitchRow::builder().title(crate::i18n::t("Lesezeichen setzen")).subtitle(crate::i18n::t("Zeilen mit Treffern bekommen ein Lesezeichen")).build();
    let purge = adw::SwitchRow::builder().title(crate::i18n::t("Vor dem Markieren löschen")).subtitle(crate::i18n::t("Frühere Markierungen dieses Dialogs entfernen")).active(true).build();
    let group = adw::PreferencesGroup::new();
    for w in [what.upcast_ref::<gtk::Widget>(), mode.upcast_ref(), case.upcast_ref(), word.upcast_ref(), dotall.upcast_ref(), bookmark.upcast_ref(), purge.upcast_ref()] {
        group.add(w);
    }
    let count = gtk::Label::builder().label(" ").css_classes(["dimmed"]).build();
    count.set_accessible_role(gtk::AccessibleRole::Status);
    let mark_btn = gtk::Button::builder().label(crate::i18n::t("_Alle markieren")).use_underline(true).css_classes(["suggested-action", "pill"]).build();
    let copy_btn = gtk::Button::builder().label(crate::i18n::t("Markierten Text _kopieren")).use_underline(true).css_classes(["pill"]).build();
    let clear_btn = gtk::Button::builder().label(crate::i18n::t("Alle Markierungen _löschen")).use_underline(true).css_classes(["pill"]).build();
    let buttons = gtk::Box::new(gtk::Orientation::Vertical, 8);
    buttons.set_halign(gtk::Align::Center);
    buttons.append(&mark_btn);
    buttons.append(&copy_btn);
    buttons.append(&clear_btn);
    buttons.append(&count);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&group);
    content.append(&buttons);
    let scroller = gtk::ScrolledWindow::builder().child(&content).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&scroller));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Markieren")).content_width(480).child(&tv).build();
    dialog.set_default_widget(Some(&mark_btn));

    let query = {
        let (what, mode, case, word, dotall, bookmark, purge) =
            (what.clone(), mode.clone(), case.clone(), word.clone(), dotall.clone(), bookmark.clone(), purge.clone());
        move || MarkQuery {
            find: what.text().to_string(),
            mode: match mode.selected() {
                1 => Mode::Extended,
                2 => Mode::Regex,
                _ => Mode::Normal,
            },
            case: case.is_active(),
            word: word.is_active(),
            dotall: dotall.is_active(),
            bookmark: bookmark.is_active(),
            purge: purge.is_active(),
        }
    };
    let (w, count2, q2) = (Rc::downgrade(ed), count.clone(), query.clone());
    let run = Rc::new(move || {
        let Some(ed) = w.upgrade() else { return };
        let Some(d) = ed.current() else { return };
        let q = q2();
        if q.find.is_empty() {
            count2.set_label(crate::i18n::t("Bitte einen Suchtext eingeben"));
            return;
        }
        // one macro step with the options, like Notepad++ records "Mark All"
        ed.recorder.borrow_mut().begin_command(Some(Step::new(q.op())));
        let r = mark_all(&d, &q);
        ed.recorder.borrow_mut().end_command();
        match r {
            Ok(n) => count2.set_label(&crate::trn!(n, "{n} Treffer markiert", "{n} Treffer markiert")),
            Err(e) => count2.set_label(&e),
        }
    });
    let r2 = run.clone();
    mark_btn.connect_clicked(move |_| r2());
    let r3 = run.clone();
    what.connect_entry_activated(move |_| r3());
    let (w, count3) = (Rc::downgrade(ed), count.clone());
    copy_btn.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            let n = copy_marked(&ed);
            count3.set_label(&crate::trn!(n, "{n} markierte Stelle kopiert", "{n} markierte Stellen kopiert"));
        }
    });
    let (w, count4) = (Rc::downgrade(ed), count.clone());
    clear_btn.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            if let Some(d) = ed.current() {
                d.clear_find_marks();
                count4.set_label(crate::i18n::t("Markierungen gelöscht"));
            }
        }
    });
    dialog.present(Some(&ed.window));
    what.grab_focus();
}

/// "Markierten Text kopieren": every marked text (all styles), one per line.
pub fn copy_marked(ed: &Rc<Editor>) -> usize {
    let Some(d) = ed.current() else { return 0 };
    let n = d.mark_ranges().len();
    if n == 0 {
        ed.toast(crate::i18n::t("Nichts markiert"));
        return 0;
    }
    crate::cliphist::copy_text(&ed.window, &crate::rawbytes::visible_from(&d.buffer, &d.marked_text()));
    n
}

/// The lines of the document (without line breaks).
fn doc_lines(d: &Document) -> Vec<String> {
    (0..d.buffer.line_count()).map(|l| d.line_text(l)).collect()
}

/// Runs a bookmark line command as ONE undo step; `clip` is the clipboard
/// text for "durch Zwischenablage ersetzen". Returns the number of bookmarked lines.
pub fn bookmark_command(ed: &Rc<Editor>, d: &Document, op: BookmarkOp, clip: &str) -> usize {
    let lines = doc_lines(d);
    let marks: Vec<usize> = d.bookmark_lines().into_iter().map(|l| l as usize).collect();
    if marks.is_empty() && op != BookmarkOp::Invert {
        ed.toast(crate::i18n::t("Keine Zeile mit Lesezeichen"));
        return 0;
    }
    // the clipboard: line breaks as in the buffer; empty / no text: nothing changes
    let clip = crate::textio::with_eol(&crate::textio::normalize_eol(clip), d.eol.get());
    if op == BookmarkOp::Paste && clip.trim_end_matches('\n').is_empty() {
        ed.toast(crate::i18n::t("Die Zwischenablage enthält keinen Text – nichts geändert"));
        return 0;
    }
    let r = tools::bookmark_op(&lines, &marks, op, &clip);
    if !r.edits.is_empty() {
        let done = d.edit(Origin::Command, |buf| {
            for e in &r.edits {
                let line = e.line as i32;
                // the CURRENT last line (earlier edits removed lines below)
                let last = (buf.line_count() - 1).max(0) as usize;
                let mut s = buf.iter_at_line(line).unwrap_or_else(|| buf.end_iter());
                let mut end = s;
                if !end.ends_line() {
                    end.forward_to_line_end();
                }
                match &e.text {
                    Some(t) => {
                        buf.delete(&mut s, &mut end);
                        buf.insert(&mut s, t);
                    }
                    None => {
                        // the line with its line break (the last line: the one before it)
                        if e.line < last {
                            let mut next = buf.iter_at_line(line + 1).unwrap_or_else(|| buf.end_iter());
                            buf.delete(&mut s, &mut next);
                        } else if line > 0 {
                            let mut prev_end = buf.iter_at_line(line - 1).unwrap_or_else(|| buf.start_iter());
                            if !prev_end.ends_line() {
                                prev_end.forward_to_line_end();
                            }
                            buf.delete(&mut prev_end, &mut end);
                        } else {
                            buf.delete(&mut s, &mut end);
                        }
                    }
                }
            }
        });
        if let Err(b) = done {
            ed.toast(b.de());
            return 0;
        }
    }
    if let Some(t) = &r.copied {
        crate::cliphist::copy_text(&ed.window, &crate::rawbytes::visible_from(&d.buffer, t));
    }
    if op != BookmarkOp::Copy {
        d.clear_bookmarks();
        for l in &r.marks {
            d.toggle_bookmark(*l as i32);
        }
    }
    marks.len()
}

/// The extra entries of the text's context menu (GTK adds cut, copy, paste,
/// delete and select all itself).
pub fn context_menu() -> gio::Menu {
    let m = gio::Menu::new();
    let marks = gio::Menu::new();
    let set = gio::Menu::new();
    let unset = gio::Menu::new();
    for i in 1..=5 {
        set.append(Some(&crate::tr!("Stil {i}")), Some(&format!("win.mark-{i}")));
        unset.append(Some(&crate::tr!("Stil {i}")), Some(&format!("win.unmark-{i}")));
    }
    marks.append_submenu(Some(crate::i18n::t("Stil-Markierung setzen")), &set);
    marks.append_submenu(Some(crate::i18n::t("Stil-Markierung entfernen")), &unset);
    marks.append(Some(crate::i18n::t("Alle Stil-Markierungen entfernen")), Some("win.clear-marks"));
    m.append_section(None, &marks);
    let edit = gio::Menu::new();
    edit.append(Some(crate::i18n::t("Kommentar umschalten")), Some("win.toggle-comment"));
    edit.append(Some(crate::i18n::t("Blockkommentar")), Some("win.block-comment"));
    edit.append(Some(crate::i18n::t("GROSSBUCHSTABEN")), Some("win.uppercase"));
    edit.append(Some(crate::i18n::t("kleinbuchstaben")), Some("win.lowercase"));
    m.append_section(None, &edit);
    // Paket F: Bei Auswahl
    m.append_section(None, &{
        let s = gio::Menu::new();
        s.append_submenu(Some(crate::i18n::t("Bei Auswahl")), &crate::menus::on_selection_menu());
        s
    });
    let find = gio::Menu::new();
    find.append(Some(crate::i18n::t("Suchen …")), Some("win.find"));
    find.append(Some(crate::i18n::t("Markieren …")), Some("win.mark-dialog"));
    m.append_section(None, &find);
    m
}
