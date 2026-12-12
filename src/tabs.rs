// SPDX-License-Identifier: GPL-3.0-or-later
//! Documents in tabs: create, open, save, close, session restore.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib};
use sourceview5::prelude::*;

use crate::document::Document;
use crate::editor::Editor;
use crate::macro_rec::{Origin, Step};

impl Editor {
    pub fn add_document(self: &Rc<Self>, doc: Document) -> Rc<Document> {
        let doc = Rc::new(doc);
        // issue #29: placeholders of invalid bytes only from the file itself
        let (we, wd) = (Rc::downgrade(self), Rc::downgrade(&doc));
        crate::rawbytes::attach(&doc, move |n| {
            if let (Some(ed), Some(_d)) = (we.upgrade(), wd.upgrade()) {
                ed.toast(&crate::trn!(
                    n,
                    "{n} Zeichen aus U+EF80–U+EFFF wurde durch � ersetzt – in diesem Dokument stehen diese Zeichen für ungültige Bytes der Datei.",
                    "{n} Zeichen aus U+EF80–U+EFFF wurden durch � ersetzt – in diesem Dokument stehen diese Zeichen für ungültige Bytes der Datei."
                ));
            }
        });
        // issue #43: undo/redo of bulk steps quietly, whichever way they come
        crate::docreplace::attach_undo(&doc);
        // issue #60: "geändert" follows the save point (GTK's history forgets it)
        crate::savepoint::attach(&doc);
        crate::folding::attach_fold_margin(&doc);
        let (numbers, _) = crate::folding::attach_gutter(&doc, &doc.view, true);
        *doc.line_numbers.borrow_mut() = Some(numbers);
        crate::changehist::attach(&doc);
        crate::hidelines::attach_guard(&doc);
        crate::editorconfig_ui::attach_eol_follow(&doc);
        crate::marks::attach_smart_highlight(&doc);
        // Paket F: links, word characters, several edge lines
        crate::links::attach(self, &doc);
        crate::links::attach_view(self, &doc.view);
        // Paket G: tags, spelling menu, the function list follows the cursor
        crate::tags::attach(self, &doc);
        // round 27: direction characters that come in later (paste, typing,
        // replacing, MCP …) bring the warning too – counted once afterwards
        {
            let wd = Rc::downgrade(&doc);
            let waiting = Rc::new(std::cell::Cell::new(false));
            doc.buffer.connect_insert_text(move |_, _, text| {
                // (round 30: every direction character starts with the byte 0xE2 –
                // a 5 MB insert is not looked at character by character)
                if waiting.get() || !text.as_bytes().contains(&0xE2) || !text.chars().any(crate::document::is_bidi_override) {
                    return;
                }
                waiting.set(true);
                let (wd, w2) = (wd.clone(), waiting.clone());
                glib::idle_add_local_once(move || {
                    w2.set(false);
                    if let Some(d) = wd.upgrade() {
                        d.warn_bidi(&d.text());
                    }
                });
            });
        }
        crate::spelling::attach_view(&doc, &doc.view);
        self.attach_function_follow(&doc);
        crate::wordchars::attach_view(&doc.view);
        self.configure_view(&doc);
        self.docs.borrow_mut().push(doc.clone());
        // new tabs open in the active view (like Notepad++)
        let tv = if self.active_pane.get() == 1 && self.tab_view2.n_pages() > 0 { self.tab_view2.clone() } else { self.tab_view.clone() };
        let page = tv.append(&doc.root);
        page.set_title(&doc.title());
        page.set_live_thumbnail(false);

        let ed = Rc::downgrade(self);
        let dw = Rc::downgrade(&doc);
        let id = doc.id;
        doc.buffer.connect_changed(move |_| {
            // round 27: the emergency copy (cheap: only notes the time)
            crate::rescue::changed(id);
            if dw.upgrade().is_some_and(|d| d.bulk.get()) {
                return; // once at the end of the bulk edit (below)
            }
            if let Some(ed) = ed.upgrade() {
                ed.schedule_session_save();
                ed.schedule_function_list();
                ed.schedule_word_count();
            }
        });
        let ed = Rc::downgrade(self);
        doc.after_bulk.borrow_mut().push(Box::new(move || {
            if let Some(ed) = ed.upgrade() {
                ed.schedule_session_save();
                ed.schedule_function_list();
                ed.schedule_word_count();
            }
        }));
        for prop in ["can-undo", "can-redo"] {
            let ed = Rc::downgrade(self);
            doc.buffer.connect_notify_local(Some(prop), move |_, _| {
                if let Some(ed) = ed.upgrade() {
                    ed.update_action_states();
                }
            });
        }
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(&doc);
        doc.buffer.connect_modified_changed(move |_| {
            if let (Some(ed), Some(d)) = (ed.upgrade(), d.upgrade()) {
                ed.update_tab(&d);
                ed.update_action_states();
            }
        });
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(&doc);
        doc.buffer.connect_cursor_position_notify(move |_| {
            // issue #34: GTK says this after every single change – a bulk step
            // updates the status bar once at its end (below)
            if d.upgrade().is_some_and(|d| d.bulk.get()) {
                return;
            }
            if let Some(ed) = ed.upgrade() {
                ed.update_status();
            }
            // the current line number is drawn in bold
            if let Some(d) = d.upgrade() {
                for n in [d.line_numbers.borrow().clone(), d.clone_numbers.borrow().clone()].into_iter().flatten() {
                    n.queue_draw();
                }
            }
        });
        let ed = Rc::downgrade(self);
        doc.buffer.connect_mark_set(move |_, _, mark| {
            if mark.name().as_deref() == Some("selection_bound") {
                if let Some(ed) = ed.upgrade() {
                    ed.update_status();
                    if ed.big_selection() {
                        ed.schedule_word_count();
                    }
                }
            }
        });
        let ed = Rc::downgrade(self);
        let dl = Rc::downgrade(&doc);
        doc.buffer.connect_language_notify(move |_| {
            if let Some(ed) = ed.upgrade() {
                // the language's own settings (round 19)
                if let Some(d) = dl.upgrade() {
                    ed.configure_view(&d);
                }
                ed.update_status();
            }
        });
        let (ed2, d2) = (Rc::downgrade(self), Rc::downgrade(&doc));
        doc.after_bulk.borrow_mut().push(Box::new(move || {
            if let Some(ed) = ed2.upgrade() {
                ed.update_status();
            }
            if let Some(d) = d2.upgrade() {
                for n in [d.line_numbers.borrow().clone(), d.clone_numbers.borrow().clone()].into_iter().flatten() {
                    n.queue_draw();
                }
            }
        }));
        let ed = Rc::downgrade(self);
        doc.view.connect_overwrite_notify(move |_| {
            if let Some(ed) = ed.upgrade() {
                ed.update_status();
            }
        });
        let ed = Rc::downgrade(self);
        doc.search.connect_occurrences_count_notify(move |_| {
            if let Some(ed) = ed.upgrade() {
                ed.update_search_info();
            }
        });

        // gutter click: unfold a folded block, otherwise toggle a bookmark
        let d = Rc::downgrade(&doc);
        doc.view.connect_line_mark_activated(move |_, iter, button, _, n| {
            if button != 1 || n != 1 {
                return;
            }
            let Some(d) = d.upgrade() else { return };
            let line = iter.line();
            d.toggle_bookmark(line);
        });

        // macro recording: every buffer change goes to the recorder with its
        // origin (changes by Kladde++ itself – loading, MCP, commands – carry one)
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(&doc);
        doc.buffer.connect_insert_text(move |buf, iter, text| {
            // the text holds every line's own ending; NEW line breaks – typed,
            // pasted, from MCP – get the document's ending ("\r\n" in a CRLF file).
            // Kladde++'s own commands, undo/redo and loading insert exactly what they mean.
            // (round 30: the cheap questions first – a sort result of 5 MB is not scanned)
            if let Some(d) = d.upgrade().filter(|d| !d.raw_insert.get() && matches!(d.edit_origin.get(), None | Some(crate::macro_rec::Origin::Program))) {
                if text.contains(['\n', '\r']) {
                    // issue #55: the ending after an undo that is still being looked for
                    crate::editorconfig_ui::settle_eol_now(&d);
                    let want = crate::textio::with_eol(&crate::textio::normalize_eol(text), d.eol.get());
                    if want != text {
                        buf.stop_signal_emission_by_name("insert-text");
                        buf.insert(iter, &want);
                        return;
                    }
                }
            }
            if let (Some(ed), Some(d)) = (ed.upgrade(), d.upgrade()) {
                // several cursors / a rectangle: text from an input method or a
                // dead key (or a middle-click paste) doesn't go in at the main
                // cursor only – it is stopped here and inserted at every cursor
                if d.edit_origin.get().is_none() && !d.bulk.get() && !ed.recorder.borrow().is_playing() {
                    // the view whose own input method commits right now (the
                    // commit signal is the source of truth – with or without a
                    // key press, e.g. Wayland text input composing "´ + e")
                    let committing = d.views().into_iter().find(|v| crate::multicursor::in_commit_of(v));
                    let view = committing.clone().unwrap_or_else(|| d.active_view());
                    // any other foreign change (completion, GtkSourceView's own
                    // commands, a middle-click paste …) ends the extra cursors and
                    // goes in normally – only the input method's commit is spread
                    if crate::multicursor::is_multi(&view) && committing.is_none() {
                        crate::multicursor::clear(&view);
                    }
                    if crate::multicursor::is_multi(&view) {
                        crate::multicursor::commit_deferred();
                        buf.stop_signal_emission_by_name("insert-text");
                        let (w, dw, wv, t) = (Rc::downgrade(&ed), Rc::downgrade(&d), view.downgrade(), text.to_string());
                        glib::idle_add_local_full(glib::Priority::HIGH, move || {
                            if let (Some(ed), Some(d), Some(view)) = (w.upgrade(), dw.upgrade(), wv.upgrade()) {
                                crate::multicursor::commit_from_input(&ed, &view, &d, &t);
                            } else {
                                crate::multicursor::ime_done();
                            }
                            glib::ControlFlow::Break
                        });
                        return;
                    }
                }
                // recorded with "\n" (played back in the ending of the document it plays in);
                // changes with an origin are never recorded (no copy of their text)
                if d.edit_origin.get().is_none() {
                    ed.recorder.borrow_mut().inserted(&crate::textio::normalize_eol(text), None);
                }
            }
        });
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(&doc);
        doc.buffer.connect_delete_range(move |buf, s, e| {
            if let (Some(ed), Some(d)) = (ed.upgrade(), d.upgrade()) {
                // several cursors: GTK deleting the main selection before an input
                // method's text goes in is stopped – the text then replaces every
                // selection in ONE step (see insert-text above)
                if d.edit_origin.get().is_none() && !d.bulk.get() && !ed.recorder.borrow().is_playing() {
                    let committing = d.views().into_iter().find(|v| crate::multicursor::in_commit_of(v));
                    let view = committing.clone().unwrap_or_else(|| d.active_view());
                    if crate::multicursor::is_multi(&view) {
                        if committing.is_some() {
                            // proven part of the input method's commit (GTK deleting
                            // the main selection, or the next character in overwrite
                            // mode): its text does that at every cursor in one step
                            buf.stop_signal_emission_by_name("delete-range");
                            return;
                        }
                        // a foreign deletion ends the extra cursors
                        crate::multicursor::clear(&view);
                    }
                }
                let chars = (e.offset() - s.offset()).max(0) as usize;
                // overwrite mode (one cursor): the input method's commit deletes
                // the next character first – recorded as "overwrite"
                let view = d.active_view();
                if view.overwrites() && crate::multicursor::in_commit_of(&view) && buf.selection_bounds().is_none() {
                    ed.recorder.borrow_mut().overwrote(d.edit_origin.get());
                } else {
                    ed.recorder.borrow_mut().deleted(chars, d.edit_origin.get());
                }
            }
        });
        let _ = self.attach_view_controllers(&doc, &doc.view);
        doc.view.set_show_line_marks(true);
        crate::folding::show_builtin_marks(&doc.view, false);

        // file changed on disk
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(&doc);
        doc.banner.connect_button_clicked(move |_| {
            if let (Some(ed), Some(d)) = (ed.upgrade(), d.upgrade()) {
                if matches!(d.notice.get(), crate::document::Notice::ChangedOnDisk | crate::document::Notice::Unreachable) {
                    // keep the encoding chosen for this document
                    let enc = d.encoding.get();
                    ed.reload(&d, Some(enc));
                } else if d.notice.get() == crate::document::Notice::Guessed {
                    // issue #28: UTF-8 after all; invalid bytes are kept as they are
                    ed.reload(&d, Some(crate::textio::Enc::Utf8));
                } else if matches!(d.notice.get(), crate::document::Notice::RawBytes | crate::document::Notice::GuessedUtf16) {
                    // issue #16: the encoding menu of the status bar ("Mit Kodierung neu laden")
                    if ed.st_encoding.is_mapped() {
                        ed.st_encoding.popup();
                    } else {
                        ed.toast(crate::i18n::t("Statusleiste → Kodierung → Gruppe → „Mit Kodierung neu laden“"));
                    }
                } else if d.notice.get() == crate::document::Notice::NoWrite {
                    // issue #14: "Trotzdem bearbeiten" – saving will offer "Speichern unter …"
                    d.show_notice(crate::document::Notice::None, "");
                    if d.user_readonly.get() {
                        crate::actions_extra::toggle_readonly(&ed, &d);
                    }
                } else {
                    d.show_notice(crate::document::Notice::None, "");
                }
            }
        });

        doc.search.set_highlight(self.search_revealer.reveals_child());
        self.update_tab(&doc);
        doc
    }

