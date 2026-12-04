// SPDX-License-Identifier: GPL-3.0-or-later
//! Text file encoding, byte order marks, binary detection and line endings.
//! Pure Rust (no GTK), so everything here is covered by plain unit tests.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// line endings
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
    Cr,
}

impl Eol {
    pub const ALL: [Eol; 3] = [Eol::Lf, Eol::CrLf, Eol::Cr];
    pub fn id(self) -> &'static str {
        match self {
            Eol::Lf => "lf",
            Eol::CrLf => "crlf",
            Eol::Cr => "cr",
        }
    }
    pub fn short(self) -> &'static str {
        match self {
            Eol::Lf => "LF",
            Eol::CrLf => "CRLF",
            Eol::Cr => "CR",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Eol::Lf => "Unix (LF)",
            Eol::CrLf => "Windows (CRLF)",
            Eol::Cr => "Klassisches Mac (CR)",
        }
    }
    pub fn from_id(s: &str) -> Option<Eol> {
        Eol::ALL.into_iter().find(|e| e.id() == s)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EolCounts {
    pub lf: usize,
    pub crlf: usize,
    pub cr: usize,
}

impl EolCounts {
    pub fn of(text: &str) -> EolCounts {
        let b = text.as_bytes();
        let mut c = EolCounts::default();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'\r' if b.get(i + 1) == Some(&b'\n') => {
                    c.crlf += 1;
                    i += 1;
                }
                b'\r' => c.cr += 1,
                b'\n' => c.lf += 1,
                _ => {}
            }
            i += 1;
        }
        c
    }
    /// The most common line ending (LF when there are none).
    pub fn dominant(&self) -> Eol {
        if self.crlf > self.lf && self.crlf >= self.cr {
            Eol::CrLf
        } else if self.cr > self.lf && self.cr > self.crlf {
            Eol::Cr
        } else {
            Eol::Lf
        }
    }
    /// More than one kind of line ending in the same file.
    pub fn mixed(&self) -> bool {
        [self.lf, self.crlf, self.cr].iter().filter(|n| **n > 0).count() > 1
    }
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        for (n, name) in [(self.lf, "LF"), (self.crlf, "CRLF"), (self.cr, "CR")] {
            if n > 0 {
                parts.push(format!("{n}× {name}"));
            }
        }
        parts.join(", ")
    }
}

/// Every line break becomes "\n" (CRLF first, so "\r\n" never turns into two breaks).
pub fn normalize_eol(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Text with "\n" line breaks in the given ending (new lines get the
/// document's ending: typing, pasting, commands that make lines).
pub fn with_eol(text: &str, eol: Eol) -> String {
    to_disk_text(text, eol)
}

/// Every line break GTK knows ("\r\n", "\r", "\n", U+2029) as "\n" – for
/// searching, so line and column of a match are GTK's.
pub fn gtk_lines(text: &str) -> String {
    if !text.contains(['\r', '\u{2029}']) {
        return text.to_string();
    }
    normalize_eol(text).replace('\u{2029}', "\n")
}

/// The text as it goes to disk: normalized first, then converted, so a stray
/// "\r" can never produce "\r\r\n".
pub fn to_disk_text(text: &str, eol: Eol) -> String {
    let n = normalize_eol(text);
    match eol {
        Eol::Lf => n,
        other => n.replace('\n', other.as_str()),
    }
}

// ---------------------------------------------------------------------------
// encodings
// ---------------------------------------------------------------------------

/// `Utf8Bom` only exists for older sessions and the menu; documents keep
/// "UTF-8" plus a separate BOM flag.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Enc {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
    Iso8859_15,
    /// any other encoding of encoding_rs (see `charsets`)
    Other(Charset),
}

/// An encoding of encoding_rs beyond the built-in ones; stored by its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charset(u8);

impl Serialize for Charset {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.encoding().name())
    }
}

impl<'de> Deserialize<'de> for Charset {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Charset::by_name(&name).ok_or_else(|| serde::de::Error::custom(format!("unknown encoding {name}")))
    }
}

/// The further encodings, grouped like Notepad++'s encoding menu
/// (group, encoding). Windows-1252 and ISO-8859-15 are `Enc` variants of their own.
pub fn charsets() -> &'static [(&'static str, &'static encoding_rs::Encoding)] {
    use encoding_rs as e;
    static TABLE: std::sync::OnceLock<Vec<(&'static str, &'static encoding_rs::Encoding)>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        vec![
            (crate::i18n::t("Westeuropäisch"), e::MACINTOSH),
            (crate::i18n::t("Mitteleuropäisch"), e::WINDOWS_1250),
            (crate::i18n::t("Mitteleuropäisch"), e::ISO_8859_2),
            (crate::i18n::t("Südosteuropäisch"), e::ISO_8859_16),
            (crate::i18n::t("Südeuropäisch"), e::ISO_8859_3),
            (crate::i18n::t("Nordeuropäisch"), e::ISO_8859_10),
            ("Keltisch", e::ISO_8859_14),
            ("Kyrillisch", e::WINDOWS_1251),
            ("Kyrillisch", e::ISO_8859_5),
            ("Kyrillisch", e::KOI8_R),
            ("Kyrillisch", e::KOI8_U),
            ("Kyrillisch", e::IBM866),
            ("Kyrillisch", e::X_MAC_CYRILLIC),
            ("Griechisch", e::WINDOWS_1253),
            ("Griechisch", e::ISO_8859_7),
            (crate::i18n::t("Türkisch"), e::WINDOWS_1254),
            (crate::i18n::t("Hebräisch"), e::WINDOWS_1255),
            (crate::i18n::t("Hebräisch"), e::ISO_8859_8),
            (crate::i18n::t("Hebräisch"), e::ISO_8859_8_I),
            ("Arabisch", e::WINDOWS_1256),
            ("Arabisch", e::ISO_8859_6),
            ("Baltisch", e::WINDOWS_1257),
            ("Baltisch", e::ISO_8859_4),
            ("Baltisch", e::ISO_8859_13),
            ("Vietnamesisch", e::WINDOWS_1258),
            (crate::i18n::t("Thailändisch"), e::WINDOWS_874),
            ("Asiatisch", e::SHIFT_JIS),
            ("Asiatisch", e::EUC_JP),
            ("Asiatisch", e::ISO_2022_JP),
            ("Asiatisch", e::GBK),
            ("Asiatisch", e::GB18030),
            ("Asiatisch", e::BIG5),
            ("Asiatisch", e::EUC_KR),
        ]
    })
}

impl Charset {
    pub fn encoding(self) -> &'static encoding_rs::Encoding {
        charsets()[self.0 as usize].1
    }
    pub fn group(self) -> &'static str {
        charsets()[self.0 as usize].0
    }
    pub fn by_name(name: &str) -> Option<Charset> {
        charsets().iter().position(|(_, e)| e.name().eq_ignore_ascii_case(name)).map(|i| Charset(i as u8))
    }
    fn of(enc: &'static encoding_rs::Encoding) -> Option<Charset> {
        charsets().iter().position(|(_, e)| *e == enc).map(|i| Charset(i as u8))
    }
}

const BOM_UTF8: &[u8] = &[0xEF, 0xBB, 0xBF];
const BOM_LE: &[u8] = &[0xFF, 0xFE];
const BOM_BE: &[u8] = &[0xFE, 0xFF];

