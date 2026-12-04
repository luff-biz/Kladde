// SPDX-License-Identifier: GPL-3.0-or-later
//! The "Werkzeuge" menu without GTK: JSON and XML (format, minify, check),
//! Base64/URL/hex conversion, hashes, more case conversions, blank
//! operations and the bracket search for "select between brackets".
//! Everything works on strings and is covered by plain unit tests.

// ---------------------------------------------------------------------------
// errors with a position
// ---------------------------------------------------------------------------

/// An error at a place in the text (1-based line and column in characters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PosError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl std::fmt::Display for PosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", crate::tr!("Zeile {}, Spalte {}: {}", self.line, self.column, self.message))
    }
}

/// Walks a text by characters and keeps line and column.
struct Cursor<'a> {
    chars: Vec<char>,
    pos: usize,
    /// line/column of every position, computed on demand
    _text: &'a str,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Self {
        Cursor { chars: text.chars().collect(), pos: 0, _text: text }
    }
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek_at(&self, k: usize) -> Option<char> {
        self.chars.get(self.pos + k).copied()
    }
    fn starts_with(&self, s: &str) -> bool {
        s.chars().enumerate().all(|(i, c)| self.peek_at(i) == Some(c))
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }
    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }
    /// 1-based line and column of a character position.
    fn line_col(&self, pos: usize) -> (usize, usize) {
        let (mut line, mut col) = (1, 1);
        for &c in &self.chars[..pos.min(self.chars.len())] {
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }
    fn error_at(&self, pos: usize, message: impl Into<String>) -> PosError {
        let (line, column) = self.line_col(pos);
        PosError { line, column, message: message.into() }
    }
    fn error(&self, message: impl Into<String>) -> PosError {
        self.error_at(self.pos, message)
    }
    fn slice(&self, from: usize, to: usize) -> String {
        self.chars[from..to].iter().collect()
    }
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/// How JSON is written out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JsonStyle<'s> {
    Pretty(&'s str),
    Minified,
    /// only checking
    Check,
}

struct JsonWriter<'s> {
    out: String,
    style: JsonStyle<'s>,
}

impl JsonWriter<'_> {
    fn newline(&mut self, depth: usize) {
        if let JsonStyle::Pretty(indent) = self.style {
            self.out.push('\n');
            for _ in 0..depth {
                self.out.push_str(indent);
            }
        }
    }
    fn push(&mut self, s: &str) {
        if self.style != JsonStyle::Check {
            self.out.push_str(s);
        }
    }
}

fn json_ws(c: &mut Cursor) {
    while matches!(c.peek(), Some(' ' | '\t' | '\n' | '\r')) {
        c.bump();
    }
}

/// A string, copied as it is written (escapes stay escapes).
fn json_string(c: &mut Cursor) -> Result<String, PosError> {
    let start = c.pos;
    c.bump(); // "
    loop {
        match c.bump() {
            None => return Err(c.error_at(start, crate::i18n::t("Zeichenkette wird nicht geschlossen"))),
            Some('"') => break,
            Some('\\') => match c.bump() {
                Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => {}
                Some('u') => {
                    for _ in 0..4 {
                        if !c.peek().is_some_and(|h| h.is_ascii_hexdigit()) {
                            return Err(c.error(crate::i18n::t("\\u braucht vier Hexadezimalziffern")));
                        }
                        c.bump();
                    }
                }
                _ => return Err(c.error_at(c.pos - 1, crate::i18n::t("Ungültige Escape-Sequenz"))),
            },
            Some(ch) if (ch as u32) < 0x20 => return Err(c.error_at(c.pos - 1, crate::i18n::t("Steuerzeichen in einer Zeichenkette (\\n, \\t … schreiben)"))),
            Some(_) => {}
        }
    }
    Ok(c.slice(start, c.pos))
}

/// A number, copied as it is written (any size, any precision).
fn json_number(c: &mut Cursor) -> Result<String, PosError> {
    let start = c.pos;
    if c.peek() == Some('-') {
        c.bump();
    }
    match c.peek() {
        Some('0') => {
            c.bump();
            if c.peek().is_some_and(|d| d.is_ascii_digit()) {
                return Err(c.error(crate::i18n::t("Zahlen dürfen nicht mit 0 beginnen")));
            }
        }
        Some('1'..='9') => {
            while c.peek().is_some_and(|d| d.is_ascii_digit()) {
                c.bump();
            }
        }
        _ => return Err(c.error(crate::i18n::t("Ziffer erwartet"))),
    }
    if c.peek() == Some('.') {
        c.bump();
        if !c.peek().is_some_and(|d| d.is_ascii_digit()) {
            return Err(c.error(crate::i18n::t("Ziffer nach dem Dezimalpunkt erwartet")));
        }
        while c.peek().is_some_and(|d| d.is_ascii_digit()) {
            c.bump();
        }
    }
    if matches!(c.peek(), Some('e' | 'E')) {
        c.bump();
        if matches!(c.peek(), Some('+' | '-')) {
            c.bump();
        }
        if !c.peek().is_some_and(|d| d.is_ascii_digit()) {
            return Err(c.error(crate::i18n::t("Ziffer im Exponenten erwartet")));
        }
        while c.peek().is_some_and(|d| d.is_ascii_digit()) {
            c.bump();
        }
    }
    Ok(c.slice(start, c.pos))
}

