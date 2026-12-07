// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like Notepad++'s HEX-Editor plugin): Ansicht → Hex-Ansicht.
//! A window of its own: offset | bytes | ASCII, 8, 16 or 32 bytes per row;
//! the list is virtual (a row exists only while it is visible – 100 MB stay
//! 100 MB). Typing hex digits overwrites the byte at the cursor; „Byte
//! einfügen“/„Byte löschen“; „Gehe zu Offset“ (decimal or 0x…); searching
//! for a byte sequence („de ad be ef“ or "Text").
//!
//! Two kinds: for a document, the bytes are its text in its encoding (as it
//! would be saved); „Übernehmen“ puts edited bytes back (only when they are
//! valid text in that encoding), and the cursor follows to the text. For a
//! binary file („Als Hex öffnen“ instead of lossy text), the bytes are the
//! file's own: saving writes exactly them (a round trip is byte-identical),
//! with the backup and the checks of saving.
//!
//! Round 31 (Korrekturrunde L): a window remembers the document's change
//! counter – a change of the document marks it old (a banner offers to read
//! again; „Übernehmen“ asks); one window per document or file; „Übernehmen“
//! replaces only the changed characters (100 MB: well under 200 ms) and
//! takes over a changed byte order mark; the character of a byte comes from
//! an index (checkpoints every 64 KB). Saving a file checks like saving a
//! document: changed on disk, gone, another file at its name – it asks; a
//! clear message for a write-protected file. Undo/redo of the window's own
//! changes (Strg+Z, Strg+Umschalt+Z) until „Übernehmen“/„Speichern“.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};

use crate::editor::Editor;

/// The largest binary file opened as hex.
pub const MAX_FILE: u64 = 512 * 1024 * 1024;

/// One row: "00000010  41 42 …  |AB…|".
pub fn row_text(bytes: &[u8], row: usize, width: usize) -> String {
    let start = row * width;
    let end = (start + width).min(bytes.len());
    let mut s = format!("{start:08X}  ");
    for k in 0..width {
        match bytes.get(start + k).filter(|_| start + k < end) {
            Some(b) => s.push_str(&format!("{b:02X} ")),
            None => s.push_str("   "),
        }
    }
    s.push_str(" |");
    for b in bytes.get(start..end).unwrap_or(&[]) {
        s.push(if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' });
    }
    s.push('|');
    s
}

/// The byte column under character `ch` of a row text (hex or ASCII part).
pub fn column_at(ch: usize, width: usize) -> Option<usize> {
    let hex0 = 10;
    let ascii0 = 10 + 3 * width + 2;
    if (hex0..hex0 + 3 * width).contains(&ch) {
        return Some((ch - hex0) / 3);
    }
    if (ascii0..ascii0 + width).contains(&ch) {
        return Some(ch - ascii0);
    }
    None
}

/// "1234", "0x4d2", "4D2h" → 1234.
pub fn parse_offset(s: &str) -> Option<usize> {
    let t = s.trim().replace(['_', ' '], "");
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return usize::from_str_radix(h, 16).ok();
    }
    if let Some(h) = t.strip_suffix('h').or_else(|| t.strip_suffix('H')) {
        return usize::from_str_radix(h, 16).ok();
    }
    t.parse().ok()
}

/// "de ad BE ef" → bytes; "\"Text\"" → its UTF-8 bytes. At most 4096 bytes.
pub fn parse_pattern(s: &str) -> Option<Vec<u8>> {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        let b = t[1..t.len() - 1].as_bytes().to_vec();
        return (!b.is_empty() && b.len() <= 4096).then_some(b);
    }
    let digits: String = t.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    if digits.is_empty() || digits.len() % 2 != 0 || digits.len() > 8192 {
        return None;
    }
    (0..digits.len()).step_by(2).map(|i| u8::from_str_radix(&digits[i..i + 2], 16).ok()).collect()
}

/// The next place of `pat` at or after `from` (wraps around once).
pub fn find(bytes: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    if pat.is_empty() || pat.len() > bytes.len() {
        return None;
    }
    let search = |a: usize, b: usize| -> Option<usize> {
        let mut i = a;
        while i + pat.len() <= b {
            let rel = bytes[i..b - pat.len() + 1].iter().position(|x| *x == pat[0])?;
            i += rel;
            if bytes[i..i + pat.len()] == *pat {
                return Some(i);
            }
            i += 1;
        }
        None
    };
    let from = from.min(bytes.len());
    search(from, bytes.len()).or_else(|| search(0, (from + pat.len() - 1).min(bytes.len())))
}

// ---------------------------------------------------------------------------
// the virtual list: rows made on demand
// ---------------------------------------------------------------------------

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Rows {
        pub n: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Rows {
        const NAME: &'static str = "KladdeHexRows";
        type Type = super::Rows;
        type Interfaces = (gio::ListModel,);
    }

    impl ObjectImpl for Rows {}

    impl ListModelImpl for Rows {
        fn item_type(&self) -> glib::Type {
            glib::BoxedAnyObject::static_type()
        }
        fn n_items(&self) -> u32 {
            self.n.get()
        }
        fn item(&self, position: u32) -> Option<glib::Object> {
            (position < self.n.get()).then(|| glib::BoxedAnyObject::new(position).upcast())
        }
    }
}

glib::wrapper! {
    pub struct Rows(ObjectSubclass<imp::Rows>) @implements gio::ListModel;
}

impl Rows {
    fn new(n: u32) -> Rows {
        let r: Rows = glib::Object::new();
        r.imp().n.set(n);
        r
    }
    fn changed(&self, row: u32) {
        if row < self.imp().n.get() {
            self.items_changed(row, 1, 1);
        }
    }
    /// Round 31 (11): `n` rows now; the rows around `center` show new bytes.
    /// Only those can be on screen – a change of all 1.4 million rows of
    /// 100 MB took GTK ten seconds; rows scrolled to later are made anew.
    fn changed_around(&self, center: u32, n: u32) {
        let old = self.imp().n.replace(n);
        if n > old {
            self.items_changed(old, 0, n - old);
        } else if n < old {
            self.items_changed(n, old - n, 0);
        }
        let from = center.saturating_sub(300).min(n);
        let k = (n - from).min(600);
        if k > 0 {
            self.items_changed(from, k, k);
        }
    }
}

// ---------------------------------------------------------------------------
// characters and bytes (round 31: a checkpoint index, the byte order mark)
// ---------------------------------------------------------------------------

use crate::document::Enc;

/// Bytes between two checkpoints of the character index.
const CHUNK: usize = 64 * 1024;

/// How many characters start in `bytes` (in `enc`; a character cut by the
/// end counts where it starts). Adds up over pieces (UTF-16: pieces of even
/// length). None: an encoding without a fixed rule (decoded instead).
fn count_starts(bytes: &[u8], enc: Enc) -> Option<usize> {
    match enc {
        Enc::Utf8 | Enc::Utf8Bom => {
            // 8 bytes at a time: a continuation byte is 10xxxxxx
            let mut n = 0usize;
            let mut chunks = bytes.chunks_exact(8);
            for c in &mut chunks {
                let w = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
                let hi = w & 0x8080_8080_8080_8080;
                let b6 = (w << 1) & 0x8080_8080_8080_8080;
                n += 8 - (hi & !b6).count_ones() as usize;
            }
            n += chunks.remainder().iter().filter(|b| (**b & 0xC0) != 0x80).count();
            Some(n)
        }
        Enc::Utf16Le | Enc::Utf16Be => {
            // every unit starts a character except the second half of a pair
            let hi = usize::from(matches!(enc, Enc::Utf16Le));
            let low = bytes.chunks_exact(2).filter(|u| (u[hi] & 0xFC) == 0xDC).count();
            Some(bytes.len() / 2 + bytes.len() % 2 - low)
        }
        Enc::Windows1252 | Enc::Iso8859_15 => Some(bytes.len()),
        Enc::Other(_) => None,
    }
}

/// The byte order mark of `enc` (empty for encodings without one).
fn bom_bytes(enc: Enc) -> &'static [u8] {
    match enc {
        Enc::Utf8 | Enc::Utf8Bom => &[0xEF, 0xBB, 0xBF],
        Enc::Utf16Le => &[0xFF, 0xFE],
        Enc::Utf16Be => &[0xFE, 0xFF],
        _ => &[],
    }
}

/// Characters starting in `bytes[..end]` – also for other encodings.
fn starts(bytes: &[u8], end: usize, enc: Enc) -> usize {
    let end = end.min(bytes.len());
    count_starts(&bytes[..end], enc).unwrap_or_else(|| enc.rs().decode_without_bom_handling(&bytes[..end]).0.chars().count())
}

/// The character offset of byte `at` in `bytes` (text in `enc`): the
/// character the byte belongs to. Round 31 (3): a byte order mark (UTF-8 and
/// UTF-16) is no character; a UTF-16 pair is one character.
pub(crate) fn char_of_byte(bytes: &[u8], at: usize, enc: Enc) -> usize {
    let bom = bom_bytes(enc);
    let bom_chars = usize::from(!bom.is_empty() && bytes.starts_with(bom));
    if at >= bytes.len() {
        return starts(bytes, bytes.len(), enc).saturating_sub(bom_chars);
    }
    let end = if matches!(enc, Enc::Utf16Le | Enc::Utf16Be) { (at - at % 2 + 2).min(bytes.len()) } else { at + 1 };
    starts(bytes, end, enc).saturating_sub(1 + bom_chars)
}

/// The byte offset of character `ch` of `text` in `enc` (`raw`: the
/// document holds invalid bytes – issue #29: each placeholder is ONE byte;
/// before, it counted as the three of U+EFxx).
fn byte_of_char(text: &str, ch: usize, enc: Enc, bom: bool, raw: bool) -> usize {
    let prefix: String = text.chars().take(ch).collect();
    crate::textio::encode_raw(&prefix, enc, bom, raw).map(|b| b.len()).unwrap_or(0)
}

