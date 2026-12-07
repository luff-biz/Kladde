// SPDX-License-Identifier: GPL-3.0-or-later
//! Status bar, search bar, folder sidebar, look (font, colours) and menus' state.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::macro_rec::Origin;
use crate::document::{Document, Eol};
use crate::editor::Editor;

/// Selections up to this size are counted right away.
const SMALL_SELECTION: i32 = 50_000;

/// Issue #59: a copy of the text of a big document for the worker threads of
/// the search bar – made once and kept while the text does not change
/// (searching again, counting and the place of the match use the same one).
fn snapshot(d: &Document) -> std::sync::Arc<String> {
    let key = (d.id, d.edits.get());
    if let Some(s) = SNAPSHOT.with(|s| s.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, t)| t.clone())) {
        return s;
    }
    let t = std::sync::Arc::new(d.text());
    SNAPSHOT.with(|s| *s.borrow_mut() = Some((key, t.clone())));
    t
}

thread_local! {
    static SNAPSHOT: std::cell::RefCell<Option<((u32, u64), std::sync::Arc<String>)>> = const { std::cell::RefCell::new(None) };
    /// issue #59: the newest search of a worker thread (older answers are dropped)
    static FIND_TOKEN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Issue #48: the last place of a match counted in the background (key, place)
    static POSITION: std::cell::RefCell<Option<(String, i32)>> = const { std::cell::RefCell::new(None) };
    /// … and the key being counted now
    static POSITION_PENDING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Issue #34: "Alle ersetzen" in `docs`, one after the other (a big document
/// with progress in the search bar and a message with "Abbrechen").
/// Issue #43: `range` – "In Auswahl" (char offsets in the one document).
fn replace_docs(
    ed: Rc<Editor>,
    mut docs: std::collections::VecDeque<Rc<Document>>,
    q: crate::searchcore::Query,
    r: String,
    wait: bool,
    total: usize,
    range: Option<(i32, i32)>,
) {
    let Some(d) = docs.pop_front() else {
        if range.is_some() {
            ed.toast(&crate::tr!("{n} Treffer in der Auswahl ersetzt", n = total));
            // the range's light background over the new text
            ed.show_search_range();
        } else {
            ed.toast(&crate::trn!(total, "{total} Treffer ersetzt", "{total} Treffer ersetzt"));
        }
        ed.update_search_info();
        return;
    };
    let big = !wait && d.buffer.char_count() >= crate::docreplace::BIG_TEXT;
    // issue #45: "Abbrechen" always in sight – the message comes first (high
    // priority: before, another message without time limit, like the update
    // notice, could keep it waiting), and a button in the search bar
    let toast = big.then(|| {
        let t = adw::Toast::builder()
            .title(glib::markup_escape_text(&crate::tr!("Ersetzen in „{}“ …", d.title())))
            .button_label(crate::i18n::t("_Abbrechen"))
            .timeout(0)
            .priority(adw::ToastPriority::High)
            .build();
        let dw = Rc::downgrade(&d);
        t.connect_button_clicked(move |_| {
            if let Some(d) = dw.upgrade() {
                crate::docreplace::cancel(&d);
            }
        });
        ed.toasts.add_toast(t.clone());
        ed.search_info.set_label(crate::i18n::t("Ersetzen …"));
        let b = gtk::Button::builder().label(crate::i18n::t("_Abbrechen")).use_underline(true).css_classes(["flat"]).build();
        b.set_widget_name("kladde-replace-cancel");
        let dw = Rc::downgrade(&d);
        b.connect_clicked(move |_| {
            if let Some(d) = dw.upgrade() {
                crate::docreplace::cancel(&d);
            }
        });
        if let Some(row) = ed.search_info.parent().and_downcast::<gtk::Box>() {
            row.insert_child_after(&b, Some(&ed.search_info));
        }
        (t, b)
    });
    let (e1, e2) = (Rc::downgrade(&ed), ed.clone());
    let d2 = d.clone();
    let (q2, r2) = (q.clone(), r.clone());
    crate::docreplace::replace_all_bg(
        &d,
        q,
        r,
        range,
        wait,
        move |done, all| {
            if let Some(ed) = e1.upgrade() {
                if ed.current().is_some_and(|c| Rc::ptr_eq(&c, &d2)) {
                    ed.search_info.set_label(&crate::tr!("Ersetzen … {} %", done * 100 / all.max(1)));
                }
            }
        },
        move |res| {
            if let Some((t, b)) = toast {
                t.dismiss();
                if let Some(row) = b.parent().and_downcast::<gtk::Box>() {
                    row.remove(&b);
                }
            }
            match res {
                Ok(n) => replace_docs(e2, docs, q2, r2, wait, total + n, range),
                Err(e) => {
                    if e == crate::docreplace::cancelled_text() {
                        e2.toast(&e);
                    } else {
                        e2.show_error(crate::i18n::t("Ersetzen fehlgeschlagen"), &e);
                    }
                    if range.is_some() {
                        e2.show_search_range();
                    }
                    e2.update_search_info();
                }
            }
        },
    );
}

impl Editor {
    // ----- status bar ------------------------------------------------------

    /// True when the selection is big enough to be counted later.
    pub fn big_selection(&self) -> bool {
        self.current()
            .and_then(|d| d.buffer.selection_bounds())
            .is_some_and(|(s, e)| e.offset() - s.offset() >= SMALL_SELECTION)
    }

    pub fn update_status(&self) {
        let Some(d) = self.current() else { return };
        // round 21: the .editorconfig rules of this tab
        match d.editorconfig.borrow().as_ref() {
            Some(p) => {
                self.st_ec.set_visible(true);
                self.st_ec.set_tooltip_text(Some(&crate::editorconfig_ui::describe(p)));
            }
            None => self.st_ec.set_visible(false),
        }
        // round 23: the file's own line ending differs from end_of_line: only a hint
        let differs = d.editorconfig.borrow().as_ref().and_then(|p| p.end_of_line).filter(|e| *e != d.eol.get() && d.buffer.line_count() > 1);
        match differs {
            Some(e) => {
                self.st_ec_eol_label.set_label(&format!(".editorconfig: {}", e.short().to_lowercase()));
                self.st_ec_eol.set_tooltip_text(Some(&crate::tr!(
                    "Die Datei hat {}-Zeilenenden, .editorconfig verlangt {}. Kladde++ ändert vorhandene Dateien nicht von sich aus; „Umwandeln“ stellt alle Zeilenenden um (ein Rückgängig-Schritt).",
                    d.eol.get().short(),
                    e.short()
                )));
                self.st_ec_eol.set_visible(true);
            }
            None => self.st_ec_eol.set_visible(false),
        }
        let b = &d.buffer;
        let it = crate::selection::cursor(&d);
        // visual column: tabs to the next stop, wide characters as two cells
        // (in very long lines only the characters are counted); see columns.rs
        let col = crate::columns::column_of(b.upcast_ref(), &it, d.view.tab_width().max(1));
        let mut text = crate::tr!("Zeile {}, Spalte {}", it.line() + 1, col + 1);
        if let Some((s, e)) = b.selection_bounds() {
            let n = e.offset() - s.offset();
            let lines = e.line() - s.line() + 1;
            text.push_str(&crate::tr!(
                "  ·  Auswahl: {chars} {in_lines}",
                chars = crate::trn!(n, "{} Zeichen", "{} Zeichen", n),
                in_lines = crate::trn!(lines, "in {} Zeile", "in {} Zeilen", lines)
            ));
        }
        self.st_position.set_label(&text);
        // word count: of a (not huge) selection right away; of the whole text from
        // the cache that is refreshed 0.3 s after changes – never on every cursor move
        let words = match b.selection_bounds() {
            Some((s, e)) if e.offset() - s.offset() < SMALL_SELECTION => Some(crate::lineops::word_count(&b.text(&s, &e, true))),
            // big selections are counted 0.3 s after the selection settles
            Some((s, e)) => match self.sel_word_cache.get() {
                Some((id, a, z, ed, n)) if id == d.id && a == s.offset() && z == e.offset() && ed == d.edits.get() => Some(n),
                _ => None,
            },
            None => match self.word_cache.get() {
                Some((id, n)) if id == d.id => Some(n),
                _ => {
                    self.schedule_word_count_now(&d);
                    None
                }
            },
        };
        let words = words.map(|n| crate::trn!(n, "  ·  {n} Wort", "  ·  {n} Wörter")).unwrap_or_default();
        self.st_counts.set_label(&crate::tr!(
            "{lines}  ·  {chars}{words}",
            lines = crate::trn!(b.line_count(), "{} Zeile", "{} Zeilen", b.line_count()),
            chars = crate::trn!(b.char_count(), "{} Zeichen", "{} Zeichen", b.char_count())
        ));
        self.st_language.set_label(&d.language_name());
        let enc = d.encoding.get().display(d.bom.get());
        if d.enc_guessed.get() {
            // no BOM and not UTF-8: Kladde++ guessed it
            self.st_encoding.set_label(&crate::tr!("{enc} (erkannt)"));
            self.st_encoding.set_tooltip_text(Some(&crate::tr!("Zeichenkodierung – {enc} wurde automatisch erkannt (keine BOM, kein UTF-8)")));
        } else {
            self.st_encoding.set_label(enc);
            self.st_encoding.set_tooltip_text(Some(crate::i18n::t("Zeichenkodierung")));
        }
        self.st_eol.set_label(d.eol.get().short());
        let src = d.indent_source.borrow().clone();
        self.st_indent.set_label(&if d.view.is_insert_spaces_instead_of_tabs() {
            crate::tr!("Leerzeichen: {}{}", d.view.tab_width(), crate::langsettings::source_label(&src))
        } else {
            crate::tr!("Tabbreite: {}{}", d.view.tab_width(), crate::langsettings::source_label(&src))
        });
        self.st_indent.set_tooltip_text(Some(&crate::langsettings::source_tooltip(&src)));
        self.st_mode.set_label(if d.view.overwrites() { crate::i18n::t("ÜB") } else { crate::i18n::t("EINF") });
        let s = self.settings.borrow();
        let base = font_size(&s.font);
        let pct = ((base + s.zoom as f64) / base * 100.0).round() as i32;
        self.st_zoom.set_label(&format!("{pct} %"));
    }

    pub fn fill_languages(&self) {
        let lm = crate::udl::manager();
        let mut langs: Vec<(String, String, String)> = lm
            .language_ids()
            .iter()
            .filter_map(|id| lm.language(id))
            .filter(|l| !l.is_hidden())
            .map(|l| (l.name().to_string(), l.id().to_string(), l.section().to_string()))
            .collect();
        langs.sort_by_key(|a| a.0.to_lowercase());
        langs.insert(0, (crate::i18n::t("Normaler Text").into(), String::new(), String::new()));
        for (name, id, section) in langs {
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(&format!("{name}\u{1}{id}"));
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let l = gtk::Label::builder().label(name.as_str()).xalign(0.0).hexpand(true).build();
            b.append(&l);
            if !section.is_empty() {
                b.append(&gtk::Label::builder().label(section.as_str()).css_classes(["dimmed", "caption"]).build());
            }
            row.set_child(Some(&b));
            self.language_list.append(&row);
        }
    }

    pub fn set_language(&self, doc: Option<&Document>, id_or_name: &str) -> bool {
        let lm = crate::udl::manager();
        let lower = id_or_name.to_lowercase();
        let lang = if lower.is_empty() || lower == "text" || lower == "plain" || lower == "normaler text" {
            None
        } else {
            let found = lm.language(&lower).or_else(|| {
                lm.language_ids()
                    .iter()
                    .filter_map(|id| lm.language(id))
                    .find(|l| l.name().to_lowercase() == lower)
            });
            if found.is_none() {
                return false;
            }
            found
        };
        let cur = self.current();
        let Some(doc) = doc.or(cur.as_deref()) else { return false };
        doc.set_language_checked(lang.as_ref());
        self.update_status();
        true
    }

    // ----- look ---------------------------------------------------------------

    pub fn apply_font(&self) {
        // a rectangle is measured in pixels: with another font size it would
        // cover other columns, so it ends (further cursors stay)
        for d in self.docs.borrow().iter() {
            for v in d.views() {
                if crate::multicursor::has_rect(&v) {
                    crate::multicursor::clear(&v);
                }
            }
        }
        let s = self.settings.borrow();
        let desc = gtk::pango::FontDescription::from_string(&s.font);
        let family = desc.family().map(|f| f.to_string()).unwrap_or_else(|| "Monospace".into());
        let size = (font_size(&s.font) + s.zoom as f64).max(4.0);
        let weight = match desc.weight() {
            gtk::pango::Weight::Bold | gtk::pango::Weight::Heavy | gtk::pango::Weight::Ultrabold => "bold",
            _ => "normal",
        };
        let css = format!(
            "textview.kladde-editor {{ font-family: \"{family}\"; font-size: {size}pt; font-weight: {weight}; }}"
        );
        self.font_css.load_from_string(&css);
    }

    pub fn zoom(&self, delta: i32) {
        {
            let mut s = self.settings.borrow_mut();
            s.zoom = if delta == 0 { 0 } else { (s.zoom + delta).clamp(-8, 40) };
        }
        self.apply_font();
        self.update_status();
    }

    pub fn apply_color_mode(&self) {
        let mode = self.settings.borrow().color_mode;
        adw::StyleManager::default().set_color_scheme(match mode {
            1 => adw::ColorScheme::ForceLight,
            2 => adw::ColorScheme::ForceDark,
            _ => adw::ColorScheme::Default,
        });
        self.apply_scheme();
    }

    pub fn apply_scheme(&self) {
        for d in self.docs.borrow().iter() {
            self.apply_scheme_to(d);
        }
    }

    pub fn apply_scheme_to(&self, doc: &Document) {
        let dark = adw::StyleManager::default().is_dark();
        let sm = sourceview5::StyleSchemeManager::default();
        // the chosen scheme (or Kladde++ Klassisch light/dark) – customised, if the
        // person adjusted it ("Farbschema anpassen", round 19)
        let base = crate::stylecfg::base_scheme(self);
        let id = crate::stylecfg::customised(self, &base).unwrap_or(base);
        // the colours of imported languages on top (round 20)
        let id = crate::udlui::scheme_with_udl(&id);
        let scheme = sm.scheme(&id).or_else(|| sm.scheme(if dark { "Adwaita-dark" } else { "Adwaita" }));
        doc.buffer.set_style_scheme(scheme.as_ref());
        crate::stylecfg::apply_kladde_colours(&doc.buffer);
        // Paket H: the bookmark mark's background from the scheme
        if let Some(c) = scheme.as_ref().and_then(|s| crate::stylecfg::style_colour(s, "kladde:bookmark", true)) {
            for v in doc.views() {
                if let Some(attrs) = sourceview5::prelude::ViewManualExt::mark_attributes(&v, "bookmark", 10) {
                    attrs.set_background(&gtk::gdk::RGBA::new(c.red(), c.green(), c.blue(), 0.18));
                }
            }
        }
    }

    // ----- search -------------------------------------------------------------

    pub fn show_search(&self, replace: bool) {
        if let Some(d) = self.current() {
            if let Some((s, e)) = d.buffer.selection_bounds() {
                if s.line() == e.line() {
                    let t = d.buffer.text(&s, &e, true);
                    self.search_entry.set_text(&t);
                }
            }
        }
        if replace {
            self.replace_box.set_visible(true);
        }
        self.search_revealer.set_reveal_child(true);
        self.search_entry.grab_focus();
        self.search_entry.select_region(0, -1);
    }

    pub fn hide_search(&self) {
        self.search_revealer.set_reveal_child(false);
    }

    /// Finds the next/previous match from the cursor. `incremental` may keep the current match.
    /// Hands the search field's text to the search (in "Erweitert" mode with \n, \t … resolved).
    pub fn apply_search_text(&self) {
        let t = self.search_entry.text().to_string();
        let t = if self.search_extended.get() && !self.search_settings.is_regex_enabled() {
            crate::searchcore::unescape_search(&t)
        } else {
            t
        };
        if t.contains('\0') {
            // GTK strings cannot hold the NUL character: the field shows the error
            self.search_settings.set_search_text(None);
            self.search_entry.add_css_class("error");
            self.search_entry.set_tooltip_text(Some(crate::i18n::t("\\0 (Nullzeichen) kann nicht gesucht werden")));
            self.search_info.set_label(crate::i18n::t("\\0 nicht möglich"));
            return;
        }
        self.search_entry.set_tooltip_text(None);
        // "." finds line breaks: the same PCRE2 option as in "Alle finden"
        let t = crate::searchcore::document_pattern(&t, self.search_settings.is_regex_enabled(), self.search_dotall.get());
        self.search_settings.set_search_text(if t.is_empty() { None } else { Some(t.as_str()) });
    }

    /// The search field asks for \0 (extended mode), which GTK can't search for.
    fn search_has_nul(&self) -> bool {
        self.search_extended.get()
            && !self.search_settings.is_regex_enabled()
            && crate::searchcore::unescape_extended(&self.search_entry.text()).contains('\0')
    }

    /// The replacement text; in "Erweitert" mode with \n, \t … resolved.
    fn replacement(&self) -> Result<String, String> {
        let r = self.replace_entry.text().to_string();
        let r = if self.search_extended.get() && !self.search_settings.is_regex_enabled() {
            crate::searchcore::unescape_search(&r)
        } else {
            r
        };
        // new line breaks in the replacement: the document's ending
        let r = match self.current() {
            Some(d) if r.contains(['\n', '\r']) => crate::textio::with_eol(&crate::textio::normalize_eol(&r), d.eol.get()),
            _ => r,
        };
        let r = match self.current() {
            Some(d) if self.search_settings.is_regex_enabled() => crate::searchcore::eol_escapes(&r, d.eol.get()),
            _ => r,
        };
        if r.contains('\0') {
            return Err(crate::i18n::t("Das Nullzeichen (\\0) kann nicht eingefügt werden.").into());
        }
        Ok(r)
    }

    pub fn find(&self, forward: bool, incremental: bool) -> bool {
        self.find_then(forward, incremental, None)
    }

    /// `find`; `then(found)` when the answer is there – at once, or (a big
    /// document, issue #59) when the worker thread has looked.
    pub fn find_then(&self, forward: bool, incremental: bool, then: Option<Box<dyn FnOnce(bool)>>) -> bool {
        let Some(d) = self.current() else {
            if let Some(f) = then {
                f(false);
            }
            return false;
        };
        // searching works with one cursor (like Notepad++): the others go
        crate::multicursor::clear(&d.active_view());
        if self.search_settings.search_text().is_none() {
            if !self.search_entry.text().is_empty() {
                self.apply_search_text();
            } else {
                self.show_search(false);
                if let Some(f) = then {
                    f(false);
                }
                return false;
            }
        }
        let (start, end) = crate::selection::primary_iters(&d);
        // round 20: with folded or hidden lines GtkSourceView's plain search skips
        // the invisible text – then the engine of "Alle finden" looks (like Notepad++)
        let hidden_text = !d.folds.borrow().is_empty() || !d.hidden_lines.borrow().is_empty();
        // issue #48: in a big document GtkSourceView's search looks through the
        // whole text first when the cursor is near its end (2.7 s for a regular
        // expression in 50 MB, the window held) – Kladde++'s engine looks from the cursor
        let big = d.buffer.char_count() >= crate::docreplace::BIG_TEXT;
        // Paket F: "In Auswahl" – only inside the remembered range (it stays while searching)
        let in_sel = self.search_range(&d);
        // Paket F: extra word characters and "nur ganze Wörter": Kladde++'s own engine
        let own_words = self.bar_query().whole_word && !crate::wordchars::extra().is_empty();
        let from = if forward { if incremental { start.offset() } else { end.offset() } } else { start.offset() };
        let wrap = self.search_settings.wraps_around();
        // issues #58, #59: a big document is searched by a worker thread in a copy
        // of the WHOLE text (kept while the text does not change) – the window
        // keeps answering in every direction, also when nothing is found, and
        // \A, ^ and look-behinds see the real text before the cursor. (#48 had
        // searched forward from the cursor's line only – \AZeile matched there –
        // and backward, the wrap and "not found" read the whole text in the
        // window thread: up to 270 ms at 50 MB.) While a macro plays it answers
        // at once.
        let playing = self.recorder.try_borrow().is_ok_and(|r| r.is_playing());
        if big && !playing {
            let token = FIND_TOKEN.with(|t| {
                t.set(t.get() + 1);
                t.get()
            });
            let (snap, gen, q) = (snapshot(&d), d.edits.get(), self.bar_query());
            // (searching: the place of the last match is no longer meant)
            self.search_info.set_label(crate::i18n::t("…"));
            let me = self.me.borrow().clone();
            let dw = Rc::downgrade(&d);
            glib::spawn_future_local(async move {
                let r = gio::spawn_blocking(move || match in_sel {
                    Some(range) => crate::docreplace::next_match_in(&snap, &q, from, forward, range),
                    None => crate::docreplace::next_match(&snap, &q, from, forward, wrap),
                })
                .await;
                let (Some(ed), Some(d)) = (me.upgrade(), dw.upgrade()) else { return };
                // (an answer that comes while "Alle ersetzen" changes the document is
                // dropped – selecting a match in the middle of it held the window
                // 0.3 s at 50 MB and moved the range of "In Auswahl")
                if FIND_TOKEN.with(|t| t.get()) != token || d.edits.get() != gen || d.replacing.get() || !ed.current().is_some_and(|c| Rc::ptr_eq(&c, &d)) {
                    return;
                }
                let found = match r {
                    Ok(Ok(Some((s, e)))) => {
                        ed.select_found(&d, s, e);
                        true
                    }
                    _ => false,
                };
                ed.update_search_info();
                if let Some(f) = then {
                    f(found);
                }
            });
            return true;
        }
        let res = if let Some(range) = in_sel {
            match crate::docreplace::next_match_in(&d.text(), &self.bar_query(), from, forward, range) {
                Ok(Some((s, e))) => Some((d.buffer.iter_at_offset(s), d.buffer.iter_at_offset(e), false)),
                _ => None,
            }
        } else if hidden_text || own_words || big {
            match crate::docreplace::next_match(&d.text(), &self.bar_query(), from, forward, wrap) {
                Ok(Some((s, e))) => Some((d.buffer.iter_at_offset(s), d.buffer.iter_at_offset(e), false)),
                _ => None,
            }
        } else if forward {
            d.search.forward(if incremental { &start } else { &end })
        } else {
            d.search.backward(&start)
        };
        let found = match res {
            Some((s, e, _wrapped)) => {
                self.select_found(&d, s.offset(), e.offset());
                true
            }
            None => false,
        };
        self.update_search_info();
        if let Some(f) = then {
            f(found);
        }
        found
    }

    /// A match of the search bar: selected and in sight.
    fn select_found(&self, d: &Rc<Document>, so: i32, eo: i32) {
        // a match inside folded text becomes visible first (offsets survive the unfolding)
        let (sl, el) = (d.buffer.iter_at_offset(so).line(), d.buffer.iter_at_offset(eo).line());
        d.unfold_containing(sl);
        d.unfold_containing(el);
        d.buffer.select_range(&d.buffer.iter_at_offset(so), &d.buffer.iter_at_offset(eo));
        d.active_view().scroll_to_mark(&d.buffer.get_insert(), 0.15, false, 0.0, 0.35);
    }

    /// Issue #34: the number of matches of the search bar in `d` – from the
    /// last count when the text and the search are the same, else None while a
    /// worker thread counts (the search bar is updated when it is done).
    fn background_count(&self, d: &Rc<Document>) -> Option<Result<usize, String>> {
        let q = self.bar_query();
        let key = format!("{}\u{1}{}\u{1}{:?}\u{1}{}\u{1}{}\u{1}{}", d.id, d.edits.get(), q.mode, q.case_sensitive, q.whole_word, q.dot_all) + "\u{1}" + &q.text;
        if let Some((k, r)) = self.search_count.borrow().as_ref() {
            if *k == key {
                return r.clone();
            }
        }
        *self.search_count.borrow_mut() = Some((key.clone(), None));
        // nothing is counted while a replacement changes the document; the count
        // starts when the text has rested for a moment (typing in 50 MB does not
        // copy the whole text after every key)
        if d.replacing.get() || d.bulk.get() {
            return None;
        }
        let me = self.me.borrow().clone();
        let dw = Rc::downgrade(d);
        let rest = if d.buffer.char_count() > 1_000_000 { 250 } else { 0 };
        glib::timeout_add_local_once(std::time::Duration::from_millis(rest), move || {
            let (Some(ed), Some(d)) = (me.upgrade(), dw.upgrade()) else { return };
            if !matches!(ed.search_count.borrow().as_ref(), Some((k, None)) if *k == key) || d.replacing.get() {
                return;
            }
            // (issue #59: the copy the search uses too)
            let text = snapshot(&d);
            let me = Rc::downgrade(&ed);
            glib::spawn_future_local(async move {
                let r = gio::spawn_blocking(move || crate::docreplace::count(&text, &q)).await.unwrap_or_else(|_| Err(crate::i18n::t("Interner Fehler beim Zählen").into()));
                let Some(ed) = me.upgrade() else { return };
                let current = matches!(ed.search_count.borrow().as_ref(), Some((k, _)) if *k == key);
                if current {
                    *ed.search_count.borrow_mut() = Some((key, Some(r)));
                    ed.update_search_info();
                }
            });
        });
        None
    }

    /// Issue #48: the place of the selected match among all of the search bar
    /// (big documents) – from the last count for the same text, search and
    /// selection, else -1 while a worker thread counts (then the search bar is
    /// updated).
    fn background_position(&self, d: &Rc<Document>, sel: (i32, i32)) -> i32 {
        let q = self.bar_query();
        let key = format!("{}\u{1}{}\u{1}{:?}\u{1}{}\u{1}{}\u{1}{}\u{1}{}\u{1}{}", d.id, d.edits.get(), q.mode, q.case_sensitive, q.whole_word, q.dot_all, sel.0, sel.1) + "\u{1}" + &q.text;
        let known = POSITION.with(|p| p.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, v)| *v));
        if let Some(v) = known {
            return v;
        }
        let pending = POSITION_PENDING.with(|p| p.borrow().as_deref() == Some(key.as_str()));
        if pending || d.replacing.get() || d.bulk.get() {
            return -1;
        }
        POSITION_PENDING.with(|p| *p.borrow_mut() = Some(key.clone()));
        let text = snapshot(d);
        let me = self.me.borrow().clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || crate::docreplace::match_position(&text, &q, sel)).await;
            let v = match r {
                Ok(Ok(n)) => n as i32,
                _ => 0,
            };
            let still = POSITION_PENDING.with(|p| p.borrow().as_deref() == Some(key.as_str()));
            if !still {
                return;
            }
            POSITION_PENDING.with(|p| *p.borrow_mut() = None);
            POSITION.with(|p| *p.borrow_mut() = Some((key, v)));
            if let Some(ed) = me.upgrade() {
                ed.update_search_info();
            }
        });
        -1
    }

    pub fn update_search_info(&self) {
        let Some(d) = self.current() else { return };
        if self.search_settings.search_text().is_none() {
            if self.search_has_nul() {
                // keep the error state set by apply_search_text
                return;
            }
            self.search_info.set_label("");
            self.search_entry.remove_css_class("error");
            return;
        }
        // PCRE2 gave up (match limit …) or the expression is invalid: say so
        if let Some(err) = d.search.regex_error() {
            let m = err.message();
            // issue #36: GLib says what kind of error it is – only a failed match
            // (PCRE2 gave up) is "Suche abgebrochen"; before, a message without the
            // word "compil" ("missing terminating ]") counted as one
            let text = if crate::searchcore::is_match_error(&err) {
                crate::searchcore::match_error_text(m)
            } else {
                crate::tr!("Ungültiger Ausdruck: {m}")
            };
            self.search_info.set_label(&text);
            self.search_info.set_tooltip_text(Some(m));
            self.search_entry.add_css_class("error");
            return;
        }
        self.search_info.set_tooltip_text(None);
        // Paket F: "In Auswahl" – counted inside the range
        if let Some(range) = self.search_range(&d) {
            let all = crate::docreplace::matches_in(&d.text(), &self.bar_query(), range).unwrap_or_default();
            let sel = d.buffer.selection_bounds().map(|(s, e)| (s.offset(), e.offset()));
            let pos = sel.and_then(|x| all.iter().position(|m| *m == x));
            if all.is_empty() {
                self.search_info.set_label(crate::i18n::t("Keine Treffer in der Auswahl"));
                self.search_entry.add_css_class("error");
            } else {
                self.search_entry.remove_css_class("error");
                let n = all.len();
                self.search_info.set_label(&match pos {
                    Some(p) => crate::tr!("{} von {n} in der Auswahl", p + 1),
                    None => crate::trn!(n, "{n} Treffer in der Auswahl", "{n} Treffer in der Auswahl"),
                });
            }
            return;
        }
        // issue #34: counted in a worker thread with the engine of "Alle ersetzen"
        // (GtkSourceView's own count took 45 s for 50 MB and the window waited)
        let count = match self.background_count(&d) {
            Some(Ok(n)) if n > crate::docreplace::MAX => {
                self.search_entry.remove_css_class("error");
                self.search_info.set_label(&crate::tr!("Mehr als {} Treffer", crate::docreplace::MAX));
                return;
            }
            Some(Ok(n)) => n as i32,
            Some(Err(e)) => {
                self.search_info.set_label(&e);
                self.search_entry.add_css_class("error");
                return;
            }
            None => {
                self.search_info.set_label(crate::i18n::t("…"));
                return;
            }
        };
        if count == 0 {
            self.search_info.set_label(crate::i18n::t("Keine Treffer"));
            self.search_entry.add_css_class("error");
            return;
        }
        self.search_entry.remove_css_class("error");
        let pos = if d.buffer.char_count() >= crate::docreplace::BIG_TEXT {
            // issue #48: counted in a worker thread
            d.buffer.selection_bounds().map(|(s, e)| self.background_position(&d, (s.offset(), e.offset()))).unwrap_or(-1)
        } else {
            d.buffer.selection_bounds().map(|(s, e)| d.search.occurrence_position(&s, &e)).unwrap_or(-1)
        };
        if pos > 0 {
            self.search_info.set_label(&crate::tr!("{pos} von {count}"));
        } else {
            self.search_info.set_label(&crate::trn!(count, "{} Treffer", "{} Treffer", count));
        }
    }

    pub fn replace_one(&self) {
        let Some(d) = self.current() else { return };
        if let Some(b) = d.edit_block() {
            self.toast(b.de());
            return;
        }
        if let Some((s, e)) = crate::selection::selected_iters(&d) {
            if let Err(e) = self.replacement() {
                self.show_error(crate::i18n::t("Ersetzen nicht möglich"), &e);
                return;
            }
            // issue #33: the engine of "Alle ersetzen" ($1, $&, ${name} like Notepad++) –
            // GtkSourceView's own replace knew only \1 and put "$1" in literally
            let (so, eo) = (s.offset(), e.offset());
            match crate::docreplace::replacement_for_match(&d.text(), &self.bar_query(), &self.replace_entry.text(), d.eol.get(), (so, eo)) {
                Ok(Some(new)) => {
                    let n = new.chars().count() as i32;
                    let res = d.edit(Origin::Command, |buf| {
                        let (mut a, mut b) = (buf.iter_at_offset(so), buf.iter_at_offset(eo));
                        buf.delete(&mut a, &mut b);
                        buf.insert(&mut a, &new);
                    });
                    match res {
                        Ok(()) => d.buffer.place_cursor(&d.buffer.iter_at_offset(so + n)),
                        Err(b) => self.toast(b.de()),
                    }
                }
                // the selection is no match: only the next one is found
                Ok(None) => {}
                Err(err) => {
                    self.show_error(crate::i18n::t("Ersetzen fehlgeschlagen"), &err);
                    return;
                }
            }
        }
        self.find(true, false);
    }

    /// Round 20: the engine of "In Dateien ersetzen" (`docreplace`) – the same
    /// result for CRLF files, "\n", "$" and $1 in every place.
    pub fn replace_all(&self, all_docs: bool) {
        if let Err(e) = self.replacement() {
            self.show_error(crate::i18n::t("Ersetzen nicht möglich"), &e);
            return;
        }
        if self.search_settings.search_text().is_none() {
            return;
        }
        let q = self.bar_query();
        let r = self.replace_entry.text().to_string();
        // "In Auswahl": only between the marks set when the option was switched on
        // issue #43: the same way as the whole document (#34) – in a big document in
        // the background with progress and "Abbrechen"; before it ran on the main loop
        if !all_docs && self.search_in_selection.get() {
            if let Some(d) = self.current() {
                if let Some((s, e)) = self.selection_range_for(&d) {
                    let range = (d.buffer.iter_at_mark(&s).offset(), d.buffer.iter_at_mark(&e).offset());
                    if let Some(ed) = self.me.borrow().upgrade() {
                        let wait = self.recorder.borrow().is_playing();
                        replace_docs(ed, std::iter::once(d).collect(), q, r, wait, 0, Some(range));
                    }
                    return;
                }
            }
        }
        let docs: std::collections::VecDeque<Rc<Document>> =
            if all_docs { self.docs.borrow().iter().filter(|d| d.can_edit()).cloned().collect() } else { self.current().into_iter().collect() };
        if let Some(ed) = self.me.borrow().upgrade() {
            // (macro playback waits for the result: big documents too)
            let wait = self.recorder.borrow().is_playing();
            replace_docs(ed, docs, q, r, wait, 0, None);
        }
    }

    // ----- folder sidebar ---------------------------------------------------------

    /// "Ordner öffnen": the folder becomes a root of the workspace (round 19).
    pub fn set_folder(self: &Rc<Self>, folder: &gio::File) {
        if let Some(p) = folder.path() {
            crate::workspace::add_root(self, &p);
        }
    }

    // ----- recent files menu --------------------------------------------------------

    pub fn update_recent_menu(&self) {
        self.recent_menu.remove_all();
        let recent = self.settings.borrow().recent.clone();
        let files = gio::Menu::new();
        // shown without checking the disk (a dead mount must not block the menu)
        // Paket F: as many as set (0–30), names or full paths
        let (max, full) = (self.settings.borrow().recent_max as usize, self.settings.borrow().recent_full_path);
        for p in recent.iter().take(max) {
            let label = crate::prefs24::recent_label(p, full);
            let item = gio::MenuItem::new(Some(&label), None);
            item.set_action_and_target_value(Some("win.open-recent"), Some(&p.to_variant()));
            files.append_item(&item);
        }
        if files.n_items() == 0 {
            files.append(Some(crate::i18n::t("Keine zuletzt geöffneten Dateien")), Some("win.nothing"));
        }
        self.recent_menu.append_section(Some(crate::i18n::t("Zuletzt geöffnet")), &files);
        let more = gio::Menu::new();
        more.append(Some(crate::i18n::t("Ordner öffnen …")), Some("win.open-folder"));
        more.append(Some(crate::i18n::t("Liste leeren")), Some("win.clear-recent"));
        self.recent_menu.append_section(None, &more);
    }

    // ----- action states ----------------------------------------------------------------

    pub fn sync_toggle_states(&self) {
        self.updating_actions.set(true);
        let s = self.settings.borrow().clone();
        for (name, v) in [
            ("wrap", s.wrap),
            ("show-whitespace", s.show_whitespace),
            ("line-numbers", s.show_line_numbers),
            ("change-history", s.show_change_history),
            ("bookmark-margin", s.show_bookmark_margin),
            ("highlight-line", s.highlight_line),
            ("show-margin", s.show_margin),
            ("show-map", s.show_map),
            ("insert-spaces", s.insert_spaces),
            ("indent-guides", s.show_indent_guides),
            ("show-eol", s.show_eol),
            ("wrap-symbol", s.show_wrap_symbol),
            ("show-nonprint", s.show_nonprint),
            ("auto-close-tags", s.auto_close_tags),
            ("tag-match", s.tag_match),
        ] {
            if let Some(a) = self.actions.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                a.set_state(&v.to_variant());
            }
        }
        if let Some(a) = self.actions.lookup_action("tab-width").and_downcast::<gio::SimpleAction>() {
            a.set_state(&s.tab_width.to_string().to_variant());
        }
        self.updating_actions.set(false);
    }

    pub fn sync_doc_action_states(&self) {
        let Some(d) = self.current() else { return };
        self.updating_actions.set(true);
        if let Some(a) = self.actions.lookup_action("encoding").and_downcast::<gio::SimpleAction>() {
            a.set_state(&d.encoding.get().menu_id(d.bom.get()).to_variant());
        }
        if let Some(a) = self.actions.lookup_action("eol").and_downcast::<gio::SimpleAction>() {
            a.set_state(&d.eol.get().id().to_variant());
        }
        crate::actions_extra::sync_states(self);
        self.updating_actions.set(false);
    }

    /// The EOL command: ALL line endings become `eol` (also mixed ones).
    pub fn set_eol(&self, doc: &Document, eol: Eol) {
        // issue #64: a document that may not be changed (a job or a big undo runs,
        // read only …) keeps its line ending – before, only the setting changed
        // and the document counted as changed without a conversion
        if let Some(b) = doc.edit_block() {
            self.toast(b.de());
            self.sync_doc_action_states();
            return;
        }
        // issue #61: a big document in the background (a message with "Abbrechen")
        if doc.buffer.char_count() >= crate::docreplace::BIG_TEXT && doc.can_edit() && !self.recorder.try_borrow().is_ok_and(|r| r.is_playing()) && !crate::textops::sync_only() {
            if let Some(d) = self.docs.borrow().iter().find(|d| d.id == doc.id).cloned() {
                self.set_eol_bg(&d, eol);
                return;
            }
        }
        let changed = doc.can_edit() && doc.convert_line_endings(eol);
        if doc.eol.get() != eol || changed {
            if !changed {
                // issue #63: only the setting (a text without line breaks) – an
                // undo back to the saved text keeps it
                crate::savepoint::before_property_change(doc);
            }
            doc.eol.set(eol);
            doc.buffer.set_modified(true);
            if !changed {
                crate::savepoint::after_property_change(doc);
            }
            if doc.notice.get() == crate::document::Notice::MixedEol {
                doc.show_notice(crate::document::Notice::None, "");
            }
        }
        self.update_status();
    }
}