fn json_value(c: &mut Cursor, w: &mut JsonWriter, depth: usize) -> Result<(), PosError> {
    if depth > 512 {
        return Err(c.error("Zu tief verschachtelt"));
    }
    json_ws(c);
    match c.peek() {
        None => Err(c.error(crate::i18n::t("Wert erwartet, aber der Text ist zu Ende"))),
        Some('{') => {
            let open = c.pos;
            c.bump();
            w.push("{");
            json_ws(c);
            if c.peek() == Some('}') {
                c.bump();
                w.push("}");
                return Ok(());
            }
            let mut seen_keys = 0usize;
            loop {
                json_ws(c);
                if c.peek() != Some('"') {
                    return Err(c.error(if c.peek() == Some('}') && seen_keys > 0 { crate::i18n::t("Komma vor „}“ ist nicht erlaubt") } else { crate::i18n::t("Schlüssel in Anführungszeichen erwartet") }));
                }
                w.newline(depth + 1);
                let key = json_string(c)?;
                w.push(&key);
                json_ws(c);
                if c.bump() != Some(':') {
                    return Err(c.error_at(c.pos.saturating_sub(1), crate::i18n::t("„:“ nach dem Schlüssel erwartet")));
                }
                w.push(if matches!(w.style, JsonStyle::Pretty(_)) { ": " } else { ":" });
                json_value(c, w, depth + 1)?;
                seen_keys += 1;
                json_ws(c);
                match c.bump() {
                    Some(',') => w.push(","),
                    Some('}') => break,
                    None => return Err(c.error_at(open, crate::i18n::t("Objekt wird nicht geschlossen (fehlt „}“?)"))),
                    Some(_) => return Err(c.error_at(c.pos - 1, crate::i18n::t("„,“ oder „}“ erwartet"))),
                }
            }
            w.newline(depth);
            w.push("}");
            Ok(())
        }
        Some('[') => {
            let open = c.pos;
            c.bump();
            w.push("[");
            json_ws(c);
            if c.peek() == Some(']') {
                c.bump();
                w.push("]");
                return Ok(());
            }
            loop {
                json_ws(c);
                if c.peek() == Some(']') {
                    return Err(c.error(crate::i18n::t("Komma vor „]“ ist nicht erlaubt")));
                }
                w.newline(depth + 1);
                json_value(c, w, depth + 1)?;
                json_ws(c);
                match c.bump() {
                    Some(',') => w.push(","),
                    Some(']') => break,
                    None => return Err(c.error_at(open, crate::i18n::t("Liste wird nicht geschlossen (fehlt „]“?)"))),
                    Some(_) => return Err(c.error_at(c.pos - 1, crate::i18n::t("„,“ oder „]“ erwartet"))),
                }
            }
            w.newline(depth);
            w.push("]");
            Ok(())
        }
        Some('"') => {
            let s = json_string(c)?;
            w.push(&s);
            Ok(())
        }
        Some('-' | '0'..='9') => {
            let n = json_number(c)?;
            w.push(&n);
            Ok(())
        }
        Some(_) => {
            for word in ["true", "false", "null"] {
                if c.starts_with(word) {
                    c.pos += word.len();
                    w.push(word);
                    return Ok(());
                }
            }
            Err(c.error(crate::i18n::t("Unerwartetes Zeichen – Wert erwartet")))
        }
    }
}

fn json_run(text: &str, style: JsonStyle) -> Result<String, PosError> {
    let mut c = Cursor::new(text);
    // a byte order mark at the start is ignored
    if c.peek() == Some('\u{feff}') {
        c.bump();
    }
    let mut w = JsonWriter { out: String::with_capacity(text.len()), style };
    json_value(&mut c, &mut w, 0)?;
    json_ws(&mut c);
    if !c.at_end() {
        return Err(c.error(crate::i18n::t("Nach dem Ende des JSON-Werts folgt noch Text")));
    }
    Ok(w.out)
}

/// JSON with line breaks, indented by `indent` per level. Keys keep their
/// order (also duplicates), numbers and strings stay exactly as written.
pub fn json_format(text: &str, indent: &str) -> Result<String, PosError> {
    json_run(text, JsonStyle::Pretty(indent))
}

/// JSON without any space between the parts.
pub fn json_minify(text: &str) -> Result<String, PosError> {
    json_run(text, JsonStyle::Minified)
}

/// Checks JSON (RFC 8259); the first error with its position.
pub fn json_check(text: &str) -> Result<(), PosError> {
    json_run(text, JsonStyle::Check).map(|_| ())
}

// ---------------------------------------------------------------------------
// XML
// ---------------------------------------------------------------------------

/// A part of an XML document; everything keeps its text exactly as written.
#[derive(Clone, Debug, PartialEq)]
enum XNode {
    /// `start` is the whole start tag; `end` the end tag (None: `<x/>`)
    Elem { start: String, children: Vec<XNode>, end: Option<String> },
    Text(String),
    CData(String),
    Comment(String),
    /// processing instruction or the XML declaration
    Pi(String),
    Doctype(String),
}

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == ':' || (c as u32) > 0x7f
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || c == '-' || c == '.' || c == '\u{b7}'
}

struct XmlParser<'a> {
    c: Cursor<'a>,
    has_doctype: bool,
}