impl Enc {
    pub const BUILTIN: [Enc; 6] = [Enc::Utf8, Enc::Utf8Bom, Enc::Utf16Le, Enc::Utf16Be, Enc::Windows1252, Enc::Iso8859_15];
    /// Every encoding Kladde++ can read and write.
    pub fn all() -> Vec<Enc> {
        let mut v = Enc::BUILTIN.to_vec();
        v.extend((0..charsets().len()).map(|i| Enc::Other(Charset(i as u8))));
        v
    }
    /// The menu group (Unicode, Westeuropäisch, Kyrillisch …).
    pub fn group(self) -> &'static str {
        match self {
            Enc::Utf8 | Enc::Utf8Bom | Enc::Utf16Le | Enc::Utf16Be => "Unicode",
            Enc::Windows1252 | Enc::Iso8859_15 => crate::i18n::t("Westeuropäisch"),
            Enc::Other(c) => c.group(),
        }
    }
    /// The encoding of an encoding_rs encoding (None for UTF-8/UTF-16 and the
    /// two special ones of encoding_rs).
    pub fn of_rs(e: &'static encoding_rs::Encoding) -> Option<Enc> {
        if e == encoding_rs::WINDOWS_1252 {
            Some(Enc::Windows1252)
        } else if e == encoding_rs::ISO_8859_15 {
            Some(Enc::Iso8859_15)
        } else if e == encoding_rs::UTF_8 {
            Some(Enc::Utf8)
        } else {
            Charset::of(e).map(Enc::Other)
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Enc::Utf8 => "utf8",
            Enc::Utf8Bom => "utf8bom",
            Enc::Utf16Le => "utf16le",
            Enc::Utf16Be => "utf16be",
            Enc::Windows1252 => "cp1252",
            Enc::Iso8859_15 => "iso885915",
            Enc::Other(c) => c.encoding().name(),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Enc::Utf8 => "UTF-8",
            Enc::Utf8Bom => crate::i18n::t("UTF-8 mit BOM"),
            Enc::Utf16Le => "UTF-16 LE",
            Enc::Utf16Be => "UTF-16 BE",
            Enc::Windows1252 => "Windows-1252",
            Enc::Iso8859_15 => "ISO-8859-15",
            Enc::Other(c) => c.encoding().name(),
        }
    }
    pub fn from_id(s: &str) -> Option<Enc> {
        Enc::BUILTIN.into_iter().find(|e| e.id() == s).or_else(|| Charset::by_name(s).map(Enc::Other))
    }
    /// (encoding without the BOM variant, whether a BOM is written)
    pub fn split(self) -> (Enc, bool) {
        match self {
            Enc::Utf8Bom => (Enc::Utf8, true),
            other => (other, false),
        }
    }
    /// The menu entry for an encoding + BOM flag.
    pub fn menu_id(self, bom: bool) -> &'static str {
        match (self, bom) {
            (Enc::Utf8 | Enc::Utf8Bom, true) => Enc::Utf8Bom.id(),
            (Enc::Utf8 | Enc::Utf8Bom, false) => Enc::Utf8.id(),
            (e, _) => e.id(),
        }
    }
    pub fn display(self, bom: bool) -> &'static str {
        match (self, bom) {
            (Enc::Utf8 | Enc::Utf8Bom, true) => crate::i18n::t("UTF-8 mit BOM"),
            (Enc::Utf8 | Enc::Utf8Bom, false) => "UTF-8",
            (e, _) => e.label(),
        }
    }
    fn bom_bytes(self) -> &'static [u8] {
        match self {
            Enc::Utf8 | Enc::Utf8Bom => BOM_UTF8,
            Enc::Utf16Le => BOM_LE,
            Enc::Utf16Be => BOM_BE,
            _ => &[],
        }
    }
    pub fn is_utf16(self) -> bool {
        matches!(self, Enc::Utf16Le | Enc::Utf16Be)
    }
    pub fn rs(self) -> &'static encoding_rs::Encoding {
        match self {
            Enc::Utf8 | Enc::Utf8Bom => encoding_rs::UTF_8,
            Enc::Utf16Le => encoding_rs::UTF_16LE,
            Enc::Utf16Be => encoding_rs::UTF_16BE,
            Enc::Windows1252 => encoding_rs::WINDOWS_1252,
            Enc::Iso8859_15 => encoding_rs::ISO_8859_15,
            Enc::Other(c) => c.encoding(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// the text with its line endings exactly as in the file
    pub text: String,
    pub enc: Enc,
    pub bom: bool,
    /// characters could not be decoded and were replaced by U+FFFD
    pub lossy: bool,
    pub eol: Eol,
    pub eol_counts: EolCounts,
    /// the encoding was guessed (no BOM, not UTF-8)
    pub guessed: bool,
    /// (no longer used: the text keeps its own line endings; old sessions)
    pub eol_marks: Vec<(usize, Eol)>,
    /// some bytes would be written back differently (also counted as `lossy`)
    pub ambiguous: bool,
    /// issue #16: invalid bytes of a mostly-UTF-8 file, kept as `raw_byte_char`s
    /// (written back as the same bytes)
    pub raw_bytes: usize,
}

/// Issue #16: an invalid byte (0x80–0xFF) of a mostly-UTF-8 file is held in the
/// text as the private-use character U+EF80–U+EFFF (like MirBSD's OPTU-8) and
/// written back as exactly that byte.
pub fn raw_byte_char(b: u8) -> char {
    char::from_u32(0xEF00 + b as u32).unwrap_or('\u{FFFD}')
}

/// The byte a `raw_byte_char` stands for.
pub fn raw_byte_of(c: char) -> Option<u8> {
    let u = c as u32;
    (0xEF80..=0xEFFF).contains(&u).then(|| (u - 0xEF00) as u8)
}

/// Issue #16: UTF-8 with a few invalid bytes. Some((text, invalid bytes)) when
/// the bytes are valid UTF-8 apart from them – with `any` always (the person
/// chose UTF-8), else only when the valid non-ASCII characters weigh enough:
/// 1–2 invalid bytes next to at least one valid character, or at least one
/// valid character per two invalid bytes. Issue #28: before it took three
/// valid characters per invalid byte, so three broken bytes next to a few
/// umlauts opened as Windows-1252. A valid multi-byte character is strong
/// evidence (a Windows-1252 text practically never forms one by chance);
/// either way the guess is announced with a way back. None when the text
/// itself holds characters of U+EF80–U+EFFF (they could not be told apart
/// then) or has no invalid byte.
pub fn utf8_with_raw_bytes(bytes: &[u8], any: bool) -> Option<(String, usize)> {
    let mut text = String::with_capacity(bytes.len() + 16);
    let (mut good, mut bad) = (0usize, 0usize);
    for chunk in bytes.utf8_chunks() {
        let v = chunk.valid();
        for c in v.chars() {
            if raw_byte_of(c).is_some() {
                return None;
            }
            if c as u32 >= 0x80 {
                good += 1;
            }
        }
        text.push_str(v);
        for b in chunk.invalid() {
            bad += 1;
            text.push(raw_byte_char(*b));
        }
    }
    let few = good >= 1 && (bad <= 2 || 2 * good >= bad);
    (bad > 0 && (any || few)).then_some((text, bad))
}

/// Guesses the encoding of bytes that are neither UTF-8 nor have a BOM
/// (chardetng, as in Firefox); Windows-1252 when it can't tell.
/// The encoding of a WHATWG label ("windows-1252", "shift_jis" …), if Kladde++ has it.
pub fn enc_for_label(label: &str) -> Option<Enc> {
    let e = encoding_rs::Encoding::for_label(label.as_bytes())?;
    Some(if e == encoding_rs::UTF_8 {
        Enc::Utf8
    } else if e == encoding_rs::UTF_16LE {
        Enc::Utf16Le
    } else if e == encoding_rs::UTF_16BE {
        Enc::Utf16Be
    } else if e == encoding_rs::WINDOWS_1252 {
        Enc::Windows1252
    } else if e == encoding_rs::ISO_8859_15 {
        Enc::Iso8859_15
    } else {
        Enc::Other(Charset::of(e)?)
    })
}

pub fn guess_encoding(bytes: &[u8]) -> Enc {
    let sample = &bytes[..bytes.len().min(1 << 20)];
    // a short text without a clear hint ("«Zitat»", "©2024 Müller", "µm"):
    // the system's legacy encoding, else Windows-1252 – not ISO-8859-2/Big5
    let non_ascii = sample.iter().filter(|b| **b >= 0x80).count();
    if non_ascii <= SHORT_HINT && !sample.iter().any(|b| matches!(b, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d)) {
        return system_encoding().unwrap_or(Enc::Windows1252);
    }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(sample, sample.len() == bytes.len());
    let e = det.guess(None, false);
    match Enc::of_rs(e) {
        Some(Enc::Utf8) | None => Enc::Windows1252,
        Some(other) => other,
    }
}

/// At most this many non-ASCII bytes count as "no clear hint" for chardetng.
const SHORT_HINT: usize = 4;

/// The legacy encoding of the system locale (None for UTF-8 locales).
pub fn system_encoding() -> Option<Enc> {
    let (utf8, name) = gtk::glib::charset();
    if utf8 {
        return None;
    }
    let name = name?;
    encoding_rs::Encoding::for_label(name.as_bytes()).and_then(Enc::of_rs).filter(|e| *e != Enc::Utf8)
}

/// Control characters other than Tab, LF, CR, form feed and ESC (ANSI colours):
/// more than 1 % of the first 64 KiB (and at least 4) means binary data.
pub fn looks_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(64 * 1024)];
    // only control characters that text files practically never contain count:
    // not Tab, LF, CR, VT, FF, ESC (ANSI colours), SOH (FIX logs), BS (overstrike
    // in man pages), BEL, US and DEL
    let ctrl = sample
        .iter()
        .filter(|b| **b < 0x20 && !matches!(**b, b'\t' | b'\n' | b'\r' | 0x0b | 0x0c | 0x1b | 0x01 | 0x08 | 0x07 | 0x1f))
        .count();
    ctrl >= 8 && ctrl * 100 > sample.len() * 2
}