impl Editor {
    /// Issue #61: "Zeilenende umwandeln" of a big document in the background.
    fn set_eol_bg(&self, d: &Rc<Document>, eol: Eol) {
        let t = adw::Toast::builder()
            .title(glib::markup_escape_text(&crate::tr!("Zeilenenden in „{}“ werden umgewandelt …", d.title())))
            .button_label(crate::i18n::t("_Abbrechen"))
            .timeout(0)
            .priority(adw::ToastPriority::High)
            .build();
        let dw = Rc::downgrade(d);
        t.connect_button_clicked(move |_| {
            if let Some(d) = dw.upgrade() {
                crate::docreplace::cancel(&d);
            }
        });
        self.toasts.add_toast(t.clone());
        let me = self.me.borrow().clone();
        let dw = Rc::downgrade(d);
        crate::docreplace::convert_eol_bg(d, eol, |_, _| {}, move |r| {
            t.dismiss();
            let (Some(ed), Some(d)) = (me.upgrade(), dw.upgrade()) else { return };
            match r {
                Ok(_) => {
                    crate::savepoint::before_property_change(&d);
                    d.eol.set(eol);
                    d.buffer.set_modified(true);
                    if d.notice.get() == crate::document::Notice::MixedEol {
                        d.show_notice(crate::document::Notice::None, "");
                    }
                }
                Err(e) if e == crate::docreplace::cancelled_text() => ed.toast(&e),
                Err(e) => ed.show_error(crate::i18n::t("Umwandeln fehlgeschlagen"), &e),
            }
            ed.update_status();
        });
    }
}

