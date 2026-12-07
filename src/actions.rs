// SPDX-License-Identifier: GPL-3.0-or-later
//! Window actions, keyboard shortcuts and macro playback.

use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::document::{Enc, Eol};
use crate::editor::{Editor, RECORDABLE};
use crate::macro_rec::{Op, Origin, Step};
use crate::settings::Settings;
use crate::lineops::{CommentMode, SortMode};
use crate::textops;

pub(crate) fn act(ed: &Rc<Editor>, name: &'static str, f: impl Fn(&Rc<Editor>) + 'static) {
    let a = gio::SimpleAction::new(name, None);
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, _| {
        let Some(ed) = w.upgrade() else { return };
        // the command is one macro step; its own text changes aren't recorded
        let step = command_step(&ed, name);
        ed.recorder.borrow_mut().begin_command(step);
        f(&ed);
        ed.recorder.borrow_mut().end_command();
    });
    ed.actions.add_action(&a);
}

/// The macro step of a window action: replace and find with their search
/// text and options, other editing commands by name; None: not recorded.
fn command_step(ed: &Editor, name: &str) -> Option<Step> {
    let st = &ed.search_settings;
    let find = ed.search_entry.text().to_string();
    let (regex, case, word, extended, dotall) =
        (st.is_regex_enabled(), st.is_case_sensitive(), st.is_at_word_boundaries(), ed.search_extended.get(), ed.search_dotall.get());
    match name {
        "replace-one" | "replace-all" | "replace-all-docs" => Some(Step::new(Op::Replace {
            find,
            with: ed.replace_entry.text().to_string(),
            regex,
            case,
            word,
            extended,
            action: name.to_string(),
            dotall,
        })),
        "find-next" | "find-previous" => {
            Some(Step::new(Op::Find { find, regex, case, word, extended, forward: name == "find-next", dotall }))
        }
        // Mehrfachauswahl: the selection-building steps with their options
        "multi-next" | "multi-skip" | "multi-all" => {
            let (case, word) = { let s = ed.settings.borrow(); (s.multi_case, s.multi_word) };
            let op = match name {
                "multi-next" => Op::AddNext { case, word },
                "multi-skip" => Op::SkipNext { case, word },
                _ => Op::SelectAll { case, word },
            };
            Some(Step { op, scope: crate::macro_rec::Scope::AllCarets })
        }
        _ if RECORDABLE.contains(&name) => Some(Step::action(name)),
        _ => None,
    }
}

/// A checkbox action backed by a setting.
pub(crate) fn toggle(ed: &Rc<Editor>, name: &'static str, get: fn(&Settings) -> bool, set: fn(&mut Settings, bool)) {
    let initial = get(&ed.settings.borrow());
    let a = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
    let w = Rc::downgrade(ed);
    a.connect_change_state(move |a, v| {
        let Some(ed) = w.upgrade() else { return };
        let Some(v) = v.and_then(|v| v.get::<bool>()) else { return };
        a.set_state(&v.to_variant());
        if ed.updating_actions.get() {
            return;
        }
        set(&mut ed.settings.borrow_mut(), v);
        ed.apply_settings_to_all();
    });
    ed.actions.add_action(&a);
}

/// Runs `f` on the current document; the focus goes back to the view that
/// had it (the second view stays focused, F8).
pub(crate) fn with_doc(ed: &Rc<Editor>, f: impl FnOnce(&Rc<crate::document::Document>)) {
    if let Some(d) = ed.current() {
        let view = d.active_view();
        f(&d);
        view.grab_focus();
    }
}

