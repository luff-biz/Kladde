// SPDX-License-Identifier: GPL-3.0-or-later
//! The one place the unit tests write files (Korrekturrunde M, N4; Korrekturrunde
//! N, Teil 0). Every test folder lies below one folder of this test process,
//! `kladde-tests-<PID>`, inside `$XDG_CACHE_HOME/kladde-tmp` (default
//! `~/.cache/kladde-tmp`: the local disk – not the RAM-backed /tmp, not a synced
//! or network folder like the project's own one). The folder goes:
//!  * when the test process ends (atexit, also after failed tests),
//!  * and – when the process was killed (timeout -k, SIGKILL) – at the start of
//!    the next test process: every `kladde-*-<PID>` folder there whose process
//!    no longer runs is deleted.
//! `Gone` deletes a big tree right after its test. `tools/check-tmp33.py` makes
//! sure no test names /tmp or the plain temporary folder of the process itself.
#![cfg(test)]
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static VISIBLE: OnceLock<PathBuf> = OnceLock::new();

extern "C" fn remove_all() {
    for r in [ROOT.get(), VISIBLE.get()].into_iter().flatten() {
        writable(r);
        let _ = std::fs::remove_dir_all(r);
    }
}

/// Folders a test made read-only must not stop the deletion.
fn writable(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(m) = std::fs::symlink_metadata(p) else { return };
    if m.is_dir() {
        let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700));
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                writable(&e.path());
            }
        }
    }
}

/// `$XDG_CACHE_HOME/kladde-tmp` (default `~/.cache/kladde-tmp`).
pub fn base() -> PathBuf {
    let cache = std::env::var_os("XDG_CACHE_HOME").filter(|c| !c.is_empty()).map(PathBuf::from).filter(|c| c.is_absolute()).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/nonexistent-home".into())).join(".cache")
    });
    // issue #38: "." and ".." of XDG_CACHE_HOME resolved (the folders compare as they
    // are) – like textio::normalized_base (this file is part of both programs' tests)
    let dotted = cache.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir));
    let cache = if dotted {
        std::fs::canonicalize(&cache).unwrap_or_else(|_| {
            let mut out = PathBuf::new();
            for c in cache.components() {
                match c {
                    std::path::Component::CurDir => {}
                    std::path::Component::ParentDir => {
                        out.pop();
                    }
                    other => out.push(other),
                }
            }
            out
        })
    } else {
        cache
    };
    cache.join("kladde-tmp")
}

/// The process id at the end of a folder name ("kladde-tests-1234" → 1234).
pub fn pid_of(name: &str) -> Option<u32> {
    if !name.starts_with("kladde-") {
        return None;
    }
    name.rsplit(['-', '.']).find_map(|p| p.parse::<u32>().ok().filter(|n| *n > 1))
}

/// Deletes the `kladde-*-<PID>` folders in `dir` whose process no longer runs
/// (what a killed test or check left behind). Never another program's folder:
/// only names that start with "kladde-" and end with a process id.
pub fn sweep(dir: &Path) -> usize {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = pid_of(&name) else { continue };
        if pid == std::process::id() || Path::new(&format!("/proc/{pid}")).exists() {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
            writable(&e.path());
            if std::fs::remove_dir_all(e.path()).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Issue #9: SIGTERM, SIGINT and SIGHUP (a stopped `cargo test`) delete the
/// folders too, then end the process like the signal would.
extern "C" fn on_signal(sig: libc::c_int) {
    remove_all();
    // SAFETY: back to the default action of the signal, then raise it again
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

fn make(base: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&base);
    sweep(&base);
    let r = base.join(format!("kladde-tests-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&r);
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: atexit and signal with plain extern "C" functions (the handler only
    // deletes files of this test process – std::fs is not async-signal-safe, but the
    // process ends right after it anyway)
    ONCE.call_once(|| unsafe {
        libc::atexit(remove_all);
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    });
    r
}

/// (tools/check-interrupt36.sh) a test that only waits – so that a signal can stop it.
#[test]
#[ignore = "only for tools/check-interrupt36.sh"]
fn i9_wait_for_a_signal() {
    let d = root().join("waiting");
    std::fs::create_dir_all(&d).unwrap();
    let _ = visible_root();
    std::thread::sleep(std::time::Duration::from_secs(60));
}

/// The folder of this test process (deleted at the end).
pub fn root() -> &'static Path {
    ROOT.get_or_init(|| make(base()))
}

/// Like `root`, but on a path without hidden folders (the MCP folder policy
/// refuses hidden paths, and ~/.cache is one): `$XDG_CACHE_HOME/kladde-tmp` when
/// that has no hidden part, else /var/tmp (the local disk, not RAM).
pub fn visible_root() -> &'static Path {
    VISIBLE.get_or_init(|| {
        let b = base();
        let hidden = b.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        make(if hidden { PathBuf::from("/var/tmp") } else { b })
    })
}

/// Deletes its folder when it goes out of scope – also when the test fails
/// (a panic unwinds through it). For big trees (round 22: 25 000 files).
pub struct Gone(pub PathBuf);

impl Drop for Gone {
    fn drop(&mut self) {
        writable(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn test_folders_go_with_the_process() {
    let d = root().join("probe");
    std::fs::create_dir_all(&d).unwrap();
    assert!(d.starts_with(base()), "{}", d.display());
    // issue #18: below the cache folder – also when that lies below /tmp (the
    // person's XDG_CACHE_HOME); only the default never puts it into /tmp
    if std::env::var_os("XDG_CACHE_HOME").is_none_or(|c| c.is_empty()) {
        assert!(!d.starts_with("/tmp"));
    }
    assert!(!d.starts_with(env!("CARGO_MANIFEST_DIR")), "never inside the project (a synced folder)");
    let v = visible_root();
    assert!(!v.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')));
    assert_eq!(pid_of("kladde-tests-1234"), Some(1234));
    assert_eq!(pid_of("kladde-a22-pc-777"), Some(777));
    assert_eq!(pid_of("kladde-iso-55.Ab3dEf"), Some(55));
    assert_eq!(pid_of("other-1234"), None);
    // a folder of a process that is gone is swept; one of a running process stays
    let t = root().join("sweep");
    std::fs::create_dir_all(t.join("kladde-tests-999999999")).ok();
    std::fs::create_dir_all(t.join(format!("kladde-tests-{}", std::process::id()))).unwrap();
    std::fs::create_dir_all(t.join("fremd-1")).unwrap();
    sweep(&t);
    assert!(!t.join("kladde-tests-999999999").exists());
    assert!(t.join(format!("kladde-tests-{}", std::process::id())).exists() && t.join("fremd-1").exists());
    // Gone deletes its tree
    let g = root().join("gone");
    std::fs::create_dir_all(g.join("a/b")).unwrap();
    drop(Gone(g.clone()));
    assert!(!g.exists());
}
