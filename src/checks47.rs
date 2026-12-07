// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 47 (Runde AD: the GitHub issue #71 "An Agent
//! übergeben"). KLADDE_SCREENSHOT_ROUND47=<part>, tools/run-r47.sh inside
//! tools/isolated.sh (its own HOME). Every agent and the terminal are fakes – small
//! scripts that write their arguments into a file; the terminal folder holds
//! only the fakes (and `sh`), so no real terminal or agent can start.
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{get, go, put, run, try_get, Step as S, W};
use crate::checks41::close_dialogs;
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r47: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
    static CLIP: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn round47_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    glib::timeout_add_local(Duration::from_secs(60), || {
        if DONE.with(|d| d.get()) {
            return glib::ControlFlow::Break;
        }
        crate::hold_screenshot(true);
        glib::ControlFlow::Continue
    });
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND47").unwrap_or_default();
    eprintln!("kladde-r47: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "menu71" => menu71(),
        "start71" => start71(),
        "unsaved71" => unsaved71(),
        "flatpak71" => flatpak71(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r47: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ the fakes

fn base() -> PathBuf {
    crate::checks18::dir().join("r47")
}
fn agents_dir() -> PathBuf {
    base().join("agents")
}
fn term_dir() -> PathBuf {
    base().join("term")
}
fn log_file() -> PathBuf {
    base().join("log.txt")
}
fn repo() -> PathBuf {
    base().join("my repo")
}
fn file() -> PathBuf {
    repo().join("src").join("a b.txt")
}

fn script(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake agent: its name, its folder and every argument, one per line.
fn fake_agent(name: &str) {
    let log = log_file();
    script(
        &agents_dir().join(name),
        &format!("{{ echo \"agent ${{0##*/}}\"; echo \"pwd $PWD\"; for a in \"$@\"; do printf 'arg %s\\n' \"$a\"; done; echo end; }} >> '{}'\n", log.display()),
    );
}

/// A fake terminal: notes its name and runs the command (as a real one would,
/// without a window).
fn fake_terminal(name: &str, skip: usize) {
    let log = log_file();
    script(&term_dir().join(name), &format!("echo \"terminal {name}\" >> '{}'\nshift {skip}\nexec \"$@\"\n", log.display()));
}

/// The fakes and the environment of the checks; the folders of the agents,
/// `agents` (empty, `none`) to choose with `dirs`.
fn setup(dirs: &[PathBuf]) {
    let _ = std::fs::create_dir_all(term_dir());
    let sh = term_dir().join("sh");
    if !sh.exists() {
        std::os::unix::fs::symlink("/bin/sh", &sh).unwrap();
    }
    let joined = dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(":");
    // SAFETY (edition 2021: safe): the checks run in the window thread only
    std::env::set_var("KLADDE_TEST_AGENT_DIRS", if joined.is_empty() { base().join("none").display().to_string() } else { joined });
    std::env::set_var("KLADDE_TEST_AGENT_PATH", format!("{}:{}", term_dir().display(), agents_dir().display()));
    // issue #72: the only place a terminal may come from in this check
    std::env::set_var("KLADDE_TEST_TERMINAL_DIR", term_dir());
}

fn log_text() -> String {
    std::fs::read_to_string(log_file()).unwrap_or_default()
}

fn clear_log() {
    let _ = std::fs::remove_file(log_file());
}

/// The arguments the (last) fake agent got.
fn args_of(log: &str) -> Vec<String> {
    let last = log.rsplit("agent ").next().unwrap_or("");
    last.lines().filter_map(|l| l.strip_prefix("arg ")).map(String::from).collect()
}

fn open_file(s: &mut VecDeque<S>) {
    s.push_back(Box::new(|ed| {
        std::fs::create_dir_all(repo().join(".git")).unwrap();
        std::fs::create_dir_all(file().parent().unwrap()).unwrap();
        std::fs::write(file(), "eins\nzwei\n").unwrap();
        ed.open_file(gio::File::for_path(file()), |r| {
            if let Ok(d) = r {
                put("f", &d)
            }
        });
        W::Until(Box::new(|| try_get("f").is_some_and(|d| !d.loading.get())), 30_000)
    }));
    s.push_back(Box::new(|ed| {
        ed.select_doc(&get("f"));
        W::Ms(200)
    }));
}

fn hand(ed: &Rc<Editor>, id: &str) {
    ed.actions.activate_action("run-agent", Some(&id.to_variant()));
}

fn wait_end() -> W {
    W::Until(Box::new(|| log_text().contains("\nend")), 15_000)
}

// ------------------------------------------------------------------ the parts

/// The button: no agent – none; one – it hands over at once (no menu); several –
/// a menu with all of them, the own command last.
fn menu71() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        let one = base().join("one");
        let many = base().join("many");
        for (dir, names) in [(&one, &["codex"][..]), (&many, &["claude", "qwen", "opencode", "aider"][..])] {
            for n in names {
                script(&dir.join(n), "exit 0\n");
            }
        }
        // not executable: never an agent
        std::fs::write(many.join("codewhale"), "x").unwrap();
        let mut l = vec![];
        let states = |ed: &Rc<Editor>, dirs: &[PathBuf], custom: &str, l: &mut Vec<String>| {
            setup(dirs);
            ed.settings.borrow_mut().agent_command = custom.to_string();
            ed.settings.borrow_mut().agent_command_name = if custom.is_empty() { String::new() } else { "Mein Agent".into() };
            crate::agentui::refresh(ed);
            let e: Vec<String> = crate::agentui::current_entries().into_iter().map(|e| e.label).collect();
            let w = crate::agentui::widget_state();
            l.push(format!("{e:?} shown {} single {} menu {} tip {:?}", w.0, w.1, w.2, w.3));
            (e, w)
        };
        let (e0, w0) = states(ed, &[], "", &mut l);
        let (e1, w1) = states(ed, &[one.clone()], "", &mut l);
        let (e2, w2) = states(ed, &[many.clone(), one.clone()], "", &mut l);
        let (e3, w3) = states(ed, &[many.clone(), one.clone()], "mytool $(FULL_CURRENT_PATH)", &mut l);
        let (e4, w4) = states(ed, &[], "mytool", &mut l);
        let ok = e0.is_empty()
            && !w0.0
            && e1 == ["Codex"]
            && w1.0
            && w1.1
            && !w1.2
            && w1.3.contains("Codex")
            && e2 == ["Claude Code", "Codex", "OpenCode", "Qwen Code", "Aider"]
            && w2.2
            && !w2.1
            && e3.last().map(String::as_str) == Some("Mein Agent")
            && e3.len() == 6
            && w3.2
            && e4 == ["Mein Agent"]
            && w4.1;
        check("menu71-none-one-several-custom", ok, l.join(" | "));
        // the login shell's PATH and the usual folders: unit tests (agents.rs)
        W::Ms(200)
    }));
    s
}

