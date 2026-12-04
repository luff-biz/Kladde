// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 20 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND20; run inside tools/isolated.sh). Teil 0 (GUI
//! side: search bar and MCP with CRLF, the virtual preview and its memory,
//! "Makro mehrfach ausführen" as one undo step, session loads, saving hard
//! links) and Paket D (UDL import, completion and calltips, change history,
//! hidden lines, distraction free mode).

use std::collections::VecDeque;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use sourceview5::prelude::*;

use crate::checks18::{close_quietly, doc, get, go, put, run, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r20: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

pub fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r20");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok()))
        .unwrap_or(0)
        / 1024
}

fn text(d: &crate::document::Document) -> String {
    d.text()
}

fn bar(ed: &Rc<Editor>, find: &str, regex: bool, with: &str) {
    crate::actions::set_search_state(ed, find, regex, true, false, false, false);
    ed.replace_entry.set_text(with);
}

fn open(ed: &Rc<Editor>, p: &std::path::Path, key: &'static str) {
    ed.open_file(gio::File::for_path(p), move |r| {
        if let Ok(d) = r {
            put(key, &d);
        }
    });
}

fn xattr_get(p: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?;
    let n = std::ffi::CString::new(name).ok()?;
    let mut buf = vec![0u8; 256];
    // SAFETY: valid C strings and buffer
    let len = unsafe { libc::getxattr(c.as_ptr(), n.as_ptr(), buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
    (len >= 0).then(|| buf[..len as usize].to_vec())
}

fn xattr_set(p: &std::path::Path, name: &str, v: &[u8]) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let (Ok(c), Ok(n)) = (std::ffi::CString::new(p.as_os_str().as_bytes()), std::ffi::CString::new(name)) else { return false };
    // SAFETY: valid C strings and buffer
    unsafe { libc::setxattr(c.as_ptr(), n.as_ptr(), v.as_ptr() as *const libc::c_void, v.len(), 0) == 0 }
}

pub fn round20_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let mut s: VecDeque<S> = VecDeque::new();

    // ---- 0d: the preview of 5000 files × 20 matches is a virtual list
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let pv = dir().join("vorschau");
        let _ = std::fs::create_dir_all(&pv);
        let body = "alt\n".repeat(20);
        for i in 0..5000 {
            let _ = std::fs::write(pv.join(format!("d{i:04}.txt")), &body);
        }
        crate::checks18::note_rss(rss_mb());
        let q = crate::searchcore::Query { text: "alt".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, whole_word: false, dot_all: false };
        let opts = crate::searchcore::FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: Vec::new() };
        crate::replaceui::preview(ed, pv, q, "neu".into(), opts);
        W::Until(Box::new(|| crate::replaceui::preview_plan().is_some_and(|p| !p.files.is_empty())), 90_000)
    }));
    s.push_back(Box::new(|_| W::Ms(1500)));
    s.push_back(Box::new(|ed| {
        let plan = crate::replaceui::preview_plan().unwrap_or_default();
        let rows = crate::replaceui::preview_rows().unwrap_or(0);
        let now = rss_mb();
        let before = crate::checks18::noted_rss();
        eprintln!("kladde-r20: measure 0d-preview rss before {before} MB, with the preview {now} MB, {} files {} matches, {rows} rows", plan.files.len(), plan.total());
        check("0d-preview-rows-only-files", plan.files.len() >= 4999 && rows as usize == plan.files.len() + usize::from(!plan.skipped.is_empty()), format!("{rows} rows for {} files", plan.files.len()));
        check("0d-preview-memory-below-300MB", now < 300, format!("{now} MB (before {before} MB)"));
        crate::replaceui::preview_expand(0);
        let rows2 = crate::replaceui::preview_rows().unwrap_or(0);
        check("0d-preview-changes-when-opened", rows2 == rows + 20, format!("{rows} → {rows2}"));
        while let Some(d) = ed.window.visible_dialog() {
            d.force_close();
        }
        W::Ms(300)
    }));

    // ---- 0b: the search bar's "Alle ersetzen" in a CRLF document
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "ab  \r\ncd\t\r\nx", Eol::CrLf);
        put("crlf", &d);
        bar(ed, r"\s+$", true, "");
        run(ed, "replace-all");
        let t1 = text(&d);
        check("0b-bar-trim-crlf", t1 == "ab\r\ncd\r\nx", format!("{t1:?}"));
        run(ed, "undo");
        let t2 = text(&d);
        check("0b-bar-one-undo-step", t2 == "ab  \r\ncd\t\r\nx", format!("{t2:?}"));
        d.set_initial_text("a\r\nb");
        bar(ed, "$", true, "X");
        run(ed, "replace-all");
        check("0b-bar-dollar-crlf", text(&d) == "aX\r\nbX", format!("{:?}", text(&d)));
        d.set_initial_text("k=v\r\nx=y\r\n");
        bar(ed, r"(\w)=(\w)", true, r"$2\n$1");
        run(ed, "replace-all");
        check("0b-bar-dollar-refs-and-eol", text(&d) == "v\r\nk\r\ny\r\nx\r\n", format!("{:?}", text(&d)));
        // the same text through "Alle finden"-like search and the mark dialog
        d.set_initial_text("ab  \r\ncd\r\nx");
        let q = crate::markui::MarkQuery { find: r"\s+$".into(), mode: crate::searchcore::Mode::Regex, case: true, word: false, dotall: false, bookmark: false, purge: true };
        let n = crate::markui::mark_all(&d, &q);
        check("0b-mark-crlf", n == Ok(1), format!("{n:?}"));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 0h: MCP replace_all: literal/regex × LF/CRLF × line breaks
    s.push_back(Box::new(|ed| {
        let cases: &[(&str, &str, Eol, &str, bool, &str, &str)] = &[
            ("lf_rx_b_nl", "a\nb\n", Eol::Lf, "b", true, r"x\ny", "a\nx\ny\n"),
            ("crlf_rx_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", true, r"x\ny", "a\r\nx\r\ny\r\n"),
            ("crlf_rx_nl_nl", "a\r\nb\r\n", Eol::CrLf, r"\n", true, r"\n", "a\r\nb\r\n"),
            ("crlf_rx_crnl_nl", "a\r\nb\r\n", Eol::CrLf, r"\r\n", true, r"\n", "a\r\nb\r\n"),
            ("crlf_lit_crlf_nl", "a\r\nb\r\n", Eol::CrLf, "\r\n", false, "\n", "a\r\nb\r\n"),
            ("crlf_lit_nl_x", "a\r\nb\r\n", Eol::CrLf, "\n", false, "X", "aXbX"),
            ("crlf_rx_dollar_nl", "a\r\nb\r\n", Eol::CrLf, "b$", true, r"b\n", "a\r\nb\r\n\r\n"),
            ("cr_rx_b_nl", "a\rb\rc", Eol::Cr, "b", true, r"x\ny", "a\rx\ry\rc"),
            ("crlf_lit_b_nl", "a\r\nb\r\n", Eol::CrLf, "b", false, "x\ny", "a\r\nx\r\ny\r\n"),
        ];
        let mut bad = Vec::new();
        for (name, t, eol, q, rx, rep, want) in cases {
            let d = doc(ed, t, *eol);
            let r = ed.mcp_simple("replace_all", &serde_json::json!({ "document_id": d.id, "query": q, "replacement": rep, "regex": rx }));
            let got = text(&d);
            if got != *want || r.is_err() {
                bad.push(format!("{name}: {got:?} want {want:?} ({r:?})"));
            }
            close_quietly(ed, &d);
        }
        check("0h-mcp-replace-all-matrix", bad.is_empty(), format!("{} cases; {}", cases.len(), bad.join("; ")));
        W::Ms(100)
    }));

    // ---- gering: "Makro mehrfach ausführen" is one undo step
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "1\n2\n3\n4\n5\n6\n", Eol::Lf);
        put("mac", &d);
        d.buffer.place_cursor(&d.buffer.start_iter());
        use crate::macro_rec::Step;
        let steps = vec![Step::insert("x"), Step::key("down", false, false), Step::key("home", false, false)];
        crate::macros::repeat(ed, steps, Some(4), |_, _| {});
        W::Until(Box::new(|| crate::macros::last_repeat().is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("mac");
        let after = text(&d);
        run(ed, "undo");
        let back = text(&d);
        check("macro-repeat-one-undo-step", after == "x1\nx2\nx3\nx4\n5\n6\n" && back == "1\n2\n3\n4\n5\n6\n", format!("{after:?} → undo {back:?}"));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- 0i: one session load at a time; remote entries only after asking
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        for n in ["s1a", "s1b", "s2a"] {
            let _ = std::fs::write(dir().join(format!("{n}.txt")), format!("{n}\n"));
        }
        let tab = |n: &str| crate::namedsession::NamedTab { path: dir().join(format!("{n}.txt")).display().to_string(), ..Default::default() };
        let s1 = crate::namedsession::NamedSession { kladde_session: 1, tabs: vec![tab("s1a"), tab("s1b")], ..Default::default() };
        let s2 = crate::namedsession::NamedSession { kladde_session: 1, tabs: vec![tab("s2a")], ..Default::default() };
        crate::namedsession::load(ed, s1);
        crate::namedsession::load(ed, s2);
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let titles: Vec<String> = ed.docs_in_tab_order().iter().map(|d| d.title()).collect();
        check("0i-one-session-load-at-a-time", titles.iter().any(|t| t == "s1a.txt") && !titles.iter().any(|t| t == "s2a.txt"), format!("{titles:?}"));
        std::env::set_var("KLADDE_TEST_CHOOSE", "local");
        let s3 = crate::namedsession::NamedSession {
            kladde_session: 1,
            tabs: vec![
                crate::namedsession::NamedTab { path: dir().join("s2a.txt").display().to_string(), ..Default::default() },
                crate::namedsession::NamedTab { path: "sftp://beispiel.invalid/x.txt".into(), ..Default::default() },
            ],
            ..Default::default()
        };
        crate::namedsession::load(ed, s3);
        W::Ms(2000)
    }));
    s.push_back(Box::new(|ed| {
        std::env::remove_var("KLADDE_TEST_CHOOSE");
        let titles: Vec<String> = ed.docs_in_tab_order().iter().filter(|d| !d.is_empty_untitled()).map(|d| d.title()).collect();
        let last = crate::namedsession::last_load();
        check("0i-remote-entries-asked-and-left-out", titles == ["s2a.txt"] && last.as_ref().is_some_and(|(n, m)| *n == 1 && m.is_empty()), format!("{titles:?} {last:?}"));
        let bad = crate::namedsession::parse("{\"kladde_session\":1,\"tabs\":[{\"path\":\"/tmp/a\\u0001b\"}]}");
        check("0i-control-characters-refused", bad.is_err(), format!("{bad:?}"));
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- 0f: normal saving keeps hard links (and extended attributes)
    s.push_back(Box::new(|ed| {
        let a = dir().join("hl_a.txt");
        let b = dir().join("hl_b.txt");
        let c = dir().join("xa.txt");
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
        let _ = std::fs::write(&a, "alt\n");
        let _ = std::fs::hard_link(&a, &b);
        let _ = std::fs::write(&c, "alt\n");
        let xa = xattr_set(&c, "user.kladde", b"1");
        eprintln!("kladde-r20: (user xattr available: {xa})");
        open(ed, &a, "hl");
        open(ed, &c, "xa");
        W::Until(Box::new(|| crate::checks18::try_get("hl").is_some() && crate::checks18::try_get("xa").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        for k in ["hl", "xa"] {
            let d = get(k);
            let _ = d.edit(crate::macro_rec::Origin::Command, |b| {
                let (mut s, mut e) = b.bounds();
                b.delete(&mut s, &mut e);
                b.insert(&mut s, "neu\n");
            });
            ed.save_doc(&d, |_| {});
        }
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        use std::os::unix::fs::MetadataExt;
        let a = dir().join("hl_a.txt");
        let b = dir().join("hl_b.txt");
        let (ma, mb) = (std::fs::metadata(&a), std::fs::metadata(&b));
        let same = matches!((&ma, &mb), (Ok(x), Ok(y)) if x.ino() == y.ino());
        let bt = std::fs::read_to_string(&b).unwrap_or_default();
        check("0f-save-keeps-hard-link", same && bt == "neu\n", format!("same inode {same}, other name {bt:?}"));
        let c = dir().join("xa.txt");
        let x = xattr_get(&c, "user.kladde");
        let ct = std::fs::read_to_string(&c).unwrap_or_default();
        check("0f-save-keeps-xattr", ct == "neu\n" && x.as_deref() == Some(b"1".as_slice()), format!("{ct:?} xattr {x:?}"));
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- Paket D 1: UDL import
    s.push_back(Box::new(|ed| {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/testdata/udl");
        let r = crate::udlui::import_path(ed, &src.join("userDefineLang.xml"));
        check("udl-import-two-languages", r.as_ref().is_ok_and(|n| n.len() == 2), format!("{r:?}"));
        let r2 = crate::udlui::import_path(ed, &src.join("Minimal_Asm.udl.xml"));
        let r3 = crate::udlui::import_path(ed, &src.join("Boese.udl.xml"));
        check("udl-import-single-and-hostile", r2.is_ok() && r3.is_ok(), format!("{r2:?} {r3:?}"));
        let lm = crate::udl::manager();
        let ids = ["udl-kladde-ablauf", "udl-konfig-ini-artig", "udl-mini-assembler"];
        let found: Vec<bool> = ids.iter().map(|i| lm.language(i).is_some()).collect();
        let mut names = Vec::new();
        let mut c = ed.language_list.first_child();
        while let Some(w) = c {
            names.push(w.widget_name().to_string());
            c = w.next_sibling();
        }
        check("udl-in-language-list", found.iter().all(|x| *x) && names.iter().any(|n| n.starts_with("Kladde++ Ablauf")), format!("{found:?}, list has {}", names.len()));
        let p = dir().join("probe.kab");
        let _ = std::fs::write(&p, "// Kommentar\nsetze x = 0x1F\nwenn x\n  drucke \"Text\"\nende\nzahl y\n");
        open(ed, &p, "kab");
        W::Until(Box::new(|| crate::checks18::try_get("kab").is_some()), 5000)
    }));
    s.push_back(Box::new(|_| W::Ms(600)));
    s.push_back(Box::new(|ed| {
        let d = get("kab");
        let lang = d.language_id();
        check("udl-chosen-for-extension", lang.as_deref() == Some("udl-kladde-ablauf"), format!("{lang:?}"));
        let (s, e) = d.buffer.bounds();
        d.buffer.ensure_highlight(&s, &e);
        let it = d.buffer.iter_at_line_offset(1, 1).unwrap_or(s);
        let fg: Vec<String> = it.tags().iter().filter(|t| t.is_foreground_set()).filter_map(|t| t.foreground_rgba()).map(|c| c.to_string()).collect();
        let scheme = d.buffer.style_scheme().map(|s| s.id().to_string()).unwrap_or_default();
        check("udl-keyword-colour", fg.iter().any(|c| c == "rgb(0,0,255)"), format!("{fg:?} scheme {scheme}"));
        let cm = d.buffer.iter_at_line_offset(0, 4).unwrap_or(s);
        let is_comment = cm.tags().iter().any(|t| t.name().is_some_and(|n| n.ends_with(":comment")));
        check("udl-comment-class", is_comment, "line comment");
        d.recompute_regions();
        let regions: Vec<(i32, i32)> = d.regions.borrow().iter().map(|(a, b)| (*a, *b)).collect();
        check("udl-folds-at-fold-words", regions.contains(&(2, 4)), format!("{regions:?}"));
        // remove one language
        let r = crate::udlui::remove(ed, "udl-konfig-ini-artig");
        let gone = crate::udl::manager().language("udl-konfig-ini-artig").is_none();
        check("udl-remove", r.is_ok() && gone && crate::udl::stored().len() == 3, format!("{r:?} gone {gone}, {} left", crate::udl::stored().len()));
        // the dialog opens
        run(ed, "udl-dialog");
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let title = ed.window.visible_dialog().map(|d| d.title().to_string()).unwrap_or_default();
        check("udl-dialog-opens", title == "Benutzerdefinierte Sprachen", format!("{title:?}"));
        while let Some(d) = ed.window.visible_dialog() {
            d.force_close();
        }
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- Paket D 2: completion, calltips, paths
    s.push_back(Box::new(|ed| {
        let c = crate::acui::candidates_for("python", "pri");
        check("ac-python-functions", c.iter().any(|x| x.word == "print" && x.func && x.detail.contains("objects")), format!("{:?}", c.iter().map(|x| &x.word).collect::<Vec<_>>()));
        let k = crate::acui::candidates_for("python", "whi");
        check("ac-language-keywords", k.iter().any(|x| x.word == "while"), format!("{:?}", k.iter().map(|x| &x.word).collect::<Vec<_>>()));
        let rs = crate::acui::candidates_for("rust", "imp");
        check("ac-lang-file-keywords", rs.iter().any(|x| x.word == "impl"), format!("{:?}", rs.iter().map(|x| &x.word).collect::<Vec<_>>()));
        let u = crate::acui::candidates_for("udl-kladde-ablauf", "set");
        check("ac-udl-words", u.iter().any(|x| x.word == "setze"), format!("{:?}", u.iter().map(|x| &x.word).collect::<Vec<_>>()));
        for lang in ["js", "c", "php", "sh"] {
            let n = crate::autocomplete::api_for(lang).map(|a| a.words.len()).unwrap_or(0);
            check(&format!("ac-shipped-list-{lang}"), n >= 45, format!("{n} words"));
        }
        ed.settings.borrow_mut().ac_ignore_case = true;
        ed.apply_settings_to_all();
        let ic = crate::acui::candidates_for("python", "PRI");
        ed.settings.borrow_mut().ac_ignore_case = false;
        ed.apply_settings_to_all();
        let cs = crate::acui::candidates_for("python", "PRI");
        check("ac-ignore-case-setting", !ic.is_empty() && cs.is_empty(), format!("{} / {}", ic.len(), cs.len()));
        let r = crate::autocomplete::import_for("python", "<NotepadPlus><AutoComplete language=\"Python\"><KeyWord name=\"kladdefunktion\" func=\"yes\"><Overload retVal=\"int\"><Param name=\"a\"/></Overload></KeyWord></AutoComplete></NotepadPlus>");
        let imp = crate::acui::candidates_for("python", "kladdef");
        check("ac-import-list", r.is_ok() && imp.iter().any(|x| x.word == "kladdefunktion"), format!("{r:?}"));
        let _ = std::fs::remove_file(crate::autocomplete::user_dir().join("python.xml"));
        crate::autocomplete::reload();
        // the provider is in the views' completion
        let d = doc(ed, "x = range(", Eol::Lf);
        put("ct", &d);
        ed.set_language(Some(&d), "python");
        ed.apply_settings_to_all();
        let has = unsafe { d.view.completion().data::<bool>("kladde-lang").is_some() };
        check("ac-provider-registered", has, "");
        d.buffer.place_cursor(&d.buffer.end_iter());
        d.view.grab_focus();
        crate::acui::update_calltip(&d.view, 0, true);
        W::Ms(300)
    }));
    s.push_back(Box::new(|_| {
        let st = crate::acui::calltip_state();
        check("calltip-shown-with-overloads", st.as_ref().is_some_and(|(t, c)| t.contains("range([stop])") && c == "1/2"), format!("{st:?}"));
        let d = get("ct");
        crate::acui::update_calltip(&d.view, 1, true);
        let st2 = crate::acui::calltip_state();
        d.buffer.insert_at_cursor("1, ");
        crate::acui::update_calltip(&d.view, 0, false);
        let st3 = crate::acui::calltip_state();
        check("calltip-overload-and-parameter", st2.as_ref().is_some_and(|(t, c)| t.contains("start") && c == "2/2") && st3.as_ref().is_some_and(|(t, _)| t.contains("[stop]")), format!("{st2:?} {st3:?}"));
        d.buffer.insert_at_cursor("5)");
        crate::acui::update_calltip(&d.view, 0, false);
        check("calltip-closes-after-call", crate::acui::calltip_state().is_none(), format!("{:?}", crate::acui::calltip_state()));
        // the path completion
        let pd = dir().join("pfade");
        let _ = std::fs::create_dir_all(pd.join("unterordner"));
        let _ = std::fs::write(pd.join("text.txt"), "");
        let _ = std::fs::write(pd.join("pc.txt"), "Datei: t");
        W::Ms(10)
    }));
    s.push_back(Box::new(|ed| {
        open(ed, &dir().join("pfade/pc.txt"), "pc");
        W::Until(Box::new(|| crate::checks18::try_get("pc").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("pc");
        d.buffer.place_cursor(&d.buffer.end_iter());
        run(ed, "complete-path");
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let st = crate::acui::path_state();
        crate::acui::path_choose(0);
        let d = get("pc");
        let t = text(&d);
        check("path-completion", st.as_deref() == Some(&["text.txt".to_string()][..]) && t == "Datei: text.txt", format!("{st:?} → {t:?}"));
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- Paket D 3: change history
    s.push_back(Box::new(|ed| {
        let p = dir().join("verlauf.txt");
        let _ = std::fs::write(&p, "a\nb\nc\nd\n");
        open(ed, &p, "ch");
        W::Until(Box::new(|| crate::checks18::try_get("ch").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("ch");
        let st = |d: &crate::document::Document| -> String { d.recompute_changes_now(); (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect() };
        let s0 = st(&d);
        let _ = d.edit(crate::macro_rec::Origin::Command, |b| {
            let mut s = b.iter_at_line(1).unwrap();
            let mut e = s;
            e.forward_to_line_end();
            b.delete(&mut s, &mut e);
            b.insert(&mut s, "B");
        });
        let s1 = st(&d);
        put("ch", &d);
        ed.save_doc(&d, |_| {});
        let _ = (s0.clone(), s1.clone());
        eprintln!("kladde-r20: (change states {s0} → {s1})");
        check("ch-modified-orange", s0 == "00000" && s1 == "01000", format!("{s0} → {s1}"));
        W::Ms(1200)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("ch");
        d.recompute_changes_now();
        let saved: String = (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect();
        check("ch-saved-green", saved == "02000", saved);
        run(ed, "undo");
        d.recompute_changes_now();
        let undone: String = (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect();
        check("ch-undo-reverted-to-origin", undone == "04000", undone);
        // (Notepad++: undo after saving back to the opened text = "reverted to origin")
        run(ed, "redo");
        d.recompute_changes_now();
        let redone: String = (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect();
        check("ch-redo-back-to-saved", redone == "03000" || redone == "02000", redone.clone());
        // replace-all and several cursors are changes too
        let q = crate::searchcore::Query { text: "c".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, ..Default::default() };
        let _ = crate::docreplace::replace_all(&d, &q, "C", None, crate::macro_rec::Origin::Command);
        let v = d.active_view();
        let r = |l: i32| { let o = d.buffer.iter_at_line(l).unwrap().offset(); crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 } };
        crate::multicursor::set_ranges(&v, &d, vec![r(0), r(3)], 0);
        crate::multicursor::type_char(ed, &v, &d, '#');
        crate::multicursor::clear(&v);
        d.recompute_changes_now();
        let multi: String = (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect();
        check("ch-replace-and-multi-cursor", multi.starts_with('1') && multi.chars().nth(2) == Some('1') && multi.chars().nth(3) == Some('1'), format!("{multi} {:?}", text(&d)));
        d.buffer.place_cursor(&d.buffer.start_iter());
        run(ed, "change-next");
        let l1 = d.cursor_iter().line();
        run(ed, "change-next");
        let l2 = d.cursor_iter().line();
        check("ch-next-change", l1 > 0 && l2 > l1, format!("{l1} {l2}"));
        run(ed, "change-clear");
        d.recompute_changes_now();
        let cleared: String = (0..d.buffer.line_count()).map(|l| (d.change_state(l) as u8).to_string()).collect();
        check("ch-clear", cleared.chars().all(|c| c == '0'), cleared);
        crate::checks19::close_all(ed);
        W::Ms(200)
    }));

    // ---- Paket D 4: hidden lines
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "1\n2\n3\n4\n5\n6\n", Eol::Lf);
        put("hide", &d);
        let s = d.buffer.iter_at_line(1).unwrap();
        let e = d.buffer.iter_at_line(3).unwrap();
        d.buffer.select_range(&s, &e);
        run(ed, "hide-lines");
        let b = d.hidden_blocks();
        let hidden = d.is_line_hidden(1) && d.is_line_hidden(2) && !d.is_line_hidden(3);
        let marker = d.hidden_marker_line(0);
        check("hide-lines-selected", b == [(1, 2)] && hidden && marker && text(&d) == "1\n2\n3\n4\n5\n6\n", format!("{b:?} hidden {hidden} marker {marker}"));
        // the cursor moves over them (keys, macros)
        d.buffer.place_cursor(&d.buffer.start_iter());
        let v = d.active_view();
        v.emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false);
        let line = d.cursor_iter().line();
        check("hide-lines-cursor-skips", line == 3, format!("line {line}"));
        // the session keeps them
        let st = ed.session_tab(&d, false).map(|t| t.hidden.clone());
        check("hide-lines-in-session", st == Some(vec![(1, 2)]), format!("{st:?}"));
        // a search hit inside shows them
        bar(ed, "3", false, "");
        d.buffer.place_cursor(&d.buffer.start_iter());
        run(ed, "find-next");
        let after = d.hidden_blocks();
        check("hide-lines-search-shows", after.is_empty(), format!("{after:?}"));
        // a replacement inside shows them
        let _ = d.hide_lines(1, 2);
        let q = crate::searchcore::Query { text: "2".into(), mode: crate::searchcore::Mode::Normal, case_sensitive: true, ..Default::default() };
        let n = crate::docreplace::replace_all(&d, &q, "zwei", None, crate::macro_rec::Origin::Command);
        check("hide-lines-replace-shows", n == Ok(1) && d.hidden_blocks().is_empty() && text(&d).contains("zwei"), format!("{n:?} {:?}", d.hidden_blocks()));
        // a column of cursors skips them
        let _ = d.hide_lines(2, 3);
        let sel = crate::multicursor::column_lines_for_check(&v, &d, 0, 5);
        check("hide-lines-column-skips", sel == [0, 1, 4, 5], format!("{sel:?}"));
        // the marker shows them again; "show all"
        d.reveal_hidden_at(1);
        let _ = d.hide_lines(4, 4);
        run(ed, "show-all-lines");
        check("hide-lines-show-all", d.hidden_blocks().is_empty(), format!("{:?}", d.hidden_blocks()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    // ---- Paket D 5: distraction free mode
    s.push_back(Box::new(|ed| {
        let d = doc(ed, &"Ein ruhiger Absatz mit etwas Text, der in der Mitte stehen soll.\n".repeat(20), Eol::Lf);
        put("df", &d);
        run(ed, "distraction-free");
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("df");
        let active = crate::distraction::active();
        let fs = ed.window.is_fullscreen();
        let m = d.view.left_margin();
        check("df-on-fullscreen-centred", active && fs && m > 12 && d.view.right_margin() == m, format!("active {active} fullscreen {fs} margin {m}"));
        let sidebar = ed.split.shows_sidebar();
        check("df-no-panels", !sidebar && !ed.results.root.is_visible(), format!("sidebar {sidebar}"));
        run(ed, "distraction-free");
        W::Ms(600)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("df");
        let active = crate::distraction::active();
        let fs = ed.window.is_fullscreen();
        check("df-off-restored", !active && !fs && d.view.left_margin() < 40, format!("active {active} fullscreen {fs} margin {}", d.view.left_margin()));
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            eprintln!("kladde-r20: done");
            // a picture of the new things: UDL colours, change bar, hidden-line marker
            let p = dir().join("bild.kab");
            let _ = std::fs::write(&p, "// Beispiel in einer importierten Sprache\nsetze zahl = 0x2A\nwenn zahl > 10\n  drucke \"groß\"\nsonst\n  drucke \"klein\"\nende\n# Ende\n");
            let ed2 = ed.clone();
            ed.open_file(gio::File::for_path(&p), move |r| {
                if let Ok(d) = r {
                    let _ = d.edit(crate::macro_rec::Origin::Command, |b| {
                        let mut it = b.iter_at_line(1).unwrap();
                        it.forward_to_line_end();
                        b.insert(&mut it, " ; geändert");
                    });
                    let _ = d.hide_lines(4, 5);
                    d.recompute_changes_now();
                    let _ = &ed2;
                }
                crate::hold_screenshot(false);
            });
        }),
    );
}
