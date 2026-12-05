// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 37 (Korrekturrunde P: the GitHub issues #11–#21) in
//! the picture mode (debug builds, KLADDE_SCREENSHOT_ROUND37=<part>, inside
//! tools/isolated.sh). One part per issue where the window is needed:
//! fulldisk (#11, KLADDE_R37_DIR on a small tmpfs), clipboard (#12),
//! deleted (#13), readonly (#14), badutf8 (#16), rtl (#21).
#![allow(dead_code, unused_imports)]

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::macro_rec::Origin;
use crate::textio::{Enc, Eol};

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r37: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

/// The working folder: KLADDE_R37_DIR (a small tmpfs for "fulldisk") or the isolated data folder.
fn dir() -> PathBuf {
    let d = std::env::var("KLADDE_R37_DIR").map(PathBuf::from).unwrap_or_else(|_| glib::user_data_dir().join("kladde-checks").join("r37"));
    let _ = std::fs::create_dir_all(&d);
    d
}

thread_local! {
    static FLAG: Cell<u32> = const { Cell::new(0) };
}
fn flag() -> u32 {
    FLAG.with(|f| f.get())
}
fn set_flag(v: u32) {
    FLAG.with(|f| f.set(v));
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

/// The dialog on screen: heading, body and answer ids.
fn dialog(ed: &Editor) -> Option<(String, String, Vec<String>)> {
    let a = ed.window.visible_dialog()?.downcast::<adw::AlertDialog>().ok()?;
    let ids = ["cancel", "discard", "save", "save-as", "reload", "force", "keep", "ok", "overwrite", "close", "edit", "readonly", "utf8"]
        .iter()
        .filter(|id| a.has_response(id))
        .map(|s| s.to_string())
        .collect();
    Some((a.heading().unwrap_or_default().to_string(), a.body().to_string(), ids))
}

fn answer(ed: &Editor, id: &str) -> bool {
    match ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok()) {
        Some(a) => {
            a.emit_by_name::<()>("response", &[&id]);
            a.force_close();
            true
        }
        None => false,
    }
}

fn open(ed: &Rc<Editor>, key: &'static str, p: &Path) {
    ed.open_file(gio::File::for_path(p), move |r| match r {
        Ok(d) => put(key, &d),
        Err(e) => eprintln!("kladde-r37: open {key} ERR {e}"),
    });
}

fn is_open(ed: &Editor, k: &str) -> bool {
    try_get(k).is_some_and(|d| ed.docs.borrow().iter().any(|x| Rc::ptr_eq(x, &d)))
}

fn append(d: &crate::document::Document, s: &str) {
    let _ = d.edit(Origin::Command, |b| b.insert(&mut b.end_iter(), s));
}

fn hexes_close() {
    for _ in 0..40 {
        let Some(h) = crate::hexview::last() else { break };
        h.modified.set(false);
        h.window.close();
        if crate::hexview::last().is_some_and(|x| Rc::ptr_eq(&x, &h)) {
            break;
        }
    }
}