/// Makes the built-in code colour schemes ("Klassisch" light/dark) known to GtkSourceView.
pub fn install_style_schemes() {
    // write-path(own): Kladde++'s style schemes in its data folder
    // write-check(cache): the built-in schemes (the same bytes for every Kladde++)
    const SCHEMES: &[(&str, &str)] = &[
        ("kladde-classic.xml", include_str!("../data/styles/kladde-classic.xml")),
        ("kladde-classic-dark.xml", include_str!("../data/styles/kladde-classic-dark.xml")),
    ];
    let dir = glib::user_cache_dir().join("kladde").join("styles");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, xml) in SCHEMES {
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(*xml) {
            let _ = crate::textio::atomic_write(&path, xml.as_bytes());
        }
    }
    let sm = sourceview5::StyleSchemeManager::default();
    sm.append_search_path(&dir.to_string_lossy());
    // schemes of the person (customised, imported – round 19)
    crate::stylecfg::install_user_dir();
    // additional themes shipped with Kladde++ (Notepad++ / nppThemes)
    if let Some(extra) = crate::npp_themes::install_bundled() {
        sm.append_search_path(&extra.to_string_lossy());
    }
    sm.force_rescan();
}

pub fn font_size(font: &str) -> f64 {
    let desc = gtk::pango::FontDescription::from_string(font);
    let s = desc.size() as f64 / gtk::pango::SCALE as f64;
    if s <= 0.0 {
        11.0
    } else {
        s
    }
}


