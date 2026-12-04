// SPDX-License-Identifier: GPL-3.0-or-later
//! The PRIMARY selection of the document views (issue #27).
//!
//! GTK hands every text view's selection to PRIMARY by itself – lazily: a
//! middle click pastes whatever the buffer has selected at that moment. Then
//! a selection that an MCP client makes (`select-between-braces`, `find` …)
//! would land in PRIMARY, and a middle click in a terminal would paste it.
//!
//! So the document views (`KladdeView`, the document map) take GTK's own
//! PRIMARY handling off their buffer, and this module puts a copy of the
//! person's selection there instead – after the selection changed, once per
//! main loop turn. While an MCP call is running (from its arrival until its
//! answer goes out) nothing is put there, and nothing is taken away: MCP
//! never touches PRIMARY.

use std::cell::{Cell, RefCell};

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

thread_local! {
    /// MCP calls running now (their answer has not gone out yet)
    static MCP_BUSY: Cell<u32> = const { Cell::new(0) };
    /// the buffer whose selection is to be copied (once per main loop turn)
    static PENDING: RefCell<Option<(glib::WeakRef<gtk::TextBuffer>, glib::SourceId)>> = const { RefCell::new(None) };
    /// what Kladde++ put into PRIMARY last, and from which buffer
    static OURS: RefCell<Option<(glib::WeakRef<gtk::TextBuffer>, gdk::ContentProvider)>> = const { RefCell::new(None) };
}

/// Held while an MCP call runs; the call's answer drops it.
pub struct McpBusy(());

impl McpBusy {
    pub fn new() -> McpBusy {
        MCP_BUSY.with(|b| b.set(b.get() + 1));
        // a copy that was still waiting would read MCP's selection
        if let Some((_, id)) = PENDING.with(|p| p.borrow_mut().take()) {
            id.remove();
        }
        McpBusy(())
    }
}

impl Drop for McpBusy {
    fn drop(&mut self) {
        MCP_BUSY.with(|b| b.set(b.get().saturating_sub(1)));
    }
}

pub fn mcp_busy() -> bool {
    MCP_BUSY.with(|b| b.get() > 0)
}

const WATCHED: &str = "kladde-primary-watched";

/// A document view was realized (GTK has just given its buffer the PRIMARY
/// clipboard): take it off again and copy the person's selections instead.
pub fn view_realized(view: &impl IsA<gtk::TextView>) {
    let buffer = view.as_ref().buffer();
    buffer.remove_selection_clipboard(&view.as_ref().primary_clipboard());
    watch(&buffer);
}

/// A document view is about to be unrealized: give GTK back what it is going
/// to take off (its own unrealize removes it from the buffer).
pub fn view_unrealizing(view: &impl IsA<gtk::TextView>) {
    view.as_ref().buffer().add_selection_clipboard(&view.as_ref().primary_clipboard());
}

/// For views that are not a `KladdeView` (the document map): the same through
/// the realize/unrealize signals ("realize" runs after GTK's own handler,
/// "unrealize" before it).
pub fn detach(view: &impl IsA<gtk::TextView>) {
    let v = view.as_ref();
    v.connect_realize(|v| view_realized(v));
    v.connect_unrealize(|v| view_unrealizing(v));
    if v.is_realized() {
        view_realized(v);
    }
}

fn watch(buffer: &gtk::TextBuffer) {
    // SAFETY: the key is only ever used with a bool
    if unsafe { buffer.data::<bool>(WATCHED) }.is_some() {
        return;
    }
    unsafe { buffer.set_data(WATCHED, true) };
    buffer.connect_mark_set(|b, _, mark| {
        if mark.name().is_some_and(|n| n == "insert" || n == "selection_bound") {
            selection_changed(b);
        }
    });
}

fn selection_changed(buffer: &gtk::TextBuffer) {
    if mcp_busy() {
        return;
    }
    if PENDING.with(|p| p.borrow().as_ref().is_some_and(|(w, _)| w.upgrade().as_ref() == Some(buffer))) {
        return;
    }
    if let Some((_, id)) = PENDING.with(|p| p.borrow_mut().take()) {
        id.remove();
    }
    let weak = buffer.downgrade();
    let w2 = weak.clone();
    let id = glib::idle_add_local_once(move || {
        PENDING.with(|p| p.borrow_mut().take());
        if let Some(b) = w2.upgrade() {
            if !mcp_busy() {
                publish(&b);
            }
        }
    });
    PENDING.with(|p| *p.borrow_mut() = Some((weak, id)));
}

fn primary() -> Option<gdk::Clipboard> {
    gdk::Display::default().map(|d| d.primary_clipboard())
}

/// Puts the buffer's selection into PRIMARY; without a selection, takes back
/// what this buffer put there (like GTK).
fn publish(buffer: &gtk::TextBuffer) {
    let Some(clip) = primary() else { return };
    match buffer.selection_bounds() {
        Some((s, e)) => {
            // (issue #29: placeholders of invalid bytes as U+FFFD)
            let text = crate::rawbytes::visible_from(buffer, &buffer.text(&s, &e, true)).into_owned();
            let p = gdk::ContentProvider::for_value(&text.to_value());
            clip.set_content(Some(&p)).ok();
            OURS.with(|o| *o.borrow_mut() = Some((buffer.downgrade(), p)));
        }
        None => {
            let mine = OURS.with(|o| {
                o.borrow().as_ref().is_some_and(|(w, p)| w.upgrade().as_ref() == Some(buffer) && clip.content().as_ref() == Some(p))
            });
            if mine {
                clip.set_content(None::<&gdk::ContentProvider>).ok();
                OURS.with(|o| o.borrow_mut().take());
            }
        }
    }
}
