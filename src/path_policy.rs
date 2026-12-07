// SPDX-License-Identifier: GPL-3.0-or-later
//! Which files an AI client (MCP) may open or save, and how they are read.
//!
//! Always refused: relative paths, `.`/`..`, hidden files/folders (a path part
//! starting with "."), /proc, /sys, /dev, a symbolic link as the file itself,
//! anything that isn't a regular file, and files larger than 16 MB (open).
//! Symbolic links in system folders above (e.g. /home → /var/home on
//! Silverblue) are fine: paths are compared after canonicalize.
//!
//! Inside a shared folder files are opened with openat2(RESOLVE_BENEATH |
//! RESOLVE_NO_SYMLINKS) relative to the folder, so a symlink swapped in between
//! checking and opening can't lead outside. Elsewhere (after the person
//! confirmed) the file is opened with O_NOFOLLOW.

use std::ffi::CString;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

pub const MAX_OPEN_BYTES: u64 = 16 * 1024 * 1024;
const FORBIDDEN: &[&str] = &["/proc", "/sys", "/dev"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Open,
    Save,
}

#[derive(Debug, Clone)]
pub struct Checked {
    /// canonical path
    pub path: PathBuf,
    /// the (canonical) shared folder the file is in
    pub base: Option<PathBuf>,
    pub inside_shared: bool,
    pub exists: bool,
    /// the given path was a host path that was mapped onto a shared (portal) folder
    pub mapped_from: Option<String>,
}

fn check_parts(p: &Path) -> Result<(), String> {
    for c in p.components() {
        match c {
            Component::ParentDir | Component::CurDir => return Err("Paths with \"..\" or \".\" are not allowed".into()),
            Component::Normal(n) if n.to_string_lossy().starts_with('.') => {
                return Err("Hidden files and folders (name starting with \".\") are blocked".into())
            }
            _ => {}
        }
    }
    if FORBIDDEN.iter().any(|f| p.starts_with(f)) {
        return Err("/proc, /sys and /dev are blocked".into());
    }
    Ok(())
}

pub fn canonical_folders(shared: &[String]) -> Vec<PathBuf> {
    shared.iter().filter_map(|f| std::fs::canonicalize(f).ok()).filter(|p| p.is_dir()).collect()
}

