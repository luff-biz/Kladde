// SPDX-License-Identifier: GPL-3.0-or-later
//! "In Dateien ersetzen" without GTK windows (like Notepad++ "Replace in
//! Files", but safe):
//!
//! * `plan` only looks: every file with its matches and the text before/after
//!   (the preview); nothing is written. Skipped – and named in the summary –
//!   are binary files, files over 16 MB, links that point out of the folder,
//!   special files (FIFOs, devices …), read-only files, files that can't be read
//!   without loss or written back byte for byte in their encoding.
//! * `apply` writes only the chosen changes, each file atomically (temporary
//!   file in the same folder + rename; permissions, owner/group where the
//!   system allows, ACLs and other extended attributes kept) – a file with
//!   several hard links in place (so all its names see the change), never
//!   through a symbolic link. Encoding, BOM and every line ending stay as they were. A file that
//!   changed since the preview (size, time or SHA-256) is skipped; one that
//!   can't hold the replacement in its encoding too. Before a file is replaced
//!   its old content goes to a backup folder; `undo_last` puts it back (only if
//!   the file was not changed again since). Backups older than 14 days go.
//! * Cancelling stops between two files (planning also inside a file) – a
//!   file is always whole (old or new). The backup list gets each file's entry
//!   before the file changes (a crash leaves an undoable state).
//! * Files open in Kladde++ are planned from their tab's text; the window
//!   replaces them in the buffer (one undo step), never on disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use gtk::glib;
use serde::{Deserialize, Serialize};
use sha2::Digest;

use crate::searchcore::{self, FolderOptions, Mode, Pattern};
use crate::textio::{self, Enc, Eol};

/// Bigger files are skipped (like "In Dateien suchen").
pub const MAX_FILE: u64 = 16 * 1024 * 1024;
/// At most so many changes in one plan.
pub const MAX_CHANGES: usize = 100_000;
/// Backups older than this are deleted.
pub const KEEP_BACKUPS: Duration = Duration::from_secs(14 * 24 * 3600);
const PREVIEW_CHARS: usize = 200;

/// One replacement in a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// 0-based line and column (characters) of the match
    pub line: usize,
    pub column: usize,
    /// bytes in the decoded text
    pub start: usize,
    pub end: usize,
    pub new: String,
    /// the line before and after this one replacement (shortened)
    pub before: String,
    pub after: String,
    pub selected: bool,
}

/// What a file looked like when it was planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub mtime: Option<SystemTime>,
    pub sha256: [u8; 32],
    /// permissions (st_mode): a change since the preview skips the file
    pub mode: u32,
}

#[derive(Clone, Debug)]
pub struct FilePlan {
    pub path: PathBuf,
    /// shown: relative to the folder
    pub label: String,
    pub enc: Enc,
    pub bom: bool,
    pub eol: Eol,
    /// None: open in Kladde++ (replaced in the tab)
    pub stamp: Option<Stamp>,
    pub changes: Vec<Change>,
    pub selected: bool,
}

