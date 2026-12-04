// SPDX-License-Identifier: GPL-3.0-or-later
//! Notfallsicherung (round 27, audit of Paket G item 3): a hard end that no
//! handler sees – SIGKILL by the out-of-memory killer, a crash (SIGSEGV,
//! SIGABRT, SIGBUS) inside a C library – lost up to 30 s of typing (the
//! session is written 3 s after the last change, or every 30 s while typing
//! goes on). Now every unsaved document that changed gets a file of its own
//! in `rescue/` next to the session: 3 s after its last change and at the
//! latest every 5 s while typing goes on – only documents that changed
//! since their last copy (the others cost nothing). One worker thread writes
//! them in order (atomic, 0600). A lock file (flock) says that a running
//! Kladde++ owns them; a clean end (and the emergency save of SIGTERM) removes
//! them. The next start takes the files whose Kladde++ is gone into the
//! session (they are newer than it) and restores them – also when
//! "Sitzung wiederherstellen" is off.
//!
//! Why no handler for SIGSEGV/SIGABRT/SIGBUS: a signal handler may only do
//! async-signal-safe work – no memory allocation, no locks, no GTK. It could
//! only write bytes prepared beforehand; the texts would have to be kept
//! ready (copied after every key press: double memory for every document)
//! and the heap may already be broken when the signal comes. The files
//! written every few seconds by the normal program are the "prepared
//! buffers": a crash loses at most about 5 s of typing.
//!
//! -nosession / -multiInst never write here (like the session); the picture
//! mode neither.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;

use crate::editor::Editor;
use crate::settings::SessionTab;

/// A copy this long after the last change …
pub const DELAY: Duration = Duration::from_secs(3);
/// … and at the latest this long after the first change not yet copied.
pub const LATEST: Duration = Duration::from_secs(5);
/// Round 28 (N5): documents over this many characters get a copy at most …
pub const BIG: i32 = 5_000_000;
/// … this often (a copy of 50 MB every 5 s was 36 GB an hour).
pub const BIG_INTERVAL: Duration = Duration::from_secs(30);

/// Round 30 (Korrekturrunde K, 4): the copy of a big document is made away
/// from the session's writes – at least 12 s after the last session write
/// began (also one 3 s after typing stopped) and at least 12 s before the
/// session clock's next write (it writes at 0 s and 30 s of its cycle) – 15 s
/// after the last session write when that fits (while typing goes on: half
/// way between two of the clock's writes), else at the end of the window. The two big writes never come together.
/// `phase`: where the session clock is; `since_session`: since the last
/// session write began; `since_copy`: since this document's last copy.
pub fn big_copy_allowed(phase: Option<Duration>, since_session: Option<Duration>, since_copy: Option<Duration>) -> bool {
    let phase_ok = phase.is_none_or(|p| p <= Duration::from_secs(18));
    let session_ok = since_session.is_none_or(|d| d >= Duration::from_secs(12));
    // the middle (15 s after the last session write) – or the window's last moments
    let middle = since_session.is_none_or(|d| d >= Duration::from_secs(15)) || phase.is_some_and(|p| p >= Duration::from_millis(17_500));
    // (a little under 30 s: the next window is not missed)
    let copy_ok = since_copy.is_none_or(|d| d >= BIG_INTERVAL - Duration::from_secs(8));
    phase_ok && session_ok && middle && copy_ok
}