/// The text as it goes to disk: every line break gets the document's ending,
/// except the lines in `marks`, which keep their own (mixed line endings and
/// single CR stay as they were, like Notepad++).
pub fn to_disk_text_marked(text: &str, eol: Eol, marks: &[(usize, Eol)]) -> String {
    let n = normalize_eol(text);
    if marks.is_empty() {
        return to_disk_text(&n, eol);
    }
    let mut out = String::with_capacity(n.len() + n.len() / 16);
    let mut k = 0usize;
    for (line, part) in n.split('\n').enumerate() {
        if line > 0 {
            while k < marks.len() && marks[k].0 < line - 1 {
                k += 1;
            }
            let e = match marks.get(k) {
                Some((l, e)) if *l == line - 1 => *e,
                _ => eol,
            };
            out.push_str(e.as_str());
        }
        out.push_str(part);
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum DecodeError {
    /// not a text file: NUL bytes (`nul`), or many control characters
    Binary { nul: bool },
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Binary { nul: true } => write!(f, "{}", crate::tr!("Die Datei enthält Nullbytes und ist offenbar keine Textdatei (Binärdatei).")),
            DecodeError::Binary { nul: false } => {
                write!(f, "{}", crate::tr!("Die Datei enthält viele Steuerzeichen und ist offenbar keine Textdatei (Binärdatei)."))
            }
        }
    }
}

impl DecodeError {
    /// Issue #19: the error in English (for MCP answers).
    pub fn en(&self) -> &'static str {
        match self {
            DecodeError::Binary { nul: true } => "The file contains NUL bytes and is apparently not a text file (binary).",
            DecodeError::Binary { nul: false } => "The file contains many control characters and is apparently not a text file (binary).",
        }
    }
}

/// "Trotzdem öffnen" of a file that looks binary: decoded as text anyway (UTF-8
/// when valid, else guessed), NUL bytes shown as U+FFFD; always lossy (saving asks).
pub fn decode_lenient(bytes: &[u8]) -> Decoded {
    let cleaned: Vec<u8> = bytes.iter().map(|b| if *b == 0 { 0x1a } else { *b }).collect();
    let enc = if std::str::from_utf8(&cleaned).is_ok() { Enc::Utf8 } else { guess_encoding(&cleaned) };
    let (text, _) = enc.rs().decode_without_bom_handling(&cleaned);
    let text: String = text.chars().map(|c| if c == '\u{1a}' { '\u{FFFD}' } else { c }).collect();
    let eol_counts = EolCounts::of(&text);
    let eol = eol_counts.dominant();
    Decoded { eol, eol_counts, eol_marks: Vec::new(), text, enc, bom: false, lossy: true, ambiguous: false, guessed: true, raw_bytes: 0 }
}

/// Decodes file content. With `forced`, exactly that encoding is used (no
/// switching because of a BOM of another encoding); only its own BOM is removed.
/// UTF-16 without a BOM: the zero bytes of Latin text sit on every second
/// place (odd places: little endian, even: big endian), and the whole file is
/// valid UTF-16 without control characters (other than Tab, CR, LF, FF).
fn utf16_without_bom(bytes: &[u8]) -> Option<Enc> {
    if bytes.len() < 4 || bytes.len() % 2 != 0 {
        return None;
    }
    let sample = &bytes[..bytes.len().min(64 * 1024) & !1];
    let pairs = sample.len() / 2;
    let zero_even = sample.iter().step_by(2).filter(|b| **b == 0).count();
    let zero_odd = sample.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    let enc = if zero_odd * 10 >= pairs * 3 && zero_even * 50 <= pairs {
        Enc::Utf16Le
    } else if zero_even * 10 >= pairs * 3 && zero_odd * 50 <= pairs {
        Enc::Utf16Be
    } else {
        return None;
    };
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| if enc == Enc::Utf16Le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
        .collect();
    // Latin text: at least half of the characters are printable ASCII (a few
    // bytes of binary data with one zero byte are no text – round 18)
    let ascii = units.iter().filter(|u| matches!(**u, 0x20..=0x7e | 0x09 | 0x0a | 0x0d)).count();
    if units.len() < 4 || ascii * 2 < units.len() {
        return None;
    }
    let text = String::from_utf16(&units).ok()?;
    let clean = text.chars().all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n' | '\u{0c}'));
    clean.then_some(enc)
}