/// The length in bytes of the UTF-8 character with lead byte `b`.
fn utf8_len(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// the window
// ---------------------------------------------------------------------------

pub enum Source {
    /// the text of a document (in its encoding)
    Doc(std::rc::Weak<crate::document::Document>),
    /// the bytes of a file
    File(PathBuf),
}

/// One step of the hex window's own undo (round 31, 2).
#[derive(Clone, Copy, Debug)]
enum Op {
    /// the byte at `at` was `old` (None: it was appended) and is `new`
    Put { at: usize, old: Option<u8>, new: u8 },
    Ins { at: usize, v: u8 },
    Del { at: usize, v: u8 },
}

pub struct Hex {
    pub bytes: RefCell<Vec<u8>>,
    pub cursor: Cell<usize>,
    pub width: Cell<usize>,
    pub modified: Cell<bool>,
    /// the first hex digit typed at the cursor (waiting for the second)
    nibble: Cell<Option<u8>>,
    pub source: Source,
    rows: Rows,
    list: gtk::ListView,
    selection: gtk::SingleSelection,
    status: gtk::Label,
    #[allow(dead_code)]
    pub window: adw::Window,
    /// round 31 (Korrekturrunde L, 1): the document's change counter the
    /// bytes belong to; it changed since (the banner offers to read again)
    gen: Cell<u64>,
    stale: Cell<bool>,
    /// Korrekturrunde M (N1): encoding, BOM and line ending the bytes were made
    /// in, and the document's format listener
    fmt: Cell<Option<(Enc, bool, crate::textio::Eol)>>,
    format_handler: Cell<Option<u64>>,
    banner: adw::Banner,
    /// "Übernehmen" itself is changing the document
    own_change: Cell<bool>,
    changed_handler: RefCell<Option<glib::SignalHandlerId>>,
    /// the changed part: the bytes before `lo` and the last `tail` bytes are as loaded
    lo: Cell<usize>,
    tail: Cell<usize>,
    /// the length as loaded
    orig_len: Cell<usize>,
    /// (11) characters starting before every CHUNK boundary of the bytes as loaded
    index: RefCell<Vec<usize>>,
    /// (2) undo and redo – until the next „Übernehmen“ / „Speichern“
    undo: RefCell<Vec<Op>>,
    redo: RefCell<Vec<Op>>,
    /// (2) a file: what it is on disk (links resolved), its identity and stamp as loaded
    file_real: RefCell<Option<PathBuf>>,
    file_id: Cell<Option<(u64, u64)>>,
    file_stamp: Cell<Option<(i64, u64)>>,
    /// (N9) a file is being written right now
    saving: Cell<bool>,
    /// Issues #2, #3: counts every change of the bytes (edit, undo, redo, reading
    /// again) – a save or an „Übernehmen“ that ran meanwhile knows its bytes are old
    edits: Cell<u64>,
    /// Issue #4: the window went (closed, „Verwerfen“) – a running job applies nothing
    gone: Cell<bool>,
    /// (N3) the hint of a file window: unsaved bytes have no emergency copy
    no_rescue: gtk::Label,
}

thread_local! {
    /// (checks) the hex windows open now
    static OPEN: RefCell<Vec<Rc<Hex>>> = const { RefCell::new(Vec::new()) };
}

/// (checks) the newest hex window.
#[allow(dead_code)]
pub fn last() -> Option<Rc<Hex>> {
    OPEN.with(|o| o.borrow().last().cloned())
}

/// What stands in the way of „Übernehmen“ / „Speichern“ (round 31).
#[derive(Debug, Clone)]
pub enum Problem {
    /// the document changed since the bytes were read
    Stale,
    /// the file changed on disk
    Changed,
    /// the file is gone
    Missing,
    /// another file stands at the name now (a link put there elsewhere)
    Swapped(String),
    /// (N9) the file itself was replaced (saved atomically by another program:
    /// a new inode under the same name)
    Replaced,
    /// (issue #4) stopped on purpose (the window was closed with „Verwerfen“) – no message
    Cancelled,
    /// (N9) the backup before saving failed (the reason)
    NoBackup(String),
    Fail(String),
}

impl Problem {
    pub fn message(&self) -> String {
        match self {
            Problem::Stale => crate::i18n::t("Das Dokument wurde inzwischen geändert – die Bytes der Hex-Ansicht sind veraltet. Nicht übernommen.").into(),
            Problem::Changed => crate::i18n::t("Die Datei wurde außerhalb geändert, seit die Hex-Ansicht sie gelesen hat. Nicht gespeichert.").into(),
            Problem::Missing => crate::i18n::t("Die Datei gibt es nicht mehr. Nicht gespeichert.").into(),
            Problem::Swapped(t) => crate::tr!("An der Stelle der Datei steht jetzt eine andere („{t}“) – eine Verknüpfung oder eine ersetzte Datei. Nicht gespeichert."),
            Problem::Replaced => crate::i18n::t("Ein anderes Programm hat die Datei inzwischen durch eine neue ersetzt (neu gespeichert). Nicht gespeichert.").into(),
            Problem::Cancelled => String::new(),
            Problem::NoBackup(e) => crate::tr!("Vor dem Speichern sollte die Datei gesichert werden, das ging nicht:\n\n{e}\n\nOhne Sicherung speichern?"),
            Problem::Fail(m) => m.clone(),
        }
    }
}

/// What a question allowed (round 31).
#[derive(Clone, Copy, Default, Debug)]
pub struct Allow {
    pub stale: bool,
    pub changed: bool,
    pub missing: bool,
    /// (N9) over a file that another program replaced
    pub replaced: bool,
    /// (N9) without the backup that failed
    pub no_backup: bool,
}

/// (mtime in µs, size) and (device, inode) of a file.
fn file_facts(p: &std::path::Path) -> Option<((i64, u64), (u64, u64))> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(p).ok()?;
    Some(((m.mtime() * 1_000_000 + m.mtime_nsec() / 1000, m.len()), (m.dev(), m.ino())))
}

impl Hex {
    fn n_rows(&self) -> u32 {
        let len = self.bytes.borrow().len();
        let w = self.width.get().max(1);
        (len.div_ceil(w).max(1)).min(u32::MAX as usize) as u32
    }

    fn update_status(&self) {
        self.no_rescue.set_visible(self.modified.get() && matches!(self.source, Source::File(_)));
        let b = self.bytes.borrow();
        let c = self.cursor.get();
        let val = b.get(c).map(|v| format!("0x{v:02X} = {v}")).unwrap_or_else(|| "–".into());
        self.status.set_label(&crate::tr!("Offset {c} (0x{c:X}) · Wert {val} · {bytes}{}", if self.modified.get() { crate::i18n::t(" · geändert") } else { "" }, bytes = crate::trn!(b.len(), "{} Byte", "{} Bytes", b.len())));
    }

    /// The bytes are the loaded ones again (after reading, „Übernehmen“, „Speichern“).
    fn loaded(&self) {
        self.lo.set(usize::MAX);
        self.tail.set(usize::MAX);
        self.orig_len.set(self.bytes.borrow().len());
        self.index.borrow_mut().clear();
        self.undo.borrow_mut().clear();
        self.redo.borrow_mut().clear();
        self.modified.set(false);
        self.stale.set(false);
        self.banner.set_revealed(false);
    }

    /// The encoding the bytes are read in (a file: none – one byte, one "character").
    fn enc(&self) -> Option<Enc> {
        match &self.source {
            Source::Doc(wd) => wd.upgrade().map(|d| d.encoding.get()),
            Source::File(_) => None,
        }
    }

    /// (11) The index of the bytes as loaded – made once, before the first change.
    fn ensure_index(&self) {
        let Some(enc) = self.enc() else { return };
        if !self.index.borrow().is_empty() || self.lo.get() != usize::MAX || count_starts(&[], enc).is_none() {
            return;
        }
        let b = self.bytes.borrow();
        let mut idx = Vec::with_capacity(b.len() / CHUNK + 2);
        let mut n = 0usize;
        idx.push(0);
        for c in b.chunks(CHUNK) {
            n += count_starts(c, enc).unwrap_or(0);
            idx.push(n);
        }
        *self.index.borrow_mut() = idx;
    }

    /// Characters starting before byte `pos` of the bytes as loaded – for a
    /// place in the unchanged beginning (`pos` ≤ lo).
    fn starts_before(&self, pos: usize, enc: Enc) -> usize {
        let idx = self.index.borrow();
        let b = self.bytes.borrow();
        match idx.get(pos / CHUNK) {
            Some(n) => n + count_starts(&b[(pos / CHUNK) * CHUNK..pos.min(b.len())], enc).unwrap_or(0),
            None => starts(&b, pos, enc),
        }
    }

    /// Characters starting before byte `pos_old` of the bytes as loaded – for
    /// a place in the unchanged end (the next checkpoint minus what lies between).
    fn starts_before_in_tail(&self, pos_old: usize, enc: Enc) -> Option<usize> {
        let idx = self.index.borrow();
        let b = self.bytes.borrow();
        let olen = self.orig_len.get();
        let k = pos_old.div_ceil(CHUNK);
        let cp = (k * CHUNK).min(olen);
        let n = *idx.get(k)?;
        let pos_new = pos_old + b.len() - olen;
        let between = cp - pos_old;
        Some(n - count_starts(&b[pos_new..pos_new + between], enc)?)
    }

    /// Notes a change at `at` (`inserted` bytes are new there).
    fn touch(&self, at: usize, inserted: usize) {
        let len = self.bytes.borrow().len();
        self.lo.set(self.lo.get().min(at));
        self.tail.set(self.tail.get().min(len.saturating_sub(at + inserted)));
    }

    /// Moves the cursor (and shows its row; a document's text cursor follows).
    pub fn set_cursor(&self, at: usize) {
        let len = self.bytes.borrow().len();
        let at = at.min(len.saturating_sub(1));
        let old = self.cursor.replace(at);
        self.nibble.set(None);
        let w = self.width.get();
        self.rows.changed((old / w) as u32);
        let row = (at / w) as u32;
        self.rows.changed(row);
        self.selection.set_selected(row);
        self.list.scroll_to(row, gtk::ListScrollFlags::NONE, None);
        self.update_status();
        if let Source::Doc(wd) = &self.source {
            if let (Some(d), false, false) = (wd.upgrade(), self.modified.get(), self.stale.get()) {
                // the character the byte belongs to (round 31: from the index)
                self.ensure_index();
                let enc = d.encoding.get();
                let chars = if self.index.borrow().is_empty() {
                    char_of_byte(&self.bytes.borrow(), at, enc)
                } else {
                    let bom = bom_bytes(enc);
                    let bom_chars = usize::from(!bom.is_empty() && self.bytes.borrow().starts_with(bom));
                    let end = if matches!(enc, Enc::Utf16Le | Enc::Utf16Be) { (at - at % 2 + 2).min(len) } else { (at + 1).min(len) };
                    self.starts_before(end, enc).saturating_sub(1 + bom_chars)
                };
                let it = d.buffer.iter_at_offset(chars as i32);
                let mut e = it;
                e.forward_char();
                d.buffer.select_range(&it, &e);
                d.active_view().scroll_to_mark(&d.buffer.get_insert(), 0.1, false, 0.0, 0.3);
            }
        }
    }

