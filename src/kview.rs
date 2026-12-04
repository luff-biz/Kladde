// SPDX-License-Identifier: GPL-3.0-or-later
//! Kladde++'s text view: a subclass of GtkSourceView's `View`. It keeps the
//! view's own selection state (further cursors, rectangle – see
//! `multicursor.rs`) and draws it in `snapshot_layer` above the text, after
//! GtkSourceView has drawn its own layer. The extra cursors blink with their
//! own timer that follows the desktop settings (gtk-cursor-blink*).

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use super::*;
    use sourceview5::subclass::prelude::*;

    #[derive(Default)]
    pub struct KladdeView {
        pub sel: RefCell<crate::multicursor::ViewSel>,
        pub blink_on: Cell<bool>,
        pub blink: RefCell<Option<glib::SourceId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for KladdeView {
        const NAME: &'static str = "KladdeView";
        type Type = super::KladdeView;
        type ParentType = sourceview5::View;
    }

    /// Kladde++'s own popovers on the view (calltip, path completion – round 20).
    fn own_popovers(w: &gtk::Widget) -> Vec<gtk::Popover> {
        let mut out = Vec::new();
        let mut c = w.first_child();
        while let Some(x) = c {
            if let Some(p) = x.downcast_ref::<gtk::Popover>() {
                if p.has_css_class("kladde-calltip") || p.has_css_class("kladde-paths") {
                    out.push(p.clone());
                }
            }
            c = x.next_sibling();
        }
        out
    }

    impl ObjectImpl for KladdeView {
        fn constructed(&self) {
            self.parent_constructed();
            self.blink_on.set(true);
        }
        fn dispose(&self) {
            // a popover of ours must not outlive the view as its child
            for p in own_popovers(self.obj().upcast_ref()) {
                p.unparent();
            }
        }
    }
    impl WidgetImpl for KladdeView {
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            // popovers need their parent to place them (GtkTextView only places its own)
            for p in own_popovers(self.obj().upcast_ref()) {
                if p.is_visible() {
                    p.present();
                }
            }
        }
        fn realize(&self) {
            self.parent_realize();
            // issue #27: PRIMARY gets the person's selections only (primary.rs)
            crate::primary::view_realized(&*self.obj());
        }
        fn unrealize(&self) {
            for p in own_popovers(self.obj().upcast_ref()) {
                p.popdown();
            }
            crate::primary::view_unrealizing(&*self.obj());
            self.parent_unrealize();
        }
    }
    impl TextViewImpl for KladdeView {
        fn snapshot_layer(&self, layer: gtk::TextViewLayer, snapshot: gtk::Snapshot) {
            // GtkSourceView's own drawing first
            self.parent_snapshot_layer(layer, snapshot.clone());
            if layer == gtk::TextViewLayer::BelowText {
                // the gaps of a comparison (drawn, never text)
                crate::compareui::draw_gaps(self.obj().upcast_ref(), &snapshot);
                // indentation guides (round 19)
                crate::viewdraw::draw_below(self.obj().upcast_ref(), &snapshot);
            }
            if layer == gtk::TextViewLayer::AboveText {
                let obj = self.obj();
                let view: &sourceview5::View = obj.upcast_ref();
                // line ending and wrap symbols (round 19)
                crate::viewdraw::draw_above(view, &snapshot);
                let on = self.blink_on.get() && view.has_focus();
                crate::multicursor::draw(view, &snapshot, on);
            }
        }
    }
    impl ViewImpl for KladdeView {}
}

glib::wrapper! {
    pub struct KladdeView(ObjectSubclass<imp::KladdeView>)
        @extends sourceview5::View, gtk::TextView, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Scrollable;
}

impl KladdeView {
    /// A new view of `buffer`, as the GtkSourceView type the rest of Kladde++ uses.
    pub fn for_buffer(buffer: &sourceview5::Buffer) -> sourceview5::View {
        let v: sourceview5::View = glib::Object::builder::<KladdeView>().property("buffer", buffer).build().upcast();
        // issue #21: code reads left to right – also in a right-to-left interface
        // (Arabic); each line's own text direction still follows its characters
        v.set_direction(gtk::TextDirection::Ltr);
        v
    }

    /// The view's own selection state (further cursors, rectangle).
    pub fn sel(&self) -> &RefCell<crate::multicursor::ViewSel> {
        &self.imp().sel
    }

    /// Shows the extra cursors and starts blinking again (after a change),
    /// with the desktop's blink time; after the blink timeout they stay on.
    pub fn restart_blink(&self) {
        self.stop_blink();
        self.imp().blink_on.set(true);
        let settings = gtk::Settings::default();
        let enabled = settings.as_ref().map(|s| s.is_gtk_cursor_blink()).unwrap_or(true);
        if !enabled {
            return;
        }
        let cycle = settings.as_ref().map(|s| s.gtk_cursor_blink_time()).unwrap_or(1200).max(100) as u64;
        let timeout = settings.as_ref().map(|s| s.gtk_cursor_blink_timeout()).unwrap_or(10).max(1) as u64;
        let started = std::time::Instant::now();
        let weak = self.downgrade();
        let id = glib::timeout_add_local(std::time::Duration::from_millis(cycle / 2), move || {
            let Some(v) = weak.upgrade() else { return glib::ControlFlow::Break };
            if started.elapsed().as_secs() >= timeout {
                v.imp().blink_on.set(true);
                v.imp().blink.borrow_mut().take();
                v.queue_draw();
                return glib::ControlFlow::Break;
            }
            v.imp().blink_on.set(!v.imp().blink_on.get());
            v.queue_draw();
            glib::ControlFlow::Continue
        });
        *self.imp().blink.borrow_mut() = Some(id);
    }

    pub fn stop_blink(&self) {
        if let Some(id) = self.imp().blink.borrow_mut().take() {
            id.remove();
        }
        self.imp().blink_on.set(true);
    }
}

/// A pixbuf gutter column. Not `GutterRendererPixbuf::new()`: the sourceview5
/// binding takes the floating reference of the new renderer as its own
/// (`from_glib_full`) without sinking it, so Kladde++ and the gutter shared ONE
/// reference – when Kladde++ let go of it, the gutter later disposed a renderer
/// that was still its child and GtkSourceView looped endlessly on
/// "gtk_widget_unparent: assertion 'GTK_IS_WIDGET (widget)' failed".
/// `glib::Object::builder` sinks the floating reference properly.
pub fn new_pixbuf_renderer() -> sourceview5::GutterRendererPixbuf {
    glib::Object::builder::<sourceview5::GutterRendererPixbuf>().build()
}

/// A text gutter column (see `new_pixbuf_renderer`).
pub fn new_text_renderer() -> sourceview5::GutterRendererText {
    glib::Object::builder::<sourceview5::GutterRendererText>().build()
}
