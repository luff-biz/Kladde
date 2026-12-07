// SPDX-License-Identifier: GPL-3.0-or-later
//! Issue #71: hand the current file to a local coding agent (no GTK here – the
//! window part is agentui.rs).
//!
//! * Which agents are known and how each one is started: one call per agent,
//!   taken from its own `--help` (claude 2.1, codex-cli 0.166, opencode 1.19,
//!   qwen 0.18, codewhale 0.10). Agents whose help could not be read here
//!   (Gemini CLI, Aider, Goose, Crush) start without arguments; the prompt goes to
//!   the clipboard. Never an option that skips the agent's own confirmations.
//! * Where they are: the PATH of the session, the PATH of the login shell (asked
//!   once, with a time limit) and the usual install folders – a program started
//!   from the GNOME menu does not see PATH entries made in ~/.bashrc.
//! * How they run: in a terminal (xdg-terminal-exec, Ptyxis, GNOME Console, GNOME
//!   Terminal, Konsole, xterm – the first one there), in the project folder of the
//!   file. Every path and argument is one argv entry – never part of shell code.

use std::io::Read;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How an agent takes the first prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `claude <prompt>` – an interactive session; `--mcp-config <json>` adds
    /// MCP servers for this session only ("Load MCP servers from JSON files or
    /// strings")
    Claude,
    /// `codex <prompt>` – "Optional user prompt to start the session"; issue #82:
    /// `-c key=value` ("Override a configuration value that would otherwise be
    /// loaded from ~/.codex/config.toml … The value portion is parsed as TOML")
    /// gives the MCP server for this session only: `-c mcp_servers.kladde.command=…
    /// -c mcp_servers.kladde.args=[…]` (the table `mcp_servers` of config.toml with
    /// the fields `command` and `args` of a stdio server, as Codex documents it)
    Codex,
    /// `opencode <project> --prompt <prompt>` – "start opencode tui", "path to
    /// start opencode in"
    OpenCode,
    /// `qwen -i <prompt>` – the positional prompt is one-shot; "-i: Execute the
    /// provided prompt and continue in interactive mode"; `--mcp-config` takes
    /// "inline JSON with {"mcpServers": {...}}"
    Qwen,
    /// `codewhale <prompt>` – the interactive default (`exec` is the
    /// non-interactive one)
    Codewhale,
    /// started without arguments (its help was not read on the development
    /// machine: no guessed options)
    Plain,
}

pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    /// program names, first match wins
    pub programs: &'static [&'static str],
    pub style: Style,
}

pub const AGENTS: &[Agent] = &[
    Agent { id: "claude", name: "Claude Code", programs: &["claude"], style: Style::Claude },
    Agent { id: "codex", name: "Codex", programs: &["codex"], style: Style::Codex },
    Agent { id: "opencode", name: "OpenCode", programs: &["opencode"], style: Style::OpenCode },
    Agent { id: "qwen", name: "Qwen Code", programs: &["qwen"], style: Style::Qwen },
    Agent { id: "codewhale", name: "Codewhale", programs: &["codewhale"], style: Style::Codewhale },
    Agent { id: "gemini", name: "Gemini CLI", programs: &["gemini"], style: Style::Plain },
    Agent { id: "aider", name: "Aider", programs: &["aider"], style: Style::Plain },
    Agent { id: "goose", name: "Goose", programs: &["goose"], style: Style::Plain },
    Agent { id: "crush", name: "Crush", programs: &["crush"], style: Style::Plain },
];

/// Options that skip an agent's own confirmations – never in a call Kladde++
/// makes (checked by a unit test).
#[cfg(test)]
pub const NEVER: &[&str] = &[
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--dangerously-bypass-approvals-and-sandbox",
    "--yolo",
    "-y",
    "--full-auto",
    "--auto",
    "--approve-for-me",
    "--trust",
];

// ---------------------------------------------------------------- finding them

/// The usual install folders (relative ones are in the home folder).
pub const EXTRA_DIRS: &[&str] = &[
    ".local/bin",
    "bin",
    ".npm-global/bin",
    ".opencode/bin",
    ".bun/bin",
    ".cargo/bin",
    ".deno/bin",
    ".claude/local",
    ".volta/bin",
    ".local/share/pnpm",
    ".yarn/bin",
    "/usr/local/bin",
    "/usr/bin",
];

/// Where to look, in order and without doubles: the session's PATH, the login
/// shell's PATH, the usual folders.
pub fn search_dirs(home: &Path, session_path: &str, login_path: Option<&str>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if p.is_absolute() && !out.contains(&p) {
            out.push(p);
        }
    };
    for part in session_path.split(':').chain(login_path.unwrap_or("").split(':')) {
        if !part.is_empty() {
            add(PathBuf::from(part));
        }
    }
    for d in EXTRA_DIRS {
        add(if d.starts_with('/') { PathBuf::from(d) } else { home.join(d) });
    }
    out
}

fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The known agents found in `dirs`, in the order of AGENTS, with their program.
pub fn find(dirs: &[PathBuf]) -> Vec<(&'static Agent, PathBuf)> {
    let mut out = Vec::new();
    for a in AGENTS {
        let hit = a.programs.iter().find_map(|prog| dirs.iter().map(|d| d.join(prog)).find(|p| is_program(p)));
        if let Some(p) = hit {
            out.push((a, p));
        }
    }
    out
}

/// Issue #74: the PATH of the terminal – the login shell's first (the agent was
/// found with it: nvm, fnm, asdf, ~/.local/bin …), then the session's; without
/// doubles, empty or relative entries.
pub fn merge_paths(login: Option<&str>, session: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in login.unwrap_or("").split(':').chain(session.split(':')) {
        if part.starts_with('/') && !out.contains(&part) {
            out.push(part);
        }
    }
    out.join(":")
}

