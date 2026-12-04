// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 26 (Korrekturrunde H, audit of Paket F) in the
//! picture mode (debug builds, KLADDE_SCREENSHOT_ROUND26; inside
//! tools/isolated.sh): "Kopie speichern unter" onto the tab's own file (9),
//! sorting 100 000 lines without stalling the window (5), and – last, because
//! it switches the whole run to -fullReadOnlySavingForbidden – every writing
//! command and every command of the table changes no file (3).

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{close_quietly, doc, get, go, put, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r26: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r26");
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
    static SNAP: std::cell::RefCell<BTreeMap<PathBuf, (u64, Vec<u8>)>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    static TODO: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
}

/// Every file below `d` (and the trash of the run): path → (size, content).
fn snapshot(d: &Path) -> BTreeMap<PathBuf, (u64, Vec<u8>)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![d.to_path_buf(), glib::user_data_dir().join("Trash")];
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(path),
                Ok(_) => {
                    let b = std::fs::read(&path).unwrap_or_default();
                    out.insert(path, (b.len() as u64, b));
                }
                Err(_) => {}
            }
        }
    }
    out
}

fn close_extra_windows(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
    let extra = || {
        gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .filter(|win| win != ed.window.upcast_ref::<gtk::Window>() && win.is_visible())
            .collect::<Vec<_>>()
    };
    if extra().is_empty() {
        return;
    }
    // round 28: a window that was just opened (GTK's file chooser) first
    // finishes setting itself up, then it is cancelled like by a person –
    // destroyed in the same turn it gave 7 Gtk-CRITICALs (gtk_box_remove)
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(300) {
        while glib::MainContext::default().iteration(false) {}
        std::thread::sleep(Duration::from_millis(5));
    }
    for win in extra() {
        #[allow(deprecated)]
        match win.downcast_ref::<gtk::Dialog>() {
            Some(dlg) => dlg.response(gtk::ResponseType::Cancel),
            None => win.close(),
        }
    }
    while glib::MainContext::default().iteration(false) {}
}