/// Inside Flatpak the shared folders are portal paths
/// (/run/user/UID/doc/ID/Name/...). The document portal tells which host
/// folder each one is (GetHostPaths); returns (host path, portal path) pairs.
/// Outside Flatpak (or when the portal can't answer) there is no mapping.
pub fn host_pairs(shared: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
    if !Path::new("/.flatpak-info").exists() {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    for f in shared {
        let parts: Vec<Component> = f.components().collect();
        // ["/", "run", "user", UID, "doc", ID, Name, ...]
        let Some(i) = parts.iter().position(|c| c.as_os_str() == "doc") else { continue };
        if i < 4 || parts.len() < i + 3 {
            continue;
        }
        let id = parts[i + 1].as_os_str().to_string_lossy().to_string();
        let root: PathBuf = parts[..i + 3].iter().collect();
        let Some(host) = portal_host_path(&id) else { continue };
        let rel = f.strip_prefix(&root).unwrap_or(Path::new(""));
        pairs.push((host.join(rel), f.clone()));
    }
    pairs
}

/// Issue #75: a file the document portal handed to the Flatpak
/// (/run/user/UID/doc/<id>/<name>[/more]) – where it is on the host
/// (GetHostPaths: the file itself, or the shared folder). None: no portal path,
/// or the portal does not answer. Blocking (D-Bus): call it in a worker thread.
/// Debug builds: KLADDE_TEST_PORTAL_ROOT replaces /run/user/UID/doc and
/// KLADDE_TEST_PORTAL_MAP ("id=host path") the portal (checks).
pub fn portal_host_file(p: &Path) -> Option<PathBuf> {
    let test_root = if cfg!(debug_assertions) { std::env::var_os("KLADDE_TEST_PORTAL_ROOT").map(PathBuf::from) } else { None };
    let root = test_root.clone().unwrap_or_else(|| PathBuf::from(format!("/run/user/{}/doc", crate::mcp_bridge::my_uid())));
    let rest = p.strip_prefix(&root).ok()?;
    let mut parts = rest.components();
    let id = parts.next()?.as_os_str().to_string_lossy().to_string();
    let _name = parts.next()?;
    let below: PathBuf = parts.collect();
    let host = if test_root.is_some() {
        std::env::var("KLADDE_TEST_PORTAL_MAP").ok()?.split(';').find_map(|e| e.split_once('=').filter(|(k, _)| *k == id).map(|(_, v)| PathBuf::from(v)))?
    } else {
        portal_host_path(&id)?
    };
    Some(if below.as_os_str().is_empty() { host } else { host.join(below) })
}

/// org.freedesktop.portal.Documents.GetHostPaths for one document id.
fn portal_host_path(id: &str) -> Option<PathBuf> {
    use gtk::gio;
    use gtk::glib::{self, prelude::ToVariant};
    let bus = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>).ok()?;
    let args = (vec![id.to_string()],).to_variant();
    let reply = bus
        .call_sync(
            Some("org.freedesktop.portal.Documents"),
            "/org/freedesktop/portal/documents",
            "org.freedesktop.portal.Documents",
            "GetHostPaths",
            Some(&args),
            Some(glib::VariantTy::new("(a{say})").ok()?),
            gio::DBusCallFlags::NONE,
            3000,
            None::<&gio::Cancellable>,
        )
        .ok()?;
    let map = reply.child_value(0);
    for i in 0..map.n_children() {
        let entry = map.child_value(i);
        if entry.child_value(0).str() != Some(id) {
            continue;
        }
        let bytes: Vec<u8> = entry.child_value(1).fixed_array::<u8>().ok()?.to_vec();
        let bytes: Vec<u8> = bytes.into_iter().take_while(|b| *b != 0).collect();
        return Some(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)));
    }
    None
}

/// A host path below a shared folder's host location becomes its portal path.
pub fn map_host_path(raw: &Path, pairs: &[(PathBuf, PathBuf)]) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = pairs
        .iter()
        .filter_map(|(host, portal)| raw.strip_prefix(host).ok().map(|rel| portal.join(rel)))
        .collect();
    (found.len() == 1).then(|| found.remove(0))
}

pub fn check(raw: &str, kind: Kind, shared: &[String]) -> Result<Checked, String> {
    let given = PathBuf::from(raw);
    if !given.is_absolute() {
        return Err("Please give an absolute path".into());
    }
    check_parts(&given)?;
    let folders = canonical_folders(shared);
    let mapped = if given.exists() { None } else { map_host_path(&given, &host_pairs(&folders)) };
    let (p, mapped_from) = match mapped {
        Some(m) => (m, Some(raw.to_string())),
        None => (given, None),
    };
    let (canonical, exists) = match std::fs::symlink_metadata(&p) {
        Ok(m) => {
            if m.file_type().is_symlink() {
                return Err("Symbolic links are never opened or overwritten".into());
            }
            if !m.is_file() {
                return Err("Not a regular file".into());
            }
            if kind == Kind::Open && m.len() > MAX_OPEN_BYTES {
                return Err(format!("The file is larger than {} MB", MAX_OPEN_BYTES / 1024 / 1024));
            }
            (std::fs::canonicalize(&p).map_err(|e| io_en(&e))?, true)
        }
        Err(_) if kind == Kind::Open => return Err(format!("File not found: {raw}")),
        Err(_) => {
            let parent = p.parent().ok_or("Invalid path")?;
            let name = p.file_name().ok_or("Invalid path")?;
            let cp = std::fs::canonicalize(parent).map_err(|_| "The target folder does not exist".to_string())?;
            if !cp.is_dir() {
                return Err("The target folder does not exist".into());
            }
            (cp.join(name), false)
        }
    };
    check_parts(&canonical)?;
    let base = folders.into_iter().find(|f| canonical.starts_with(f));
    Ok(Checked { inside_shared: base.is_some(), base, path: canonical, exists, mapped_from })
}