pub fn round37_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND37").unwrap_or_default();
    eprintln!("kladde-r37: part {part}");
    let s = match part.as_str() {
        "fulldisk" => fulldisk(),
        "clipboard" => clipboard(),
        "deleted" => deleted(),
        "readonly" => readonly(),
        "badutf8" => badutf8(),
        "mcperr" => mcperr(),
        "rtl" => rtl(),
        "about" => about(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r37: done");
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ #11 full disk

const OLD: usize = 200_000;

fn old_bytes() -> Vec<u8> {
    "OLD-".repeat(OLD / 4).into_bytes()
}

/// Fills the file system of `dir()` (the small tmpfs) up to the last byte.
fn fill() {
    use std::io::Write;
    if let Ok(mut f) = std::fs::File::create(dir().join("fill")) {
        let buf = vec![b'x'; 4096];
        while f.write_all(&buf).is_ok() {}
        let _ = f.write_all(b"x");
        let _ = f.sync_all();
    }
}

fn unfill() {
    let _ = std::fs::remove_file(dir().join("fill"));
}

fn describe(p: &Path) -> String {
    match std::fs::read(p) {
        Ok(b) => format!("size={} head={:?}", b.len(), String::from_utf8_lossy(&b[..b.len().min(8)])),
        Err(e) => format!("ERR {e}"),
    }
}

/// The dialog's body (or a toast-less "none") and closes it.
fn take_dialog(ed: &Editor) -> String {
    let d = dialog(ed).map(|(h, b, _)| format!("{h} | {b}")).unwrap_or_else(|| "no dialog".into());
    close_dialogs(ed);
    d
}

/// Whether the message tells the truth: "unchanged" exactly when the file is unchanged.
fn truthful(msg: &str, intact: bool) -> bool {
    let says_unchanged = msg.contains("unverändert") || msg.contains("unchanged");
    msg != "no dialog" && says_unchanged == intact
}

fn fulldisk() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = dir();
        eprintln!("kladde-r37: folder {}", d.display());
        for n in ["single.txt", "hard.txt", "target.txt", "copy.txt", "hex.bin", "sess.json", "proj.workspace"] {
            std::fs::write(d.join(n), old_bytes()).unwrap();
        }
        let _ = std::fs::hard_link(d.join("hard.txt"), d.join("hard2.txt"));
        let _ = std::os::unix::fs::symlink(d.join("target.txt"), d.join("link.txt"));
        open(ed, "s", &d.join("single.txt"));
        open(ed, "h", &d.join("hard.txt"));
        open(ed, "l", &d.join("link.txt"));
        W::Until(Box::new(|| ["s", "h", "l"].iter().all(|k| try_get(k).is_some())), 10_000)
    }));
    // normal file, hard link, symbolic link: Ctrl+S on a full disk
    for (k, name, other) in [("s", "single.txt", ""), ("h", "hard.txt", "hard2.txt"), ("l", "target.txt", "")] {
        s.push_back(Box::new(move |ed| {
            append(&get(k), &"NEU-".repeat(150_000));
            fill();
            set_flag(0);
            ed.save_doc(&get(k), |ok| set_flag(if ok { 1 } else { 2 }));
            W::Until(Box::new(|| flag() != 0), 20_000)
        }));
        s.push_back(Box::new(move |ed| {
            let msg = take_dialog(ed);
            let now = std::fs::read(dir().join(name)).unwrap_or_default();
            let intact = now == old_bytes() && (other.is_empty() || std::fs::read(dir().join(other)).unwrap_or_default() == old_bytes());
            check(
                &format!("11-full-disk-{name}-stays-intact"),
                flag() == 2 && intact && get(k).is_modified(),
                format!("saved={} modified={} disk {}", flag() == 1, get(k).is_modified(), describe(&dir().join(name))),
            );
            check(&format!("11-full-disk-{name}-message-is-true"), truthful(&msg, intact), msg.chars().take(300).collect::<String>().replace('\n', " "));
            unfill();
            // with room again it is saved – the link stays a link, both hard-linked names see it
            set_flag(0);
            ed.save_doc(&get(k), |ok| set_flag(if ok { 1 } else { 2 }));
            W::Until(Box::new(|| flag() != 0), 20_000)
        }));
        s.push_back(Box::new(move |ed| {
            let msg = take_dialog(ed);
            let now = std::fs::read(dir().join(name)).unwrap_or_default();
            let mut ok = flag() == 1 && now.ends_with(b"NEU-") && !get(k).is_modified();
            if !other.is_empty() {
                use std::os::unix::fs::MetadataExt;
                ok &= std::fs::read(dir().join(other)).unwrap_or_default() == now && std::fs::metadata(dir().join(name)).map(|m| m.nlink()).unwrap_or(0) == 2;
            }
            if k == "l" {
                ok &= std::fs::symlink_metadata(dir().join("link.txt")).is_ok_and(|m| m.file_type().is_symlink());
            }
            check(&format!("11-with-room-{name}-is-saved"), ok, format!("saved={} disk {} {msg}", flag() == 1, describe(&dir().join(name))));
            W::Ms(10)
        }));
    }
    // "Kopie speichern unter …" onto an existing file
    s.push_back(Box::new(|ed| {
        fill();
        crate::actions24::write_copy(ed, &get("s"), &gio::File::for_path(dir().join("copy.txt")));
        W::Until(Box::new(|| false), 1500)
    }));
    s.push_back(Box::new(|ed| {
        let msg = take_dialog(ed);
        let intact = std::fs::read(dir().join("copy.txt")).unwrap_or_default() == old_bytes();
        check("11-full-disk-copy-stays-intact", intact, describe(&dir().join("copy.txt")));
        check("11-full-disk-copy-message-is-true", truthful(&msg, intact), msg.chars().take(300).collect::<String>().replace('\n', " "));
        unfill();
        // the hex view of a file
        let _ = crate::hexview::open_path(ed, &dir().join("hex.bin"));
        W::Until(Box::new(|| crate::hexview::last().is_some()), 10_000)
    }));
    s.push_back(Box::new(|ed| {
        let h = crate::hexview::last().unwrap();
        h.set_cursor(10);
        h.put(0xEE);
        fill();
        set_flag(0);
        crate::hexview::commit_with_then(ed, &h, crate::hexview::Allow::default(), |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 20_000)
    }));
    s.push_back(Box::new(|ed| {
        let _ = take_dialog(ed);
        let intact = std::fs::read(dir().join("hex.bin")).unwrap_or_default() == old_bytes();
        check("11-full-disk-hex-stays-intact", flag() == 2 && intact, format!("saved={} disk {}", flag() == 1, describe(&dir().join("hex.bin"))));
        unfill();
        hexes_close();
        close_dialogs(ed);
        // the session file and the workspace file (Kladde++'s own atomic writes)
        fill();
        let r = crate::namedsession::save_to(ed, &dir().join("sess.json"));
        check("11-full-disk-session-file-stays-intact", r.is_err() && std::fs::read(dir().join("sess.json")).unwrap_or_default() == old_bytes(), format!("{:?} disk {}", r.as_ref().map(|_| "saved"), describe(&dir().join("sess.json"))));
        unfill();
        run(ed, "project-panel-1");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        let Some(p) = panel(0) else {
            check("11-full-disk-workspace-file-stays-intact", false, "no panel");
            return W::Ms(10);
        };
        add(&mut p.borrow_mut().ws, &[], PNode::Project { name: "Voll".repeat(20_000), children: vec![] });
        fill();
        let r = save(ed, 0, Some(dir().join("proj.workspace")));
        check(
            "11-full-disk-workspace-file-stays-intact",
            r.is_err() && std::fs::read(dir().join("proj.workspace")).unwrap_or_default() == old_bytes(),
            format!("{:?} disk {}", r.as_ref().map(|_| "saved"), describe(&dir().join("proj.workspace"))),
        );
        unfill();
        p.borrow_mut().ws.clear();
        p.borrow_mut().dirty = false;
        for k in ["s", "h", "l"] {
            get(k).buffer.set_modified(false);
            ed.close_doc(&get(k));
        }
        close_dialogs(ed);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #12 clipboard

thread_local! {
    static CLIP: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static NAMES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static BAD: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
const SECRET: &str = "GEHEIM-r37-Zwischenablage";

fn read_clip(ed: &Editor) {
    CLIP.with(|c| *c.borrow_mut() = None);
    ed.window.clipboard().read_text_async(None::<&gio::Cancellable>, |r| {
        let t = r.ok().flatten().map(|s| s.to_string()).unwrap_or_else(|| "<none>".into());
        CLIP.with(|c| *c.borrow_mut() = Some(t));
    });
}
fn clip() -> Option<String> {
    CLIP.with(|c| c.borrow().clone())
}

/// Every command of the window is tried through MCP's run_command (those MCP
/// refuses do nothing); after each one the system clipboard must still hold
/// the secret, and the document must not contain it.
fn clipboard() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let mut names: Vec<String> = ed.actions.list_actions().iter().map(|n| n.to_string()).collect();
        names.sort();
        eprintln!("kladde-r37: {} window commands", names.len());
        NAMES.with(|n| *n.borrow_mut() = names);
        ed.window.clipboard().set_text(SECRET);
        let d = doc(ed, "erste Zeile\nzweite Zeile\ndritte Zeile\n", Eol::Lf);
        put("c", &d);
        ed.select_doc(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let names = NAMES.with(|n| n.borrow().clone());
        let tried = Rc::new(Cell::new(0u32));
        let mut steps: VecDeque<S> = VecDeque::new();
        for name in names {
            let n2 = name.clone();
            let t2 = tried.clone();
            steps.push_back(Box::new(move |ed| {
                let d = get("c");
                d.set_initial_text("erste Zeile\nzweite Zeile\ndritte Zeile\n");
                if !d.bookmark_lines().contains(&0) {
                    d.toggle_bookmark(0);
                }
                d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.iter_at_offset(5));
                ed.select_doc(&d);
                let r = ed.mcp_simple("run_command", &serde_json::json!({ "command": n2 }));
                if r.is_ok() {
                    t2.set(t2.get() + 1);
                    eprintln!("kladde-r37: (ran {n2})");
                }
                W::Ms(150)
            }));
            let n3 = name.clone();
            steps.push_back(Box::new(move |ed| {
                close_dialogs(ed);
                if ed.current().is_some_and(|c| !Rc::ptr_eq(&c, &get("c"))) {
                    ed.select_doc(&get("c"));
                }
                if get("c").text().contains(SECRET) {
                    BAD.with(|b| b.borrow_mut().push(format!("{n3} read it into the document")));
                }
                read_clip(ed);
                W::Until(Box::new(|| clip().is_some()), 3000)
            }));
            let n4 = name;
            steps.push_back(Box::new(move |ed| {
                let c = clip().unwrap_or_default();
                if c != SECRET {
                    BAD.with(|b| b.borrow_mut().push(format!("{n4} wrote {:?}", c.chars().take(40).collect::<String>())));
                    ed.window.clipboard().set_text(SECRET);
                }
                W::Ms(5)
            }));
        }
        let t3 = tried.clone();
        steps.push_back(Box::new(move |ed| {
            let bad = BAD.with(|b| b.borrow().clone());
            check("12-no-mcp-command-touches-the-clipboard", bad.is_empty() && t3.get() > 50, format!("{} commands ran through MCP; {bad:?}", t3.get()));
            let d = get("c");
            d.buffer.set_modified(false);
            ed.close_doc(&d);
            W::Ms(10)
        }));
        let ed2 = ed.clone();
        go(ed2, steps, Box::new(|_| set_flag(9)));
        set_flag(0);
        W::Until(Box::new(|| flag() == 9), 300_000)
    }));
    s
}

