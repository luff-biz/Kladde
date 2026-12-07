// SPDX-License-Identifier: GPL-3.0-or-later
//! "Ausführen" without GTK: variables, starting a command (directly, or on
//! the host through `flatpak-spawn --host`), reading its output, stopping its
//! whole process group, and finding "file:line:column" in the output.
//!
//! Safety: the values of $(FULL_CURRENT_PATH) & co. never become shell code.
//! A variable is replaced by `"${KLADDE_…}"` and its value travels as an
//! environment variable – a file called `a b;rm -rf x$(id).txt` stays one
//! argument. Nothing here runs by itself: only the window starts commands, on
//! an action of the person (menu, key, button); MCP and macros can't.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The variables of Notepad++'s "Run" dialog that Kladde++ knows.
pub const VARS: [&str; 8] =
    ["FULL_CURRENT_PATH", "CURRENT_DIRECTORY", "FILE_NAME", "NAME_PART", "EXT_PART", "CURRENT_WORD", "CURRENT_LINE", "CURRENT_COLUMN"];

/// The window actions of "Ausführen" – never recorded in macros, never
/// played, never reachable through MCP.
pub const RUN_ACTIONS: &[&str] = &["run-dialog", "run-saved", "run-manage", "run-stop", "run-panel", "open-terminal", "run-enable"];

pub fn is_run_action(name: &str) -> bool {
    RUN_ACTIONS.contains(&name) || name.starts_with("run-")
}

/// Checks: "sleep N.<token>" – the token (KLADDE_TEST_TOKEN, else process id and
/// time) makes the test processes of one run unique, so parallel runs never
/// count or stop each other's processes.
#[allow(dead_code)]
pub fn test_sleep(n: u32) -> String {
    static TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let t = TOKEN.get_or_init(|| {
        std::env::var("KLADDE_TEST_TOKEN").ok().filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).unwrap_or_else(|| {
            let micros = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_micros()).unwrap_or(0);
            format!("{}{micros:06}", std::process::id())
        })
    });
    format!("sleep {n}.{t}")
}

/// Most output kept in the panel (bytes); the rest is cut off with a notice.
pub const OUTPUT_LIMIT: usize = 5 * 1024 * 1024;

/// Marker the host wrapper writes first on stderr: its process group.
const PGID_MARK: &str = "\u{1b}KLADDE-PGID ";

/// Replaces $(VAR) by a reference to an environment variable that is
/// always ONE argument and never shell code:
/// * outside quotes `"${KLADDE_VAR}"`, inside double quotes and in the body
///   of a heredoc `${KLADDE_VAR}`,
/// * inside single quotes `'"${KLADDE_VAR}"'`, inside $'…' `'"${KLADDE_VAR}"$'`
///   (the escapes after it keep working),
/// * NOT replaced: in comments (`# …`) and in heredocs with a quoted delimiter
///   (`<<'EOF'` – the shell doesn't expand there either).
///
/// File names starting with "-" get "./" in front ($(FILE_NAME), $(NAME_PART)),
/// so `sort $(FILE_NAME)` can't become `sort -ovictim.txt`. Unknown $(…) stay
/// as they are (that is shell syntax the person typed).
pub fn expand(command: &str, value: impl Fn(&str) -> String) -> (String, Vec<(String, String)>) {
    expand_vars(command, &VARS, value)
}