impl FilePlan {
    pub fn in_editor(&self) -> bool {
        self.stamp.is_none()
    }
    pub fn chosen(&self) -> usize {
        if self.selected {
            self.changes.iter().filter(|c| c.selected).count()
        } else {
            0
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub root: PathBuf,
    pub files: Vec<FilePlan>,
    /// (file, why) – shown in the summary
    pub skipped: Vec<(PathBuf, String)>,
    pub files_searched: usize,
    pub cancelled: bool,
    pub limit_reached: bool,
    /// round 22: files whose last line break the replacement takes away
    pub lose_final_eol: usize,
}

impl Plan {
    pub fn total(&self) -> usize {
        self.files.iter().map(|f| f.changes.len()).sum()
    }
}

/// What the search is, for every file.
#[derive(Clone, Debug)]
pub struct What {
    pub pattern: Pattern,
    pub mode: Mode,
    pub replacement: String,
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    sha2::Sha256::digest(bytes).into()
}

fn hex(h: &[u8; 32]) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// The replacement as it goes into a file with line ending `eol`.
fn replacement_for(what: &What, eol: Eol) -> String {
    match what.mode {
        Mode::Regex => searchcore::eol_escapes(&what.replacement, eol),
        Mode::Extended => textio::with_eol(&textio::normalize_eol(&searchcore::unescape_search(&what.replacement)), eol),
        Mode::Normal => textio::with_eol(&textio::normalize_eol(&what.replacement), eol),
    }
}

fn short(s: &str) -> String {
    if s.chars().count() <= PREVIEW_CHARS {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(PREVIEW_CHARS).collect();
        t.push('…');
        t
    }
}

/// A text for the preview: every line break (CRLF as one) as "⏎".
fn visible(s: &str) -> String {
    s.replace("\r\n", "⏎").replace(['\r', '\n', '\u{2029}'], "⏎")
}

/// Bytes shown around a match in the preview (the line may be very long).
const AROUND: usize = 300;

fn floor_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
fn ceil_boundary(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// `plan_text` that stops when `cancel` is set (third value true). Lines and
/// columns are counted incrementally (round 20: was quadratic – 129 s for
/// 40 000 matches in one file).
pub fn plan_text_c(m: &searchcore::Matcher, what: &What, text: &str, eol: Eol, max: usize, cancel: &AtomicBool) -> Result<(Vec<Change>, bool, bool), String> {
    let rep = replacement_for(what, eol);
    let (found, more, stopped) = searchcore::replacements_cancellable(m, text, &rep, what.mode == Mode::Regex, max, cancel)?;
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(found.len());
    // running state: position, line number, start of the current line
    let (mut pos, mut line, mut line_start) = (0usize, 0usize, 0usize);
    let (mut col_pos, mut col) = (0usize, 0usize);
    for (k, (s, e, new)) in found.into_iter().enumerate() {
        if k % 1024 == 1023 && cancel.load(Ordering::Relaxed) {
            return Ok((out, more, true));
        }
        // line breaks between pos and s (GTK: CRLF, CR, LF, U+2029)
        let mut i = pos;
        while i < s {
            let brk = match b[i] {
                b'\r' if b.get(i + 1) == Some(&b'\n') => 2,
                b'\r' | b'\n' => 1,
                0xE2 if b.get(i + 1) == Some(&0x80) && b.get(i + 2) == Some(&0xA9) => 3,
                _ => 0,
            };
            if brk > 0 {
                // a CRLF that the match itself starts inside: not counted twice
                if brk == 2 && i + 1 == s {
                    i += 1;
                    continue;
                }
                line += 1;
                i += brk;
                line_start = i;
            } else {
                i += 1;
            }
        }
        pos = s.max(pos);
        if col_pos < line_start {
            col_pos = line_start;
            col = 0;
        }
        col += text[col_pos..s.max(col_pos)].chars().count();
        col_pos = s.max(col_pos);
        let ls = floor_boundary(text, line_start.max(s.saturating_sub(AROUND)));
        let le_full = text[e..].find(['\n', '\r', '\u{2029}']).map(|j| e + j).unwrap_or(text.len());
        let le = ceil_boundary(text, le_full.min(e + AROUND));
        let before = short(&visible(&text[ls..le]));
        let after = short(&format!("{}{}{}", visible(&text[ls..s]), visible(&new), visible(&text[e..le])));
        out.push(Change { line, column: col, start: s, end: e, new, before, after, selected: true });
    }
    Ok((out, more, stopped))
}

/// Writable for this process? (read-only files are skipped, not forced)
fn writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: access(2) with a valid NUL-terminated path
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// Looks at every file below `root` (filters, subfolders, hidden files,
/// .gitignore like "In Dateien suchen"). `open`: text and line ending of the
/// files open in Kladde++ (canonical paths) – they are planned from there.
/// The files come sorted by their name (the same order everywhere).
pub fn plan(root: &Path, what: &What, opts: &FolderOptions, open: &HashMap<PathBuf, (String, Eol)>, cancel: &AtomicBool) -> Result<Plan, String> {
    use std::os::unix::fs::MetadataExt;
    let root_real = std::fs::canonicalize(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(!opts.hidden)
        .follow_links(false)
        .git_ignore(opts.gitignore)
        .git_exclude(opts.gitignore)
        .git_global(opts.gitignore)
        .ignore(opts.gitignore)
        .parents(opts.gitignore)
        .require_git(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .max_depth(if opts.subfolders { None } else { Some(1) });
    if !opts.filters.is_empty() {
        let mut ob = ignore::overrides::OverrideBuilder::new(root);
        for f in &opts.filters {
            ob.add(f).map_err(|e| crate::tr!("Ungültiger Filter „{f}“: {e}"))?;
        }
        builder.overrides(ob.build().map_err(|e| e.to_string())?);
    }
    let m = what.pattern.matcher();
    let mut plan = Plan { root: root.to_path_buf(), ..Default::default() };
    let mut total = 0usize;
    // a file with several names (hard links) is planned once
    let mut seen: std::collections::HashMap<(u64, u64), String> = std::collections::HashMap::new();
    for entry in builder.build() {
        if cancel.load(Ordering::Relaxed) {
            plan.cancelled = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        let Some(ft) = entry.file_type() else { continue };
        if ft.is_dir() {
            continue;
        }
        let path = entry.path().to_path_buf();
        // hidden files stay out also when a file filter matches them (the filter
        // list would otherwise override the hidden-file rule)
        if !opts.hidden && path.strip_prefix(root).is_ok_and(|rel| rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'))) {
            continue;
        }
        let label = path.strip_prefix(root).map(|p| p.display().to_string()).unwrap_or_else(|_| path.display().to_string());
        let skip = |plan: &mut Plan, why: &str| plan.skipped.push((path.clone(), why.to_string()));
        if ft.is_symlink() {
            // a link is never followed: inside the folder its target is visited itself
            match std::fs::canonicalize(&path) {
                Ok(t) if t.starts_with(&root_real) => {}
                _ => skip(&mut plan, crate::i18n::t("Verknüpfung auf eine Datei außerhalb des Ordners")),
            }
            continue;
        }
        if !ft.is_file() {
            skip(&mut plan, crate::i18n::t("keine normale Datei (FIFO, Gerät, Socket)"));
            continue;
        }
        plan.files_searched += 1;
        let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let limit = MAX_CHANGES.saturating_sub(total).max(1);
        if let Some((text, eol)) = open.get(&real) {
            match plan_text_c(&m, what, text, *eol, limit, cancel) {
                Ok((changes, more, stopped)) => {
                    plan.limit_reached |= more;
                    if !changes.is_empty() {
                        total += changes.len();
                        plan.lose_final_eol += loses_final_eol(text, &changes) as usize;
                        plan.files.push(FilePlan { path, label, enc: Enc::Utf8, bom: false, eol: *eol, stamp: None, changes, selected: true });
                    }
                    if stopped {
                        plan.cancelled = true;
                        break;
                    }
                }
                Err(e) => skip(&mut plan, &e),
            }
            continue;
        }
        // only a regular file (a FIFO put there meanwhile never blocks), at most 16 MB
        let (bytes, meta) = match crate::safeopen::read_regular(&path, MAX_FILE) {
            Ok(x) => x,
            Err(_) if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_FILE) => {
                skip(&mut plan, crate::i18n::t("größer als 16 MB"));
                continue;
            }
            Err(_) => {
                skip(&mut plan, crate::i18n::t("nicht lesbar"));
                continue;
            }
        };
        if let Some(first) = seen.get(&(meta.dev(), meta.ino())) {
            skip(&mut plan, &crate::tr!("dieselbe Datei wie „{first}“ (harte Verknüpfung) – einmal ersetzt"));
            continue;
        }
        seen.insert((meta.dev(), meta.ino()), label.clone());
        let dec = match textio::decode(&bytes, None) {
            Ok(d) => d,
            Err(_) => {
                skip(&mut plan, crate::i18n::t("Binärdatei"));
                continue;
            }
        };
        let (changes, more, stopped) = match plan_text_c(&m, what, &dec.text, dec.eol, limit, cancel) {
            Ok(x) => x,
            Err(e) => {
                skip(&mut plan, &e);
                continue;
            }
        };
        if stopped {
            plan.cancelled = true;
            break;
        }
        plan.limit_reached |= more;
        if changes.is_empty() {
            continue;
        }
        // only files that can be written back exactly as they were (apart from the change)
        if dec.lossy {
            skip(&mut plan, crate::i18n::t("nicht verlustfrei lesbar (Kodierung)"));
            continue;
        }
        if textio::encode(&dec.text, dec.enc, dec.bom).ok().as_deref() != Some(bytes.as_slice()) {
            skip(&mut plan, &crate::tr!("ließe sich in {} nicht Byte für Byte zurückschreiben", dec.enc.label()));
            continue;
        }
        if !writable(&path) {
            skip(&mut plan, crate::i18n::t("schreibgeschützt"));
            continue;
        }
        if !path.parent().is_some_and(writable) {
            skip(&mut plan, crate::i18n::t("Ordner schreibgeschützt"));
            continue;
        }
        total += changes.len();
        plan.lose_final_eol += loses_final_eol(&dec.text, &changes) as usize;
        let stamp = Stamp { size: meta.len(), mtime: meta.modified().ok(), sha256: sha256(&bytes), mode: meta.mode() };
        plan.files.push(FilePlan { path, label, enc: dec.enc, bom: dec.bom, eol: dec.eol, stamp: Some(stamp), changes, selected: true });
        if more || total >= MAX_CHANGES {
            plan.limit_reached = true;
            break;
        }
    }
    plan.files.sort_by(|a, b| a.label.cmp(&b.label));
    plan.skipped.sort();
    Ok(plan)
}

/// Round 22: whether the changes take the file's last line break away (e.g.
/// `\s+$` – the preview warns and suggests `[ \t]+$`).
pub fn loses_final_eol(text: &str, changes: &[Change]) -> bool {
    let brk = |t: &str| t.ends_with(['\n', '\r', '\u{2029}']);
    if !brk(text) || !changes.iter().any(|c| c.selected && c.end == text.len()) {
        return false;
    }
    !brk(&apply_changes(text, changes))
}

/// The text with the chosen changes (back to front).
pub fn apply_changes(text: &str, changes: &[Change]) -> String {
    let mut out = text.to_string();
    let mut chosen: Vec<&Change> = changes.iter().filter(|c| c.selected).collect();
    chosen.sort_by_key(|c| std::cmp::Reverse(c.start));
    for c in chosen {
        if c.end <= out.len() && out.is_char_boundary(c.start) && out.is_char_boundary(c.end) {
            out.replace_range(c.start..c.end, &c.new);
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub written: Vec<PathBuf>,
    pub changes: usize,
    pub skipped: Vec<(PathBuf, String)>,
    pub backup: Option<PathBuf>,
    pub cancelled: bool,
}

/// The backup folder's description (read from manifest.jsonl – or the
/// manifest.json of round 18).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub version: u32,
    pub root: String,
    /// seconds since 1970
    pub created: u64,
    pub undone: bool,
    pub files: Vec<BackupFile>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupFile {
    pub path: String,
    /// the path as bytes (names that are no UTF-8)
    pub path_bytes: Vec<u8>,
    /// file name inside the backup folder
    pub backup: String,
    /// SHA-256 of what was written (undo only when the file is still so)
    pub sha256_after: String,
    /// device and inode of the written file (0: not known – crash before)
    pub dev: u64,
    pub ino: u64,
    /// round 22: written in place (a file with several hard links); then also
    /// the new content is kept (`new_copy`) and the file's device/inode before
    /// the write – undo recognises a write cut off by Kladde++'s own end
    pub in_place: bool,
    pub new_copy: String,
    pub dev_before: u64,
    pub ino_before: u64,
}

impl BackupFile {
    fn path(&self) -> PathBuf {
        use std::os::unix::ffi::OsStrExt;
        if self.path_bytes.is_empty() {
            PathBuf::from(&self.path)
        } else {
            PathBuf::from(std::ffi::OsStr::from_bytes(&self.path_bytes))
        }
    }
}

/// One line of manifest.jsonl.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Line {
    Head { version: u32, root: String, created: u64 },
    File { n: usize, file: BackupFile },
    Done { n: usize, dev: u64, ino: u64 },
    Undone,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Appends a line to manifest.jsonl (written through before it returns).
fn append(dir: &Path, line: &Line) -> std::io::Result<()> {
    // write-path(own): the manifest of a backup folder of Kladde++
    // write-check(caller: apply, undo_last): the manifest of the backup of a replacement
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(dir.join("manifest.jsonl"))?;
    let mut s = serde_json::to_string(line).map_err(std::io::Error::other)?;
    s.push('\n');
    f.write_all(s.as_bytes())?;
    f.sync_data()
}

/// Reads a backup folder's description (jsonl, or the older manifest.json).
pub fn read_manifest(dir: &Path) -> Option<Manifest> {
    if std::fs::symlink_metadata(dir).ok()?.file_type().is_symlink() {
        return None;
    }
    if let Ok(t) = std::fs::read_to_string(dir.join("manifest.jsonl")) {
        let mut m = Manifest::default();
        let mut files: Vec<(usize, BackupFile)> = Vec::new();
        for l in t.lines() {
            match serde_json::from_str::<Line>(l) {
                Ok(Line::Head { version, root, created }) => {
                    m.version = version;
                    m.root = root;
                    m.created = created;
                }
                Ok(Line::File { n, file }) => files.push((n, file)),
                Ok(Line::Done { n, dev, ino }) => {
                    if let Some((_, f)) = files.iter_mut().find(|(k, _)| *k == n) {
                        f.dev = dev;
                        f.ino = ino;
                    }
                }
                Ok(Line::Undone) => m.undone = true,
                Err(_) => {} // a half line of a crash
            }
        }
        m.files = files.into_iter().map(|(_, f)| f).collect();
        return Some(m);
    }
    serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()
}

fn same_stamp(path: &Path, st: &Stamp) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file() && m.len() == st.size && m.modified().ok() == st.mtime)
}

fn same_mode(path: &Path, st: &Stamp) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).is_ok_and(|m| m.mode() == st.mode)
}

/// Whether process `pid` still runs.
fn alive(pid: i32) -> bool {
    // SAFETY: kill with signal 0 only checks
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}

/// Removes OUR left-over temporary files (".<name>.kladde-<pid>-<n>.tmp" of a
/// process that no longer runs) in `dir` – never other files.
pub fn clean_orphans(dir: &Path) -> usize {
    // write-check(caller: apply): our left-over temporary files in the folders of a replacement
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix('.').and_then(|r| r.strip_suffix(".tmp")) else { continue };
        let Some(i) = rest.rfind(".kladde-") else { continue };
        let tail = &rest[i + 8..];
        let Some((pid, k)) = tail.split_once('-') else { continue };
        let (Ok(pid), true) = (pid.parse::<i32>(), k.chars().all(|c| c.is_ascii_digit()) && !k.is_empty()) else { continue };
        if pid == std::process::id() as i32 || alive(pid) {
            continue;
        }
        if e.file_type().is_ok_and(|t| t.is_file()) && std::fs::remove_file(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

/// A new backup folder: sortable UTC time and a counter ("20261203T031500Z-0001").
fn new_backup_dir(root: &Path) -> std::io::Result<PathBuf> {
    // write-check(caller: apply): the backup folder of a replacement
    use std::os::unix::fs::DirBuilderExt;
    let stamp = glib::DateTime::now_utc().ok().and_then(|d| d.format("%Y%m%dT%H%M%SZ").ok()).map(|s| s.to_string()).unwrap_or_else(|| "00000000T000000Z".into());
    std::fs::create_dir_all(root)?;
    for n in 1..10_000 {
        let d = root.join(format!("{stamp}-{n:04}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&d) {
            Ok(()) => return Ok(d),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other(crate::i18n::t("kein freier Name für die Sicherung")))
}

/// Writes `new` over `path` – never through a symbolic link. Issue #32: the
/// one write path of the person's files (owner and group of another user's
/// file stay, hard links stay, a full disk leaves the file intact).
fn write_file(path: &Path, new: &[u8], still: &dyn Fn() -> bool) -> std::io::Result<bool> {
    // write-check(caller: apply, undo_last): one file of a replacement or of its undo
    use std::io::Write;
    let m = std::fs::symlink_metadata(path)?;
    if m.file_type().is_symlink() {
        return Err(std::io::Error::other(crate::i18n::t("ist eine symbolische Verknüpfung")));
    }
    textio::write_user_file(path, &mut |f| f.write_all(new), still, None, textio::UserWrite { nofollow: true, anonymous: false })
}

/// Writes the chosen changes of the files on disk (not those open in Kladde++).
/// `progress(done, total)` after every file.
pub fn apply(plan: &Plan, backup_root: &Path, cancel: &AtomicBool, progress: &dyn Fn(usize, usize)) -> Report {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let mut report = Report::default();
    // round 26: -fullReadOnly*: nothing is written (also when called directly)
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        report.skipped = plan.files.iter().map(|f| (f.path.clone(), why.to_string())).collect();
        return report;
    }
    let todo: Vec<&FilePlan> = plan.files.iter().filter(|f| !f.in_editor() && f.chosen() > 0).collect();
    let _ = clean_old(backup_root, KEEP_BACKUPS);
    if todo.is_empty() {
        return report;
    }
    // our own left-overs of an earlier run that ended badly
    let mut dirs: Vec<PathBuf> = todo.iter().filter_map(|f| f.path.parent().map(Path::to_path_buf)).collect();
    dirs.sort();
    dirs.dedup();
    for d in &dirs {
        clean_orphans(d);
    }
    let dir = match new_backup_dir(backup_root).and_then(|d| {
        append(&d, &Line::Head { version: 2, root: plan.root.display().to_string(), created: now_secs() })?;
        Ok(d)
    }) {
        Ok(d) => d,
        Err(e) => {
            for f in todo {
                report.skipped.push((f.path.clone(), crate::tr!("keine Sicherungskopie möglich ({e}) – nichts geändert")));
            }
            return report;
        }
    };
    let total = todo.len();
    let mut n = 0usize;
    for (i, f) in todo.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let st = f.stamp.as_ref().expect("files on disk have a stamp");
        let result = (|| -> Result<(), String> {
            if std::fs::symlink_metadata(&f.path).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(crate::i18n::t("ist jetzt eine symbolische Verknüpfung – übersprungen").into());
            }
            if !same_stamp(&f.path, st) {
                return Err(crate::i18n::t("seit der Vorschau geändert – übersprungen").into());
            }
            if !same_mode(&f.path, st) {
                return Err(crate::i18n::t("Rechte seit der Vorschau geändert – übersprungen").into());
            }
            let (bytes, _) = crate::safeopen::read_regular(&f.path, MAX_FILE).map_err(|e| e.to_string())?;
            if bytes.len() as u64 != st.size || sha256(&bytes) != st.sha256 {
                return Err(crate::i18n::t("seit der Vorschau geändert – übersprungen").into());
            }
            let dec = textio::decode(&bytes, Some(f.enc)).map_err(|e| e.to_string())?;
            let new_text = apply_changes(&dec.text, &f.changes);
            let new_bytes = textio::encode(&new_text, f.enc, f.bom).map_err(|e| crate::tr!("Ersetzung in {} nicht darstellbar ({e}) – übersprungen", f.enc.label()))?;
            // 1. the old content goes to the backup
            n += 1;
            let name = format!("{n:06}.bak");
            textio::atomic_write_private(&dir.join(&name), &bytes).map_err(|e| crate::tr!("Sicherungskopie: {e}"))?;
            // 2. the entry BEFORE the file changes (a crash leaves an undoable state)
            let before = std::fs::symlink_metadata(&f.path).map_err(|e| e.to_string())?;
            let in_place = before.nlink() > 1;
            let new_copy = if in_place {
                let nn = format!("{n:06}.neu");
                textio::atomic_write_private(&dir.join(&nn), &new_bytes).map_err(|e| crate::tr!("Sicherungskopie: {e}"))?;
                nn
            } else {
                String::new()
            };
            let entry = BackupFile {
                path: f.path.display().to_string(),
                path_bytes: f.path.as_os_str().as_bytes().to_vec(),
                backup: name.clone(),
                sha256_after: hex(&sha256(&new_bytes)),
                dev: 0,
                ino: 0,
                in_place,
                new_copy,
                dev_before: before.dev(),
                ino_before: before.ino(),
            };
            if let Err(e) = append(&dir, &Line::File { n, file: entry }) {
                let _ = std::fs::remove_file(dir.join(&name));
                return Err(crate::tr!("Sicherungsliste nicht geschrieben ({e}) – nichts geändert"));
            }
            // 3. written only if the file is still as in the preview (checked right before)
            let wanted = || same_stamp(&f.path, st) && same_mode(&f.path, st);
            match write_file(&f.path, &new_bytes, &wanted) {
                Ok(true) => {}
                Ok(false) => return Err(crate::i18n::t("seit der Vorschau geändert – übersprungen").into()),
                Err(e) => return Err(crate::tr!("nicht geschrieben: {e}")),
            }
            if let Ok(m) = std::fs::symlink_metadata(&f.path) {
                let _ = append(&dir, &Line::Done { n, dev: m.dev(), ino: m.ino() });
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                report.written.push(f.path.clone());
                report.changes += f.chosen();
            }
            Err(why) => report.skipped.push((f.path.clone(), why)),
        }
        progress(i + 1, total);
    }
    if report.written.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        report.backup = Some(dir);
    }
    report
}

/// The newest backup that was not undone yet.
pub fn last_backup(backup_root: &Path) -> Option<(PathBuf, Manifest)> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(backup_root)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.into_iter().rev().find_map(|d| {
        let m = read_manifest(&d)?;
        (!m.undone && !m.files.is_empty()).then_some((d, m))
    })
}

/// "Letztes Ersetzen in Dateien rückgängig machen": every file that is still
/// exactly as the replacement left it gets its old content back – never
/// through a symbolic link and never into a file that took its place.
pub fn undo_last(backup_root: &Path) -> Result<Report, String> {
    use std::os::unix::fs::MetadataExt;
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        return Err(why.into());
    }
    let (dir, m) = last_backup(backup_root).ok_or(crate::i18n::t("Es gibt kein Ersetzen in Dateien, das rückgängig gemacht werden kann."))?;
    let mut report = Report { backup: Some(dir.clone()), ..Default::default() };
    for f in &m.files {
        let path = f.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(x) => x,
            Err(e) => {
                report.skipped.push((path, crate::tr!("nicht lesbar: {e}")));
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            report.skipped.push((path, crate::i18n::t("ist jetzt eine symbolische Verknüpfung – nicht zurückgesetzt").into()));
            continue;
        }
        if f.ino != 0 && (meta.dev(), meta.ino()) != (f.dev, f.ino) {
            report.skipped.push((path, crate::i18n::t("durch eine andere Datei ersetzt – nicht zurückgesetzt").into()));
            continue;
        }
        // round 22: a write in place that was still "in Arbeit" (no "Done" line):
        // a cut-off write of Kladde++ itself is recognised and undone
        if f.ino == 0 && f.in_place && (meta.dev(), meta.ino()) == (f.dev_before, f.ino_before) {
            if let (Ok((cur, _)), Ok(old), Ok(new)) = (crate::safeopen::read_regular(&path, MAX_FILE * 2), std::fs::read(dir.join(&f.backup)), std::fs::read(dir.join(&f.new_copy))) {
                if cur == old {
                    report.written.push(path);
                    continue;
                }
                if hex(&sha256(&cur)) != f.sha256_after && cut_off_write(&cur, &old, &new) {
                    match write_file(&path, &old, &|| true) {
                        Ok(_) => report.written.push(path),
                        Err(e) => report.skipped.push((path, crate::tr!("nicht zurückgeschrieben: {e}"))),
                    }
                    continue;
                }
            }
        }
        match crate::safeopen::read_regular(&path, MAX_FILE * 2) {
            Ok((b, _)) if hex(&sha256(&b)) == f.sha256_after => match std::fs::read(dir.join(&f.backup)) {
                Ok(old) => match write_file(&path, &old, &|| true) {
                    Ok(_) => report.written.push(path),
                    Err(e) => report.skipped.push((path, crate::tr!("nicht zurückgeschrieben: {e}"))),
                },
                Err(e) => report.skipped.push((path, crate::tr!("Sicherungskopie fehlt: {e}"))),
            },
            Ok(_) => report.skipped.push((path, crate::i18n::t("seitdem geändert – nicht zurückgesetzt").into())),
            Err(e) => report.skipped.push((path, crate::tr!("nicht lesbar: {e}"))),
        }
    }
    if dir.join("manifest.jsonl").exists() {
        append(&dir, &Line::Undone).map_err(|e| e.to_string())?;
    } else {
        let mut m = m;
        m.undone = true;
        let json = serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?;
        textio::atomic_write_private(&dir.join("manifest.json"), &json).map_err(|e| e.to_string())?;
    }
    Ok(report)
}

/// Round 22: whether `cur` is what a write of `new` over `old` leaves when it
/// is cut off: the start of `new`, then (optionally) the rest of `old`.
fn cut_off_write(cur: &[u8], old: &[u8], new: &[u8]) -> bool {
    let k = cur.iter().zip(new).take_while(|(a, b)| a == b).count();
    k == cur.len() || old.get(k..).is_some_and(|rest| cur[k..] == *rest)
}

/// Deletes backups older than `age` – only Kladde++'s own backup folders (with a
/// manifest), never links or other folders.
pub fn clean_old(backup_root: &Path, age: Duration) -> usize {
    // write-check(caller: apply): backups older than KEEP_BACKUPS
    let Ok(rd) = std::fs::read_dir(backup_root) else { return 0 };
    let limit = now_secs().saturating_sub(age.as_secs());
    let mut n = 0;
    for e in rd.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let d = e.path();
        let Some(m) = read_manifest(&d) else { continue };
        if m.created < limit && std::fs::remove_dir_all(&d).is_ok() {
            n += 1;
        }
    }
    n
}

/// Where backups go: ~/.local/share/kladde/replace-backup (inside Flatpak the
/// app's own data folder).
pub fn backup_root() -> PathBuf {
    glib::user_data_dir().join("kladde").join("replace-backup")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::searchcore::{build_regex, Query};

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            // read-only folders/files of a test are made writable again first
            let _ = std::process::Command::new("chmod").args(["-R", "u+w"]).arg(&self.0).status();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tmp(name: &str) -> Tmp {
        let d = crate::testdir::root().join(format!("kladde-rif-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Tmp(d)
    }
    fn what(text: &str, rep: &str, mode: Mode) -> What {
        let q = Query { text: text.into(), mode, case_sensitive: true, whole_word: false, dot_all: false };
        What { pattern: build_regex(&q).unwrap(), mode, replacement: rep.into() }
    }
    fn opts() -> FolderOptions {
        FolderOptions { subfolders: true, hidden: false, gitignore: false, filters: vec![] }
    }
    fn run(root: &Path, w: &What, o: &FolderOptions) -> (Plan, Report) {
        let plan = plan(root, w, o, &HashMap::new(), &AtomicBool::new(false)).unwrap();
        let rep = apply(&plan, &root.join(".backup"), &AtomicBool::new(false), &|_, _| {});
        (plan, rep)
    }

    #[test]
    fn encodings_bom_and_line_endings_stay() {
        let t = tmp("enc");
        let d = &t.0;
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("alt eins\r\nalt zwei\r\n".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        std::fs::write(d.join("u16.txt"), &utf16).unwrap();
        std::fs::write(d.join("crlf.txt"), b"alt\r\nb\r\n").unwrap();
        std::fs::write(d.join("mixed.txt"), b"alt\nx\r\ny\rz alt").unwrap();
        std::fs::write(d.join("bom.txt"), b"\xEF\xBB\xBFalt \xC3\xA4\n").unwrap();
        let (sjis, _, _) = encoding_rs::SHIFT_JIS.encode("日本語のテキスト alt です\n");
        std::fs::write(d.join("sjis.txt"), &sjis).unwrap();
        let (plan, rep) = run(d, &what("alt", "neu", Mode::Normal), &opts());
        assert_eq!(plan.files.len(), 5, "{:?} skipped {:?}", plan.files.iter().map(|f| &f.label).collect::<Vec<_>>(), plan.skipped);
        assert_eq!(rep.written.len(), 5, "{:?}", rep.skipped);
        let want16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("neu eins\r\nneu zwei\r\n".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        assert_eq!(std::fs::read(d.join("u16.txt")).unwrap(), want16);
        assert_eq!(std::fs::read(d.join("crlf.txt")).unwrap(), b"neu\r\nb\r\n");
        assert_eq!(std::fs::read(d.join("mixed.txt")).unwrap(), b"neu\nx\r\ny\rz neu");
        assert_eq!(std::fs::read(d.join("bom.txt")).unwrap(), b"\xEF\xBB\xBFneu \xC3\xA4\n");
        let (want_sjis, _, _) = encoding_rs::SHIFT_JIS.encode("日本語のテキスト neu です\n");
        assert_eq!(std::fs::read(d.join("sjis.txt")).unwrap(), want_sjis.to_vec());
    }

    #[test]
    fn new_line_breaks_get_the_files_ending() {
        let t = tmp("nl");
        std::fs::write(t.0.join("a.txt"), b"x;y\r\n").unwrap();
        run(&t.0, &what(";", "\\n", Mode::Extended), &opts());
        assert_eq!(std::fs::read(t.0.join("a.txt")).unwrap(), b"x\r\ny\r\n");
        std::fs::write(t.0.join("b.txt"), b"k=v\n").unwrap();
        run(&t.0, &what("(\\w)=(\\w)", "\\2=\\1", Mode::Regex), &opts());
        assert_eq!(std::fs::read(t.0.join("b.txt")).unwrap(), b"v=k\n");
    }

    #[test]
    fn unsafe_files_are_skipped_and_named() {
        let t = tmp("skip");
        let d = &t.0;
        let outside = tmp("skip-outside");
        std::fs::write(outside.0.join("o.txt"), "alt draußen").unwrap();
        std::os::unix::fs::symlink(outside.0.join("o.txt"), d.join("link.txt")).unwrap();
        std::fs::write(d.join("bin.dat"), b"alt\0\0\x01\x02binary").unwrap();
        std::fs::write(d.join("ro.txt"), "alt").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(d.join("ro.txt"), std::fs::Permissions::from_mode(0o444)).unwrap();
        let c = std::ffi::CString::new(d.join("fifo").to_str().unwrap()).unwrap();
        // SAFETY: mkfifo on a path we own
        unsafe { libc::mkfifo(c.as_ptr(), 0o600) };
        let big = std::fs::File::create(d.join("big.txt")).unwrap();
        big.set_len(MAX_FILE + 1).unwrap();
        std::fs::write(d.join("ok.txt"), "alt").unwrap();
        let (plan, rep) = run(d, &what("alt", "neu", Mode::Normal), &opts());
        let why = |n: &str| plan.skipped.iter().find(|(p, _)| p.ends_with(n)).map(|(_, w)| w.clone()).unwrap_or_default();
        assert!(why("link.txt").contains("außerhalb"), "{:?}", plan.skipped);
        assert!(why("bin.dat").contains("Binär"), "{:?}", plan.skipped);
        assert!(why("ro.txt").contains("schreibgeschützt") || nix_root(), "{:?}", plan.skipped);
        assert!(why("fifo").contains("keine normale Datei"), "{:?}", plan.skipped);
        assert!(why("big.txt").contains("16 MB"), "{:?}", plan.skipped);
        assert_eq!(rep.written.len(), 1);
        assert_eq!(std::fs::read_to_string(d.join("ok.txt")).unwrap(), "neu");
        assert_eq!(std::fs::read_to_string(outside.0.join("o.txt")).unwrap(), "alt draußen");
        assert_eq!(std::fs::read_to_string(d.join("ro.txt")).unwrap(), "alt");
    }

    fn nix_root() -> bool {
        // SAFETY: getuid has no preconditions
        unsafe { libc::getuid() == 0 }
    }

    #[test]
    fn not_representable_and_changed_since_preview_are_skipped() {
        let t = tmp("changed");
        let d = &t.0;
        std::fs::write(d.join("latin.txt"), b"caf\xe9 alt\n").unwrap(); // Windows-1252
        std::fs::write(d.join("a.txt"), "alt 1\n").unwrap();
        std::fs::write(d.join("b.txt"), "alt 2\n").unwrap();
        let w = what("alt", "€→✓", Mode::Normal);
        let plan = plan(d, &w, &opts(), &HashMap::new(), &AtomicBool::new(false)).unwrap();
        // another program changes b.txt after the preview (same size even)
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(d.join("b.txt"), "ALT 2\n").unwrap();
        let rep = apply(&plan, &d.join(".backup"), &AtomicBool::new(false), &|_, _| {});
        let why = |n: &str| rep.skipped.iter().find(|(p, _)| p.ends_with(n)).map(|(_, w)| w.clone()).unwrap_or_default();
        assert!(why("latin.txt").contains("nicht darstellbar"), "{:?}", rep.skipped);
        assert!(why("b.txt").contains("seit der Vorschau geändert"), "{:?}", rep.skipped);
        assert_eq!(std::fs::read(d.join("latin.txt")).unwrap(), b"caf\xe9 alt\n");
        assert_eq!(std::fs::read_to_string(d.join("b.txt")).unwrap(), "ALT 2\n");
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "€→✓ 1\n");
    }

    #[test]
    fn deselected_changes_and_files_stay() {
        let t = tmp("select");
        let d = &t.0;
        std::fs::write(d.join("a.txt"), "alt alt alt").unwrap();
        std::fs::write(d.join("b.txt"), "alt").unwrap();
        let mut plan = plan(d, &what("alt", "neu", Mode::Normal), &opts(), &HashMap::new(), &AtomicBool::new(false)).unwrap();
        for f in &mut plan.files {
            if f.label == "a.txt" {
                f.changes[1].selected = false;
            } else {
                f.selected = false;
            }
        }
        apply(&plan, &d.join(".backup"), &AtomicBool::new(false), &|_, _| {});
        assert_eq!(std::fs::read_to_string(d.join("a.txt")).unwrap(), "neu alt neu");
        assert_eq!(std::fs::read_to_string(d.join("b.txt")).unwrap(), "alt");
    }

    #[test]
    fn cancel_leaves_only_whole_files_and_undo_restores() {
        let t = tmp("cancel");
        let d = &t.0;
        for i in 0..20 {
            std::fs::write(d.join(format!("f{i:02}.txt")), format!("alt {i}\n").repeat(2000)).unwrap();
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(d.join("f00.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
        let plan = plan(d, &what("alt", "neu", Mode::Normal), &opts(), &HashMap::new(), &AtomicBool::new(false)).unwrap();
        let cancel = AtomicBool::new(false);
        let backups = d.join(".backup");
        // cancelled after the 5th file
        let rep = apply(&plan, &backups, &cancel, &|done, _| {
            if done == 5 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert!(rep.cancelled);
        assert_eq!(rep.written.len(), 5);
        let mut new_files = 0;
        for i in 0..20 {
            let c = std::fs::read_to_string(d.join(format!("f{i:02}.txt"))).unwrap();
            let all_new = c == format!("neu {i}\n").repeat(2000);
            let all_old = c == format!("alt {i}\n").repeat(2000);
            assert!(all_new || all_old, "f{i:02} is half replaced");
            new_files += all_new as usize;
        }
        assert_eq!(new_files, 5);
        assert!(!std::fs::read_dir(d).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")), "temporary files left");
        assert_eq!(std::fs::metadata(d.join("f00.txt")).unwrap().permissions().mode() & 0o777, 0o640, "permissions kept");
        // undo: one of them was changed again meanwhile – that one stays
        // (round 20: whichever files were written – no dependence on their order)
        let changed = d.join(rep.written[1].file_name().unwrap());
        let restored = d.join(rep.written[0].file_name().unwrap());
        let restored_i: usize = restored.file_stem().unwrap().to_string_lossy()[1..].parse().unwrap();
        std::fs::write(&changed, "von Hand geändert").unwrap();
        let u = undo_last(&backups).unwrap();
        assert_eq!(u.written.len(), 4, "{:?}", u.skipped);
        assert!(u.skipped.iter().any(|(p, w)| p.file_name() == changed.file_name() && w.contains("seitdem geändert")));
        assert_eq!(std::fs::read_to_string(&restored).unwrap(), format!("alt {restored_i}\n").repeat(2000));
        assert_eq!(std::fs::read_to_string(&changed).unwrap(), "von Hand geändert");
        // the same backup is not undone twice
        assert!(undo_last(&backups).is_err());
    }

    #[test]
    fn old_backups_are_deleted() {
        let t = tmp("old");
        let root = t.0.join("bk");
        std::fs::create_dir_all(root.join("alt")).unwrap();
        std::fs::create_dir_all(root.join("neu")).unwrap();
        let m = |created| serde_json::to_vec(&Manifest { version: 1, created, files: vec![BackupFile::default()], ..Default::default() }).unwrap();
        std::fs::write(root.join("alt/manifest.json"), m(now_secs() - 15 * 24 * 3600)).unwrap();
        std::fs::write(root.join("neu/manifest.json"), m(now_secs() - 13 * 24 * 3600)).unwrap();
        assert_eq!(clean_old(&root, KEEP_BACKUPS), 1);
        assert!(!root.join("alt").exists() && root.join("neu").exists());
    }

    #[test]
    fn filters_with_exclusion_and_hidden_files() {
        let t = tmp("filter");
        let d = &t.0;
        std::fs::write(d.join("a.txt"), "alt").unwrap();
        std::fs::write(d.join("b.md"), "alt").unwrap();
        std::fs::write(d.join("c.min.js"), "alt").unwrap();
        std::fs::write(d.join("d.js"), "alt").unwrap();
        std::fs::write(d.join(".hidden.txt"), "alt").unwrap();
        let o = FolderOptions { filters: searchcore::parse_filters("*.txt;*.md;*.js;!*.min.js"), ..opts() };
        let p = plan(d, &what("alt", "neu", Mode::Normal), &o, &HashMap::new(), &AtomicBool::new(false)).unwrap();
        let mut names: Vec<_> = p.files.iter().map(|f| f.label.clone()).collect();
        names.sort();
        assert_eq!(names, vec!["a.txt", "b.md", "d.js"]);
        let o = FolderOptions { hidden: true, ..o };
        let p = plan(d, &what("alt", "neu", Mode::Normal), &o, &HashMap::new(), &AtomicBool::new(false)).unwrap();
        assert!(p.files.iter().any(|f| f.label == ".hidden.txt"));
    }
}