pub fn install(ed: &Rc<Editor>) {
    // ---- files ----------------------------------------------------------
    act(ed, "new", |ed| {
        ed.new_document();
    });
    act(ed, "open", |ed| open_dialog(ed));
    act(ed, "open-folder", |ed| folder_dialog(ed));
    act(ed, "save", |ed| {
        if let Some(d) = ed.current() {
            ed.save_doc(&d, |_| {});
        }
    });
    act(ed, "save-as", |ed| {
        if let Some(d) = ed.current() {
            ed.save_doc_as(&d, |_| {});
        }
    });
    act(ed, "save-all", |ed| {
        // placeholders (unreadable files) are skipped silently – no cascade of error dialogs
        let docs: Vec<_> = ed.docs.borrow().iter().filter(|d| d.unsaved() && d.can_edit()).cloned().collect();
        for d in docs {
            if d.file.borrow().is_some() {
                ed.save_doc(&d, |_| {});
            }
        }
    });
    act(ed, "reload", |ed| {
        if let Some(d) = ed.current() {
            // keeps the encoding the document was read with (or chosen in the menu)
            let enc = (!d.placeholder.get()).then(|| d.encoding.get());
            ed.reload(&d, enc);
        }
    });
    act(ed, "copy-path", |ed| {
        if let Some(d) = ed.current() {
            copy_path(ed, &d);
        }
    });
    act(ed, "close", |ed| ed.close_current_page());
    act(ed, "close-others", |ed| {
        // the other tabs of the active view
        if let Some(p) = ed.current_page() {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].close_other_pages(&p);
            }
        }
    });
    act(ed, "close-all", |ed| {
        // pinned tabs stay open
        for d in ed.docs_in_tab_order() {
            if ed.page_for(&d).is_some_and(|p| !p.is_pinned()) {
                ed.close_doc(&d);
            }
        }
    });
    act(ed, "nothing", |_| {});
    act(ed, "clear-recent", |ed| {
        ed.settings.borrow_mut().recent.clear();
        ed.settings.borrow().save();
        ed.update_recent_menu();
    });
    let a = gio::SimpleAction::new("open-recent", Some(glib::VariantTy::STRING));
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, v| {
        if let (Some(ed), Some(p)) = (w.upgrade(), v.and_then(|v| v.get::<String>())) {
            let file = if p.contains("://") { gio::File::for_uri(&p) } else { gio::File::for_path(PathBuf::from(p)) };
            ed.open_file(file, |_| {});
        }
    });
    ed.actions.add_action(&a);

    // tab context menu
    act(ed, "tab-close", |ed| {
        if let Some(p) = ed.menu_page.borrow().clone() {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].close_page(&p);
            }
        }
    });
    act(ed, "tab-close-others", |ed| {
        if let Some(p) = ed.menu_page.borrow().clone() {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].close_other_pages(&p);
            }
        }
    });
    act(ed, "tab-copy-path", |ed| {
        let page = ed.menu_page.borrow().clone();
        if let Some(d) = page.and_then(|p| ed.doc_for_page(&p)) {
            copy_path(ed, &d);
        }
    });
    act(ed, "tab-reload", |ed| {
        let page = ed.menu_page.borrow().clone();
        if let Some(d) = page.and_then(|p| ed.doc_for_page(&p)) {
            // keeps the encoding the document was read with (or chosen in the menu)
            let enc = (!d.placeholder.get()).then(|| d.encoding.get());
            ed.reload(&d, enc);
        }
    });

    // ---- edit ---------------------------------------------------------------
    act(ed, "undo", |ed| {
        with_doc(ed, |d| {
            let stamp = d.edits.get();
            let _ = d.edit_undo(|buf| {
                if buf.can_undo() {
                    // issue #34: a bulk step without the search contexts' rescans
                    // (issue #43: a bulk step quietly – docreplace::attach_undo)
                    buf.undo();
                }
            });
            crate::multicursor::after_undo(&d.active_view(), d, stamp, false);
        })
    });
    act(ed, "redo", |ed| {
        with_doc(ed, |d| {
            let stamp = d.edits.get();
            let _ = d.edit_undo(|buf| {
                if buf.can_redo() {
                    buf.redo();
                }
            });
            crate::multicursor::after_undo(&d.active_view(), d, stamp, true);
        })
    });
    act(ed, "duplicate-line", |ed| with_doc(ed, |d| textops::duplicate(d)));
    act(ed, "delete-line", |ed| with_doc(ed, |d| textops::delete_lines(d, false)));
    act(ed, "cut-line", |ed| with_doc(ed, |d| textops::delete_lines(d, true)));
    act(ed, "transpose-line", |ed| with_doc(ed, |d| textops::transpose_line(d)));
    act(ed, "split-lines", |ed| {
        let w = ed.settings.borrow().margin_column as usize;
        with_doc(ed, move |d| textops::split_lines(d, w))
    });
    act(ed, "blank-line-above", |ed| with_doc(ed, |d| textops::insert_blank_line(d, true)));
    act(ed, "blank-line-below", |ed| with_doc(ed, |d| textops::insert_blank_line(d, false)));
    act(ed, "move-line-up", |ed| with_doc(ed, |d| textops::move_lines(d, true)));
    act(ed, "move-line-down", |ed| with_doc(ed, |d| textops::move_lines(d, false)));
    for (name, mode) in [
        ("sort-lines", SortMode::Lex),
        ("sort-lines-desc", SortMode::LexDesc),
        ("sort-lines-nocase", SortMode::NoCase),
        ("sort-lines-nocase-desc", SortMode::NoCaseDesc),
        ("sort-lines-number", SortMode::Number),
        ("sort-lines-number-desc", SortMode::NumberDesc),
        ("sort-lines-length", SortMode::Length),
        ("sort-lines-length-desc", SortMode::LengthDesc),
        ("reverse-lines", SortMode::Reverse),
        // Paket F: the further orders of Notepad++
        ("sort-lines-locale", SortMode::Locale),
        ("sort-lines-locale-desc", SortMode::LocaleDesc),
        ("sort-lines-integer", SortMode::Integer),
        ("sort-lines-integer-desc", SortMode::IntegerDesc),
        ("sort-lines-decimal-comma", SortMode::DecimalComma),
        ("sort-lines-decimal-comma-desc", SortMode::DecimalCommaDesc),
        ("sort-lines-decimal-dot", SortMode::DecimalDot),
        ("sort-lines-decimal-dot-desc", SortMode::DecimalDotDesc),
    ] {
        // a rectangular selection: its columns are the key, whole lines move
        act(ed, name, move |ed| {
            with_doc(ed, move |d| {
                if !textops::sort_lines_by_column(&d.active_view(), d, mode) {
                    textops::sort_lines(d, mode);
                }
            })
        });
    }
    act(ed, "shuffle-lines", |ed| {
        let seed = glib::monotonic_time() as u64 ^ 0x9E37_79B9_7F4A_7C15;
        with_doc(ed, move |d| textops::sort_lines(d, SortMode::Random(seed)))
    });
    let counted = |ed: &Rc<Editor>, n: usize, what: &str| {
        ed.toast(&crate::tr!("{n} {what} entfernt"));
    };
    act(ed, "remove-duplicates", move |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| counted(&ed2, textops::remove_duplicates(d), crate::i18n::t("doppelte Zeilen")))
    });
    act(ed, "remove-consecutive-duplicates", move |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| counted(&ed2, textops::remove_consecutive_duplicates(d), crate::i18n::t("aufeinanderfolgende Duplikate")))
    });
    act(ed, "remove-empty-lines", move |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| counted(&ed2, textops::remove_empty(d, false), crate::i18n::t("leere Zeilen")))
    });
    act(ed, "remove-blank-lines", move |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| counted(&ed2, textops::remove_empty(d, true), crate::i18n::t("leere Zeilen (auch mit Leerraum)")))
    });
    act(ed, "trim-trailing", |ed| with_doc(ed, |d| textops::trim_trailing(d)));
    act(ed, "trim-leading", |ed| with_doc(ed, |d| textops::trim_leading(d)));
    act(ed, "join-lines", |ed| with_doc(ed, |d| textops::join_lines(d)));
    act(ed, "uppercase", |ed| with_doc(ed, |d| textops::change_case(d, "upper")));
    act(ed, "lowercase", |ed| with_doc(ed, |d| textops::change_case(d, "lower")));
    act(ed, "titlecase", |ed| with_doc(ed, |d| textops::change_case(d, "title")));
    for (name, mode) in [
        ("toggle-comment", CommentMode::Toggle),
        ("comment-add", CommentMode::Add),
        ("comment-remove", CommentMode::Remove),
    ] {
        act(ed, name, move |ed| {
            let ed2 = ed.clone();
            with_doc(ed, move |d| {
                if !textops::comment(d, mode) {
                    ed2.toast(crate::i18n::t("Für diese Sprache ist kein Zeilenkommentar bekannt"));
                }
            })
        });
    }
    act(ed, "block-comment", |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| {
            if !textops::block_comment(d) {
                ed2.toast(crate::i18n::t("Für diese Sprache ist kein Blockkommentar bekannt"));
            }
        })
    });
    act(ed, "goto-brace", |ed| {
        with_doc(ed, |d| {
            textops::goto_matching_brace(d);
        })
    });
    act(ed, "tabs-to-spaces", |ed| with_doc(ed, |d| textops::tabs_to_spaces(d, d.view.tab_width())));
    act(ed, "spaces-to-tabs", |ed| with_doc(ed, |d| textops::spaces_to_tabs(d, d.view.tab_width())));
    act(ed, "insert-date", |ed| {
        with_doc(ed, |d| {
            let now = glib::DateTime::now_local()
                .ok()
                .and_then(|t| t.format("%d.%m.%Y %H:%M").ok())
                .map(|s| s.to_string())
                .unwrap_or_default();
            let _ = textops::insert_text_at_cursor(d, &now, Origin::Command);
        })
    });

    // ---- search -------------------------------------------------------------
    act(ed, "find", |ed| ed.show_search(false));
    act(ed, "replace", |ed| ed.show_search(true));
    act(ed, "hide-search", |ed| ed.hide_search());
    act(ed, "find-next", |ed| {
        ed.find(true, false);
    });
    act(ed, "find-previous", |ed| {
        ed.find(false, false);
    });
    act(ed, "replace-one", |ed| ed.replace_one());
    act(ed, "replace-all", |ed| ed.replace_all(false));
    act(ed, "replace-all-docs", |ed| ed.replace_all(true));
    for (name, prop) in [
        ("search-case", "case-sensitive"),
        ("search-word", "at-word-boundaries"),
        ("search-regex", "regex-enabled"),
        ("search-wrap", "wrap-around"),
    ] {
        let pa = gio::PropertyAction::new(name, &ed.search_settings, prop);
        ed.actions.add_action(&pa);
    }
    // the "." option is part of the pattern: switching regular expressions re-applies it
    let w = Rc::downgrade(ed);
    ed.search_settings.connect_regex_enabled_notify(move |_| {
        if let Some(ed) = w.upgrade() {
            if ed.search_dotall.get() {
                ed.apply_search_text();
            }
        }
    });
    act(ed, "goto-line", |ed| crate::actions_extra::goto_dialog(ed));
    act(ed, "bookmark-toggle", |ed| with_doc(ed, |d| d.toggle_bookmark(d.cursor_iter().line())));
    act(ed, "bookmark-next", |ed| {
        with_doc(ed, |d| {
            d.goto_bookmark(true);
        })
    });
    act(ed, "bookmark-previous", |ed| {
        with_doc(ed, |d| {
            d.goto_bookmark(false);
        })
    });
    act(ed, "bookmark-clear", |ed| with_doc(ed, |d| d.clear_bookmarks()));

    // ---- view -----------------------------------------------------------------
    toggle(ed, "wrap", |s| s.wrap, |s, v| s.wrap = v);
    toggle(ed, "show-whitespace", |s| s.show_whitespace, |s, v| s.show_whitespace = v);
    toggle(ed, "line-numbers", |s| s.show_line_numbers, |s, v| s.show_line_numbers = v);
    toggle(ed, "highlight-line", |s| s.highlight_line, |s, v| s.highlight_line = v);
    toggle(ed, "show-margin", |s| s.show_margin, |s, v| s.show_margin = v);
    toggle(ed, "show-map", |s| s.show_map, |s, v| s.show_map = v);
    toggle(ed, "indent-guides", |s| s.show_indent_guides, |s, v| s.show_indent_guides = v);
    toggle(ed, "show-eol", |s| s.show_eol, |s, v| s.show_eol = v);
    toggle(ed, "wrap-symbol", |s| s.show_wrap_symbol, |s, v| s.show_wrap_symbol = v);
    toggle(ed, "insert-spaces", |s| s.insert_spaces, |s, v| s.insert_spaces = v);
    act(ed, "sidebar", |ed| ed.split.set_show_sidebar(!ed.split.shows_sidebar()));
    act(ed, "fullscreen", |ed| ed.window.set_fullscreened(!ed.window.is_fullscreen()));
    act(ed, "udl-dialog", |ed| crate::udlui::dialog(ed));
    act(ed, "help", |ed| crate::help::dialog(ed));
    {
        // round 21: the classic menu bar on/off – at once, no restart
        let initial = ed.settings.borrow().classic_menubar;
        let a = gio::SimpleAction::new_stateful("classic-menubar", None, &initial.to_variant());
        let w = Rc::downgrade(ed);
        a.connect_change_state(move |a, v| {
            let (Some(ed), Some(v)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
            a.set_state(&v.to_variant());
            ed.settings.borrow_mut().classic_menubar = v;
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            crate::menubar::refresh(&ed);
        });
        ed.actions.add_action(&a);
    }
    act(ed, "complete-path", |ed| crate::acui::complete_path(ed));
    toggle(ed, "change-history", |s| s.show_change_history, |s, v| s.show_change_history = v);
    toggle(ed, "bookmark-margin", |s| s.show_bookmark_margin, |s, v| s.show_bookmark_margin = v);
    act(ed, "hide-lines", |ed| crate::hidelines::hide_selection(ed));
    act(ed, "distraction-free", |ed| crate::distraction::toggle(ed));
    act(ed, "show-all-lines", |ed| {
        if let Some(d) = ed.current() {
            let n = d.show_all_lines();
            ed.toast(&if n == 0 { crate::i18n::t("Keine ausgeblendeten Zeilen").to_string() } else { crate::trn!(n, "{n} Block wieder eingeblendet", "{n} Blöcke wieder eingeblendet") });
            ed.schedule_session_save();
        }
    });
    act(ed, "change-next", |ed| crate::actions_extra::goto_change(ed, true));
    act(ed, "change-previous", |ed| crate::actions_extra::goto_change(ed, false));
    act(ed, "change-clear", |ed| {
        if let Some(d) = ed.current() {
            d.change_reset();
            ed.toast(crate::i18n::t("Änderungsverlauf gelöscht"));
        }
    });
    act(ed, "show-calltip", |ed| crate::acui::show_calltip(ed));
    act(ed, "ac-import", |ed| crate::acui::import_dialog(ed));
    act(ed, "zoom-in", |ed| ed.zoom(1));
    act(ed, "zoom-out", |ed| ed.zoom(-1));
    act(ed, "zoom-reset", |ed| ed.zoom(0));
    act(ed, "fold", |ed| {
        let ed2 = ed.clone();
        with_doc(ed, move |d| {
            if !d.can_fold() {
                ed2.toast(crate::i18n::t("Einklappen braucht eine Sprache (Ansicht → Sprache); sehr große Dateien werden nicht eingeklappt"));
            } else if !d.fold_at(d.cursor_iter().line()) {
                ed2.toast(crate::i18n::t("Hier beginnt kein einklappbarer Block"));
            }
        })
    });
    act(ed, "unfold", |ed| {
        with_doc(ed, |d| {
            d.unfold_at(d.cursor_iter().line());
        })
    });
    act(ed, "fold-all", |ed| with_doc(ed, |d| d.fold_all()));
    act(ed, "unfold-all", |ed| with_doc(ed, |d| d.unfold_all()));
    for level in 1..=8u32 {
        let fold: &'static str = Box::leak(format!("fold-level-{level}").into_boxed_str());
        let unfold: &'static str = Box::leak(format!("unfold-level-{level}").into_boxed_str());
        act(ed, fold, move |ed| with_doc(ed, move |d| d.fold_level(level)));
        act(ed, unfold, move |ed| with_doc(ed, move |d| d.unfold_level(level)));
    }

    let tw = gio::SimpleAction::new_stateful(
        "tab-width",
        Some(glib::VariantTy::STRING),
        &ed.settings.borrow().tab_width.to_string().to_variant(),
    );
    let w = Rc::downgrade(ed);
    tw.connect_change_state(move |a, v| {
        let Some(ed) = w.upgrade() else { return };
        let Some(s) = v.and_then(|v| v.get::<String>()) else { return };
        a.set_state(&s.to_variant());
        if ed.updating_actions.get() {
            return;
        }
        if let Ok(n) = s.parse::<u32>() {
            ed.settings.borrow_mut().tab_width = n;
            ed.apply_settings_to_all();
        }
    });
    ed.actions.add_action(&tw);

    let enc = gio::SimpleAction::new_stateful("encoding", Some(glib::VariantTy::STRING), &"utf8".to_variant());
    let w = Rc::downgrade(ed);
    enc.connect_change_state(move |a, v| {
        let Some(ed) = w.upgrade() else { return };
        let Some(s) = v.and_then(|v| v.get::<String>()) else { return };
        a.set_state(&s.to_variant());
        if ed.updating_actions.get() {
            return;
        }
        if let (Some(d), Some(e)) = (ed.current(), Enc::from_id(&s)) {
            // issue #64: a greyed radio item still reaches this handler through
            // change_action_state – the document keeps its encoding
            if let Some(b) = d.edit_block() {
                ed.toast(b.de());
                ed.sync_doc_action_states();
                return;
            }
            // the chosen encoding is used when saving; UTF-16 gets a BOM
            let (enc, utf8_bom) = e.split();
            let bom = utf8_bom || matches!(enc, Enc::Utf16Le | Enc::Utf16Be);
            if d.encoding.get() != enc || d.bom.get() != bom {
                // issue #63: an undo back to the saved text keeps this change
                crate::savepoint::before_property_change(&d);
                d.encoding.set(enc);
                d.enc_guessed.set(false);
                if matches!(d.notice.get(), crate::document::Notice::Guessed | crate::document::Notice::GuessedUtf16) {
                    d.show_notice(crate::document::Notice::None, "");
                }
                if d.raw_bytes.get() && enc != Enc::Utf8 {
                    // issue #29: the invalid bytes have no place in another encoding
                    ed.toast(&crate::tr!(
                        "Achtung: Die ungültigen Bytes dieser Datei (U+EF80–U+EFFF) lassen sich in {} nicht speichern – Speichern fragt nach.",
                        enc.label()
                    ));
                }
                d.bom.set(bom);
                d.buffer.set_modified(true);
                crate::savepoint::after_property_change(&d);
            }
            ed.update_status();
        }
    });
    ed.actions.add_action(&enc);

    let reopen = gio::SimpleAction::new("reopen-encoding", Some(glib::VariantTy::STRING));
    let w = Rc::downgrade(ed);
    reopen.connect_activate(move |_, v| {
        let Some(ed) = w.upgrade() else { return };
        let Some(e) = v.and_then(|v| v.get::<String>()).and_then(|s| Enc::from_id(&s)) else { return };
        if let Some(d) = ed.current() {
            if d.file.borrow().is_none() {
                ed.show_error(crate::i18n::t("Neu laden nicht möglich"), crate::i18n::t("Nur gespeicherte Dateien können mit einer anderen Kodierung neu geladen werden."));
                return;
            }
            ed.reload(&d, Some(e));
        }
    });
    ed.actions.add_action(&reopen);

    let eol = gio::SimpleAction::new_stateful("eol", Some(glib::VariantTy::STRING), &"lf".to_variant());
    let w = Rc::downgrade(ed);
    eol.connect_change_state(move |a, v| {
        let Some(ed) = w.upgrade() else { return };
        let Some(s) = v.and_then(|v| v.get::<String>()) else { return };
        a.set_state(&s.to_variant());
        if ed.updating_actions.get() {
            return;
        }
        if let (Some(d), Some(e)) = (ed.current(), Eol::from_id(&s)) {
            ed.set_eol(&d, e);
        }
    });
    ed.actions.add_action(&eol);

    // ---- macro ------------------------------------------------------------------
    act(ed, "macro-record", |ed| {
        let recording = ed.recorder.borrow().is_recording();
        if recording {
            let n = ed.recorder.borrow_mut().stop();
            ed.st_macro.set_visible(false);
            // kept for the next start (current format version)
            let stored = crate::macro_rec::save(ed.recorder.borrow().steps());
            ed.settings.borrow_mut().last_macro = Some(stored);
            if !ed.screenshot_mode {
                ed.settings.borrow().save();
            }
            let key = crate::shortcuts::accels_for(ed.settings.borrow().shortcut_profile, "macro-play")
                .first()
                .and_then(|k| gtk::accelerator_parse(*k))
                .map(|(k, m)| gtk::accelerator_get_label(k, m).to_string())
                .unwrap_or_default();
            ed.toast(&crate::trn!(n, "Makro aufgenommen ({n} Schritt) – abspielen mit {key}", "Makro aufgenommen ({n} Schritte) – abspielen mit {key}"));
        } else if ed.recorder.borrow_mut().start() {
            ed.st_macro.set_visible(true);
            ed.toast(crate::i18n::t("Makro-Aufnahme läuft – beenden mit Strg+Umschalt+R"));
        }
    });
    act(ed, "macro-play", |ed| play_macro(ed));
    // round 18: saved macros, repeat, manage
    crate::macros::install(ed);

    // ---- dialogs -------------------------------------------------------------------
    act(ed, "preferences", |ed| crate::dialogs::preferences(ed));
    act(ed, "shortcuts", |ed| crate::shortcuts::shortcuts_dialog(ed));
    act(ed, "about", |ed| crate::dialogs::about(ed));
    act(ed, "mcp-info", |ed| crate::dialogs::mcp_info(ed));

    // ---- tabs ---------------------------------------------------------------------------
    act(ed, "close-left", |ed| close_side(ed, true));
    act(ed, "close-right", |ed| close_side(ed, false));
    act(ed, "close-unchanged", |ed| {
        // pinned tabs stay open
        for d in ed.docs_in_tab_order() {
            if !d.is_modified() && ed.page_for(&d).is_some_and(|p| !p.is_pinned()) {
                ed.close_doc(&d);
            }
        }
    });
    act(ed, "pin-tab", |ed| {
        let page = ed.menu_page.borrow_mut().take().or_else(|| ed.current_page());
        if let Some(p) = page {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].set_page_pinned(&p, !p.is_pinned());
            }
        }
    });
    act(ed, "reopen-closed", |ed| ed.reopen_closed_tab());
    act(ed, "print", |ed| crate::printing::print(ed));
    act(ed, "command-palette", |ed| crate::shortcuts::command_palette(ed));
    act(ed, "clone-view", |ed| {
        if let Some(d) = ed.current() {
            ed.toggle_clone_view(&d);
        }
    });
    // ---- two views ---------------------------------------------------------------
    act(ed, "move-to-other-view", |ed| ed.move_to_other_view());
    act(ed, "switch-view", |ed| ed.switch_view());
    act(ed, "tab-move-to-other-view", |ed| {
        if let Some(p) = ed.menu_page.borrow_mut().take() {
            if let Some(k) = ed.view_of_page(&p) {
                ed.tab_views()[k].set_selected_page(&p);
                ed.set_active_pane(k);
            }
        }
        ed.move_to_other_view();
    });
    act(ed, "tab-clone-view", |ed| {
        let page = ed.menu_page.borrow_mut().take();
        if let Some(d) = page.and_then(|p| ed.doc_for_page(&p)).or_else(|| ed.current()) {
            ed.toggle_clone_view(&d);
        }
    });
    let vertical = gio::SimpleAction::new_stateful("split-vertical", None, &ed.settings.borrow().split_vertical.to_variant());
    let w = Rc::downgrade(ed);
    vertical.connect_change_state(move |a, v| {
        let (Some(ed), Some(on)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
        a.set_state(&on.to_variant());
        ed.set_split_vertical(on);
        if !ed.screenshot_mode {
            ed.settings.borrow().save();
        }
    });
    ed.actions.add_action(&vertical);
    toggle(ed, "sync-vscroll", |s| s.sync_vscroll, |s, v| s.sync_vscroll = v);
    toggle(ed, "sync-hscroll", |s| s.sync_hscroll, |s, v| s.sync_hscroll = v);
    // marking (Ctrl+M) and search results
    for style in 1..=5usize {
        let name: &'static str = ["mark-1", "mark-2", "mark-3", "mark-4", "mark-5"][style - 1];
        act(ed, name, move |ed| {
            let ed2 = ed.clone();
            with_doc(ed, move |d| {
                let n = d.mark_all(style);
                ed2.toast(&crate::trn!(n, "{n} Stelle mit Stil {style} markiert", "{n} Stellen mit Stil {style} markiert"));
            })
        });
    }
    act(ed, "clear-marks", |ed| with_doc(ed, |d| d.clear_marks()));
    act(ed, "find-in-files", |ed| ed.find_in_files_dialog());
    // round 19: the folder sidebar as a workspace
    crate::workspace::install(ed);
    crate::tabmenu::install(ed);
    crate::docpanel::install(ed);
    act(ed, "style-configurator", crate::stylecfg::dialog);
    act(ed, "theme-import", crate::stylecfg::import_dialog);
    // round 18: named sessions (the automatic session stays as it is)
    act(ed, "session-load", crate::namedsession::load_dialog);
    act(ed, "session-save", crate::namedsession::save_dialog);
    // round 18: "In Dateien ersetzen" (always a preview first) and its undo
    act(ed, "replace-in-files", |ed| ed.files_dialog(true));
    act(ed, "replace-in-files-undo", crate::replaceui::undo_last);
    act(ed, "choose-language", |ed| choose_language(ed));

    // ---- Mehrfachauswahl, Spalteneditor ----------------------------------------------
    for (name, skip) in [("multi-next", false), ("multi-skip", true)] {
        act(ed, name, move |ed| {
            let (case, word) = { let s = ed.settings.borrow(); (s.multi_case, s.multi_word) };
            with_doc(ed, |d| {
                // recorded by the action wrapper (command_step)
                if !crate::multicursor::add_next(&d.active_view(), d, case, word, skip) {
                    ed.toast(crate::i18n::t("Kein weiteres Vorkommen"));
                }
            })
        });
    }
    act(ed, "multi-all", |ed| {
        let (case, word) = { let s = ed.settings.borrow(); (s.multi_case, s.multi_word) };
        with_doc(ed, |d| {
            let n = crate::multicursor::select_all(&d.active_view(), d, case, word);
            ed.toast(&crate::trn!(n, "{n} Vorkommen ausgewählt", "{n} Vorkommen ausgewählt"));
        })
    });
    act(ed, "column-editor", |ed| crate::dialogs::column_editor(ed));
    toggle(ed, "multi-case", |s| s.multi_case, |s, v| s.multi_case = v);
    toggle(ed, "multi-word", |s| s.multi_word, |s, v| s.multi_word = v);
    act(ed, "find-all-current", |ed| ed.find_all(false));
    act(ed, "find-all-docs", |ed| ed.find_all(true));
    act(ed, "result-next", |ed| ed.step_result(true));
    act(ed, "result-previous", |ed| ed.step_result(false));
    act(ed, "results-panel", |ed| ed.toggle_results_panel());
    let ext = gio::SimpleAction::new_stateful("search-extended", None, &false.to_variant());
    let w = Rc::downgrade(ed);
    ext.connect_change_state(move |a, v| {
        let (Some(ed), Some(on)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
        a.set_state(&on.to_variant());
        ed.search_extended.set(on);
        ed.apply_search_text();
        ed.update_search_info();
    });
    ed.actions.add_action(&ext);
    let dotall = gio::SimpleAction::new_stateful("search-dotall", None, &false.to_variant());
    let w = Rc::downgrade(ed);
    dotall.connect_change_state(move |a, v| {
        let (Some(ed), Some(on)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
        a.set_state(&on.to_variant());
        ed.search_dotall.set(on);
        ed.apply_search_text();
        ed.update_search_info();
    });
    ed.actions.add_action(&dotall);
    let insel = gio::SimpleAction::new_stateful("search-in-selection", None, &false.to_variant());
    let w = Rc::downgrade(ed);
    insel.connect_change_state(move |a, v| {
        let (Some(ed), Some(on)) = (w.upgrade(), v.and_then(|v| v.get::<bool>())) else { return };
        a.set_state(&on.to_variant());
        ed.search_in_selection.set(on);
        if on {
            ed.capture_search_selection();
        } else {
            ed.search_selection.borrow_mut().take();
        }
        // Paket F: the range stays visible; searching, counting and marking stay inside it
        ed.show_search_range();
        ed.update_search_info();
    });
    ed.actions.add_action(&insel);

    // ---- round 12: tools, marks, bookmarks, monitoring … ------------------------------
    crate::actions_extra::install(ed);
    crate::actions24::install(ed);
    crate::actions25::install(ed);
    crate::actions29::install(ed);
    // "Ausführen" (never macro steps, never MCP)
    crate::runui::install(ed);
    crate::agentui::install(ed);
    // "Vergleichen"
    crate::compareui::install(ed);

    // ---- keyboard shortcuts ----------------------------------------------------------
    crate::shortcuts::apply(ed);
    crate::menubar::install(ed);
}

/// "Sprache …" (palette, narrow status bar): a searchable list of all languages.
fn choose_language(ed: &Rc<Editor>) {
    if ed.st_language.is_visible() && ed.st_language.is_mapped() {
        ed.st_language.popup();
        return;
    }
    let lm = crate::udl::manager();
    let mut langs: Vec<(String, String)> = lm
        .language_ids()
        .iter()
        .filter_map(|id| lm.language(id))
        .filter(|l| !l.is_hidden())
        .map(|l| (l.name().to_string(), l.id().to_string()))
        .collect();
    langs.sort_by_key(|a| a.0.to_lowercase());
    langs.insert(0, (crate::i18n::t("Normaler Text").into(), "text".into()));
    let search = gtk::SearchEntry::builder().placeholder_text(crate::i18n::t("Sprache suchen")).build();
    let list = gtk::ListBox::builder().css_classes(["navigation-sidebar"]).build();
    for (name, id) in &langs {
        let row = gtk::ListBoxRow::new();
        row.set_widget_name(id);
        row.set_child(Some(&gtk::Label::builder().label(name.as_str()).xalign(0.0).build()));
        list.append(&row);
    }
    let s2 = search.clone();
    list.set_filter_func(move |row| {
        let q = s2.text().to_lowercase();
        q.is_empty() || row.child().and_downcast::<gtk::Label>().is_some_and(|l| l.label().to_lowercase().contains(&q))
    });
    let l2 = list.clone();
    search.connect_search_changed(move |_| l2.invalidate_filter());
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(6);
    content.set_margin_bottom(12);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&search);
    content.append(&scroll);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&adw::HeaderBar::new());
    tv.set_content(Some(&content));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Sprache")).content_width(360).content_height(480).child(&tv).build();
    let (w, d2) = (Rc::downgrade(ed), dialog.clone());
    list.connect_row_activated(move |_, row| {
        if let Some(ed) = w.upgrade() {
            ed.set_language(None, &row.widget_name());
        }
        d2.close();
    });
    dialog.present(Some(&ed.window));
    search.grab_focus();
}