pub fn decode(bytes: &[u8], forced: Option<Enc>) -> Result<Decoded, DecodeError> {
    let mut guessed = false;
    // issue #16: the text of a mostly-UTF-8 file with its invalid bytes kept
    let mut raw: Option<(String, usize)> = None;
    let (enc, bom) = match forced {
        Some(e) => {
            let (e, _) = e.split();
            let bom = !e.bom_bytes().is_empty() && bytes.starts_with(e.bom_bytes());
            (e, bom)
        }
        None => {
            if bytes.starts_with(BOM_UTF8) {
                (Enc::Utf8, true)
            } else if bytes.starts_with(BOM_LE) {
                (Enc::Utf16Le, true)
            } else if bytes.starts_with(BOM_BE) {
                (Enc::Utf16Be, true)
            } else if let Some(e) = utf16_without_bom(bytes) {
                // (round 18: before, such files were refused as binary)
                guessed = true;
                (e, false)
            } else if bytes.contains(&0) {
                return Err(DecodeError::Binary { nul: true });
            } else if looks_binary(bytes) {
                return Err(DecodeError::Binary { nul: false });
            } else if std::str::from_utf8(bytes).is_ok() {
                (Enc::Utf8, false)
            } else if let Some(r) = utf8_with_raw_bytes(bytes, false) {
                // (issue #16) UTF-8 apart from a few bytes: UTF-8, not a guessed legacy encoding
                guessed = true;
                raw = Some(r);
                (Enc::Utf8, false)
            } else {
                guessed = true;
                (guess_encoding(bytes), false)
            }
        }
    };
    // "Mit Kodierung neu laden" → UTF-8: its invalid bytes are kept too
    if forced.is_some() && enc == Enc::Utf8 && raw.is_none() {
        let body = if bom { &bytes[BOM_UTF8.len()..] } else { bytes };
        if !body.contains(&0) && std::str::from_utf8(body).is_err() {
            raw = utf8_with_raw_bytes(body, true);
        }
    }
    let body = if bom { &bytes[enc.bom_bytes().len()..] } else { bytes };
    if !enc.is_utf16() && body.contains(&0) {
        return Err(DecodeError::Binary { nul: true });
    }
    let raw_bytes = raw.as_ref().map(|r| r.1).unwrap_or(0);
    let (text, lossy) = match raw {
        Some((t, _)) => (std::borrow::Cow::Owned(t), false),
        None => enc.rs().decode_without_bom_handling(body),
    };
    if text.contains('\0') {
        return Err(DecodeError::Binary { nul: true });
    }
    // byte sequences of legacy encodings that would be written back as other
    // bytes (GBK A2E3, NEC/IBM duplicates in Shift_JIS …) count as lossy
    let ambiguous = !lossy && !matches!(enc, Enc::Utf8 | Enc::Utf8Bom | Enc::Utf16Le | Enc::Utf16Be) && {
        let (back, _, err) = enc.rs().encode(&text);
        err || *back != *body
    };
    let eol_counts = EolCounts::of(&text);
    let eol = eol_counts.dominant();
    // the text keeps its line endings exactly (the editor holds them as they are;
    // new lines get the document's ending)
    Ok(Decoded {
        eol,
        eol_counts,
        eol_marks: Vec::new(),
        text: text.into_owned(),
        enc,
        bom,
        lossy: lossy || ambiguous,
        ambiguous,
        guessed,
        raw_bytes,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct EncodeError {
    pub enc: Enc,
    /// first character that the encoding cannot represent
    pub ch: char,
    /// 1-based position of that character
    pub line: usize,
    pub column: usize,
    /// how many characters in total cannot be represented
    pub count: usize,
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            crate::tr!("Das Zeichen „{}“ (U+{:04X}) in Zeile {}, Spalte {} lässt sich in {} nicht speichern", self.ch, self.ch as u32, self.line, self.column, self.enc.label())
        )?;
        if self.count > 1 {
            write!(f, "{}", crate::tr!(" – insgesamt {} solche Zeichen", self.count))?;
        }
        write!(f, ".")
    }
}

/// Issue #16: `encode` of a document that holds invalid bytes of its UTF-8 file
/// (`raw`): each `raw_byte_char` goes back to disk as its byte, unchanged.
pub fn encode_raw(text: &str, enc: Enc, bom: bool, raw: bool) -> Result<Vec<u8>, EncodeError> {
    if raw && !matches!(enc.split().0, Enc::Utf8) {
        // issue #29: another encoding can't hold the invalid bytes – before, they
        // went into it as U+EF80–U+EFFF (UTF-16: U+EFFF instead of the byte FF)
        let (mut first, mut count) = (None, 0usize);
        let (mut line, mut col) = (1usize, 1usize);
        for c in text.chars() {
            if raw_byte_of(c).is_some() {
                count += 1;
                first.get_or_insert((c, line, col));
            }
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        if let Some((ch, line, column)) = first {
            return Err(EncodeError { enc: enc.split().0, ch, line, column, count });
        }
    }
    if !raw || !matches!(enc.split().0, Enc::Utf8) {
        return encode(text, enc, bom);
    }
    let mut out = Vec::with_capacity(text.len() + 4);
    if bom || enc == Enc::Utf8Bom {
        out.extend_from_slice(BOM_UTF8);
    }
    let mut buf = [0u8; 4];
    for c in text.chars() {
        match raw_byte_of(c) {
            Some(b) => out.push(b),
            None => out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes()),
        }
    }
    Ok(out)
}

/// Encodes text for disk. Never substitutes characters (no "&#…;" entities):
/// characters the encoding can't hold are an error.
pub fn encode(text: &str, enc: Enc, bom: bool) -> Result<Vec<u8>, EncodeError> {
    let (enc, bom_from_variant) = enc.split();
    let bom = bom || bom_from_variant;
    let mut out = Vec::with_capacity(text.len() + 4);
    if bom {
        out.extend_from_slice(enc.bom_bytes());
    }
    match enc {
        Enc::Utf8 | Enc::Utf8Bom => out.extend_from_slice(text.as_bytes()),
        Enc::Utf16Le => text.encode_utf16().for_each(|u| out.extend_from_slice(&u.to_le_bytes())),
        Enc::Utf16Be => text.encode_utf16().for_each(|u| out.extend_from_slice(&u.to_be_bytes())),
        Enc::Windows1252 | Enc::Iso8859_15 | Enc::Other(_) => {
            let rs = enc.rs();
            let (bytes, _, had_errors) = rs.encode(text);
            if had_errors {
                let mut first: Option<(char, usize, usize)> = None;
                let mut count = 0;
                let (mut line, mut col) = (1, 1);
                let mut buf = [0u8; 4];
                for c in text.chars() {
                    if c == '\n' {
                        line += 1;
                        col = 1;
                        continue;
                    }
                    if rs.encode(c.encode_utf8(&mut buf)).2 {
                        count += 1;
                        first.get_or_insert((c, line, col));
                    }
                    col += 1;
                }
                let (ch, line, column) = first.unwrap_or(('?', 1, 1));
                return Err(EncodeError { enc, ch, line, column, count: count.max(1) });
            }
            out.extend_from_slice(&bytes);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// atomic writing (used for the session and settings files)
// ---------------------------------------------------------------------------

/// Round 28 (final audit, N3): where a configuration file OF THE PERSON
/// is written (settings.json, an exported key or macro file, a named session,
/// an imported word list). Not a link: the path itself. A link the person set
/// up (dotfiles): its target – like saving a document – but only when every
/// link on the way belongs to the person, the target (if there) is a regular
/// file of the person, and nobody else may write in the target's folder. Any
/// other link: Err – the link stays as it is and nothing is written (never
/// replaced silently). Backups, emergency copies and temporary files never
/// come here: they never follow a link (`atomic_write`).
pub fn config_target(path: &Path) -> std::io::Result<PathBuf> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {}
        // not a link (or not there yet): the path itself
        _ => return Ok(path.to_path_buf()),
    }
    let start = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    walk_config_link(&start)
}

/// Round 30 (Korrekturrunde K, 9): follows `path` from "/" one name after
/// the other. Every folder on the way belongs to the person or to root and
/// nobody else may write in it – or it is "sticky" (like /tmp) and the name in
/// it belongs to the person or root (nobody else can swap it then). Links on
/// the way belong to the person or root; the end is a regular file of the
/// person – or is not there yet, in a folder nobody else may write in.
fn walk_config_link(path: &Path) -> std::io::Result<PathBuf> {
    use std::collections::VecDeque;
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid has no preconditions
    let me = unsafe { libc::getuid() };
    let refuse = |why: String| std::io::Error::new(std::io::ErrorKind::PermissionDenied, why);
    let open_to_others = |dir: &Path| crate::tr!("der Weg zum Ziel führt durch „{}“, in den auch andere schreiben dürfen", dir.display());
    let mut todo: VecDeque<std::ffi::OsString> = VecDeque::new();
    let names = |p: &Path| -> Vec<std::ffi::OsString> {
        p.components()
            .filter_map(|c| match c {
                std::path::Component::Normal(n) => Some(n.to_os_string()),
                std::path::Component::ParentDir => Some("..".into()),
                _ => None,
            })
            .collect()
    };
    todo.extend(names(path));
    let mut cur = PathBuf::from("/");
    let mut links = 0;
    while let Some(name) = todo.pop_front() {
        if name == ".." {
            cur.pop();
            continue;
        }
        let last = todo.is_empty();
        let dm = std::fs::symlink_metadata(&cur)?;
        let next = cur.join(&name);
        let m = match std::fs::symlink_metadata(&next) {
            Ok(m) => Some(m),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let dir_owner_ok = dm.uid() == me || dm.uid() == 0;
        let others_write = dm.mode() & 0o022 != 0;
        let sticky = dm.mode() & 0o1000 != 0;
        let entry_owner_ok = m.as_ref().is_some_and(|m| m.uid() == me || m.uid() == 0);
        if !dir_owner_ok || (others_write && !(sticky && entry_owner_ok)) {
            return Err(refuse(open_to_others(&cur)));
        }
        let Some(m) = m else {
            if !last {
                return Err(refuse(crate::tr!("der Ordner des Ziels „{}“ fehlt", next.display())));
            }
            // a new file: only in a folder nobody else may write in
            if others_write {
                return Err(refuse(crate::tr!("das Ziel „{}“ liegt in einem Ordner, in den auch andere schreiben dürfen", next.display())));
            }
            return Ok(next);
        };
        if m.file_type().is_symlink() {
            if m.uid() != me && m.uid() != 0 {
                return Err(refuse(crate::tr!("die Verknüpfung „{}“ gehört nicht Ihnen", next.display())));
            }
            links += 1;
            if links > 40 {
                return Err(refuse(crate::i18n::t("zu viele Verknüpfungen hintereinander").to_string()));
            }
            let target = std::fs::read_link(&next)?;
            if target.is_absolute() {
                cur = PathBuf::from("/");
            }
            let mut front = names(&target);
            front.reverse();
            for n in front {
                todo.push_front(n);
            }
            continue;
        }
        if last {
            if !m.is_file() || m.uid() != me {
                return Err(refuse(crate::tr!("das Ziel „{}“ ist keine eigene normale Datei", next.display())));
            }
            return Ok(next);
        }
        if !m.is_dir() {
            return Err(refuse(crate::tr!("der Ordner des Ziels „{}“ fehlt", next.display())));
        }
        cur = next;
    }
    Err(refuse(crate::tr!("das Ziel „{}“ ist keine eigene normale Datei", path.display())))
}

/// Issue #38: `p` without "." and ".." (lexically: ".." takes the folder
/// before it away).
pub fn lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Issue #38: a base folder from the environment (HOME, XDG_*_HOME, TMPDIR)
/// with "." or ".." in it, normalised – through the file system when it
/// exists (links on the way count), else lexically. None: nothing to do.
pub fn normalized_base(p: &Path) -> Option<PathBuf> {
    if !p.is_absolute() || !p.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir)) {
        return None;
    }
    Some(std::fs::canonicalize(p).unwrap_or_else(|_| lexical(p)))
}

/// Issue #38: the base folders of the environment without "." and "..", once
/// at the start before GLib reads them (a ".." in XDG_DATA_HOME made the
/// colour scheme folder look invalid and paths compare unequal).
pub fn normalize_base_env() {
    for var in ["HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR", "TMPDIR"] {
        if let Some(v) = std::env::var_os(var) {
            if let Some(n) = normalized_base(Path::new(&v)) {
                // (still single-threaded: main() calls this first)
                std::env::set_var(var, n);
            }
        }
    }
}

/// Writes a configuration file of the person (see `config_target`):
/// atomically at the path – or at the target of the person's own link (the
/// link stays). `private`: 0600 (settings: the run history may hold secrets).
pub fn atomic_write_config(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    // write-check(routine): the shared write routine for Kladde++'s own files
    let target = config_target(path).map_err(|e| std::io::Error::new(e.kind(), crate::tr!("„{}“ ist eine Verknüpfung – nicht geschrieben, sie bleibt wie sie ist: {e}", path.display())))?;
    if private {
        atomic_write_private(&target, bytes)
    } else {
        // issue #32: like every file of the person (owner, hard links, full disk)
        use std::io::Write;
        write_user_file(&target, &mut |f| f.write_all(bytes), &|| true, None, UserWrite::default()).map(|_| ())
    }
}

/// Writes a temporary file next to the target, fsyncs it, keeps the old file's
/// permissions and renames it over the target. Round 26: a symbolic link at
/// `path` is never followed – the link itself is replaced by the new file
/// (Kladde++'s own files: backups, emergency copies, caches – a planted link
/// can't redirect them). Saving a document goes to a link's target (fileio),
/// and so do the person's configuration files (round 28: `atomic_write_config`).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // write-check(routine): the shared atomic write routine
    atomic_write_if(path, bytes, &|| true, None).map(|_| ())
}