    /// Applies one change (and notes it for undo when `record`).
    fn apply(&self, op: Op, record: bool) {
        self.edits.set(self.edits.get() + 1);
        self.ensure_index();
        let at = match op {
            Op::Put { at, old, new } => {
                let mut b = self.bytes.borrow_mut();
                if old.is_none() {
                    b.push(new);
                } else if at < b.len() {
                    b[at] = new;
                }
                drop(b);
                self.touch(at, 1);
                at
            }
            Op::Ins { at, v } => {
                self.bytes.borrow_mut().insert(at, v);
                self.touch(at, 1);
                at
            }
            Op::Del { at, .. } => {
                self.bytes.borrow_mut().remove(at);
                self.touch(at, 0);
                at
            }
        };
        if record {
            self.undo.borrow_mut().push(op);
            self.redo.borrow_mut().clear();
        }
        self.modified.set(true);
        match op {
            Op::Put { old: Some(_), .. } => self.rows.changed((at / self.width.get()) as u32),
            _ => self.redraw(),
        }
        self.update_status();
    }

    /// Overwrites the byte at the cursor.
    pub fn put(&self, v: u8) {
        let c = self.cursor.get();
        let old = self.bytes.borrow().get(c).copied();
        let at = if old.is_none() { self.bytes.borrow().len() } else { c };
        self.apply(Op::Put { at, old, new: v }, true);
    }

    pub fn insert_byte(&self, v: u8) {
        let c = self.cursor.get().min(self.bytes.borrow().len());
        self.apply(Op::Ins { at: c, v }, true);
    }

    pub fn delete_byte(&self) {
        let c = self.cursor.get();
        let v = self.bytes.borrow().get(c).copied();
        if let Some(v) = v {
            self.apply(Op::Del { at: c, v }, true);
        }
    }

    /// Round 31 (2): takes back the last change of the hex window (until
    /// „Übernehmen“ / „Speichern“). False when there is none.
    pub fn undo(&self) -> bool {
        let Some(op) = self.undo.borrow_mut().pop() else { return false };
        let back = match op {
            Op::Put { at, old: Some(o), new } => Op::Put { at, old: Some(new), new: o },
            Op::Put { at, old: None, new } => Op::Del { at, v: new },
            Op::Ins { at, v } => Op::Del { at, v },
            Op::Del { at, v } => Op::Ins { at, v },
        };
        self.apply(back, false);
        self.redo.borrow_mut().push(op);
        if self.undo.borrow().is_empty() {
            // every change taken back: the bytes are the loaded ones
            self.modified.set(false);
            self.update_status();
        }
        let at = match op {
            Op::Put { at, .. } | Op::Ins { at, .. } | Op::Del { at, .. } => at,
        };
        self.set_cursor(at);
        true
    }

    /// Does again what `undo` took back.
    pub fn redo(&self) -> bool {
        let Some(op) = self.redo.borrow_mut().pop() else { return false };
        self.apply(op, false);
        self.undo.borrow_mut().push(op);
        let at = match op {
            Op::Put { at, .. } | Op::Ins { at, .. } | Op::Del { at, .. } => at,
        };
        self.set_cursor(at);
        true
    }

    pub fn set_width(&self, w: usize) {
        self.width.set(w);
        self.redraw();
        self.set_cursor(self.cursor.get());
    }

    fn redraw(&self) {
        let n = self.n_rows();
        let center = (self.cursor.get() / self.width.get().max(1)) as u32;
        self.rows.changed_around(center, n);
        self.update_status();
    }

    /// One hex digit typed: the first sets the high half, the second the low one.
    fn digit(&self, d: u8) {
        match self.nibble.take() {
            None => {
                let c = self.cursor.get();
                let low = self.bytes.borrow().get(c).map(|b| b & 0x0f).unwrap_or(0);
                self.put((d << 4) | low);
                self.nibble.set(Some(d));
            }
            Some(hi) => {
                self.put((hi << 4) | d);
                let next = self.cursor.get() + 1;
                if next < self.bytes.borrow().len() {
                    self.set_cursor(next);
                }
            }
        }
    }

    /// Searches `pat` after the cursor.
    pub fn search(&self, pat: &[u8]) -> Option<usize> {
        let at = find(&self.bytes.borrow(), pat, self.cursor.get() + 1)?;
        self.set_cursor(at);
        Some(at)
    }

    /// The document changed (text or format) – not by „Übernehmen“ itself.
    fn mark_stale(&self) {
        if !self.own_change.get() && !self.stale.get() {
            self.stale.set(true);
            self.banner.set_revealed(true);
        }
    }

    /// (N9) whether the file is being written right now.
    #[allow(dead_code)]
    pub fn is_saving(&self) -> bool {
        self.saving.get()
    }

    /// Round 31 (1): whether the document changed since the bytes were read.
    #[allow(dead_code)]
    pub fn is_stale(&self) -> bool {
        self.stale.get()
    }

    /// Round 31 (1): reads the document's (or the file's) bytes again – the
    /// hex window's own changes go.
    pub fn reload(self: &Rc<Self>, ed: &Rc<Editor>) {
        match &self.source {
            Source::Doc(wd) => {
                let Some(d) = wd.upgrade() else { return };
                match crate::textio::encode_raw(&d.text(), d.encoding.get(), d.bom.get(), d.raw_bytes.get()) {
                    Ok(b) => {
                        *self.bytes.borrow_mut() = b;
                        self.edits.set(self.edits.get() + 1);
                        self.gen.set(d.generation());
                        self.fmt.set(Some(fmt_of(&d)));
                        self.loaded();
                        self.redraw();
                        self.set_cursor(self.cursor.get());
                    }
                    Err(e) => ed.show_error(crate::i18n::t("Hex-Ansicht"), &crate::tr!("Der Text lässt sich in {} nicht als Bytes darstellen: {e:?}", d.encoding.get().label())),
                }
            }
            Source::File(p) => {
                let (p, wh, we) = (p.clone(), Rc::downgrade(self), Rc::downgrade(ed));
                glib::spawn_future_local(async move {
                    let r = read_file(p).await;
                    let (Some(h), Some(ed)) = (wh.upgrade(), we.upgrade()) else { return };
                    match r {
                        Ok((bytes, real, stamp, id)) => {
                            *h.bytes.borrow_mut() = bytes;
                            h.edits.set(h.edits.get() + 1);
                            *h.file_real.borrow_mut() = Some(real);
                            h.file_stamp.set(Some(stamp));
                            h.file_id.set(Some(id));
                            h.loaded();
                            h.redraw();
                            h.set_cursor(h.cursor.get());
                        }
                        Err(e) => ed.show_error(crate::i18n::t("Hex-Ansicht"), &e),
                    }
                });
            }
        }
    }
}

/// Reads a file for the hex window in a worker thread (round 31, 9): its
/// bytes, the file it stands for (links resolved), stamp and identity.
async fn read_file(p: PathBuf) -> Result<(Vec<u8>, PathBuf, (i64, u64), (u64, u64)), String> {
    gio::spawn_blocking(move || {
        let (bytes, _) = crate::safeopen::read_regular(&p, MAX_FILE).map_err(|e| e.to_string())?;
        let real = std::fs::canonicalize(&p).map_err(|e| e.to_string())?;
        let (stamp, id) = file_facts(&real).ok_or_else(|| crate::i18n::t("Die Datei gibt es nicht mehr.").to_string())?;
        Ok((bytes, real, stamp, id))
    })
    .await
    .unwrap_or_else(|_| Err("thread".into()))
}

