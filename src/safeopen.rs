// SPDX-License-Identifier: GPL-3.0-or-later
//! The rules for EVERY file Kladde++ reads into a tab – the file dialog, the
//! command line, a later start handed over on the session bus
//! (org.freedesktop.Application.Open / org.gtk.Application.CommandLine, which
//! any program of the session may call), drag and drop, the session, reload,
//! "Trotzdem öffnen", comparing with the saved version:
//!
//! * only regular files: devices, FIFOs, sockets and everything below /proc,
//!   /sys and /dev are refused with a message (before anything is opened – a
//!   FIFO would block, /dev/zero never ends, /proc files claim size 0);
//! * the size is looked at first; above [`ASK_BYTES`] the person is asked,
//!   above [`MAX_BYTES`] the file is refused;
//! * reading is streamed with a hard limit: a file that grows while it is read
//!   is cut off with an error, never read without end.

use std::path::Path;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

/// Above this size the person is asked first (also for files handed over on the bus).
pub const ASK_BYTES: u64 = 64 * 1024 * 1024;
/// Never more than this.
pub const MAX_BYTES: u64 = 512 * 1024 * 1024;
/// All open and loading documents together (raw size) – above it a question
/// (round 19: many files just under 64 MB each, e.g. over D-Bus, filled the memory).
pub const BUDGET_BYTES: u64 = 256 * 1024 * 1024;
/// More files than this in one hand-over (command line, D-Bus, drag and drop): a question.
pub const MAX_FILES: usize = 20;

fn test_override(name: &str, default: u64) -> u64 {
    if cfg!(debug_assertions) {
        if let Some(v) = std::env::var(name).ok().and_then(|v| v.parse().ok()) {
            return v;
        }
    }
    default
}

/// The size above which opening asks (checks may lower it: KLADDE_TEST_ASK_BYTES).
pub fn ask_bytes() -> u64 {
    test_override("KLADDE_TEST_ASK_BYTES", ASK_BYTES)
}

/// The budget of all documents (checks: KLADDE_TEST_OPEN_BUDGET).
pub fn budget_bytes() -> u64 {
    test_override("KLADDE_TEST_OPEN_BUDGET", BUDGET_BYTES)
}

thread_local! {
    /// bytes of files being read right now (counted in the budget)
    static LOADING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What the open documents take (their text, ≈ bytes) plus what is being read.
pub fn open_bytes(ed: &crate::editor::Editor) -> u64 {
    let docs: u64 = ed.docs.borrow().iter().map(|d| d.buffer.char_count().max(0) as u64).sum();
    docs + LOADING.with(|l| l.get())
}

/// A file that is already open under another name (same device and inode).
pub const DUPLICATE: &str = "\u{1}schon offen:";

const FORBIDDEN: &[&str] = &["/proc", "/sys", "/dev"];
const INFO_TIMEOUT: Duration = Duration::from_secs(5);

/// Why a file is not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// a device, FIFO, socket, folder or a file of /proc, /sys, /dev
    Special(String),
    /// bigger than [`MAX_BYTES`]
    TooBig(u64),
    /// the file system did not answer / another error
    Failed(String),
}

impl Refused {
    pub fn message(&self) -> String {
        match self {
            Refused::Special(why) => crate::tr!("Keine normale Datei ({why}) – Kladde++ öffnet nur normale Dateien."),
            Refused::TooBig(n) => crate::tr!("Die Datei ist zu groß ({} MB; höchstens {} MB).", n / 1024 / 1024, MAX_BYTES / 1024 / 1024),
            Refused::Failed(e) => e.clone(),
        }
    }
}

/// Below /proc, /sys or /dev (as given or after following links)?
pub fn in_system_folder(p: &Path) -> bool {
    FORBIDDEN.iter().any(|f| p.starts_with(f))
}

fn kind_name(t: gio::FileType) -> &'static str {
    match t {
        gio::FileType::Directory => crate::i18n::t("ein Ordner"),
        gio::FileType::Special => crate::i18n::t("ein Gerät, eine FIFO oder ein Socket"),
        gio::FileType::Shortcut | gio::FileType::Mountable => crate::i18n::t("eine Verknüpfung"),
        _ => crate::i18n::t("kein Dateiinhalt"),
    }
}