pub fn round26_checks(ed: &Rc<Editor>) {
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

    // ---- 9: "Kopie speichern unter" onto the tab's own file = a normal save
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let b = dir().join("cp");
        w(&b.join("q.txt"), "ORIGINAL\n");
        ed.settings.borrow_mut().backup_mode = 1;
        ed.open_file(gio::File::for_path(b.join("q.txt")), |r| {
            if let Ok(d) = r {
                put("q", &d);
            }
        });
        W::Until(Box::new(|| try_get("q").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("q");
        let mut e = d.buffer.end_iter();
        d.buffer.insert(&mut e, "GEÄNDERT\n");
        crate::actions24::write_copy(ed, &d, &gio::File::for_path(dir().join("cp/q.txt")));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("q");
        let b = dir().join("cp");
        let disk = std::fs::read_to_string(b.join("q.txt")).unwrap_or_default();
        let bak = std::fs::read_to_string(b.join("q.txt.bak")).unwrap_or_default();
        check("9-copy-onto-own-file-is-a-save", disk == "ORIGINAL\nGEÄNDERT\n" && !d.is_modified() && bak == "ORIGINAL\n", format!("disk {disk:?} modified {} bak {bak:?}", d.is_modified()));
        ed.settings.borrow_mut().backup_mode = 0;
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 5: sorting 100 000 lines – the window never stalls long
    s.push_back(Box::new(|ed| {
        let text: String = (0..100_000).map(|i| format!("zeile {:06}\n", (i * 7919) % 100_000)).collect();
        let d = doc(ed, &text, Eol::Lf);
        put("so", &d);
        ed.select_doc(&d);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("so");
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
        gap_reset();
        let t = Instant::now();
        crate::checks18::run(ed, "sort-lines");
        DONE.with(|c| c.set(t.elapsed().as_millis() as u32));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("so");
        let first = d.line_text(0);
        let ms = DONE.with(|c| c.get());
        // the debug build is several times slower than the release build
        // KLADDE_R26_SORT_MS: the limit for an optimised build (tools: profile "checkopt")
        // round 28: 200 ms also in the debug build – more than 50 000 lines are
        // sorted in a worker thread (the call and the window's pauses count)
        let limit: u128 = std::env::var("KLADDE_R26_SORT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
        check("5-sort-100000-lines", first == "zeile 000000" && (ms as u128) < limit && gap() < limit, format!("{ms} ms, longest pause {} ms (limit {limit}), first {first:?}", gap()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 3: -fullReadOnlySavingForbidden: nothing anywhere writes a file
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let b = dir().join("ro");
        w(&b.join("f.txt"), "zeile   \nzwei\t\n");
        w(&b.join("t.txt"), "trash me\n");
        w(&b.join("other/o1.txt"), "ersetzmich\n");
        crate::workspace::add_root(ed, &b);
        crate::document::set_full_readonly();
        crate::fileio::forbid_saving();
        for (f, k) in [("f.txt", "f"), ("t.txt", "t")] {
            ed.open_file(gio::File::for_path(b.join(f)), move |r| {
                if let Ok(d) = r {
                    put(k, &d);
                }
            });
        }
        W::Until(Box::new(|| try_get("f").is_some() && try_get("t").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        SNAP.with(|s| *s.borrow_mut() = snapshot(&dir().join("ro")));
        let b = dir().join("ro");
        // the writing commands directly
        std::env::set_var("KLADDE_TEST_CHOOSE", "trash");
        crate::tabmenu::trash_dialog(ed, &get("t"));
        let r1 = crate::workspace::rename(ed, &b.join("t.txt"), "neu.txt");
        let r2 = crate::workspace::new_file(ed, &b, "neu2.txt");
        let r3 = crate::workspace::new_folder(&b, "ordner");
        let r4 = crate::workspace::trash(&b.join("t.txt"));
        let r5 = crate::tabmenu::rename(ed, &get("f"), "f2.txt");
        let q = crate::searchcore::Query { text: "ersetzmich".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, ..Default::default() };
        let opts = crate::searchcore::FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: Vec::new() };
        crate::replaceui::preview(ed, b.clone(), q, "X".into(), opts);
        crate::export::export_to(ed, &get("f"), &gio::File::for_path(b.join("export.html")), false, |_| {});
        crate::actions24::write_copy(ed, &get("f"), &gio::File::for_path(b.join("kopie.txt")));
        let cfg = crate::backup::Config { mode: 1, dir: b.join("bk"), keep: 3, days: 0 };
        let r6 = crate::backup::make(&cfg, &b.join("f.txt"));
        eprintln!("kladde-r26: (direct calls: rename {r1:?} new {r2:?} folder {r3:?} trash {r4:?} tab rename {r5:?} backup {r6:?})");
        // then every command of the table on the read-only tab
        let mut all: Vec<&'static str> = crate::shortcuts::ACTIONS.iter().map(|(a, _, _)| *a).filter(|a| !a.starts_with("close") && !matches!(*a, "run-enable" | "print")).collect();
        // ("print": GTK's print dialog waits in a loop of its own for a person)
        all.extend(["tab-trash", "tab-rename", "tab-save", "tab-save-as"]);
        TODO.with(|t| *t.borrow_mut() = all);
        ed.select_doc(&get("f"));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        // a step that runs the commands in batches of 10, with the main loop between
        let left = TODO.with(|t| t.borrow().len());
        if left == 0 {
            return W::Ms(10);
        }
        for _ in 0..10 {
            let Some(a) = TODO.with(|t| t.borrow_mut().pop()) else { break };
            if let Some(d) = try_get("f") {
                ed.select_doc(&d);
            }
            eprintln!("kladde-r26: (command {a})");
            crate::checks18::run(ed, a);
            while glib::MainContext::default().iteration(false) {}
            close_extra_windows(ed);
        }
        W::Ms(20)
    }));
    // (the batch step again until all commands ran)
    for _ in 0..60 {
        s.push_back(Box::new(|ed| {
            for _ in 0..10 {
                let Some(a) = TODO.with(|t| t.borrow_mut().pop()) else { break };
                if let Some(d) = try_get("f") {
                    ed.select_doc(&d);
                }
                eprintln!("kladde-r26: (command {a})");
                crate::checks18::run(ed, a);
                while glib::MainContext::default().iteration(false) {}
                close_extra_windows(ed);
            }
            W::Ms(20)
        }));
    }
    s.push_back(Box::new(|ed| {
        close_extra_windows(ed);
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let before = SNAP.with(|s| s.borrow().clone());
        let after = snapshot(&dir().join("ro"));
        let changed: Vec<String> = before.keys().chain(after.keys()).filter(|p| before.get(*p) != after.get(*p)).map(|p| p.display().to_string()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let left = TODO.with(|t| t.borrow().len());
        check("3-no-command-writes-under-full-read-only", changed.is_empty() && left == 0, format!("{} commands left; changed {changed:?}", left));
        let _ = ed;
        W::Ms(100)
    }));

    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r26: done");
        crate::hold_screenshot(false);
    }));
}