impl XmlParser<'_> {
    fn name(&mut self) -> Result<String, PosError> {
        let start = self.c.pos;
        if !self.c.peek().is_some_and(is_name_start) {
            return Err(self.c.error(crate::i18n::t("Name erwartet")));
        }
        while self.c.peek().is_some_and(is_name_char) {
            self.c.bump();
        }
        Ok(self.c.slice(start, self.c.pos))
    }

    fn ws(&mut self) -> bool {
        let start = self.c.pos;
        while self.c.peek().is_some_and(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
            self.c.bump();
        }
        self.c.pos > start
    }

    /// Up to and including `end`; error at `start` when it never comes.
    fn until(&mut self, end: &str, start: usize, what: &str) -> Result<String, PosError> {
        while !self.c.starts_with(end) {
            if self.c.bump().is_none() {
                return Err(self.c.error_at(start, crate::tr!("{what} wird nicht geschlossen (fehlt „{end}“)")));
            }
        }
        self.c.pos += end.chars().count();
        Ok(self.c.slice(start, self.c.pos))
    }

    /// Checks "&…;" references in text or an attribute value starting at `from`.
    fn check_refs(&self, from: usize, to: usize) -> Result<(), PosError> {
        let chars = &self.c.chars;
        let mut i = from;
        while i < to {
            if chars[i] == '&' {
                let semi = (i + 1..to).find(|&k| chars[k] == ';');
                let Some(semi) = semi else {
                    return Err(self.c.error_at(i, crate::i18n::t("„&“ ohne „;“ – als &amp; schreiben")));
                };
                let body: String = chars[i + 1..semi].iter().collect();
                let ok = if let Some(hex) = body.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).is_some() && !hex.is_empty()
                } else if let Some(dec) = body.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32).is_some()
                } else if !body.is_empty() && body.chars().next().is_some_and(is_name_start) && body.chars().all(is_name_char) {
                    matches!(body.as_str(), "amp" | "lt" | "gt" | "quot" | "apos") || self.has_doctype
                } else {
                    false
                };
                if !ok {
                    return Err(self.c.error_at(i, crate::tr!("Ungültige oder unbekannte Entity „&{body};“")));
                }
                i = semi;
            }
            i += 1;
        }
        Ok(())
    }

    fn start_tag(&mut self) -> Result<(String, String, bool), PosError> {
        let start = self.c.pos;
        self.c.bump(); // <
        let name = self.name()?;
        let mut attrs: Vec<String> = Vec::new();
        loop {
            let had_ws = self.ws();
            match self.c.peek() {
                None => return Err(self.c.error_at(start, crate::tr!("Tag <{name}> wird nicht geschlossen"))),
                Some('>') => {
                    self.c.bump();
                    return Ok((name, self.c.slice(start, self.c.pos), false));
                }
                Some('/') => {
                    self.c.bump();
                    if self.c.bump() != Some('>') {
                        return Err(self.c.error_at(self.c.pos.saturating_sub(1), crate::i18n::t("„>“ nach „/“ erwartet")));
                    }
                    return Ok((name, self.c.slice(start, self.c.pos), true));
                }
                Some(_) => {
                    if !had_ws {
                        return Err(self.c.error(crate::i18n::t("Leerzeichen vor dem Attribut erwartet")));
                    }
                    let apos = self.c.pos;
                    let an = self.name()?;
                    if attrs.contains(&an) {
                        return Err(self.c.error_at(apos, crate::tr!("Attribut „{an}“ steht doppelt im Tag")));
                    }
                    attrs.push(an.clone());
                    self.ws();
                    if self.c.bump() != Some('=') {
                        return Err(self.c.error_at(self.c.pos.saturating_sub(1), crate::tr!("„=“ nach dem Attribut „{an}“ erwartet")));
                    }
                    self.ws();
                    let q = self.c.bump();
                    if !matches!(q, Some('"' | '\'')) {
                        return Err(self.c.error_at(self.c.pos.saturating_sub(1), crate::i18n::t("Attributwert in Anführungszeichen erwartet")));
                    }
                    let vstart = self.c.pos;
                    loop {
                        match self.c.bump() {
                            None => return Err(self.c.error_at(vstart - 1, crate::i18n::t("Attributwert wird nicht geschlossen"))),
                            Some('<') => return Err(self.c.error_at(self.c.pos - 1, crate::i18n::t("„<“ ist im Attributwert nicht erlaubt (&lt;)"))),
                            Some(ch) if Some(ch) == q => break,
                            Some(_) => {}
                        }
                    }
                    self.check_refs(vstart, self.c.pos - 1)?;
                }
            }
        }
    }

    /// Content up to the end tag of `open` (or the end of the text at the top).
    fn content(&mut self, open: Option<(&str, usize)>, out: &mut Vec<XNode>) -> Result<Option<String>, PosError> {
        let top = open.is_none();
        let mut root_seen = false;
        loop {
            if self.c.at_end() {
                return match open {
                    Some((name, at)) => Err(self.c.error_at(at, crate::tr!("Element <{name}> wird nicht geschlossen"))),
                    None if !root_seen => Err(self.c.error(crate::i18n::t("Kein Wurzelelement gefunden"))),
                    None => Ok(None),
                };
            }
            let here = self.c.pos;
            if self.c.starts_with("</") {
                let Some((name, at)) = open else {
                    return Err(self.c.error(crate::i18n::t("Schließendes Tag ohne öffnendes")));
                };
                self.c.pos += 2;
                let n = self.name()?;
                self.ws();
                if self.c.bump() != Some('>') {
                    return Err(self.c.error_at(self.c.pos.saturating_sub(1), crate::i18n::t("„>“ erwartet")));
                }
                if n != name {
                    let (l, col) = self.c.line_col(at);
                    return Err(self.c.error_at(here, crate::tr!("</{n}> passt nicht zu <{name}> (Zeile {l}, Spalte {col})")));
                }
                return Ok(Some(self.c.slice(here, self.c.pos)));
            } else if self.c.starts_with("<!--") {
                self.c.pos += 4;
                let body_start = self.c.pos;
                let raw = self.until("-->", here, crate::i18n::t("Kommentar"))?;
                let body_end = self.c.pos - 3;
                if let Some(k) = (body_start..body_end.saturating_sub(1)).find(|&k| self.c.chars[k] == '-' && self.c.chars[k + 1] == '-') {
                    return Err(self.c.error_at(k, crate::i18n::t("„--“ ist in einem Kommentar nicht erlaubt")));
                }
                if body_end > body_start && self.c.chars[body_end - 1] == '-' {
                    return Err(self.c.error_at(body_end - 1, crate::i18n::t("Ein Kommentar darf nicht mit „-“ enden")));
                }
                out.push(XNode::Comment(raw));
            } else if self.c.starts_with("<![CDATA[") {
                if top {
                    return Err(self.c.error(crate::i18n::t("CDATA ist nur innerhalb eines Elements erlaubt")));
                }
                let raw = self.until("]]>", here, "CDATA-Abschnitt")?;
                out.push(XNode::CData(raw));
            } else if self.c.starts_with("<!DOCTYPE") {
                if !top || root_seen || self.has_doctype {
                    return Err(self.c.error(crate::i18n::t("DOCTYPE ist nur einmal vor dem Wurzelelement erlaubt")));
                }
                let mut depth = 0i32;
                let mut quote: Option<char> = None;
                loop {
                    // comments and processing instructions of the internal subset
                    // (an apostrophe in "<!-- it's -->" is no quote)
                    if quote.is_none() && depth > 0 && (self.c.starts_with("<!--") || self.c.starts_with("<?")) {
                        let (end, what) = if self.c.starts_with("<!--") { ("-->", crate::i18n::t("Kommentar")) } else { ("?>", crate::i18n::t("Verarbeitungsanweisung")) };
                        let at = self.c.pos;
                        self.until(end, at, what)?;
                        continue;
                    }
                    match self.c.bump() {
                        None => return Err(self.c.error_at(here, crate::i18n::t("DOCTYPE wird nicht geschlossen"))),
                        Some(ch) if quote == Some(ch) => quote = None,
                        Some(_) if quote.is_some() => {}
                        Some(ch @ ('"' | '\'')) => quote = Some(ch),
                        Some('[') => depth += 1,
                        Some(']') => depth -= 1,
                        Some('>') if depth <= 0 => break,
                        Some(_) => {}
                    }
                }
                self.has_doctype = true;
                out.push(XNode::Doctype(self.c.slice(here, self.c.pos)));
            } else if self.c.starts_with("<?") {
                self.c.pos += 2;
                let target = self.name()?;
                let raw = self.until("?>", here, crate::i18n::t("Verarbeitungsanweisung"))?;
                if target.eq_ignore_ascii_case("xml") {
                    let at_start = here == 0 || (here == 1 && self.c.chars[0] == '\u{feff}');
                    if !at_start {
                        return Err(self.c.error_at(here, crate::i18n::t("Die XML-Deklaration darf nur ganz am Anfang stehen")));
                    }
                }
                out.push(XNode::Pi(raw));
            } else if self.c.peek() == Some('<') {
                if top && root_seen {
                    return Err(self.c.error(crate::i18n::t("Nur ein Wurzelelement ist erlaubt")));
                }
                let (name, start, empty) = self.start_tag()?;
                let mut children = Vec::new();
                let end = if empty { None } else { self.content(Some((&name, here)), &mut children)? };
                out.push(XNode::Elem { start, children, end });
                root_seen = true;
            } else {
                while self.c.peek().is_some_and(|ch| ch != '<') {
                    if self.c.starts_with("]]>") {
                        return Err(self.c.error(crate::i18n::t("„]]>“ ist im Text nicht erlaubt")));
                    }
                    self.c.bump();
                }
                self.check_refs(here, self.c.pos)?;
                let raw = self.c.slice(here, self.c.pos);
                if top && !raw.trim_start_matches('\u{feff}').trim().is_empty() {
                    let lead = raw.chars().take_while(|ch| ch.is_whitespace() || *ch == '\u{feff}').count();
                    return Err(self.c.error_at(here + lead, crate::i18n::t("Text außerhalb des Wurzelelements")));
                }
                out.push(XNode::Text(raw));
            }
        }
    }
}