fn open_window(ed: &Rc<Editor>, title: &str, bytes: Vec<u8>, source: Source) -> Rc<Hex> {
    let width = match ed.settings.borrow().hex_width {
        8 => 8,
        32 => 32,
        _ => 16,
    };
    let rows = Rows::new(bytes.len().div_ceil(width).max(1) as u32);
    let selection = gtk::SingleSelection::new(Some(rows.clone()));
    let factory = gtk::SignalListItemFactory::new();
    let list = gtk::ListView::builder().model(&selection).factory(&factory).css_classes(["monospace"]).build();
    // (issue #21: offsets, bytes and characters stay left to right in an Arabic interface)
    list.set_direction(gtk::TextDirection::Ltr);
    list.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Bytes"))]);
    let status = gtk::Label::builder().xalign(0.0).css_classes(["caption"]).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).build();
    // (N3) known to the application (its windows) and closed with the main window –
    // which asks for their unsaved bytes first (`confirm_unsaved`)
    let window = adw::Window::builder()
        .title(crate::tr!("Hex – {title}"))
        .default_width(900)
        .default_height(640)
        .transient_for(&ed.window)
        .destroy_with_parent(true)
        .application(&ed.app)
        .build();
    let banner = adw::Banner::builder()
        .title(match source {
            Source::Doc(_) => crate::i18n::t("Das Dokument wurde inzwischen geändert – diese Bytes sind veraltet."),
            Source::File(_) => crate::i18n::t("Die Datei wurde inzwischen geändert – diese Bytes sind veraltet."),
        })
        .button_label(crate::i18n::t("_Neu einlesen"))
        .revealed(false)
        .build();
    let len = bytes.len();
    // (N3) unsaved bytes of a file are not in the emergency copies of the session
    let no_rescue = gtk::Label::builder()
        .label(crate::i18n::t("Geänderte Bytes einer Datei werden nicht notfallgesichert – bei einem Absturz gehen sie verloren. Bald speichern."))
        .wrap(true)
        .xalign(0.0)
        .css_classes(["caption", "warning"])
        .margin_start(12)
        .margin_end(12)
        .visible(false)
        .build();
    let hex = Rc::new(Hex {
        bytes: RefCell::new(bytes),
        cursor: Cell::new(0),
        width: Cell::new(width),
        modified: Cell::new(false),
        nibble: Cell::new(None),
        source,
        rows,
        list: list.clone(),
        selection: selection.clone(),
        status,
        window: window.clone(),
        gen: Cell::new(0),
        stale: Cell::new(false),
        fmt: Cell::new(None),
        format_handler: Cell::new(None),
        banner: banner.clone(),
        own_change: Cell::new(false),
        changed_handler: RefCell::new(None),
        lo: Cell::new(usize::MAX),
        tail: Cell::new(usize::MAX),
        orig_len: Cell::new(len),
        index: RefCell::new(Vec::new()),
        undo: RefCell::new(Vec::new()),
        redo: RefCell::new(Vec::new()),
        file_real: RefCell::new(None),
        file_id: Cell::new(None),
        file_stamp: Cell::new(None),
        saving: Cell::new(false),
        edits: Cell::new(0),
        gone: Cell::new(false),
        no_rescue: no_rescue.clone(),
    });
    {
        let (wh, we) = (Rc::downgrade(&hex), Rc::downgrade(ed));
        banner.connect_button_clicked(move |_| {
            if let (Some(h), Some(ed)) = (wh.upgrade(), we.upgrade()) {
                h.reload(&ed);
            }
        });
    }
    let wh = Rc::downgrade(&hex);
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else { return };
        let l = gtk::Label::builder().xalign(0.0).selectable(false).build();
        // a click puts the cursor on the byte under the pointer
        let click = gtk::GestureClick::new();
        let (it, wh2) = (item.downgrade(), wh.clone());
        let l2 = l.clone();
        click.connect_pressed(move |_, _, x, y| {
            let (Some(h), Some(item)) = (wh2.upgrade(), it.upgrade()) else { return };
            let Some(row) = item.item().and_downcast::<glib::BoxedAnyObject>().map(|o| *o.borrow::<u32>()) else { return };
            let (inside, idx, _) = l2.layout().xy_to_index((x * gtk::pango::SCALE as f64) as i32, (y * gtk::pango::SCALE as f64) as i32);
            let text = l2.layout().text().to_string();
            let ch = text.get(..idx.max(0) as usize).map(|s| s.chars().count()).unwrap_or(0);
            if let (true, Some(col)) = (inside, column_at(ch, h.width.get())) {
                h.set_cursor(row as usize * h.width.get() + col);
            }
        });
        l.add_controller(click);
        item.set_child(Some(&l));
    });
    let wh = Rc::downgrade(&hex);
    factory.connect_bind(move |_, item| {
        let (Some(h), Some(item)) = (wh.upgrade(), item.downcast_ref::<gtk::ListItem>()) else { return };
        let Some(row) = item.item().and_downcast::<glib::BoxedAnyObject>().map(|o| *o.borrow::<u32>()) else { return };
        let Some(l) = item.child().and_downcast::<gtk::Label>() else { return };
        let w = h.width.get();
        let text = row_text(&h.bytes.borrow(), row as usize, w);
        let c = h.cursor.get();
        if c / w == row as usize {
            // the byte at the cursor stands out (in the hex and the ASCII part)
            let col = c % w;
            let chars: Vec<char> = text.chars().collect();
            let (h0, a0) = (10 + 3 * col, 10 + 3 * w + 2 + col);
            let mut m = String::new();
            for (i, ch) in chars.iter().enumerate() {
                let esc = glib::markup_escape_text(&ch.to_string()).to_string();
                if i == h0 || i == a0 {
                    m.push_str("<span background=\"#3584e4\" foreground=\"#ffffff\">");
                }
                m.push_str(&esc);
                if i == h0 + 1 || i == a0 {
                    m.push_str("</span>");
                }
            }
            l.set_markup(&m);
        } else {
            l.set_text(&text);
        }
    });
    // keys: hex digits, arrows, Insert/Delete; Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y)
    let keys = gtk::EventControllerKey::new();
    let wh = Rc::downgrade(&hex);
    keys.connect_key_pressed(move |_, key, _, state| {
        let Some(h) = wh.upgrade() else { return glib::Propagation::Proceed };
        if state.contains(gdk::ModifierType::CONTROL_MASK) && !state.contains(gdk::ModifierType::ALT_MASK) {
            let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
            match key.to_lower() {
                gdk::Key::z if !shift => {
                    h.undo();
                    return glib::Propagation::Stop;
                }
                gdk::Key::z | gdk::Key::y => {
                    h.redo();
                    return glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if state.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
            return glib::Propagation::Proceed;
        }
        let w = h.width.get();
        let c = h.cursor.get();
        match key {
            gdk::Key::Left => h.set_cursor(c.saturating_sub(1)),
            gdk::Key::Right => h.set_cursor(c + 1),
            gdk::Key::Up => h.set_cursor(c.saturating_sub(w)),
            gdk::Key::Down => h.set_cursor(c + w),
            gdk::Key::Page_Up => h.set_cursor(c.saturating_sub(w * 32)),
            gdk::Key::Page_Down => h.set_cursor(c + w * 32),
            gdk::Key::Home => h.set_cursor(c - c % w),
            gdk::Key::End => h.set_cursor(c - c % w + w - 1),
            gdk::Key::Insert => h.insert_byte(0),
            gdk::Key::Delete => h.delete_byte(),
            _ => match key.to_unicode().and_then(|ch| ch.to_digit(16)) {
                Some(d) => h.digit(d as u8),
                None => return glib::Propagation::Proceed,
            },
        }
        glib::Propagation::Stop
    });
    list.add_controller(keys);
    // the bar
    let header = adw::HeaderBar::new();
    let widths = gtk::DropDown::from_strings(&["8", "16", "32"]);
    widths.set_selected(match width {
        8 => 0,
        32 => 2,
        _ => 1,
    });
    widths.set_tooltip_text(Some(crate::i18n::t("Bytes je Zeile")));
    widths.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Bytes je Zeile"))]);
    {
        let (wh, we) = (Rc::downgrade(&hex), Rc::downgrade(ed));
        widths.connect_selected_notify(move |dd| {
            let w = [8, 16, 32][dd.selected().min(2) as usize];
            if let Some(h) = wh.upgrade() {
                h.set_width(w);
            }
            if let Some(ed) = we.upgrade() {
                ed.settings.borrow_mut().hex_width = w as u32;
            }
        });
    }
    header.pack_start(&widths);
    // round 31 (2): undo and redo of the hex window
    let undo_b = gtk::Button::builder().icon_name("edit-undo-symbolic").tooltip_text(crate::i18n::t("Rückgängig (Strg+Z)")).build();
    let redo_b = gtk::Button::builder().icon_name("edit-redo-symbolic").tooltip_text(crate::i18n::t("Wiederholen (Strg+Umschalt+Z)")).build();
    undo_b.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Rückgängig (Strg+Z)"))]);
    redo_b.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Wiederholen (Strg+Umschalt+Z)"))]);
    {
        let wh = Rc::downgrade(&hex);
        undo_b.connect_clicked(move |_| {
            if let Some(h) = wh.upgrade() {
                h.undo();
            }
        });
        let wh = Rc::downgrade(&hex);
        redo_b.connect_clicked(move |_| {
            if let Some(h) = wh.upgrade() {
                h.redo();
            }
        });
    }
    header.pack_start(&undo_b);
    header.pack_start(&redo_b);
    let apply = gtk::Button::builder()
        .label(match hex.source {
            Source::Doc(_) => crate::i18n::t("Übernehmen"),
            Source::File(_) => crate::i18n::t("Speichern"),
        })
        .css_classes(["suggested-action"])
        .build();
    header.pack_end(&apply);
    {
        let (wh, we) = (Rc::downgrade(&hex), Rc::downgrade(ed));
        apply.connect_clicked(move |_| {
            if let (Some(h), Some(ed)) = (wh.upgrade(), we.upgrade()) {
                commit_with(&ed, &h, Allow::default());
            }
        });
    }
    let goto = gtk::Entry::builder().placeholder_text(crate::i18n::t("Gehe zu Offset (z. B. 1024 oder 0x400)")).hexpand(true).build();
    let search = gtk::Entry::builder().placeholder_text(crate::i18n::t("Bytefolge suchen (de ad be ef oder \"Text\")")).hexpand(true).build();
    goto.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Gehe zu Offset"))]);
    search.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Bytefolge suchen"))]);
    {
        let wh = Rc::downgrade(&hex);
        goto.connect_activate(move |e| {
            if let (Some(h), Some(o)) = (wh.upgrade(), parse_offset(&e.text())) {
                h.set_cursor(o);
                h.list.grab_focus();
            }
        });
    }
    {
        let (wh, we) = (Rc::downgrade(&hex), Rc::downgrade(ed));
        search.connect_activate(move |e| {
            let (Some(h), Some(ed)) = (wh.upgrade(), we.upgrade()) else { return };
            match parse_pattern(&e.text()) {
                None => ed.toast(crate::i18n::t("Ungültige Bytefolge (Paare von Hex-Ziffern oder \"Text\")")),
                Some(p) => {
                    if h.search(&p).is_none() {
                        ed.toast(crate::i18n::t("Bytefolge nicht gefunden"));
                    }
                }
            }
        });
    }
    let ins = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text(crate::i18n::t("Byte einfügen (Einfg)")).build();
    let del = gtk::Button::builder().icon_name("list-remove-symbolic").tooltip_text(crate::i18n::t("Byte löschen (Entf)")).build();
    ins.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Byte einfügen (Einfg)"))]);
    del.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Byte löschen (Entf)"))]);
    {
        let wh = Rc::downgrade(&hex);
        ins.connect_clicked(move |_| {
            if let Some(h) = wh.upgrade() {
                h.insert_byte(0);
            }
        });
        let wh = Rc::downgrade(&hex);
        del.connect_clicked(move |_| {
            if let Some(h) = wh.upgrade() {
                h.delete_byte();
            }
        });
    }
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.set_margin_start(6);
    bar.set_margin_end(6);
    bar.set_margin_top(6);
    bar.append(&goto);
    bar.append(&search);
    bar.append(&ins);
    bar.append(&del);
    let scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    content.append(&banner);
    content.append(&hex.no_rescue);
    content.append(&bar);
    content.append(&scroll);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&content));
    tv.add_bottom_bar(&hex.status);
    window.set_content(Some(&tv));
    // closing with changes asks
    {
        let wh = Rc::downgrade(&hex);
        let we = Rc::downgrade(ed);
        window.connect_close_request(move |w| {
            let (Some(h), Some(ed)) = (wh.upgrade(), we.upgrade()) else { return glib::Propagation::Proceed };
            if !h.modified.get() || ed.screenshot_mode {
                forget(&h);
                return glib::Propagation::Proceed;
            }
            let w2 = w.clone();
            ed.choose(
                crate::i18n::t("Änderungen verwerfen?"),
                crate::i18n::t("Die geänderten Bytes wurden noch nicht übernommen oder gespeichert."),
                &[("cancel", crate::i18n::t("_Abbrechen"), None), ("discard", crate::i18n::t("_Verwerfen"), Some(adw::ResponseAppearance::Destructive))],
                move |r| {
                    if r == "discard" {
                        h.modified.set(false);
                        w2.close();
                    }
                },
            );
            glib::Propagation::Stop
        });
    }
    hex.update_status();
    OPEN.with(|o| o.borrow_mut().push(hex.clone()));
    window.present();
    list.grab_focus();
    hex
}