/// What `inspect` found: the size and (local files) device and inode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inspected {
    pub size: u64,
    pub id: Option<(u64, u64)>,
}

/// Looks at `file` before it is opened: size and identity of a regular file.
pub async fn inspect(file: &gio::File) -> Result<Inspected, Refused> {
    if let Some(p) = file.path() {
        if in_system_folder(&p) {
            return Err(Refused::Special(crate::tr!("{} liegt in /proc, /sys oder /dev", p.display())));
        }
        // links are followed: /tmp/x → /dev/zero is /dev/zero
        let p2 = p.clone();
        let real = crate::fileio::blocking(INFO_TIMEOUT, move || std::fs::canonicalize(&p2).ok()).await.flatten();
        if let Some(r) = real.filter(|r| in_system_folder(r)) {
            return Err(Refused::Special(crate::tr!("verweist auf {}", r.display())));
        }
    }
    let fut = file.query_info_future("standard::type,standard::size,unix::device,unix::inode", gio::FileQueryInfoFlags::NONE, glib::Priority::DEFAULT);
    let info = match glib::future_with_timeout(INFO_TIMEOUT, fut).await {
        Ok(Ok(i)) => i,
        Ok(Err(e)) => return Err(Refused::Failed(e.message().to_string())),
        Err(_) => return Err(Refused::Failed(crate::i18n::t("Zeitüberschreitung – der Speicherort antwortet nicht").into())),
    };
    let t = info.file_type();
    if t != gio::FileType::Regular {
        return Err(Refused::Special(kind_name(t).into()));
    }
    let size = info.size().max(0) as u64;
    if size > MAX_BYTES {
        return Err(Refused::TooBig(size));
    }
    let id = info.has_attribute("unix::inode").then(|| (info.attribute_uint32("unix::device") as u64, info.attribute_uint64("unix::inode")));
    Ok(Inspected { size, id })
}

/// The size question of every opening. `factor`: memory per byte of the file
/// ("Trotzdem öffnen": each unreadable byte becomes U+FFFD, 3 bytes). Above
/// the ask limit or the budget of all documents the person is asked – also for
/// files handed over on the bus. Ok(the read limit) or Err(DECLINED).
pub async fn confirm(ed: &crate::editor::Editor, file: &gio::File, size: u64, factor: u64) -> Result<u64, String> {
    let need = size.saturating_mul(factor.max(1));
    let total = open_bytes(ed).saturating_add(need);
    let question = if need > ask_bytes() {
        Some((
            crate::i18n::t("Große Datei öffnen?"),
            crate::tr!(
                "{}\n\nDie Datei ist {} MB groß{}. Öffnen kann lange dauern und viel Arbeitsspeicher brauchen.",
                crate::fileio::file_label(file),
                size / 1024 / 1024,
                if factor > 1 { crate::tr!(" (als Text etwa {} MB)", need / 1024 / 1024) } else { String::new() }
            ),
        ))
    } else if total > budget_bytes() {
        Some((
            crate::i18n::t("Noch eine Datei öffnen?"),
            crate::tr!(
                "{}\n\nDie offenen Dokumente belegen zusammen schon etwa {} MB; mit dieser Datei wären es {} MB. Das braucht viel Arbeitsspeicher.",
                crate::fileio::file_label(file),
                open_bytes(ed) / 1024 / 1024,
                total / 1024 / 1024
            ),
        ))
    } else {
        None
    };
    let Some((heading, body)) = question else { return Ok(ask_bytes().max(size)) };
    let (tx, rx) = async_channel::bounded::<bool>(1);
    ed.choose(
        heading,
        &body,
        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("open", crate::i18n::t("_Öffnen"), Some(adw::ResponseAppearance::Suggested))],
        move |r| {
            let _ = tx.send_blocking(r == "open");
        },
    );
    if rx.recv().await.unwrap_or(false) {
        Ok(MAX_BYTES)
    } else {
        Err(DECLINED.into())
    }
}