fn xml_parse(text: &str) -> Result<Vec<XNode>, PosError> {
    let mut p = XmlParser { c: Cursor::new(text), has_doctype: false };
    let mut nodes = Vec::new();
    p.content(None, &mut nodes)?;
    Ok(nodes)
}

fn xml_raw(n: &XNode, out: &mut String) {
    match n {
        XNode::Elem { start, children, end } => {
            out.push_str(start);
            for ch in children {
                xml_raw(ch, out);
            }
            if let Some(e) = end {
                out.push_str(e);
            }
        }
        XNode::Text(s) | XNode::CData(s) | XNode::Comment(s) | XNode::Pi(s) | XNode::Doctype(s) => out.push_str(s),
    }
}

/// A start tag with xml:space="preserve".
fn preserves_space(start: &str) -> bool {
    let compact: String = start.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("xml:space=\"preserve\"") || compact.contains("xml:space='preserve'")
}

fn is_ws_text(n: &XNode) -> bool {
    matches!(n, XNode::Text(t) if t.trim().is_empty())
}

/// None: element-only content (may be re-indented); Some(true): text only;
/// Some(false): mixed – both are kept exactly as written.
fn text_kind(children: &[XNode]) -> Option<bool> {
    let has_text = children.iter().any(|c| matches!(c, XNode::CData(_)) || (matches!(c, XNode::Text(_)) && !is_ws_text(c)));
    if !has_text {
        return None;
    }
    Some(children.iter().all(|c| matches!(c, XNode::Text(_) | XNode::CData(_))))
}

fn xml_write(nodes: &[XNode], depth: usize, indent: Option<&str>, out: &mut String) {
    for n in nodes.iter().filter(|n| !is_ws_text(n)) {
        if let Some(ind) = indent {
            if !out.is_empty() {
                out.push('\n');
            }
            for _ in 0..depth {
                out.push_str(ind);
            }
        }
        match n {
            XNode::Elem { start, children, end } => {
                out.push_str(start);
                let Some(end) = end else { continue };
                // text, mixed content, whitespace-only content and xml:space="preserve"
                // (also for everything inside) stay exactly as written
                if children.is_empty() || text_kind(children).is_some() || children.iter().all(is_ws_text) || preserves_space(start) {
                    for ch in children {
                        xml_raw(ch, out);
                    }
                } else {
                    xml_write(children, depth + 1, indent, out);
                    if let Some(ind) = indent {
                        out.push('\n');
                        for _ in 0..depth {
                            out.push_str(ind);
                        }
                    }
                }
                out.push_str(end);
            }
            other => xml_raw(other, out),
        }
    }
}

/// Indented XML: elements that only contain elements get one line each;
/// text, mixed content, comments, CDATA, processing instructions and entity
/// references stay exactly as written.
pub fn xml_format(text: &str, indent: &str) -> Result<String, PosError> {
    let nodes = xml_parse(text)?;
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    xml_write(&nodes, 0, Some(indent), &mut out);
    Ok(out)
}

/// XML without the blanks and line breaks between elements (text and mixed
/// content stay as written, comments too).
pub fn xml_minify(text: &str) -> Result<String, PosError> {
    let nodes = xml_parse(text)?;
    let mut out = String::with_capacity(text.len());
    xml_write(&nodes, 0, None, &mut out);
    Ok(out)
}

/// Checks that the text is well-formed XML; the first error with its position.
pub fn xml_check(text: &str) -> Result<(), PosError> {
    xml_parse(text).map(|_| ())
}

// ---------------------------------------------------------------------------
// Base64, URL, hex
// ---------------------------------------------------------------------------