/// `expand` with another list of known variables (issue #71: the agent command
/// also knows $(PROJECT_DIRECTORY)).
pub fn expand_vars(command: &str, vars: &[&str], value: impl Fn(&str) -> String) -> (String, Vec<(String, String)>) {
    #[derive(PartialEq, Clone, Copy)]
    enum Q {
        None,
        Single,
        Ansi,
        Double,
        Comment,
        Heredoc,
        HeredocQuoted,
    }
    let chars: Vec<char> = command.chars().collect();
    let mut out = String::with_capacity(command.len() + 16);
    let mut env: Vec<(String, String)> = Vec::new();
    let mut q = Q::None;
    // heredocs announced on the current line: (delimiter, quoted, strip tabs)
    let mut pending: Vec<(String, bool, bool)> = Vec::new();
    let mut doc: Option<(String, bool)> = None;
    let mut at_line_start = true;
    // open parentheses of an arithmetic $(( … )) / (( … )): "<<" there is a shift
    let mut arith = 0usize;
    // round 19: inside ${ … }, $[ … ] and `…` a "<<" is no heredoc either
    let (mut brace, mut bracket, mut backtick) = (0usize, 0usize, false);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // heredoc body: line by line until the delimiter line
        if matches!(q, Q::Heredoc | Q::HeredocQuoted) && at_line_start {
            let end = chars[i..].iter().position(|c| *c == '\n').map(|p| i + p).unwrap_or(chars.len());
            let line: String = chars[i..end].iter().collect();
            if let Some((delim, strip)) = &doc {
                let l = if *strip { line.trim_start_matches('\t') } else { line.as_str() };
                if l == delim {
                    out.push_str(&line);
                    i = end;
                    doc = None;
                    q = Q::None;
                    at_line_start = false;
                    if let Some((d, quoted, strip)) = (!pending.is_empty()).then(|| pending.remove(0)) {
                        doc = Some((d, strip));
                        q = if quoted { Q::HeredocQuoted } else { Q::Heredoc };
                    }
                    continue;
                }
            }
        }
        at_line_start = false;
        if c == '$' && chars.get(i + 1) == Some(&'(') && !matches!(q, Q::Comment | Q::HeredocQuoted) {
            let rest: String = chars[i + 2..].iter().collect();
            if let Some(j) = rest.find(')') {
                let name = &rest[..j];
                if vars.contains(&name) {
                    let var = format!("KLADDE_{name}");
                    if !env.iter().any(|(k, _)| *k == var) {
                        env.push((var.clone(), defuse(name, value(name))));
                    }
                    out.push_str(&match q {
                        Q::None => format!("\"${{{var}}}\""),
                        Q::Double | Q::Heredoc => format!("${{{var}}}"),
                        Q::Single => format!("'\"${{{var}}}\"'"),
                        Q::Ansi => format!("'\"${{{var}}}\"$'"),
                        Q::Comment | Q::HeredocQuoted => unreachable!(),
                    });
                    i += 2 + name.chars().count() + 1;
                    continue;
                }
            }
        }
        out.push(c);
        match (q, c) {
            (_, '\n') => {
                if q == Q::Comment {
                    q = Q::None;
                }
                if q == Q::None && !pending.is_empty() {
                    let (d, quoted, strip) = pending.remove(0);
                    doc = Some((d, strip));
                    q = if quoted { Q::HeredocQuoted } else { Q::Heredoc };
                }
                at_line_start = true;
            }
            (Q::None | Q::Double | Q::Ansi | Q::Heredoc, '\\') => {
                if let Some(n) = chars.get(i + 1) {
                    out.push(*n);
                    i += 1;
                }
            }
            (Q::None, '$') if chars.get(i + 1) == Some(&'\'') => {
                out.push('\'');
                i += 1;
                q = Q::Ansi;
            }
            (Q::None, '\'') => q = Q::Single,
            (Q::None, '"') => q = Q::Double,
            (Q::None, '$') if chars.get(i + 1) == Some(&'{') => {
                out.push('{');
                i += 1;
                brace += 1;
            }
            (Q::None, '$') if chars.get(i + 1) == Some(&'[') => {
                out.push('[');
                i += 1;
                bracket += 1;
            }
            (Q::None, '}') if brace > 0 => brace -= 1,
            (Q::None, ']') if bracket > 0 => bracket -= 1,
            (Q::None, '`') => backtick = !backtick,
            (Q::None, '(') if arith > 0 => arith += 1,
            (Q::None, '(') if chars.get(i + 1) == Some(&'(') => arith = 1,
            (Q::None, ')') if arith > 0 => arith -= 1,
            (Q::None, '#') if arith == 0 && (i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], ';' | '&' | '|' | '(')) => q = Q::Comment,
            // "<<WORD" starts a heredoc – not "<<<" (here-string), not inside $(( )),
            // ${ }, $[ ] or backticks: in doubt it is NO heredoc, so the variable
            // stays quoted (the safe default)
            (Q::None, '<')
                if arith == 0
                    && brace == 0
                    && bracket == 0
                    && !backtick
                    && (i == 0 || chars[i - 1] != '<')
                    && chars.get(i + 1) == Some(&'<')
                    && chars.get(i + 2) != Some(&'<') =>
            {
                // <<WORD, <<-WORD, <<'WORD', <<"WORD"
                out.push('<');
                i += 2;
                let strip = chars.get(i) == Some(&'-');
                if strip {
                    out.push('-');
                    i += 1;
                }
                while chars.get(i).is_some_and(|c| *c == ' ' || *c == '\t') {
                    out.push(chars[i]);
                    i += 1;
                }
                let mut word = String::new();
                let mut quoted = false;
                while let Some(&ch) = chars.get(i) {
                    if ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | '<' | '>' | '(' | ')') {
                        break;
                    }
                    if ch == '\'' || ch == '"' || ch == '\\' {
                        quoted = true;
                    } else {
                        word.push(ch);
                    }
                    out.push(ch);
                    i += 1;
                }
                if !word.is_empty() {
                    pending.push((word, quoted, strip));
                }
                continue;
            }
            (Q::Single | Q::Ansi, '\'') => q = Q::None,
            (Q::Double, '"') => q = Q::None,
            _ => {}
        }
        i += 1;
    }
    (out, env)
}

/// A file name that starts with "-" would be read as an option: "./" in front.
/// (Words like $(CURRENT_WORD) can't be made safe that way – see README.)
fn defuse(name: &str, v: String) -> String {
    if matches!(name, "FILE_NAME" | "NAME_PART") && v.starts_with('-') {
        format!("./{v}")
    } else {
        v
    }
}

/// Inside Flatpak?
pub fn in_flatpak() -> bool {
    info_path().exists()
}

/// /.flatpak-info – in debug builds a check may give another file
/// (KLADDE_TEST_FLATPAK_INFO) to try "Flatpak without the permission".
fn info_path() -> PathBuf {
    if cfg!(debug_assertions) {
        if let Some(p) = std::env::var_os("KLADDE_TEST_FLATPAK_INFO") {
            return PathBuf::from(p);
        }
    }
    PathBuf::from("/.flatpak-info")
}