/// Reads `file` in pieces, at most `cap` bytes (more: an error, nothing kept).
/// A local file is opened in a worker thread with O_NONBLOCK and checked with
/// fstat on the opened descriptor: a FIFO or device put in its place after
/// `inspect` is refused instead of blocking (round 19).
pub async fn read_capped(file: &gio::File, cap: u64, timeout: Duration) -> Result<Vec<u8>, String> {
    if let Some(p) = file.path() {
        return match crate::fileio::blocking(timeout, move || read_regular(&p, cap)).await {
            Some(Ok((b, _))) => Ok(b),
            Some(Err(e)) => Err(e),
            None => Err(crate::i18n::t("Zeitüberschreitung beim Lesen").into()),
        };
    }
    let work = async {
        let stream = file.read_future(glib::Priority::DEFAULT).await.map_err(|e| e.message().to_string())?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let chunk = stream.read_bytes_future(1 << 20, glib::Priority::DEFAULT).await.map_err(|e| e.message().to_string())?;
            if chunk.is_empty() {
                break;
            }
            if out.len() as u64 + chunk.len() as u64 > cap {
                let _ = stream.close_future(glib::Priority::DEFAULT).await;
                return Err(crate::tr!("Die Datei ist beim Lesen größer als {} MB geworden – nicht geöffnet.", cap / 1024 / 1024));
            }
            out.extend_from_slice(&chunk);
        }
        let _ = stream.close_future(glib::Priority::DEFAULT).await;
        Ok(out)
    };
    match glib::future_with_timeout(timeout, work).await {
        Ok(r) => r,
        Err(_) => Err(crate::i18n::t("Zeitüberschreitung beim Lesen").into()),
    }
}

/// Opens `path` for reading only if it is a regular file – without ever
/// blocking: O_NONBLOCK (a FIFO doesn't wait for a writer), O_NOCTTY, then
/// fstat on the opened descriptor (what was opened is what is checked), then
/// blocking reads again.
pub fn open_regular(path: &Path) -> std::io::Result<(std::fs::File, std::fs::Metadata)> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC).open(path)?;
    let m = f.metadata()?;
    if !m.is_file() {
        return Err(std::io::Error::other(crate::i18n::t("keine normale Datei (FIFO, Gerät, Socket oder Ordner)")));
    }
    // SAFETY: fcntl on our own open descriptor
    unsafe {
        let fl = libc::fcntl(f.as_raw_fd(), libc::F_GETFL);
        if fl >= 0 {
            libc::fcntl(f.as_raw_fd(), libc::F_SETFL, fl & !libc::O_NONBLOCK);
        }
    }
    Ok((f, m))
}