const PATH_MARK: &str = "__KLADDE_PATH__";

/// The PATH of the person's login shell (`$SHELL -lic`, stdin empty, its own
/// process group, ended after `limit`). None: no answer in time.
pub fn login_shell_path(shell: &Path, limit: Duration) -> Option<String> {
    use std::os::unix::process::CommandExt;
    let fish = shell.file_name().is_some_and(|n| n == "fish");
    let print = if fish { format!("printf '\\n{PATH_MARK}%s\\n' (string join : $PATH)") } else { format!("printf '\\n{PATH_MARK}%s\\n' \"$PATH\"") };
    let mut child = Command::new(shell)
        .args(["-l", "-i", "-c", &print])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    // issue #77: the lines come through a channel and the whole probe has one time
    // limit – a process an rc file started in the background (`foo &`, nohup) may
    // keep stdout open for ever; the reading thread then ends on its own whenever
    // that process does, nobody waits for it
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut r = std::io::BufReader::new(stdout.take(1 << 20));
        let mut line = Vec::new();
        while r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            if tx.send(String::from_utf8_lossy(&line).to_string()).is_err() {
                break;
            }
            line.clear();
        }
    });
    let deadline = Instant::now() + limit;
    let mut found = None;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(l) => {
                if let Some(p) = l.trim_end().strip_prefix(PATH_MARK) {
                    found = Some(p.trim().to_string()).filter(|p| !p.is_empty());
                    break;
                }
            }
            Err(_) => break,
        }
    }
    // the shell (and what it started in its group) goes, also when it is not done
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < Duration::from_millis(300) => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                // SAFETY: kill with a negative pid signals the child's own group
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                let _ = child.wait();
                break;
            }
        }
    }
    found
}

// ---------------------------------------------------------------- the call

/// The project folder of a file: the nearest folder above it with `.git`, else
/// the file's own folder. Issue #80: never the home folder itself – with a
/// dotfiles repository in $HOME every file outside another repository would get
/// the whole home as its project (the agent would start in it and may scan it);
/// the file's own folder then.
pub fn project_dir(file: &Path, home: &Path) -> PathBuf {
    let start = file.parent().unwrap_or(Path::new("/"));
    let home_real = std::fs::canonicalize(home).ok();
    let mut d = Some(start);
    while let Some(x) = d {
        if x.join(".git").exists() {
            let is_home = x == home || home_real.as_deref().is_some_and(|h| std::fs::canonicalize(x).ok().as_deref() == Some(h));
            return if is_home { start.to_path_buf() } else { x.to_path_buf() };
        }
        d = x.parent();
    }
    start.to_path_buf()
}

/// `file` relative to `dir` (itself when it is not inside).
/// (issue #81: a path – the caller checks whether it can be named as text)
pub fn relative(file: &Path, dir: &Path) -> PathBuf {
    file.strip_prefix(dir).map(Path::to_path_buf).unwrap_or_else(|_| file.to_path_buf())
}

/// What the agent learns about Kladde++'s MCP server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mcp {
    /// `{"mcpServers":{"kladde":{"command":…,"args":[…]}}}`
    pub config_json: String,
    /// the same as one command line (for the prompt)
    pub command_line: String,
    /// the person allows editing (not only reading)
    pub can_edit: bool,
    /// the program and its arguments (Codex's -c, issue #82)
    pub command: String,
    pub args: Vec<String>,
}

impl Mcp {
    pub fn new(command: &str, args: &[String], can_edit: bool) -> Mcp {
        let config_json = serde_json::json!({ "mcpServers": { "kladde": { "command": command, "args": args } } }).to_string();
        let command_line = std::iter::once(command.to_string()).chain(args.iter().cloned()).map(|a| quote(&a)).collect::<Vec<_>>().join(" ");
        Mcp { config_json, command_line, can_edit, command: command.to_string(), args: args.to_vec() }
    }
}

/// Whether the agent takes MCP servers for one session from the command line.
pub fn session_mcp(style: Style) -> bool {
    matches!(style, Style::Claude | Style::Codex | Style::Qwen)
}

/// A TOML basic string (TOML 1.0 "Basic strings": `"` and `\` escaped, control
/// characters as escapes) – a value of Codex's `-c` (issue #82).
pub fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Codex's options for the MCP server of this session (issue #82).
pub fn codex_mcp(m: &Mcp) -> [String; 4] {
    let args = m.args.iter().map(|a| toml_string(a)).collect::<Vec<_>>().join(", ");
    ["-c".into(), format!("mcp_servers.kladde.command={}", toml_string(&m.command)), "-c".into(), format!("mcp_servers.kladde.args=[{args}]")]
}

/// The first prompt: one line, starting with "Kladde++:" (never an option or a
/// subcommand name of the agent).
pub fn prompt(rel: &str, style: Style, mcp: Option<&Mcp>) -> String {
    let mut p = format!("Kladde++: {}", crate::tr!("Lies die Datei „{}“ und warte dann auf meine Anweisungen.", rel));
    if let Some(m) = mcp {
        p.push(' ');
        if session_mcp(style) {
            p.push_str(if m.can_edit {
                crate::i18n::t("Sie ist in Kladde++ geöffnet: Über den MCP-Server „kladde“ kannst du das offene Dokument direkt bearbeiten – jede Änderung ist dort sichtbar und Schritt für Schritt rückgängig zu machen.")
            } else {
                crate::i18n::t("Sie ist in Kladde++ geöffnet: Über den MCP-Server „kladde“ kannst du das offene Dokument lesen.")
            });
        } else {
            p.push_str(&crate::tr!(
                "Sie ist in Kladde++ geöffnet; Kladde++ bietet dafür einen MCP-Server an (stdio-Befehl: {}). Er ist in dieser Sitzung nicht eingerichtet – richte ihn nicht ohne meine Zustimmung dauerhaft ein.",
                m.command_line
            ));
        }
    }
    p.replace(['\n', '\r'], " ")
}