// ---------------------------------------------------------------------------
// symlink-proof opening
// ---------------------------------------------------------------------------

const RESOLVE_NO_SYMLINKS: u64 = 0x04;
const RESOLVE_BENEATH: u64 = 0x08;
const SYS_OPENAT2: libc::c_long = 437;

#[repr(C)]
struct OpenHow {
    flags: u64,
    mode: u64,
    resolve: u64,
}

fn cstr(p: &Path) -> std::io::Result<CString> {
    CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "NUL in the path"))
}

fn open_dir(path: &Path) -> std::io::Result<OwnedFd> {
    let c = cstr(path)?;
    // SAFETY: valid C string; the returned fd is owned below.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_PATH | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: fd is a fresh, valid descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Opens `rel` below the directory `base` without following any symbolic link
/// and without leaving `base` (openat2; component-wise O_NOFOLLOW on old kernels).
pub fn open_beneath(base: &Path, rel: &Path, flags: i32) -> std::io::Result<OwnedFd> {
    let dir = open_dir(base)?;
    let c = cstr(rel)?;
    let how = OpenHow {
        flags: (flags | libc::O_CLOEXEC | libc::O_NOFOLLOW) as u64,
        mode: 0,
        resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS,
    };
    // SAFETY: valid fd, C string and struct of the size passed.
    let fd = unsafe { libc::syscall(SYS_OPENAT2, dir.as_raw_fd(), c.as_ptr(), &how as *const OpenHow, std::mem::size_of::<OpenHow>()) };
    if fd >= 0 {
        // SAFETY: fresh descriptor from the kernel.
        return Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) });
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() != Some(libc::ENOSYS) {
        return Err(err);
    }
    // fallback: walk component by component, never following a link
    let mut cur = dir;
    let parts: Vec<_> = rel.components().collect();
    for (i, comp) in parts.iter().enumerate() {
        let Component::Normal(name) = comp else {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "invalid part of the path"));
        };
        let last = i + 1 == parts.len();
        let c = cstr(Path::new(name))?;
        let f = if last { flags } else { libc::O_PATH | libc::O_DIRECTORY };
        // SAFETY: valid fd and C string.
        let fd = unsafe { libc::openat(cur.as_raw_fd(), c.as_ptr(), f | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: fresh descriptor.
        cur = unsafe { OwnedFd::from_raw_fd(fd) };
    }
    Ok(cur)
}

/// Opening never blocks on a FIFO and never makes a terminal ours.
const READ_FLAGS: i32 = libc::O_RDONLY | libc::O_NONBLOCK | libc::O_NOCTTY;

/// A file read through a checked descriptor, with mtime (µs) and size from
/// `fstat` on that same descriptor.
pub struct ReadFile {
    pub bytes: Vec<u8>,
    pub mtime_us: i64,
    pub size: i64,
}

fn stamp_of(meta: &std::fs::Metadata) -> (i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (meta.mtime() * 1_000_000 + meta.mtime_nsec() / 1000, meta.size() as i64)
}

