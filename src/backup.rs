// SPDX-License-Identifier: GPL-3.0-or-later
//! Sicherung beim Speichern (Paket F, like Notepad++ "Backup on save"):
//! Aus (default) / Einfach (`<file>.bak` next to the file – only when that
//! folder is writable, else in the data folder) / Ausführlich (a copy with a
//! time stamp in the backup folder, the path of the file mirrored below it).
//! The copy of the file as it is ON DISK is written BEFORE the file is
//! overwritten; when that fails, saving asks first (fileio). Old copies are
//! cleaned up by number and age – only Kladde++'s own files (name pattern in
//! Kladde++'s backup folder, or exactly `<file>.bak`). Copies are 0600.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// What the settings say about backups.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// 0 off, 1 simple, 2 verbose
    pub mode: u32,
    /// the backup folder (verbose, and simple when the file's folder is not writable)
    pub dir: PathBuf,
    /// verbose: at most this many copies per file
    pub keep: u32,
    /// verbose: copies older than this many days go (0: kept regardless of age)
    pub days: u32,
}

/// The default backup folder (inside Flatpak the app's own data folder).
pub fn default_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("kladde").join("backup")
}

impl Config {
    pub fn from_settings(s: &crate::settings::Settings) -> Config {
        let dir = if s.backup_dir.trim().is_empty() { default_dir() } else { PathBuf::from(s.backup_dir.trim()) };
        Config { mode: s.backup_mode.min(2), dir, keep: s.backup_keep.max(1), days: s.backup_days }
    }
}

/// The mirrored place of `file` below `root` ("/home/a/x.txt" → root/home/a/x.txt).
fn mirrored(root: &Path, file: &Path) -> PathBuf {
    let rel: PathBuf = file.components().filter(|c| matches!(c, std::path::Component::Normal(_))).collect();
    root.join(rel)
}

/// Round 27: the folder of a copy split into the part that is followed (the
/// backup folder as set – or the data folder for the default one) and the
/// folders below it, which Kladde++ makes and walks without following a link.
fn split(cfg: &Config, folder: &Path) -> Option<(PathBuf, PathBuf)> {
    let base = if cfg.dir == default_dir() { gtk::glib::user_data_dir() } else { cfg.dir.clone() };
    let rel = folder.strip_prefix(&base).ok()?.to_path_buf();
    Some((base, rel))
}

/// The time stamp of a verbose copy (local time with milliseconds, sortable).
pub fn stamp(t: SystemTime) -> String {
    let d = t.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let s = gtk::glib::DateTime::from_unix_local(secs)
        .ok()
        .and_then(|d| d.format("%Y-%m-%d_%H%M%S").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| secs.to_string());
    format!("{s}.{:03}", d.subsec_millis())
}

/// Where the copy of `file` goes for `cfg` (None: backups are off).
pub fn target(cfg: &Config, file: &Path, now: SystemTime, folder_writable: bool) -> Option<PathBuf> {
    let name = file.file_name()?.to_string_lossy().to_string();
    match cfg.mode {
        1 if folder_writable => Some(file.with_file_name(format!("{name}.bak"))),
        1 => Some(mirrored(&cfg.dir.join("einfach"), file).with_file_name(format!("{name}.bak"))),
        2 => Some(mirrored(&cfg.dir, file).with_file_name(format!("{name}.{}.bak", stamp(now)))),
        _ => None,
    }
}

/// The sort key of a verbose copy of `name` (its stamp and counter), None
/// for any other name. Accepted: "name.2026-12-03_101500.bak" (before round
/// 26), "name.2026-12-03_101500.123.bak" and "name.2026-12-03_101500.123-2.bak".
fn copy_key(name: &str, n: &str) -> Option<(String, u32)> {
    let rest = n.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".bak")?;
    let (stamp, counter) = match rest.rsplit_once('-').filter(|(a, _)| a.len() > 17) {
        Some((a, c)) if a.len() == 21 => (a, c.parse::<u32>().ok().filter(|c| *c > 0)?),
        _ => (rest, 0),
    };
    let b = stamp.as_bytes();
    let base = b.len() >= 17 && b[4] == b'-' && b[7] == b'-' && b[10] == b'_' && b[..17].iter().enumerate().all(|(i, c)| matches!(i, 4 | 7 | 10) || c.is_ascii_digit());
    let ms = b.len() == 17 || (b.len() == 21 && b[17] == b'.' && b[18..].iter().all(u8::is_ascii_digit));
    (base && ms).then(|| (stamp.to_string(), counter))
}

