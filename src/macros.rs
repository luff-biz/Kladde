// SPDX-License-Identifier: GPL-3.0-or-later
//! Saved macros like Notepad++ (Makro menu): "Aktuelles Makro speichern …"
//! with a name and an optional key (checked like every other key), the saved
//! macros in the Makro menu, "Makro mehrfach ausführen …" (n times or up to the
//! end of the file – cancellable, and it stops by itself when a run changes
//! nothing and the cursor stays where it was), "Makros verwalten …" (rename,
//! delete, key) and import/export as a file. Stored in the versioned format of
//! macro_rec.rs; "Ausführen" steps are never stored and never played.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use serde::{Deserialize, Serialize};

use crate::editor::Editor;
use crate::keymap::Owner;
use crate::macro_rec::{self, Op, Step};
use crate::settings::SavedMacro;

/// Most runs of "Makro mehrfach ausführen" (a last guard).
pub const MAX_RUNS: u64 = 1_000_000;

// ---------------------------------------------------------------------------
// data (no window)
// ---------------------------------------------------------------------------

/// The steps without "Ausführen" (never in a macro).
pub fn clean(steps: Vec<Step>) -> Vec<Step> {
    steps.into_iter().filter(|s| !matches!(&s.op, Op::Action { name } if crate::runner::is_run_action(name))).collect()
}

pub fn steps_of(m: &SavedMacro) -> Result<Vec<Step>, String> {
    macro_rec::load(&m.steps).map(clean)
}

/// "Makro", "Makro 2" … – a name not used yet.
pub fn unique_name(existing: &[SavedMacro], wanted: &str) -> String {
    let base = if wanted.trim().is_empty() { crate::i18n::t("Makro").to_string() } else { wanted.trim().to_string() };
    if !existing.iter().any(|m| m.name == base) {
        return base;
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !existing.iter().any(|m| &m.name == n)).unwrap_or(base)
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct MacrosFile {
    kladde_macros: u32,
    macros: Vec<FileMacro>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct FileMacro {
    name: String,
    accel: String,
    #[serde(rename = "macro")]
    steps: serde_json::Value,
}

pub fn export(macros: &[SavedMacro]) -> String {
    let f = MacrosFile {
        kladde_macros: 1,
        macros: macros.iter().map(|m| FileMacro { name: m.name.clone(), accel: m.accel.clone(), steps: m.steps.clone() }).collect(),
    };
    serde_json::to_string_pretty(&f).unwrap_or_default()
}

/// Reads an exported file: each macro is checked (format version, no
/// "Ausführen" steps), names stay unique. Keys come along unchecked – the
/// window checks them (`validate_accels`). Err: no macro file at all.
pub fn import(existing: &[SavedMacro], json: &str) -> Result<(Vec<SavedMacro>, Vec<String>), String> {
    let f: MacrosFile = serde_json::from_str(json).map_err(|e| crate::tr!("Keine Makro-Datei von Kladde++: {e}"))?;
    if f.kladde_macros == 0 {
        return Err(crate::i18n::t("Keine Makro-Datei von Kladde++ (es fehlt „kladde_macros“).").into());
    }
    if f.kladde_macros > 1 {
        return Err(crate::tr!("Die Datei stammt aus einer neueren Kladde++-Version ({}).", f.kladde_macros));
    }
    let mut all = existing.to_vec();
    let mut new = Vec::new();
    let mut problems = Vec::new();
    for m in f.macros {
        match macro_rec::load(&m.steps) {
            Ok(steps) => {
                let n = steps.len();
                let steps = clean(steps);
                if steps.len() < n {
                    problems.push(crate::tr!("„{}“: „Ausführen“-Schritte entfernt (in Makros gesperrt)", m.name));
                }
                if steps.is_empty() {
                    problems.push(crate::tr!("„{}“: leer – übergangen", m.name));
                    continue;
                }
                let name = unique_name(&all, &m.name);
                if name != m.name.trim() {
                    problems.push(crate::tr!("„{}“ heißt jetzt „{name}“ (Name schon vergeben)", m.name));
                }
                let sm = SavedMacro { name, accel: m.accel, steps: macro_rec::save(&steps) };
                all.push(sm.clone());
                new.push(sm);
            }
            Err(e) => problems.push(crate::tr!("„{}“: {e} – übergangen", m.name)),
        }
    }
    Ok((new, problems))
}

/// Why "Makro mehrfach ausführen" stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// all n runs done
    Count,
    /// the cursor reached the end of the file
    End,
    /// a run changed nothing and the cursor stayed: it would run forever
    NoChange,
    /// MAX_RUNS
    Limit,
    /// "bis zum Dateiende": a run brought the cursor no closer to the end
    NoProgress,
    /// a run could not be played (read-only, closed …)
    Failed,
    Cancelled,
}

impl Stop {
    pub fn de(self) -> &'static str {
        match self {
            Stop::Count => crate::i18n::t("fertig"),
            Stop::End => crate::i18n::t("Dateiende erreicht"),
            Stop::NoChange => crate::i18n::t("angehalten: ein Durchlauf änderte nichts und der Cursor blieb stehen"),
            Stop::Limit => crate::i18n::t("angehalten nach einer Million Durchläufen"),
            Stop::NoProgress => crate::i18n::t("angehalten: ein Durchlauf kam dem Dateiende nicht näher"),
            Stop::Failed => crate::i18n::t("angehalten: Makro ließ sich nicht abspielen"),
            Stop::Cancelled => crate::i18n::t("abgebrochen"),
        }
    }
}

