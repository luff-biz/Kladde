// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of Paket H in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND29=<part>, inside tools/isolated.sh): udl (1),
//! styles (2), hex and hexbig (3), json (4), projects (5), ctxmenu (6),
//! print (7), debug (8).

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r29: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r29");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn w(p: &Path, s: &[u8]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, s);
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0)
}

thread_local! {
    static MAXGAP: Cell<u128> = const { Cell::new(0) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static PEAK: Cell<u64> = const { Cell::new(0) };
    static BASE: Cell<u64> = const { Cell::new(0) };
}
fn gap() -> u128 {
    MAXGAP.with(|m| m.get())
}
fn gap_reset() {
    MAXGAP.with(|m| m.set(0));
    LAST.with(|l| l.set(Some(Instant::now())));
    let r = rss_kb();
    PEAK.with(|p| p.set(r));
    BASE.with(|b| b.set(r));
}
fn grow_mb() -> u64 {
    PEAK.with(|p| p.get()).saturating_sub(BASE.with(|b| b.get())) / 1024
}

/// Every action of a menu model (all levels).
fn menu_actions(m: &gio::MenuModel, out: &mut Vec<String>) {
    for i in 0..m.n_items() {
        if let Some(a) = m.item_attribute_value(i, "action", None).and_then(|v| v.get::<String>()) {
            out.push(a);
        }
        for link in ["section", "submenu"] {
            if let Some(sub) = m.item_link(i, link) {
                menu_actions(&sub, out);
            }
        }
    }
}

fn close_dialogs(ed: &Editor) {
    while let Some(d) = ed.window.visible_dialog() {
        d.force_close();
    }
}

pub fn round29_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_millis(10), || {
        let now = Instant::now();
        if let Some(l) = LAST.with(|x| x.get()) {
            MAXGAP.with(|m| m.set(m.get().max(now.duration_since(l).as_millis())));
        }
        LAST.with(|x| x.set(Some(now)));
        let r = rss_kb();
        PEAK.with(|p| p.set(p.get().max(r)));
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND29").unwrap_or_default();
    eprintln!("kladde-r29: part {part}");
    let s = match part.as_str() {
        "udl" => udl(),
        "styles" => styles(),
        "hex" => hex(),
        "hexbig" => hexbig(),
        "json" => json(),
        "projects" => projects(),
        "ctxmenu" => ctxmenu(),
        "print" => print(),
        "debug" => debug(),
        "menus" => menus(),
        _ => VecDeque::new(),
    };
    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r29: done");
        crate::hold_screenshot(false);
    }));
}

// ------------------------------------------------------------------ the commands are reachable
fn menus() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let new = ["udl-editor", "style-configurator", "hex-view", "json-tree", "project-panel-1", "project-panel-2", "project-panel-3", "context-menu-config", "print-settings", "debug-info"];
        let mut acts = Vec::new();
        menu_actions(crate::menus::main_menu(0).upcast_ref(), &mut acts);
        let mut bar = Vec::new();
        menu_actions(crate::menubar::model().upcast_ref(), &mut bar);
        let missing: Vec<&str> = new.iter().filter(|a| !acts.contains(&format!("win.{a}")) || !bar.contains(&format!("win.{a}")) || ed.actions.lookup_action(a).is_none() || !crate::shortcuts::ACTIONS.iter().any(|(x, _, _)| x == *a)).copied().collect();
        check("0-new-commands-in-menus-bar-palette", missing.is_empty(), format!("missing {missing:?}"));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 1 UDL editor