/// `atomic_write` for files only the person may read (0600 from the first
/// byte on – the settings hold the run history, the session unsaved text).
/// `atomic_write` that refuses a symbolic link at `path` (round 20: "In
/// Dateien ersetzen" and its undo never write through a link).
#[cfg_attr(not(test), allow(dead_code))]
pub fn atomic_write_nofollow(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // write-check(routine): the shared atomic write routine that never follows a link
    atomic_write_if_nofollow(path, bytes, &|| true).map(|_| ())
}

/// `atomic_write_if` that refuses a symbolic link at `path`.
pub fn atomic_write_if_nofollow(path: &Path, bytes: &[u8], still_wanted: &dyn Fn() -> bool) -> std::io::Result<bool> {
    // write-check(routine): the shared atomic write routine that never follows a link
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other(crate::i18n::t("ist eine symbolische Verknüpfung – nicht geschrieben")));
    }
    // checked again right before the rename (a link put there meanwhile)
    let p = path.to_path_buf();
    let check = move || !std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) && still_wanted();
    atomic_write_if(path, bytes, &check, None)
}

/// Issue #11: a write that failed AND left the file different from before
/// (only possible when writing into the file itself); `left_damaged` tells.
#[derive(Debug)]
pub struct Damaged(pub String);
impl std::fmt::Display for Damaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Damaged {}

/// Whether a failed write left the file different from before (else it is unchanged).
pub fn left_damaged(e: &std::io::Error) -> bool {
    e.get_ref().is_some_and(|i| i.is::<Damaged>())
}

#[cfg(test)]
thread_local! {
    /// tests: the in-place write fails after this many bytes (simulated full disk)
    pub static FAIL_IN_PLACE_AFTER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// tests: the restore of the old content fails too
    pub static FAIL_RESTORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Writes `bytes` into the existing file itself (same inode – for files with
/// several hard links, whose other names must see the new content; and for a
/// writable file in a folder without write permission). Refuses links; the
/// caller keeps a backup.
///
/// Issue #11: never half overwritten. First the whole new content goes into a
/// temporary file next to it and is synced (there is room for it; where the
/// folder allows no new file, this step is skipped), then the room is
/// reserved in the file itself (fallocate), and only then the file is
/// overwritten. Should that still fail, the old content is written back; an
/// error after which the file is NOT the old one any more is a `Damaged`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn write_in_place(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // write-check(routine): the shared routine for files with several hard links
    use std::io::Write;
    write_in_place_from(path, &mut |f| f.write_all(bytes))
}

/// A temporary file of `write_in_place_from` (removed again at its end).
struct Staged(PathBuf, std::fs::File);

/// `write_in_place` for content that `fill` writes (issue #32: also an export
/// of hundreds of megabytes). The new content is staged completely first – in
/// a temporary file next to the target (that proves the room on its file
/// system), or, where the folder allows no new file, in the temporary folder –
/// and only then copied into the file.
pub fn write_in_place_from(path: &Path, fill: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>) -> std::io::Result<()> {
    // write-check(routine): the shared routine for writing into a file itself
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOFOLLOW).open(path)?;
    if !f.metadata()?.is_file() {
        return Err(std::io::Error::other(crate::i18n::t("keine normale Datei")));
    }
    let mut old = Vec::new();
    f.read_to_end(&mut old)?;
    // 1. the whole new content in a temporary file (removed again at the end)
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let stage_in = |dir: &Path| -> std::io::Result<Option<Staged>> {
        for attempt in 0..100u32 {
            let t = dir.join(format!(".{name}.kladde-{}-{attempt}.tmp", std::process::id()));
            match std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&t) {
                Ok(tf) => return Ok(Some(Staged(t, tf))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                // a folder without write permission (the file itself is writable)
                Err(e) if matches!(e.raw_os_error(), Some(libc::EACCES) | Some(libc::EPERM) | Some(libc::EROFS)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, crate::i18n::t("keine temporäre Datei möglich")))
    };
    let mut staged = match stage_in(&dir)? {
        Some(s) => s,
        None => stage_in(&std::env::temp_dir())?.ok_or_else(|| std::io::Error::from_raw_os_error(libc::EACCES))?,
    };
    let stage_path = staged.0.clone();
    let r = in_place_staged(path, &mut f, &old, &mut staged.1, fill);
    drop(staged);
    let _ = std::fs::remove_file(&stage_path);
    r
}

/// Steps 1–4 of `write_in_place_from` with the staging file open.
fn in_place_staged(
    path: &Path,
    f: &mut std::fs::File,
    old: &[u8],
    stage: &mut std::fs::File,
    fill: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    // write-check(caller: write_in_place_from): writes only into the file it was given
    use std::io::{Read, Seek, Write};
    use std::os::fd::AsRawFd;
    let staged = (PathBuf::new(), stage);
    fill(staged.1)?;
    staged.1.sync_all()?;
    let new_len = staged.1.metadata()?.len();
    // 2. the room in the file itself (where the file system can reserve it)
    if new_len > old.len() as u64 {
        // SAFETY: fallocate on an open fd
        let r = unsafe { libc::fallocate(f.as_raw_fd(), libc::FALLOC_FL_KEEP_SIZE, 0, new_len as libc::off_t) };
        if r != 0 {
            let e = std::io::Error::last_os_error();
            if !matches!(e.raw_os_error(), Some(libc::EOPNOTSUPP) | Some(libc::ENOSYS) | Some(libc::EINVAL)) {
                return Err(e);
            }
        }
    }
    // 3. overwrite: the whole new content first, then cut to its length, then synced
    #[cfg(test)]
    let fail_after = FAIL_IN_PLACE_AFTER.with(|c| c.get());
    #[cfg(not(test))]
    let fail_after: Option<usize> = None;
    let copy_new = |f: &mut std::fs::File, src: &mut std::fs::File| -> std::io::Result<()> {
        f.seek(std::io::SeekFrom::Start(0))?;
        src.seek(std::io::SeekFrom::Start(0))?;
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0usize;
        loop {
            let k = src.read(&mut buf)?;
            if k == 0 {
                break;
            }
            if let Some(n) = fail_after {
                if done + k > n {
                    f.write_all(&buf[..n - done])?;
                    return Err(std::io::Error::from_raw_os_error(libc::ENOSPC));
                }
            }
            f.write_all(&buf[..k])?;
            done += k;
        }
        f.set_len(new_len)?;
        f.sync_all()
    };
    let Err(e) = copy_new(f, staged.1) else { return Ok(()) };
    // 4. it failed in the middle: the old content back, checked by reading it again
    #[cfg(test)]
    let restore_fails = FAIL_RESTORE.with(|c| c.get());
    #[cfg(not(test))]
    let restore_fails = false;
    let put_back = |f: &mut std::fs::File| -> std::io::Result<()> {
        f.seek(std::io::SeekFrom::Start(0))?;
        f.write_all(old)?;
        f.set_len(old.len() as u64)?;
        f.sync_all()
    };
    let restored = !restore_fails && put_back(f).is_ok() && std::fs::read(path).is_ok_and(|now| now == old);
    if restored {
        Err(e)
    } else {
        Err(std::io::Error::new(e.kind(), Damaged(e.to_string())))
    }
}

/// Issue #11: the one safe way of saving a document's (or a copy's, or the
/// hex view's) bytes to a local file. `path` is the file itself (links are
/// resolved by the caller: the link stays, its target gets the content).
/// A file with several hard links – or a writable file in a folder where no
/// new file may be made – is written in place (`write_in_place`), every
/// other one atomically (temporary file, fsync, rename). On an error the
/// file is unchanged unless `left_damaged(&e)`.
pub fn save_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // write-check(routine): the shared routine for saving documents
    use std::io::Write;
    write_user_file(path, &mut |f| f.write_all(bytes), &|| true, None, UserWrite::default()).map(|_| ())
}

