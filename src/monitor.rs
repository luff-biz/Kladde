// SPDX-License-Identifier: GPL-3.0-or-later
//! "Ansicht → Überwachen (tail -f)" like Notepad++: the tab becomes
//! read-only and follows its file – a growing file gets only its new part
//! appended, a shorter, replaced or rewritten one is loaded again; the view
//! stays at the end. The file monitor triggers a check, and a 1-second poll
//! catches files whose monitor reports nothing (portal, network shares).
//!
//! Safety (round 14): new bytes are only appended when the file is still the
//! same file (device and inode – a replacement by rename is a new file) AND
//! its last 4 KiB that are already shown are unchanged; otherwise it is loaded
//! again. The remembered state of the file (`Document::stamp`) always matches
//! exactly what the tab shows – bytes held back (half a character, a CR whose
//! LF may follow) make it differ, so saving after "Überwachen aus" warns like
//! for any file changed by someone else.

use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use crate::document::{Document, Enc, Notice, Stamp};
use crate::editor::Editor;
use crate::tools::{self, TailAction};

/// How many of the last shown bytes are compared before appending.
const TAIL_CHECK: usize = 4096;
/// Most new bytes read in one look (round 19); the rest comes with the next looks.
const STEP: u64 = 16 * 1024 * 1024;
/// A monitored file may grow up to the limit of opening without a question.
const TOTAL: u64 = crate::safeopen::ASK_BYTES;

fn too_big(size: u64) -> String {
    crate::tr!("Die Datei ist größer als {} MB geworden ({} MB) – Überwachen beendet.", TOTAL / 1024 / 1024, size / 1024 / 1024)
}

/// What monitoring knows about the file beyond `tail_known`.
#[derive(Default)]
pub struct TailState {
    /// device and inode of the file that is shown
    pub id: Option<(u64, u64)>,
    /// its change time (st_ctime, ns): a rewrite with the same size and a set-back
    /// mtime still changes it
    pub ctime: Option<i64>,
    /// the last (up to 4 KiB) bytes that are shown
    pub last: Vec<u8>,
    /// file size at the last look while bytes were held back (a lone CR at the
    /// end is shown when the next look finds the file unchanged)
    pub held_at: Option<u64>,
    /// the notice about NUL bytes / lossy text was shown
    pub warned: bool,
}

/// Whether new bytes can simply be appended in this encoding (no state
/// across reads): UTF-8 and the single-byte encodings.
fn appendable(enc: Enc) -> bool {
    match enc {
        Enc::Utf8 | Enc::Utf8Bom | Enc::Windows1252 | Enc::Iso8859_15 => true,
        Enc::Utf16Le | Enc::Utf16Be => false,
        Enc::Other(c) => c.encoding().is_single_byte(),
    }
}

/// Switches monitoring of the document on or off.
pub fn toggle(ed: &Rc<Editor>, d: &Rc<Document>) {
    if d.monitoring.get() {
        stop(ed, d);
        ed.toast(crate::i18n::t("Überwachung beendet"));
        return;
    }
    let Some(path) = d.path() else {
        ed.toast(crate::i18n::t("Überwachen geht nur mit einer gespeicherten lokalen Datei"));
        return;
    };
    // issue #62: following the file replaces or extends the text – not while a
    // job or a big undo changes it block by block
    if d.replacing.get() {
        ed.toast(crate::document::EditBlock::Replacing.de());
        return;
    }
    if d.is_modified() {
        ed.show_error(crate::i18n::t("Erst speichern"), crate::i18n::t("Das Dokument hat ungespeicherte Änderungen. Beim Überwachen wird die Datei neu geladen – bitte erst speichern oder die Änderungen verwerfen."));
        return;
    }
    for v in d.views() {
        crate::multicursor::clear(&v);
    }
    d.monitoring.set(true);
    *d.tail.borrow_mut() = TailState::default();
    d.sync_editable();
    ed.update_tab(d);
    ed.update_action_states();
    load_all(ed, d, path);
    let (w, wd) = (Rc::downgrade(ed), Rc::downgrade(d));
    let id = glib::timeout_add_local(Duration::from_secs(1), move || {
        let (Some(ed), Some(d)) = (w.upgrade(), wd.upgrade()) else { return glib::ControlFlow::Break };
        if !d.monitoring.get() || ed.doc_by_id(d.id).is_none() {
            d.tail_timer.borrow_mut().take();
            return glib::ControlFlow::Break;
        }
        check(&ed, &d);
        glib::ControlFlow::Continue
    });
    if let Some(old) = d.tail_timer.borrow_mut().replace(id) {
        crate::multicursor::remove_source(old);
    }
    ed.toast(crate::i18n::t("Überwachen: der Tab ist schreibgeschützt und folgt der Datei"));
}

