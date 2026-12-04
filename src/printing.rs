// SPDX-License-Identifier: GPL-3.0-or-later
//! Printing (Ctrl+P) with GtkSourceView's print compositor: syntax colours,
//! line numbers, header and footer. Paket H (like Notepad++'s print
//! preferences): header and footer left/centre/right with variables
//! ($(FILE_NAME), $(FULL_CURRENT_PATH), $(CURRENT_PRINTING_PAGE),
//! $(TOTAL_PAGES), $(SHORT_DATE), $(LONG_DATE), $(TIME)), the margins, the
//! colours (as on screen, black on white, without backgrounds) and line
//! numbers – Einstellungen → Drucken.

use std::rc::Rc;

use adw::prelude::*;
use sourceview5::prelude::*;

use crate::editor::Editor;

/// The variables of the header and footer (shown in the preferences).
pub const VARIABLES: &[(&str, &str)] = &[
    ("$(FILE_NAME)", "Dateiname"),
    ("$(FULL_CURRENT_PATH)", "Pfad der Datei"),
    ("$(CURRENT_PRINTING_PAGE)", "Seite"),
    ("$(TOTAL_PAGES)", "Seitenzahl"),
    ("$(SHORT_DATE)", "Datum"),
    ("$(LONG_DATE)", "Datum (lang)"),
    ("$(TIME)", "Uhrzeit"),
];

/// A header/footer text for GtkSourceView's compositor: the variables become
/// its codes (%N page, %Q pages, date codes), every other "%" is literal.
pub fn compositor_format(template: &str, file_name: &str, path: &str) -> String {
    let lit = |s: &str| s.replace('%', "%%");
    let mut out = lit(template);
    for (var, code) in [
        ("$(FILE_NAME)", lit(file_name)),
        ("$(FULL_CURRENT_PATH)", lit(path)),
        ("$(CURRENT_PRINTING_PAGE)", "%N".to_string()),
        ("$(TOTAL_PAGES)", "%Q".to_string()),
        ("$(SHORT_DATE)", "%x".to_string()),
        ("$(LONG_DATE)", "%A, %e. %B %Y".to_string()),
        ("$(TIME)", "%X".to_string()),
    ] {
        out = out.replace(var, &code);
    }
    out
}

pub fn print(ed: &Rc<Editor>) {
    let Some(doc) = ed.current() else { return };
    print_doc(ed, &doc, false);
}

/// A copy of `scheme` without any background (colour mode "ohne Hintergrund").
fn scheme_without_backgrounds(scheme: &sourceview5::StyleScheme) -> Option<sourceview5::StyleScheme> {
    // write-path(own): a printing colour scheme in Kladde++'s data folder
    // write-check(cache): a temporary scheme for printing
    let id = format!("{}-kladde-print", scheme.id());
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<style-scheme id=\"{id}\" name=\"{id}\" version=\"1.0\">\n");
    for sid in crate::stylecfg::scheme_style_ids(scheme) {
        let Some(st) = scheme.style(&sid) else { continue };
        let mut a = format!("name=\"{}\"", glib_escape(&sid));
        if let Some(c) = st.property::<Option<String>>("foreground").filter(|_| st.property::<bool>("foreground-set")) {
            a.push_str(&format!(" foreground=\"{}\"", glib_escape(&c)));
        }
        if st.property::<bool>("bold-set") {
            a.push_str(&format!(" bold=\"{}\"", st.property::<bool>("bold")));
        }
        if st.property::<bool>("italic-set") {
            a.push_str(&format!(" italic=\"{}\"", st.property::<bool>("italic")));
        }
        xml.push_str(&format!("  <style {a}/>\n"));
    }
    xml.push_str("</style-scheme>\n");
    let dir = gtk::glib::user_cache_dir().join("kladde").join("print-styles");
    std::fs::create_dir_all(&dir).ok()?;
    crate::textio::atomic_write(&dir.join(format!("{id}.xml")), xml.as_bytes()).ok()?;
    let sm = sourceview5::StyleSchemeManager::default();
    let p = dir.to_string_lossy().to_string();
    if !sm.search_path().iter().any(|x| x.as_str() == p) {
        sm.append_search_path(&p);
    }
    sm.force_rescan();
    sm.scheme(&id)
}

fn glib_escape(s: &str) -> String {
    gtk::glib::markup_escape_text(s).to_string()
}