const B64_STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const B64_URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64 of the UTF-8 bytes of `text`; `url`: the URL-safe alphabet
/// without "=" padding (RFC 4648 §5).
pub fn base64_encode(bytes: &[u8], url: bool) -> String {
    let table = if url { B64_URL } else { B64_STD };
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(table[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else if !url {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes Base64 (both alphabets; line breaks and blanks are ignored,
/// padding optional). Any other character is an error.
pub fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut vals: Vec<u8> = Vec::with_capacity(text.len());
    let mut padding = 0usize;
    for (i, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            continue;
        }
        if c == '=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return Err(crate::tr!("„=“ darf nur am Ende stehen (Zeichen {})", i + 1));
        }
        let v = match c {
            'A'..='Z' => c as u8 - b'A',
            'a'..='z' => c as u8 - b'a' + 26,
            '0'..='9' => c as u8 - b'0' + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            _ => return Err(crate::tr!("„{c}“ ist kein Base64-Zeichen (Zeichen {})", i + 1)),
        };
        vals.push(v);
    }
    if vals.len() % 4 == 1 || padding > 2 || (padding > 0 && (vals.len() + padding) % 4 != 0) {
        return Err(crate::i18n::t("Die Länge passt nicht zu Base64 (Text abgeschnitten?)").into());
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    for chunk in vals.chunks(4) {
        let mut n = 0u32;
        for (k, v) in chunk.iter().enumerate() {
            n |= u32::from(*v) << (18 - 6 * k);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..chunk.len() - 1]);
    }
    Ok(out)
}

/// Percent-encoding (RFC 3986): everything but A–Z a–z 0–9 - _ . ~ as %XX
/// of its UTF-8 bytes.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodes %XX sequences ("+" stays "+"). A "%" without two hex digits is an error.
pub fn url_decode(text: &str) -> Result<Vec<u8>, String> {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            match hex {
                Some(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                None => return Err(crate::tr!("„%“ ohne zwei Hexadezimalziffern (Zeichen {})", text[..i].chars().count() + 1)),
            }
        }
        out.push(b[i]);
        i += 1;
    }
    Ok(out)
}

/// The UTF-8 bytes as hexadecimal pairs ("Hallo" → "48616C6C6F").
pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Hexadecimal pairs to bytes; blanks and line breaks between them are ignored.
pub fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let mut digits = Vec::with_capacity(text.len());
    for (i, c) in text.chars().enumerate() {
        if c.is_whitespace() {
            continue;
        }
        match c.to_digit(16) {
            Some(d) => digits.push(d as u8),
            None => return Err(crate::tr!("„{c}“ ist keine Hexadezimalziffer (Zeichen {})", i + 1)),
        }
    }
    if digits.len() % 2 == 1 {
        return Err(crate::i18n::t("Ungerade Anzahl Hexadezimalziffern").into());
    }
    Ok(digits.chunks(2).map(|p| p[0] << 4 | p[1]).collect())
}

/// Decoded bytes as text: only when they are valid UTF-8 (no garbage in the document).
pub fn utf8_result(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|e| {
        crate::tr!("Das Ergebnis ist kein gültiger UTF-8-Text (Byte {} passt nicht) – der Text bleibt unverändert.", e.utf8_error().valid_up_to() + 1)
    })
}

// ---------------------------------------------------------------------------
// hashes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl Hash {
    pub const ALL: [Hash; 4] = [Hash::Md5, Hash::Sha1, Hash::Sha256, Hash::Sha512];
    pub fn label(self) -> &'static str {
        match self {
            Hash::Md5 => "MD5",
            Hash::Sha1 => "SHA-1",
            Hash::Sha256 => "SHA-256",
            Hash::Sha512 => "SHA-512",
        }
    }
    /// The hash of `bytes` as lowercase hex.
    pub fn of(self, bytes: &[u8]) -> String {
        use sha2::Digest;
        let raw: Vec<u8> = match self {
            Hash::Md5 => md5::Md5::digest(bytes).to_vec(),
            Hash::Sha1 => sha1::Sha1::digest(bytes).to_vec(),
            Hash::Sha256 => sha2::Sha256::digest(bytes).to_vec(),
            Hash::Sha512 => sha2::Sha512::digest(bytes).to_vec(),
        };
        raw.iter().map(|b| format!("{b:02x}")).collect()
    }
    /// The hash of a file, read in pieces (big files don't fill the memory).
    pub fn of_file(self, path: &std::path::Path) -> std::io::Result<String> {
        use sha2::Digest;
        use std::io::Read;
        fn run<D: Digest>(mut d: D, path: &std::path::Path) -> std::io::Result<Vec<u8>> {
            let mut f = std::fs::File::open(path)?;
            let mut buf = vec![0u8; 1 << 16];
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                d.update(&buf[..n]);
            }
            Ok(d.finalize().to_vec())
        }
        // only regular files (a FIFO would block, /dev/zero never ends)
        let real = std::fs::canonicalize(path)?;
        if crate::safeopen::in_system_folder(path) || crate::safeopen::in_system_folder(&real) || !std::fs::metadata(&real)?.is_file() {
            return Err(std::io::Error::other(crate::i18n::t("keine normale Datei (Gerät, FIFO, /proc, /sys, /dev)")));
        }
        let raw = match self {
            Hash::Md5 => run(md5::Md5::new(), path)?,
            Hash::Sha1 => run(sha1::Sha1::new(), path)?,
            Hash::Sha256 => run(sha2::Sha256::new(), path)?,
            Hash::Sha512 => run(sha2::Sha512::new(), path)?,
        };
        Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
    }
}

// ---------------------------------------------------------------------------
// case
// ---------------------------------------------------------------------------

/// "Satzanfang": lower case, the first letter of every sentence upper case
/// (at the start and after . ! ? followed by a blank or line break).
pub fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    let mut after_end = false;
    for c in text.chars() {
        if c.is_alphabetic() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
            after_end = false;
        } else {
            out.push(c);
            if matches!(c, '.' | '!' | '?') {
                after_end = true;
            } else if c.is_whitespace() {
                if after_end || c == '\n' && out.ends_with("\n\n") {
                    start = true;
                }
            } else if !c.is_numeric() {
                // quotes and brackets after the end keep it a sentence start
            } else {
                after_end = false;
                start = false;
            }
        }
    }
    out
}

/// "Satzanfang (blend)" like Notepad++: only the first letter of every
/// sentence becomes upper case, everything else stays as it is.
pub fn sentence_case_blend(text: &str) -> String {
    let lowered = sentence_case(text);
    text.chars()
        .zip(lowered.chars())
        .map(|(orig, s)| if s.is_uppercase() && orig.is_lowercase() { s } else { orig })
        .collect()
}