/// The rules of the repetition (no window): `after` is told the state after
/// every run and says when to stop.
#[derive(Clone, Debug)]
pub struct Repeat {
    pub runs: u64,
    pub times: Option<u64>,
    last: (u64, i32),
    /// characters from the cursor to the end before the run ("bis zum Dateiende")
    rest: Option<i32>,
}

impl Repeat {
    /// `times` None: up to the end of the file. `start`: (change counter, cursor) before the first run.
    pub fn new(times: Option<u64>, start: (u64, i32)) -> Repeat {
        Repeat { runs: 0, times, last: start, rest: None }
    }
    /// The rest before the first run (characters from the cursor to the end).
    pub fn with_rest(mut self, rest: i32) -> Repeat {
        self.rest = Some(rest);
        self
    }
    /// After a run: change counter, cursor, characters from the cursor to the end.
    pub fn after(&mut self, edits: u64, cursor: i32, rest: i32) -> Option<Stop> {
        self.runs += 1;
        let at_end = rest <= 0;
        let same = (edits, cursor) == self.last;
        self.last = (edits, cursor);
        let before = self.rest.replace(rest);
        if self.times.is_some_and(|n| self.runs >= n) {
            return Some(Stop::Count);
        }
        if same {
            return Some(Stop::NoChange);
        }
        if self.times.is_none() && at_end {
            return Some(Stop::End);
        }
        // "bis zum Dateiende" must come closer to the end every run – a macro that
        // inserts without moving on would otherwise run a million times
        if self.times.is_none() && before.is_some_and(|b| rest >= b) {
            return Some(Stop::NoProgress);
        }
        if self.runs >= MAX_RUNS {
            return Some(Stop::Limit);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// window
// ---------------------------------------------------------------------------

thread_local! {
    /// the last repetition: (runs, why it stopped) – for the checks
    static LAST_REPEAT: Cell<Option<(u64, Stop)>> = const { Cell::new(None) };
    static RUNNING: RefCell<Option<Rc<Cell<bool>>>> = const { RefCell::new(None) };
}

pub fn last_repeat() -> Option<(u64, Stop)> {
    LAST_REPEAT.with(|l| l.get())
}

fn save_settings(ed: &Rc<Editor>) {
    crate::keymapui::changed(ed);
}

/// The keys of the saved macros (window-wide; conflicting ones are dropped).
pub fn set_accels(ed: &Editor) {
    for i in 0..100 {
        ed.app.set_accels_for_action(&format!("win.macro-saved({i})"), &[]);
    }
    let dropped = validate_accels(ed);
    if !dropped.is_empty() {
        ed.toast(&crate::tr!("Makro-Kürzel entfernt (schon vergeben): {}", dropped.join("; ")));
    }
    for (i, m) in ed.settings.borrow().saved_macros.iter().enumerate().take(100) {
        if !m.accel.is_empty() {
            ed.app.set_accels_for_action(&format!("win.macro-saved({i})"), &[m.accel.as_str()]);
        }
    }
}

/// Keys of saved macros that something else uses (or that are reserved) are
/// dropped – built-in commands and earlier macros win.
pub fn validate_accels(ed: &Editor) -> Vec<String> {
    let mut s = ed.settings.borrow().clone();
    let all = std::mem::take(&mut s.saved_macros);
    let mut dropped = Vec::new();
    for mut m in all {
        if !m.accel.is_empty() {
            let me = Owner::Macro(s.saved_macros.len());
            let mut probe = s.clone();
            probe.saved_macros.push(SavedMacro { accel: String::new(), ..m.clone() });
            if let Err(e) = crate::keymap::check(&probe, &m.accel, &me) {
                dropped.push(crate::tr!("„{}“: {e}", m.name));
                m.accel.clear();
            }
        }
        s.saved_macros.push(m);
    }
    if !dropped.is_empty() {
        ed.settings.borrow_mut().saved_macros = s.saved_macros;
        if !ed.screenshot_mode {
            ed.settings.borrow().save();
        }
    }
    dropped
}

/// Saves the recorded macro under `name` (unique); its index.
pub fn save_current(ed: &Rc<Editor>, name: &str) -> Result<usize, String> {
    let steps = clean(ed.recorder.borrow().steps().to_vec());
    if ed.recorder.borrow().is_recording() {
        return Err(crate::i18n::t("Erst die Aufnahme beenden (Strg+Umschalt+R)").into());
    }
    if steps.is_empty() {
        return Err(crate::i18n::t("Kein Makro aufgenommen").into());
    }
    let i = {
        let mut s = ed.settings.borrow_mut();
        let name = unique_name(&s.saved_macros, name);
        s.saved_macros.push(SavedMacro { name, accel: String::new(), steps: macro_rec::save(&steps) });
        s.saved_macros.len() - 1
    };
    save_settings(ed);
    Ok(i)
}

pub fn rename(ed: &Rc<Editor>, i: usize, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::i18n::t("Bitte einen Namen eingeben").into());
    }
    {
        let mut s = ed.settings.borrow_mut();
        if s.saved_macros.iter().enumerate().any(|(j, m)| j != i && m.name == name) {
            return Err(crate::tr!("„{name}“ gibt es schon"));
        }
        let Some(m) = s.saved_macros.get_mut(i) else { return Err(crate::i18n::t("Makro nicht gefunden").into()) };
        m.name = name.to_string();
    }
    save_settings(ed);
    Ok(())
}

pub fn delete(ed: &Rc<Editor>, i: usize) {
    {
        let mut s = ed.settings.borrow_mut();
        if i < s.saved_macros.len() {
            s.saved_macros.remove(i);
        }
    }
    save_settings(ed);
}

/// Imports macros from file content; the problems (also dropped keys).
pub fn import_string(ed: &Rc<Editor>, json: &str) -> Result<(usize, Vec<String>), String> {
    let existing = ed.settings.borrow().saved_macros.clone();
    let (new, mut problems) = import(&existing, json)?;
    let n = new.len();
    ed.settings.borrow_mut().saved_macros.extend(new);
    problems.extend(validate_accels(ed));
    save_settings(ed);
    Ok((n, problems))
}

/// Plays saved macro `i` once.
pub fn play_saved(ed: &Rc<Editor>, i: usize) -> bool {
    let m = ed.settings.borrow().saved_macros.get(i).cloned();
    let Some(m) = m else { return false };
    match steps_of(&m) {
        Ok(steps) if !steps.is_empty() => crate::actions::play_steps(ed, &steps),
        Ok(_) => false,
        Err(e) => {
            ed.show_error(crate::i18n::t("Makro lässt sich nicht abspielen"), &e);
            false
        }
    }
}

/// "Makro mehrfach ausführen": plays `steps` `times` times (None: up to the
/// end of the file) in short slices, so the window stays usable and
/// "Abbrechen" works. `done` gets the runs and why it stopped.
/// Round 20: all runs together are ONE undo step (like a single playback) –
/// unless the macro itself contains undo/redo steps.
pub fn repeat(ed: &Rc<Editor>, steps: Vec<Step>, times: Option<u64>, done: impl Fn(u64, Stop) + 'static) {
    let Some(d) = ed.current() else { return };
    let grouped = crate::macro_rec::plays_as_one_undo_step(&steps);
    let carets_before = crate::multicursor::ranges(&d.active_view(), &d);
    let caret_undo_len = d.multi_undo.borrow().len();
    if grouped {
        d.buffer.begin_user_action();
    }
    let cancel = Rc::new(Cell::new(false));
    RUNNING.with(|r| *r.borrow_mut() = Some(cancel.clone()));
    let c0 = d.cursor_iter().offset();
    let state = Rc::new(RefCell::new(Repeat::new(times, (d.edits.get(), c0)).with_rest(d.buffer.end_iter().offset() - c0)));
    let w = Rc::downgrade(ed);
    let done = Rc::new(done);
    glib::idle_add_local(move || {
        let Some(ed) = w.upgrade() else { return glib::ControlFlow::Break };
        let t = Instant::now();
        let finish = |runs: u64, why: Stop| {
            if grouped {
                d.buffer.end_user_action();
                // the cursors: one step back to where the repetition started
                d.multi_undo.borrow_mut().truncate(caret_undo_len);
                let after = crate::multicursor::ranges(&d.active_view(), &d);
                crate::multicursor::record_undo(&d, carets_before.clone(), after);
            }
            LAST_REPEAT.with(|l| l.set(Some((runs, why))));
            RUNNING.with(|r| *r.borrow_mut() = None);
            done(runs, why);
            glib::ControlFlow::Break
        };
        while t.elapsed() < Duration::from_millis(30) {
            if cancel.get() {
                let runs = state.borrow().runs;
                return finish(runs, Stop::Cancelled);
            }
            if ed.current().map(|c| c.id) != Some(d.id) || !crate::actions::play_steps(&ed, &steps) {
                let runs = state.borrow().runs;
                return finish(runs, Stop::Failed);
            }
            let c = d.cursor_iter().offset();
            let rest = d.buffer.end_iter().offset() - c;
            let stop = state.borrow_mut().after(d.edits.get(), c, rest);
            if let Some(why) = stop {
                let runs = state.borrow().runs;
                return finish(runs, why);
            }
        }
        glib::ControlFlow::Continue
    });
}

/// Stops a running repetition (after the current run).
pub fn cancel_repeat() {
    RUNNING.with(|r| {
        if let Some(c) = r.borrow().as_ref() {
            c.set(true);
        }
    });
}

fn save_dialog(ed: &Rc<Editor>) {
    if ed.recorder.borrow().steps().is_empty() {
        ed.toast(crate::i18n::t("Kein Makro aufgenommen"));
        return;
    }
    let name = adw::EntryRow::builder().title(crate::i18n::t("Name")).text(unique_name(&ed.settings.borrow().saved_macros, crate::i18n::t("Makro")).as_str()).build();
    let group = adw::PreferencesGroup::new();
    group.add(&name);
    let dialog = adw::AlertDialog::new(Some(crate::i18n::t("Aktuelles Makro speichern")), Some(crate::i18n::t("Gespeicherte Makros stehen im Makro-Menü und können ein eigenes Tastenkürzel bekommen.")));
    dialog.set_extra_child(Some(&group));
    dialog.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("key", crate::i18n::t("Speichern und _Kürzel …")), ("save", crate::i18n::t("_Speichern"))]);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    let (w, n2) = (Rc::downgrade(ed), name.clone());
    dialog.connect_response(None, move |_, r| {
        let Some(ed) = w.upgrade() else { return };
        if r == "cancel" {
            return;
        }
        match save_current(&ed, &n2.text()) {
            Ok(i) => {
                let nm = ed.settings.borrow().saved_macros[i].name.clone();
                ed.toast(&crate::tr!("Makro „{nm}“ gespeichert"));
                if r == "key" {
                    crate::keymapui::capture(&ed, &crate::tr!("das Makro „{nm}“"), Owner::Macro(i), |_| {});
                }
            }
            Err(e) => ed.show_error(crate::i18n::t("Makro nicht gespeichert"), &e),
        }
    });
    dialog.present(Some(&ed.window));
}

