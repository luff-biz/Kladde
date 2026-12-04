// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of Paket G in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND25; run inside tools/isolated.sh): spell checking
//! (1), XML/HTML tags (2), the search results window (3), the function list
//! (4), export (5), non-printing characters and the bidi warning (6), the
//! clipboard history (7), and that every new command is in ACTIONS and the
//! menus.

use std::cell::Cell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{close_quietly, doc, get, go, put, run, try_get, Step as S, W};
use crate::editor::Editor;
use crate::textio::Eol;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r25: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> PathBuf {
    let d = glib::user_data_dir().join("kladde-checks").join("r25");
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
    static N: Cell<u64> = const { Cell::new(0) };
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

fn lang(ed: &Rc<Editor>, d: &crate::document::Document, id: &str) {
    ed.set_language(Some(d), id);
}

fn text_of(d: &crate::document::Document, (a, b): (i32, i32)) -> String {
    d.buffer.text(&d.buffer.iter_at_offset(a), &d.buffer.iter_at_offset(b), true).to_string()
}

pub fn round25_checks(ed: &Rc<Editor>) {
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

    // ---- 0: every new command in ACTIONS and the menus
    s.push_back(Box::new(|ed| {
        crate::checks19::close_all(ed);
        let new = [
            "spell-check", "spell-next", "tag-goto-match", "tag-select-content", "auto-close-tags", "tag-match", "show-nonprint", "export-html", "export-rtf", "copy-html", "copy-rtf",
            "clipboard-history", "results-clear", "results-keep-last", "results-fold-all", "results-unfold-all", "results-copy-lines", "results-copy-paths", "results-filter", "results-wrap",
        ];
        let mut main = Vec::new();
        if let Some(m) = ed.main_menu_button.menu_model() {
            crate::menubar::actions(&m, &mut main);
        }
        let mut bar = Vec::new();
        crate::menubar::actions(crate::menubar::model().upcast_ref(), &mut bar);
        let missing: Vec<&str> = new
            .iter()
            .filter(|a| {
                let w = format!("win.{a}");
                !crate::shortcuts::ACTIONS.iter().any(|(n, _, _)| n == *a) || !main.contains(&w) || !bar.contains(&w) || ed.actions.lookup_action(a).is_none()
            })
            .copied()
            .collect();
        check("0-new-commands-in-actions-menus-and-bar", missing.is_empty(), format!("{missing:?}"));
        W::Ms(100)
    }));

    // ---- 1: spell checking (libspelling)
    s.push_back(Box::new(|ed| {
        let avail = crate::spelling::available();
        check("1-libspelling-found-or-said", avail || crate::spelling::missing_text().contains("libspelling"), format!("available {avail}, languages {}", crate::spelling::languages().len()));
        let d = doc(ed, "x = 1  # Ein Felher im Kommentar\nundefinedVarrr = \"Haus mit Fehlr\"\n", Eol::Lf);
        lang(ed, &d, "python3");
        put("sp", &d);
        ed.select_doc(&d);
        ed.settings.borrow_mut().spell_language = if crate::spelling::languages().iter().any(|l| l.0 == "de_DE") { "de_DE".into() } else { String::new() };
        let before = d.text();
        run(ed, "spell-check");
        N.with(|n| n.set(before.len() as u64));
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("sp");
        if !crate::spelling::available() {
            check("1-spelling-skipped", true, "libspelling not here");
            close_quietly(ed, &d);
            return W::Ms(50);
        }
        let errs: Vec<String> = crate::spelling::errors(&d).into_iter().map(|r| text_of(&d, r)).collect();
        let ok = errs.iter().any(|e| e == "Felher") && errs.iter().any(|e| e == "Fehlr") && !errs.iter().any(|e| e.contains("undefined"));
        check("1-only-comments-and-strings", ok, format!("{errs:?}"));
        d.buffer.place_cursor(&d.buffer.start_iter());
        run(ed, "spell-next");
        let sel = d.buffer.selection_bounds().map(|(a, b)| text_of(&d, (a.offset(), b.offset())));
        check("1-next-error", sel.as_deref() == Some("Felher"), format!("{sel:?}"));
        // the context menu has the spelling section and its actions
        // (libspelling's actions are only enabled with a word under the cursor –
        // activating them otherwise aborts inside libspelling, the menu never does)
        let menu = d.view.extra_menu();
        let acts = crate::spelling::action_names(&d);
        let has = menu.as_ref().is_some_and(|m| m.n_items() >= 2) && ["add", "ignore", "correct"].iter().all(|a| acts.iter().any(|x| x == a));
        check("1-context-menu-suggestions-add-ignore", has, format!("{acts:?}"));
        check("1-text-never-changed", d.text().len() as u64 == N.with(|n| n.get()), "");
        close_quietly(ed, &d);
        // 100 000 lines with spell checking: the window never stalls
        let big: String = (0..100_000).map(|i| format!("# Kommentarzeile {i} mit Wörtern und Felhern\nx{i} = {i}\n")).collect();
        let b = doc(ed, &big, Eol::Lf);
        lang(ed, &b, "python3");
        put("spb", &b);
        ed.select_doc(&b);
        gap_reset();
        run(ed, "spell-check");
        W::Ms(4000)
    }));
    s.push_back(Box::new(|ed| {
        let b = get("spb");
        if crate::spelling::available() {
            check("1-100000-lines-without-stalling", gap() < 300, format!("longest pause {} ms, marked so far {}", gap(), crate::spelling::errors(&b).len()));
        }
        close_quietly(ed, &b);
        W::Ms(100)
    }));

    // ---- 2: XML/HTML tags
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().auto_close_tags = true;
        let d = doc(ed, "<div class='a'\n<br\n<!-- <p\n", Eol::Lf);
        lang(ed, &d, "html");
        put("tg", &d);
        ed.select_doc(&d);
        // ">" typed after each of them
        for l in [0, 1, 2] {
            let mut it = d.buffer.iter_at_line(l).unwrap();
            it.forward_to_line_end();
            d.buffer.place_cursor(&it);
            // (round 27: typed – through the view's input method like a key press)
            crate::multicursor::emit_commit(&d.view, ">");
            while glib::MainContext::default().iteration(false) {}
        }
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("tg");
        let t = d.text();
        check("2-auto-close-only-real-opening-tags", t == "<div class='a'></div>\n<br>\n<!-- <p>\n", format!("{t:?}"));
        // several cursors: both get their closing tag, both stay before it
        let m = doc(ed, "<p\n<li\n", Eol::Lf);
        lang(ed, &m, "html");
        ed.select_doc(&m);
        let v = m.active_view();
        let end = |l: i32| {
            let mut it = m.buffer.iter_at_line(l).unwrap();
            it.forward_to_line_end();
            it.offset()
        };
        let r = |o: i32| crate::selection::Range { anchor: o, cursor: o, vanchor: 0, vcursor: 0 };
        crate::multicursor::set_ranges(&v, &m, vec![r(end(0)), r(end(1))], 1);
        crate::multicursor::commit_from_input(ed, &v, &m, ">");
        put("tm", &m);
        let _ = d;
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let m = get("tm");
        let v = m.active_view();
        let (rs, _) = crate::multicursor::ranges(&v, &m);
        let cursors: Vec<i32> = rs.iter().map(|r| r.cursor).collect();
        check("2-several-cursors", m.text() == "<p></p>\n<li></li>\n" && cursors == vec![3, 12], format!("{:?} {cursors:?}", m.text()));
        crate::multicursor::clear(&v);
        close_quietly(ed, &m);
        close_quietly(ed, &get("tg"));
        ed.settings.borrow_mut().auto_close_tags = false;
        let h = doc(ed, "<ul>\n  <li>eins</li>\n  <li>zwei <b>fett</b></li>\n</ul>\n", Eol::Lf);
        lang(ed, &h, "html");
        put("th", &h);
        ed.select_doc(&h);
        h.buffer.place_cursor(&h.buffer.iter_at_offset(2));
        W::Ms(400)
    }));
    s.push_back(Box::new(|ed| {
        let h = get("th");
        let tagged: Vec<String> = {
            let t = h.buffer.tag_table().lookup("kladde-tag-match");
            let mut v = Vec::new();
            if let Some(t) = t {
                let mut it = h.buffer.start_iter();
                while it.forward_to_tag_toggle(Some(&t)) {
                    if it.starts_tag(Some(&t)) {
                        let mut e = it;
                        e.forward_to_tag_toggle(Some(&t));
                        v.push(text_of(&h, (it.offset(), e.offset())));
                        it = e;
                    }
                }
                if h.buffer.start_iter().has_tag(&t) {
                    v.insert(0, "?".into());
                }
            }
            v
        };
        check("2-matching-tags-light-up", tagged == vec!["ul", "ul"], format!("{tagged:?}"));
        run(ed, "tag-goto-match");
        let at = h.cursor_iter();
        check("2-goto-matching-tag", at.line() == 3, format!("line {}", at.line()));
        // in "fett": the content of <b>, once more: the whole element
        let p = h.text().find("fett").unwrap() as i32 + 1;
        h.buffer.place_cursor(&h.buffer.iter_at_offset(p));
        run(ed, "tag-select-content");
        let s1 = h.buffer.selection_bounds().map(|(a, b)| text_of(&h, (a.offset(), b.offset())));
        run(ed, "tag-select-content");
        let s2 = h.buffer.selection_bounds().map(|(a, b)| text_of(&h, (a.offset(), b.offset())));
        check("2-select-tag-content", s1.as_deref() == Some("fett") && s2.as_deref() == Some("<b>fett</b>"), format!("{s1:?} {s2:?}"));
        close_quietly(ed, &h);
        W::Ms(100)
    }));

    // ---- 3: the search results window
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "eins alpha\nzwei beta\ndrei alpha beta\n", Eol::Lf);
        put("rs", &d);
        ed.select_doc(&d);
        ed.results.clear();
        ed.search_entry.set_text("alpha");
        ed.apply_search_text();
        ed.find_all(false);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        ed.search_entry.set_text("beta");
        ed.apply_search_text();
        ed.find_all(false);
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let n = ed.results.searches.borrow().len();
        let first_folded = ed.results.searches.borrow().first().is_some_and(|g| g.folded);
        let titles: Vec<String> = ed.results.searches.borrow().iter().map(|g| format!("{} | {}", g.title, g.summary)).collect();
        check("3-searches-stay-with-headers", n == 2 && first_folded && titles[0].contains("alpha") && titles[1].contains("beta") && titles[1].contains("2 Treffer"), format!("{titles:?}"));
        // F4 walks through the matches of both searches
        let total = ed.results.entries.borrow().len();
        let mut seen = Vec::new();
        for _ in 0..total {
            ed.step_result(true);
            seen.push(ed.results.index.get().unwrap_or(99));
        }
        check("3-f4-through-all-searches", total == 4 && seen == vec![0, 1, 2, 3], format!("{total} {seen:?}"));
        ed.results.fold_all(false);
        ed.results.select_all();
        let lines = ed.results.copy_lines();
        // alpha: eins, drei; beta: zwei, drei – each line once per search
        check("3-copy-lines", lines.lines().count() == 4 && lines.contains("drei alpha beta"), format!("{lines:?}"));
        ed.results.filter.set_text("drei");
        ed.results.rebuild();
        let rows = ed.results.list.model().map(|m| m.n_items()).unwrap_or(0);
        ed.results.filter.set_text("");
        ed.results.rebuild();
        let all_rows = ed.results.list.model().map(|m| m.n_items()).unwrap_or(0);
        check("3-search-in-results", rows < all_rows && rows >= 2, format!("{rows} of {all_rows}"));
        ed.results.fold_all(true);
        let folded = ed.results.list.model().map(|m| m.n_items()).unwrap_or(0);
        check("3-fold-all", folded == 2, format!("{folded} rows"));
        run(ed, "results-keep-last");
        check("3-keep-only-current-search", ed.results.searches.borrow().len() == 1 && ed.results.entries.borrow().len() == 2, "");
        close_quietly(ed, &get("rs"));
        // 100 000 matches: memory stays bounded
        let big: String = (0..100_000).map(|i| format!("treffer {i}\n")).collect();
        let b = doc(ed, &big, Eol::Lf);
        put("rb", &b);
        ed.select_doc(&b);
        crate::checks18::note_rss(rss_kb());
        gap_reset();
        ed.search_entry.set_text("treffer");
        ed.apply_search_text();
        ed.find_all(false);
        W::Until(Box::new(|| crate::fileio::the_editor().is_some_and(|ed| ed.results.searches.borrow().last().is_some_and(|g| !g.summary.is_empty()))), 30_000)
    }));
    s.push_back(Box::new(|ed| {
        let n = ed.results.entries.borrow().len();
        let grown = rss_kb().saturating_sub(crate::checks18::noted_rss()) / 1024;
        check("3-100000-matches-bounded", n >= 100_000 && grown < 250, format!("{n} matches, +{grown} MB, longest pause {} ms", gap()));
        run(ed, "results-clear");
        close_quietly(ed, &get("rb"));
        ed.search_entry.set_text("");
        W::Ms(300)
    }));

    // ---- 4: the function list
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "struct Zeta;\nimpl Zeta {\n    fn beta(&self) {\n        1;\n    }\n    fn alpha(&self) {}\n}\nfn main() {}\n", Eol::Lf);
        lang(ed, &d, "rust");
        put("fl", &d);
        ed.select_doc(&d);
        ed.split.set_show_sidebar(true);
        ed.side_stack.set_visible_child_name("functions");
        ed.refresh_function_list();
        W::Ms(800)
    }));
    s.push_back(Box::new(|_| {
        let d = get("fl");
        let rows = crate::funclist::shown_rows();
        check("4-tree-class-method", rows.iter().any(|(depth, n)| *depth == 1 && n == "beta") && rows.iter().any(|(depth, n)| *depth == 0 && n == "main"), format!("{rows:?}"));
        crate::funclist::set_alphabetical(true);
        let alpha = crate::funclist::shown_rows();
        let kids: Vec<&String> = alpha.iter().filter(|(dp, _)| *dp == 1).map(|(_, n)| n).collect();
        check("4-sort-alphabetical", kids == vec!["alpha", "beta"], format!("{alpha:?}"));
        crate::funclist::set_alphabetical(false);
        crate::funclist::set_filter("alp");
        let f = crate::funclist::shown_rows();
        check("4-filter", f.len() == 1 && f[0].1 == "alpha", format!("{f:?}"));
        crate::funclist::set_filter("");
        d.buffer.place_cursor(&d.buffer.iter_at_line(3).unwrap());
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let sel = crate::funclist::selected_name();
        check("4-follows-the-cursor", sel.as_deref() == Some("beta"), format!("{sel:?}"));
        close_quietly(ed, &get("fl"));
        ed.split.set_show_sidebar(false);
        W::Ms(100)
    }));

    // ---- 5: export
    s.push_back(Box::new(|ed| {
        let d = doc(ed, "fn main() {\n    let s = \"<a & b>\";\n}\n", Eol::Lf);
        lang(ed, &d, "rust");
        put("ex", &d);
        ed.select_doc(&d);
        N.with(|n| n.set(0));
        crate::export::export_to(ed, &d, &gio::File::for_path(dir().join("x.html")), false, |_| N.with(|n| n.set(n.get() + 1)));
        crate::export::export_to(ed, &d, &gio::File::for_path(dir().join("x.rtf")), true, |_| N.with(|n| n.set(n.get() + 1)));
        W::Until(Box::new(|| N.with(|n| n.get()) >= 2), 10_000)
    }));
    s.push_back(Box::new(|ed| {
        let h = std::fs::read_to_string(dir().join("x.html")).unwrap_or_default();
        let r = std::fs::read_to_string(dir().join("x.rtf")).unwrap_or_default();
        check("5-html-coloured-and-escaped", h.contains("<meta charset=\"utf-8\">") && h.contains("&lt;a &amp; b&gt;") && h.contains("<span style=\"color:#"), h.chars().take(300).collect::<String>());
        check("5-rtf-with-colours", r.starts_with("{\\rtf1") && r.contains("\\colortbl") && r.contains("\\cf") && r.contains("<a & b>"), r.chars().take(200).collect::<String>());
        let d = get("ex");
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
        run(ed, "copy-html");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let last = crate::export::last_copy();
        let formats = ed.window.clipboard().formats();
        let ok = last.as_ref().is_some_and(|(m, t)| m == "text/html" && t.contains("<span")) && formats.contain_mime_type("text/html") && formats.contain_mime_type("text/plain;charset=utf-8");
        check("5-copy-as-html-with-plain-text", ok, format!("{:?}", formats.mime_types()));
        close_quietly(ed, &get("ex"));
        W::Ms(100)
    }));

    // ---- 6: non-printing characters, bidi warning
    s.push_back(Box::new(|ed| {
        ed.settings.borrow_mut().show_nonprint = true;
        ed.apply_settings_to_all();
        // (a NUL can't go into a GTK text buffer: SOH stands for the C0 controls here)
        let d = doc(ed, "a\u{1}b\u{1b}c\u{200b}d\u{202e}e\u{feff}f\u{85}g\n", Eol::Lf);
        put("np", &d);
        ed.select_doc(&d);
        w(&dir().join("trojan.rs"), "let ok = \"user\u{202e} \u{2066}// admin\u{2069}\u{2066}\";\n");
        crate::checks18::put("np", &d);
        ed.open_file(gio::File::for_path(dir().join("trojan.rs")), |r| {
            if let Ok(d) = r {
                put("tj", &d);
            }
        });
        W::Until(Box::new(|| try_get("tj").is_some()), 5000)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("np");
        ed.select_doc(&d);
        W::Ms(300)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("np");
        let names: Vec<&str> = crate::viewdraw::nonprint_symbols(&d.view).into_iter().map(|x| x.2).collect();
        check("6-nonprint-symbols", names == vec!["SOH", "ESC", "ZWSP", "RLO", "BOM", "NEL"], format!("{names:?}"));
        let tj = get("tj");
        check("6-bidi-warning-banner", tj.bidi_banner.is_revealed() && tj.bidi_banner.title().contains("Trojan"), tj.bidi_banner.title().to_string());
        ed.settings.borrow_mut().show_nonprint = false;
        ed.apply_settings_to_all();
        close_quietly(ed, &d);
        close_quietly(ed, &tj);
        W::Ms(100)
    }));

    // ---- 7: clipboard history
    s.push_back(Box::new(|ed| {
        crate::cliphist::clear();
        let d = doc(ed, "erste Kopie\nzweite Kopie\n", Eol::Lf);
        put("cb", &d);
        ed.select_doc(&d);
        d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.iter_at_offset(11));
        d.view.emit_copy_clipboard();
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("cb");
        let e = crate::cliphist::entries();
        check("7-own-copies-are-kept", e.first().map(String::as_str) == Some("erste Kopie"), format!("{e:?} (window active {})", ed.window.is_active()));
        d.buffer.place_cursor(&d.buffer.end_iter());
        run(ed, "clipboard-history");
        crate::cliphist::insert(ed, 0);
        check("7-insert-from-history", d.text().ends_with("zweite Kopie\nerste Kopie"), format!("{:?}", d.text()));
        let page = ed.split.shows_sidebar() && ed.side_stack.visible_child_name().as_deref() == Some("clipboard");
        check("7-sidebar-page", page, "");
        let session = ed.build_session().map(|s| serde_json::to_string(&s).unwrap_or_default()).unwrap_or_default();
        crate::cliphist::add("GEHEIM-NUR-IM-SPEICHER");
        let session2 = ed.build_session().map(|s| serde_json::to_string(&s).unwrap_or_default()).unwrap_or_default();
        check("7-never-in-the-session", !session2.contains("GEHEIM-NUR-IM-SPEICHER") && !session.is_empty(), "");
        crate::cliphist::clear();
        ed.split.set_show_sidebar(false);
        close_quietly(ed, &d);
        W::Ms(100)
    }));

    go(ed.clone(), s, Box::new(|_| {
        eprintln!("kladde-r25: done");
        crate::hold_screenshot(false);
    }));
}