/// A hex window goes: it no longer follows its document.
fn forget(h: &Rc<Hex>) {
    // (issue #4) a job still running for this window applies nothing any more
    h.gone.set(true);
    if let (Some(id), Source::Doc(wd)) = (h.changed_handler.borrow_mut().take(), &h.source) {
        if let Some(d) = wd.upgrade() {
            d.buffer.disconnect(id);
        }
    }
    if let (Some(id), Source::Doc(wd)) = (h.format_handler.take(), &h.source) {
        if let Some(d) = wd.upgrade() {
            d.format.disconnect(id);
        }
    }
    OPEN.with(|o| o.borrow_mut().retain(|x| !Rc::ptr_eq(x, h)));
}

/// Ansicht → Hex-Ansicht: the current document's text as bytes in its encoding.
/// Round 31 (1): one hex window per document – a second call shows it.
pub fn open_doc(ed: &Rc<Editor>) -> Option<Rc<Hex>> {
    let d = ed.current()?;
    let there = OPEN.with(|o| o.borrow().iter().find(|h| matches!(&h.source, Source::Doc(w) if w.upgrade().is_some_and(|x| Rc::ptr_eq(&x, &d)))).cloned());
    if let Some(h) = there {
        h.window.present();
        return Some(h);
    }
    let text = d.text();
    let bytes = match crate::textio::encode_raw(&text, d.encoding.get(), d.bom.get(), d.raw_bytes.get()) {
        Ok(b) => b,
        Err(e) => {
            // (the message, not the structure)
            let e = e.to_string();
            ed.show_error(crate::i18n::t("Hex-Ansicht"), &crate::tr!("Der Text lässt sich in {} nicht als Bytes darstellen: {e:?}", d.encoding.get().label()));
            return None;
        }
    };
    let at = byte_of_char(&text, crate::selection::cursor(&d).offset() as usize, d.encoding.get(), d.bom.get(), d.raw_bytes.get());
    drop(text);
    let h = open_window(ed, &d.title(), bytes, Source::Doc(Rc::downgrade(&d)));
    h.gen.set(d.generation());
    h.fmt.set(Some(fmt_of(&d)));
    // a change of the document (typing, MCP, a command) makes these bytes old
    let wh = Rc::downgrade(&h);
    let id = d.buffer.connect_changed(move |_| {
        if let Some(h) = wh.upgrade() {
            h.mark_stale();
        }
    });
    *h.changed_handler.borrow_mut() = Some(id);
    // (N1) so does a change of encoding, BOM or line ending (menu, status bar,
    // .editorconfig, „als UTF-8 speichern“, reloading, …)
    let wh = Rc::downgrade(&h);
    h.format_handler.set(Some(d.format.connect(move || {
        if let Some(h) = wh.upgrade() {
            h.mark_stale();
        }
    })));
    h.ensure_index();
    h.set_cursor(at);
    Some(h)
}

/// A file's own bytes („Als Hex öffnen“). Round 31 (9): read in a worker
/// thread; the window comes when they are there (errors as a message). One
/// window per file.
pub fn open_path(ed: &Rc<Editor>, path: &std::path::Path) -> Result<(), String> {
    let there = OPEN.with(|o| o.borrow().iter().find(|h| matches!(&h.source, Source::File(p) if p == path)).cloned());
    if let Some(h) = there {
        h.window.present();
        return Ok(());
    }
    let (we, p) = (Rc::downgrade(ed), path.to_path_buf());
    glib::spawn_future_local(async move {
        let r = read_file(p.clone()).await;
        let Some(ed) = we.upgrade() else { return };
        match r {
            Ok((bytes, real, stamp, id)) => {
                let title = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let h = open_window(&ed, &title, bytes, Source::File(p.clone()));
                *h.file_real.borrow_mut() = Some(real);
                h.file_stamp.set(Some(stamp));
                h.file_id.set(Some(id));
            }
            Err(e) => ed.show_error(crate::i18n::t("Datei konnte nicht geöffnet werden"), &format!("{}\n\n{e}", p.display())),
        }
    });
    Ok(())
}

/// „Übernehmen“ / „Speichern“ without questions (MCP-free; checks): every
/// conflict is an error. A file is written in the background (N9); this waits
/// for it (checks only).
pub fn commit(ed: &Rc<Editor>, h: &Rc<Hex>) -> Result<String, String> {
    let out: Rc<RefCell<Option<Result<String, Problem>>>> = Rc::new(RefCell::new(None));
    let o2 = out.clone();
    commit_any(ed, h, Allow::default(), move |r| *o2.borrow_mut() = Some(r));
    let ctx = glib::MainContext::default();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(90);
    while out.borrow().is_none() && std::time::Instant::now() < until {
        ctx.iteration(true);
    }
    let r = out.borrow_mut().take();
    r.unwrap_or_else(|| Err(Problem::Fail("timeout".into()))).map_err(|p| p.message())
}

/// „Übernehmen“ of a document (at once) or „Speichern“ of a file (N9: in the
/// background, with the time limit of saving); `done` gets the result.
pub fn commit_any(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow, done: impl FnOnce(Result<String, Problem>) + 'static) {
    match &h.source {
        Source::Doc(_) => {
            // (issue #4) a job is running: this one follows when it is done
            if h.saving.get() {
                let (ed2, h2) = (ed.clone(), h.clone());
                after_job(h, move || commit_any(&ed2, &h2, allow, done));
                return;
            }
            match big_doc_commit(h, allow) {
                Some(made_in) => commit_doc_in_background(ed, h, made_in, Box::new(done)),
                None => done(try_commit(ed, h, allow)),
            }
        }
        Source::File(_) => commit_file(ed, h, allow, Box::new(done)),
    }
}

/// Issue #4: runs `f` once the running save or „Übernehmen“ of `h` is done
/// (unless the window went meanwhile).
fn after_job(h: &Rc<Hex>, f: impl FnOnce() + 'static) {
    let wh = Rc::downgrade(h);
    let mut f = Some(f);
    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        let Some(h) = wh.upgrade() else { return glib::ControlFlow::Break };
        if h.saving.get() {
            return glib::ControlFlow::Continue;
        }
        if !h.gone.get() {
            if let Some(f) = f.take() {
                f();
            }
        }
        glib::ControlFlow::Break
    });
}

/// The changed part that is still applied at once (bigger: in the background).
const AT_ONCE: usize = 1 << 20;
/// Documents up to this many characters are replaced as a whole at once.
const WHOLE_AT_ONCE: i32 = 2 << 20;

/// (10) Whether this „Übernehmen“ is a big one – changes far apart, or the whole
/// text of a big document („Trotzdem übernehmen“). Some(encoding the bytes are
/// read in) then; None: at once (also every refusal – try_commit says it).
fn big_doc_commit(h: &Rc<Hex>, allow: Allow) -> Option<Enc> {
    let Source::Doc(wd) = &h.source else { return None };
    let d = wd.upgrade()?;
    if d.edit_block().is_some() {
        return None;
    }
    let format_changed = h.fmt.get().is_some_and(|f| f != fmt_of(&d));
    let stale = h.stale.get() || d.generation() != h.gen.get() || format_changed;
    let made_in = if format_changed { h.fmt.get().map(|f| f.0).unwrap_or(d.encoding.get()) } else { d.encoding.get() };
    if stale {
        return (allow.stale && d.buffer.char_count() > WHOLE_AT_ONCE).then_some(made_in);
    }
    if h.lo.get() == usize::MAX {
        return None;
    }
    let len = h.bytes.borrow().len();
    let span = len.saturating_sub(h.tail.get().min(len)).saturating_sub(h.lo.get().min(len));
    (span > AT_ONCE).then_some(made_in)
}