/// Why Kladde++ can't start programs by default, and how the person grants it
/// (shown in the preferences and whenever "Ausführen" is refused).
pub const PERMISSION_WHY: &str = "Aus Sicherheitsgründen – Kladde++ ist über MCP auch für KI-Assistenten erreichbar – darf Kladde++ ab Werk keine Programme außerhalb der Sandbox starten. Wer „Ausführen“ nutzen will, gibt das Recht einmal selbst frei, auf eigenes Risiko:";
pub const PERMISSION_GRANT: &str = "flatpak override --user --talk-name=org.freedesktop.Flatpak app.kladde.Kladde";
pub const PERMISSION_REVOKE: &str = "flatpak override --user --no-talk-name=org.freedesktop.Flatpak app.kladde.Kladde";
pub const PERMISSION_RESTART: &str = "Nach dem Freigeben oder Zurücknehmen muss Kladde++ neu gestartet werden.";

/// Whether a /.flatpak-info allows talking to org.freedesktop.Flatpak (needed
/// for `flatpak-spawn --host`).
pub fn info_allows_host(info: &str) -> bool {
    let mut in_policy = false;
    for line in info.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_policy = l == "[Session Bus Policy]";
            continue;
        }
        if in_policy {
            if let Some((name, v)) = l.split_once('=') {
                if name.trim() == "org.freedesktop.Flatpak" && matches!(v.trim(), "talk" | "own") {
                    return true;
                }
            }
        }
    }
    false
}

/// How commands start here; Err: why they can't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Direct,
    Host,
}

pub fn where_to_run() -> Result<Where, String> {
    if !in_flatpak() {
        return Ok(Where::Direct);
    }
    let info = std::fs::read_to_string(info_path()).unwrap_or_default();
    if info_allows_host(&info) {
        Ok(Where::Host)
    } else {
        Err(format!("{PERMISSION_WHY}\n\n{PERMISSION_GRANT}\n\n{PERMISSION_RESTART}"))
    }
}

/// What to run.
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub script: String,
    pub env: Vec<(String, String)>,
    pub dir: Option<PathBuf>,
}

/// The wrapper around every command (directly and on the host): it reports
/// its process group first, then a WATCHER in the same group reads the pipe
/// Kladde++ holds open on stdin (fd 3 here). When that pipe closes – the command
/// ended, or Kladde++ died, even by SIGKILL – the watcher ends the whole group
/// (TERM, after 1 s KILL), so no child outlives Kladde++. The command itself gets
/// an empty stdin.
const WRAPPER: &str = r#"printf '\033KLADDE-PGID %s\n' "$$" >&2
exec 3<&0
( trap '' TERM INT HUP; cat <&3 >/dev/null; kill -TERM -- -$$ 2>/dev/null; sleep 1; kill -KILL -- -$$ 2>/dev/null ) >/dev/null 2>&1 &
exec sh -c "$1" kladde-cmd </dev/null 3<&-"#;

/// On the host: the wrapper in a new session (`setsid -w` waits and returns
/// the exit code). setsid's own messages ("child … did not exit normally" after
/// "Stoppen") go to /dev/null; the command's stderr comes back through fd 4.
const HOST_OUTER: &str = r#"exec setsid -w sh -c "$1" kladde-run "$2" 4>&2 2>/dev/null"#;
const HOST_PRELUDE: &str = "exec 2>&4 4>&-\n";

fn host_wrapper() -> String {
    format!("{HOST_PRELUDE}{WRAPPER}")
}

/// The process to start for `spec`.
pub fn command(spec: &Spec, at: Where, watch_bus: bool) -> Command {
    use std::os::unix::process::CommandExt;
    let mut c = match at {
        Where::Direct => {
            let mut c = Command::new("sh");
            c.args(["-c", WRAPPER, "kladde-run", &spec.script]);
            c.envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            if let Some(d) = &spec.dir {
                c.current_dir(d);
            }
            c
        }
        Where::Host => {
            let mut c = Command::new("flatpak-spawn");
            c.arg("--host");
            if watch_bus {
                // the command ends when Kladde++ ends (also after a crash)
                c.arg("--watch-bus");
            }
            if let Some(d) = &spec.dir {
                c.arg(format!("--directory={}", d.display()));
            }
            for (k, v) in &spec.env {
                c.arg(format!("--env={k}={v}"));
            }
            let w = host_wrapper();
            c.args(["sh", "-c", HOST_OUTER, "kladde-outer", &w, &spec.script]);
            c
        }
    };
    // its own process group here as well: stopping reaches every child
    c.process_group(0);
    c
}

/// What a running command reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Out(String),
    Err(String),
    /// the output went over the limit; the rest is not shown
    Truncated,
    /// exit code, or the signal that ended it
    Exit { code: Option<i32>, signal: Option<i32> },
}

/// A command that runs (or ran).
pub struct Running {
    pid: u32,
    at: Where,
    /// the process group on the host (from the wrapper), 0 = not known yet
    host_pgid: Arc<AtomicI32>,
    done: Arc<AtomicBool>,
    pub started: Instant,
}