/// Each agent's call in the fake terminal: in the project folder (the git root),
/// the file named relatively in the first message, MCP for this session where
/// the agent takes it, the own command with its values as arguments; the
/// terminal order (xdg-terminal-exec before Ptyxis).
fn start71() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        for n in ["claude", "codex", "opencode", "qwen", "codewhale", "aider", "mytool"] {
            fake_agent(n);
        }
        fake_terminal("ptyxis", 2);
        setup(&[agents_dir()]);
        W::Ms(100)
    }));
    open_file(&mut s);
    let repo_s = || repo().display().to_string();
    // (agent, MCP on, check of the arguments)
    type Want = fn(&[String], &str) -> bool;
    let cases: Vec<(&'static str, bool, Want)> = vec![
        ("claude", false, |a, _| a.len() == 1 && a[0].starts_with("Kladde++: ") && a[0].contains("„src/a b.txt“") && !a[0].contains("MCP")),
        ("claude", true, |a, _| a.len() == 3 && a[1] == "--mcp-config" && a[2].contains("\"mcpServers\"") && a[2].contains("\"--mcp\"") && a[0].contains("MCP")),
        // issue #82: Codex gets the server for this session through -c
        ("codex", true, |a, _| a.len() == 5 && a[0] == "-c" && a[1].starts_with("mcp_servers.kladde.command=\"") && a[2] == "-c" && a[3] == "mcp_servers.kladde.args=[\"--mcp\"]" && a[4].contains("src/a b.txt") && a[4].contains("MCP")),
        ("opencode", false, |a, r| a.len() == 3 && a[0] == r && a[1] == "--prompt" && a[2].starts_with("Kladde++: ")),
        ("qwen", true, |a, _| a.len() == 4 && a[0] == "-i" && a[1].starts_with("Kladde++: ") && a[2] == "--mcp-config"),
        ("codewhale", false, |a, _| a.len() == 1 && a[0].starts_with("Kladde++: ")),
        ("aider", false, |a, _| a.is_empty()),
    ];
    for (id, mcp, want) in cases {
        s.push_back(Box::new(move |ed| {
            clear_log();
            ed.settings.borrow_mut().mcp_enabled = mcp;
            crate::agentui::LAST_COPIED.with(|l| l.borrow_mut().clear());
            hand(ed, id);
            wait_end()
        }));
        s.push_back(Box::new(move |_ed| {
            let log = log_text();
            let a = args_of(&log);
            let pwd_ok = log.contains(&format!("pwd {}\n", repo_s()));
            let copied = crate::agentui::LAST_COPIED.with(|l| l.borrow().clone());
            let clip_ok = if id == "aider" { copied.starts_with("Kladde++: ") && copied.contains("src/a b.txt") } else { copied.is_empty() };
            check(
                &format!("start71-{id}{}", if mcp { "-mcp" } else { "" }),
                log.starts_with("terminal ptyxis\n") && log.contains(&format!("agent {id}\n")) && pwd_ok && want(&a, &repo_s()) && clip_ok,
                format!("log {log:?}; clipboard {copied:?}"),
            );
            W::Ms(100)
        }));
    }
    // the own command: the values arrive as arguments
    s.push_back(Box::new(|ed| {
        clear_log();
        ed.settings.borrow_mut().mcp_enabled = false;
        ed.settings.borrow_mut().agent_command = "mytool --datei $(FULL_CURRENT_PATH) --projekt $(PROJECT_DIRECTORY) $(FILE_NAME)".into();
        crate::agentui::refresh(ed);
        hand(ed, "custom");
        wait_end()
    }));
    s.push_back(Box::new(move |_ed| {
        let log = log_text();
        let a = args_of(&log);
        let want = vec!["--datei".to_string(), file().display().to_string(), "--projekt".into(), repo_s(), "a b.txt".into()];
        check("start71-own-command", a == want && log.contains(&format!("pwd {}\n", repo_s())), format!("args {a:?}; log {log:?}"));
        W::Ms(100)
    }));
    // xdg-terminal-exec comes first
    s.push_back(Box::new(|ed| {
        clear_log();
        fake_terminal("xdg-terminal-exec", 0);
        hand(ed, "codex");
        wait_end()
    }));
    s.push_back(Box::new(|_ed| {
        let log = log_text();
        check("start71-terminal-order", log.starts_with("terminal xdg-terminal-exec\n") && !log.contains("ptyxis"), format!("log {log:?}"));
        W::Ms(100)
    }));
    s
}