/// (checks) the bytes of all emergency copies written in this run
static WRITTEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn written_bytes() -> u64 {
    WRITTEN.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn dir() -> PathBuf {
    crate::settings::config_dir().join("rescue")
}

enum Job {
    /// (made into JSON in the writer thread – not in the window's thread)
    Write(PathBuf, Box<SessionTab>),
    Remove(PathBuf),
}

#[derive(Default)]
struct State {
    /// this run's name part ("<pid>-<start>") and its lock (held while the file is open)
    me: String,
    lock: Option<std::fs::File>,
    /// per document: when it changed first since its last copy, and last
    dirty: HashMap<u32, (Instant, Instant)>,
    /// documents with a copy on disk
    written: std::collections::HashSet<u32>,
    /// per document: when its last copy was made and the change counter then
    last: HashMap<u32, (Instant, u64)>,
    jobs: Option<std::sync::mpsc::Sender<Job>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn file_of(me: &str, id: u32) -> PathBuf {
    dir().join(format!("{me}-{id}.json"))
}

/// Starts it for this run (normal runs only).
pub fn start(ed: &Rc<Editor>) {
    // write-path(own): the emergency copies of this process
    // write-check(own-process): the emergency copies of this process's own unsaved tabs
    let d = dir();
    {
        use std::os::unix::fs::DirBuilderExt;
        if std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).is_err() {
            return;
        }
    }
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_millis()).unwrap_or(0);
    let me = format!("{}-{started}", std::process::id());
    let lock = {
        use std::os::fd::AsRawFd;
        use std::os::unix::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(d.join(format!("{me}.lock")));
        match f {
            // SAFETY: flock on an open file
            Ok(f) if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 => Some(f),
            _ => None,
        }
    };
    if lock.is_none() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    std::thread::spawn(move || {
        // round 28: the same content as the last copy is not written again
        let mut sums: HashMap<PathBuf, u64> = HashMap::new();
        for job in rx {
            match job {
                Job::Write(p, tab) => {
                    use std::hash::Hasher;
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    tab.hash_content(&mut h);
                    let sum = h.finish();
                    if sums.get(&p) == Some(&sum) {
                        continue;
                    }
                    if let Ok(bytes) = serde_json::to_vec(&*tab) {
                        if crate::textio::atomic_write_private(&p, &bytes).is_ok() {
                            crate::fileio::debug_time("rescue written");
                            WRITTEN.fetch_add(bytes.len() as u64, std::sync::atomic::Ordering::SeqCst);
                            sums.insert(p, sum);
                        }
                    }
                }
                Job::Remove(p) => {
                    sums.remove(&p);
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    });
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.me = me;
        s.lock = lock;
        s.jobs = Some(tx);
    });
    let w = Rc::downgrade(ed);
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let Some(ed) = w.upgrade() else { return glib::ControlFlow::Break };
        tick(&ed);
        glib::ControlFlow::Continue
    });
}

fn running() -> bool {
    STATE.with(|s| s.borrow().jobs.is_some())
}

/// A document changed (every buffer change; cheap).
pub fn changed(id: u32) {
    if !running() {
        return;
    }
    let now = Instant::now();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let e = s.dirty.entry(id).or_insert((now, now));
        e.1 = now;
    });
}

