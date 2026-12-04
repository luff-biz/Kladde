// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 28 (final audit, N1): the instance profile – decided ONCE at the
//! start, in one place. A Kladde++ is the PRIMARY one (the normal start: it
//! takes later starts, restores and writes the session, keeps emergency
//! copies, the recent list and the settings) or a FURTHER one: started with
//! an option that belongs to its own run – -multiInst, -nosession,
//! -openSession, -fullReadOnly, -fullReadOnlySavingForbidden, -notabbar,
//! -titleAdd. A further Kladde++ takes no later starts (NON_UNIQUE), and it
//! never reads or writes the session, the emergency copies, the recent list
//! or the settings of its configuration folder (it reads the preferences –
//! font, colours, keys – once, as a copy; changes stay in this run). Before,
//! -fullReadOnly and the other run options restored the main session and
//! wrote it when they ended – unsaved tabs of the main Kladde++ could be lost.

use std::sync::atomic::{AtomicBool, Ordering};

static FURTHER: AtomicBool = AtomicBool::new(false);

/// The options of this start that make it a further instance.
pub fn further_by_options(c: &crate::cmdline::Cmd) -> bool {
    c.multi_inst || c.nosession || c.open_session.is_some() || c.full_readonly || c.saving_forbidden || c.notabbar || c.title_add.is_some()
}

/// Set once in main(), before the editor is made.
pub fn set_further(on: bool) {
    FURTHER.store(on, Ordering::SeqCst);
}

/// Whether this Kladde++ is a further instance (see above).
pub fn is_further() -> bool {
    FURTHER.load(Ordering::SeqCst)
}

/// Round 30 (Korrekturrunde K, 1): the lock of the configuration folder.
/// Only ONE Kladde++ per folder is the primary one – also without a session
/// bus (two plain starts), with -settingsDir on the same folder (or the
/// Flatpak's folder) and twice the same portable folder. It is an flock on
/// "kladde.lock" in the folder (links resolved): the system takes it away
/// when the process ends in any way (no stale lock after SIGKILL).
static LOCK: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);

/// What `try_lock` found.
#[derive(Debug, PartialEq, Eq)]
pub enum Lock {
    /// this Kladde++ holds the folder's lock now
    Taken,
    /// another running Kladde++ holds it
    Busy,
    /// no lock file possible (a read-only folder …): nothing to protect
    Unavailable,
}

/// Opens (or makes) the lock file of `dir` and takes its lock without waiting.
pub fn lock_file(dir: &std::path::Path) -> (Lock, Option<std::fs::File>) {
    // write-path(own): the lock file of the configuration folder
    // write-check(own-process): the lock of the settings folder that tells which Kladde++ is the main one
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let f = match std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(real.join("kladde.lock")) {
        Ok(f) => f,
        Err(_) => return (Lock::Unavailable, None),
    };
    // SAFETY: flock on an open file
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        (Lock::Taken, Some(f))
    } else if std::io::Error::last_os_error().raw_os_error() == Some(libc::EWOULDBLOCK) {
        (Lock::Busy, None)
    } else {
        (Lock::Unavailable, None)
    }
}

/// The primary Kladde++ takes the lock of its configuration folder for its
/// whole run. False: another Kladde++ holds it – this one is a further one.
pub fn take_primary_lock(dir: &std::path::Path) -> bool {
    let (l, f) = lock_file(dir);
    if let Some(f) = f {
        if let Ok(mut g) = LOCK.lock() {
            *g = Some(f);
        }
    }
    l != Lock::Busy
}

/// Round 30 (8): a temporary file of Kladde++'s session or settings writing
/// (".session.json.1.kladde-<pid>-<n>.tmp") – its pid.
pub fn temp_leftover_pid(name: &str) -> Option<i32> {
    let rest = name.strip_prefix('.')?;
    let rest = rest.strip_prefix("session.json").or_else(|| rest.strip_prefix("settings.json"))?;
    let (middle, tail) = rest.rsplit_once(".kladde-")?;
    // nothing between, or one more part (".1", ".prev", ".ungespeichert")
    if !(middle.is_empty() || middle.strip_prefix('.').is_some_and(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_alphanumeric()))) {
        return None;
    }
    let (pid, n) = tail.strip_suffix(".tmp")?.split_once('-')?;
    if pid.is_empty() || n.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    pid.parse().ok()
}

/// Whether the process `pid` still runs.
pub fn pid_alive(pid: i32) -> bool {
    if pid <= 0 {
        return true;
    }
    // SAFETY: kill with signal 0 only checks
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

/// Round 30 (8): the primary Kladde++ (it holds the folder's lock) removes the
/// temporary files a crashed Kladde++ left in `dir` – only Kladde++'s own
/// names, only regular files, only when that process is gone. The names removed.
pub fn clean_temp_leftovers(dir: &std::path::Path) -> Vec<String> {
    // write-check(leftovers): temporary files of a Kladde++ that is gone (its PID no longer runs)
    let mut gone = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return gone };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = temp_leftover_pid(&name) else { continue };
        if pid == std::process::id() as i32 || pid_alive(pid) {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_file()) && std::fs::remove_file(e.path()).is_ok() {
            gone.push(name);
        }
    }
    gone
}