fn repeat_dialog(ed: &Rc<Editor>) {
    let saved = ed.settings.borrow().saved_macros.clone();
    let mut names = vec![crate::i18n::t("Aktuelles Makro").to_string()];
    names.extend(saved.iter().map(|m| m.name.clone()));
    let names_ref: Vec<&str> = names.iter().map(String::as_str).collect();
    let which = adw::ComboRow::builder().title(crate::i18n::t("Makro")).model(&gtk::StringList::new(&names_ref)).build();
    let mode = adw::ComboRow::builder().title(crate::i18n::t("Ausführen")).model(&gtk::StringList::new(&[crate::i18n::t("Anzahl Male"), crate::i18n::t("Bis zum Dateiende")])).build();
    let count = adw::SpinRow::builder().title(crate::i18n::t("Anzahl")).adjustment(&gtk::Adjustment::new(10.0, 1.0, 100_000.0, 1.0, 10.0, 0.0)).build();
    let c2 = count.clone();
    mode.connect_selected_notify(move |m| c2.set_sensitive(m.selected() == 0));
    let group = adw::PreferencesGroup::new();
    group.add(&which);
    group.add(&mode);
    group.add(&count);
    let dialog = adw::AlertDialog::new(
        Some(crate::i18n::t("Makro mehrfach ausführen")),
        Some(crate::i18n::t("Hält von selbst an, wenn ein Durchlauf nichts ändert und der Cursor stehen bleibt.")),
    );
    dialog.set_extra_child(Some(&group));
    dialog.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("run", crate::i18n::t("A_usführen"))]);
    dialog.set_response_appearance("run", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("run"));
    dialog.set_close_response("cancel");
    let w = Rc::downgrade(ed);
    dialog.connect_response(Some("run"), move |_, _| {
        let Some(ed) = w.upgrade() else { return };
        let i = which.selected() as usize;
        let steps = if i == 0 {
            clean(ed.recorder.borrow().steps().to_vec())
        } else {
            match saved.get(i - 1).map(steps_of) {
                Some(Ok(s)) => s,
                Some(Err(e)) => return ed.show_error(crate::i18n::t("Makro lässt sich nicht abspielen"), &e),
                None => return,
            }
        };
        if steps.is_empty() {
            ed.toast(crate::i18n::t("Kein Makro aufgenommen"));
            return;
        }
        let times = (mode.selected() == 0).then(|| count.value() as u64);
        // a small "läuft" dialog with "Abbrechen"
        let progress = adw::AlertDialog::new(Some(crate::i18n::t("Makro läuft …")), Some(crate::i18n::t("Zum Anhalten „Abbrechen“ drücken.")));
        progress.add_response("stop", crate::i18n::t("_Abbrechen"));
        progress.set_close_response("stop");
        progress.connect_response(None, |_, _| cancel_repeat());
        progress.present(Some(&ed.window));
        let (w2, p2) = (Rc::downgrade(&ed), progress.clone());
        repeat(&ed, steps, times, move |runs, why| {
            p2.force_close();
            if let Some(ed) = w2.upgrade() {
                ed.toast(&crate::tr!("Makro {runs}× ausgeführt – {}", why.de()));
            }
        });
    });
    dialog.present(Some(&ed.window));
}