/// Decodes chunks of bytes as UTF-8 without breaking characters between chunks.
struct Utf8Chunks(Vec<u8>);

impl Utf8Chunks {
    fn push(&mut self, bytes: &[u8]) -> String {
        self.0.extend_from_slice(bytes);
        let valid = match std::str::from_utf8(&self.0) {
            Ok(_) => self.0.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => self.0.len(), // really invalid: shown with U+FFFD
        };
        let rest = self.0.split_off(valid);
        let text = String::from_utf8_lossy(&self.0).to_string();
        self.0 = rest;
        text
    }
}

/// Starts the command; `sink` gets its output and finally `Exit` (from
/// worker threads). At most `limit` bytes of output are passed on.
pub fn start(spec: &Spec, at: Where, limit: usize, sink: impl Fn(Event) + Send + Sync + 'static) -> std::io::Result<Running> {
    // stdin: the watcher's pipe – held open by Kladde++ (the waiting thread) until
    // the command ends; closed by the kernel when Kladde++ dies
    let mut child: Child = command(spec, at, true).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id();
    let watch_pipe = child.stdin.take();
    let sink = Arc::new(sink);
    let host_pgid = Arc::new(AtomicI32::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let used = Arc::new(AtomicUsize::new(0));
    let cut = Arc::new(AtomicBool::new(false));
    // after Exit nothing more is passed on (a detached process may still write)
    let gate = Arc::new(std::sync::Mutex::new(false));
    let reader = |mut r: Box<dyn Read + Send>, is_err: bool| {
        let (sink, used, cut, pgid) = (sink.clone(), used.clone(), cut.clone(), host_pgid.clone());
        let gate = gate.clone();
        let sink = move |e: Event| {
            let closed = gate.lock().map(|g| *g).unwrap_or(true);
            if !closed {
                sink(e);
            }
        };
        let marker = is_err;
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 16 * 1024];
            let mut dec = Utf8Chunks(Vec::new());
            let mut first = marker;
            let mut head = String::new();
            loop {
                let n = match r.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let mut text = dec.push(&buf[..n]);
                if first {
                    // the wrapper's first line: the host process group
                    head.push_str(&text);
                    let Some(nl) = head.find('\n') else { continue };
                    let line = head[..nl].to_string();
                    text = head[nl + 1..].to_string();
                    head.clear();
                    first = false;
                    match line.strip_prefix(PGID_MARK).and_then(|p| p.trim().parse::<i32>().ok()) {
                        Some(p) => pgid.store(p, Ordering::SeqCst),
                        None => text = format!("{line}\n{text}"),
                    }
                }
                if text.is_empty() || cut.load(Ordering::Relaxed) {
                    continue; // keep reading: the command must not block on a full pipe
                }
                let before = used.fetch_add(text.len(), Ordering::Relaxed);
                if before + text.len() > limit {
                    let keep = limit.saturating_sub(before);
                    let mut k = keep.min(text.len());
                    while !text.is_char_boundary(k) {
                        k -= 1;
                    }
                    if k > 0 {
                        sink(if is_err { Event::Err(text[..k].to_string()) } else { Event::Out(text[..k].to_string()) });
                    }
                    if !cut.swap(true, Ordering::Relaxed) {
                        sink(Event::Truncated);
                    }
                    continue;
                }
                sink(if is_err { Event::Err(text) } else { Event::Out(text) });
            }
            if !head.is_empty() && !cut.load(Ordering::Relaxed) {
                sink(if is_err { Event::Err(head) } else { Event::Out(head) });
            }
        })
    };
    let out = reader(Box::new(child.stdout.take().expect("piped")), false);
    let err = reader(Box::new(child.stderr.take().expect("piped")), true);
    let (sink2, done2) = (sink.clone(), done.clone());
    std::thread::spawn(move || {
        let status = child.wait();
        done2.store(true, Ordering::SeqCst);
        // the command ended: the watcher ends what it left running (background
        // jobs keeping the output open), then the output is complete. A process
        // that left the group (setsid, double fork) may keep the output open:
        // the end is reported after at most 2 s anyway, its output isn't shown.
        drop(watch_pipe);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !(out.is_finished() && err.is_finished()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let detached = !(out.is_finished() && err.is_finished());
        let mut g = gate.lock().unwrap_or_else(|e| e.into_inner());
        *g = true;
        if detached {
            sink2(Event::Err("\n[Ein abgelöster Prozess hält die Ausgabe offen – sie wird nicht weiter gezeigt.]\n".into()));
        }
        use std::os::unix::process::ExitStatusExt;
        let (code, signal) = match status {
            Ok(s) => (s.code(), s.signal()),
            Err(_) => (None, None),
        };
        sink2(Event::Exit { code, signal });
        drop(g);
    });
    Ok(Running { pid, at, host_pgid, done, started: Instant::now() })
}

/// What is needed to stop a command from another thread ("Stoppen" must not
/// wait in the window's main loop).
#[derive(Clone)]
pub struct Stopper {
    pid: u32,
    at: Where,
    host_pgid: Arc<AtomicI32>,
    done: Arc<AtomicBool>,
}

impl Stopper {
    pub fn stop(&self, grace: Duration) -> bool {
        Running { pid: self.pid, at: self.at, host_pgid: self.host_pgid.clone(), done: self.done.clone(), started: Instant::now() }.stop(grace)
    }
}