/// Ends monitoring. The stamp already describes exactly what the tab shows.
pub fn stop(ed: &Rc<Editor>, d: &Rc<Document>) {
    d.monitoring.set(false);
    if let Some(id) = d.tail_timer.borrow_mut().take() {
        crate::multicursor::remove_source(id);
    }
    d.sync_editable();
    ed.update_tab(d);
    ed.update_action_states();
    // the file may differ from the tab (held-back bytes, changes since the last look)
    ed.check_disk(d);
}

/// What one look at the file found (in a worker thread).
enum Look {
    /// unchanged (size and identity)
    Same,
    /// replaced, shortened, rewritten: load everything again
    Reload,
    /// new bytes after `from`
    Grown { bytes: Vec<u8>, size: u64, mtime_us: i64, id: (u64, u64), ctime: i64 },
    /// not readable right now (tried again on the next look)
    Failed,
    /// monitoring must stop (round 19): no regular file any more, or too big
    Stop(String),
}

/// All bytes of the file with its state (fstat on the open file: what was read).
struct Full {
    bytes: Vec<u8>,
    mtime_us: i64,
    id: (u64, u64),
    ctime: i64,
}

fn ctime_ns(m: &std::fs::Metadata) -> i64 {
    m.ctime() * 1_000_000_000 + m.ctime_nsec()
}

fn mtime_us(m: &std::fs::Metadata) -> i64 {
    m.mtime() * 1_000_000 + m.mtime_nsec() / 1000
}

/// Everything of the file – only a regular file (a FIFO that took its place
/// never blocks) and only up to the limit (round 19: no read of any size).
fn read_all(path: &std::path::Path) -> std::io::Result<Full> {
    let (mut f, m) = crate::safeopen::open_regular(path)?;
    if m.len() > TOTAL {
        return Err(std::io::Error::other(too_big(m.len())));
    }
    let mut bytes = Vec::new();
    // exactly the size of this look (a writer appending meanwhile comes next time)
    (&mut f).take(m.len()).read_to_end(&mut bytes)?;
    Ok(Full { bytes, mtime_us: mtime_us(&m), id: (m.dev(), m.ino()), ctime: ctime_ns(&m) })
}

/// The decision of one look (pure parts in `tools::tail_action`).
fn look(path: &std::path::Path, known: u64, last: &[u8], id: Option<(u64, u64)>, ctime: Option<i64>, stamp_mtime: Option<i64>) -> Look {
    let run = || -> std::io::Result<Look> {
        let (mut f, m) = match crate::safeopen::open_regular(path) {
            Ok(x) => x,
            Err(e) if e.kind() == std::io::ErrorKind::Other => return Ok(Look::Stop(crate::tr!("{e} – Überwachen beendet."))),
            Err(e) => return Err(e),
        };
        if m.len() > TOTAL {
            return Ok(Look::Stop(too_big(m.len())));
        }
        let now_id = (m.dev(), m.ino());
        if id.is_some_and(|old| old != now_id) {
            return Ok(Look::Reload); // replaced (rename): another file
        }
        let size = m.len();
        // mtime OR ctime changed: written again (ctime can't be set back)
        let rewritten = stamp_mtime.is_some_and(|t| t != mtime_us(&m)) || ctime.is_some_and(|c| c != ctime_ns(&m));
        match tools::tail_action(known, size, rewritten && size == known) {
            TailAction::Reload => return Ok(Look::Reload),
            TailAction::Nothing if !rewritten => return Ok(Look::Same),
            _ => {}
        }
        // the bytes already shown must still be there (shortened + rewritten bigger
        // in place keeps the inode, but not the content)
        let k = last.len().min(known as usize) as u64;
        if k > 0 {
            f.seek(SeekFrom::Start(known - k))?;
            let mut buf = vec![0u8; k as usize];
            if f.read_exact(&mut buf).is_err() || buf != last[last.len() - k as usize..] {
                return Ok(Look::Reload);
            }
        }
        if size <= known {
            return Ok(Look::Same);
        }
        f.seek(SeekFrom::Start(known))?;
        // at most STEP per look: the rest comes with the next looks
        let take = (size - known).min(STEP);
        let mut bytes = Vec::new();
        (&mut f).take(take).read_to_end(&mut bytes)?;
        let size = known + bytes.len() as u64;
        Ok(Look::Grown { bytes, size, mtime_us: mtime_us(&m), id: now_id, ctime: ctime_ns(&m) })
    };
    run().unwrap_or(Look::Failed)
}

fn in_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(T) + 'static) {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(f());
    });
    glib::spawn_future_local(async move {
        if let Ok(r) = rx.recv().await {
            then(r);
        }
    });
}

