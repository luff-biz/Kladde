// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 49 (Korrekturrunde AF: the audit of the hand-over to an
//! agent, GitHub issues #73–#82). KLADDE_SCREENSHOT_ROUND49=<part>, tools/run-r49.sh
//! inside tools/isolated.sh. Every terminal and agent is a fake (a small script that
//! writes a file); PATH holds only the check's own folders and a link to `sh`. A
//! fake terminal that could meet a real agent only notes its arguments and never
//! runs them.
#![allow(dead_code, unused_imports)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::checks18::{get, go, put, try_get, Step as S, W};
use crate::checks41::close_dialogs;
use crate::editor::Editor;

pub fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r49: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

thread_local! {
    static DONE: Cell<bool> = const { Cell::new(false) };
}

pub fn round49_checks(ed: &Rc<Editor>) {
    crate::hold_screenshot(true);
    let part = std::env::var("KLADDE_SCREENSHOT_ROUND49").unwrap_or_default();
    eprintln!("kladde-r49: part {part}");
    let s: VecDeque<S> = match part.as_str() {
        "guard79" => guard79(),
        "login74" => login74(),
        "flatpak75" => flatpak75(),
        "flatpak76" => flatpak76(),
        "terminal78" => terminal78(),
        "home80" => home80(),
        "bytes81" => bytes81(),
        "codex82" => codex82(),
        _ => VecDeque::new(),
    };
    go(
        ed.clone(),
        s,
        Box::new(|ed| {
            close_dialogs(ed);
            eprintln!("kladde-r49: done");
            DONE.with(|d| d.set(true));
            crate::hold_screenshot(false);
        }),
    );
}

// ------------------------------------------------------------------ helpers

pub(crate) fn base() -> PathBuf {
    crate::checks18::dir().join("r49")
}
pub(crate) fn sub(name: &str) -> PathBuf {
    base().join(name)
}
pub(crate) fn marker() -> PathBuf {
    sub("sentinel-ran")
}
pub(crate) fn log() -> PathBuf {
    sub("log.txt")
}

pub(crate) fn script(p: &Path, body: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The folder with a link to `sh` (the only tool the scripts need).
pub(crate) fn tools() -> PathBuf {
    let t = sub("tools");
    std::fs::create_dir_all(&t).unwrap();
    if !t.join("sh").exists() {
        std::os::unix::fs::symlink("/bin/sh", t.join("sh")).unwrap();
    }
    t
}

pub(crate) fn path_of(dirs: &[PathBuf]) -> String {
    dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(":")
}

/// A fake agent: its name, its folder and every argument, one per line.
pub(crate) fn fake_agent(dir: &Path, name: &str) {
    script(
        &dir.join(name),
        &format!("{{ echo \"agent ${{0##*/}}\"; echo \"pwd $PWD\"; for a in \"$@\"; do printf 'arg %s\\n' \"$a\"; done; echo end; }} >> '{}'\n", log().display()),
    );
}

/// A fake terminal that runs its command (`skip` options first).
pub(crate) fn fake_terminal(dir: &Path, name: &str, skip: usize) {
    script(&dir.join(name), &format!("echo \"terminal {name}\" >> '{}'\nshift {skip}\nexec \"$@\"\n", log().display()));
}

/// A fake terminal that only notes its arguments – never runs them.
pub(crate) fn noting_terminal(dir: &Path, name: &str) {
    script(&dir.join(name), &format!("echo \"terminal {name} $*\" >> '{}'\n", log().display()));
}

pub(crate) fn sentinel(p: &Path) {
    script(p, &format!("echo ran > '{}'\n", marker().display()));
}

pub(crate) fn clean() {
    let _ = std::fs::remove_file(marker());
    let _ = std::fs::remove_file(log());
}

pub(crate) fn log_text() -> String {
    std::fs::read_to_string(log()).unwrap_or_default()
}

pub(crate) fn state() -> String {
    format!("sentinel ran {}, log {:?}", marker().exists(), log_text())
}

pub(crate) fn open_doc(s: &mut VecDeque<S>, key: &'static str, file: PathBuf) {
    s.push_back(Box::new(move |ed| {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "eins\n").unwrap();
        ed.open_file(gio::File::for_path(&file), move |r| {
            if let Ok(d) = r {
                put(key, &d)
            }
        });
        W::Until(Box::new(move || try_get(key).is_some_and(|d| !d.loading.get())), 30_000)
    }));
    s.push_back(Box::new(move |ed| {
        close_dialogs(ed);
        ed.select_doc(&get(key));
        W::Ms(200)
    }));
}