    /// Everything a text view needs, for the main view and the second view
    /// (F8) alike.
    ///
    /// Keys go through ONE capture-phase controller whose stages run in this
    /// fixed order; the first stage that handles a key ends it:
    ///
    /// 1. **recorder** – records navigation and deletion keys for a macro
    ///    (keys that are shortcuts are left to stage 2, they record their
    ///    command); with lines selected, Tab/Shift+Tab (un)indent here as one
    ///    step; Ctrl+Z / Ctrl+Shift+Z go to win.undo / win.redo
    /// 2. **shortcuts** – editing shortcuts of the active profile run their
    ///    win.* action (matched with the same triggers as the shortcut list)
    /// 3. **several cursors / rectangle** (multicursor.rs): Alt+Shift+arrows,
    ///    block paste, and – while there are several cursors – typing,
    ///    Backspace/Delete, arrows, Tab, copy/cut/paste and Esc at every cursor
    ///    (with automatic brackets per cursor)
    /// 4. **automatic brackets and quotes** (one cursor)
    ///
    /// Everything else goes on to the text view (typing, cursor movement).
    pub fn attach_view_controllers(self: &Rc<Self>, doc: &Rc<Document>, view: &sourceview5::View) -> Vec<glib::SignalHandlerId> {
        // round 20: the parameter hint (first: its ↑/↓/Esc win while it is open)
        crate::acui::attach(doc, view);
        // the view's input method: its commits go to every cursor
        crate::multicursor::watch_commit(view);
        // round 27: copy/cut go into the clipboard history where they happen
        crate::cliphist::attach_view(view);
        // issue #29: copied placeholders of invalid bytes become U+FFFD
        crate::rawbytes::attach_view(view);
        // "Ansicht synchronisieren" / comparing: scrolling coupled to the other view
        crate::splitview::watch_scrolling(self, view);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ed = Rc::downgrade(self);
        let d = Rc::downgrade(doc);
        let vw = view.downgrade();
        keys.connect_key_pressed(move |c, key, _, state| {
            let (Some(ed), Some(d), Some(view)) = (ed.upgrade(), d.upgrade(), vw.upgrade()) else {
                return glib::Propagation::Proceed;
            };
            // the previous key's handling is over (synchronously, not via idle)
            ed.recorder.borrow_mut().key_done();
            let shortcut = ed.editor_shortcut(c);
            if ed.stage_recorder(&d, &view, key, state, shortcut.is_some())
                || ed.stage_shortcut(&view, shortcut.as_deref())
                || crate::multicursor::stage(&ed, &d, &view, key, state, c.current_event().as_ref())
                || ed.stage_auto_close(&d, key, state)
            {
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        view.add_controller(keys);

        // the view that had the focus last is the document's active view
        // GTK shares one cursor between the views of a buffer: every view
        // keeps its own main cursor (and its further cursors) across focus changes
        let focus = gtk::EventControllerFocus::new();
        let d = Rc::downgrade(doc);
        let vw = view.downgrade();
        focus.connect_enter(move |_| {
            if let (Some(d), Some(v)) = (d.upgrade(), vw.upgrade()) {
                let was_other = d.active_view.borrow().upgrade().is_some_and(|a| a != v);
                *d.active_view.borrow_mut() = v.downgrade();
                if was_other {
                    crate::multicursor::restore_primary(&v);
                }
            }
        });
        let vw = view.downgrade();
        focus.connect_leave(move |_| {
            if let Some(v) = vw.upgrade() {
                crate::multicursor::save_primary(&v);
            }
        });
        view.add_controller(focus);
        let buffer_handlers = crate::multicursor::attach_mouse(self, doc, view);

        // Ctrl + mouse wheel zoom
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ed = Rc::downgrade(self);
        scroll.connect_scroll(move |c, _, dy| {
            if c.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                if let Some(ed) = ed.upgrade() {
                    ed.zoom(if dy < 0.0 { 1 } else { -1 });
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        view.add_controller(scroll);

        // an accepted completion is recorded as one step
        // a generation number: a "hide" whose idle comes after the popup was
        // shown again must not end the new completion
        let completion = view.completion();
        let generation = Rc::new(std::cell::Cell::new(0u64));
        let ed = Rc::downgrade(self);
        let g = generation.clone();
        completion.connect_show(move |_| {
            g.set(g.get() + 1);
            if let Some(ed) = ed.upgrade() {
                ed.recorder.borrow_mut().completion_shown();
            }
        });
        let ed = Rc::downgrade(self);
        completion.connect_hide(move |_| {
            let (ed, g) = (ed.clone(), generation.clone());
            let at_hide = g.get();
            // changes made while the popup closes still belong to it
            glib::idle_add_local_once(move || {
                if g.get() != at_hide {
                    return; // shown again meanwhile
                }
                if let Some(ed) = ed.upgrade() {
                    ed.recorder.borrow_mut().completion_hidden();
                }
            });
        });
        buffer_handlers
    }

    /// The editing shortcut (win.* action name) the current key event triggers.
    fn editor_shortcut(&self, c: &gtk::EventControllerKey) -> Option<String> {
        let event = c.current_event()?;
        let model = &self.shortcut_model;
        for i in 0..model.n_items() {
            let Some(sc) = model.item(i).and_downcast::<gtk::Shortcut>() else { continue };
            let Some(trigger) = sc.trigger() else { continue };
            if trigger.trigger(&event, false) == gdk::KeyMatch::Exact {
                if let Some(a) = sc.action().and_downcast::<gtk::NamedAction>() {
                    return Some(a.action_name().to_string());
                }
            }
        }
        None
    }

    /// Stage 1: the macro recorder (and undo/redo through the window actions).
    fn stage_recorder(
        self: &Rc<Self>,
        d: &Rc<Document>,
        view: &sourceview5::View,
        key: gdk::Key,
        state: gdk::ModifierType,
        is_shortcut: bool,
    ) -> bool {
        if is_shortcut {
            return false;
        }
        let bound = crate::shortcuts::is_bound(&self.settings.borrow(), key, state);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = state.contains(gdk::ModifierType::ALT_MASK);
        // Ctrl+Z / Ctrl+Shift+Z go through win.undo / win.redo: recorded in
        // macros and dimmed for read-only documents like the menu entries
        if ctrl && !alt && !bound && key.to_lower() == gdk::Key::z {
            let _ = gtk::prelude::WidgetExt::activate_action(view, if shift { "win.redo" } else { "win.undo" }, None);
            return true;
        }
        // several cursors: stage 3 records its own steps
        if !self.recorder.borrow().is_recording() || bound || crate::multicursor::is_multi(view) {
            return false;
        }
        let lower = key.to_lower();
        let name = match key {
            gdk::Key::Left => Some("left"),
            gdk::Key::Right => Some("right"),
            gdk::Key::Up => Some("up"),
            gdk::Key::Down => Some("down"),
            gdk::Key::Home => Some("home"),
            gdk::Key::End => Some("end"),
            gdk::Key::BackSpace => Some("backspace"),
            gdk::Key::Delete if shift => Some("cut"),
            gdk::Key::Delete => Some("delete"),
            gdk::Key::Insert if ctrl => Some("copy"),
            _ if ctrl && !shift && lower == gdk::Key::x => Some("cut"),
            _ if ctrl && !shift && lower == gdk::Key::c => Some("copy"),
            _ => None,
        };
        // Tab with a multi-line selection and Shift+Tab (un)indent lines:
        // done here, so that it is recorded as one step
        let tab = matches!(key, gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::KP_Tab) && !ctrl;
        if tab && d.can_edit() {
            let sel = crate::selection::selected_iters(d);
            let multi = sel.is_some_and(|(s, e)| s.line() != e.line());
            if shift || multi {
                let name = if shift { "unindent" } else { "indent" };
                self.recorder.borrow_mut().push(Step::key(name, false, false));
                let _ = d.edit(Origin::Command, |_| {
                    let (mut s, mut e) = crate::selection::primary_iters(d);
                    if shift {
                        view.unindent_lines(&mut s, &mut e);
                    } else {
                        view.indent_lines(&mut s, &mut e);
                    }
                });
                return true;
            }
        }
        if let Some(name) = name {
            // deletions while this key is handled belong to it (until the next key)
            self.recorder.borrow_mut().key(Step::key(name, shift, ctrl));
        }
        false
    }

    /// Stage 2: editing shortcuts run their window action.
    fn stage_shortcut(&self, view: &sourceview5::View, action: Option<&str>) -> bool {
        let Some(action) = action else { return false };
        let _ = gtk::prelude::WidgetExt::activate_action(view, action, None);
        true
    }

    /// Stage 3: automatic brackets and quotes (recorded as explicit steps).
    fn stage_auto_close(&self, d: &Rc<Document>, key: gdk::Key, state: gdk::ModifierType) -> bool {
        if !self.settings.borrow().auto_close || !d.can_edit() {
            return false;
        }
        let mods = state & (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK);
        if !mods.is_empty() {
            return false;
        }
        let Some(done) = crate::textops::auto_close(d, key) else { return false };
        use crate::macro_rec::Op;
        use crate::textops::AutoClosed;
        let mut r = self.recorder.borrow_mut();
        match done {
            AutoClosed::Pair(o, c) => {
                r.push(Step::insert(&format!("{o}{c}")));
                r.push(Step::key("left", false, false));
            }
            AutoClosed::StepOver => r.push(Step::key("right", false, false)),
            AutoClosed::Wrap(o, c) => r.push(Step::new(Op::Wrap { open: o, close: c })),
            // the recorder already noted the Backspace; the closing bracket goes with Delete
            AutoClosed::BackspacePair => r.push(Step::key("delete", false, false)),
        }
        true
    }

    /// Applies the settings to every view of a document (main view and F8).
    pub fn configure_view(&self, doc: &Document) {
        let s = self.settings.borrow();
        // Kladde++'s own line number columns (see folding::attach_gutter)
        for n in [doc.line_numbers.borrow().clone(), doc.clone_numbers.borrow().clone()].into_iter().flatten() {
            n.set_visible(s.show_line_numbers);
        }
        let views = doc.views();
        // global ⊕ language ⊕ .editorconfig (round 19)
        crate::viewdraw::set(s.show_indent_guides, s.show_eol, s.show_wrap_symbol);
        // Paket F: word characters, smart highlighting, edge lines, links, cursor, end of file
        crate::wordchars::set(&s.word_chars);
        crate::marks::set_smart(s.smart_highlight, s.smart_case, s.smart_word);
        crate::viewdraw::set_edges(if s.show_margin { s.extra_edges.clone() } else { Vec::new() });
        // Paket G
        crate::viewdraw::set_nonprint(s.show_nonprint);
        crate::spelling::configure(&s, doc);
        crate::links::refresh(doc, s.clickable_links);
        crate::prefs24::apply_caret_width(s.caret_width, crate::panels::font_size(&s.font) + s.zoom as f64);
        let eff = crate::langsettings::effective(&s, doc.language_id().as_deref(), doc.editorconfig.borrow().as_ref());
        *doc.indent_source.borrow_mut() = eff.source.clone();
        *doc.comment_override.borrow_mut() = eff.comment.clone();
        *doc.block_comment_override.borrow_mut() = eff.block.clone();
        for v in &views {
            v.set_highlight_current_line(s.highlight_line);
            // (issue #7) a tab opened "eingeschränkt" (very long line) never wraps
            v.set_wrap_mode(if s.wrap && !doc.no_wrap.get() { gtk::WrapMode::WordChar } else { gtk::WrapMode::None });
            v.set_tab_width(eff.tab_width);
            v.set_indent_width(-1);
            v.set_insert_spaces_instead_of_tabs(eff.insert_spaces);
            v.set_auto_indent(eff.auto_indent);
            v.set_show_right_margin(eff.show_margin);
            v.set_right_margin_position(eff.margin);
            crate::prefs24::scroll_past_end(v, s.scroll_past_end);
            // spaces and tabs only – line endings have their own switch (round 19)
            let drawer = v.space_drawer();
            drawer.set_types_for_locations(sourceview5::SpaceLocationFlags::ALL, sourceview5::SpaceTypeFlags::SPACE | sourceview5::SpaceTypeFlags::TAB | sourceview5::SpaceTypeFlags::NBSP);
            drawer.set_enable_matrix(s.show_whitespace);
            v.queue_draw();
        }
        doc.map.set_visible(s.show_map);
        crate::changehist::set_shown(s.show_change_history);
        // issue #51: the columns that are switched off leave the gutter
        crate::folding::set_bookmark_margin(s.show_bookmark_margin);
        crate::folding::sync_marks_column(doc);
        for v in &views {
            for w in crate::folding::gutter_parts(v, crate::changehist::BAR_CLASS) {
                w.set_visible(s.show_change_history);
            }
        }
        // round 20: the language's functions/keywords and the settings of the completion
        crate::acui::configure(crate::acui::Config { min_chars: s.ac_min_chars.max(1), mode: s.ac_mode.min(2), ignore_case: s.ac_ignore_case, calltips: s.calltips });
        for v in &views {
            crate::acui::set_provider(v, s.autocomplete && s.ac_mode != 0);
        }
        if !s.calltips {
            crate::acui::hide_calltip();
        }
        // word completion (Ctrl+Space and while typing), one provider for all views
        let want_words = s.autocomplete && s.ac_mode != 1;
        let mut words = doc.completion_words.borrow_mut();
        if let Some(w) = words.as_ref() {
            w.set_minimum_word_size(s.ac_min_chars.max(2));
        }
        match (want_words, words.as_ref()) {
            (true, None) => {
                let w = sourceview5::CompletionWords::new(Some(crate::i18n::t("Wörter im Dokument")));
                w.set_minimum_word_size(s.ac_min_chars.max(2));
                w.register(&doc.buffer);
                *words = Some(w);
            }
            (false, Some(w)) => {
                for v in &views {
                    let c = v.completion();
                    // SAFETY: same key and type as above
                    if unsafe { c.steal_data::<bool>("kladde-words").is_some() } {
                        c.remove_provider(w);
                    }
                }
                *words = None;
            }
            _ => {}
        }
        if let Some(w) = words.as_ref() {
            for v in &views {
                let c = v.completion();
                // a mark on the completion object: the provider is added only once
                // SAFETY: the key is only ever used with a bool value
                let has = unsafe { c.data::<bool>("kladde-words").is_some() };
                if !has {
                    c.add_provider(w);
                    unsafe { c.set_data("kladde-words", true) };
                }
            }
        }
        drop(words);
        drop(s);
        self.apply_scheme_to(doc);
    }

    pub fn apply_settings_to_all(&self) {
        for d in self.docs.borrow().iter() {
            self.configure_view(d);
        }
        self.apply_font();
        self.update_status();
        self.sync_toggle_states();
        if !self.screenshot_mode {
            self.settings.borrow().save();
        }
    }

    pub fn update_tab(&self, doc: &Document) {
        crate::docpanel::refresh(self);
        // the main page and the clone's page
        for page in self.pages_for(doc) {
            let t = doc.title();
            page.set_title(&t);
            // changed / not reachable: an indicator icon (with a tooltip) instead of a "•" in the name
            let state = if doc.placeholder.get() {
                Some(("network-offline-symbolic", crate::i18n::t("Datei nicht erreichbar")))
            } else if doc.is_modified() {
                Some(("media-record-symbolic", crate::i18n::t("Ungespeicherte Änderungen")))
            } else if doc.unsaved() {
                // issue #13: the file was deleted or moved – the text is only here
                Some(("media-record-symbolic", crate::i18n::t("Datei gelöscht oder verschoben – der Text ist nur noch im Editor")))
            } else {
                None
            };
            match state {
                Some((icon, tip)) => {
                    page.set_indicator_icon(Some(&gtk::gio::ThemedIcon::new(icon)));
                    // issue #86: a click on the indicator saves (AdwTabView::indicator-activated,
                    // connect_tab_view) – not for a file that could not be read
                    let clickable = !doc.placeholder.get();
                    page.set_indicator_activatable(clickable);
                    if clickable {
                        page.set_indicator_tooltip(&crate::tr!("{} (Klicken speichert)", tip));
                    } else {
                        page.set_indicator_tooltip(tip);
                    }
                }
                None => {
                    page.set_indicator_icon(None::<&gtk::gio::Icon>);
                    page.set_indicator_activatable(false);
                }
            }
            // monitored / read-only: an icon in front of the name
            let lock = if doc.monitoring.get() {
                Some(("view-reveal-symbolic", crate::i18n::t("Wird überwacht (tail -f)")))
            } else if doc.user_readonly.get() {
                Some(("changes-prevent-symbolic", crate::i18n::t("Schreibgeschützt")))
            } else {
                None
            };
            // the tab colour (round 19) as a dot – read-only/monitored as a mark inside it
            let colour = doc.tab_colour.get();
            let icon = if colour > 0 {
                crate::tabmenu::colour_icon(colour, lock.map(|(i, _)| if i == "view-reveal-symbolic" { "eye" } else { "lock" }))
            } else {
                lock.map(|(i, _)| gtk::gio::ThemedIcon::new(i).upcast::<gtk::gio::Icon>())
            };
            page.set_icon(icon.as_ref());
            let label = match (state, lock) {
                (Some((_, tip)), Some((_, l))) => crate::tr!("{t} – {tip}, {l}"),
                (Some((_, tip)), None) | (None, Some((_, tip))) => crate::tr!("{t} – {tip}"),
                (None, None) => t.clone(),
            };
            doc.root.update_property(&[gtk::accessible::Property::Label(&label)]);
            doc.view
                .upcast_ref::<gtk::Widget>()
                .update_property(&[gtk::accessible::Property::Label(&crate::tr!("Texteditor – {label}"))]);
            let tip = if doc.file.borrow().is_some() {
                glib::markup_escape_text(&doc.location()).to_string()
            } else {
                crate::i18n::t("Noch nicht gespeichert").to_string()
            };
            page.set_tooltip(&tip);
        }
        if self.current().map(|c| c.id) == Some(doc.id) {
            self.update_title();
        }
    }

    pub fn update_title(&self) {
        match self.current() {
            Some(d) => {
                let t = d.title();
                self.title.set_title(&if d.is_modified() { format!("• {t}") } else { t.clone() });
                self.title.set_subtitle(&d.folder().unwrap_or_else(|| crate::i18n::t("Nicht gespeichert").into()));
                // Paket F: -titleAdd
                let add = TITLE_ADD.with(|a| a.borrow().clone());
                let full = if add.is_empty() { crate::tr!("{t} – Kladde++") } else { format!("{} {add}", crate::tr!("{t} – Kladde++")) };
                self.window.set_title(Some(&full));
            }
            None => {
                self.title.set_title(crate::i18n::t("Kladde++"));
                self.title.set_subtitle("");
            }
        }
    }

    pub fn on_tab_switched(&self) {
        self.update_title();
        self.update_status();
        self.sync_doc_action_states();
        self.update_search_info();
        if let Some(d) = self.current() {
            if !self.search_revealer.reveals_child() {
                d.active_view().grab_focus();
            }
            if let Some(ed) = crate::fileio::the_editor() {
                ed.check_disk(&d);
            }
            self.note_tab_used(d.id);
            if self.split.shows_sidebar() && self.side_stack.visible_child_name().as_deref() == Some("functions") {
                self.refresh_function_list();
            }
            if let Some(ed) = crate::fileio::the_editor() {
                crate::jsontree::schedule(&ed);
            }
        }
        self.update_action_states();
    }

    pub fn new_untitled_name(&self) -> String {
        let n = self.untitled_counter.get() + 1;
        self.untitled_counter.set(n);
        crate::tr!("Neu {n}")
    }

    pub fn make_doc(&self, untitled: String) -> Document {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        Document::new(id, untitled, &self.search_settings)
    }

    pub fn new_document(self: &Rc<Self>) -> Rc<Document> {
        let name = self.new_untitled_name();
        let doc = self.add_document(self.make_doc(name));
        // Paket F: line ending, encoding and language of „Neues Dokument“
        crate::prefs24::apply_new_document_defaults(self, &doc);
        self.select_doc(&doc);
        doc.view.grab_focus();
        doc
    }

}

thread_local! {
    /// Paket F: -titleAdd – text added to the window title
    static TITLE_ADD: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Paket F: -titleAdd.
pub fn set_title_add(t: &str) {
    TITLE_ADD.with(|a| *a.borrow_mut() = t.to_string());
}