/// The agent's argv (program first) for `file` in project folder `dir`.
/// (issue #81: program and folder as bytes – a name that is no UTF-8 stays as it is)
pub fn argv(style: Style, program: &OsStr, dir: &Path, prompt: &str, mcp: Option<&Mcp>) -> Vec<OsString> {
    let p = OsString::from(prompt);
    let mut v = vec![program.to_os_string()];
    match style {
        // the prompt first: --mcp-config takes several values
        Style::Claude => {
            v.push(p);
            if let Some(m) = mcp {
                v.extend(["--mcp-config".into(), m.config_json.clone().into()]);
            }
        }
        // (issue #82: the options before the prompt)
        Style::Codex => {
            if let Some(m) = mcp {
                v.extend(codex_mcp(m).into_iter().map(OsString::from));
            }
            v.push(p);
        }
        Style::Codewhale => v.push(p),
        // the folder is absolute: never read as an option
        Style::OpenCode => v.extend([dir.as_os_str().to_os_string(), "--prompt".into(), p]),
        Style::Qwen => {
            v.extend(["-i".into(), p]);
            if let Some(m) = mcp {
                v.extend(["--mcp-config".into(), m.config_json.clone().into()]);
            }
        }
        Style::Plain => {}
    }
    v
}

/// The variables of the own agent command: those of "Ausführen" and
/// $(PROJECT_DIRECTORY).
pub const CUSTOM_VARS: [&str; 9] =
    ["FULL_CURRENT_PATH", "CURRENT_DIRECTORY", "FILE_NAME", "NAME_PART", "EXT_PART", "CURRENT_WORD", "CURRENT_LINE", "CURRENT_COLUMN", "PROJECT_DIRECTORY"];

/// The own agent command as argv: `sh -c <script> kladde-agent <values…>` – the
/// placeholders become shell variables set from the arguments (never shell code
/// made of a file name).
pub fn custom_argv(command: &str, value: impl Fn(&str) -> String) -> Vec<OsString> {
    let (script, env) = crate::runner::expand_vars(command, &CUSTOM_VARS, value);
    let mut head = String::new();
    for (i, (k, _)) in env.iter().enumerate() {
        head.push_str(&format!("{k}=${}\n", i + 1));
    }
    let mut v: Vec<OsString> = vec!["sh".into(), "-c".into(), format!("{head}{script}").into(), "kladde-agent".into()];
    v.extend(env.into_iter().map(|(_, val)| OsString::from(val)));
    v
}

/// Characters that stay unquoted: nothing bash, zsh or fish treats specially
/// anywhere in a word (issue #73: not `=` – zsh expands a leading one – nor `%`).
const SAFE: &[u8] = b"/._-+:,@";

/// One argument that bash, zsh and fish all read literally (issue #73): runs of
/// other characters in single quotes; a `'` and a `\` OUTSIDE of them, in double
/// quotes (`"'"`, `"\\"`) – inside single quotes fish reads `\'` and `\\` as
/// escapes, so `'\''` (POSIX) could end the quote there. Inside the single quotes
/// then is neither `'` nor `\`, so all three shells keep everything as it is;
/// in the double quotes only `\\` is an escape, the same in all three. (Quotes do
/// not stop a program from reading "-x" as an option – the calls never put a
/// file name first: folders are absolute, the file is inside the prompt.)
pub fn quote(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || SAFE.contains(&b)) {
        return s.to_string();
    }
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if !run.is_empty() {
            out.push('\'');
            out.push_str(run);
            out.push('\'');
            run.clear();
        }
    };
    for c in s.chars() {
        match c {
            '\'' => {
                flush(&mut run, &mut out);
                out.push_str("\"'\"");
            }
            '\\' => {
                flush(&mut run, &mut out);
                out.push_str("\"\\\\\"");
            }
            _ => run.push(c),
        }
    }
    flush(&mut run, &mut out);
    if out.is_empty() {
        out.push_str("''");
    }
    out
}

/// The command line to paste into a terminal (Flatpak): `cd <dir> && <argv>`.
/// None (issue #81): a value is no UTF-8 – it can't be put into a line of text.
pub fn command_line(dir: &Path, argv: &[OsString]) -> Option<String> {
    let mut cmd = Vec::new();
    for a in argv {
        cmd.push(quote(a.to_str()?));
    }
    Some(format!("cd {} && {}", quote(dir.to_str()?), cmd.join(" ")))
}

// ---------------------------------------------------------------- the terminal

/// Picks the first terminal there and runs `$inner` in it: argv `kladde-terminal
/// INNER MESSAGE DIR PROGRAM ARGS…` – every value stays one argument. Ptyxis:
/// "ptyxis [OPTION …] [-- BEFEHL ARGUMENTE]" (its --help); the others as their
/// manuals give it. Issue #78: a terminal that fails (a status other than 0 –
/// xdg-terminal-exec without a configured terminal, GNOME Terminal without its
/// server) is followed by the next one; when all found ones fail, the script
/// prints `kladde-terminal-failed: <name> (<status>) …` on stderr (the terminals'
/// own stderr goes nowhere) and ends with 125. The inner script always ends with 0
/// (an agent that ended is no failed terminal). Exit 127: none found. Each
/// program is looked up first and
/// checked by the guard of the tests (issue #72: in a test run only a fake in
/// KLADDE_TEST_TERMINAL_DIR starts – a real terminal anywhere in PATH ends the
/// script with 126), then started by its path.
pub const TERMINAL_SCRIPT: &str = concat!(
    r#"inner=$1; shift
"#,
    crate::terminal_guard!(),
    r#"failed=
for t in xdg-terminal-exec ptyxis kgx gnome-terminal konsole xterm; do
    p=$(command -v "$t" 2>/dev/null) || continue
    kladde_guard "$p"
    case $t in
        xdg-terminal-exec) "$p" sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
        ptyxis) "$p" --new-window -- sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
        kgx) "$p" -- sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
        gnome-terminal) "$p" -- sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
        konsole) "$p" -e sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
        xterm) "$p" -e sh -c "$inner" kladde-agent "$@" 2>/dev/null ;;
    esac
    s=$?
    [ "$s" -eq 0 ] && exit 0
    failed="$failed $t ($s)"