impl Running {
    pub fn stopper(&self) -> Stopper {
        Stopper { pid: self.pid, at: self.at, host_pgid: self.host_pgid.clone(), done: self.done.clone() }
    }

    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::SeqCst)
    }

    /// The process group on the host (Flatpak) once the wrapper told it.
    pub fn host_pgid(&self) -> Option<i32> {
        Some(self.host_pgid.load(Ordering::SeqCst)).filter(|p| *p > 0)
    }

    fn signal(&self, sig: i32) {
        if self.at == Where::Host {
            if let Some(pg) = self.host_pgid() {
                // the whole group on the host
                // through the host's shell: flatpak-spawn would take "--" and "-123" for its own options
                let name = if sig == libc::SIGKILL { "KILL" } else { "TERM" };
                let _ = Command::new("flatpak-spawn")
                    .args(["--host", "sh", "-c", "kill -s \"$1\" -- \"-$2\"", "kladde-stop", name, &pg.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        // the local group (the command itself, or flatpak-spawn, which passes it on)
        // SAFETY: plain kill(2) on our own child's process group
        unsafe {
            libc::kill(-(self.pid as i32), sig);
        }
    }

    /// Ends the whole process group: TERM, and KILL after `grace` if needed.
    /// Waits at most `grace` + 1 s; true when it ended.
    pub fn stop(&self, grace: Duration) -> bool {
        if self.is_done() {
            return true;
        }
        self.signal(libc::SIGTERM);
        let t = Instant::now();
        while t.elapsed() < grace {
            if self.is_done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.signal(libc::SIGKILL);
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(1) {
            if self.is_done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.is_done()
    }
}

/// A place in the output: "datei:zeile[:spalte]" (gcc, rustc "--> …", grep -n,
/// Python's `File "x.py", line 3`). Returns (path, line, column).
pub fn parse_location(line: &str) -> Option<(String, u32, Option<u32>)> {
    let t = line.trim_start();
    // Python
    if let Some(rest) = t.strip_prefix("File \"") {
        let (path, rest) = rest.split_once('"')?;
        let n: u32 = rest.trim_start_matches(", line ").split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        return (!path.is_empty()).then(|| (path.to_string(), n, None));
    }
    let t = t.strip_prefix("--> ").unwrap_or(t);
    let mut parts = t.splitn(4, ':');
    let path = parts.next()?;
    // (spaces are allowed in names; the click checks that the file exists)
    if path.trim().is_empty() || path.starts_with("$ ") {
        return None;
    }
    let num = |s: Option<&str>| s.and_then(|s| s.trim_end().parse::<u32>().ok()).filter(|n| *n > 0);
    let l = num(parts.next())?;
    let col = num(parts.next());
    Some((path.to_string(), l, col))
}

/// Resolves a path from the output against the command's folder.
pub fn resolve(path: &str, dir: Option<&Path>) -> PathBuf {
    let p = Path::new(path);
    match dir {
        Some(d) if p.is_relative() => d.join(p),
        _ => p.to_path_buf(),
    }
}

/// Issue #72: tests never reach a real terminal. In a test run
/// (KLADDE_TEST_NO_LAUNCH or KLADDE_ISOLATED set – tools/isolated.sh sets both,
/// every run-r*.sh the first; issue #79: the same condition as
/// `is_test_run`) a terminal starts only when its program is a script (first
/// line "#!") lying directly in KLADDE_TEST_TERMINAL_DIR (the test's folder of
/// fakes, compared physically) and not a symbolic link (issue #79: a link there
/// to the real terminal passed); anything else – a real terminal anywhere in
/// PATH – ends the script with 126 before it is started. Shared by both terminal
/// scripts (this one and agents::TERMINAL_SCRIPT); only shell builtins, so it
/// works with a PATH of fakes alone.
#[macro_export]
macro_rules! terminal_guard {
    () => {
        r#"kladde_guard() {
    [ -n "${KLADDE_TEST_NO_LAUNCH+x}${KLADDE_ISOLATED+x}" ] || return 0
    kf=
    if [ -n "${KLADDE_TEST_TERMINAL_DIR:-}" ] && [ ! -L "$1" ] && [ -f "$1" ] && IFS= read -r kf < "$1" && kd=$(cd -P -- "${1%/*}" 2>/dev/null && pwd -P) && ka=$(cd -P -- "$KLADDE_TEST_TERMINAL_DIR" 2>/dev/null && pwd -P) && [ "$kd" = "$ka" ]; then
        case $kf in '#!'*) return 0 ;; esac
    fi
    printf 'kladde: test run - %s is not started (not in KLADDE_TEST_TERMINAL_DIR)\n' "$1" >&2
    exit 126
}
"#
    };
}
#[cfg(test)]
pub const TERMINAL_GUARD: &str = terminal_guard!();

/// Issue #79: a test run – KLADDE_TEST_NO_LAUNCH or KLADDE_ISOLATED set (in every
/// build); the guard of the terminal scripts uses the same condition.
pub fn is_test_run() -> bool {
    std::env::var_os("KLADDE_TEST_NO_LAUNCH").is_some() || std::env::var_os("KLADDE_ISOLATED").is_some()
}

/// Issue #72: in a test run without a folder of fake terminals nothing is
/// started at all; Some(why).
pub fn test_launch_refused() -> Option<String> {
    (is_test_run() && std::env::var_os("KLADDE_TEST_TERMINAL_DIR").is_none_or(|d| d.is_empty()))
        .then(|| "test run without KLADDE_TEST_TERMINAL_DIR: no terminal is started".to_string())
}

/// The terminal script: the desktop's default (xdg-terminal-exec), else
/// Console (kgx), Ptyxis, GNOME Terminal, x-terminal-emulator – in the folder
/// given as KLADDE_DIR. Each program is looked up first and checked by the
/// guard of the tests (issue #72), then started by its path.
pub const TERMINAL_SCRIPT: &str = concat!(
    r#"cd "$KLADDE_DIR" 2>/dev/null || cd
"#,
    terminal_guard!(),
    r#"for t in xdg-terminal-exec kgx ptyxis gnome-terminal x-terminal-emulator; do
    p=$(command -v "$t" 2>/dev/null) || continue
    kladde_guard "$p"
    case $t in
        xdg-terminal-exec) exec "$p" ;;
        kgx) exec "$p" --working-directory="$KLADDE_DIR" ;;
        ptyxis) exec "$p" --new-window --working-directory="$KLADDE_DIR" ;;
        gnome-terminal) exec "$p" --working-directory="$KLADDE_DIR" ;;
        x-terminal-emulator) exec "$p" ;;
    esac