fn scroll_to_end(d: &Document) {
    let end = d.buffer.end_iter();
    d.buffer.place_cursor(&end);
    for v in d.views() {
        let mark = d.buffer.get_insert();
        v.scroll_to_mark(&mark, 0.0, false, 0.0, 1.0);
    }
}

/// Remembers what is shown now: `known` bytes of a file with `id`, `mtime_us`.
fn remember(d: &Document, shown: &[u8], known: u64, mtime_us: i64, id: (u64, u64), ctime: i64, append: bool) {
    let mut t = d.tail.borrow_mut();
    if append {
        t.last.extend_from_slice(shown);
    } else {
        t.last = shown.to_vec();
    }
    if t.last.len() > TAIL_CHECK {
        let cut = t.last.len() - TAIL_CHECK;
        t.last.drain(..cut);
    }
    t.id = Some(id);
    t.ctime = Some(ctime);
    d.tail_known.set(known);
    // exactly the shown state: a file bigger than that "differs" (saving warns)
    d.stamp.set(Some(Stamp { mtime_us, size: known as i64 }));
}

/// How many new bytes to show: an incomplete character or a CR at the end
/// wait – unless the file didn't change since the last look (then the CR is
/// the real end of the file).
fn shown_len(d: &Document, bytes: &[u8], size: u64, utf8: bool) -> usize {
    let n = tools::complete_prefix(bytes, utf8);
    let mut t = d.tail.borrow_mut();
    if n < bytes.len() {
        if t.held_at == Some(size) && !(utf8 && bytes.last().is_some_and(|b| *b >= 0x80)) {
            t.held_at = None;
            return bytes.len();
        }
        t.held_at = Some(size);
    } else {
        t.held_at = None;
    }
    n
}

/// Decodes new bytes; NUL bytes become U+FFFD (shown, never blocking).
/// Returns the text with its own line breaks, and whether something was lost.
fn decode_part(bytes: &[u8], enc: Enc) -> (String, bool) {
    let rs = enc.split().0.rs();
    let mut out = String::new();
    let mut lossy = false;
    for (i, part) in bytes.split(|b| *b == 0).enumerate() {
        if i > 0 {
            out.push('\u{FFFD}');
            lossy = true;
        }
        let (t, l) = rs.decode_without_bom_handling(part);
        lossy |= l;
        out.push_str(&t);
    }
    (out, lossy)
}

/// Loads the whole file again (start, rotation, replacement, rewrite).
fn load_all(ed: &Rc<Editor>, d: &Rc<Document>, path: std::path::PathBuf) {
    if d.tail_busy.replace(true) {
        return;
    }
    let (w, wd) = (Rc::downgrade(ed), Rc::downgrade(d));
    in_thread(
        move || read_all(&path),
        move |r| {
            let (Some(ed), Some(d)) = (w.upgrade(), wd.upgrade()) else { return };
            d.tail_busy.set(false);
            if !d.monitoring.get() || d.replacing.get() {
                return;
            }
            let full = match r {
                Ok(f) => f,
                // no regular file any more, or too big: monitoring ends (round 19)
                Err(e) if e.kind() == std::io::ErrorKind::Other => {
                    stop(&ed, &d);
                    ed.show_error(crate::i18n::t("Überwachen beendet"), &format!("{}\n\n{e}", d.location()));
                    return;
                }
                Err(e) => {
                    ed.toast(&crate::tr!("Überwachen: Datei nicht lesbar ({e})"));
                    return;
                }
            };
            let enc = d.encoding.get();
            let size = full.bytes.len() as u64;
            let n = if appendable(enc) { shown_len(&d, &full.bytes, size, enc.split().0 == Enc::Utf8) } else { full.bytes.len() };
            match crate::textio::decode(&full.bytes[..n], Some(enc)) {
                Ok(dec) => {
                    let _ = d.apply_decoded(&dec, false);
                    d.sync_editable();
                    scroll_to_end(&d);
                    ed.update_status();
                }
                Err(_) => {
                    // NUL bytes: shown as U+FFFD, the tab keeps following the file
                    let (text, _) = decode_part(&full.bytes[..n], enc);
                    let eol = crate::textio::EolCounts::of(&text).dominant();
                    // the text with its own line endings
                    d.set_initial_text(&text);
                    d.eol.set(eol);
                    mark_lossy(&d);
                    d.sync_editable();
                    scroll_to_end(&d);
                }
            }
            remember(&d, &full.bytes[..n], n as u64, full.mtime_us, full.id, full.ctime, false);
        },
    );
}