/// "iNVERTIEREN": every letter to the other case.
pub fn invert_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_uppercase() {
            out.extend(c.to_lowercase());
        } else if c.is_lowercase() {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// "zUfÄlLiG": every letter randomly upper or lower case (xorshift from `seed`).
pub fn random_case(text: &str, seed: u64) -> String {
    let mut x = seed | 1;
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        if !c.is_alphabetic() {
            out.push(c);
        } else if x & 1 == 1 {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// blank operations (on lines, like `lineops`)
// ---------------------------------------------------------------------------

/// Blanks at both ends of every line removed.
pub fn trim_both(lines: &[String]) -> Vec<String> {
    lines.iter().map(|l| l.trim_matches([' ', '\t']).to_string()).collect()
}

/// All lines joined into one, the line breaks replaced by one blank each.
pub fn eol_to_space(lines: &[String]) -> Vec<String> {
    vec![lines.join(" ")]
}

/// "Unnötige Leerzeichen und Zeilenenden entfernen": every line trimmed,
/// empty lines left out, the rest joined into one line with single blanks.
pub fn remove_unneeded_blanks(lines: &[String]) -> Vec<String> {
    let parts: Vec<&str> = lines.iter().map(|l| l.trim_matches([' ', '\t'])).filter(|l| !l.is_empty()).collect();
    vec![parts.join(" ")]
}

// ---------------------------------------------------------------------------
// brackets, offsets
// ---------------------------------------------------------------------------

/// "Alles zwischen passenden Klammern auswählen": the innermost (), [] or {}
/// around `cursor` (character index); returns the range INSIDE the brackets.
pub fn between_brackets(chars: &[char], cursor: usize) -> Option<(usize, usize)> {
    let open_of = |c: char| match c {
        ')' => Some('('),
        ']' => Some('['),
        '}' => Some('{'),
        _ => None,
    };
    let close_of = |c: char| match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    };
    let mut stack: Vec<char> = Vec::new();
    let mut i = cursor.min(chars.len());
    let open_at = loop {
        if i == 0 {
            return None;
        }
        i -= 1;
        let c = chars[i];
        if open_of(c).is_some() {
            stack.push(c);
        } else if let Some(cl) = close_of(c) {
            if stack.last() == Some(&cl) {
                stack.pop();
            } else if stack.is_empty() {
                break i;
            }
        }
    };
    let close = close_of(chars[open_at])?;
    let open = chars[open_at];
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate().skip(open_at + 1) {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return (k >= cursor).then_some((open_at + 1, k));
            }
            depth -= 1;
        }
    }
    None
}

/// "Gehe zu" with a byte offset: the character index of byte `byte` in the
/// text as stored (UTF-8, every line break `eol_len` bytes). A byte inside a
/// character or line break counts as that character.
pub fn char_at_byte(text: &str, byte: usize, eol_len: usize) -> usize {
    let mut b = 0usize;
    for (i, c) in text.chars().enumerate() {
        let len = if c == '\n' { eol_len } else { c.len_utf8() };
        if byte < b + len {
            return i;
        }
        b += len;
    }
    text.chars().count()
}

// ---------------------------------------------------------------------------
// tail -f
// ---------------------------------------------------------------------------

/// What monitoring does when the file size changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TailAction {
    Nothing,
    /// the file grew: read from this byte on and append
    Append(u64),
    /// it shrank (log rotation) or was rewritten: load it again
    Reload,
}

pub fn tail_action(known: u64, now: u64, rewritten: bool) -> TailAction {
    if now < known || (rewritten && now == known) {
        TailAction::Reload
    } else if now > known {
        TailAction::Append(known)
    } else {
        TailAction::Nothing
    }
}

/// How many of the new bytes can be shown now: an incomplete UTF-8 character
/// or a "\r" at the end (its "\n" may still come) waits for the next read.
pub fn complete_prefix(bytes: &[u8], utf8: bool) -> usize {
    let mut n = bytes.len();
    if utf8 {
        // back to the start of the last character
        let mut k = n;
        while k > 0 && n - k < 4 && bytes[k - 1] & 0xC0 == 0x80 {
            k -= 1;
        }
        if k > 0 {
            let lead = bytes[k - 1];
            let need = if lead >= 0xF0 { 4 } else if lead >= 0xE0 { 3 } else if lead >= 0xC0 { 2 } else { 1 };
            if n - (k - 1) < need {
                n = k - 1;
            }
        }
    }
    if n > 0 && bytes[n - 1] == b'\r' {
        n -= 1;
    }
    n
}

// ---------------------------------------------------------------------------
// bookmarked lines (Suchen → Lesezeichen)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkOp {
    Cut,
    Copy,
    Delete,
    /// every bookmarked line replaced by the clipboard text
    Paste,
    DeleteUnmarked,
    Invert,
}

/// One change of a line: `None` deletes it, `Some(t)` replaces its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineEdit {
    pub line: usize,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BookmarkResult {
    /// line changes, from the LAST line to the first (apply in this order)
    pub edits: Vec<LineEdit>,
    /// the bookmarked lines afterwards
    pub marks: Vec<usize>,
    /// text for the clipboard
    pub copied: Option<String>,
}

/// What a bookmark line command does with `lines` (bookmarks on `marks`).
pub fn bookmark_op(lines: &[String], marks: &[usize], op: BookmarkOp, clip: &str) -> BookmarkResult {
    let mut marked: Vec<usize> = marks.iter().copied().filter(|l| *l < lines.len()).collect();
    marked.sort_unstable();
    marked.dedup();
    let is_marked = |l: usize| marked.binary_search(&l).is_ok();
    let copied = || Some(marked.iter().map(|l| format!("{}\n", lines[*l])).collect::<String>());
    let delete = |which: &dyn Fn(usize) -> bool| -> Vec<LineEdit> {
        (0..lines.len()).rev().filter(|l| which(*l)).map(|line| LineEdit { line, text: None }).collect()
    };
    match op {
        BookmarkOp::Copy => BookmarkResult { edits: vec![], marks: marked.clone(), copied: copied() },
        BookmarkOp::Cut | BookmarkOp::Delete => BookmarkResult {
            edits: delete(&|l| is_marked(l)),
            marks: vec![],
            copied: if op == BookmarkOp::Cut { copied() } else { None },
        },
        BookmarkOp::DeleteUnmarked => {
            let edits = delete(&|l| !is_marked(l));
            // the kept lines move up: line k of the marked ones becomes line k
            BookmarkResult { edits, marks: (0..marked.len()).collect(), copied: None }
        }
        BookmarkOp::Paste => {
            let clip = crate::textio::normalize_eol(clip);
            let t = clip.strip_suffix('\n').unwrap_or(&clip).to_string();
            let added = t.matches('\n').count();
            let edits = marked.iter().rev().map(|&line| LineEdit { line, text: Some(t.clone()) }).collect();
            // each replaced line may now be several lines: the bookmark stays on its first one
            let marks = marked.iter().enumerate().map(|(k, l)| l + k * added).collect();
            BookmarkResult { edits, marks, copied: None }
        }
        BookmarkOp::Invert => BookmarkResult { edits: vec![], marks: (0..lines.len()).filter(|l| !is_marked(*l)).collect(), copied: None },
    }
}