/// Closes the tabs left or right of the tab the menu was opened for (or the current one).
fn close_side(ed: &Rc<Editor>, left: bool) {
    let page = ed.menu_page.borrow_mut().take().or_else(|| ed.current_page());
    let Some(page) = page else { return };
    let Some(k) = ed.view_of_page(&page) else { return };
    // the tabs of that view
    let tv = ed.tab_views()[k].clone();
    let pos = tv.page_position(&page);
    let pages: Vec<adw::TabPage> = (0..tv.n_pages()).map(|i| tv.nth_page(i)).collect();
    for (i, p) in pages.iter().enumerate() {
        let i = i as i32;
        if !p.is_pinned() && ((left && i < pos) || (!left && i > pos)) {
            tv.close_page(p);
        }
    }
}

pub(crate) fn copy_path(ed: &Rc<Editor>, d: &crate::document::Document) {
    if d.file.borrow().is_some() {
        crate::cliphist::copy_text(&ed.window, &d.location());
        ed.toast(crate::i18n::t("Dateipfad kopiert"));
    } else {
        ed.toast(crate::i18n::t("Dieses Dokument ist noch nicht gespeichert"));
    }
}

fn open_dialog(ed: &Rc<Editor>) {
    let dialog = gtk::FileDialog::builder().title(crate::i18n::t("Dateien öffnen")).modal(true).build();
    // Paket F: the folder after the preferences (current document / fixed / last used)
    if let Some(dir) = crate::prefs24::dialog_folder(ed) {
        dialog.set_initial_folder(Some(&dir));
    }
    let ed2 = ed.clone();
    dialog.open_multiple(Some(&ed.window), None::<&gio::Cancellable>, move |res| {
        if let Ok(list) = res {
            for i in 0..list.n_items() {
                if let Some(f) = list.item(i).and_downcast::<gio::File>() {
                    crate::prefs24::note_dialog_folder(&ed2, &f);
                    ed2.open_file(f, |_| {});
                }
            }
        }
    });
}

