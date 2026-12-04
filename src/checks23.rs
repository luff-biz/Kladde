// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 23 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND23; run inside tools/isolated.sh). From the
//! auditor's .tmp/auditE/audite.rs, with verdicts: end_of_line of
//! .editorconfig never changes an existing file (1), a deep tree of costly
//! .editorconfig files never blocks the window, also not "Speichern unter" (2),
//! the sidebar keeps its open folders after reading a folder again (4), the
//! shortcut overview shows exactly the keys that work (7), shortcuts::apply
//! does not leak (8).

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{close_quietly, doc, get, go, put, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r23: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r23");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn w(p: &Path, s: &str) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static DONE: Cell<u32> = const { Cell::new(0) };
    static RSS0: Cell<u64> = const { Cell::new(0) };
}

fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0)
}

fn open(ed: &Rc<Editor>, p: &Path, key: &'static str) {
    ed.open_file(gio::File::for_path(p), move |res| {
        if let Ok(d) = res {
            put(key, &d);
        }
    });
}

/// Every text shown in the window (labels, buttons).
fn texts(ed: &Editor) -> Vec<String> {
    crate::a11y::visible_texts(ed.window.upcast_ref())
}

fn find_button(w: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Some(b) = w.downcast_ref::<gtk::Button>() {
        if b.label().is_some_and(|l| l.replace('_', "") == label) && b.is_visible() {
            return Some(b.clone());
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(b) = find_button(&x, label) {
            return Some(b);
        }
        c = x.next_sibling();
    }
    None
}

fn tree(ed: &Editor) -> Option<gtk::TreeListModel> {
    ed.folder_view.model().and_downcast::<gtk::SingleSelection>().and_then(|s| s.model()).and_downcast::<gtk::TreeListModel>()
}

/// The 63 KB .editorconfig of costly patterns (the auditor's "alternation" case).
fn heavy() -> String {
    let mut t = String::new();
    let mut i = 0;
    while t.len() < 63_000 {
        t.push_str(&format!("[{{a{i},b,c,d,e,f,g,h}}{{**,*,?}}{{**,*,?}}{{**,*,?}}*?**?*]\nindent_size=2\n"));
        i += 1;
    }
    t
}

/// Round 23 (also E4 of ROUND21): the keys that work but the overview of
/// `profile` does not show, and the keys it shows that do nothing.
pub fn overview_mismatch(ed: &Rc<Editor>, profile: u32) -> (Vec<String>, Vec<String>) {
    let norm = |k: &str| gtk::accelerator_parse(k).map(|(k, m)| gtk::accelerator_name(k, m).to_string()).unwrap_or(k.to_string());
    let mut shown: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for (_, items) in crate::shortcuts::overview(ed, profile, true) {
        for it in items.into_iter().filter(|i| !i.action.is_empty()) {
            shown.entry(it.action).or_default().extend(it.keys.iter().map(|k| norm(k)));
        }
    }
    let mut real: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for a in ed.app.list_action_descriptions() {
        let k: Vec<String> = ed.app.accels_for_action(&a).iter().map(|x| norm(x)).collect();
        if !k.is_empty() {
            real.insert(a.to_string(), k);
        }
    }
    for i in 0..ed.shortcut_model.n_items() {
        if let Some(sc) = ed.shortcut_model.item(i).and_downcast::<gtk::Shortcut>() {
            let a = sc.action().and_downcast::<gtk::NamedAction>().map(|n| n.action_name().to_string()).unwrap_or_default();
            let t = sc.trigger().map(|t| norm(&t.to_str())).unwrap_or_default();
            real.entry(a).or_default().push(t);
        }
    }
    let mut missing = Vec::new();
    for (a, ks) in &real {
        for k in ks {
            if !shown.get(a).is_some_and(|v| v.contains(k)) {
                missing.push(format!("{a} {k}"));
            }
        }
    }
    let mut extra = Vec::new();
    for (a, ks) in &shown {
        for k in ks {
            if !real.get(a).is_some_and(|v| v.contains(k)) {
                extra.push(format!("{a} {k}"));
            }
        }
    }
    (missing, extra)
}

pub fn round23_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        glib::ControlFlow::Continue
    });
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 1: end_of_line = crlf next to an LF file
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        ed.settings.borrow_mut().editorconfig = true;
        let e = dir().join("eol");
        w(&e.join(".editorconfig"), "root = true\n[*]\nend_of_line = crlf\n");
        w(&e.join("lf.txt"), "eins\nzwei\ndrei\n");
        open(ed, &e.join("lf.txt"), "lf");
        W::Until(Box::new(|| try_get("lf").is_some_and(|d| d.editorconfig.borrow().is_some())), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("lf");
        ed.select_doc(&d);
        ed.update_status();
        check("1-existing-file-keeps-its-line-ending", d.eol.get() == Eol::Lf && ed.st_eol.label().is_some_and(|l| l.contains("LF") && !l.contains("CR")), format!("{:?} {:?}", d.eol.get(), ed.st_eol.label()));
        let t = texts(ed);
        let hint = t.iter().any(|x| x.contains(".editorconfig: crlf"));
        let btn = find_button(ed.window.upcast_ref(), crate::i18n::t("Umwandeln")).is_some();
        check("1-status-bar-names-the-rule-with-a-button", hint && btn, format!("hint {hint} button {btn}"));
        // Enter (the editor's own newline) in the LF file
        let mut it = d.buffer.iter_at_line(0).unwrap();
        it.forward_to_line_end();
        d.buffer.place_cursor(&it);
        d.view.emit_insert_at_cursor("\n");
        d.buffer.insert_at_cursor("NEU");
        DONE.with(|c| c.set(0));
        ed.save_doc(&d, |_| DONE.with(|c| c.set(1)));
        W::Until(Box::new(|| DONE.with(|c| c.get()) == 1), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("lf");
        let disk = std::fs::read(dir().join("eol/lf.txt")).unwrap_or_default();
        check("1-enter-and-save-keep-lf", disk == b"eins\nNEU\nzwei\ndrei\n", format!("{:?}", String::from_utf8_lossy(&disk)));
        // "Umwandeln": all CRLF, one undo step back
        if let Some(b) = find_button(ed.window.upcast_ref(), crate::i18n::t("Umwandeln")) {
            b.emit_clicked();
        }
        let conv = d.eol.get() == Eol::CrLf && d.disk_bytes().is_ok_and(|b| b == b"eins\r\nNEU\r\nzwei\r\ndrei\r\n");
        let could = d.buffer.can_undo();
        d.buffer.undo();
        let back = d.disk_bytes().is_ok_and(|b| !b.contains(&b'\r')) && d.eol.get() == Eol::Lf;
        check("1-convert-button-one-undo-step", conv && back, format!("converted {conv}, one undo back {back} (could undo {could}, text {:?}, eol {:?})", d.text(), d.eol.get()));
        close_quietly(ed, &d);
        W::Ms(200)
    }));

    // ---- 2: 30 levels of costly .editorconfig files: opening and "Speichern unter"
    // (KLADDE_R23_SKIP=2 leaves it out – the old code needed 2 GB here)
    if !std::env::var("KLADDE_R23_SKIP").unwrap_or_default().contains('2') {
    s.push_back(Box::new(|ed| {
        let base = dir().join("tief");
        let t = heavy();
        let mut deep = base.clone();
        for k in 0..30 {
            w(&deep.join(".editorconfig"), &t);
            deep = deep.join(format!("d{k}"));
        }
        w(&deep.join("a.txt"), "a\n");
        ed.settings.borrow_mut().editorconfig = true;
        ed.settings.borrow_mut().editorconfig_on_save = true;
        crate::checks18::note_rss(rss_kb());
        gap_reset();
        open(ed, &deep.join("a.txt"), "deep");
        W::Until(Box::new(|| try_get("deep").is_some_and(|d| d.editorconfig.borrow().is_some())), 15_000)
    }));
    s.push_back(Box::new(|ed| {
        let grown = rss_kb().saturating_sub(crate::checks18::noted_rss()) / 1024;
        let warned = crate::editorconfig_ui::warned();
        check("2-deep-editorconfig-opens-quickly-with-a-message", gap() < 250 && grown < 100 && warned.iter().any(|w| w.contains("abgebrochen") || w.contains("stopped")), format!("longest pause {} ms, +{grown} MB, {warned:?}", gap()));
        // "Speichern unter" into the deep folder: the rules are read in the worker
        let d = doc(ed, "x  \ny  ", Eol::Lf);
        d.buffer.set_modified(true);
        put("sa", &d);
        let mut target = dir().join("tief");
        for k in 0..30 {
            target = target.join(format!("d{k}"));
        }
        // a new folder of the same depth with its own (cold) .editorconfig files
        let other = dir().join("tief2");
        let t = heavy();
        let mut deep = other.clone();
        for k in 0..30 {
            w(&deep.join(".editorconfig"), &format!("{t}\n[*.neu]\ntrim_trailing_whitespace = true\n"));
            deep = deep.join(format!("d{k}"));
        }
        let _ = std::fs::create_dir_all(&deep);
        let _ = target;
        DONE.with(|c| c.set(0));
        gap_reset();
        let t0 = Instant::now();
        ed.save_doc_to(&d, gio::File::for_path(deep.join("x.neu")), None, |_| DONE.with(|c| c.set(1)));
        RSS0.with(|r| r.set(t0.elapsed().as_millis() as u64));
        W::Until(Box::new(|| DONE.with(|c| c.get()) == 1), 15_000)
    }));
    s.push_back(Box::new(|ed| {
        check("2-save-as-does-not-block", gap() < 250, format!("call {} ms, longest pause {} ms", RSS0.with(|r| r.get()), gap()));
        for k in ["deep", "sa"] {
            if let Some(d) = try_get(k) {
                close_quietly(ed, &d);
            }
        }
        ed.settings.borrow_mut().editorconfig_on_save = false;
        W::Ms(200)
    }));
    }

    // ---- 4: the sidebar keeps its open folders when a folder is read again
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let f = dir().join("sturm");
        w(&f.join("inner/seed.txt"), "s");
        w(&f.join("zweiter/x.txt"), "x");
        crate::workspace::add_root(ed, &f);
        ed.split.set_show_sidebar(true);
        W::Ms(600)
    }));
    // the root first, then (when its rows are there) "inner"
    for _ in 0..2 {
        s.push_back(Box::new(|ed| {
            if let Some(t) = tree(ed) {
                for i in 0..t.n_items() {
                    if let Some(r) = t.row(i) {
                        if r.item().and_downcast::<gio::FileInfo>().is_some_and(|f| f.name().to_string_lossy() == "inner") || i == 0 {
                            r.set_expanded(true);
                        }
                    }
                }
            }
            W::Ms(800)
        }));
    }
    s.push_back(Box::new(|ed| {
        let open_before = crate::workspace::expanded_paths(ed).iter().any(|p| p.ends_with("inner"));
        eprintln!("kladde-r23: (inner open before the burst: {open_before})");
        let f = dir().join("sturm");
        let before = crate::workspace::burst_reloads();
        RSS0.with(|r| r.set(before as u64));
        std::thread::spawn(move || {
            for i in 0..300 {
                let p = f.join(format!("q-{i:03}.txt"));
                let _ = std::fs::write(&p, "x");
                if i % 5 == 0 {
                    let _ = std::fs::remove_file(&p);
                }
            }
        });
        W::Ms(3500)
    }));
    s.push_back(Box::new(|ed| {
        let reloads = crate::workspace::burst_reloads() as u64 - RSS0.with(|r| r.get());
        let mut open_inner = false;
        let mut names = Vec::new();
        if let Some(t) = tree(ed) {
            for i in 0..t.n_items() {
                if let Some(r) = t.row(i) {
                    if let Some(f) = r.item().and_downcast::<gio::FileInfo>() {
                        let n = f.name().to_string_lossy().to_string();
                        if r.is_expandable() {
                            names.push(format!("{n}{}", if r.is_expanded() { "[+]" } else { "[-]" }));
                        }
                        if n == "inner" && r.is_expanded() {
                            open_inner = true;
                        }
                    }
                }
            }
        }
        check("4-sidebar-keeps-open-folders-after-reload", reloads > 0 && open_inner, format!("reloads {reloads}, folders {names:?}"));
        W::Ms(100)
    }));

    // ---- 7: the shortcut overview shows exactly the keys that work
    for profile in [0u32, 1] {
        s.push_back(Box::new(move |ed| {
            {
                let mut st = ed.settings.borrow_mut();
                st.shortcut_profile = profile;
                st.run_enabled = false;
                st.run_commands = vec![crate::settings::SavedCommand { name: "Liste".into(), command: "ls".into(), accel: "<Ctrl><Alt>7".into() }];
                st.saved_macros = vec![crate::settings::SavedMacro { name: "Makro A".into(), accel: "<Ctrl><Alt>8".into(), steps: serde_json::json!({"version": 1, "steps": []}) }];
            }
            crate::shortcuts::apply(ed);
            crate::macros::set_accels(ed);
            W::Ms(300)
        }));
        s.push_back(Box::new(move |ed| {
            let (missing, extra) = overview_mismatch(ed, profile);
            check(&format!("7-overview-profile-{profile}-matches-the-real-keys"), missing.is_empty() && extra.is_empty(), format!("not shown {missing:?}; shown without effect {extra:?}"));
            W::Ms(100)
        }));
    }
    s.push_back(Box::new(|ed| {
        {
            let mut st = ed.settings.borrow_mut();
            st.shortcut_profile = 0;
            st.run_commands.clear();
            st.saved_macros.clear();
        }
        crate::shortcuts::apply(ed);
        W::Ms(200)
    }));

    // ---- 8: shortcuts::apply 200 times: memory stays
    s.push_back(Box::new(|ed| {
        for _ in 0..30 {
            crate::shortcuts::apply(ed);
        }
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        RSS0.with(|r| r.set(rss_kb()));
        for _ in 0..200 {
            crate::shortcuts::apply(ed);
        }
        W::Ms(1000)
    }));
    s.push_back(Box::new(|_| {
        let grown = rss_kb() as i64 - RSS0.with(|r| r.get()) as i64;
        check("8-apply-200-times-does-not-leak", grown < 5 * 1024, format!("+{grown} KB"));
        W::Ms(100)
    }));

    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r23: done");
        crate::hold_screenshot(false);
    }));
}