/// Replaces the matches of the document's search between two marks (one undo step).
impl Editor {
    /// Remembers the current selection for "In Auswahl" (as marks that move with edits).
    pub fn capture_search_selection(&self) {
        let Some(d) = self.current() else { return };
        let Some((s, e)) = d.buffer.selection_bounds() else {
            self.toast(crate::i18n::t("Für „In Auswahl“ zuerst Text markieren"));
            return;
        };
        let sm = d.buffer.create_mark(None, &s, true);
        let em = d.buffer.create_mark(None, &e, false);
        *self.search_selection.borrow_mut() = Some((d.id, sm, em));
    }

    /// Paket F: the "In Auswahl" range of `d` as char offsets (None: whole document).
    pub fn search_range(&self, d: &Document) -> Option<(i32, i32)> {
        if !self.search_in_selection.get() {
            return None;
        }
        self.selection_range_for(d).map(|(s, e)| (d.buffer.iter_at_mark(&s).offset(), d.buffer.iter_at_mark(&e).offset()))
    }

    /// Paket F: shows the "In Auswahl" range (a light background) and limits marking to it.
    pub fn show_search_range(&self) {
        for d in self.docs.borrow().iter() {
            let buf = &d.buffer;
            let table = buf.tag_table();
            let tag = table.lookup("kladde-search-range").unwrap_or_else(|| {
                let t = gtk::TextTag::builder().name("kladde-search-range").background_rgba(&gtk::gdk::RGBA::new(0.5, 0.5, 0.5, 0.14)).build();
                table.add(&t);
                t
            });
            let (s, e) = buf.bounds();
            buf.remove_tag(&tag, &s, &e);
        }
        let sel = self.search_selection.borrow().clone();
        match sel.filter(|_| self.search_in_selection.get()) {
            Some((id, s, e)) => {
                if let Some(d) = self.docs.borrow().iter().find(|d| d.id == id) {
                    if let Some(t) = d.buffer.tag_table().lookup("kladde-search-range") {
                        d.buffer.apply_tag(&t, &d.buffer.iter_at_mark(&s), &d.buffer.iter_at_mark(&e));
                    }
                }
                crate::marks::set_mark_range(Some((id, s, e)));
            }
            None => crate::marks::set_mark_range(None),
        }
    }

