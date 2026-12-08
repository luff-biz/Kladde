// SPDX-License-Identifier: GPL-3.0-or-later
//! `kladde` – small starter without GTK.
//!
//! * `kladde --mcp` bridges an MCP client's stdio to the running editor.
//! * Otherwise it starts the editor (`kladde-gtk`) next to it. When the GTK 4,
//!   libadwaita and GtkSourceView libraries are not available here (for example
//!   inside another app's Flatpak sandbox), it starts the editor on the host
//!   system through `flatpak-spawn --host`.

#[allow(dead_code)]
#[path = "mcp_bridge.rs"]
mod mcp_bridge;

/// "Ausführen" (debug builds: `kladde --run-selftest` checks the Flatpak path)
#[cfg(debug_assertions)]
#[allow(dead_code)]
#[path = "runner.rs"]
mod runner;

// Korrekturrunde N (Teil 0b): runner.rs's tests use the test folder in this binary too
#[cfg(test)]
#[path = "testdir.rs"]
mod testdir;

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The only environment variables handed to the editor on the host. The
/// KLADDE_MCP_*/KLADDE_SCREENSHOT_* test switches only work in debug builds.
const PASS_ENV: &[&str] = &[
    "KLADDE_MCP_SOCKET",
    "KLADDE_MCP_SELFTEST",
    "KLADDE_MCP_MODE",
    "KLADDE_MCP_FOLDERS",
    "KLADDE_MCP_AUTO_CONFIRM",
    "KLADDE_TEST_CHOOSE",
    "KLADDE_SCREENSHOT_FRAMES",
    "KLADDE_SCREENSHOT_PREFS",
    "KLADDE_SCREENSHOT_SCHEME",
    "KLADDE_SCREENSHOT_SESSION",
    "KLADDE_SCREENSHOT_DEMO",
    "KLADDE_SCREENSHOT_AGENTS",
    "KLADDE_SCREENSHOT_WIDTH",
    "KLADDE_SCREENSHOT_MACRO",
    "KLADDE_SCREENSHOT_MULTI",
    "KLADDE_SCREENSHOT_MULTI2",
    "KLADDE_SCREENSHOT_MULTI3",
    "KLADDE_SCREENSHOT_MULTI4",
    "KLADDE_SCREENSHOT_ROUND12",
    "KLADDE_SCREENSHOT_RUN13",
    "KLADDE_SCREENSHOT_ROUND14",
    "KLADDE_SCREENSHOT_ROUND15",
    "KLADDE_SCREENSHOT_ROUND16",
    "KLADDE_R14_NUL",
    "KLADDE_DEBUG_CMDLINE",
    "KLADDE_SCREENSHOT_F8",
    "KLADDE_SCREENSHOT_F8CLOSE",
    "KLADDE_F8_EXPERIMENT",
];

const LIBS: &[&str] = &["libgtk-4.so.1", "libadwaita-1.so.0", "libgtksourceview-5.so.0"];

fn lib_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var("LD_LIBRARY_PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    for d in [
        "/app/lib",
        "/app/lib64",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/usr/lib",
        "/lib64",
        "/lib/x86_64-linux-gnu",
        "/usr/local/lib",
        "/usr/local/lib64",
    ] {
        dirs.push(PathBuf::from(d));
    }
    dirs
}

fn gtk_available() -> bool {
    let dirs = lib_dirs();
    LIBS.iter().all(|lib| dirs.iter().any(|d| d.join(lib).exists()))
}

fn has_flatpak_spawn() -> bool {
    Path::new("/.flatpak-info").exists()
        && std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("flatpak-spawn").exists()))
            .unwrap_or(false)
}

fn gui_command(args: &[String]) -> Command {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("kladde"));
    let gui = exe.with_file_name("kladde-gtk");
    if gtk_available() || !has_flatpak_spawn() {
        let mut c = Command::new(&gui);
        c.args(args);
        c
    } else {
        let mut c = Command::new("flatpak-spawn");
        c.arg("--host");
        if let Ok(cwd) = std::env::current_dir() {
            c.arg(format!("--directory={}", cwd.display()));
        }
        for k in PASS_ENV {
            if let Ok(v) = std::env::var(k) {
                c.arg(format!("--env={k}={v}"));
            }
        }
        c.arg(&gui);
        c.args(args);
        c
    }
}