fn folder_dialog(ed: &Rc<Editor>) {
    let dialog = gtk::FileDialog::builder().title(crate::i18n::t("Ordner öffnen")).modal(true).build();
    let ed2 = ed.clone();
    dialog.select_folder(Some(&ed.window), None::<&gio::Cancellable>, move |res| {
        if let Ok(f) = res {
            ed2.set_folder(&f);
            ed2.split.set_show_sidebar(true);
            // only offered – never shared with an AI client automatically
            if let Some(p) = f.path() {
                ed2.offer_mcp_share(&p);
            }
        }
    });
}

fn play_macro(ed: &Rc<Editor>) {
    let steps = {
        let r = ed.recorder.borrow();
        if r.is_recording() {
            ed.toast(crate::i18n::t("Erst die Aufnahme beenden (Strg+Umschalt+R)"));
            return;
        }
        r.steps().to_vec()
    };
    if steps.is_empty() {
        ed.toast(crate::i18n::t("Kein Makro aufgenommen"));
        return;
    }
    play_steps(ed, &steps);
}

/// Plays macro steps on the current tab (also saved macros and repeated runs).
/// False: nothing was played (no tab, read-only, recording).
pub(crate) fn play_steps(ed: &Rc<Editor>, steps: &[crate::macro_rec::Step]) -> bool {
    if ed.recorder.borrow().is_recording() {
        ed.toast(crate::i18n::t("Erst die Aufnahme beenden (Strg+Umschalt+R)"));
        return false;
    }
    let Some(d) = ed.current() else { return false };
    if let Some(b) = d.edit_block() {
        ed.toast(b.de());
        return false;
    }
    // the view that had the focus (F8 stays where it is)
    let view = d.active_view();
    if !ed.recorder.borrow_mut().begin_play() {
        return false;
    }
    // the selection stays: like in Notepad++, line commands of the macro act on it.
    // Without undo/redo steps the playback is ONE undo step; with them every
    // step is its own, so an undo takes back exactly the step before it.
    if crate::macro_rec::plays_as_one_undo_step(steps) {
        let before = crate::multicursor::ranges(&view, &d);
        let _ = d.edit(Origin::Command, |_| {
            for s in steps {
                play_step(ed, &d, &view, s);
            }
        });
        // one undo takes the whole run back – and brings back the cursors of its start
        let after = crate::multicursor::ranges(&view, &d);
        crate::multicursor::record_undo(&d, before, after);
    } else {
        for s in steps {
            if matches!(&s.op, Op::Action { name } if name == "undo" || name == "redo") {
                play_step(ed, &d, &view, s);
            } else {
                let _ = d.edit(Origin::Command, |_| play_step(ed, &d, &view, s));
            }
        }
    }
    ed.recorder.borrow_mut().end_play();
    view.grab_focus();
    true
}