fn udl() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, "begin x\n  wert 42 // kommentar\nend\n", Eol::Lf);
        put("d", &d);
        ed.select_doc(&d);
        crate::udleditor::dialog(ed, None);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let r = crate::udleditor::change(ed, |u| {
            u.name = "Prüfsprache".into();
            u.exts = vec!["pruef".into()];
            u.keywords[0] = vec!["begin".into(), "end".into()];
            u.line_comments = vec!["//".into()];
            u.fold.open2 = vec!["begin".into()];
            u.fold.close2 = vec!["end".into()];
            u.styles.insert("keywords1".into(), crate::udl::Style { fg: Some("#ff0000".into()), bold: true, ..Default::default() });
        });
        let id = r.clone().unwrap_or_default();
        let d = get("d");
        let lang = d.language_id().unwrap_or_default();
        check("1-udl-made-and-previewed", r.is_ok() && lang == id && id.starts_with("udl-"), format!("{r:?}, language of the document {lang:?}"));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        // the keyword is coloured in the document (the highlighting has the udl style)
        let d = get("d");
        let it = d.buffer.start_iter();
        d.buffer.ensure_highlight(&d.buffer.start_iter(), &d.buffer.end_iter());
        let names: Vec<String> = it.tags().iter().filter_map(|t| t.name().map(|n| n.to_string())).collect();
        let coloured = it.tags().iter().any(|t| t.is_foreground_set());
        check("1-udl-keyword-highlighted", coloured, format!("tags at „begin“: {names:?}"));
        // invalid input: an expression GLib refuses is not written, a message says why
        let before = crate::udleditor::current().map(|(u, _)| u.keywords[2].clone());
        let bad = crate::udleditor::change(ed, |u| u.keywords[1] = (0..120_000).map(|i| format!("w{i}")).collect());
        check("1-udl-limits-refused", bad.as_ref().is_err_and(|e| e.contains("Zu viele")), format!("{bad:?} {before:?}"));
        let _ = crate::udleditor::change(ed, |u| u.keywords[1].clear());
        // export (Notepad++ format) and import back
        let (u, id) = crate::udleditor::current().unwrap_or_default();
        let p = dir().join("export.xml");
        w(&p, crate::udl::to_xml(&u).as_bytes());
        let back = crate::udl::parse(&std::fs::read_to_string(&p).unwrap_or_default()).ok().and_then(|v| v.into_iter().next());
        check("1-udl-export-reads-back", back.as_ref().is_some_and(|b| b.keywords[0] == u.keywords[0] && b.styles == u.styles && b.exts == u.exts), format!("id {id:?}"));
        // rename: the id follows, the language in the menu too
        let r = crate::udleditor::change(ed, |u| u.name = "Prüfsprache Zwei".into());
        let ok = r.as_ref().is_ok_and(|n| Some(n) != id.as_ref() && crate::udl::stored().iter().any(|s| s.id == *n) && !crate::udl::stored().iter().any(|s| Some(&s.id) == id.as_ref()));
        check("1-udl-renamed", ok, format!("{r:?}"));
        close_dialogs(ed);
        // the extension: a file *.pruef gets the language
        let f = dir().join("datei.pruef");
        w(&f, b"begin\nend\n");
        ed.open_file(gio::File::for_path(&f), |r| {
            if let Ok(d) = r {
                put("f", &d);
            }
        });
        W::Until(Box::new(|| try_get("f").is_some()), 5000)
    }));
    s.push_back(Box::new(|_| {
        let l = get("f").language_id().unwrap_or_default();
        check("1-udl-extension", l.starts_with("udl-pr"), l);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 2 style configurator
fn styles() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, "int x = 1; /* c */\n", Eol::Lf);
        ed.set_language(Some(&d), "c");
        put("d", &d);
        ed.select_doc(&d);
        crate::stylecfg::dialog_for(ed, Some("c".into()));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let listed = crate::stylecfg::listed();
        let all: Vec<String> = crate::udl::manager().language("c").map(|l| l.style_ids().iter().map(|x| x.to_string()).collect()).unwrap_or_default();
        let missing: Vec<&String> = all.iter().filter(|x| !listed.contains(x)).collect();
        check("2-all-style-classes-of-the-language", !all.is_empty() && missing.is_empty() && listed.contains(&"c:comment".to_string()), format!("{} listed, {} in the language, missing {missing:?}", listed.len(), all.len()));
        close_dialogs(ed);
        crate::stylecfg::dialog(ed);
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let g = crate::stylecfg::listed();
        let want = ["text", "selection", "current-line", "right-margin", "line-numbers", "kladde:guides", "bracket-match", "kladde:smart", "kladde:mark1", "kladde:mark5", "kladde:bookmark", "kladde:change-modified"];
        let missing: Vec<&str> = want.iter().filter(|x| !g.contains(&x.to_string())).copied().collect();
        check("2-global-styles", missing.is_empty(), format!("missing {missing:?}"));
        close_dialogs(ed);
        // a language style with colour and size, the smart highlight colour, the change history colour
        let base = crate::stylecfg::base_scheme(ed);
        let mut m: BTreeMap<String, crate::stylecfg::Attr> = BTreeMap::new();
        m.insert("c:comment".into(), crate::stylecfg::Attr { fg: Some("#00aa00".into()), scale: Some(1.5), ..Default::default() });
        m.insert("kladde:smart".into(), crate::stylecfg::Attr { bg: Some("#0000ff".into()), ..Default::default() });
        m.insert("kladde:change-modified".into(), crate::stylecfg::Attr { bg: Some("#112233".into()), ..Default::default() });
        let r = crate::stylecfg::store(ed, &base, &m);
        let d = get("d");
        let sc = d.buffer.style_scheme();
        let c = sc.as_ref().and_then(|s| s.style("c:comment"));
        let fg = c.as_ref().and_then(|st| st.foreground()).map(|x| x.to_string());
        let scale = c.as_ref().map(|st| st.property::<Option<String>>("scale")).unwrap_or_default();
        let smart = d.buffer.tag_table().lookup("kladde-smart").and_then(|t| t.background_rgba()).map(|c| (c.blue() * 255.0).round() as u8);
        let ch = crate::changehist::colour_of(crate::changehist::State::Modified).map(|c| (c.red() * 255.0).round() as u8);
        check("2-language-style-size-and-kladde-colours", r.is_ok() && fg.as_deref() == Some("#00aa00") && scale.is_some() && smart == Some(255) && ch == Some(0x11), format!("{r:?} fg {fg:?} scale {scale:?} smart blue {smart:?} change red {ch:?}"));
        // global foreground: every style shows the default's colour
        ed.settings.borrow_mut().custom_global.insert(base.clone(), (true, false));
        let r = crate::stylecfg::store(ed, &base, &m);
        let sc = get("d").buffer.style_scheme();
        let text = sc.as_ref().and_then(|s| s.style("text")).and_then(|s| s.foreground()).map(|x| x.to_string());
        let kw = sc.as_ref().and_then(|s| s.style("def:keyword")).and_then(|s| s.foreground()).map(|x| x.to_string());
        check("2-global-foreground", r.is_ok() && kw.is_some() && kw == text, format!("default {text:?}, keyword {kw:?}"));
        ed.settings.borrow_mut().custom_global.remove(&base);
        // copy as a scheme of its own: it is chosen
        let c = crate::stylecfg::copy_scheme(ed, &base, "Meine Farben");
        let chosen = ed.settings.borrow().scheme.clone();
        check("2-copy-scheme", c.as_ref().is_ok_and(|id| *id == chosen && sourceview5::StyleSchemeManager::default().scheme(id).is_some()), format!("{c:?} chosen {chosen:?}"));
        // reset
        let _ = crate::stylecfg::store(ed, &crate::stylecfg::base_scheme(ed), &BTreeMap::new());
        ed.settings.borrow_mut().scheme = String::new();
        let _ = crate::stylecfg::store(ed, &base, &BTreeMap::new());
        let back = get("d").buffer.style_scheme().and_then(|s| s.style("c:comment")).and_then(|st| st.foreground()).map(|x| x.to_string());
        check("2-reset", back.as_deref() != Some("#00aa00"), format!("{back:?}"));
        // a further extension for a language
        ed.settings.borrow_mut().lang_exts.insert("c".into(), vec!["meinc".into()]);
        let f = dir().join("x.meinc");
        w(&f, b"int a;\n");
        ed.open_file(gio::File::for_path(&f), |r| {
            if let Ok(d) = r {
                put("f", &d);
            }
        });
        W::Until(Box::new(|| try_get("f").is_some()), 5000)
    }));
    s.push_back(Box::new(|_| {
        let l = get("f").language_id().unwrap_or_default();
        check("2-extension-per-language", l == "c", l);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 3 hex view
fn hex() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, "Hallo ä\n", Eol::Lf);
        put("d", &d);
        ed.select_doc(&d);
        run(ed, "hex-view");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let Some(h) = crate::hexview::last() else {
            check("3-hex-of-a-document", false, "no window");
            return W::Ms(10);
        };
        let b = h.bytes.borrow().clone();
        check("3-hex-of-a-document", b == "Hallo ä\n".as_bytes(), format!("{b:02x?}"));
        // "Hallo" → "Hullo": byte 1 = 0x75, applied to the text
        h.set_cursor(1);
        h.put(0x75);
        let r = crate::hexview::commit(ed, &h);
        let t = get("d").text();
        check("3-hex-edit-applied", r.is_ok() && t == "Hullo ä\n", format!("{r:?} {t:?}"));
        // invalid UTF-8 is not applied
        h.set_cursor(6);
        h.put(0xff);
        let r = crate::hexview::commit(ed, &h);
        check("3-hex-invalid-text-refused", r.is_err() && get("d").text() == "Hullo ä\n", format!("{r:?}"));
        h.modified.set(false);
        h.window.close();
        // a binary file: "Als Hex öffnen" from the question; saving unchanged is byte-identical
        let bin: Vec<u8> = (0u8..=255).chain([0, 0, 0xff, 0xfe, 0x1a]).collect();
        w(&dir().join("bin.dat"), &bin);
        std::env::set_var("KLADDE_TEST_CHOOSE", "hex");
        ed.open_file(gio::File::for_path(dir().join("bin.dat")), |_| {});
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let Some(h) = crate::hexview::last().filter(|h| matches!(&h.source, crate::hexview::Source::File(p) if p.ends_with("bin.dat"))) else {
            check("3-binary-opens-as-hex", false, "no hex window for bin.dat");
            return W::Ms(10);
        };
        let bin: Vec<u8> = (0u8..=255).chain([0, 0, 0xff, 0xfe, 0x1a]).collect();
        check("3-binary-opens-as-hex", *h.bytes.borrow() == bin, "");
        let r = crate::hexview::commit(ed, &h);
        let same = std::fs::read(dir().join("bin.dat")).unwrap_or_default() == bin;
        // one byte changed, one inserted, one deleted – exactly that on disk
        h.set_cursor(0);
        h.put(0xAB);
        h.set_cursor(10);
        h.insert_byte(0x99);
        h.set_cursor(20);
        h.delete_byte();
        let r2 = crate::hexview::commit(ed, &h);
        let mut want = bin.clone();
        want[0] = 0xAB;
        want.insert(10, 0x99);
        want.remove(20);
        let disk = std::fs::read(dir().join("bin.dat")).unwrap_or_default();
        check("3-binary-round-trip-byte-identical", r.is_ok() && same && r2.is_ok() && disk == want, format!("{r:?} {r2:?} unchanged same {same}"));
        // search and go to an offset
        let f = h.search(&[0xff, 0xfe]);
        h.set_cursor(crate::hexview::parse_offset("0x10").unwrap_or(0));
        check("3-search-and-offset", f == Some(258) && h.cursor.get() == 16, format!("{f:?} {}", h.cursor.get()));
        h.set_width(32);
        check("3-row-width", h.width.get() == 32, "");
        h.window.close();
        W::Ms(10)
    }));
    s
}