/// Developer check inside a Flatpak sandbox: the host path of "Ausführen"
/// (flatpak-spawn --host, variables, exit code, stopping the process group).
#[cfg(debug_assertions)]
fn run_selftest() -> i32 {
    use std::time::Duration;
    let mut failed = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("kladde-run-selftest: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            failed += 1;
        }
    };
    let at = match runner::where_to_run() {
        Ok(a) => a,
        Err(e) => {
            println!("kladde-run-selftest: where FAIL {e}");
            return 1;
        }
    };
    check("0-host-path", at == runner::Where::Host, format!("{at:?}"));
    let run = |spec: &runner::Spec, wait: Duration| {
        let (tx, rx) = std::sync::mpsc::channel();
        let r = runner::start(spec, at, runner::OUTPUT_LIMIT, move |e| {
            let _ = tx.send(e);
        })
        .expect("start");
        let mut ev = Vec::new();
        let t = std::time::Instant::now();
        while t.elapsed() < wait {
            if let Ok(e) = rx.recv_timeout(Duration::from_millis(50)) {
                let end = matches!(e, runner::Event::Exit { .. });
                ev.push(e);
                if end {
                    break;
                }
            }
        }
        (ev, r)
    };
    let dir = std::env::current_dir().unwrap_or_default();
    // a file name that would run commands if it went into the shell unquoted
    let name = ["a b;r", "m -", "rf x$(id).txt"].concat();
    let (script, env) = runner::expand("printf '[%s]' $(FILE_NAME) \"$(FILE_NAME)\"; exit 5", |_| name.clone());
    let (ev, _) = run(&runner::Spec { script, env, dir: Some(dir.clone()) }, Duration::from_secs(20));
    let out: String = ev.iter().filter_map(|e| if let runner::Event::Out(s) = e { Some(s.clone()) } else { None }).collect();
    let err: String = ev.iter().filter_map(|e| if let runner::Event::Err(s) = e { Some(s.clone()) } else { None }).collect();
    check("1-variables-on-host", out == format!("[{name}][{name}]"), format!("out={out:?} err={err:?}"));
    check("3-exit-code-through-flatpak-spawn", matches!(ev.last(), Some(runner::Event::Exit { code: Some(5), .. })), format!("{:?}", ev.last()));
    check("3-no-marker-in-output", !err.contains("KLADDE-PGID"), err.clone());
    let alive = |pat: &str| {
        std::process::Command::new("flatpak-spawn").args(["--host", "pgrep", "-f", &format!("^{}", pat.replace('.', "\\."))]).output().map(|o| !o.stdout.is_empty()).unwrap_or(false)
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let r = runner::start(&runner::Spec { script: format!("{} & {}; wait", runner::test_sleep(923), runner::test_sleep(924)), env: vec![], dir: None }, at, runner::OUTPUT_LIMIT, move |e| {
        let _ = tx.send(e);
    })
    .expect("start");
    std::thread::sleep(Duration::from_millis(1500));
    let before = alive(&runner::test_sleep(923)) && alive(&runner::test_sleep(924));
    let pgid = r.host_pgid();
    let stopped = r.stop(Duration::from_secs(2));
    let exit = rx.recv_timeout(Duration::from_secs(5)).ok();
    std::thread::sleep(Duration::from_millis(500));
    let after = alive(&runner::test_sleep(923)) || alive(&runner::test_sleep(924));
    if after {
        if let Ok(o) = std::process::Command::new("flatpak-spawn").args(["--host", "pgrep", "-fa", &format!("{}|{}", runner::test_sleep(923), runner::test_sleep(924))]).output() {
            println!("kladde-run-selftest: left: {}", String::from_utf8_lossy(&o.stdout));
        }
    }
    check("3-stop-host-group", before && pgid.is_some() && stopped && !after, format!("before={before} pgid={pgid:?} stopped={stopped} left={after} exit={exit:?}"));
    // round 15: after a stop no "setsid: child … did not exit normally" reaches the output
    // (everything the command wrote to stderr after "Stoppen": must be nothing)
    let mut noise = match &exit {
        Some(runner::Event::Err(t)) => t.clone(),
        _ => String::new(),
    };
    while let Ok(e) = rx.recv_timeout(Duration::from_millis(500)) {
        if let runner::Event::Err(t) = e {
            noise.push_str(&t);
        }
    }
    check("6-no-setsid-noise-after-stop", noise.is_empty(), format!("{noise:?}"));
    failed
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(debug_assertions)]
    if args.first().map(String::as_str) == Some("--run-selftest") {
        std::process::exit(run_selftest());
    }
    // round 15: starts "sleep 303.<token> & sleep 304.<token>" (KLADDE_TEST_TOKEN) on the host and waits – the check
    // kills this process with SIGKILL and looks for orphans
    #[cfg(debug_assertions)]
    if args.first().map(String::as_str) == Some("--run-orphan-test") {
        let at = runner::where_to_run().unwrap_or(runner::Where::Direct);
        let r = runner::start(&runner::Spec { script: format!("{} & {}", runner::test_sleep(303), runner::test_sleep(304)), env: vec![], dir: None }, at, runner::OUTPUT_LIMIT, |_| {});
        println!("kladde-run-orphan: started {:?} {}", at, r.is_ok());
        std::thread::sleep(std::time::Duration::from_secs(60));
        std::process::exit(0);
    }
    if args.iter().any(|a| a == "--mcp") {
        // never starts the editor (no window appears when MCP is off)
        let code = mcp_bridge::run_bridge();
        std::process::exit(code);
    }
    let err = gui_command(&args).exec();
    eprintln!("kladde: could not start the editor: {err}");
    std::process::exit(127);
}