fn manage_dialog(ed: &Rc<Editor>) {
    let list = gtk::ListBox::builder().css_classes(["boxed-list"]).selection_mode(gtk::SelectionMode::None).build();
    let empty = adw::StatusPage::builder().title(crate::i18n::t("Keine gespeicherten Makros")).description(crate::i18n::t("Ein Makro aufnehmen (Strg+Umschalt+R) und mit „Aktuelles Makro speichern …“ sichern.")).icon_name("media-record-symbolic").build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(12);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    content.append(&list);
    content.append(&empty);
    let import = gtk::Button::builder().label(crate::i18n::t("Importieren …")).build();
    let export = gtk::Button::builder().label(crate::i18n::t("Exportieren …")).build();
    let header = adw::HeaderBar::new();
    header.pack_start(&import);
    header.pack_start(&export);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&gtk::ScrolledWindow::builder().child(&content).hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).build()));
    let dialog = adw::Dialog::builder().title(crate::i18n::t("Makros verwalten")).content_width(520).content_height(480).child(&tv).build();
    let fill: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let f: Rc<dyn Fn()> = {
        let (w, list, empty, export, fill2) = (Rc::downgrade(ed), list.clone(), empty.clone(), export.clone(), Rc::downgrade(&fill));
        Rc::new(move || {
            let Some(ed) = w.upgrade() else { return };
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let macros = ed.settings.borrow().saved_macros.clone();
            empty.set_visible(macros.is_empty());
            list.set_visible(!macros.is_empty());
            export.set_sensitive(!macros.is_empty());
            let fill3 = fill2.clone();
            let again = move || {
                if let Some(f) = fill3.upgrade().and_then(|f| f.borrow().clone()) {
                    f();
                }
            };
            let again = Rc::new(again);
            for (i, m) in macros.iter().enumerate() {
                let steps = macro_rec::load(&m.steps).map(|s| s.len()).unwrap_or(0);
                let row = adw::ActionRow::builder()
                    .title(glib::markup_escape_text(&m.name).as_str())
                    .subtitle(crate::trn!(steps, "{steps} Schritt · {}", "{steps} Schritte · {}", if m.accel.is_empty() { crate::i18n::t("kein Kürzel").to_string() } else { crate::keymap::label(&m.accel) }))
                    .build();
                let play = gtk::Button::builder().icon_name("media-playback-start-symbolic").tooltip_text(crate::i18n::t("Abspielen")).valign(gtk::Align::Center).css_classes(["flat"]).build();
                let ren = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text(crate::i18n::t("Umbenennen")).valign(gtk::Align::Center).css_classes(["flat"]).build();
                let key = gtk::Button::builder().icon_name("input-keyboard-symbolic").tooltip_text(crate::i18n::t("Tastenkürzel")).valign(gtk::Align::Center).css_classes(["flat"]).build();
                let del = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text(crate::i18n::t("Löschen")).valign(gtk::Align::Center).css_classes(["flat"]).build();
                for b in [&play, &ren, &key, &del] {
                    row.add_suffix(b);
                }
                let w2 = Rc::downgrade(&ed);
                play.connect_clicked(move |_| {
                    if let Some(ed) = w2.upgrade() {
                        play_saved(&ed, i);
                    }
                });
                let (w3, name, a3) = (Rc::downgrade(&ed), m.name.clone(), again.clone());
                ren.connect_clicked(move |_| {
                    let Some(ed) = w3.upgrade() else { return };
                    let entry = adw::EntryRow::builder().title(crate::i18n::t("Name")).text(name.as_str()).build();
                    let g = adw::PreferencesGroup::new();
                    g.add(&entry);
                    let dl = adw::AlertDialog::new(Some(crate::i18n::t("Makro umbenennen")), None);
                    dl.set_extra_child(Some(&g));
                    dl.add_responses(&[("cancel", crate::i18n::t("_Abbrechen")), ("ok", crate::i18n::t("_Umbenennen"))]);
                    dl.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
                    dl.set_default_response(Some("ok"));
                    dl.set_close_response("cancel");
                    let (w4, a4) = (Rc::downgrade(&ed), a3.clone());
                    dl.connect_response(Some("ok"), move |_, _| {
                        if let Some(ed) = w4.upgrade() {
                            if let Err(e) = rename(&ed, i, &entry.text()) {
                                ed.show_error(crate::i18n::t("Nicht umbenannt"), &e);
                            }
                            a4();
                        }
                    });
                    dl.present(Some(&ed.window));
                });
                let (w5, name5, a5) = (Rc::downgrade(&ed), m.name.clone(), again.clone());
                key.connect_clicked(move |_| {
                    let Some(ed) = w5.upgrade() else { return };
                    let a6 = a5.clone();
                    crate::keymapui::capture(&ed, &crate::tr!("das Makro „{name5}“"), Owner::Macro(i), move |_| a6());
                });
                let (w7, name7, a7) = (Rc::downgrade(&ed), m.name.clone(), again.clone());
                del.connect_clicked(move |_| {
                    let Some(ed) = w7.upgrade() else { return };
                    let a8 = a7.clone();
                    let w8 = Rc::downgrade(&ed);
                    ed.choose(
                        crate::i18n::t("Makro löschen?"),
                        &crate::tr!("„{name7}“ wird gelöscht."),
                        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("delete", crate::i18n::t("_Löschen"), Some(adw::ResponseAppearance::Destructive))],
                        move |r| {
                            if let (Some(ed), "delete") = (w8.upgrade(), r.as_str()) {
                                delete(&ed, i);
                                a8();
                            }
                        },
                    );
                });
                list.append(&row);
            }
        })
    };
    *fill.borrow_mut() = Some(f.clone());
    f();
    {
        let (w, dl) = (Rc::downgrade(ed), dialog.clone());
        export.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            // Korrekturrunde M (N6): an export is a file of the person – not in a run that writes nothing
            if let Some(why) = crate::fileio::fs_writes_blocked() {
                ed.toast(why);
                return;
            }
            let fd = gtk::FileDialog::builder().title(crate::i18n::t("Makros exportieren")).initial_name("kladde-makros.json").modal(true).build();
            let text = self::export(&ed.settings.borrow().saved_macros);
            let parent = dl.root().and_downcast::<gtk::Window>();
            let w = Rc::downgrade(&ed);
            fd.save(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
                let Some(p) = f.path() else { return };
                match crate::textio::atomic_write_config(&p, text.as_bytes(), false) {
                    Ok(()) => ed.toast(crate::i18n::t("Makros exportiert")),
                    Err(e) => ed.show_error(crate::i18n::t("Export fehlgeschlagen"), &e.to_string()),
                }
            });
        });
    }
    {
        let (w, dl, fill) = (Rc::downgrade(ed), dialog.clone(), fill.clone());
        import.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            let fd = gtk::FileDialog::builder().title(crate::i18n::t("Makros importieren")).modal(true).build();
            let parent = dl.root().and_downcast::<gtk::Window>();
            let (w, fill) = (Rc::downgrade(&ed), fill.clone());
            fd.open(parent.as_ref(), None::<&gio::Cancellable>, move |r| {
                let (Some(ed), Ok(f)) = (w.upgrade(), r) else { return };
                let fill = fill.clone();
                glib::spawn_future_local(async move {
                    let bytes = match crate::safeopen::inspect(&f).await {
                        Ok(_) => crate::safeopen::read_capped(&f, 4 * 1024 * 1024, Duration::from_secs(10)).await,
                        Err(r) => Err(r.message()),
                    };
                    let r = bytes.and_then(|b| String::from_utf8(b).map_err(|_| crate::i18n::t("Keine Textdatei").to_string())).and_then(|t| import_string(&ed, &t));
                    match r {
                        Ok((n, p)) if p.is_empty() => ed.toast(&crate::trn!(n, "{n} Makro importiert", "{n} Makros importiert")),
                        Ok((n, p)) => ed.show_error(&crate::trn!(n, "{n} Makro importiert – nicht alles übernommen", "{n} Makros importiert – nicht alles übernommen"), &p.join("\n")),
                        Err(e) => ed.show_error(crate::i18n::t("Import fehlgeschlagen"), &e),
                    }
                    if let Some(f) = fill.borrow().clone() {
                        f();
                    }
                });
            });
        });
    }
    dialog.present(Some(&ed.window));
}