/// "name.STAMP.bak" with the counter `k`: "name.STAMP-k.bak".
pub fn counter_name(fname: &str, k: u32) -> String {
    match fname.strip_suffix(".bak") {
        Some(stem) => format!("{stem}-{k}.bak"),
        None => format!("{fname}-{k}"),
    }
}

/// Whether `n` is a verbose copy of the file called `name`.
pub fn is_own_copy(name: &str, n: &str) -> bool {
    copy_key(name, n).is_some()
}

/// Removes old verbose copies of `file` in its mirrored folder: more than
/// `keep`, or older than `days` – only files that match the copy pattern.
/// Returns how many went.
pub fn clean(cfg: &Config, file: &Path, now: SystemTime) -> usize {
    // write-check(caller: make): old backups of the file a save just backed up
    if cfg.mode != 2 {
        return 0;
    }
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().to_string()) else { return 0 };
    let dir = mirrored(&cfg.dir, file).parent().map(Path::to_path_buf).unwrap_or_default();
    // round 27: only in the real folder below the backup folder – never through a link
    let Some((base, rel)) = split(cfg, &dir) else { return 0 };
    let Ok(fd) = crate::textio::open_dirs_nofollow(&base, &rel, false, 0o700) else { return 0 };
    use std::os::fd::AsRawFd;
    let via = PathBuf::from(format!("/proc/self/fd/{}", fd.as_raw_fd()));
    let Ok(rd) = std::fs::read_dir(&via) else { return 0 };
    let mut copies: Vec<((String, u32), String, SystemTime)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            copy_key(&name, &n).map(|k| (k, n, e.metadata().and_then(|m| m.modified()).unwrap_or(now)))
        })
        .collect();
    // newest first (the stamp sorts like the time, then the counter)
    copies.sort_by(|a, b| b.0.cmp(&a.0));
    let mut n = 0;
    for (i, (_, p, t)) in copies.iter().enumerate() {
        let too_old = cfg.days > 0 && now.duration_since(*t).unwrap_or_default() > Duration::from_secs(cfg.days as u64 * 86_400);
        let Ok(c) = std::ffi::CString::new(p.as_str()) else { continue };
        // SAFETY: unlinkat inside the open folder, a plain name
        if (i as u32 >= cfg.keep || too_old) && unsafe { libc::unlinkat(fd.as_raw_fd(), c.as_ptr(), 0) } == 0 {
            n += 1;
        }
    }
    n
}