/// How `write_user_file` treats the path.
#[derive(Clone, Copy, Default)]
pub struct UserWrite {
    /// a symbolic link at the path is refused (never followed or replaced)
    pub nofollow: bool,
    /// the temporary file of an atomic write has no name until it is complete
    pub anonymous: bool,
}

/// Issue #32: the ONE way of writing a file of the person – saving, "Save a
/// Copy", the hex view, "In Dateien ersetzen" and its undo, export, session
/// and project files the person names. `fill` writes the content.
///
/// - #24: a file whose owner or group a new file of this process could not get
///   (another user's file, a group we are not in), a file with several hard
///   links and a writable file in a folder where no new file may be made are
///   written in place like GIO does – a replacement would make them ours or
///   cut the other names off; every other file atomically (temporary file,
///   fsync, owner/permissions/ACLs/xattrs, rename).
/// - #11: in place, the whole new content is written to a temporary file
///   first, so a full disk leaves the file intact (`write_in_place_from`).
/// - A file without write permission is never replaced behind its back.
///
/// Ok(false): `still_wanted()` said no right before the write (with `lock`
/// held for that check), the file is unchanged.
pub fn write_user_file(
    path: &Path,
    fill: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
    still_wanted: &dyn Fn() -> bool,
    lock: Option<&std::sync::Mutex<()>>,
    opts: UserWrite,
) -> std::io::Result<bool> {
    // write-check(routine): the one write routine for the person's files (issue #32)
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path);
    if opts.nofollow && m.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other(crate::i18n::t("ist eine symbolische Verknüpfung – nicht geschrieben")));
    }
    let is_file = m.as_ref().is_ok_and(|m| m.file_type().is_file());
    // a file without write permission is never replaced behind its back (a
    // rename in a writable folder could; GIO refused it too)
    if is_file && !file_writable(path) {
        return Err(std::io::Error::from_raw_os_error(libc::EACCES));
    }
    let in_place = match &m {
        Ok(m) if is_file => m.nlink() > 1 || path.parent().is_some_and(|d| !d.as_os_str().is_empty() && !dir_writable(d)) || !owner_keepable(m),
        _ => false,
    };
    if in_place {
        {
            let _guard = lock.map(|l| l.lock().unwrap_or_else(|e| e.into_inner()));
            if !still_wanted() {
                return Ok(false);
            }
        }
        return write_in_place_from(path, fill).map(|_| true);
    }
    let p = path.to_path_buf();
    let nofollow = opts.nofollow;
    // (a link put there meanwhile: checked again right before the rename)
    let check = move || (!nofollow || !std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink())) && still_wanted();
    atomic_write_stream(path, fill, &check, lock, opts.anonymous)
}

/// Issue #24: whether a new file of this process can get the owner and group of
/// `m` (fchown: the owner must be us – or we are root –, the group one of ours).
pub fn owner_keepable(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: plain id queries
    let (euid, egid) = unsafe { (libc::geteuid(), libc::getegid()) };
    if euid == 0 {
        return true;
    }
    if m.uid() != euid {
        return false;
    }
    m.gid() == egid || own_groups().contains(&m.gid())
}

/// The supplementary groups of this process.
fn own_groups() -> Vec<libc::gid_t> {
    // SAFETY: getgroups with a buffer of the size it reported
    unsafe {
        let n = libc::getgroups(0, std::ptr::null_mut());
        if n <= 0 {
            return Vec::new();
        }
        let mut v = vec![0 as libc::gid_t; n as usize];
        let n = libc::getgroups(n, v.as_mut_ptr());
        v.truncate(n.max(0) as usize);
        v
    }
}

/// The extended attributes of `path` (ACLs, user.* …) – kept across saving.
pub fn read_xattrs(path: &Path) -> Vec<(std::ffi::CString, Vec<u8>)> {
    use std::os::unix::ffi::OsStrExt;
    let mut out = Vec::new();
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return out };
    // SAFETY: llistxattr/lgetxattr with valid buffers
    unsafe {
        let n = libc::llistxattr(c.as_ptr(), std::ptr::null_mut(), 0);
        if n <= 0 {
            return out;
        }
        let mut names = vec![0u8; n as usize];
        let n = libc::llistxattr(c.as_ptr(), names.as_mut_ptr() as *mut libc::c_char, names.len());
        if n <= 0 {
            return out;
        }
        for name in names[..n as usize].split(|b| *b == 0).filter(|x| !x.is_empty()) {
            let Ok(cn) = std::ffi::CString::new(name) else { continue };
            let len = libc::lgetxattr(c.as_ptr(), cn.as_ptr(), std::ptr::null_mut(), 0);
            if len < 0 || len > 1 << 20 {
                continue;
            }
            let mut val = vec![0u8; len as usize];
            let len = libc::lgetxattr(c.as_ptr(), cn.as_ptr(), val.as_mut_ptr() as *mut libc::c_void, val.len());
            if len >= 0 {
                val.truncate(len as usize);
                out.push((cn, val));
            }
        }
    }
    out
}

/// Puts attributes read with `read_xattrs` back (missing ones only; errors ignored).
pub fn write_xattrs(path: &Path, attrs: &[(std::ffi::CString, Vec<u8>)]) {
    use std::os::unix::ffi::OsStrExt;
    if attrs.is_empty() {
        return;
    }
    let Ok(c) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return };
    let now: Vec<std::ffi::CString> = read_xattrs(path).into_iter().map(|(n, _)| n).collect();
    for (n, v) in attrs {
        if now.contains(n) {
            continue;
        }
        // SAFETY: valid C strings and buffer
        unsafe {
            libc::lsetxattr(c.as_ptr(), n.as_ptr(), v.as_ptr() as *const libc::c_void, v.len(), 0);
        }
    }
}

/// Owner/group and extended attributes (ACLs, user.*) of `from` onto the
/// open file `to` – where the system allows it (errors are ignored).
fn copy_owner_and_xattrs(from: &Path, to: &std::fs::File) {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::io::AsRawFd;
    let Ok(m) = std::fs::symlink_metadata(from) else { return };
    let fd = to.as_raw_fd();
    // SAFETY: fchown/listxattr/getxattr/fsetxattr with valid buffers and an open fd
    unsafe {
        libc::fchown(fd, m.uid(), m.gid());
        let Ok(c) = std::ffi::CString::new(from.as_os_str().as_bytes()) else { return };
        let n = libc::llistxattr(c.as_ptr(), std::ptr::null_mut(), 0);
        if n <= 0 {
            return;
        }
        let mut names = vec![0u8; n as usize];
        let n = libc::llistxattr(c.as_ptr(), names.as_mut_ptr() as *mut libc::c_char, names.len());
        if n <= 0 {
            return;
        }
        for name in names[..n as usize].split(|b| *b == 0).filter(|x| !x.is_empty()) {
            let Ok(cn) = std::ffi::CString::new(name) else { continue };
            let len = libc::lgetxattr(c.as_ptr(), cn.as_ptr(), std::ptr::null_mut(), 0);
            if len < 0 {
                continue;
            }
            let mut val = vec![0u8; len as usize];
            let len = libc::lgetxattr(c.as_ptr(), cn.as_ptr(), val.as_mut_ptr() as *mut libc::c_void, val.len());
            if len >= 0 {
                libc::fsetxattr(fd, cn.as_ptr(), val.as_ptr() as *const libc::c_void, len as usize, 0);
            }
        }
    }
}

/// Round 27: opens `base` (as given – the person's choice may lie behind a
/// link) and every folder of `rel` below it WITHOUT following a link
/// (openat with O_NOFOLLOW|O_DIRECTORY, step by step); with `create`,
/// missing folders are made (mkdirat, `mode`). A link to a folder anywhere
/// below `base` is an error – nothing is written through it.
pub fn open_dirs_nofollow(base: &Path, rel: &Path, create: bool, mode: u32) -> std::io::Result<std::os::fd::OwnedFd> {
    // write-check(routine): opens (and makes) the folders of a path without following links
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    if create {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(mode).create(base)?;
    }
    let c = std::ffi::CString::new(base.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // SAFETY: open(2) with a valid path; the fd is owned from here on
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let mut dir = unsafe { OwnedFd::from_raw_fd(fd) };
    for comp in rel.components() {
        let std::path::Component::Normal(name) = comp else {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::i18n::t("ungültiger Ordnername")));
        };
        let cn = std::ffi::CString::new(name.as_bytes()).map_err(std::io::Error::other)?;
        if create {
            // SAFETY: mkdirat with an open folder and a valid name
            let r = unsafe { libc::mkdirat(dir.as_raw_fd(), cn.as_ptr(), mode as libc::mode_t) };
            if r != 0 {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EEXIST) {
                    return Err(e);
                }
            }
        }
        // SAFETY: openat with an open folder and a valid name
        let next = unsafe { libc::openat(dir.as_raw_fd(), cn.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
        if next < 0 {
            let e = std::io::Error::last_os_error();
            if matches!(e.raw_os_error(), Some(libc::ELOOP) | Some(libc::ENOTDIR)) {
                return Err(std::io::Error::other(crate::tr!("„{}“ ist eine Verknüpfung oder kein Ordner – nicht gefolgt", name.to_string_lossy())));
            }
            return Err(e);
        }
        dir = unsafe { OwnedFd::from_raw_fd(next) };
    }
    Ok(dir)
}