/// The compositor for `doc` with the print settings (and the buffer it prints:
/// the document's own, or a copy without backgrounds).
pub fn compositor_for(ed: &Editor, doc: &crate::document::Document) -> (sourceview5::PrintCompositor, Option<sourceview5::Buffer>) {
    let s = ed.settings.borrow().clone();
    let copy = if s.print_colour_mode == 2 {
        let b = sourceview5::Buffer::new(None);
        b.set_language(doc.buffer.language().as_ref());
        b.set_text(&doc.text());
        b.set_style_scheme(doc.buffer.style_scheme().and_then(|sc| scheme_without_backgrounds(&sc)).as_ref());
        b.set_highlight_syntax(true);
        Some(b)
    } else {
        None
    };
    let compositor = match &copy {
        Some(b) => sourceview5::PrintCompositor::new(b),
        None => sourceview5::PrintCompositor::from_view(&doc.view),
    };
    compositor.set_print_line_numbers(if s.print_line_numbers { 1 } else { 0 });
    compositor.set_wrap_mode(gtk::WrapMode::WordChar);
    compositor.set_highlight_syntax(s.print_colour_mode != 1);
    let name = doc.title();
    let path = doc.file.borrow().as_ref().and_then(|f| f.path()).map(|p| p.display().to_string()).unwrap_or_else(|| name.clone());
    let f = |t: &str| compositor_format(t, &name, &path);
    let has = |v: &[String; 3]| v.iter().any(|x| !x.trim().is_empty());
    compositor.set_print_header(has(&s.print_header));
    compositor.set_header_format(true, Some(&f(&s.print_header[0])), Some(&f(&s.print_header[1])), Some(&f(&s.print_header[2])));
    compositor.set_print_footer(has(&s.print_footer));
    compositor.set_footer_format(true, Some(&f(&s.print_footer[0])), Some(&f(&s.print_footer[1])), Some(&f(&s.print_footer[2])));
    let [top, bottom, left, right] = s.print_margins.map(|m| m.clamp(0.0, 100.0));
    compositor.set_top_margin(top, gtk::Unit::Mm);
    compositor.set_bottom_margin(bottom, gtk::Unit::Mm);
    compositor.set_left_margin(left, gtk::Unit::Mm);
    compositor.set_right_margin(right, gtk::Unit::Mm);
    compositor.set_body_font_name(&s.font);
    (compositor, copy)
}

/// Paket F: `quick` (-quickPrint) prints without the dialog – only when a
/// printer was chosen before (it is remembered); otherwise the dialog comes.
pub fn print_doc(ed: &Rc<Editor>, doc: &Rc<crate::document::Document>, quick: bool) {
    let (compositor, _copy) = compositor_for(ed, doc);

    // paper is white: print with the light scheme even when the editor is dark
    let scheme_before = doc.buffer.style_scheme();
    let sm = sourceview5::StyleSchemeManager::default();
    let light = sm.scheme("kladde-classic").or_else(|| sm.scheme("Adwaita"));
    let is_dark = ed.settings.borrow().print_colour_mode == 0
        && scheme_before
            .as_ref()
            .and_then(|s| s.style("text"))
            .and_then(|st| st.property::<Option<String>>("background"))
            .and_then(|bg| gtk::gdk::RGBA::parse(bg.as_str()).ok())
            .is_some_and(|c| c.red() * 0.3 + c.green() * 0.59 + c.blue() * 0.11 < 0.5);
    if is_dark {
        doc.buffer.set_style_scheme(light.as_ref());
    }

    let op = gtk::PrintOperation::new();
    op.set_job_name(&doc.title());
    let printer = ed.settings.borrow().print_printer.clone();
    let direct = quick && !printer.is_empty();
    if direct {
        let ps = gtk::PrintSettings::new();
        ps.set_printer(printer.as_str());
        op.set_print_settings(Some(&ps));
    }
    let c = compositor.clone();
    op.connect_begin_print(move |op, ctx| {
        while !c.paginate(ctx) {}
        op.set_n_pages(c.n_pages());
    });
    let c = compositor.clone();
    op.connect_draw_page(move |_, ctx, page| {
        c.draw_page(ctx, page);
    });
    let result = op.run(if direct { gtk::PrintOperationAction::Print } else { gtk::PrintOperationAction::PrintDialog }, Some(&ed.window));
    // the printer of a print through the dialog is remembered (for -quickPrint)
    if matches!(result, Ok(gtk::PrintOperationResult::Apply)) {
        if let Some(p) = op.print_settings().and_then(|s| s.printer()) {
            ed.settings.borrow_mut().print_printer = p.to_string();
        }
    }
    if is_dark {
        doc.buffer.set_style_scheme(scheme_before.as_ref());
    }
    if let Err(e) = result {
        ed.show_error(crate::i18n::t("Drucken fehlgeschlagen"), e.message());
    }
}