/// A regular file, at most `max` bytes (more – also when it grows while it is
/// read – is an error; nothing is kept).
pub fn read_regular(path: &Path, max: u64) -> Result<(Vec<u8>, std::fs::Metadata), String> {
    use std::io::Read;
    if in_system_folder(path) {
        return Err(crate::tr!("{} liegt in /proc, /sys oder /dev", path.display()));
    }
    let (f, m) = open_regular(path).map_err(|e| e.to_string())?;
    if m.len() > max {
        return Err(crate::tr!("Die Datei ist zu groß ({} MB; höchstens {} MB).", m.len() / 1024 / 1024, max / 1024 / 1024));
    }
    let mut out = Vec::new();
    f.take(max + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > max {
        return Err(crate::tr!("Die Datei ist beim Lesen größer als {} MB geworden.", max / 1024 / 1024));
    }
    Ok((out, m))
}

/// Issue #1: a message as the person may see it – the internal marker of a
/// duplicate ([`DUPLICATE`]) becomes a sentence, other control characters go.
pub fn readable(msg: &str) -> String {
    if msg.starts_with(DUPLICATE) {
        return crate::i18n::t("Diese Datei ist schon in einem anderen Tab offen (unter einem anderen Namen, z. B. über einen harten Link).").to_string();
    }
    msg.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

/// The person said no to a big file (no further message where it is shown).
pub const DECLINED: &str = "Nicht geladen: große Datei, Öffnen abgelehnt.";

/// `inspect`, the question for big files, then `read_capped`: what every
/// opening of a file uses. Err: the message for the person ([`DECLINED`] when
/// the person said no to a big file). `into`: the tab the file is read into
/// (reloading) – it is never a "duplicate" of itself (issue #1).
pub async fn read_for_tab(ed: &crate::editor::Editor, file: &gio::File, timeout: Duration, into: Option<u32>) -> Result<(Vec<u8>, Option<(u64, u64)>), String> {
    let found = inspect(file).await.map_err(|r| r.message())?;
    // the same file under another name (hard link): the open tab
    if let Some(id) = found.id {
        if let Some(d) = ed.docs.borrow().iter().find(|d| d.file_id.get() == Some(id) && Some(d.id) != into) {
            return Err(format!("{DUPLICATE}{}", d.id));
        }
    }
    let cap = confirm(ed, file, found.size, 1).await?;
    LOADING.with(|l| l.set(l.get() + found.size));
    let r = read_capped(file, cap, timeout).await;
    LOADING.with(|l| l.set(l.get().saturating_sub(found.size)));
    r.map(|b| (b, found.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #1: an internal marker never reaches the person
    #[test]
    fn i1_internal_marker_is_never_shown() {
        let m = readable(&format!("{DUPLICATE}3"));
        assert!(!m.contains('\u{1}') && !m.contains(":3"), "{m:?}");
        assert_eq!(readable("Zeile 1\nZeile 2"), "Zeile 1\nZeile 2");
        assert_eq!(readable("a\u{1}b"), "ab");
    }

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| ctx.block_on(f)).unwrap()
    }

    #[test]
    fn special_files_are_refused_before_reading() {
        for p in ["/dev/zero", "/dev/urandom", "/proc/self/environ", "/sys/kernel/mm/transparent_hugepage/enabled"] {
            let r = block_on(inspect(&gio::File::for_path(p)));
            assert!(matches!(r, Err(Refused::Special(_))), "{p}: {r:?}");
        }
        let dir = crate::testdir::root().join(format!("kladde-safeopen-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // a link to a device
        let link = dir.join("zero-link");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink("/dev/zero", &link).unwrap();
        assert!(matches!(block_on(inspect(&gio::File::for_path(&link))), Err(Refused::Special(_))));
        // a FIFO (opening it would block)
        let fifo = dir.join("fifo");
        let _ = std::fs::remove_file(&fifo);
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: mkfifo on a path we own
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        assert!(matches!(block_on(inspect(&gio::File::for_path(&fifo))), Err(Refused::Special(_))));
        // a folder
        assert!(matches!(block_on(inspect(&gio::File::for_path(&dir))), Err(Refused::Special(_))));
        // a normal file
        let f = dir.join("ok.txt");
        std::fs::write(&f, "hallo").unwrap();
        assert_eq!(block_on(inspect(&gio::File::for_path(&f))).map(|i| i.size), Ok(5));
        assert_eq!(block_on(read_capped(&gio::File::for_path(&f), 100, Duration::from_secs(5))).unwrap(), b"hallo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reading_stops_at_the_cap() {
        // even when something endless gets through: the reading stops at the limit
        // (round 19: a device is refused before any byte is read)
        let r = block_on(read_capped(&gio::File::for_path("/dev/zero"), 4 * 1024 * 1024, Duration::from_secs(10)));
        assert!(r.is_err());
        let p = crate::testdir::root().join(format!("kladde-cap-{}", std::process::id()));
        std::fs::write(&p, vec![0u8; 5 * 1024 * 1024]).unwrap();
        let r = block_on(read_capped(&gio::File::for_path(&p), 4 * 1024 * 1024, Duration::from_secs(10)));
        assert!(r.is_err_and(|e| e.contains("4 MB")));
        let _ = std::fs::remove_file(&p);
    }
}