/// Every half second: copies of the documents whose time has come; copies
/// of saved or closed documents go.
fn tick(ed: &Rc<Editor>) {
    if ed.restoring.get() || ed.emergency_done.get() {
        return;
    }
    let now = Instant::now();
    let due: Vec<u32> = STATE.with(|s| {
        s.borrow().dirty.iter().filter(|(_, (first, last))| now.duration_since(*last) >= DELAY || now.duration_since(*first) >= LATEST).map(|(id, _)| *id).collect()
    });
    let docs = match ed.docs.try_borrow() {
        Ok(d) => d.clone(),
        Err(_) => return,
    };
    let (me, tx) = STATE.with(|s| {
        let s = s.borrow();
        (s.me.clone(), s.jobs.clone())
    });
    let Some(tx) = tx else { return };
    for id in due {
        let Some(d) = docs.iter().find(|d| d.id == id) else {
            STATE.with(|s| s.borrow_mut().dirty.remove(&id));
            continue;
        };
        // round 28: no copy when nothing changed since the last one; a big
        // document at most every 30 s (it stays due until then)
        let gen = d.edits.get();
        let last = STATE.with(|s| s.borrow().last.get(&id).copied());
        if last.is_some_and(|(_, g)| g == gen) && STATE.with(|s| s.borrow().written.contains(&id)) {
            STATE.with(|s| s.borrow_mut().dirty.remove(&id));
            continue;
        }
        if d.buffer.char_count() > BIG {
            let (phase, since_session) = crate::fileio::session_times();
            if !big_copy_allowed(phase, since_session, last.map(|(t, _)| now.duration_since(t))) {
                continue;
            }
        }
        STATE.with(|s| s.borrow_mut().dirty.remove(&id));
        match ed.session_tab(d, false).filter(|t| t.text.is_some()) {
            Some(tab) => {
                let _ = tx.send(Job::Write(file_of(&me, id), Box::new(tab)));
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.written.insert(id);
                    s.last.insert(id, (now, gen));
                });
            }
            None => {
                if STATE.with(|s| s.borrow_mut().written.remove(&id)) {
                    let _ = tx.send(Job::Remove(file_of(&me, id)));
                }
            }
        }
    }
    // saved (no unsaved text any more) or closed: its copy goes
    let written: Vec<u32> = STATE.with(|s| s.borrow().written.iter().copied().collect());
    for id in written {
        let gone = match docs.iter().find(|d| d.id == id) {
            None => true,
            Some(d) => !d.is_modified() && d.file.borrow().is_some() && !d.missing.get(),
        };
        if gone && STATE.with(|s| s.borrow_mut().written.remove(&id)) {
            let _ = tx.send(Job::Remove(file_of(&me, id)));
        }
    }
}

/// A clean end (the session holds everything now): this run's copies and
/// its lock go.
pub fn finish() {
    // write-check(own-process): this process's copies and lock at a clean end
    let (me, lock) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.jobs = None;
        (s.me.clone(), s.lock.take())
    });
    if me.is_empty() {
        return;
    }
    if let Ok(rd) = std::fs::read_dir(dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(&format!("{me}-")) && n.ends_with(".json") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = std::fs::remove_file(dir().join(format!("{me}.lock")));
    drop(lock);
}

/// The copies of runs that are gone (their lock is free): (tab, the file).
pub fn orphans() -> Vec<(SessionTab, PathBuf)> {
    orphans_in(&dir())
}

fn lock_free(p: &Path) -> bool {
    use std::os::fd::AsRawFd;
    match std::fs::OpenOptions::new().read(true).open(p) {
        // SAFETY: flock on an open file; released when the file closes
        Ok(f) => unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 },
        Err(_) => true,
    }
}

pub fn orphans_in(d: &Path) -> Vec<(SessionTab, PathBuf)> {
    // write-check(leftovers): copies of a Kladde++ that is gone (its lock is free)
    let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
    let mut out: Vec<(SessionTab, PathBuf, std::time::SystemTime)> = Vec::new();
    let mut free: HashMap<String, bool> = HashMap::new();
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        // round 28: a temporary file of a copy that a crash cut short
        // (".<run>-<id>.json.kladde-<pid>-<n>.tmp") goes when its run is gone
        if let Some(run) = n.strip_prefix('.').and_then(|r| r.split_once(".json.kladde-")).filter(|_| n.ends_with(".tmp")).and_then(|(stem, _)| stem.rsplit_once('-')).map(|(run, _)| run.to_string()) {
            let is_free = *free.entry(run.clone()).or_insert_with(|| lock_free(&d.join(format!("{run}.lock"))));
            if is_free && std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_file()) {
                let _ = std::fs::remove_file(e.path());
            }
            continue;
        }
        let Some(stem) = n.strip_suffix(".json") else { continue };
        let Some((run, _)) = stem.rsplit_once('-') else { continue };
        let is_free = *free.entry(run.to_string()).or_insert_with(|| lock_free(&d.join(format!("{run}.lock"))));
        if !is_free {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        if !m.is_file() || m.len() > 2 * 1024 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        if let Ok(tab) = serde_json::from_slice::<SessionTab>(&bytes) {
            if tab.text.is_some() {
                out.push((tab, e.path(), m.modified().unwrap_or(std::time::UNIX_EPOCH)));
            }
        }
    }
    out.sort_by_key(|x| x.2);
    out.into_iter().map(|(t, p, _)| (t, p)).collect()
}