    fn selection_range_for(&self, d: &Document) -> Option<(gtk::TextMark, gtk::TextMark)> {
        match &*self.search_selection.borrow() {
            Some((id, s, e)) if *id == d.id && !s.is_deleted() && !e.is_deleted() => Some((s.clone(), e.clone())),
            _ => None,
        }
    }
}

impl Editor {
    /// Recounts the words of the current document 0.3 s after the last change.
    pub fn schedule_word_count(self: &std::rc::Rc<Self>) {
        if let Some(id) = self.word_timer.borrow_mut().take() {
            id.remove();
        }
        let ed = std::rc::Rc::downgrade(self);
        *self.word_timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            if let Some(ed) = ed.upgrade() {
                ed.word_timer.borrow_mut().take();
                if let Some(d) = ed.current() {
                    ed.count_words(&d);
                    ed.update_status();
                }
            }
        }));
    }

    fn schedule_word_count_now(&self, d: &Document) {
        // first time for this document: count once (no timer needed for small texts)
        if d.buffer.char_count() < 200_000 {
            self.count_words(d);
        }
    }

    fn count_words(&self, d: &Document) {
        if let Some((s, e)) = d.buffer.selection_bounds() {
            let n = e.offset() - s.offset();
            if (SMALL_SELECTION..10_000_000).contains(&n) {
                let words = crate::lineops::word_count(&d.buffer.text(&s, &e, true));
                self.sel_word_cache.set(Some((d.id, s.offset(), e.offset(), d.edits.get(), words)));
            }
            return;
        }
        if d.buffer.char_count() < 4_000_000 {
            self.word_cache.set(Some((d.id, crate::lineops::word_count(&d.text()))));
        }
    }
}