/// Applies line edits (as from `bookmark_op`) to a list of lines.
#[cfg(test)]
pub fn apply_line_edits(lines: &[String], edits: &[LineEdit]) -> Vec<String> {
    let mut out = lines.to_vec();
    for e in edits {
        match &e.text {
            None => {
                out.remove(e.line);
            }
            Some(t) => out[e.line] = t.clone(),
        }
    }
    out.join("\n").split('\n').map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_format_keeps_order_numbers_and_strings() {
        let src = r#"{"b":1,"a":[1,2.50,{"x":12345678901234567890123}],"a":"dup \u00e9\n","e":{},"f":[]}"#;
        let out = json_format(src, "  ").unwrap();
        assert_eq!(
            out,
            "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2.50,\n    {\n      \"x\": 12345678901234567890123\n    }\n  ],\n  \"a\": \"dup \\u00e9\\n\",\n  \"e\": {},\n  \"f\": []\n}"
        );
        assert_eq!(json_minify(&out).unwrap(), src);
        assert_eq!(json_format("[1,2]", "\t").unwrap(), "[\n\t1,\n\t2\n]");
        assert_eq!(json_minify(" true ").unwrap(), "true");
    }

    #[test]
    fn json_errors_have_line_and_column() {
        let e = json_check("{\n  \"a\": 1,\n  \"b\" 2\n}").unwrap_err();
        assert_eq!((e.line, e.column), (3, 7), "{e}");
        let e = json_check("[1, 2,]").unwrap_err();
        assert_eq!((e.line, e.column), (1, 7));
        let e = json_check("{\"a\": 01}").unwrap_err();
        assert_eq!((e.line, e.column), (1, 8));
        assert!(json_check("{\"a\": \"x\ty\"}").is_err(), "raw tab in a string");
        assert!(json_check("[1] x").is_err());
        assert!(json_check("[\"\\q\"]").is_err());
        let e = json_check("{\"a\": [1, 2}").unwrap_err();
        assert_eq!(e.column, 12, "{e}");
        assert!(json_check("{\"a\": [1, 2]}").is_ok());
        assert!(json_check("").is_err());
    }

    #[test]
    fn xml_format_and_minify_keep_everything() {
        let src = "<?xml version=\"1.0\"?>\n<!DOCTYPE r [<!ENTITY me \"Ich\">]>\n<r a='1'><!-- c --><b>text &amp; &me; &#x41;</b><c/><d><![CDATA[<x>]]></d><p>mixed <i>x</i> end</p><?pi data?></r>";
        let out = xml_format(src, "  ").unwrap();
        assert_eq!(
            out,
            "<?xml version=\"1.0\"?>\n<!DOCTYPE r [<!ENTITY me \"Ich\">]>\n<r a='1'>\n  <!-- c -->\n  <b>text &amp; &me; &#x41;</b>\n  <c/>\n  <d><![CDATA[<x>]]></d>\n  <p>mixed <i>x</i> end</p>\n  <?pi data?>\n</r>"
        );
        let min = xml_minify(&out).unwrap();
        assert_eq!(min, "<?xml version=\"1.0\"?><!DOCTYPE r [<!ENTITY me \"Ich\">]><r a='1'><!-- c --><b>text &amp; &me; &#x41;</b><c/><d><![CDATA[<x>]]></d><p>mixed <i>x</i> end</p><?pi data?></r>");
        // formatting twice changes nothing
        assert_eq!(xml_format(&out, "  ").unwrap(), out);
    }

    #[test]
    fn xml_errors_have_line_and_column() {
        let e = xml_check("<a>\n  <b>\n</a>").unwrap_err();
        assert_eq!((e.line, e.column), (3, 1), "{e}");
        assert!(e.message.contains("<b>"));
        let e = xml_check("<a x=\"1\" x=\"2\"/>").unwrap_err();
        assert_eq!((e.line, e.column), (1, 10));
        assert!(xml_check("<a>&nbsp;</a>").is_err(), "unknown entity without DTD");
        assert!(xml_check("<a>Fish & Chips</a>").is_err());
        assert!(xml_check("<a/><b/>").is_err(), "two roots");
        assert!(xml_check("<a><!-- x -- y --></a>").is_err());
        assert!(xml_check("<a>\n<b>").is_err());
        assert!(xml_check(" <?xml version=\"1.0\"?><a/>").is_err());
        assert!(xml_check("<a b=\"<\"/>").is_err());
        let e = xml_check("<a>\n</a>\ntext").unwrap_err();
        assert_eq!((e.line, e.column), (3, 1));
        assert!(xml_check("<a xmlns:x=\"u\"><x:b/>\n</a>\n").is_ok());
    }

    #[test]
    fn base64_url_hex_roundtrip_and_errors() {
        for t in ["", "f", "fo", "foo", "foob", "Grüße ✓"] {
            for url in [false, true] {
                let e = base64_encode(t.as_bytes(), url);
                assert_eq!(utf8_result(base64_decode(&e).unwrap()).unwrap(), t);
            }
        }
        assert_eq!(base64_encode(b"foob", false), "Zm9vYg==");
        assert_eq!(base64_encode(&[0xfb, 0xff], false), "+/8=");
        assert_eq!(base64_encode(&[0xfb, 0xff], true), "-_8");
        assert_eq!(base64_decode("Zm9v\nYmFy").unwrap(), b"foobar");
        assert!(base64_decode("Zm9v!").is_err());
        assert!(base64_decode("Z").is_err());
        assert!(base64_decode("Zg=x").is_err());
        // valid Base64, but not UTF-8: an error instead of garbage
        assert!(utf8_result(base64_decode("//79").unwrap()).is_err());
        assert_eq!(url_encode("a b/ä~"), "a%20b%2F%C3%A4~");
        assert_eq!(utf8_result(url_decode("a%20b%2F%C3%A4+").unwrap()).unwrap(), "a b/ä+");
        assert!(url_decode("100%").is_err());
        assert!(utf8_result(url_decode("%FF").unwrap()).is_err());
        assert_eq!(hex_encode("Hallo".as_bytes()), "48616C6C6F");
        assert_eq!(utf8_result(hex_decode("48 61\n6c6C 6f").unwrap()).unwrap(), "Hallo");
        assert!(hex_decode("486").is_err());
        assert!(hex_decode("4G").is_err());
    }

    #[test]
    fn hashes() {
        assert_eq!(Hash::Md5.of(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(Hash::Sha1.of(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(Hash::Sha256.of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(Hash::Sha512.of(b"abc").starts_with("ddaf35a193617aba"));
        let p = crate::testdir::root().join(format!("kladde-hash-{}", std::process::id()));
        std::fs::write(&p, vec![b'x'; 200_000]).unwrap();
        assert_eq!(Hash::Sha256.of_file(&p).unwrap(), Hash::Sha256.of(&vec![b'x'; 200_000]));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn hashing_refuses_devices_and_fifos() {
        // round 17: /dev/zero never ends, a FIFO blocks – both refused at once
        let fifo = crate::testdir::root().join(format!("kladde-hash-fifo-{}", std::process::id()));
        let _ = std::fs::remove_file(&fifo);
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: mkfifo on a path we own
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        for p in [std::path::PathBuf::from("/dev/zero"), fifo.clone()] {
            let (tx, rx) = std::sync::mpsc::channel();
            let p2 = p.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Hash::Md5.of_file(&p2).is_err());
            });
            let r = rx.recv_timeout(std::time::Duration::from_secs(3));
            assert_eq!(r, Ok(true), "{} not refused within 3 s", p.display());
        }
        let _ = std::fs::remove_file(&fifo);
    }

    #[test]
    fn case_conversions() {
        assert_eq!(sentence_case("hELLO wORLD. this is IT! ok? (yes) fine"), "Hello world. This is it! Ok? (Yes) fine");
        assert_eq!(sentence_case("one\n\ntwo"), "One\n\nTwo");
        assert_eq!(invert_case("Hallo Welt ß"), "hALLO wELT SS");
        let r = random_case("abcdefghijklmnop", 42);
        assert_eq!(r.to_lowercase(), "abcdefghijklmnop");
        assert!(r.chars().any(|c| c.is_uppercase()) && r.chars().any(|c| c.is_lowercase()));
        assert_eq!(random_case("12 -", 1), "12 -");
    }

    #[test]
    fn blank_operations() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(trim_both(&l(&["  a ", "\tb\t", ""])), l(&["a", "b", ""]));
        assert_eq!(eol_to_space(&l(&["a", "b ", "c"])), l(&["a b  c"]));
        assert_eq!(remove_unneeded_blanks(&l(&["  a ", "", "\tb", "c  "])), l(&["a b c"]));
    }

    #[test]
    fn brackets_and_offsets() {
        let c: Vec<char> = "f(a, [b, c], {d})".chars().collect();
        assert_eq!(between_brackets(&c, 7), Some((6, 10)), "inside [ ]");
        assert_eq!(between_brackets(&c, 3), Some((2, 16)), "inside ( )");
        assert_eq!(between_brackets(&c, 0), None);
        let c: Vec<char> = "(a)".chars().collect();
        assert_eq!(between_brackets(&c, 3), None, "after the closing bracket");
        assert_eq!(char_at_byte("aä\nb", 0, 1), 0);
        assert_eq!(char_at_byte("aä\nb", 2, 1), 1, "inside ä");
        assert_eq!(char_at_byte("aä\nb", 3, 1), 2);
        assert_eq!(char_at_byte("aä\nb", 4, 1), 3);
        assert_eq!(char_at_byte("aä\nb", 5, 2), 3, "CRLF counts 2 bytes");
        assert_eq!(char_at_byte("ab", 99, 1), 2);
    }

    #[test]
    fn bookmark_line_commands() {
        let lines: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        let marks = [1, 3];
        let r = bookmark_op(&lines, &marks, BookmarkOp::Copy, "");
        assert_eq!(r.copied.as_deref(), Some("b\nd\n"));
        assert!(r.edits.is_empty());
        let r = bookmark_op(&lines, &marks, BookmarkOp::Cut, "");
        assert_eq!(apply_line_edits(&lines, &r.edits), vec!["a", "c"]);
        assert_eq!((r.copied.as_deref(), r.marks.len()), (Some("b\nd\n"), 0));
        let r = bookmark_op(&lines, &marks, BookmarkOp::DeleteUnmarked, "");
        assert_eq!(apply_line_edits(&lines, &r.edits), vec!["b", "d"]);
        assert_eq!(r.marks, vec![0, 1]);
        let r = bookmark_op(&lines, &marks, BookmarkOp::Paste, "X\nY\n");
        assert_eq!(apply_line_edits(&lines, &r.edits), vec!["a", "X", "Y", "c", "X", "Y"]);
        assert_eq!(r.marks, vec![1, 4]);
        let r = bookmark_op(&lines, &marks, BookmarkOp::Invert, "");
        assert_eq!(r.marks, vec![0, 2]);
        // edits go from the last line to the first
        let r = bookmark_op(&lines, &marks, BookmarkOp::Delete, "");
        assert_eq!(r.edits.iter().map(|e| e.line).collect::<Vec<_>>(), vec![3, 1]);
    }

    #[test]
    fn tail_decisions() {
        assert_eq!(tail_action(100, 150, false), TailAction::Append(100));
        assert_eq!(tail_action(100, 40, false), TailAction::Reload);
        assert_eq!(tail_action(100, 100, true), TailAction::Reload);
        assert_eq!(tail_action(100, 100, false), TailAction::Nothing);
        assert_eq!(complete_prefix(b"abc\r", true), 3);
        assert_eq!(complete_prefix("aé".as_bytes(), true), 3);
        assert_eq!(complete_prefix(&"aé".as_bytes()[..2], true), 1, "half an é waits");
        assert_eq!(complete_prefix(&"a€".as_bytes()[..3], true), 1);
        assert_eq!(complete_prefix(b"ab\xe9", false), 3, "single-byte encodings");
    }
}