done
echo "Kein Terminalprogramm gefunden (xdg-terminal-exec, kgx, ptyxis, gnome-terminal)" >&2; exit 127"#
);

/// Starts a terminal in `dir` (not watched: it stays open after Kladde++ ends).
/// Issue #72: never in a test run without a folder of fake terminals.
pub fn open_terminal(dir: &Path, at: Where) -> std::io::Result<Child> {
    if let Some(why) = test_launch_refused() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, why));
    }
    spawn_terminal(dir, at, TERMINAL_SCRIPT)
}

/// Starts `script` the way the terminal starts: stdin, stdout and stderr go
/// to /dev/null – never a pipe to Kladde++ that could fill up (round 19); "no
/// terminal found" comes as exit code 127.
pub fn spawn_terminal(dir: &Path, at: Where, script: &str) -> std::io::Result<Child> {
    terminal_command(dir, at, script).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// The terminal's process – NEVER through the watcher wrapper (it would end
/// the terminal as soon as its empty stdin closes): directly and on the host
/// alike a plain `sh -c` in its own process group.
fn terminal_command(dir: &Path, at: Where, script: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut c = match at {
        Where::Direct => {
            let mut c = Command::new("sh");
            c.args(["-c", script]).env("KLADDE_DIR", dir).current_dir(dir);
            c
        }
        Where::Host => {
            let mut c = Command::new("flatpak-spawn");
            c.arg("--host").arg(format!("--directory={}", dir.display())).arg(format!("--env=KLADDE_DIR={}", dir.display()));
            // (issue #72: flatpak-spawn passes no environment – the guard of the
            // tests must see its variables on the host too)
            for k in ["KLADDE_TEST_NO_LAUNCH", "KLADDE_TEST_TERMINAL_DIR"] {
                if let Some(v) = std::env::var_os(k) {
                    c.arg(format!("--env={k}={}", v.to_string_lossy()));
                }
            }
            c.args(["sh", "-c", script]);
            c
        }
    };
    // its own group: "Stoppen" of a command never reaches it
    c.process_group(0);
    // (issue #79: the guard of the script sees every test run)
    if is_test_run() {
        c.env("KLADDE_TEST_NO_LAUNCH", "1");
    }
    c
}

/// An http(s) address at character `idx` of `text` ("Im Browser öffnen").
pub fn url_at(text: &str, idx: usize) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let stop = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}' | '`');
    let mut s = idx.min(chars.len());
    while s > 0 && !stop(chars[s - 1]) {
        s -= 1;
    }
    let mut e = idx.min(chars.len());
    while e < chars.len() && !stop(chars[e]) {
        e += 1;
    }
    let word: String = chars[s..e].iter().collect();
    let word = word.trim_end_matches(['.', ',', ';', ':', '!', '?']);
    (word.starts_with("http://") || word.starts_with("https://")).then(|| word.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;

    #[test]
    fn terminal_is_not_ended_by_the_watcher() {
        // round 17: outside Flatpak the terminal ran through the watcher wrapper with
        // an empty stdin – the watcher ended it at once
        let dir = crate::testdir::root().join(format!("kladde-term-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mark = dir.join("alive");
        let _ = std::fs::remove_file(&mark);
        let script = "sleep 1.5; echo still-here > alive";
        let mut child = terminal_command(&dir, Where::Direct, script).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let _ = child.wait();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(std::fs::read_to_string(&mark).unwrap_or_default(), "still-here\n", "the stub terminal was ended early");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run_collect(spec: &Spec, limit: usize, max: Duration) -> (String, String, Vec<Event>, Running) {
        let (tx, rx) = std::sync::mpsc::channel();
        let r = start(spec, Where::Direct, limit, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        let mut events = Vec::new();
        let t = Instant::now();
        while t.elapsed() < max {
            if let Ok(e) = rx.recv_timeout(Duration::from_millis(50)) {
                let exit = matches!(e, Event::Exit { .. });
                events.push(e);
                if exit {
                    break;
                }
            }
        }
        let out = events.iter().filter_map(|e| if let Event::Out(s) = e { Some(s.as_str()) } else { None }).collect();
        let err = events.iter().filter_map(|e| if let Event::Err(s) = e { Some(s.as_str()) } else { None }).collect();
        (out, err, events, r)
    }

    fn tmpdir(name: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-run-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn variables_can_not_inject_commands() {
        let dir = tmpdir("inject");
        let name = "a b;rm -rf x$(id).txt";
        let file = dir.join(name);
        std::fs::write(&file, "x").unwrap();
        std::fs::write(dir.join("canary"), "x").unwrap();
        let value = |v: &str| match v {
            "FULL_CURRENT_PATH" => file.display().to_string(),
            "FILE_NAME" => name.to_string(),
            "CURRENT_DIRECTORY" => dir.display().to_string(),
            _ => String::new(),
        };
        // the person's command uses the variables bare and in quotes
        let (script, env) = expand("printf '[%s]\\n' $(FILE_NAME) \"$(FULL_CURRENT_PATH)\" 'in $(FILE_NAME) quotes'; ls $(CURRENT_DIRECTORY) | wc -l", value);
        assert!(!script.contains(name), "the value is not in the script: {script}");
        let spec = Spec { script, env, dir: Some(dir.clone()) };
        let (out, _, events, _) = run_collect(&spec, OUTPUT_LIMIT, Duration::from_secs(10));
        assert_eq!(out, format!("[{name}]\n[{}]\n[in {name} quotes]\n2\n", file.display()), "{events:?}");
        assert!(dir.join("canary").exists(), "nothing was deleted");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("xuid")));
        assert!(matches!(events.last(), Some(Event::Exit { code: Some(0), .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_keeps_unknown_and_reuses_variables() {
        let (s, env) = expand("echo $(FILE_NAME) $(FILE_NAME) $(date) $(NPP_DIRECTORY) $(", |_| "v".into());
        assert_eq!(s, "echo \"${KLADDE_FILE_NAME}\" \"${KLADDE_FILE_NAME}\" $(date) $(NPP_DIRECTORY) $(");
        // inside quotes: still one argument, never split
        assert_eq!(expand("a \"x $(FILE_NAME)\" 'y $(FILE_NAME)' \\$(FILE_NAME)", |_| "v".into()).0, "a \"x ${KLADDE_FILE_NAME}\" 'y '\"${KLADDE_FILE_NAME}\"'' \\$(FILE_NAME)");
        assert_eq!(env, vec![("KLADDE_FILE_NAME".to_string(), "v".to_string())]);
    }

    #[test]
    fn output_exit_code_and_limit() {
        let spec = Spec { script: "echo out; echo err >&2; exit 3".into(), ..Default::default() };
        let (out, err, events, _) = run_collect(&spec, OUTPUT_LIMIT, Duration::from_secs(10));
        assert_eq!((out.as_str(), err.as_str()), ("out\n", "err\n"));
        assert_eq!(events.last(), Some(&Event::Exit { code: Some(3), signal: None }));
        // 6 MB of output: cut at the limit, with one notice, and the command still ends
        let spec = Spec { script: "head -c 6000000 /dev/zero | tr '\\0' a".into(), ..Default::default() };
        let (out, _, events, _) = run_collect(&spec, 1_000_000, Duration::from_secs(20));
        assert_eq!(out.len(), 1_000_000);
        assert_eq!(events.iter().filter(|e| **e == Event::Truncated).count(), 1);
        assert!(matches!(events.last(), Some(Event::Exit { code: Some(0), .. })));
    }

    fn running(pattern: &str) -> bool {
        Command::new("pgrep").args(["-f", &format!("^{}", pattern.replace('.', "\\."))]).output().map(|o| !o.stdout.is_empty()).unwrap_or(false)
    }

    #[test]
    fn stop_ends_the_whole_group() {
        // a child in the background and one in the foreground
        let spec = Spec { script: format!("{} & {}; wait", test_sleep(913), test_sleep(914)), ..Default::default() };
        let (tx, rx) = std::sync::mpsc::channel();
        let r = start(&spec, Where::Direct, OUTPUT_LIMIT, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(running(&test_sleep(913)) && running(&test_sleep(914)));
        assert!(r.stop(Duration::from_secs(2)));
        let exit = rx.iter().find(|e| matches!(e, Event::Exit { .. }));
        assert!(matches!(exit, Some(Event::Exit { signal: Some(_), .. })), "{exit:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert!(!running(&test_sleep(913)) && !running(&test_sleep(914)), "no orphans");
    }

    #[test]
    fn locations_in_output() {
        assert_eq!(parse_location("src/main.rs:12:5: error"), Some(("src/main.rs".into(), 12, Some(5))));
        assert_eq!(parse_location("  --> src/lib.rs:3:9"), Some(("src/lib.rs".into(), 3, Some(9))));
        assert_eq!(parse_location("notes.txt:7:Hallo"), Some(("notes.txt".into(), 7, None)));
        assert_eq!(parse_location("  File \"/tmp/x y.py\", line 4, in <module>"), Some(("/tmp/x y.py".into(), 4, None)));
        assert_eq!(parse_location("Hello world"), None);
        assert_eq!(parse_location("Zeit: 12:30"), None);
        assert_eq!(parse_location("mein text.txt:2:3: hier"), Some(("mein text.txt".into(), 2, Some(3))));
        assert_eq!(resolve("a.rs", Some(Path::new("/p"))), PathBuf::from("/p/a.rs"));
        assert_eq!(resolve("/abs.rs", Some(Path::new("/p"))), PathBuf::from("/abs.rs"));
    }

    #[test]
    fn flatpak_permission_and_host_command() {
        let info = "[Application]\nname=app.kladde.Kladde\n\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n";
        assert!(info_allows_host(info));
        assert!(!info_allows_host("[Application]\nname=x\n[Session Bus Policy]\norg.freedesktop.Notifications=talk\n"));
        assert!(!info_allows_host("[Environment]\norg.freedesktop.Flatpak=talk\n"));
        let spec = Spec { script: "make".into(), env: vec![("KLADDE_FILE_NAME".into(), "a b".into())], dir: Some("/w d".into()) };
        let c = command(&spec, Where::Host, true);
        let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(c.get_program(), "flatpak-spawn");
        assert_eq!(&args[..4], ["--host", "--watch-bus", "--directory=/w d", "--env=KLADDE_FILE_NAME=a b"]);
        assert_eq!(&args[4..7], ["sh", "-c", HOST_OUTER]);
        assert!(args[8].contains("cat <&3") && args[8].starts_with(HOST_PRELUDE), "the watcher wrapper");
        assert_eq!(args.last().map(String::as_str), Some("make"));
    }

    #[test]
    fn host_wrapper_reports_its_group_and_keeps_the_exit_code() {
        // the host side of flatpak-spawn, run directly: marker first, then the command
        // (stdin: the watcher's pipe, held open until the command ended)
        let w = host_wrapper();
        let mut child = Command::new("sh")
            .args(["-c", HOST_OUTER, "kladde-outer", &w, "echo hi; echo err >&2; exit 4"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // (wait_with_output would close stdin first – like Kladde++ dying)
        let pipe = child.stdin.take();
        let out = child.wait_with_output().unwrap();
        drop(pipe);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with(PGID_MARK), "{err:?}");
        assert!(err.ends_with("err\n"), "the command's stderr comes back: {err:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), "hi\n");
        assert_eq!(out.status.code(), Some(4));
    }

    #[test]
    fn watcher_ends_the_group_when_the_pipe_closes() {
        // like Kladde++ dying: the pipe on stdin closes, the whole group ends
        let mut child = Command::new("sh")
            .args(["-c", WRAPPER, "kladde-run", &format!("{} & {}", test_sleep(931), test_sleep(932))])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(running(&test_sleep(931)) && running(&test_sleep(932)));
        drop(child.stdin.take());
        std::thread::sleep(Duration::from_millis(600));
        let _ = child.wait();
        assert!(!running(&test_sleep(931)) && !running(&test_sleep(932)), "no orphans");
    }

    #[test]
    fn terminal_choice() {
        let dir = tmpdir("term");
        let bin = dir.join("bin");
        let _ = std::fs::create_dir_all(&bin);
        let log = dir.join("log");
        let stub = |name: &str| {
            let p = bin.join(name);
            // (issue #18: the physical folder – a path with ".." or a link in it, e.g.
            // from XDG_CACHE_HOME, is compared with its canonical form)
            std::fs::write(&p, format!("#!/bin/sh\necho \"{name} $* $(pwd -P)\" > '{}'\n", log.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let work = dir.join("mein ordner");
        let _ = std::fs::create_dir_all(&work);
        let real = std::fs::canonicalize(&work).unwrap();
        // issue #72: the environment cleared (no session bus, no display), PATH only
        // the folder of stubs, the guard on with that folder
        let run = || {
            let _ = std::fs::remove_file(&log);
            Command::new("/bin/sh")
                .args(["-c", TERMINAL_SCRIPT])
                .env_clear()
                .env("PATH", &bin)
                .env("HOME", &dir)
                .env("KLADDE_TEST_NO_LAUNCH", "1")
                .env("KLADDE_TEST_TERMINAL_DIR", &bin)
                .env("KLADDE_DIR", &work)
                .stdin(Stdio::null())
                .status()
                .unwrap();
            std::fs::read_to_string(&log).unwrap_or_default()
        };
        stub("kgx");
        assert_eq!(run().trim(), format!("kgx --working-directory={} {}", work.display(), real.display()));
        stub("xdg-terminal-exec");
        assert_eq!(run().trim(), format!("xdg-terminal-exec  {}", real.display()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn urls() {
        assert_eq!(url_at("siehe https://example.org/a?b=1. Ende", 10), Some("https://example.org/a?b=1".into()));
        assert_eq!(url_at("kein link hier", 3), None);
        assert_eq!(url_at("(http://x.de)", 5), Some("http://x.de".into()));
    }
}