pub(crate) fn hand(ed: &Rc<Editor>, id: &str) {
    crate::agentui::refresh(ed);
    ed.actions.activate_action("run-agent", Some(&id.to_variant()));
}

// ------------------------------------------------------------------ #79

/// Issue #79: (a) KLADDE_ISOLATED alone switches the guard of the terminal script
/// on; (b) in a check run without KLADDE_TEST_AGENT_DIRS no agent of the system
/// (e.g. /usr/bin/claude) is handed to the terminal; (c) a link in the folder of
/// fake terminals to a program outside never starts.
fn guard79() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        fake_agent(&sub("agents"), "claude");
        fake_terminal(&sub("fakes"), "ptyxis", 2);
        sentinel(&sub("outside").join("xdg-terminal-exec"));
        noting_terminal(&sub("noting"), "ptyxis");
        sentinel(&sub("outside").join("sentinel"));
        std::fs::create_dir_all(sub("linked")).unwrap();
        if !sub("linked").join("ptyxis").exists() {
            std::os::unix::fs::symlink(sub("outside").join("sentinel"), sub("linked").join("ptyxis")).unwrap();
        }
        W::Ms(100)
    }));
    open_doc(&mut s, "f", sub("repo").join("a.txt"));
    // a) only KLADDE_ISOLATED
    s.push_back(Box::new(|ed| {
        clean();
        std::env::remove_var("KLADDE_TEST_NO_LAUNCH");
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes"), sub("outside"), tools(), sub("agents")]));
        hand(ed, "claude");
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        std::env::set_var("KLADDE_TEST_NO_LAUNCH", "1");
        check("guard79-isolated-alone-switches-the-guard-on", !marker().exists() && !log_text().contains("agent"), state());
        W::Ms(100)
    }));
    // b) no KLADDE_TEST_AGENT_DIRS: the system's agents are not taken
    s.push_back(Box::new(|ed| {
        clean();
        std::env::remove_var("KLADDE_TEST_AGENT_DIRS");
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("noting"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("noting"), tools()]));
        hand(ed, "claude");
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        let l = log_text();
        let base = base().display().to_string();
        // every path the terminal got must be inside the check's folder
        let outside: Vec<&str> = l.split_whitespace().filter(|w| w.starts_with('/') && !w.starts_with(&base)).collect();
        check("guard79-no-system-agent-in-a-check-run", outside.is_empty() && !l.contains("claude"), format!("log {l:?}; paths outside {outside:?}"));
        W::Ms(100)
    }));
    // c) a link in the folder of fakes
    s.push_back(Box::new(|ed| {
        clean();
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("linked"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("linked"), tools(), sub("agents")]));
        hand(ed, "claude");
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        check("guard79-link-to-outside-never-starts", !marker().exists(), state());
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #74

/// Issue #74: the agent runs with the login shell's PATH it was found with. The
/// login shell is the fake tools/testdata/agent-login-shell (KLADDE_TEST_AGENT_SHELL,
/// asked at the start): its PATH is the folder `login` of this check, with a fake
/// `fakenode` that the fake agent needs (like an npm agent needs node under nvm).
fn login74() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        script(&sub("login").join("fakenode"), &format!("echo \"node ran\" >> '{}'\n", log().display()));
        script(&sub("agents74").join("claude"), &format!("fakenode && echo \"agent ok\" >> '{}'\n", log().display()));
        fake_terminal(&sub("fakes74"), "ptyxis", 2);
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents74"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes74"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes74"), tools(), sub("agents74")]));
        W::Ms(1500)
    }));
    open_doc(&mut s, "f", sub("repo74").join("a.txt"));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "claude");
        W::Until(Box::new(|| log_text().contains("agent ok") || log_text().contains("node ran")), 5_000)
    }));
    s.push_back(Box::new(|_ed| {
        let shell = std::env::var("KLADDE_TEST_AGENT_SHELL").unwrap_or_default();
        check("login74-agent-gets-the-login-path", log_text().contains("node ran") && log_text().contains("agent ok"), format!("{}; fake login shell {shell:?}", state()));
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #75

/// Issue #75: in the Flatpak, a file from the document portal is named by its host
/// path in the copied line (folder and message), not by /run/user/UID/doc/<id>.
/// The portal is a fake (KLADDE_TEST_PORTAL_ROOT, KLADDE_TEST_PORTAL_MAP); nothing
/// is started – the Flatpak only copies.
fn flatpak75() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        let info = sub("flatpak-info");
        std::fs::create_dir_all(base()).unwrap();
        std::fs::write(&info, "[Application]\nname=app.kladde.Kladde\n").unwrap();
        std::env::set_var("KLADDE_TEST_FLATPAK_INFO", &info);
        std::env::set_var("KLADDE_TEST_PORTAL_ROOT", sub("doc"));
        std::env::set_var("KLADDE_TEST_PORTAL_MAP", "4f2a9c=/home/u/Projekte/demo/notes.txt");
        W::Ms(100)
    }));
    open_doc(&mut s, "p", sub("doc").join("4f2a9c").join("notes.txt"));
    s.push_back(Box::new(|ed| {
        crate::agentui::LAST_COPIED.with(|l| l.borrow_mut().clear());
        hand(ed, "claude");
        W::Until(Box::new(|| crate::agentui::LAST_COPIED.with(|l| !l.borrow().is_empty())), 5_000)
    }));
    s.push_back(Box::new(|_ed| {
        let copied = crate::agentui::LAST_COPIED.with(|l| l.borrow().clone());
        let ok = copied.starts_with("cd /home/u/Projekte/demo && claude 'Kladde++: ") && copied.contains("notes.txt") && !copied.contains("/doc/");
        check("flatpak75-host-path-not-the-portal-path", ok, format!("copied {copied:?}"));
        std::env::remove_var("KLADDE_TEST_FLATPAK_INFO");
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #76

/// Issue #76: in the Flatpak an agent without a prompt argument (Aider) – the
/// clipboard first gets the command, and the first message is one click away (a
/// dialog with „Nachricht kopieren“). Nothing is started.
fn flatpak76() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        std::fs::create_dir_all(base()).unwrap();
        let info = sub("flatpak-info");
        std::fs::write(&info, "[Application]\nname=app.kladde.Kladde\n").unwrap();
        std::env::set_var("KLADDE_TEST_FLATPAK_INFO", &info);
        W::Ms(100)
    }));
    open_doc(&mut s, "a", sub("repo76").join("notes.txt"));
    s.push_back(Box::new(|ed| {
        crate::agentui::LAST_COPIED.with(|l| l.borrow_mut().clear());
        hand(ed, "aider");
        W::Until(Box::new(|| crate::agentui::LAST_COPIED.with(|l| !l.borrow().is_empty())), 5_000)
    }));
    s.push_back(Box::new(|ed| {
        let first = crate::agentui::LAST_COPIED.with(|l| l.borrow().clone());
        let dlg = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok());
        let body = dlg.as_ref().map(|d| d.body().to_string()).unwrap_or_default();
        if let Some(d) = &dlg {
            d.emit_by_name::<()>("response", &[&"message"]);
            d.force_close();
        }
        let then = crate::agentui::LAST_COPIED.with(|l| l.borrow().clone());
        let ok = first.starts_with("cd ") && first.ends_with("&& aider") && body.contains(&first) && then.starts_with("Kladde++: ") && then.contains("notes.txt");
        check("flatpak76-command-then-the-first-message", ok, format!("first copied {first:?}; dialog {:?}; then copied {then:?}", body.chars().take(120).collect::<String>()));
        std::env::remove_var("KLADDE_TEST_FLATPAK_INFO");
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #78

/// Issue #78: a terminal that fails (status 1, like xdg-terminal-exec without a
/// configured terminal) is followed by the next one; when every one found fails,
/// a message names them.
fn terminal78() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        fake_agent(&sub("agents78"), "claude");
        script(&sub("fakes78").join("xdg-terminal-exec"), &format!("echo \"xdg failed\" >> '{}'\nexit 1\n", log().display()));
        fake_terminal(&sub("fakes78"), "ptyxis", 2);
        script(&sub("fakes78b").join("xdg-terminal-exec"), &format!("echo \"xdg failed\" >> '{}'\nexit 1\n", log().display()));
        script(&sub("fakes78b").join("ptyxis"), &format!("echo \"ptyxis failed\" >> '{}'\nexit 4\n", log().display()));
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents78"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes78"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes78"), tools(), sub("agents78")]));
        W::Ms(100)
    }));
    open_doc(&mut s, "f", sub("repo78").join("a.txt"));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "claude");
        W::Until(Box::new(|| log_text().contains("\nend")), 5_000)
    }));
    s.push_back(Box::new(|_ed| {
        let l = log_text();
        check("terminal78-next-terminal-after-a-failing-one", l.starts_with("xdg failed\nterminal ptyxis\nagent claude"), state());
        W::Ms(100)
    }));
    s.push_back(Box::new(|ed| {
        clean();
        close_dialogs(ed);
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes78b"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes78b"), tools(), sub("agents78")]));
        hand(ed, "claude");
        let ed = ed.clone();
        W::Until(Box::new(move || ed.window.visible_dialog().is_some()), 5_000)
    }));
    s.push_back(Box::new(|ed| {
        let dlg = ed.window.visible_dialog().and_then(|d| d.downcast::<adw::AlertDialog>().ok());
        let heading = dlg.as_ref().and_then(|d| d.heading()).map(|h| h.to_string()).unwrap_or_default();
        let body = dlg.as_ref().map(|d| d.body().to_string()).unwrap_or_default();
        close_dialogs(ed);
        check(
            "terminal78-all-failed-says-so",
            heading == "Terminal konnte nicht starten" && body.contains("xdg-terminal-exec (1)") && body.contains("ptyxis (4)"),
            format!("dialog {heading:?} / {body:?}; {}", state()),
        );
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #80

/// Issue #80: with a repository in the home folder itself (dotfiles), a file in
/// ~/Dokumente/notizen gets its own folder as project, not the whole home. (The
/// home folder is the isolated run's own.)
fn home80() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        let home = glib::home_dir();
        std::fs::create_dir_all(home.join(".git")).unwrap();
        fake_agent(&sub("agents80"), "claude");
        fake_terminal(&sub("fakes80"), "ptyxis", 2);
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents80"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes80"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes80"), tools(), sub("agents80")]));
        W::Ms(100)
    }));
    open_doc(&mut s, "h", glib::home_dir().join("Dokumente").join("notizen").join("a.txt"));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "claude");
        W::Until(Box::new(|| log_text().contains("\nend")), 5_000)
    }));
    s.push_back(Box::new(|_ed| {
        let want = glib::home_dir().join("Dokumente").join("notizen");
        let l = log_text();
        check("home80-home-repository-is-no-project", l.contains(&format!("pwd {}\n", want.display())) && l.contains("„a.txt“"), format!("want pwd {}; {}", want.display(), state()));
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #81

/// Issue #81: a folder whose name is no UTF-8 is passed exactly (the agent runs in
/// it); a file whose name is no UTF-8 can't be named in the first message – the
/// hand-over refuses it and says why, nothing starts.
fn bytes81() -> VecDeque<S> {
    use std::os::unix::ffi::OsStrExt;
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|_ed| {
        fake_agent(&sub("agents81"), "claude");
        fake_terminal(&sub("fakes81"), "ptyxis", 2);
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents81"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes81"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes81"), tools(), sub("agents81")]));
        W::Ms(100)
    }));
    let odd_dir = sub(std::str::from_utf8(b"x").unwrap()).join(std::ffi::OsStr::from_bytes(b"proj-\xff-dir"));
    let odd_dir2 = odd_dir.clone();
    open_doc(&mut s, "u", odd_dir.join("a.txt"));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "claude");
        W::Until(Box::new(|| log_text().contains("\nend") || std::fs::read(log()).is_ok_and(|b| b.windows(4).any(|w| w == b"\nend"))), 5_000)
    }));
    s.push_back(Box::new(move |_ed| {
        let bytes = std::fs::read(log()).unwrap_or_default();
        let mut want = b"pwd ".to_vec();
        want.extend_from_slice(odd_dir2.as_os_str().as_bytes());
        want.push(b'\n');
        let ok = bytes.windows(want.len()).any(|w| w == want.as_slice()) && bytes.windows(13).any(|w| w == b"agent claude\n");
        check("bytes81-folder-not-utf8-passed-exactly", ok, format!("log {:?}", String::from_utf8_lossy(&bytes)));
        W::Ms(100)
    }));
    open_doc(&mut s, "v", sub("plain81").join(std::ffi::OsStr::from_bytes(b"b\xfe.txt")));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "claude");
        W::Ms(2500)
    }));
    s.push_back(Box::new(|_ed| {
        let bytes = std::fs::read(log()).unwrap_or_default();
        check("bytes81-file-name-not-utf8-refused", bytes.is_empty(), format!("log {:?}", String::from_utf8_lossy(&bytes)));
        W::Ms(100)
    }));
    s
}