// ------------------------------------------------------------------ #13 deleted outside

fn deleted() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let d = dir();
        std::fs::write(d.join("del-clean.txt"), "Nur noch im Editor\n").unwrap();
        std::fs::write(d.join("del-mod.txt"), "geaendert\n").unwrap();
        open(ed, "dc", &d.join("del-clean.txt"));
        open(ed, "dm", &d.join("del-mod.txt"));
        W::Until(Box::new(|| try_get("dc").is_some() && try_get("dm").is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        append(&get("dm"), "EDITOR");
        std::fs::remove_file(dir().join("del-clean.txt")).unwrap();
        std::fs::remove_file(dir().join("del-mod.txt")).unwrap();
        // the tab of the clean one is shown again (a tab switch checks the disk too)
        ed.select_doc(&get("dm"));
        ed.select_doc(&get("dc"));
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("dc");
        check("13-deleted-file-counts-as-missing", d.missing.get(), format!("missing={} modified={} notice={:?}", d.missing.get(), d.is_modified(), d.notice.get()));
        let path = dir().join("del-clean.txt").display().to_string();
        let kept = ed.build_session().is_some_and(|s| s.tabs.iter().any(|t| t.path.as_deref() == Some(path.as_str()) && t.text.as_deref() == Some("Nur noch im Editor\n")));
        check("13-session-keeps-the-text", kept, "");
        close_dialogs(ed);
        ed.close_doc(&d);
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let q = dialog(ed);
        check("13-closing-asks", q.is_some() && is_open(ed, "dc"), format!("{q:?} still open {}", is_open(ed, "dc")));
        // "Abbrechen": the tab stays
        answer(ed, "cancel");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        check("13-cancel-keeps-the-tab", is_open(ed, "dc"), "");
        close_dialogs(ed);
        if is_open(ed, "dc") {
            ed.close_doc(&get("dc"));
        }
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        answer(ed, "discard");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let last = ed.closed_tabs.borrow().last().map(|t| (t.uri.clone(), t.text.clone()));
        let ok = !is_open(ed, "dc") && last.as_ref().is_some_and(|(u, t)| u.as_deref().is_some_and(|u| u.ends_with("del-clean.txt")) && t.as_deref() == Some("Nur noch im Editor\n"));
        check("13-closed-tab-keeps-the-text", ok, format!("{last:?}"));
        // "Zuletzt geschlossenen Tab öffnen" brings the text back
        ed.reopen_closed_tab();
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let back = ed.docs.borrow().iter().find(|d| d.location().ends_with("del-clean.txt")).cloned();
        check("13-reopened-tab-has-the-text", back.as_ref().is_some_and(|d| d.text() == "Nur noch im Editor\n"), format!("{:?}", back.as_ref().map(|d| d.text())));
        close_dialogs(ed);
        let all: Vec<_> = ed.docs.borrow().clone();
        for d in &all {
            d.buffer.set_modified(false);
            d.missing.set(false);
            ed.close_doc(d);
        }
        close_dialogs(ed);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #14 read-only file

fn readonly() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        use std::os::unix::fs::PermissionsExt;
        let p = dir().join("nur-lesen.txt");
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644));
        std::fs::write(&p, "geschuetzt\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o444)).unwrap();
        open(ed, "ro", &p);
        W::Until(Box::new(|| try_get("ro").is_some()), 8000)
    }));
    s.push_back(Box::new(|_ed| {
        let d = get("ro");
        let notice = format!("{:?}", d.notice.get());
        check(
            "14-read-only-file-opens-read-only-with-a-notice",
            d.user_readonly.get() && notice == "NoWrite" && d.banner.is_revealed() && !d.view.is_editable(),
            format!("readonly={} notice={notice} banner={:?} editable={}", d.user_readonly.get(), d.banner.title(), d.view.is_editable()),
        );
        // "Trotzdem bearbeiten"
        d.banner.emit_by_name::<()>("button-clicked", &[]);
        W::Ms(200)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("ro");
        check("14-edit-anyway-unlocks", !d.user_readonly.get() && d.view.is_editable() && !d.banner.is_revealed(), format!("readonly={} editable={}", d.user_readonly.get(), d.view.is_editable()));
        append(&d, "X");
        set_flag(0);
        ed.save_doc(&d, |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 8000)
    }));
    s.push_back(Box::new(|_| W::Ms(300)));
    s.push_back(Box::new(|ed| {
        let q = dialog(ed);
        check("14-save-error-offers-save-as", flag() == 2 && q.as_ref().is_some_and(|(_, _, ids)| ids.iter().any(|i| i == "save-as")), format!("{q:?}"));
        answer(ed, "ok");
        close_dialogs(ed);
        let d = get("ro");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir().join("nur-lesen.txt"), std::fs::Permissions::from_mode(0o644));
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #16 UTF-8 with a broken byte

const BAD_UTF8: &[u8] = b"Gr\xc3\xbc\xc3\x9fe aus K\xc3\xb6ln \xff und mehr \xe2\x82\xac\n";

fn badutf8() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        std::fs::write(dir().join("bad.txt"), BAD_UTF8).unwrap();
        open(ed, "b", &dir().join("bad.txt"));
        W::Until(Box::new(|| try_get("b").is_some()), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("b");
        let notice = format!("{:?}", d.notice.get());
        check(
            "16-opened-as-utf8-with-a-notice",
            d.encoding.get() == Enc::Utf8 && d.text().starts_with("Grüße aus Köln") && notice == "RawBytes" && d.banner.is_revealed(),
            format!("enc={:?} notice={notice} text={:?} banner={:?}", d.encoding.get(), d.text().chars().take(30).collect::<String>(), d.banner.title()),
        );
        // a change that is undone by a second one: byte for byte the same file
        append(&d, "Z");
        let _ = d.edit(Origin::Command, |b| {
            let mut e = b.end_iter();
            let mut a = e;
            a.backward_char();
            b.delete(&mut a, &mut e);
        });
        set_flag(0);
        ed.save_doc(&d, |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 8000)
    }));
    s.push_back(Box::new(|ed| {
        let q = dialog(ed);
        if q.is_some() {
            answer(ed, "save");
            close_dialogs(ed);
        }
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let now = std::fs::read(dir().join("bad.txt")).unwrap_or_default();
        check("16-saved-byte-for-byte", now == BAD_UTF8, format!("{:02x?}", &now[..now.len().min(40)]));
        // typing: UTF-8 – the broken byte stays, nothing else changes
        let d = get("b");
        let _ = d.edit(Origin::Command, |b| b.insert(&mut b.start_iter(), "äöü "));
        set_flag(0);
        ed.save_doc(&d, |ok| set_flag(if ok { 1 } else { 2 }));
        W::Until(Box::new(|| flag() != 0), 8000)
    }));
    s.push_back(Box::new(|ed| {
        close_dialogs(ed);
        let now = std::fs::read(dir().join("bad.txt")).unwrap_or_default();
        let mut want = "äöü ".as_bytes().to_vec();
        want.extend_from_slice(BAD_UTF8);
        check("16-typed-text-is-utf8-and-the-byte-stays", now == want, format!("{:02x?}", &now[..now.len().min(48)]));
        let d = get("b");
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #19 MCP errors in English

thread_local! {
    static REPLIES: std::cell::RefCell<Vec<(String, Result<String, String>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// German in an MCP answer: umlauts, German quotes or common German words.
fn german(s: &str) -> bool {
    s.chars().any(|c| "äöüßÄÖÜ„“".contains(c))
        || [" nicht", "Datei", "Pfad", "gesperrt", "Bitte", "Ordner", "Verknüpfung", "Ungültig", "ungültig", "Zeitüberschreitung", "keine ", "Nicht ", "Ziel", "erlaubt"]
            .iter()
            .any(|w| s.contains(w))
}

fn mcperr() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        // a visible folder (the isolated data folder lies below the hidden ~/.cache)
        let d = mcp_dir();
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("nul.bin"), b"a\0b\0c\0d").unwrap();
        std::fs::write(d.join("ziel.txt"), "x").unwrap();
        let _ = std::fs::create_dir_all(d.join("unterordner"));
        let _ = std::fs::remove_file(d.join("verweis.txt"));
        let _ = std::os::unix::fs::symlink(d.join("ziel.txt"), d.join("verweis.txt"));
        std::fs::write(d.join(".versteckt.txt"), "x").unwrap();
        ed.set_mcp_mode(2);
        ed.settings.borrow_mut().mcp_folders = vec![d.display().to_string()];
        let dd = d.display().to_string();
        let ro = doc(ed, "nur lesen\n", Eol::Lf);
        ro.user_readonly.set(true);
        ro.sync_editable();
        put("ro", &ro);
        let calls: Vec<(&str, serde_json::Value)> = vec![
            ("open_file", serde_json::json!({ "path": "relativ/x.txt" })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/../x.txt") })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/.versteckt.txt") })),
            ("open_file", serde_json::json!({ "path": "/proc/self/status" })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/fehlt.txt") })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/verweis.txt") })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/unterordner") })),
            ("open_file", serde_json::json!({ "path": format!("{dd}/nul.bin") })),
            ("list_directory", serde_json::json!({ "path": "/etc" })),
            ("save_document", serde_json::json!({ "document_id": ro.id, "path": format!("{dd}/neu.txt") })),
            ("compare_documents", serde_json::json!({ "document_id": ro.id, "other_path": "/etc/hostname" })),
            ("read_document", serde_json::json!({ "document_id": 99999 })),
            ("set_language", serde_json::json!({ "language": "gibt-es-nicht" })),
            ("run_command", serde_json::json!({ "command": "quit" })),
            ("find", serde_json::json!({ "document_id": ro.id, "query": "(1", "regex": true })),
        ];
        REPLIES.with(|r| r.borrow_mut().clear());
        for (name, args) in calls {
            let label = format!("{name} {}", args.get("path").or(args.get("other_path")).or(args.get("command")).map(|v| v.to_string()).unwrap_or_default());
            ed.mcp_call_for_checks(name, &args, move |r| {
                REPLIES.with(|x| x.borrow_mut().push((label, r.map(|v| v.to_string()))));
            });
        }
        W::Until(Box::new(|| REPLIES.with(|r| r.borrow().len()) >= 15), 20_000)
    }));
    s.push_back(Box::new(|ed| {
        let replies = REPLIES.with(|r| r.borrow().clone());
        let mut bad = Vec::new();
        let mut errors = 0;
        for (label, r) in &replies {
            match r {
                Err(e) => {
                    errors += 1;
                    eprintln!("kladde-r37: (mcp {label}: {e})");
                    if german(e) {
                        bad.push(format!("{label}: {e}"));
                    }
                }
                Ok(v) => eprintln!("kladde-r37: (mcp {label}: ok {})", v.chars().take(80).collect::<String>()),
            }
        }
        check("19-mcp-errors-are-english", bad.is_empty() && errors >= 14, format!("{errors} errors of {}; German: {bad:?}", replies.len()));
        close_dialogs(ed);
        let d = get("ro");
        d.user_readonly.set(false);
        d.buffer.set_modified(false);
        ed.close_doc(&d);
        let _ = std::fs::remove_dir_all(mcp_dir());
        W::Ms(100)
    }));
    s
}