/// Einstellungen → Drucken.
pub fn preferences_page(ed: &Rc<Editor>) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::builder().title(crate::i18n::t("Drucken")).icon_name("printer-symbolic").name("print").build();
    let vars: Vec<String> = VARIABLES.iter().map(|(v, l)| format!("{v} – {}", crate::i18n::t_owned(l))).collect();
    let hf = adw::PreferencesGroup::builder()
        .title(crate::i18n::t("Kopf- und Fußzeile"))
        .description(gtk::glib::markup_escape_text(&crate::tr!("Links, Mitte, rechts. Variablen: {}", vars.join(", "))).as_str())
        .build();
    let s = ed.settings.borrow().clone();
    let labels = [crate::i18n::t("links"), crate::i18n::t("Mitte"), crate::i18n::t("rechts")];
    for footer in [false, true] {
        for (i, pos) in labels.iter().enumerate() {
            let title = if footer { crate::tr!("Fußzeile {pos}") } else { crate::tr!("Kopfzeile {pos}") };
            let cur = if footer { s.print_footer[i].clone() } else { s.print_header[i].clone() };
            let row = adw::EntryRow::builder().title(gtk::glib::markup_escape_text(&title).as_str()).text(cur.as_str()).build();
            let w = Rc::downgrade(ed);
            row.connect_changed(move |r| {
                if let Some(ed) = w.upgrade() {
                    let t: String = r.text().chars().filter(|c| !c.is_control()).take(200).collect();
                    let mut s = ed.settings.borrow_mut();
                    if footer {
                        s.print_footer[i] = t;
                    } else {
                        s.print_header[i] = t;
                    }
                }
            });
            hf.add(&row);
        }
    }
    page.add(&hf);
    let look = adw::PreferencesGroup::builder().title(crate::i18n::t("Seite")).build();
    for (i, title) in [crate::i18n::t("Rand oben (mm)"), crate::i18n::t("Rand unten (mm)"), crate::i18n::t("Rand links (mm)"), crate::i18n::t("Rand rechts (mm)")].into_iter().enumerate() {
        let row = adw::SpinRow::with_range(0.0, 100.0, 1.0);
        row.set_title(title);
        row.set_value(s.print_margins[i]);
        let w = Rc::downgrade(ed);
        row.connect_value_notify(move |r| {
            if let Some(ed) = w.upgrade() {
                ed.settings.borrow_mut().print_margins[i] = r.value();
            }
        });
        look.add(&row);
    }
    let modes = gtk::StringList::new(&[crate::i18n::t("Wie auf dem Bildschirm"), crate::i18n::t("Schwarz auf Weiß"), crate::i18n::t("Ohne Hintergrundfarben")]);
    let colour = adw::ComboRow::builder().title(crate::i18n::t("Farben")).model(&modes).selected(s.print_colour_mode.min(2)).build();
    let w = Rc::downgrade(ed);
    colour.connect_selected_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().print_colour_mode = r.selected();
        }
    });
    look.add(&colour);
    let numbers = adw::SwitchRow::builder().title(crate::i18n::t("Zeilennummern drucken")).active(s.print_line_numbers).build();
    let w = Rc::downgrade(ed);
    numbers.connect_active_notify(move |r| {
        if let Some(ed) = w.upgrade() {
            ed.settings.borrow_mut().print_line_numbers = r.is_active();
        }
    });
    look.add(&numbers);
    page.add(&look);
    page
}

#[cfg(test)]
mod tests {
    #[test]
    fn variables_become_compositor_codes() {
        let f = super::compositor_format("$(FILE_NAME) – Seite $(CURRENT_PRINTING_PAGE)/$(TOTAL_PAGES) 100%", "a%b.txt", "/x/a%b.txt");
        assert_eq!(f, "a%%b.txt – Seite %N/%Q 100%%");
        assert_eq!(super::compositor_format("$(SHORT_DATE) $(TIME) $(FULL_CURRENT_PATH)", "n", "/p"), "%x %X /p");
    }
}