/// The copies of gone runs into `session`: a tab of the same file (or the
/// same unsaved "Neu …") gets the rescued text – round 28: only when the copy
/// is newer than the session (`session_time`; a session written later keeps
/// its own text) – others are added. Returns how many came in.
pub fn merge(session: &mut crate::settings::Session, rescued: &[(SessionTab, PathBuf)], session_time: Option<std::time::SystemTime>) -> usize {
    let mut n = 0;
    for (r, path) in rescued {
        let copy_time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let older = matches!((copy_time, session_time), (Some(c), Some(s)) if c <= s);
        let same = |t: &SessionTab| match (&t.uri, &r.uri) {
            (Some(a), Some(b)) => a == b,
            (None, None) => t.title == r.title && t.title.is_some(),
            _ => false,
        };
        match session.tabs.iter_mut().find(|t| same(t)) {
            Some(t) if older && t.text.is_some() => continue,
            Some(t) => {
                t.text = r.text.clone();
                t.raw_eol = r.raw_eol;
                t.eol = r.eol;
                t.eol_marks = r.eol_marks.clone();
                t.encoding = r.encoding;
                t.bom = r.bom;
                t.cursor = r.cursor;
            }
            None => session.tabs.push(r.clone()),
        }
        n += 1;
    }
    n
}

/// The files of gone runs whose copies are in the session now (and their locks).
pub fn drop_orphans(rescued: &[(SessionTab, PathBuf)]) {
    // write-check(leftovers): copies taken over from a Kladde++ that is gone
    let mut runs = std::collections::HashSet::new();
    for (_, p) in rescued {
        let _ = std::fs::remove_file(p);
        if let Some(run) = p.file_stem().and_then(|s| s.to_string_lossy().rsplit_once('-').map(|(a, _)| a.to_string())) {
            runs.insert(run);
        }
    }
    for run in runs {
        let lock = dir().join(format!("{run}.lock"));
        let left = std::fs::read_dir(dir()).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with(&format!("{run}-")))).unwrap_or(false);
        if !left && lock_free(&lock) {
            let _ = std::fs::remove_file(lock);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orphans_merge_into_the_session() {
        let d = crate::testdir::root().join(format!("kladde-rescue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let tab = |uri: Option<&str>, title: &str, text: &str| SessionTab { uri: uri.map(String::from), title: Some(title.into()), text: Some(text.into()), raw_eol: true, ..Default::default() };
        std::fs::write(d.join("11-5-1.json"), serde_json::to_vec(&tab(None, "Neu 1", "gerettet")).unwrap()).unwrap();
        std::fs::write(d.join("11-5-2.json"), serde_json::to_vec(&tab(Some("file:///a.txt"), "", "neuer Text")).unwrap()).unwrap();
        // a run that still holds its lock: its copies are not taken
        let held = std::fs::File::create(d.join("22-6.lock")).unwrap();
        {
            use std::os::fd::AsRawFd;
            assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) }, 0);
        }
        std::fs::write(d.join("22-6-1.json"), serde_json::to_vec(&tab(None, "Neu 9", "lebt")).unwrap()).unwrap();
        let o = orphans_in(&d);
        assert_eq!(o.len(), 2, "{:?}", o.iter().map(|x| &x.1).collect::<Vec<_>>());
        let mut s = crate::settings::Session::default();
        s.tabs.push(SessionTab { uri: Some("file:///a.txt".into()), text: Some("alt".into()), ..Default::default() });
        assert_eq!(merge(&mut s, &o, None), 2);
        assert_eq!(s.tabs.len(), 2);
        assert_eq!(s.tabs[0].text.as_deref(), Some("neuer Text"));
        assert_eq!(s.tabs[1].text.as_deref(), Some("gerettet"));
        drop(held);
        let _ = std::fs::remove_dir_all(&d);
    }
}