/// (10) A big „Übernehmen“: the document's text is read in pieces (the window
/// stays usable), a worker thread compares it line by line with the bytes, and
/// only the lines that differ are replaced – in one step of the document's
/// undo. When the document or the bytes change meanwhile, nothing is applied.
fn commit_doc_in_background(ed: &Rc<Editor>, h: &Rc<Hex>, made_in: Enc, done: Box<dyn FnOnce(Result<String, Problem>)>) {
    let Source::Doc(wd) = &h.source else { return };
    let Some(d) = wd.upgrade() else {
        done(Err(Problem::Fail(crate::i18n::t("Das Dokument ist nicht mehr offen").to_string())));
        return;
    };
    let keep_format = h.fmt.get().is_some_and(|f| f != fmt_of(&d));
    let eol = eol_to(h, &d);
    h.saving.set(true);
    h.status.set_label(crate::i18n::t("Übernehmen wird vorbereitet …"));
    let gen0 = d.generation();
    // (issue #3) the bytes' own generation – an undo plus a new edit leaves the
    // undo list as long as before, the generation not
    let edits0 = h.edits.get();
    let bytes = h.bytes.borrow().clone();
    let (wd, wh, we) = (Rc::downgrade(&d), Rc::downgrade(h), Rc::downgrade(ed));
    glib::spawn_future_local(async move {
        let changed = || Problem::Fail(crate::i18n::t("Das Dokument oder die Bytes wurden währenddessen geändert – nicht übernommen. Bitte noch einmal.").to_string());
        let finish = |h: &Rc<Hex>, r: Result<String, Problem>, done: Box<dyn FnOnce(Result<String, Problem>)>| {
            h.saving.set(false);
            h.update_status();
            done(r);
        };
        // 1. the text in pieces
        let mut text = String::new();
        let mut at = 0i32;
        loop {
            let (Some(d), Some(_)) = (wd.upgrade(), wh.upgrade()) else { return };
            if d.generation() != gen0 {
                drop(d);
                if let Some(h) = wh.upgrade() {
                    finish(&h, Err(changed()), done);
                }
                return;
            }
            let n = d.buffer.char_count();
            if at >= n {
                break;
            }
            let e = (at + (1 << 21)).min(n);
            text.push_str(&d.buffer.text(&d.buffer.iter_at_offset(at), &d.buffer.iter_at_offset(e), true));
            at = e;
            drop(d);
            glib::timeout_future(std::time::Duration::ZERO).await;
        }
        // 2. what differs (worker thread)
        let r = gio::spawn_blocking(move || prepare_edits(&text, &bytes, made_in, eol)).await.unwrap_or_else(|_| Err(Problem::Fail("thread".into())));
        let (Some(d), Some(h), Some(ed)) = (wd.upgrade(), wh.upgrade(), we.upgrade()) else { return };
        // (issue #4) the window was closed („Verwerfen“): nothing goes into the document
        if h.gone.get() {
            h.saving.set(false);
            return done(Err(Problem::Cancelled));
        }
        let (edits, new_bom) = match r {
            Ok(x) => x,
            Err(e) => return finish(&h, Err(e), done),
        };
        if d.generation() != gen0 || h.edits.get() != edits0 || d.edit_block().is_some() {
            return finish(&h, Err(changed()), done);
        }
        // 3. only the lines that differ (from the end: the places before stay right)
        h.own_change.set(true);
        let r = d.edit(crate::macro_rec::Origin::Command, |buf| {
            for (a, b, seg) in edits.iter().rev() {
                let mut s = buf.iter_at_offset(*a as i32);
                let mut e = buf.iter_at_offset(*b as i32);
                buf.delete(&mut s, &mut e);
                buf.insert(&mut s, seg);
            }
        });
        if r.is_ok() && !keep_format && new_bom != d.bom.get() {
            // issue #63: the BOM is part of the save point
            crate::savepoint::before_property_change(&d);
            d.bom.set(new_bom);
            d.buffer.set_modified(true);
            crate::savepoint::after_property_change(&d);
        }
        h.own_change.set(false);
        if let Err(b) = r {
            return finish(&h, Err(Problem::Fail(b.de().to_string())), done);
        }
        h.gen.set(d.generation());
        h.fmt.set(Some(fmt_of(&d)));
        h.loaded();
        ed.update_status();
        finish(&h, Ok(crate::i18n::t("Bytes übernommen").to_string()), done);
    });
}

/// (10, worker thread) The edits that turn `old` into the text of `bytes`
/// (read in `enc`): (first character, end character, new text) in order, from a
/// line comparison; and whether the bytes start with a BOM.
fn prepare_edits(old: &str, bytes: &[u8], enc: Enc, eol: Option<crate::textio::Eol>) -> Result<(Vec<(usize, usize, String)>, bool), Problem> {
    let bom = bom_bytes(enc);
    let new_bom = !bom.is_empty() && bytes.starts_with(bom);
    let new = decode_part(&bytes[if new_bom { bom.len() } else { 0 }..], enc)?;
    // (issue #5) the document's line ending changed since: the bytes get it
    let new = match eol {
        Some(e) => with_eol(&new, e),
        None => new,
    };
    let diff = similar::TextDiff::configure().algorithm(similar::Algorithm::Myers).timeout(std::time::Duration::from_secs(20)).diff_lines(old, new.as_str());
    let (ol, nl) = (diff.old_slices(), diff.new_slices());
    // characters before every line of the old text
    let mut starts = Vec::with_capacity(ol.len() + 1);
    let mut n = 0usize;
    starts.push(0);
    for l in ol {
        n += l.chars().count();
        starts.push(n);
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for op in diff.ops() {
        if matches!(op, similar::DiffOp::Equal { .. }) {
            continue;
        }
        let (o, nr) = (op.old_range(), op.new_range());
        let seg: String = nl[nr].concat();
        let (a, b) = (starts[o.start], starts[o.end]);
        match edits.last_mut() {
            Some(last) if last.1 == a => {
                last.1 = b;
                last.2.push_str(&seg);
            }
            _ => edits.push((a, b, seg)),
        }
    }
    Ok((edits, new_bom))
}

/// The button: a conflict asks (read again / do it anyway / stop).
pub fn commit_with(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow) {
    commit_with_then(ed, h, allow, |_| {});
}

/// Like `commit_with`; `then(true)` once the bytes are applied or saved.
pub fn commit_with_then(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow, then: impl FnOnce(bool) + 'static) {
    let (ed2, h2) = (ed.clone(), h.clone());
    commit_any(ed, h, allow, move |r| answer_problem(&ed2, &h2, allow, r, Box::new(then)));
}

fn answer_problem(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow, r: Result<String, Problem>, then: Box<dyn FnOnce(bool)>) {
    let p = match r {
        Ok(m) => {
            ed.toast(&m);
            then(true);
            return;
        }
        Err(Problem::Fail(e)) => {
            ed.show_error(crate::i18n::t("Hex-Ansicht"), &e);
            then(false);
            return;
        }
        Err(Problem::Cancelled) => {
            then(false);
            return;
        }
        Err(p) => p,
    };
    let (heading, answers): (&str, Vec<(&str, &str, Option<adw::ResponseAppearance>)>) = match &p {
        Problem::Stale => (
            crate::i18n::t("Dokument inzwischen geändert"),
            vec![
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("reload", crate::i18n::t("_Neu einlesen"), Some(adw::ResponseAppearance::Suggested)),
                ("force", crate::i18n::t("_Trotzdem übernehmen"), Some(adw::ResponseAppearance::Destructive)),
            ],
        ),
        Problem::Changed => (
            crate::i18n::t("Datei wurde außerhalb geändert"),
            vec![
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("reload", crate::i18n::t("_Neu einlesen"), None),
                ("force", crate::i18n::t("_Überschreiben"), Some(adw::ResponseAppearance::Destructive)),
            ],
        ),
        Problem::Missing => (
            crate::i18n::t("Datei gibt es nicht mehr"),
            vec![("cancel", crate::i18n::t("_Abbrechen"), None), ("force", crate::i18n::t("Neu _anlegen"), Some(adw::ResponseAppearance::Suggested))],
        ),
        // (N9) saved anew by another program: read it again or write over it
        Problem::Replaced => (
            crate::i18n::t("Datei wurde außerhalb geändert"),
            vec![
                ("cancel", crate::i18n::t("_Abbrechen"), None),
                ("reload", crate::i18n::t("_Neu einlesen"), None),
                ("force", crate::i18n::t("_Überschreiben"), Some(adw::ResponseAppearance::Destructive)),
            ],
        ),
        Problem::NoBackup(_) => (
            crate::i18n::t("Sicherung nicht möglich"),
            vec![("cancel", crate::i18n::t("_Abbrechen"), None), ("force", crate::i18n::t("_Ohne Sicherung speichern"), Some(adw::ResponseAppearance::Destructive))],
        ),
        _ => (crate::i18n::t("Datei wurde ersetzt"), vec![("cancel", crate::i18n::t("_Abbrechen"), None), ("reload", crate::i18n::t("_Neu einlesen"), None)]),
    };
    let body = match &p {
        Problem::Stale => crate::i18n::t("Das Dokument wurde geändert, seit die Hex-Ansicht seine Bytes gelesen hat. „Neu einlesen“ holt den neuen Stand (die Änderungen hier gehen verloren); „Trotzdem übernehmen“ ersetzt den ganzen Text durch diese Bytes (die Änderungen im Dokument gehen verloren – Strg+Z im Dokument holt sie zurück).").to_string(),
        other => other.message(),
    };
    let (ed2, h2) = (ed.clone(), h.clone());
    ed.choose(heading, &body, &answers, move |r| match r.as_str() {
        "reload" => {
            h2.reload(&ed2);
            then(false);
        }
        "force" => {
            let allow = match p {
                Problem::Stale => Allow { stale: true, ..allow },
                Problem::Changed => Allow { changed: true, ..allow },
                Problem::Missing => Allow { missing: true, ..allow },
                Problem::Replaced => Allow { replaced: true, changed: true, ..allow },
                Problem::NoBackup(_) => Allow { no_backup: true, ..allow },
                _ => allow,
            };
            commit_with_then(&ed2, &h2, allow, then);
        }
        _ => then(false),
    });
}

/// What the checks of a file found before writing (in a worker thread).
enum FileCheck {
    /// write to this file (it exists or not)
    Write(PathBuf, bool),
    Problem(Problem),
}

/// (N9) „Speichern“ of a file: the checks, the backup and the writing in the
/// background, each with a time limit (like saving a document); a failed
/// backup asks („Ohne Sicherung speichern“), a file replaced by another
/// program offers „Überschreiben“.
fn commit_file(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow, done: Box<dyn FnOnce(Result<String, Problem>)>) {
    let Source::File(p) = &h.source else { return };
    if let Some(why) = crate::fileio::fs_writes_blocked() {
        done(Err(Problem::Fail(why.to_string())));
        return;
    }
    if h.lo.get() == usize::MAX && !h.modified.get() {
        done(Ok(crate::i18n::t("Keine Änderungen").to_string()));
        return;
    }
    // (issue #4) a save is running: this one follows when it is done
    if h.saving.get() {
        let (ed2, h2) = (ed.clone(), h.clone());
        after_job(h, move || commit_file(&ed2, &h2, allow, done));
        return;
    }
    h.saving.set(true);
    // (issue #2) what is written is the bytes of this generation
    let edits0 = h.edits.get();
    let p = p.clone();
    let known = h.file_real.borrow().clone().unwrap_or_else(|| p.clone());
    let (known_id, known_stamp) = (h.file_id.get(), h.file_stamp.get());
    let cfg = crate::backup::Config::from_settings(&ed.settings.borrow());
    // what is written: the bytes as they are now (typing on goes into the window, not the file)
    let bytes = h.bytes.borrow().clone();
    let (we, wh) = (Rc::downgrade(ed), Rc::downgrade(h));
    glib::spawn_future_local(async move {
        let r = write_file(p.clone(), known, known_id, known_stamp, allow, cfg, bytes).await;
        let Some(h) = wh.upgrade() else { return };
        h.saving.set(false);
        let Some(_ed) = we.upgrade() else { return };
        match r {
            Ok((real, facts)) => {
                h.file_stamp.set(facts.map(|f| f.0));
                h.file_id.set(facts.map(|f| f.1));
                *h.file_real.borrow_mut() = Some(real);
                if h.edits.get() == edits0 {
                    h.loaded();
                    h.update_status();
                    done(Ok(crate::tr!("Gespeichert: {}", p.display())));
                } else {
                    // (issue #2) typed while it was written: those bytes are not on
                    // disk yet – the window stays „geändert“, its undo stays
                    h.update_status();
                    done(Ok(crate::tr!("Gespeichert: {} – Änderungen während des Speicherns sind noch nicht gespeichert", p.display())));
                }
            }
            Err(e) => done(Err(e)),
        }
    });
}

type Facts = Option<((i64, u64), (u64, u64))>;

async fn write_file(p: PathBuf, known: PathBuf, known_id: Option<(u64, u64)>, known_stamp: Option<(i64, u64)>, allow: Allow, cfg: crate::backup::Config, bytes: Vec<u8>) -> Result<(PathBuf, Facts), Problem> {
    // write-check(caller: commit_file): saving a hex file
    use crate::fileio::blocking;
    let timeout = || Problem::Fail(crate::i18n::t("Zeitüberschreitung beim Schreiben – der Speicherort antwortet nicht").to_string());
    // where the file is now: the same file as read? (links resolved like saving)
    let p2 = p.clone();
    let check = blocking(std::time::Duration::from_secs(10), move || check_file(&p2, &known, known_id, known_stamp, allow)).await.ok_or_else(timeout)?;
    let (real, exists) = match check {
        FileCheck::Write(r, e) => (r, e),
        FileCheck::Problem(pr) => return Err(pr),
    };
    // the backup of saving first (N9: a failure asks, like saving a document)
    if exists && cfg.mode != 0 && !allow.no_backup {
        let r2 = real.clone();
        match blocking(std::time::Duration::from_secs(20), move || crate::backup::make(&cfg, &r2)).await {
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(Problem::NoBackup(e)),
            None => return Err(Problem::NoBackup(crate::i18n::t("Zeitüberschreitung beim Sichern").to_string())),
        }
    }
    // the bytes like saving a document (issue #11: the one safe write – atomic,
    // or in place for a file with hard links, never half written; permissions
    // kept), its extended attributes stay
    let r3 = real.clone();
    let xattrs = blocking(std::time::Duration::from_secs(10), move || crate::textio::read_xattrs(&r3)).await.unwrap_or_default();
    if let Err(f) = crate::fileio::write_bytes(&gio::File::for_path(&real), bytes).await {
        // (a file without write permission was said by check_file already)
        return Err(Problem::Fail(f.text(&p.display().to_string())));
    }
    let r4 = real.clone();
    let facts = blocking(std::time::Duration::from_secs(10), move || {
        crate::textio::write_xattrs(&r4, &xattrs);
        file_facts(&r4)
    })
    .await
    .flatten();
    Ok((real, facts))
}

/// The checks before writing a hex file (worker thread).
fn check_file(p: &std::path::Path, known: &std::path::Path, known_id: Option<(u64, u64)>, known_stamp: Option<(i64, u64)>, allow: Allow) -> FileCheck {
    let ro = || FileCheck::Problem(Problem::Fail(crate::tr!("„{}“ ist schreibgeschützt (keine Schreibrechte) – nicht gespeichert.", p.display())));
    match std::fs::canonicalize(p) {
        Ok(r) => {
            let facts = file_facts(&r);
            if r != known {
                return FileCheck::Problem(Problem::Swapped(r.display().to_string()));
            }
            // (N9) the same name, a new file: another program saved it anew
            if facts.map(|f| f.1) != known_id && !allow.replaced {
                return FileCheck::Problem(Problem::Replaced);
            }
            // (a file without write permission: that is said first)
            if !writable(&r) {
                return ro();
            }
            if facts.map(|f| f.0) != known_stamp && !allow.changed {
                return FileCheck::Problem(Problem::Changed);
            }
            FileCheck::Write(r, true)
        }
        Err(_) if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) => {
            // a link to nowhere: to the file it stood for (gone) – or elsewhere now
            let to = std::fs::read_link(p).map(|t| if t.is_absolute() { t } else { p.parent().map(|d| d.join(&t)).unwrap_or(t) }).unwrap_or_default();
            if to != known {
                return FileCheck::Problem(Problem::Swapped(to.display().to_string()));
            }
            if !allow.missing {
                return FileCheck::Problem(Problem::Missing);
            }
            FileCheck::Write(known.to_path_buf(), false)
        }
        Err(_) => {
            if !allow.missing {
                return FileCheck::Problem(Problem::Missing);
            }
            FileCheck::Write(known.to_path_buf(), false)
        }
    }
}