pub fn install(ed: &Rc<Editor>) {
    let act = |name: &'static str, f: fn(&Rc<Editor>)| {
        let a = gio::SimpleAction::new(name, None);
        let w = Rc::downgrade(ed);
        a.connect_activate(move |_, _| {
            if let Some(ed) = w.upgrade() {
                f(&ed);
            }
        });
        ed.actions.add_action(&a);
    };
    act("macro-save", save_dialog);
    act("macro-repeat", repeat_dialog);
    act("macro-manage", manage_dialog);
    let a = gio::SimpleAction::new("macro-saved", Some(glib::VariantTy::INT32));
    let w = Rc::downgrade(ed);
    a.connect_activate(move |_, v| {
        let (Some(ed), Some(i)) = (w.upgrade(), v.and_then(|v| v.get::<i32>())) else { return };
        play_saved(&ed, i.max(0) as usize);
    });
    ed.actions.add_action(&a);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sm(name: &str) -> SavedMacro {
        SavedMacro { name: name.into(), accel: String::new(), steps: macro_rec::save(&[Step::insert("x")]) }
    }

    #[test]
    fn names_stay_unique() {
        let all = vec![sm("Makro"), sm("Makro 2")];
        assert_eq!(unique_name(&all, "Makro"), "Makro 3");
        assert_eq!(unique_name(&all, " neu "), "neu");
        assert_eq!(unique_name(&all, ""), "Makro 3");
    }

    #[test]
    fn export_import_roundtrip_and_checks() {
        let mut a = sm("Einfügen");
        a.accel = "<Ctrl><Alt>m".into();
        let file = export(&[a.clone()]);
        let (new, problems) = import(&[], &file).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(new, vec![a.clone()]);
        // the same again: a unique name
        let (new2, problems) = import(&new, &file).unwrap();
        assert_eq!(new2[0].name, "Einfügen 2");
        assert_eq!(problems.len(), 1);
        // "Ausführen" steps never come in
        let bad = serde_json::json!({"kladde_macros": 1, "macros": [
            {"name": "Gefährlich", "accel": "", "macro": macro_rec::save(&[Step::insert("a"), Step::action("run-saved"), Step::action("run-dialog")])},
            {"name": "Nur Ausführen", "accel": "", "macro": macro_rec::save(&[Step::action("run-dialog")])},
            {"name": "Zukunft", "accel": "", "macro": {"version": 99, "steps": []}}
        ]});
        let (new3, problems) = import(&[], &bad.to_string()).unwrap();
        assert_eq!(new3.len(), 1);
        assert_eq!(steps_of(&new3[0]).unwrap(), vec![Step::insert("a")]);
        // removed steps (2×), the empty one, the newer version
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert!(import(&[], "{}").is_err());
        assert!(import(&[], r#"{"kladde_macros": 2}"#).is_err());
    }

    #[test]
    fn repeat_rules() {
        // n times
        let mut r = Repeat::new(Some(3), (0, 0));
        assert_eq!((r.after(1, 1, 9), r.after(2, 2, 9), r.after(3, 3, 9)), (None, None, Some(Stop::Count)));
        // up to the end of the file
        let mut r = Repeat::new(None, (0, 0)).with_rest(20);
        assert_eq!(r.after(1, 5, 15), None);
        assert_eq!(r.after(2, 10, 0), Some(Stop::End));
        // a run that changes nothing and leaves the cursor: no endless loop
        let mut r = Repeat::new(None, (7, 3)).with_rest(5);
        assert_eq!(r.after(7, 3, 5), Some(Stop::NoChange));
        let mut r = Repeat::new(Some(100), (0, 0));
        assert_eq!(r.after(1, 4, 9), None);
        assert_eq!(r.after(1, 4, 9), Some(Stop::NoChange));
        // only moving the cursor is a change
        let mut r = Repeat::new(None, (1, 0)).with_rest(10);
        assert_eq!(r.after(1, 1, 9), None);
        // "bis zum Dateiende": inserting without moving on stops at once
        let mut r = Repeat::new(None, (0, 0)).with_rest(10);
        assert_eq!(r.after(1, 0, 12), Some(Stop::NoProgress));
        // deleting the line at the cursor (cursor stays, rest shrinks) goes on
        let mut r = Repeat::new(None, (0, 0)).with_rest(10);
        assert_eq!(r.after(1, 0, 6), None);
    }
}