fn mcp_dir() -> PathBuf {
    PathBuf::from(format!("/var/tmp/kladde-r37mcp-{}", std::process::id()))
}

// ------------------------------------------------------------------ #21 Arabic: right to left

/// The horizontal centre of `w` in the window (None: not shown).
fn centre_x(ed: &Editor, w: &impl IsA<gtk::Widget>) -> Option<f32> {
    if !w.as_ref().is_mapped() {
        return None;
    }
    w.as_ref().compute_bounds(&ed.window).map(|b| b.x() + b.width() / 2.0)
}

fn find_type(root: &gtk::Widget, t: glib::Type) -> Option<gtk::Widget> {
    if root.type_().is_a(t) {
        return Some(root.clone());
    }
    let mut c = root.first_child();
    while let Some(w) = c {
        if let Some(f) = find_type(&w, t) {
            return Some(f);
        }
        c = w.next_sibling();
    }
    None
}

fn rtl() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        eprintln!("kladde-r37: language {} default direction {:?}", crate::i18n::language(), gtk::Widget::default_direction());
        let d = doc(ed, "fn main() {\n    println!(\"hello\");\n}\n", Eol::Lf);
        put("t", &d);
        ed.select_doc(&d);
        let d2 = doc(ed, "zweiter Tab\n", Eol::Lf);
        put("t2", &d2);
        ed.select_doc(&d);
        ed.split.set_show_sidebar(true);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let w = ed.window.width() as f32;
        let half = w / 2.0;
        check("21-arabic-catalog-and-rtl-default", crate::i18n::language() == "ar" && gtk::Widget::default_direction() == gtk::TextDirection::Rtl, format!("{} {:?}", crate::i18n::language(), gtk::Widget::default_direction()));
        // header bar: the main menu (packed at the end) sits on the LEFT in RTL
        let menu = centre_x(ed, &ed.main_menu_button);
        check("21-header-bar-mirrored", menu.is_some_and(|x| x < half), format!("main menu at {menu:?} of {w}"));
        // status bar: the position (start) on the right, the encoding (end) on the left
        let (pos, enc) = (centre_x(ed, &ed.st_position), centre_x(ed, &ed.st_encoding));
        check("21-status-bar-mirrored", pos.is_some_and(|x| x > half) && enc.is_some_and(|x| x < half), format!("position at {pos:?}, encoding at {enc:?} of {w}"));
        // sidebar on the right
        let side = centre_x(ed, &ed.side_stack);
        check("21-sidebar-on-the-right", side.is_some_and(|x| x > half), format!("sidebar at {side:?} of {w}"));
        // tab bar: right to left (the first tab on the right)
        let bar = find_type(ed.window.upcast_ref(), adw::TabBar::static_type());
        check("21-tab-bar-rtl", bar.as_ref().is_some_and(|b| b.direction() == gtk::TextDirection::Rtl), format!("{:?}", bar.as_ref().map(|b| b.direction())));
        // the text view stays left to right (code), its line numbers on the left
        let d = get("t");
        let v = centre_x(ed, &d.view);
        check("21-text-view-stays-ltr", d.view.direction() == gtk::TextDirection::Ltr, format!("{:?} at {v:?}", d.view.direction()));
        run(ed, "about");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let dlg = ed.window.visible_dialog();
        check("21-dialog-rtl", dlg.as_ref().is_some_and(|d| d.direction() == gtk::TextDirection::Rtl), format!("{:?}", dlg.as_ref().map(|d| d.direction())));
        close_dialogs(ed);
        // a question dialog: its answers right to left
        let d = get("t2");
        append(&d, "x");
        ed.close_doc(&d);
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let q = ed.window.visible_dialog();
        let words = q.as_ref().and_then(|d| d.downcast_ref::<adw::AlertDialog>().map(|a| a.heading().unwrap_or_default().to_string()));
        check("21-question-in-arabic-and-rtl", q.as_ref().is_some_and(|d| d.direction() == gtk::TextDirection::Rtl) && words.as_ref().is_some_and(|h| h.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))), format!("{words:?}"));
        answer(ed, "cancel");
        close_dialogs(ed);
        for k in ["t", "t2"] {
            let d = get(k);
            d.buffer.set_modified(false);
        }
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #23 release (0.3.0 since issue #50)

/// Issue #23: the About dialog shows the version of Cargo.toml.
fn about() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        run(ed, "about");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let v = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AboutDialog>().ok()).map(|a| a.version().to_string());
        check("23-about-shows-the-version", v.as_deref() == Some(env!("CARGO_PKG_VERSION")) && v.as_deref() == Some("0.3.0"), format!("{v:?}"));
        W::Ms(300)
    }));
    s
}