done
if [ -n "$failed" ]; then printf 'kladde-terminal-failed:%s\n' "$failed" >&2; exit 125; fi
exit 127"#
);

/// Inside the terminal: into the folder, the program; when it fails the window
/// stays open with the message until Enter.
pub const INNER_SCRIPT: &str = r#"msg=$1; cd -- "$2" || { printf '%s\n' "$msg"; read -r _; exit 1; }
shift 2
"$@"
s=$?
if [ "$s" -ne 0 ]; then printf '\n%s (%s)\n' "$msg" "$s"; read -r _; fi
exit 0"#;

/// argv of the process Kladde++ starts (`sh -c TERMINAL_SCRIPT …`).
/// (issue #81: the folder as bytes – `cd -- "$2"` gets it exactly)
pub fn terminal_argv(dir: &Path, agent: &[OsString], message: &str) -> Vec<OsString> {
    let mut v: Vec<OsString> = vec!["sh".into(), "-c".into(), TERMINAL_SCRIPT.into(), "kladde-terminal".into(), INNER_SCRIPT.into(), message.into(), dir.as_os_str().to_os_string()];
    v.extend(agent.iter().cloned());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn tmp(tag: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-agents-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Issue #72: a folder with links to exactly the tools the scripts need (only
    /// `sh` – the rest are builtins); PATH never holds /usr/bin or /bin as a whole.
    fn tools(d: &Path) -> PathBuf {
        let t = d.join("tools");
        std::fs::create_dir_all(&t).unwrap();
        if !t.join("sh").exists() {
            std::os::unix::fs::symlink("/bin/sh", t.join("sh")).unwrap();
        }
        t
    }

    /// Issue #72: every process a test starts gets this environment only – PATH of
    /// the test's own folders, its own HOME, no session bus and no display (the
    /// environment is cleared), and the guard of the terminal scripts switched on
    /// with `fakes` as the only place a terminal may come from.
    fn sealed<'a>(c: &'a mut Command, path: &[&Path], fakes: Option<&Path>, home: &Path) -> &'a mut Command {
        let p = path.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(":");
        assert!(!path.iter().any(|d| *d == Path::new("/usr/bin") || *d == Path::new("/bin")));
        c.env_clear().env("PATH", p).env("HOME", home).env("KLADDE_TEST_NO_LAUNCH", "1");
        if let Some(f) = fakes {
            c.env("KLADDE_TEST_TERMINAL_DIR", f);
        }
        c
    }

    fn fake(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn finds_agents_in_path_extra_folders_and_login_path() {
        let home = tmp("find");
        fake(&home.join("p1"), "codex");
        fake(&home.join(".npm-global/bin"), "qwen");
        fake(&home.join(".opencode/bin"), "opencode");
        fake(&home.join("login"), "claude");
        // not executable: not an agent
        std::fs::write(home.join("p1/aider"), "x").unwrap();
        let path = home.join("p1").display().to_string();
        let without_login = find(&search_dirs(&home, &path, None)).iter().map(|(a, _)| a.id).filter(|id| *id != "claude" && *id != "codewhale").collect::<Vec<_>>();
        assert_eq!(without_login, vec!["codex", "opencode", "qwen"]);
        let login = home.join("login").display().to_string();
        let dirs = search_dirs(&home, &path, Some(&login));
        let found = find(&dirs);
        let claude = found.iter().find(|(a, _)| a.id == "claude").unwrap();
        // the login shell's PATH comes before /usr/bin
        assert_eq!(claude.1, home.join("login/claude"));
        assert!(!found.iter().any(|(a, _)| a.id == "aider"));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn search_dirs_in_order_without_doubles() {
        let home = PathBuf::from("/home/x");
        let d = search_dirs(&home, "/a:/b::relative:/a", Some("/c:/b"));
        assert_eq!(&d[..3], &[PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")]);
        assert!(d.contains(&home.join(".npm-global/bin")) && d.contains(&home.join(".opencode/bin")) && d.contains(&PathBuf::from("/usr/local/bin")));
        assert_eq!(d.iter().filter(|p| **p == PathBuf::from("/usr/bin")).count(), 1);
    }

    #[test]
    fn login_shell_path_from_a_fake_shell_and_its_time_limit() {
        let d = tmp("shell");
        let sh = d.join("fakesh");
        // prints noise like an rc file, then runs the command like `sh -c`
        std::fs::write(&sh, "#!/bin/sh\necho 'Willkommen'\nPATH=/opt/agents/bin:/usr/bin\nshift 3\nexec /bin/sh -c \"$1\"\n").unwrap();
        std::fs::set_permissions(&sh, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(login_shell_path(&sh, Duration::from_secs(5)).as_deref(), Some("/opt/agents/bin:/usr/bin"));
        let slow = d.join("slowsh");
        std::fs::write(&slow, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        let t = Instant::now();
        assert_eq!(login_shell_path(&slow, Duration::from_millis(300)), None);
        assert!(t.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue #77: an rc file that leaves a background process holding stdout open
    /// does not hold the probe: the PATH comes at once; a shell that never answers
    /// ends at the time limit.
    #[test]
    fn login_shell_probe_is_bounded() {
        let d = tmp("shell77");
        let sh = d.join("bgsh");
        std::fs::write(&sh, "#!/bin/sh\n/bin/sleep 3 &\nPATH=/opt/x/bin\nshift 3\nexec /bin/sh -c \"$1\"\n").unwrap();
        std::fs::set_permissions(&sh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let t = Instant::now();
        assert_eq!(login_shell_path(&sh, Duration::from_secs(2)).as_deref(), Some("/opt/x/bin"));
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
        let mute = d.join("mutesh");
        std::fs::write(&mute, "#!/bin/sh\n/bin/sleep 3 &\n/bin/sleep 3\n").unwrap();
        std::fs::set_permissions(&mute, std::fs::Permissions::from_mode(0o755)).unwrap();
        let t = Instant::now();
        assert_eq!(login_shell_path(&mute, Duration::from_millis(400)), None);
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn project_dir_is_the_git_root_or_the_folder() {
        let d = tmp("proj");
        std::fs::create_dir_all(d.join("repo/.git")).unwrap();
        std::fs::create_dir_all(d.join("repo/src/deep")).unwrap();
        std::fs::create_dir_all(d.join("plain")).unwrap();
        assert_eq!(project_dir(&d.join("repo/src/deep/a.rs"), Path::new("/nonexistent-home")), d.join("repo"));
        assert_eq!(relative(&d.join("repo/src/deep/a.rs"), &d.join("repo")), Path::new("src/deep/a.rs"));
        // a worktree or submodule: .git is a file
        std::fs::create_dir_all(d.join("wt/x")).unwrap();
        std::fs::write(d.join("wt/.git"), "gitdir: ../repo/.git").unwrap();
        assert_eq!(project_dir(&d.join("wt/x/b.txt"), Path::new("/nonexistent-home")), d.join("wt"));
        // issue #80: a repository in the home folder itself is no project
        let home = d.join("home");
        std::fs::create_dir_all(home.join(".git")).unwrap();
        std::fs::create_dir_all(home.join("Dokumente/notizen")).unwrap();
        std::fs::create_dir_all(home.join("code/app/.git")).unwrap();
        std::fs::create_dir_all(home.join("code/app/src")).unwrap();
        assert_eq!(project_dir(&home.join("Dokumente/notizen/a.txt"), &home), home.join("Dokumente/notizen"));
        assert_eq!(project_dir(&home.join("x.txt"), &home), home.clone());
        assert_eq!(project_dir(&home.join("code/app/src/main.rs"), &home), home.join("code/app"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn calls_per_agent() {
        let dir = Path::new("/home/u/My Project");
        let m = Mcp::new("/usr/bin/kladde", &["--mcp".to_string()], true);
        let p = "Kladde++: x";
        assert_eq!(argv(Style::Claude, OsStr::new("/bin/claude"), dir, p, None), ["/bin/claude", p]);
        assert_eq!(argv(Style::Claude, OsStr::new("/bin/claude"), dir, p, Some(&m)), ["/bin/claude", p, "--mcp-config", m.config_json.as_str()]);
        // issue #82: Codex gets the server for this session through -c
        assert_eq!(argv(Style::Codex, OsStr::new("codex"), dir, p, None), ["codex", p]);
        assert_eq!(
            argv(Style::Codex, OsStr::new("codex"), dir, p, Some(&m)),
            ["codex", "-c", r#"mcp_servers.kladde.command="/usr/bin/kladde""#, "-c", r#"mcp_servers.kladde.args=["--mcp"]"#, p]
        );
        assert_eq!(argv(Style::OpenCode, OsStr::new("opencode"), dir, p, None), ["opencode", "/home/u/My Project", "--prompt", p]);
        assert_eq!(argv(Style::Qwen, OsStr::new("qwen"), dir, p, Some(&m)), ["qwen", "-i", p, "--mcp-config", m.config_json.as_str()]);
        assert_eq!(argv(Style::Codewhale, OsStr::new("codewhale"), dir, p, None), ["codewhale", p]);
        assert_eq!(argv(Style::Plain, OsStr::new("aider"), dir, p, Some(&m)), ["aider"]);
        assert_eq!(m.config_json, r#"{"mcpServers":{"kladde":{"args":["--mcp"],"command":"/usr/bin/kladde"}}}"#);
        // never an option that skips the agent's confirmations
        for a in AGENTS {
            for mcp in [None, Some(&m)] {
                let v = argv(a.style, OsStr::new(a.programs[0]), dir, &prompt("a.txt", a.style, mcp), mcp);
                assert!(!v.iter().any(|x| NEVER.contains(&x.to_str().unwrap())), "{} {v:?}", a.id);
            }
        }
    }

    #[test]
    fn the_prompt_is_one_line_and_starts_safely() {
        let m = Mcp::new("kladde", &["--mcp".to_string()], true);
        for style in [Style::Claude, Style::Codex, Style::Qwen] {
            let p = prompt("src/neu\nzeile.rs", style, Some(&m));
            assert!(p.starts_with("Kladde++: ") && !p.contains('\n'), "{p}");
            assert!(p.contains("src/neu zeile.rs"));
        }
        assert!(prompt("a", Style::OpenCode, Some(&m)).contains("kladde --mcp"));
        assert!(!prompt("a", Style::Codex, Some(&m)).contains("kladde --mcp"));
        assert!(!prompt("a", Style::Claude, Some(&m)).contains("kladde --mcp"));
        assert!(!prompt("a", Style::Claude, None).contains("MCP"));
    }

    #[test]
    fn quoting_cases() {
        for s in ["a b", "it's", "$(rm -rf ~)", "`x`", "zwei\nZeilen", "-n", "", "ä ö", "a\"b", "*?[x]", "x;y|z&"] {
            let q = quote(s);
            let d = tmp("quote");
            let out = sealed(Command::new("/bin/sh").args(["-c", &format!("printf '%s' {q}")]), &[&tools(&d)], None, &d).output().unwrap();
            let _ = std::fs::remove_dir_all(&d);
            assert_eq!(String::from_utf8_lossy(&out.stdout), s, "{s:?} -> {q}");
        }
        assert_eq!(quote("/usr/bin/claude"), "/usr/bin/claude");
        assert_eq!(quote("--mcp"), "--mcp");
        assert_eq!(command_line(Path::new("/a b/c'd"), &["claude".into(), "Kladde++: x".into()]).as_deref(), Some(r#"cd '/a b/c'"'"'d' && claude 'Kladde++: x'"#));
    }

    #[test]
    fn custom_command_values_are_arguments_not_code() {
        let v = custom_argv("mytool --file $(FULL_CURRENT_PATH) --root $(PROJECT_DIRECTORY)", |n| match n {
            "FULL_CURRENT_PATH" => "/p/a b;$(touch x).txt".into(),
            "PROJECT_DIRECTORY" => "/p".into(),
            _ => String::new(),
        });
        assert_eq!(&v[..2], ["sh", "-c"]);
        assert!(!v[2].to_str().unwrap().contains("touch"), "{:?}", v[2]);
        assert_eq!(&v[4..], ["/p/a b;$(touch x).txt", "/p"]);
        // run with a fake tool: the values arrive as they are
        let d = tmp("custom");
        let tool = d.join("mytool");
        std::fs::write(&tool, "#!/bin/sh\nfor a in \"$@\"; do printf '[%s]' \"$a\"; done\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = sealed(Command::new("/bin/sh").args(&v[1..]), &[&d, &tools(&d)], None, &d).current_dir(&d).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "[--file][/p/a b;$(touch x).txt][--root][/p]");
        assert!(!d.join("x").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_terminal_script_picks_in_order_and_keeps_arguments() {
        let d = tmp("term");
        let log = d.join("log");
        // a fake terminal that runs its command (like a real one would, without a window)
        let term = |name: &str| {
            let p = d.join(name);
            let skip = match name {
                "ptyxis" => 2,
                "konsole" | "xterm" => 1,
                "kgx" | "gnome-terminal" => 1,
                _ => 0,
            };
            std::fs::write(&p, format!("#!/bin/sh\necho {name} >> '{}'\nshift {skip}\nexec \"$@\"\n", log.display())).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let agent = d.join("agent");
        std::fs::write(&agent, format!("#!/bin/sh\npwd >> '{}'\nfor a in \"$@\"; do printf '[%s]\\n' \"$a\" >> '{}'; done\n", log.display(), log.display())).unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
        let work = d.join("my dir");
        std::fs::create_dir_all(&work).unwrap();
        let tl = tools(&d);
        let run = |path: &[&Path]| {
            let _ = std::fs::remove_file(&log);
            let v = terminal_argv(&work, &[agent.clone().into_os_string(), "a 'b' $c".into(), "-x".into()], "Fehler");
            assert_eq!(v[0], "sh");
            let st = sealed(Command::new("/bin/sh").args(&v[1..]), path, Some(&d), &d).stdin(Stdio::null()).status().unwrap();
            (st.code(), std::fs::read_to_string(&log).unwrap_or_default())
        };
        let only = d.join("only");
        std::fs::create_dir_all(&only).unwrap();
        for t in ["ptyxis", "xterm"] {
            term(t);
        }
        // ptyxis before xterm
        let (code, l) = run(&[&d, &tl]);
        assert_eq!(code, Some(0));
        assert_eq!(l, format!("ptyxis\n{}\n[a 'b' $c]\n[-x]\n", work.display()));
        // none: 127
        let (code, _) = run(&[&only, &tl]);
        assert_eq!(code, Some(127));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue #72: a terminal outside the folder of fakes is never started – here a
    /// "real" sentinel xdg-terminal-exec in a folder after the fakes (it comes
    /// first in the order of terminals); the fake Ptyxis does not start either
    /// (refused, not skipped). Without a folder of fakes nothing starts at all.
    #[test]
    fn the_guard_never_starts_a_terminal_outside_the_fakes() {
        let d = tmp("guard");
        let fakes = d.join("fakes");
        let outside = d.join("outside");
        let marker = d.join("sentinel-ran");
        let log = d.join("log");
        std::fs::create_dir_all(&fakes).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let script = |p: PathBuf, body: String| {
            std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(outside.join("xdg-terminal-exec"), format!("echo ran > '{}'\n", marker.display()));
        script(fakes.join("ptyxis"), format!("echo fake >> '{}'\n", log.display()));
        let tl = tools(&d);
        let agent = fakes.join("agent");
        script(agent.clone(), format!("echo agent >> '{}'\n", log.display()));
        let v = terminal_argv(&d, &[agent.clone().into_os_string()], "Fehler");
        for fk in [Some(fakes.as_path()), None] {
            let out = sealed(Command::new("/bin/sh").args(&v[1..]), &[&fakes, &outside, &tl], fk, &d).stdin(Stdio::null()).output().unwrap();
            assert_eq!(out.status.code(), Some(126), "{fk:?} {}", String::from_utf8_lossy(&out.stderr));
            assert!(!marker.exists(), "the sentinel ran");
            assert!(!log.exists(), "the fake terminal started although a real one was found first");
            assert!(String::from_utf8_lossy(&out.stderr).contains("is not started"));
        }
        // the same with the terminal of "Ausführen"
        let out = sealed(Command::new("/bin/sh").args(["-c", crate::runner::TERMINAL_SCRIPT]).env("KLADDE_DIR", &d), &[&fakes, &outside, &tl], Some(&fakes), &d).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(126));
        assert!(!marker.exists(), "the sentinel ran (Ausführen)");
        // both scripts carry the same guard
        assert!(TERMINAL_SCRIPT.contains(crate::runner::TERMINAL_GUARD) && crate::runner::TERMINAL_SCRIPT.contains(crate::runner::TERMINAL_GUARD));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The words of fish (its documented quoting rules, fish 3/4 "Quotes"): in
    /// single quotes `\'` and `\\` are escapes; in double quotes `\"`, `\$`, `\\` and
    /// a backslash-newline, and `$` expands; outside quotes a backslash escapes and
    /// many characters are special. None: the text is not read literally.
    fn fish_word(q: &str) -> Option<String> {
        let c: Vec<char> = q.chars().collect();
        let (mut i, mut out) = (0, String::new());
        while i < c.len() {
            match c[i] {
                '\'' => {
                    i += 1;
                    loop {
                        let ch = *c.get(i)?;
                        if ch == '\'' {
                            break;
                        }
                        if ch == '\\' && matches!(c.get(i + 1), Some('\'') | Some('\\')) {
                            out.push(c[i + 1]);
                            i += 2;
                            continue;
                        }
                        out.push(ch);
                        i += 1;
                    }
                    i += 1;
                }
                '"' => {
                    i += 1;
                    loop {
                        let ch = *c.get(i)?;
                        match ch {
                            '"' => break,
                            '$' => return None,
                            '\\' if matches!(c.get(i + 1), Some('"') | Some('$') | Some('\\')) => {
                                out.push(c[i + 1]);
                                i += 2;
                                continue;
                            }
                            _ => out.push(ch),
                        }
                        i += 1;
                    }
                    i += 1;
                }
                ch if ch.is_ascii_alphanumeric() || "/._-+:,@".contains(ch) => {
                    out.push(ch);
                    i += 1;
                }
                _ => return None,
            }
        }
        Some(out)
    }

    /// zsh beyond POSIX (zshexpn "= expansion", "Filename Expansion"): an unquoted
    /// leading `=` or `~` and unquoted glob characters are expanded.
    fn zsh_literal(q: &str) -> bool {
        let unquoted_head = !q.starts_with('\'') && !q.starts_with('"');
        !(unquoted_head && (q.starts_with('=') || q.starts_with('~')))
    }

    /// Issue #73: the copied command line is literal and safe in bash/sh (run),
    /// fish and zsh (their documented rules) – also for names with `\` and `'`.
    #[test]
    fn quoting_is_literal_in_sh_fish_and_zsh() {
        let cases = [
            "a\\'; touch /tmp/pwned; #",
            "it's",
            "back\\slash",
            "=notes.txt",
            "~user",
            "50%",
            "$(id)",
            "a\nb",
            "x=1",
            "\\'\\",
            "",
            "plain/path-1.txt",
            "a\"b",
            "{a,b}",
            "*",
        ];
        let d = tmp("q73");
        for s in cases {
            let q = quote(s);
            assert_eq!(fish_word(&q).as_deref(), Some(s), "fish: {s:?} -> {q}");
            assert!(zsh_literal(&q), "zsh: {s:?} -> {q}");
            let out = sealed(Command::new("/bin/sh").args(["-c", &format!("printf '%s' {q}")]), &[&tools(&d)], None, &d).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), s, "sh: {s:?} -> {q}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// (On demand, issue #73: the lines for a check with the real shells in a
    /// container – `KLADDE_QUOTE_OUT=<folder>`; `printf '[%s]\n' <quoted>` per case
    /// and the expected output.)
    #[test]
    #[ignore]
    fn write_quoting_cases_for_real_shells() {
        let Some(dir) = std::env::var_os("KLADDE_QUOTE_OUT") else { return };
        let dir = PathBuf::from(dir);
        let cases = ["a\\'; touch /tmp/pwned; #", "it's", "back\\slash", "=notes.txt", "~user", "50%", "$(id)", "a\nb", "x=1", "\\'\\", "", "a\"b", "{a,b}", "*", "ä ö \t tab", "-n"];
        let mut script = String::new();
        let mut want = String::new();
        for s in cases {
            script.push_str(&format!("printf '[%s]\\n' {}\n", quote(s)));
            want.push_str(&format!("[{s}]\n"));
        }
        script.push_str(&format!("{}\n", command_line(Path::new("/tmp/a b'c\\d"), &["printf".into(), "[%s]\\n".into(), "Kladde++: x".into()]).unwrap().replace("cd ", "printf '%s\\n' ")));
        std::fs::write(dir.join("cases.sh"), script).unwrap();
        std::fs::write(dir.join("want.txt"), want).unwrap();
    }

    /// Issue #74: the login shell's PATH comes first, without doubles.
    #[test]
    fn the_terminal_gets_the_login_path() {
        assert_eq!(merge_paths(Some("/home/u/.nvm/v22/bin:/usr/bin"), "/usr/bin:/bin::rel"), "/home/u/.nvm/v22/bin:/usr/bin:/bin");
        assert_eq!(merge_paths(None, "/usr/bin:/bin"), "/usr/bin:/bin");
    }

    /// Issue #78: a failing terminal is followed by the next one; when every one
    /// found fails, 125 and their names on stderr.
    #[test]
    fn a_failing_terminal_is_followed_by_the_next() {
        let d = tmp("term78");
        let fakes = d.join("fakes");
        let log = d.join("log");
        std::fs::create_dir_all(&fakes).unwrap();
        let script = |p: PathBuf, body: String| {
            std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(fakes.join("xdg-terminal-exec"), format!("echo xdg >> '{}'\necho noise >&2\nexit 1\n", log.display()));
        script(fakes.join("ptyxis"), format!("echo ptyxis >> '{}'\nshift 2\nexec \"$@\"\n", log.display()));
        let agent = fakes.join("agent");
        script(agent.clone(), format!("echo agent >> '{}'\nexit 3\n", log.display()));
        let tl = tools(&d);
        let v = terminal_argv(&d, &[agent.clone().into_os_string()], "Fehler");
        let out = sealed(Command::new("/bin/sh").args(&v[1..]), &[&fakes, &tl], Some(&fakes), &d).stdin(Stdio::null()).output().unwrap();
        // the agent's own failure (3) is no failed terminal
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "xdg\nptyxis\nagent\n");
        assert!(out.stderr.is_empty(), "the terminals' own stderr goes nowhere");
        script(fakes.join("ptyxis"), "exit 4\n".into());
        let out = sealed(Command::new("/bin/sh").args(&v[1..]), &[&fakes, &tl], Some(&fakes), &d).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(125));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "kladde-terminal-failed: xdg-terminal-exec (1) ptyxis (4)\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// TOML basic strings (TOML 1.0): the escapes read back.
    fn toml_unquote(t: &str) -> Option<String> {
        let inner = t.strip_prefix('"')?.strip_suffix('"')?;
        let c: Vec<char> = inner.chars().collect();
        let (mut i, mut out) = (0, String::new());
        while i < c.len() {
            match c[i] {
                '\\' => {
                    let e = *c.get(i + 1)?;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'u' => {
                            let h: String = c.get(i + 2..i + 6)?.iter().collect();
                            out.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                            i += 4;
                        }
                        _ => return None,
                    }
                    i += 2;
                }
                // a bare quote or control character is not allowed in a basic string
                ch if ch == '"' || (ch as u32) < 0x20 || ch as u32 == 0x7f => return None,
                ch => {
                    out.push(ch);
                    i += 1;
                }
            }
        }
        Some(out)
    }

    /// Issue #82: the values of Codex's -c are valid TOML strings for every path.
    #[test]
    fn codex_gets_the_server_for_the_session_as_toml() {
        for s in ["/usr/bin/kladde", "/opt/Kladde \"x\"/kladde", "C:\\a\\b", "zeile\nzwei\t\u{1}", "ä ö ü", "flatpak"] {
            assert_eq!(toml_unquote(&toml_string(s)).as_deref(), Some(s), "{s:?} -> {}", toml_string(s));
        }
        let m = Mcp::new("flatpak", &["run".into(), "app.kladde.Kladde".into(), "--mcp".into()], true);
        assert_eq!(codex_mcp(&m)[3], r#"mcp_servers.kladde.args=["run", "app.kladde.Kladde", "--mcp"]"#);
        assert!(session_mcp(Style::Codex) && !session_mcp(Style::OpenCode) && !session_mcp(Style::Codewhale));
    }

    /// Issue #79: the guard is on with KLADDE_ISOLATED alone too; a link in the
    /// folder of fakes (here to a sentinel outside) and a program that is not a
    /// script never start.
    #[test]
    fn the_guard_79_isolated_links_and_binaries() {
        let d = tmp("guard79");
        let fakes = d.join("fakes");
        let outside = d.join("outside");
        let marker = d.join("sentinel-ran");
        std::fs::create_dir_all(&fakes).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let script = |p: PathBuf, body: String| {
            std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let tl = tools(&d);
        let agent = fakes.join("agent");
        script(agent.clone(), "exit 0\n".into());
        let v = terminal_argv(&d, &[agent.clone().into_os_string()], "Fehler");
        let run = |path: &[&Path], fk: &Path| {
            let _ = std::fs::remove_file(&marker);
            let mut c = Command::new("/bin/sh");
            c.args(&v[1..]).env_clear().env("PATH", path.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(":")).env("HOME", &d);
            // only KLADDE_ISOLATED – not KLADDE_TEST_NO_LAUNCH
            c.env("KLADDE_ISOLATED", &d).env("KLADDE_TEST_TERMINAL_DIR", fk).stdin(Stdio::null());
            let out = c.output().unwrap();
            (out.status.code(), marker.exists())
        };
        // a) KLADDE_ISOLATED alone: the sentinel outside is not started
        script(outside.join("xdg-terminal-exec"), format!("echo ran > '{}'\n", marker.display()));
        assert_eq!(run(&[&fakes, &outside, &tl], &fakes), (Some(126), false));
        // c) a link in the folder of fakes to a program outside
        let linked = d.join("linked");
        std::fs::create_dir_all(&linked).unwrap();
        script(outside.join("sentinel"), format!("echo ran > '{}'\n", marker.display()));
        std::os::unix::fs::symlink(outside.join("sentinel"), linked.join("ptyxis")).unwrap();
        assert_eq!(run(&[&linked, &tl], &linked), (Some(126), false));
        // a program in the folder that is not a script (like a copied binary)
        let bin = d.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("ptyxis"), b"\x7fELF\x02\x01\x01\0").unwrap();
        std::fs::set_permissions(bin.join("ptyxis"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(run(&[&bin, &tl], &bin).0, Some(126));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Issue #72: no test of the program puts /usr/bin or /bin into a PATH.
    #[test]
    fn no_test_puts_the_system_folders_into_path() {
        let mut bad = vec![];
        for e in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "rs") {
                let s = std::fs::read_to_string(&p).unwrap_or_default();
                for (i, l) in s.lines().enumerate() {
                    if l.contains(".env(\"PATH\"") && (l.contains("/usr/bin") || l.contains(":/bin")) {
                        bad.push(format!("{}:{}", p.display(), i + 1));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