/// (N3) Hex windows with bytes not applied or saved yet – of `doc`, or all.
pub fn unsaved(doc: Option<&crate::document::Document>) -> Vec<Rc<Hex>> {
    OPEN.with(|o| {
        o.borrow()
            .iter()
            .filter(|h| h.modified.get())
            .filter(|h| match (doc, &h.source) {
                (None, _) => true,
                (Some(d), Source::Doc(w)) => w.upgrade().is_some_and(|x| std::ptr::eq(&*x, d)),
                (Some(_), Source::File(_)) => false,
            })
            .cloned()
            .collect()
    })
}

/// (N3) Before the main window or a tab closes: hex windows with unsaved bytes
/// ask like documents do – „Speichern“ (apply / save them), „Verwerfen“,
/// „Abbrechen“. `then(true)`: go on closing.
pub fn confirm_unsaved(ed: &Rc<Editor>, hexes: Vec<Rc<Hex>>, then: impl FnOnce(bool) + 'static) {
    if hexes.is_empty() {
        then(true);
        return;
    }
    let names: Vec<String> = hexes.iter().map(|h| format!("• {}", h.window.title().unwrap_or_default())).collect();
    let body = crate::tr!("Geänderte Bytes gehen sonst verloren.\n\n{}", names.join("\n"));
    let ed2 = ed.clone();
    ed.choose(
        crate::i18n::t("Änderungen der Hex-Ansicht speichern?"),
        &body,
        &[
            ("cancel", crate::i18n::t("_Abbrechen"), None),
            ("discard", crate::i18n::t("_Verwerfen"), Some(adw::ResponseAppearance::Destructive)),
            ("save", crate::i18n::t("_Speichern"), Some(adw::ResponseAppearance::Suggested)),
        ],
        move |r| match r.as_str() {
            "discard" => {
                for h in &hexes {
                    h.modified.set(false);
                    h.window.close();
                }
                then(true);
            }
            "save" => save_all(ed2, hexes, Box::new(then)),
            _ => then(false),
        },
    );
}

/// Applies / saves the hex windows one after the other (a conflict asks); stops at the first that fails.
fn save_all(ed: Rc<Editor>, mut hexes: Vec<Rc<Hex>>, then: Box<dyn FnOnce(bool)>) {
    if hexes.is_empty() {
        then(true);
        return;
    }
    let h = hexes.remove(0);
    let ed2 = ed.clone();
    commit_with_then(&ed, &h.clone(), Allow::default(), move |ok| {
        if ok {
            h.window.close();
            save_all(ed2, hexes, then);
        } else {
            then(false);
        }
    });
}

fn try_commit(ed: &Rc<Editor>, h: &Rc<Hex>, allow: Allow) -> Result<String, Problem> {
    match &h.source {
        Source::Doc(wd) => {
            let d = wd.upgrade().ok_or_else(|| Problem::Fail(crate::i18n::t("Das Dokument ist nicht mehr offen").to_string()))?;
            if let Some(b) = d.edit_block() {
                return Err(Problem::Fail(b.de().to_string()));
            }
            // (N1) the text, or encoding, BOM or line ending changed since
            let format_changed = h.fmt.get().is_some_and(|f| f != fmt_of(&d));
            let stale = h.stale.get() || d.generation() != h.gen.get() || format_changed;
            if stale && !allow.stale {
                return Err(Problem::Stale);
            }
            if !stale && h.lo.get() == usize::MAX {
                h.loaded();
                h.update_status();
                return Ok(crate::i18n::t("Keine Änderungen").to_string());
            }
            let bom_before = d.bom.get();
            let t0 = std::time::Instant::now();
            let minimal = if stale { None } else { commit_part(&d, h)? };
            if cfg!(debug_assertions) && std::env::var_os("KLADDE_DEBUG_TIMES").is_some() {
                eprintln!("kladde-debug: hex commit part {:?} in {} ms", minimal.is_some(), t0.elapsed().as_millis());
            }
            match minimal {
                Some(()) => {}
                None => commit_whole(&d, h, h.fmt.get().filter(|_| format_changed).map(|f| f.0), eol_to(h, &d))?,
            }
            h.gen.set(d.generation());
            h.fmt.set(Some(fmt_of(&d)));
            h.loaded();
            h.update_status();
            // (the status bar follows the change by itself; a changed BOM shows there)
            if bom_before != d.bom.get() {
                ed.update_status();
            }
            Ok(crate::i18n::t("Bytes übernommen").to_string())
        }
        Source::File(_) => Err(Problem::Fail("a file is saved by commit_file".into())),
    }
}