/// Writes the copy of `file` as it is on disk now (before it is overwritten).
/// Ok(None): nothing to do (off, or the file doesn't exist yet).
pub fn make(cfg: &Config, file: &Path) -> Result<Option<PathBuf>, String> {
    if cfg.mode == 0 {
        return Ok(None);
    }
    // round 26: -fullReadOnly / -fullReadOnlySavingForbidden: no file is written
    if crate::fileio::fs_writes_blocked().is_some() {
        return Ok(None);
    }
    let meta = match std::fs::metadata(file) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let writable = file.parent().is_some_and(|p| crate::textio::dir_writable(p));
    let now = SystemTime::now();
    let Some(to) = target(cfg, file, now, writable) else { return Ok(None) };
    let (bytes, _) = crate::safeopen::read_regular(file, meta.len().max(1) + 1024).map_err(|e| e.to_string())?;
    let next_to_file = cfg.mode == 1 && writable;
    let to = if next_to_file {
        // the simple .bak: replaced as a file of its own (a link there is replaced, never followed)
        crate::textio::atomic_write_private(&to, &bytes).map_err(|e| crate::tr!("Sicherung „{}“: {e}", to.display()))?;
        to
    } else {
        // round 27: the backup folder and its folders below are made and
        // walked without following a link (a link to a folder planted in the
        // backup tree is refused – nothing goes to its target)
        let folder = to.parent().map(Path::to_path_buf).unwrap_or_default();
        let (base, rel) = split(cfg, &folder).ok_or_else(|| crate::tr!("Sicherungsordner „{}“: ungültig", folder.display()))?;
        let fd = crate::textio::open_dirs_nofollow(&base, &rel, true, 0o700).map_err(|e| crate::tr!("Sicherungsordner „{}“: {e}", folder.display()))?;
        let fname = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if cfg.mode == 2 {
            // round 26: a verbose copy never replaces anything – with the same
            // millisecond a counter is added ("….123-2.bak")
            // round 28: above every counter already used for this millisecond –
            // a name the cleanup freed is never used again (it would sort as the
            // oldest copy and go at once)
            let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let this = copy_key(&name, &fname).map(|k| k.0);
            let first = {
                use std::os::fd::AsRawFd;
                std::fs::read_dir(format!("/proc/self/fd/{}", fd.as_raw_fd()))
                    .map(|rd| {
                        rd.flatten()
                            .filter_map(|e| copy_key(&name, &e.file_name().to_string_lossy()))
                            .filter(|(st, _)| Some(st) == this.as_ref())
                            .map(|(_, c)| c + 1)
                            .max()
                            .unwrap_or(0)
                    })
                    .unwrap_or(0)
            };
            let mut done = None;
            for k in first..first + 1000 {
                // round 28: the counter goes right before the LAST ".bak" (a name
                // like "x.bak.txt" has another one inside)
                let cand = if k == 0 { fname.clone() } else { counter_name(&fname, k) };
                match crate::textio::write_private_at(&fd, &cand, &bytes, false) {
                    Ok(()) => {
                        done = Some(folder.join(&cand));
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(crate::tr!("Sicherung „{}“: {e}", folder.join(&cand).display())),
                }
            }
            done.ok_or_else(|| crate::tr!("Sicherung „{}“: kein freier Name", to.display()))?
        } else {
            crate::textio::write_private_at(&fd, &fname, &bytes, true).map_err(|e| crate::tr!("Sicherung „{}“: {e}", to.display()))?;
            to
        }
    };
    clean(cfg, file, now);
    Ok(Some(to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = crate::testdir::root().join(format!("kladde-bk-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn targets_and_patterns() {
        let cfg = Config { mode: 2, dir: PathBuf::from("/b"), keep: 3, days: 0 };
        let t = target(&cfg, Path::new("/home/a/x.txt"), SystemTime::UNIX_EPOCH, true).unwrap();
        assert!(t.starts_with("/b/home/a/") && is_own_copy("x.txt", &t.file_name().unwrap().to_string_lossy()), "{t:?}");
        let simple = Config { mode: 1, ..cfg.clone() };
        assert_eq!(target(&simple, Path::new("/home/a/x.txt"), SystemTime::UNIX_EPOCH, true).unwrap(), PathBuf::from("/home/a/x.txt.bak"));
        assert_eq!(target(&simple, Path::new("/ro/x.txt"), SystemTime::UNIX_EPOCH, false).unwrap(), PathBuf::from("/b/einfach/ro/x.txt.bak"));
        assert!(target(&Config { mode: 0, ..cfg }, Path::new("/x"), SystemTime::UNIX_EPOCH, true).is_none());
        // round 28: the counter of a name with ".bak" inside
        assert_eq!(counter_name("x.bak.txt.2026-12-03_101500.123.bak", 2), "x.bak.txt.2026-12-03_101500.123-2.bak");
        assert!(is_own_copy("x.bak.txt", &counter_name("x.bak.txt.2026-12-03_101500.123.bak", 2)));
        assert!(!is_own_copy("x.txt", "x.txt.bak") && !is_own_copy("x.txt", "y.txt.2026-12-03_101500.bak") && !is_own_copy("x.txt", "x.txt.2026-12-03_10150a.bak"));
    }

    #[test]
    fn copies_are_private_and_cleaned_by_number() {
        let d = tmp("v");
        let f = d.join("f.txt");
        std::fs::write(&f, "eins").unwrap();
        let cfg = Config { mode: 2, dir: d.join("bk"), keep: 2, days: 0 };
        let dir = mirrored(&cfg.dir, &f).parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        // three older copies and a foreign file
        for s in ["2020-01-01_000000", "2021-01-01_000000", "2022-01-01_000000"] {
            std::fs::write(dir.join(format!("f.txt.{s}.bak")), "alt").unwrap();
        }
        std::fs::write(dir.join("fremd.txt"), "x").unwrap();
        let to = make(&cfg, &f).unwrap().unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "eins");
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(left.iter().filter(|n| n.ends_with(".bak")).count(), 2, "{left:?}");
        assert!(left.contains(&"fremd.txt".to_string()));
        // simple: next to the file
        let s = Config { mode: 1, ..cfg };
        assert_eq!(make(&s, &f).unwrap().unwrap(), d.join("f.txt.bak"));
        // a file that does not exist yet: nothing
        assert!(make(&s, &d.join("neu.txt")).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