/// Round 27: writes a private (0600) file `name` inside the open folder
/// `dir`: a temporary file, fsync, then a rename inside the same folder –
/// with `replace` over what is there (a link there is replaced, never
/// followed), else refusing an existing name (Err(AlreadyExists)).
pub fn write_private_at(dir: &std::os::fd::OwnedFd, name: &str, bytes: &[u8], replace: bool) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::fd::{AsRawFd, FromRawFd};
    let dfd = dir.as_raw_fd();
    let cname = std::ffi::CString::new(name).map_err(std::io::Error::other)?;
    let mut tmp = None;
    for attempt in 0..100u32 {
        let t = std::ffi::CString::new(format!(".{name}.kladde-{}-{attempt}.tmp", std::process::id())).map_err(std::io::Error::other)?;
        // SAFETY: openat with an open folder and a valid name
        let fd = unsafe { libc::openat(dfd, t.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC, 0o600 as libc::c_uint) };
        if fd >= 0 {
            tmp = Some((t, unsafe { std::fs::File::from_raw_fd(fd) }));
            break;
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(e);
        }
    }
    let (t, mut f) = tmp.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::AlreadyExists))?;
    let r = f.write_all(bytes).and_then(|_| f.sync_all()).and_then(|_| {
        // SAFETY: renameat/renameat2 inside one open folder with valid names
        let r = unsafe {
            if replace {
                libc::renameat(dfd, t.as_ptr(), dfd, cname.as_ptr()) as libc::c_long
            } else {
                libc::syscall(libc::SYS_renameat2, dfd, t.as_ptr(), dfd, cname.as_ptr(), libc::RENAME_NOREPLACE)
            }
        };
        if r == 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if !replace && matches!(e.raw_os_error(), Some(libc::EINVAL) | Some(libc::ENOSYS)) {
            // a file system without RENAME_NOREPLACE: a hard link refuses an existing name too
            // SAFETY: linkat/unlinkat inside one open folder
            if unsafe { libc::linkat(dfd, t.as_ptr(), dfd, cname.as_ptr(), 0) } == 0 {
                unsafe { libc::unlinkat(dfd, t.as_ptr(), 0) };
                return Ok(());
            }
            return Err(std::io::Error::last_os_error());
        }
        Err(e)
    });
    if r.is_err() {
        // SAFETY: unlinkat of our own temporary file
        unsafe { libc::unlinkat(dfd, t.as_ptr(), 0) };
    }
    let _ = sync_dir(dir);
    r
}

/// fsync of an open folder (the new name is on disk).
fn sync_dir(dir: &std::os::fd::OwnedFd) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: fsync of an open fd
    if unsafe { libc::fsync(dir.as_raw_fd()) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Issue #14: whether this process may write file `p` (access(2) W_OK).
pub fn file_writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: access(2) with a valid NUL-terminated path
    unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}