/// Whether this process may write the file (access(2) W_OK).
fn writable(p: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: access(2) with a valid NUL-terminated path
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// The text of `bytes` in `enc` – only when they are valid text without NUL.
fn decode_part(bytes: &[u8], enc: Enc) -> Result<String, Problem> {
    let text = match enc {
        Enc::Utf8 | Enc::Utf8Bom => std::str::from_utf8(bytes).ok().map(str::to_string),
        _ => enc.rs().decode_without_bom_handling_and_without_replacement(bytes).map(|c| c.into_owned()),
    };
    let text = text.ok_or_else(|| Problem::Fail(crate::tr!("Die Bytes ergeben in {} keinen gültigen Text – nicht übernommen.", enc.label())))?;
    if text.contains('\0') {
        return Err(Problem::Fail(crate::i18n::t("Die Bytes enthalten Nullbytes – als Text nicht übernommen.").to_string()));
    }
    Ok(text)
}

/// Round 31 (1, 3, 11): only the changed part goes into the document – the
/// characters between the unchanged beginning and the unchanged end; a
/// changed byte order mark changes the document's BOM. Ok(None): not
/// possible this way (an encoding without a fixed rule) – the whole text.
fn commit_part(d: &Rc<crate::document::Document>, h: &Rc<Hex>) -> Result<Option<()>, Problem> {
    let enc = d.encoding.get();
    if count_starts(&[], enc).is_none() || h.index.borrow().is_empty() {
        return Ok(None);
    }
    let text = {
        let b = h.bytes.borrow();
        let (len, olen) = (b.len(), h.orig_len.get());
        let bom = bom_bytes(enc);
        let ob = if d.bom.get() && !bom.is_empty() { bom.len() } else { 0 };
        let new_bom = !bom.is_empty() && b.starts_with(bom);
        let nb = if new_bom { bom.len() } else { 0 };
        let utf16 = matches!(enc, Enc::Utf16Le | Enc::Utf16Be);
        if utf16 && (len - nb) % 2 != 0 {
            return Err(Problem::Fail(crate::tr!("Die Bytes ergeben in {} keinen gültigen Text – nicht übernommen.", enc.label())));
        }
        let lo = h.lo.get().min(len).min(olen);
        // the start: where the text begins, or the start of the character at `lo`
        let (mut a_old, mut a_new) = if ob != nb || lo < ob.max(nb) { (ob, nb) } else { (lo, lo) };
        if a_old == a_new {
            let start = ob;
            if utf16 {
                a_old = start + (a_old - start) / 2 * 2;
                // the second half of a pair: from the first
                if a_old >= start + 2 {
                    let hi = usize::from(matches!(enc, Enc::Utf16Le));
                    if (b[a_old - 2 + hi] & 0xFC) == 0xD8 {
                        a_old -= 2;
                    }
                }
            } else if matches!(enc, Enc::Utf8 | Enc::Utf8Bom) {
                let mut q = a_old;
                while q > start && (b[q - 1] & 0xC0) == 0x80 {
                    q -= 1;
                }
                if q > start && (q - 1) + utf8_len(b[q - 1]) > a_old {
                    a_old = q - 1;
                }
            }
            a_new = a_old;
        }
        // the end: the unchanged last bytes, from the start of a character
        let mut tail = h.tail.get().min(olen - a_old).min(len - a_new);
        if utf16 {
            if (len - tail - nb) % 2 != 0 {
                tail -= 1;
            }
            let hi = usize::from(matches!(enc, Enc::Utf16Le));
            if tail >= 2 && (b[len - tail + hi] & 0xFC) == 0xDC {
                tail -= 2;
            }
        } else if matches!(enc, Enc::Utf8 | Enc::Utf8Bom) {
            while tail > 0 && (b[len - tail] & 0xC0) == 0x80 {
                tail -= 1;
            }
        }
        let (e_old, e_new) = (olen - tail, len - tail);
        let seg = decode_part(&b[a_new..e_new], enc)?;
        let bom_chars = usize::from(ob > 0);
        drop(b);
        let a_char = h.starts_before(a_old, enc).saturating_sub(bom_chars);
        let Some(b_char) = h.starts_before_in_tail(e_old, enc).map(|n| n.saturating_sub(bom_chars)) else { return Ok(None) };
        let total = d.buffer.char_count() as usize;
        if a_char > b_char || b_char > total {
            return Ok(None);
        }
        (a_char, b_char, seg, new_bom)
    };
    let (a_char, b_char, seg, new_bom) = text;
    h.own_change.set(true);
    let r = d.edit(crate::macro_rec::Origin::Command, |buf| {
        let old = buf.text(&buf.iter_at_offset(a_char as i32), &buf.iter_at_offset(b_char as i32), true);
        if old.as_str() != seg {
            let mut s = buf.iter_at_offset(a_char as i32);
            let mut e = buf.iter_at_offset(b_char as i32);
            buf.delete(&mut s, &mut e);
            buf.insert(&mut s, &seg);
        }
    });
    r.map_err(|b| {
        h.own_change.set(false);
        Problem::Fail(b.de().to_string())
    })?;
    if new_bom != d.bom.get() {
        // issue #63: the BOM is part of the save point
        crate::savepoint::before_property_change(&d);
        d.bom.set(new_bom);
        d.buffer.set_modified(true);
        crate::savepoint::after_property_change(&d);
    }
    h.own_change.set(false);
    Ok(Some(()))
}

/// The whole text from the bytes („Trotzdem übernehmen“, other encodings).
/// (N1) `made_in`: the encoding the bytes were made in when the document's
/// encoding, BOM or line ending changed since – they are read in that one and
/// the document keeps its newer encoding and BOM.
fn commit_whole(d: &Rc<crate::document::Document>, h: &Rc<Hex>, made_in: Option<Enc>, eol: Option<crate::textio::Eol>) -> Result<(), Problem> {
    let enc = made_in.unwrap_or_else(|| d.encoding.get());
    let bom = bom_bytes(enc);
    let new_bom = !bom.is_empty() && h.bytes.borrow().starts_with(bom);
    let text = {
        let b = h.bytes.borrow();
        decode_part(&b[if new_bom { bom.len() } else { 0 }..], enc)?
    };
    let text = match eol {
        Some(e) => with_eol(&text, e),
        None => text,
    };
    h.own_change.set(true);
    let r = d.edit(crate::macro_rec::Origin::Command, |b| {
        let (mut s, mut e) = b.bounds();
        b.delete(&mut s, &mut e);
        b.insert(&mut b.start_iter(), &text);
    });
    r.map_err(|b| {
        h.own_change.set(false);
        Problem::Fail(b.de().to_string())
    })?;
    if made_in.is_none() && new_bom != d.bom.get() {
        // issue #63: the BOM is part of the save point
        crate::savepoint::before_property_change(&d);
        d.bom.set(new_bom);
        d.buffer.set_modified(true);
        crate::savepoint::after_property_change(&d);
    }
    h.own_change.set(false);
    Ok(())
}

/// Issue #5: the line ending the bytes must get when they go into the document –
/// the document's line ending changed since the bytes were made (they still
/// have the old breaks); None: they are kept as they are.
fn eol_to(h: &Hex, d: &crate::document::Document) -> Option<crate::textio::Eol> {
    h.fmt.get().filter(|f| f.2 != d.eol.get()).map(|_| d.eol.get())
}

/// Every line break of `text` (LF, CRLF, CR) as `eol`.
fn with_eol(text: &str, eol: crate::textio::Eol) -> String {
    let lf = text.replace("\r\n", "\n").replace('\r', "\n");
    match eol {
        crate::textio::Eol::Lf => lf,
        e => lf.replace('\n', e.as_str()),
    }
}

/// (N1) Encoding, BOM and line ending of a document.
fn fmt_of(d: &crate::document::Document) -> (Enc, bool, crate::textio::Eol) {
    (d.encoding.get(), d.bom.get(), d.eol.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_columns_search() {
        let b: Vec<u8> = (0u8..20).chain(*b"Hallo").collect();
        assert_eq!(row_text(&b, 0, 8), "00000000  00 01 02 03 04 05 06 07  |........|");
        assert_eq!(row_text(&b, 3, 8), "00000018  6F                       |o|");
        assert_eq!(column_at(10, 8), Some(0));
        assert_eq!(column_at(10 + 3 * 7 + 1, 8), Some(7));
        assert_eq!(column_at(10 + 24 + 2 + 3, 8), Some(3));
        assert_eq!(column_at(5, 8), None);
        assert_eq!(parse_offset("0x10"), Some(16));
        assert_eq!(parse_offset("1_024"), Some(1024));
        assert_eq!(parse_offset("FFh"), Some(255));
        assert_eq!(parse_pattern("48 61 6c"), Some(b"Hal".to_vec()));
        assert_eq!(parse_pattern("\"llo\""), Some(b"llo".to_vec()));
        assert_eq!(parse_pattern("4"), None);
        assert_eq!(find(&b, b"llo", 0), Some(22));
        assert_eq!(find(&b, &[0, 1], 5), Some(0));
        assert_eq!(find(&b, b"xyz", 0), None);
        assert_eq!(char_of_byte("aä€b".as_bytes(), 6, Enc::Utf8), 3);
        assert_eq!(byte_of_char("aä€b", 3, Enc::Utf8, false, false), 6);
        // issue #29: a placeholder of an invalid byte is one byte
        assert_eq!(byte_of_char("a\u{EFFF}b", 2, Enc::Utf8, false, true), 2);
    }

    /// Issue #5: bytes made before a change of the line ending get the
    /// document's line ending when they are applied (at once and in the background)
    #[test]
    fn i5_applied_bytes_take_the_documents_line_ending() {
        use crate::textio::Eol;
        assert_eq!(with_eol("a\r\nb\rc\n", Eol::Lf), "a\nb\nc\n");
        assert_eq!(with_eol("a\r\nb\n", Eol::Cr), "a\rb\r");
        assert_eq!(with_eol("a\nb\r", Eol::CrLf), "a\r\nb\r\n");
        // the background path: old text with LF, bytes still with CRLF and one change
        let old = "eins\nzwei\ndrei\n".repeat(1000);
        let bytes = "Eins\r\nzwei\r\ndrei\r\n".to_string() + &"eins\r\nzwei\r\ndrei\r\n".repeat(999);
        let (edits, _) = prepare_edits(&old, bytes.as_bytes(), Enc::Utf8, Some(Eol::Lf)).unwrap();
        let mut t = old.clone();
        for (a, b, seg) in edits.iter().rev() {
            let (ba, bb) = (t.char_indices().nth(*a).map(|x| x.0).unwrap_or(t.len()), t.char_indices().nth(*b).map(|x| x.0).unwrap_or(t.len()));
            t.replace_range(ba..bb, seg);
        }
        assert!(!t.contains('\r') && t.starts_with("Eins\nzwei"), "{:?}", &t[..20]);
        assert_eq!(edits.len(), 1, "only the changed line");
    }

    #[test]
    fn counting_starts_fast_and_right() {
        let t = "aä€😀b".repeat(1000);
        assert_eq!(count_starts(t.as_bytes(), Enc::Utf8), Some(t.chars().count()));
        // additive over pieces of any length
        let (x, y) = t.as_bytes().split_at(4097);
        assert_eq!(count_starts(x, Enc::Utf8).unwrap() + count_starts(y, Enc::Utf8).unwrap(), t.chars().count());
        let u: Vec<u8> = t.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(count_starts(&u, Enc::Utf16Le), Some(t.chars().count()));
        let be: Vec<u8> = t.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        assert_eq!(count_starts(&be, Enc::Utf16Be), Some(t.chars().count()));
    }
}