fn read_regular(fd: OwnedFd) -> Result<ReadFile, String> {
    let mut file = File::from(fd);
    let meta = file.metadata().map_err(|e| io_en(&e))?;
    if !meta.is_file() {
        return Err("Not a regular file".into());
    }
    // a regular file: back to normal (blocking) reads
    // SAFETY: valid descriptor owned by `file`.
    unsafe {
        let fl = libc::fcntl(file.as_raw_fd(), libc::F_GETFL);
        if fl >= 0 {
            libc::fcntl(file.as_raw_fd(), libc::F_SETFL, fl & !libc::O_NONBLOCK);
        }
    }
    if meta.len() > MAX_OPEN_BYTES {
        return Err(format!("The file is larger than {} MB", MAX_OPEN_BYTES / 1024 / 1024));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.by_ref().take(MAX_OPEN_BYTES + 1).read_to_end(&mut bytes).map_err(|e| io_en(&e))?;
    if bytes.len() as u64 > MAX_OPEN_BYTES {
        return Err("The file is too large".into());
    }
    // the stamp belongs to what was read: unchanged before and after reading
    let after = file.metadata().map_err(|e| io_en(&e))?;
    let (mtime_us, size) = stamp_of(&after);
    if stamp_of(&meta) != (mtime_us, size) || size != bytes.len() as i64 {
        return Err("The file changed while it was read; please try again".into());
    }
    Ok(ReadFile { bytes, mtime_us, size })
}

/// Reads a checked file without a gap between checking and opening.
pub fn read_checked(c: &Checked) -> Result<ReadFile, String> {
    let fd = match &c.base {
        Some(base) => {
            let rel = c.path.strip_prefix(base).map_err(|_| "The path is not inside the shared folder".to_string())?;
            open_beneath(base, rel, READ_FLAGS).map_err(|e| format!("Not opened: {}", io_en(&e)))?
        }
        None => {
            let p = cstr(&c.path).map_err(|e| io_en(&e))?;
            // SAFETY: valid C string.
            let fd = unsafe { libc::open(p.as_ptr(), READ_FLAGS | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
            if fd < 0 {
                return Err(format!("Not opened: {}", io_en(&std::io::Error::last_os_error())));
            }
            // SAFETY: fresh descriptor.
            unsafe { OwnedFd::from_raw_fd(fd) }
        }
    };
    read_regular(fd)
}

/// Right before saving: the target folder (and an existing file) are reached
/// without symbolic links below the shared folder.
pub fn verify_save_target(c: &Checked) -> Result<(), String> {
    match &c.base {
        Some(base) => {
            let rel = c.path.strip_prefix(base).map_err(|_| "The path is not inside the shared folder".to_string())?;
            if let Some(parent) = rel.parent().filter(|p| !p.as_os_str().is_empty()) {
                open_beneath(base, parent, libc::O_PATH | libc::O_DIRECTORY).map_err(|e| format!("Target folder: {}", io_en(&e)))?;
            }
            if c.exists {
                let fd = open_beneath(base, rel, libc::O_PATH).map_err(|e| format!("Target file: {}", io_en(&e)))?;
                let meta = File::from(fd).metadata().map_err(|e| io_en(&e))?;
                if !meta.is_file() {
                    return Err("The target is not a regular file".into());
                }
            }
            Ok(())
        }
        None => match std::fs::symlink_metadata(&c.path) {
            Ok(m) if m.file_type().is_symlink() => Err("The target is a symbolic link".into()),
            _ => Ok(()),
        },
    }
}

/// Entries of a folder inside a shared folder (no hidden entries, no symlinks).
/// The folder is opened below the share without symbolic links, and its
/// entries are read through that descriptor (no second lookup by path).
pub fn list_directory(raw: &str, shared: &[String]) -> Result<Vec<(String, &'static str, u64)>, String> {
    let given = PathBuf::from(raw);
    if !given.is_absolute() {
        return Err("Please give an absolute path".into());
    }
    check_parts(&given)?;
    let folders = canonical_folders(shared);
    let canonical = std::fs::canonicalize(&given).map_err(|e| format!("{raw}: {}", io_en(&e)))?;
    check_parts(&canonical)?;
    let base = folders
        .iter()
        .find(|f| canonical.starts_with(f))
        .ok_or("Only folders inside shared folders can be listed")?;
    let rel = canonical.strip_prefix(base).unwrap_or(Path::new(""));
    let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NONBLOCK;
    let dir = if rel.as_os_str().is_empty() {
        let c = cstr(base).map_err(|e| io_en(&e))?;
        // SAFETY: valid C string.
        let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(format!("{raw}: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: fresh descriptor.
        unsafe { OwnedFd::from_raw_fd(fd) }
    } else {
        open_beneath(base, rel, flags).map_err(|e| format!("{raw}: {}", io_en(&e)))?
    };
    read_dir_fd(dir)
}

fn read_dir_fd(dir: OwnedFd) -> Result<Vec<(String, &'static str, u64)>, String> {
    use std::os::fd::IntoRawFd;
    let raw_fd = dir.into_raw_fd();
    // SAFETY: raw_fd is a valid directory descriptor; fdopendir takes ownership.
    let dp = unsafe { libc::fdopendir(raw_fd) };
    if dp.is_null() {
        let e = std::io::Error::last_os_error();
        // SAFETY: fdopendir failed, so the descriptor is still ours.
        unsafe { libc::close(raw_fd) };
        return Err(e.to_string());
    }
    let mut out = Vec::new();
    loop {
        // SAFETY: dp is a valid DIR*.
        let ent = unsafe { libc::readdir(dp) };
        if ent.is_null() {
            break;
        }
        // SAFETY: d_name is a NUL-terminated string inside the entry.
        let cname = unsafe { std::ffi::CStr::from_ptr((*ent).d_name.as_ptr()) };
        let name = cname.to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        // SAFETY: zeroed stat is a valid out buffer; dirfd(dp) is valid.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let r = unsafe { libc::fstatat(libc::dirfd(dp), cname.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) };
        if r != 0 {
            continue;
        }
        let kind = match st.st_mode & libc::S_IFMT {
            libc::S_IFDIR => "folder",
            libc::S_IFREG => "file",
            _ => continue, // symbolic links, devices, FIFOs, sockets
        };
        let size = if kind == "file" { st.st_size as u64 } else { 0 };
        out.push((name, kind, size));
        if out.len() >= 1000 {
            break;
        }
    }
    // SAFETY: dp is valid and closed once (also closes the descriptor).
    unsafe { libc::closedir(dp) };
    out.sort();
    Ok(out)
}

/// Issue #19: an OS error in English – MCP answers are read by programs and AI
/// assistants, never in the language of the interface (strerror would follow
/// the locale).
pub fn io_en(e: &std::io::Error) -> String {
    let what = match e.raw_os_error() {
        Some(libc::ENOENT) => "No such file or directory",
        Some(libc::EACCES) | Some(libc::EPERM) => "Permission denied",
        Some(libc::ELOOP) => "A symbolic link is in the way (not followed)",
        Some(libc::ENOTDIR) => "Not a directory",
        Some(libc::EISDIR) => "Is a directory",
        Some(libc::ENOSPC) => "No space left on device",
        Some(libc::EROFS) => "Read-only file system",
        Some(libc::EEXIST) => "File exists",
        Some(libc::EXDEV) => "The path leaves the shared folder",
        Some(libc::ENAMETOOLONG) => "File name too long",
        Some(libc::EIO) => "Input/output error",
        Some(n) => return format!("OS error {n}"),
        // an error of Kladde++ itself (its text is English in this module)
        None => return e.get_ref().map(|i| i.to_string()).unwrap_or_else(|| format!("{:?}", e.kind())),
    };
    format!("{what} (os error {})", e.raw_os_error().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy() {
        // not inside TMPDIR: cargo points it at the hidden ".tmp" folder (N4: below
        // the build folder, deleted at the end)
        let base = crate::testdir::visible_root().join(format!("kladde-policy-{}", std::process::id()));
        let shared = base.join("shared");
        let outside = base.join("outside");
        std::fs::create_dir_all(shared.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(shared.join("a.txt"), "a").unwrap();
        std::fs::write(outside.join("b.txt"), "b").unwrap();
        std::fs::write(shared.join(".secret"), "s").unwrap();
        let _ = std::os::unix::fs::symlink(outside.join("b.txt"), shared.join("link.txt"));
        let _ = std::os::unix::fs::symlink(&outside, shared.join("linkdir"));
        let folders = vec![shared.display().to_string()];
        let s = |p: &Path| p.display().to_string();

        let ok = check(&s(&shared.join("a.txt")), Kind::Open, &folders).unwrap();
        assert!(ok.inside_shared && ok.exists);
        let r = read_checked(&ok).unwrap();
        assert_eq!((r.bytes.as_slice(), r.size), (&b"a"[..], 1));
        assert!(r.mtime_us > 0);
        let out = check(&s(&outside.join("b.txt")), Kind::Open, &folders).unwrap();
        assert!(!out.inside_shared);
        assert!(check(&s(&shared.join(".secret")), Kind::Open, &folders).is_err());
        assert!(check(&s(&shared.join("link.txt")), Kind::Open, &folders).is_err());
        assert!(check(&s(&shared.join("link.txt")), Kind::Save, &folders).is_err());
        // a symlinked folder inside the share leads outside: not treated as shared
        let via = check(&s(&shared.join("linkdir/b.txt")), Kind::Open, &folders).unwrap();
        assert!(!via.inside_shared);
        assert!(check("/proc/self/status", Kind::Open, &folders).is_err());
        assert!(check("/dev/null", Kind::Open, &folders).is_err());
        assert!(check("relative.txt", Kind::Open, &folders).is_err());
        assert!(check(&format!("{}/../outside/b.txt", s(&shared)), Kind::Open, &folders).is_err());
        let new = check(&s(&shared.join("new.txt")), Kind::Save, &folders).unwrap();
        assert!(new.inside_shared && !new.exists);
        assert!(verify_save_target(&new).is_ok());
        assert!(check(&s(&shared.join("missing/x.txt")), Kind::Save, &folders).is_err());
        // openat2 refuses symlinks below the folder
        assert!(open_beneath(&shared, Path::new("link.txt"), libc::O_RDONLY).is_err());
        assert!(open_beneath(&shared, Path::new("linkdir/b.txt"), libc::O_RDONLY).is_err());
        // listing: no hidden entries, no symlinks
        let list = list_directory(&s(&shared), &folders).unwrap();
        let names: Vec<&str> = list.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(names, vec!["a.txt", "sub"]);
        assert!(list_directory(&s(&outside), &folders).is_err());
        // host path mapping onto a shared folder with the same name
        let pairs = vec![(PathBuf::from("/home/u/Projekt"), std::fs::canonicalize(&shared).unwrap())];
        let mapped = map_host_path(Path::new("/home/u/Projekt/a.txt"), &pairs);
        assert_eq!(mapped, Some(std::fs::canonicalize(&shared).unwrap().join("a.txt")));
        // only below the host folder; a folder with the same name elsewhere doesn't count
        assert_eq!(map_host_path(Path::new("/nowhere/Projekt/a.txt"), &pairs), None);
        // outside Flatpak there are no pairs at all
        if !Path::new("/.flatpak-info").exists() {
            assert!(host_pairs(&canonical_folders(&folders)).is_empty());
        }
        // a FIFO in the share is refused without blocking
        let fifo = shared.join("pipe");
        let c = cstr(&fifo).unwrap();
        // SAFETY: valid C string.
        if unsafe { libc::mkfifo(c.as_ptr(), 0o600) } == 0 {
            assert!(check(&s(&fifo), Kind::Open, &folders).is_err());
            let fake = Checked { path: fifo.clone(), base: Some(std::fs::canonicalize(&shared).unwrap()), inside_shared: true, exists: true, mapped_from: None };
            let fake = Checked { path: std::fs::canonicalize(&fifo).unwrap(), ..fake };
            assert!(read_checked(&fake).is_err());
        }
    }
}