fn dialog(ed: &Editor) -> Option<adw::AlertDialog> {
    ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok())
}

/// Unsaved changes: the question („Speichern und übergeben“ the default),
/// „Abbrechen“ hands nothing over, „Nicht mehr fragen“ saves from then on
/// without asking; a new document opens „Speichern unter“ first.
fn unsaved71() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        fake_agent("claude");
        fake_terminal("ptyxis", 2);
        setup(&[agents_dir()]);
        W::Ms(100)
    }));
    open_file(&mut s);
    s.push_back(Box::new(|ed| {
        clear_log();
        let d = get("f");
        crate::checks45::user_type(&d, "NEU");
        hand(ed, "claude");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        let dl = dialog(ed);
        let heading = dl.as_ref().and_then(|d| d.heading()).map(|h| h.to_string());
        let default = dl.as_ref().and_then(|d| d.default_response()).map(|h| h.to_string());
        let has_check = dl.as_ref().and_then(|d| d.extra_child()).is_some_and(|c| c.is::<gtk::CheckButton>());
        if let Some(d) = &dl {
            d.emit_by_name::<()>("response", &[&"cancel"]);
            d.force_close();
        }
        crate::checks45::log(format!("question {heading:?} default {default:?} check {has_check}"));
        W::Ms(800)
    }));
    s.push_back(Box::new(|ed| {
        let d = get("f");
        let lg = crate::checks45::take_log();
        check(
            "unsaved71-question-and-cancel",
            lg.contains("question Some(\"Änderungen vor der Übergabe speichern?\") default Some(\"save\") check true") && log_text().is_empty() && d.buffer.is_modified(),
            format!("{lg}; started {:?}; modified {}", log_text(), d.buffer.is_modified()),
        );
        hand(ed, "claude");
        W::Ms(500)
    }));
    s.push_back(Box::new(|ed| {
        if let Some(d) = dialog(ed) {
            if let Some(c) = d.extra_child().and_then(|c| c.downcast::<gtk::CheckButton>().ok()) {
                c.set_active(true);
            }
            d.emit_by_name::<()>("response", &[&"save"]);
            d.force_close();
        }
        wait_end()
    }));
    s.push_back(Box::new(|ed| {
        let d = get("f");
        let disk = std::fs::read_to_string(file()).unwrap_or_default();
        let always = ed.settings.borrow().agent_always_save;
        check("unsaved71-save-and-hand-over", disk.ends_with("NEU") && !d.buffer.is_modified() && log_text().contains("agent claude") && always, format!("disk {disk:?}, always {always}, log {:?}", log_text()));
        clear_log();
        crate::checks45::user_type(&d, "X");
        hand(ed, "claude");
        wait_end()
    }));
    s.push_back(Box::new(|ed| {
        let disk = std::fs::read_to_string(file()).unwrap_or_default();
        check("unsaved71-always-save-without-question", disk.ends_with("NEUX") && log_text().contains("agent claude") && dialog(ed).is_none(), format!("disk {disk:?}, log {:?}", log_text()));
        // a new document: "Speichern unter" first, nothing handed over yet
        clear_log();
        let n = ed.new_document();
        ed.select_doc(&n);
        put("n", &n);
        hand(ed, "claude");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let main: gtk::Window = ed.window.clone().upcast();
        let others: Vec<gtk::Window> = gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<gtk::Window>().ok()).filter(|w| *w != main && w.is_visible()).collect();
        let titles: Vec<String> = others.iter().map(|w| w.title().map(|t| t.to_string()).unwrap_or_default()).collect();
        let chooser = titles.iter().any(|t| t == "Speichern unter");
        for w in others {
            w.close();
        }
        check("unsaved71-new-document-save-as-first", chooser && log_text().is_empty(), format!("windows {titles:?}, started {:?}", log_text()));
        W::Ms(500)
    }));
    s
}