fn hexbig() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let p = dir().join("big.bin");
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&p).unwrap();
            let chunk: Vec<u8> = (0..1024 * 1024).map(|i| (i * 31 % 256) as u8).collect();
            for _ in 0..100 {
                let _ = f.write_all(&chunk);
            }
        }
        gap_reset();
        let r = crate::hexview::open_path(ed, &p);
        if r.is_err() {
            check("3-hex-100mb", false, format!("{:?}", r.err()));
        }
        W::Ms(1500)
    }));
    s.push_back(Box::new(|_| {
        let Some(h) = crate::hexview::last() else { return W::Ms(10) };
        // to the end and back
        let n = h.bytes.borrow().len();
        h.set_cursor(n - 1);
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        let Some(h) = crate::hexview::last() else { return W::Ms(10) };
        let n = h.bytes.borrow().len();
        check("3-hex-100mb", n == 100 * 1024 * 1024 && grow_mb() < 300 && gap() < 500, format!("{} MB, peak +{} MB, longest pause {} ms", n >> 20, grow_mb(), gap()));
        h.window.close();
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 4 JSON tree
fn json() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let p = dir().join("daten.json");
        w(&p, "{\n  \"name\": \"Kladde++\",\n  \"liste\": [1, 2, {\"tief\": true}],\n  \"leer\": null\n}\n".as_bytes());
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("j", &d);
            }
        });
        W::Until(Box::new(|| try_get("j").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        ed.select_doc(&get("j"));
        run(ed, "json-tree");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let t = crate::jsontree::current_tree();
        let n = t.as_ref().map(|t| t.nodes.len()).unwrap_or(0);
        check("4-json-tree-shown", n == 8 && crate::jsontree::rows() >= 1, format!("{n} nodes, {} rows", crate::jsontree::rows()));
        // a click on "tief" jumps there; its path
        if let Some(t) = &t {
            if let Some(k) = t.nodes.iter().position(|x| x.key.as_deref() == Some("tief")) {
                crate::jsontree::jump_to(ed, k);
                let d = get("j");
                let line = d.cursor_iter().line();
                check("4-json-jump-and-path", line == 2 && crate::jsontree::path(t, k) == "$.liste[2].tief", format!("line {line}, {}", crate::jsontree::path(t, k)));
            }
        }
        // invalid JSON: the error's place
        let d = get("j");
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| b.insert(&mut b.iter_at_line(2).unwrap(), "  x\n"));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let t = crate::jsontree::current_tree();
        let err = t.as_ref().and_then(|t| t.nodes.first()).is_some_and(|n| n.value.starts_with(crate::i18n::t("Fehler: ").trim_end()) || n.value.contains("Fehler") || n.value.contains("Error"));
        check("4-json-error-place", err, format!("{:?}", t.as_ref().and_then(|t| t.nodes.first()).map(|n| n.value.clone())));
        // a big document: read in a thread, the window never waits long
        let big = format!("[\n{}\n]\n", (0..150_000).map(|i| format!("  {{\"id\": {i}, \"name\": \"n{i}\"}}")).collect::<Vec<_>>().join(",\n"));
        let d = doc(ed, &big, Eol::Lf);
        ed.set_language(Some(&d), "json");
        ed.select_doc(&d);
        gap_reset();
        crate::jsontree::schedule(ed);
        W::Ms(4000)
    }));
    s.push_back(Box::new(|_| {
        let n = crate::jsontree::current_tree().map(|t| t.nodes.len()).unwrap_or(0);
        check("4-json-big-without-stall", n == crate::jsontree::MAX_NODES && gap() < 300, format!("{n} nodes, longest pause {} ms", gap()));
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 5 project panels
fn projects() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        run(ed, "project-panel-1");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        use crate::projects::*;
        let base = dir().join("proj");
        w(&base.join("src/a.c"), b"int a;\n");
        w(&base.join("src/b.c"), b"int b;\n");
        w(&base.join("README"), b"x\n");
        let Some(p) = panel(0) else {
            check("5-project-panel", false, "no panel");
            return W::Ms(10);
        };
        {
            let mut pb = p.borrow_mut();
            add(&mut pb.ws, &[], PNode::Project { name: "Demo".into(), children: vec![] });
            add(&mut pb.ws, &[0], PNode::Folder { name: "Quellen".into(), children: vec![] });
            add(&mut pb.ws, &[0, 0], PNode::File { path: base.join("src/a.c") });
            let mut budget = 100;
            add(&mut pb.ws, &[0], from_dir(&base, &mut budget));
            add(&mut pb.ws, &[0], PNode::File { path: base.join("README") });
            move_into(&mut pb.ws, &[0, 2], &[0, 0]);
            rename(&mut pb.ws, &[0, 0], "Code");
        }
        redraw(0);
        let file = base.join("demo.workspace");
        let r = save(ed, 0, Some(file.clone()));
        let xml = std::fs::read_to_string(&file).unwrap_or_default();
        check("5-workspace-saved-notepad-format", r.is_ok() && xml.contains("<NotepadPlus>") && xml.contains("<Folder name=\"Code\">") && xml.contains("<File name=\"src/a.c\" />"), format!("{r:?}\n{xml}"));
        // (round 31: a workspace is read in a worker thread – it comes a moment later)
        let loaded = load(ed, 1, &file);
        eprintln!("kladde-r29: (load {loaded:?})");
        // the file system is untouched by renaming in the project
        check("5-rename-only-in-the-project", base.join("src/a.c").exists() && !base.join("Code").exists(), "");
        let files = p.borrow().ws.first().and_then(|x| x.children().cloned()).map(|c| c.len()).unwrap_or(0);
        check("5-project-tree", files == 2, format!("{files} entries in the project"));
        W::Until(Box::new(|| crate::projects::panel(1).is_some_and(|q| q.borrow().file.is_some())), 10_000)
    }));
    s.push_back(Box::new(|_ed| {
        use crate::projects::*;
        let same = match (panel(0), panel(1)) {
            (Some(a), Some(b)) => a.borrow().ws == b.borrow().ws,
            _ => false,
        };
        check("5-workspace-loaded-in-panel-2", same, "");
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 6 context menu
fn ctxmenu() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, "text\n", Eol::Lf);
        put("d", &d);
        use crate::ctxmenu::Item;
        ed.settings.borrow_mut().run_enabled = false;
        ed.settings.borrow_mut().run_commands.push(crate::settings::SavedCommand { name: "Befehl".into(), command: "true".into(), ..Default::default() });
        ed.settings.borrow_mut().context_menu = Some(vec![
            Item::Command { action: "save".into() },
            Item::Separator,
            Item::Submenu { label: "Mehr".into(), items: vec![Item::Command { action: "uppercase".into() }, Item::Command { action: "run-enable".into() }] },
            Item::Run { index: 0 },
        ]);
        crate::ctxmenu::refresh();
        let mut acts = Vec::new();
        if let Some(m) = d.view.extra_menu() {
            menu_actions(&m, &mut acts);
        }
        let ok = acts.contains(&"win.save".to_string()) && acts.contains(&"win.uppercase".to_string()) && !acts.iter().any(|a| a.contains("run-")) && !acts.contains(&"win.mark-dialog".to_string());
        check("6-own-context-menu", ok, format!("{acts:?}"));
        // with Ausführen on, the saved command is offered (through its own action)
        ed.settings.borrow_mut().run_enabled = true;
        crate::ctxmenu::refresh();
        let mut acts = Vec::new();
        if let Some(m) = d.view.extra_menu() {
            menu_actions(&m, &mut acts);
        }
        check("6-run-entry-only-with-run-on", acts.contains(&"win.run-saved".to_string()) && !acts.contains(&"win.run-enable".to_string()), format!("{acts:?}"));
        ed.settings.borrow_mut().run_enabled = false;
        ed.settings.borrow_mut().context_menu = None;
        crate::ctxmenu::refresh();
        let mut acts = Vec::new();
        if let Some(m) = d.view.extra_menu() {
            menu_actions(&m, &mut acts);
        }
        check("6-reset-to-kladdes-menu", acts.contains(&"win.mark-dialog".to_string()) && acts.contains(&"win.toggle-comment".to_string()), format!("{} entries", acts.len()));
        run(ed, "context-menu-config");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let shown = ed.window.visible_dialog().is_some();
        check("6-preferences-page", shown, "");
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 7 printing
fn print() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let d = doc(ed, "int x; /* comment */\n", Eol::Lf);
        ed.set_language(Some(&d), "c");
        put("d", &d);
        {
            let mut st = ed.settings.borrow_mut();
            st.print_header = ["$(FILE_NAME)".into(), String::new(), "$(SHORT_DATE)".into()];
            st.print_footer = [String::new(), "Seite $(CURRENT_PRINTING_PAGE)/$(TOTAL_PAGES)".into(), String::new()];
            st.print_margins = [20.0, 10.0, 25.0, 5.0];
            st.print_colour_mode = 1;
            st.print_line_numbers = false;
        }
        let (c, copy) = crate::printing::compositor_for(ed, &d);
        let ok = c.print_line_numbers() == 0 && !c.is_highlight_syntax() && (c.top_margin(gtk::Unit::Mm) - 20.0).abs() < 0.01 && (c.left_margin(gtk::Unit::Mm) - 25.0).abs() < 0.01 && c.is_print_header() && c.is_print_footer() && copy.is_none();
        check("7-print-settings-reach-the-compositor", ok, format!("numbers {} highlight {} top {:.1} left {:.1}", c.print_line_numbers(), c.is_highlight_syntax(), c.top_margin(gtk::Unit::Mm), c.left_margin(gtk::Unit::Mm)));
        ed.settings.borrow_mut().print_colour_mode = 2;
        let (c, copy) = crate::printing::compositor_for(ed, &d);
        let no_bg = copy.as_ref().and_then(|b| b.style_scheme()).is_some_and(|sc| sc.style("text").is_none_or(|t| !t.property::<bool>("background-set")));
        check("7-print-without-backgrounds", c.is_highlight_syntax() && copy.is_some() && no_bg, format!("copy {}", copy.is_some()));
        run(ed, "print-settings");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        check("7-print-preferences-page", ed.window.visible_dialog().is_some(), "");
        close_dialogs(ed);
        W::Ms(10)
    }));
    s
}

// ------------------------------------------------------------------ 8 debug info
fn debug() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let p = dir().join("GEHEIMNAME-privat.txt");
        w(&p, b"GEHEIMINHALT\n");
        ed.open_file(gio::File::for_path(&p), |r| {
            if let Ok(d) = r {
                put("d", &d);
            }
        });
        W::Until(Box::new(|| try_get("d").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let t = crate::debuginfo::text(ed);
        let home = glib::home_dir().display().to_string();
        let ok = t.contains("Kladde++ ") && t.contains("GTK 4.") && t.contains("GtkSourceView 5.") && t.contains("libadwaita 1.") && !t.contains("GEHEIM") && !t.contains(&home);
        check("8-debug-info-without-personal-data", ok, t.lines().take(6).collect::<Vec<_>>().join(" | "));
        run(ed, "debug-info");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        check("8-debug-info-dialog", ed.window.visible_dialog().is_some(), "");
        close_dialogs(ed);
        let _ = close_quietly;
        W::Ms(10)
    }));
    s
}