/// Whether this process may create files in folder `p` (access(2) W_OK|X_OK).
pub fn dir_writable(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: access(2) with a valid NUL-terminated path
    unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

pub fn atomic_write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {

    // write-check(routine): the shared atomic write routine for private files (0600)
    PRIVATE.with(|p| p.set(true));
    let r = atomic_write_if(path, bytes, &|| true, None).map(|_| ());
    PRIVATE.with(|p| p.set(false));
    r
}

thread_local! {
    /// the next atomic write creates a 0600 file and keeps it so
    static PRIVATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with private (0600) atomic writes on this thread.
pub fn with_private<R>(f: impl FnOnce() -> R) -> R {
    PRIVATE.with(|p| p.set(true));
    let r = f();
    PRIVATE.with(|p| p.set(false));
    r
}

/// Whether writes on this thread are private right now (see `atomic_write_private`).
pub fn private_write() -> bool {
    PRIVATE.with(|p| p.get())
}

/// Like `atomic_write`; right before the rename `still_wanted()` is asked
/// once more – false leaves the file as it is (Ok(false)). With `lock`, that
/// check and the rename happen under it (a short lock: writing and fsync of
/// the temporary file run without it).
pub fn atomic_write_if(
    path: &Path,
    bytes: &[u8],
    still_wanted: &dyn Fn() -> bool,
    lock: Option<&std::sync::Mutex<()>>,
) -> std::io::Result<bool> {
    // write-check(routine): the shared write routine that checks under a lock
    use std::io::Write;
    atomic_write_stream(path, &mut |f| f.write_all(bytes), still_wanted, lock, false)
}

/// The one safe way of writing a file (`atomic_write_if` is it with bytes):
/// `write` fills a temporary file in the target's folder, it is synced, gets
/// the old file's permissions (owner, ACLs, xattrs) and only then is renamed
/// over `path` – the target is the old file or the whole new one, never a
/// part. Round 30 (Korrekturrunde K, 6): written piece by piece (an export of
/// hundreds of megabytes); with `anonymous` the temporary file has no name
/// until it is complete (O_TMPFILE – a crash leaves nothing behind; where
/// the file system can't, a hidden name as always).
pub fn atomic_write_stream(
    path: &Path,
    write: &mut dyn FnMut(&mut std::fs::File) -> std::io::Result<()>,
    still_wanted: &dyn Fn() -> bool,
    lock: Option<&std::sync::Mutex<()>>,
    anonymous: bool,
) -> std::io::Result<bool> {
    // write-check(routine): the shared routine for big files
    use std::os::unix::fs::OpenOptionsExt;

    // round 26: never through a link – a link at `path` is replaced, not followed
    let target = path.to_path_buf();
    let is_file = std::fs::symlink_metadata(&target).is_ok_and(|m| m.file_type().is_file());
    let dir = target
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let name = target
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, crate::i18n::t("kein Dateiname")))?
        .to_string_lossy()
        .to_string();
    let private = private_write();
    let old_permissions = if private {
        use std::os::unix::fs::PermissionsExt;
        Some(std::fs::Permissions::from_mode(0o600))
    } else {
        // (only from a real file there – never from a link's target)
        std::fs::symlink_metadata(&target).ok().filter(|_| is_file).map(|m| m.permissions())
    };
    let mode = if private { 0o600 } else { 0o666 };
    let tmp_name = |attempt: u32| dir.join(format!(".{name}.kladde-{}-{attempt}.tmp", std::process::id()));
    let named = || -> std::io::Result<(PathBuf, std::fs::File)> {
        for attempt in 0..100u32 {
            let candidate = tmp_name(attempt);
            match std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&candidate) {
                Ok(f) => return Ok((candidate, f)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, crate::i18n::t("keine temporäre Datei möglich")))
    };
    // (None: not named yet – O_TMPFILE)
    let (mut tmp_path, mut file) = match anonymous {
        true => match std::fs::OpenOptions::new().write(true).mode(mode).custom_flags(libc::O_TMPFILE | libc::O_CLOEXEC).open(&dir) {
            Ok(f) => (None, f),
            Err(_) => named().map(|(p, f)| (Some(p), f))?,
        },
        false => named().map(|(p, f)| (Some(p), f))?,
    };
    let result = (|| {
        write(&mut file)?;
        file.sync_all()?;
        if let Some(p) = &old_permissions {
            file.set_permissions(p.clone())?;
        }
        // round 20: group/owner, ACLs and xattrs of the replaced file stay
        if !private && is_file {
            copy_owner_and_xattrs(&target, &file);
            if let Some(p) = &old_permissions {
                file.set_permissions(p.clone())?;
            }
        }
        let _guard = lock.map(|l| l.lock().unwrap_or_else(|e| e.into_inner()));
        if !still_wanted() {
            return Ok(false);
        }
        if tmp_path.is_none() {
            // the complete file gets its (hidden) name only now
            use std::os::fd::AsRawFd;
            let proc_path = std::ffi::CString::new(format!("/proc/self/fd/{}", file.as_raw_fd())).map_err(std::io::Error::other)?;
            for attempt in 0..100u32 {
                let candidate = tmp_name(attempt);
                let c = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(candidate.as_os_str())).map_err(std::io::Error::other)?;
                // SAFETY: linkat with valid NUL-terminated paths
                if unsafe { libc::linkat(libc::AT_FDCWD, proc_path.as_ptr(), libc::AT_FDCWD, c.as_ptr(), libc::AT_SYMLINK_FOLLOW) } == 0 {
                    tmp_path = Some(candidate);
                    break;
                }
                let e = std::io::Error::last_os_error();
                if e.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(e);
                }
            }
        }
        let Some(t) = &tmp_path else {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, crate::i18n::t("keine temporäre Datei möglich")));
        };
        std::fs::rename(t, &target).map(|_| true)
    })();
    drop(file);
    match result {
        Err(e) => {
            if let Some(t) = &tmp_path {
                let _ = std::fs::remove_file(t);
            }
            return Err(e);
        }
        Ok(false) => {
            if let Some(t) = &tmp_path {
                let _ = std::fs::remove_file(t);
            }
            return Ok(false);
        }
        Ok(true) => {}
    }
    if let Ok(d) = std::fs::File::open(&dir) {
        let _ = d.sync_all();
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_roundtrip() {
        let text = "Grüße, €uro\nZeile 2\n"; // representable in every encoding tested
        for (enc, bom) in [
            (Enc::Utf8, false),
            (Enc::Utf8, true),
            (Enc::Utf16Le, true),
            (Enc::Utf16Be, true),
            (Enc::Windows1252, false),
            (Enc::Iso8859_15, false),
        ] {
            let bytes = encode(text, enc, bom).unwrap();
            let forced = decode(&bytes, Some(enc)).unwrap();
            assert_eq!(forced.text, text, "{enc:?}");
            assert_eq!(forced.bom, bom, "{enc:?}");
            assert!(!forced.lossy);
            if bom || enc == Enc::Utf8 {
                let auto = decode(&bytes, None).unwrap();
                assert_eq!((auto.text.as_str(), auto.enc, auto.bom), (text, enc, bom), "auto {enc:?}");
            }
        }
    }

    #[test]
    fn every_encoding_roundtrips_and_groups() {
        let all = Enc::all();
        assert!(all.len() >= 39, "{}", all.len());
        for e in &all {
            // every id comes back, every encoding has a group
            assert_eq!(Enc::from_id(e.id()), Some(*e), "{e:?}");
            assert!(!e.group().is_empty());
            let text = "abc 123\nxyz\n";
            let bytes = encode(text, *e, false).unwrap();
            assert_eq!(decode(&bytes, Some(*e)).unwrap().text, text, "{}", e.label());
        }
        // session files store the name
        let sj = Enc::from_id("Shift_JIS").unwrap();
        let json = serde_json::to_string(&sj).unwrap();
        assert_eq!(json, "{\"Other\":\"Shift_JIS\"}");
        assert_eq!(serde_json::from_str::<Enc>(&json).unwrap(), sj);
        assert_eq!(serde_json::from_str::<Enc>("\"Windows1252\"").unwrap(), Enc::Windows1252);
        // Japanese text in Shift_JIS
        let jp = "日本語のテキスト、カタカナとひらがな。";
        assert_eq!(decode(&encode(jp, sj, false).unwrap(), Some(sj)).unwrap().text, jp);
    }

    #[test]
    fn guessing_without_bom() {
        // Shift_JIS, Windows-1251 and Windows-1252 text without a BOM
        let sj = Enc::from_id("Shift_JIS").unwrap();
        let jp = "日本語のテキストです。これはテストの文章で、文字コードの自動判別を確かめます。カタカナとひらがなと漢字。";
        let d = decode(&encode(jp, sj, false).unwrap(), None).unwrap();
        assert_eq!((d.enc, d.guessed, d.text.as_str()), (sj, true, jp));
        let cp1251 = Enc::from_id("windows-1251").unwrap();
        let ru = "Привет, как дела? Это тестовый текст на русском языке для проверки определения кодировки.";
        let d = decode(&encode(ru, cp1251, false).unwrap(), None).unwrap();
        assert_eq!((d.enc, d.text.as_str()), (cp1251, ru));
        let d = decode(&encode("Grüße aus Köln, schöne Straße", Enc::Windows1252, false).unwrap(), None).unwrap();
        assert_eq!(d.enc, Enc::Windows1252);
        assert!(d.guessed);
        assert!(!decode(b"plain", None).unwrap().guessed, "UTF-8 is not a guess");
    }

    #[test]
    fn unmappable_in_other_encodings() {
        let cp1251 = Enc::from_id("windows-1251").unwrap();
        let err = encode("Привет\nab€c日", cp1251, false).unwrap_err();
        assert_eq!((err.ch, err.line, err.column), ('日', 2, 5));
        assert!(err.to_string().contains("Zeile 2, Spalte 5"));
    }

    #[test]
    fn bom_only_when_the_file_had_one() {
        let plain = decode("abc".as_bytes(), None).unwrap();
        assert!(!plain.bom);
        assert_eq!(encode(&plain.text, plain.enc, plain.bom).unwrap(), b"abc");
        let with = decode(b"\xEF\xBB\xBFabc", None).unwrap();
        assert!(with.bom);
        assert_eq!(encode(&with.text, with.enc, with.bom).unwrap(), b"\xEF\xBB\xBFabc");
    }

    #[test]
    fn forced_encoding_ignores_foreign_bom() {
        // a UTF-8 BOM read as Windows-1252 stays three characters, no switch to UTF-8
        let d = decode(b"\xEF\xBB\xBFx", Some(Enc::Windows1252)).unwrap();
        assert_eq!(d.enc, Enc::Windows1252);
        assert_eq!(d.text, "ï»¿x");
        assert!(!d.bom);
    }

    #[test]
    fn unmappable_characters_are_an_error_not_entities() {
        let err = encode("ok\nA→B", Enc::Windows1252, false).unwrap_err();
        assert_eq!((err.ch, err.line, err.column, err.count), ('→', 2, 2, 1));
        assert!(encode("Smile 😀", Enc::Iso8859_15, false).is_err());
    }

    #[test]
    fn lossy_and_binary_detection() {
        // issue #16: UTF-8 chosen for bytes that aren't valid: the broken byte is
        // kept (not replaced by U+FFFD, nothing lost)
        let d = decode(b"ab\xFF", Some(Enc::Utf8)).unwrap();
        assert!(!d.lossy && d.raw_bytes == 1);
        assert_eq!(encode_raw(&d.text, d.enc, d.bom, true).unwrap(), b"ab\xFF");
        // a text that holds U+EF80–U+EFFF itself can't keep them: replaced, lossy
        let mut b = "ab\u{ef90}".as_bytes().to_vec();
        b.push(0xff);
        let d = decode(&b, Some(Enc::Utf8)).unwrap();
        assert!(d.lossy);
        assert!(d.text.contains('\u{FFFD}'));
        assert_eq!(decode(b"PNG\0\x01", None), Err(DecodeError::Binary { nul: true }));
        assert_eq!(decode(b"a\0b", Some(Enc::Windows1252)), Err(DecodeError::Binary { nul: true }));
        // UTF-16 legitimately contains zero bytes
        assert!(decode(&encode("abc", Enc::Utf16Le, true).unwrap(), None).is_ok());
    }

    #[test]
    fn line_endings() {
        let c = EolCounts::of("a\r\nb\r\nc\n");
        assert_eq!((c.crlf, c.lf, c.cr), (2, 1, 0));
        assert!(c.mixed());
        assert_eq!(c.dominant(), Eol::CrLf);
        assert_eq!(normalize_eol("a\r\nb\rc\n"), "a\nb\nc\n");
        // a stray \r before \n must not become \r\r\n
        assert_eq!(to_disk_text("a\r\nb", Eol::CrLf), "a\r\nb");
        assert_eq!(to_disk_text("a\rb\n", Eol::CrLf), "a\r\nb\r\n");
        assert_eq!(to_disk_text("a\nb", Eol::Cr), "a\rb");
        // the text keeps its line endings exactly (round 16)
        let d = decode(b"x\r\ny\nz", None).unwrap();
        assert_eq!(d.text, "x\r\ny\nz");
        assert!(d.eol_counts.mixed());
        assert!(!EolCounts::of("one line").mixed());
    }

    #[test]
    fn atomic_write_keeps_permissions_and_never_follows_links() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::testdir::root().join(format!("kladde-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f.txt");
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        atomic_write(&file, b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o640);
        let link = dir.join("link.txt");
        std::os::unix::fs::symlink(&file, &link).unwrap();
        atomic_write(&link, b"via link").unwrap();
        // round 26: Kladde++'s own writes never go through a link – the link is
        // replaced by a file of its own, its target stays as it was
        assert!(!std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&link).unwrap(), "via link");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        let left = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(left, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