/// The Flatpak: every known agent in the menu, the command line into the
/// clipboard, nothing started.
fn flatpak71() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        fake_agent("claude");
        fake_terminal("ptyxis", 2);
        setup(&[agents_dir()]);
        let info = base().join("flatpak-info");
        std::fs::write(&info, "[Application]\nname=app.kladde.Kladde\n").unwrap();
        std::env::set_var("KLADDE_TEST_FLATPAK_INFO", &info);
        crate::agentui::refresh(ed);
        W::Ms(100)
    }));
    open_file(&mut s);
    s.push_back(Box::new(|ed| {
        clear_log();
        let e: Vec<String> = crate::agentui::current_entries().into_iter().map(|e| e.id).collect();
        let w = crate::agentui::widget_state();
        crate::checks45::log(format!("entries {e:?} menu {} tip {:?}", w.2, w.3));
        hand(ed, "claude");
        W::Ms(1500)
    }));
    s.push_back(Box::new(|ed| {
        let clip = ed.window.clipboard();
        glib::spawn_future_local(async move {
            let t = clip.read_text_future().await.ok().flatten().map(|t| t.to_string());
            CLIP.with(|c| *c.borrow_mut() = Some(t.unwrap_or_default()));
        });
        W::Until(Box::new(|| CLIP.with(|c| c.borrow().is_some())), 5_000)
    }));
    s.push_back(Box::new(|_ed| {
        let lg = crate::checks45::take_log();
        let copied = crate::agentui::LAST_COPIED.with(|l| l.borrow().clone());
        let clip = CLIP.with(|c| c.borrow().clone()).unwrap_or_default();
        let want_start = format!("cd '{}' && claude 'Kladde++: ", repo().display());
        let ok = lg.contains("entries [\"claude\", \"codex\", \"opencode\", \"qwen\", \"codewhale\", \"gemini\", \"aider\", \"goose\", \"crush\"] menu true")
            && lg.contains("Flatpak")
            && copied.starts_with(&want_start)
            && clip == copied
            && log_text().is_empty();
        check("flatpak71-command-line-in-the-clipboard", ok, format!("{lg}; copied {copied:?}; clipboard {clip:?}; started {:?}", log_text()));
        std::env::remove_var("KLADDE_TEST_FLATPAK_INFO");
        W::Ms(100)
    }));
    s
}