/// Puts the search bar into the recorded state (text and options).
pub(crate) fn set_search_state(ed: &Rc<Editor>, find: &str, regex: bool, case: bool, word: bool, extended: bool, dotall: bool) {
    let st = &ed.search_settings;
    st.set_regex_enabled(regex);
    st.set_case_sensitive(case);
    st.set_at_word_boundaries(word);
    if ed.search_extended.get() != extended {
        ed.actions.change_action_state("search-extended", &extended.to_variant());
    }
    if ed.search_dotall.get() != dotall {
        ed.actions.change_action_state("search-dotall", &dotall.to_variant());
    }
    // the delayed "search-changed" of this text must not search incrementally.
    // Issue #26: GTK's set_text deletes and inserts even the same text (two
    // "search-changed", the second searched and moved the selection to the next
    // match, so the next playback skipped one) – the same text stays untouched
    if ed.search_entry.text().as_str() != find {
        *ed.search_set_by_program.borrow_mut() = Some(find.to_string());
        ed.search_entry.set_text(find);
    }
    ed.apply_search_text();
}

fn play_step(ed: &Rc<Editor>, d: &Rc<crate::document::Document>, v: &sourceview5::View, step: &Step) {
    match &step.op {
        Op::Insert { text } => {
            if crate::textops::check_insertable(text).is_ok() {
                // recorded with "\n": the ending of this document
                d.buffer.insert_at_cursor(&crate::textio::with_eol(text, d.eol.get()))
            }
        }
        Op::Key { name, shift, ctrl } => {
            use gtk::MovementStep as M;
            let (shift, ctrl) = (*shift, *ctrl);
            match name.as_str() {
                "left" => v.emit_move_cursor(if ctrl { M::Words } else { M::VisualPositions }, -1, shift),
                "right" => v.emit_move_cursor(if ctrl { M::Words } else { M::VisualPositions }, 1, shift),
                "up" => v.emit_move_cursor(M::DisplayLines, -1, shift),
                "down" => v.emit_move_cursor(M::DisplayLines, 1, shift),
                "home" => v.emit_move_cursor(if ctrl { M::BufferEnds } else { M::DisplayLineEnds }, -1, shift),
                "end" => v.emit_move_cursor(if ctrl { M::BufferEnds } else { M::DisplayLineEnds }, 1, shift),
                "backspace" if ctrl => v.emit_delete_from_cursor(gtk::DeleteType::WordEnds, -1),
                "backspace" => v.emit_backspace(),
                "cut" => v.emit_cut_clipboard(),
                "copy" => v.emit_copy_clipboard(),
                "delete-selection" => {
                    d.buffer.delete_selection(true, true);
                }
                // overwrite mode: the next character goes (not the line end)
                "overwrite" => {
                    let mut s = d.cursor_iter();
                    if !s.ends_line() {
                        let mut e = s;
                        e.forward_cursor_position();
                        d.buffer.delete(&mut s, &mut e);
                    }
                }
                "indent" | "unindent" => {
                    let (mut s, mut e) = crate::selection::primary_iters(d);
                    if name == "indent" {
                        v.indent_lines(&mut s, &mut e);
                    } else {
                        v.unindent_lines(&mut s, &mut e);
                    }
                }
                "delete" => v.emit_delete_from_cursor(if ctrl { gtk::DeleteType::WordEnds } else { gtk::DeleteType::Chars }, 1),
                _ => {}
            }
        }
        Op::Action { name } => {
            // a stored macro can never start a program ("Ausführen")
            if crate::runner::is_run_action(name) || name.contains("browser") {
                eprintln!("kladde: macro step \"{name}\" skipped (Ausführen is never played)");
                return;
            }
            let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{name}"), None);
        }
        Op::Wrap { open, close } => textops::wrap_selection(d, *open, *close),
        Op::Complete { remove, text } => {
            if crate::textops::check_insertable(text).is_err() {
                return;
            }
            let mut e = d.cursor_iter();
            let mut s = e;
            s.backward_chars(*remove as i32);
            d.buffer.delete(&mut s, &mut e);
            d.buffer.insert_at_cursor(text);
        }
        Op::Replace { find, with, regex, case, word, extended, action, dotall } => {
            set_search_state(ed, find, *regex, *case, *word, *extended, *dotall);
            ed.replace_entry.set_text(with);
            match action.as_str() {
                "replace-one" => ed.replace_one(),
                "replace-all" => ed.replace_all(false),
                _ => ed.replace_all(true),
            }
        }
        Op::Find { find, regex, case, word, extended, forward, dotall } => {
            set_search_state(ed, find, *regex, *case, *word, *extended, *dotall);
            ed.find(*forward, false);
        }
        Op::Mark { .. } => {
            if let Some(q) = crate::markui::MarkQuery::from_op(&step.op) {
                let _ = crate::markui::mark_all(d, &q);
            }
        }
        // version 3: several cursors and column selection
        other => {
            crate::multicursor::play(ed, d, v, other);
        }
    }
}