// ------------------------------------------------------------------ #82

/// Issue #82: with MCP switched on, (the fake) Codex gets Kladde++'s server for this
/// session through `-c mcp_servers.kladde.command=… -c mcp_servers.kladde.args=[…]`
/// before the first message – no hint to set it up in the message.
fn codex82() -> VecDeque<S> {
    let mut s: VecDeque<S> = VecDeque::new();
    s.push_back(Box::new(|ed| {
        fake_agent(&sub("agents82"), "codex");
        fake_terminal(&sub("fakes82"), "ptyxis", 2);
        std::env::set_var("KLADDE_TEST_AGENT_DIRS", sub("agents82"));
        std::env::set_var("KLADDE_TEST_TERMINAL_DIR", sub("fakes82"));
        std::env::set_var("KLADDE_TEST_AGENT_PATH", path_of(&[sub("fakes82"), tools(), sub("agents82")]));
        ed.settings.borrow_mut().mcp_enabled = true;
        W::Ms(100)
    }));
    open_doc(&mut s, "c", sub("repo82").join("a.txt"));
    s.push_back(Box::new(|ed| {
        clean();
        hand(ed, "codex");
        W::Until(Box::new(|| log_text().contains("\nend")), 5_000)
    }));
    s.push_back(Box::new(|ed| {
        let l = log_text();
        let args: Vec<&str> = l.lines().filter_map(|x| x.strip_prefix("arg ")).collect();
        let (cmd, _) = crate::mcp::mcp_command();
        let ok = args.len() == 5
            && args[0] == "-c"
            // (the path of the test program has no " or \ – TOML quotes it plainly)
            && args[1] == format!("mcp_servers.kladde.command=\"{cmd}\"")
            && args[2] == "-c"
            && args[3] == "mcp_servers.kladde.args=[\"--mcp\"]"
            && args[4].starts_with("Kladde++: ")
            && !args[4].contains("--mcp");
        ed.settings.borrow_mut().mcp_enabled = false;
        check("codex82-session-mcp-through-c", ok, format!("args {args:?}"));
        W::Ms(100)
    }));
    s
}