/// Something could not be shown as it is (NUL, undecodable bytes): saving asks first.
fn mark_lossy(d: &Document) {
    d.lossy.set(true);
    let mut t = d.tail.borrow_mut();
    if !t.warned {
        t.warned = true;
        d.show_notice(Notice::Lossy, crate::i18n::t("Die überwachte Datei enthält Nullbytes oder nicht lesbare Zeichen (angezeigt als �). Speichern würde die Datei verändern – erst nach Rückfrage."));
    }
}

/// One look at the file: append what is new, or load it again.
pub fn check(ed: &Rc<Editor>, d: &Rc<Document>) {
    // (issue #62: while a job runs on the text, the next look after it takes the news)
    if d.tail_busy.get() || !d.monitoring.get() || d.replacing.get() {
        return;
    }
    let Some(path) = d.path() else { return };
    let known = d.tail_known.get();
    let (last, id, ctime) = {
        let t = d.tail.borrow();
        (t.last.clone(), t.id, t.ctime)
    };
    let stamp_mtime = d.stamp.get().map(|s| s.mtime_us);
    let (w, wd) = (Rc::downgrade(ed), Rc::downgrade(d));
    d.tail_busy.set(true);
    let p2 = path.clone();
    in_thread(
        move || look(&p2, known, &last, id, ctime, stamp_mtime),
        move |l| {
            let (Some(ed), Some(d)) = (w.upgrade(), wd.upgrade()) else { return };
            d.tail_busy.set(false);
            if !d.monitoring.get() || d.replacing.get() {
                return;
            }
            match l {
                Look::Failed => {}
                Look::Stop(why) => {
                    stop(&ed, &d);
                    ed.show_error(crate::i18n::t("Überwachen beendet"), &format!("{}\n\n{why}", d.location()));
                }
                // (a CR held back at the very end comes as `Grown` on the next look)
                Look::Same => {}
                Look::Reload => load_all(&ed, &d, path),
                Look::Grown { .. } if !appendable(d.encoding.get()) => load_all(&ed, &d, path),
                Look::Grown { bytes, size, mtime_us, id, ctime } => append(&ed, &d, known, &bytes, size, mtime_us, id, ctime),
            }
        },
    );
}

/// Appends new bytes (no undo step); their line endings and losses are kept.
#[allow(clippy::too_many_arguments)]
fn append(ed: &Rc<Editor>, d: &Rc<Document>, from: u64, bytes: &[u8], size: u64, mtime_us: i64, id: (u64, u64), ctime: i64) {
    let enc = d.encoding.get();
    let n = shown_len(d, bytes, size, enc.split().0 == Enc::Utf8);
    if n == 0 {
        return;
    }
    let (text, lossy) = decode_part(&bytes[..n], enc);
    // exactly as in the file: its line endings stay (a CR that came a moment
    // before its LF joins it to one "\r\n" line break in the text)
    d.append_irreversibly(&text);
    if lossy {
        mark_lossy(d);
    }
    remember(d, &bytes[..n], from + n as u64, mtime_us, id, ctime, true);
    scroll_to_end(d);
    ed.update_status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = crate::testdir::root().join(format!("kladde-mon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(Duration::from_secs(secs)).ok()
    }

    /// Round 19 (0b): a FIFO put in place of the file never blocks, and is no
    /// file to follow.
    #[test]
    fn fifo_in_place_of_the_file_does_not_block() {
        let d = tmp("fifo");
        let p = d.join("log.txt");
        let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
        // SAFETY: mkfifo on a path we own
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let p2 = p.clone();
        let r = within(3, move || read_all(&p2).is_err());
        assert_eq!(r, Some(true), "reading everything of a FIFO blocked or succeeded");
        let p3 = p.clone();
        let l = within(3, move || matches!(look(&p3, 0, &[], None, None, None), Look::Stop(_)));
        assert_eq!(l, Some(true), "a look at a FIFO blocked or was not a stop");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Round 19 (0b): at most 16 MB per look; over the total limit monitoring stops.
    #[test]
    fn growth_is_read_in_limited_steps_and_has_a_total_limit() {
        let d = tmp("grow");
        let p = d.join("log.txt");
        std::fs::write(&p, vec![b'x'; 20 * 1024 * 1024]).unwrap();
        match look(&p, 0, &[], None, None, None) {
            Look::Grown { bytes, size, .. } => {
                assert_eq!(bytes.len() as u64, STEP);
                assert_eq!(size, STEP, "the next look goes on from there");
            }
            _ => panic!("not grown"),
        }
        let big = d.join("big.txt");
        let f = std::fs::File::create(&big).unwrap();
        f.set_len(crate::safeopen::ASK_BYTES + 1).unwrap();
        assert!(matches!(look(&big, 0, &[], None, None, None), Look::Stop(_)));
        assert!(read_all(&big).is_err(), "everything of a file over the limit was read");
        let _ = std::fs::remove_dir_all(&d);
    }
}
