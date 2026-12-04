// SPDX-License-Identifier: GPL-3.0-or-later
//! A small, safe XML reader for the files Kladde++ imports (Notepad++ UDL and
//! autoCompletion lists, round 20): elements, attributes, text, comments and
//! CDATA. Never loads anything from outside: a DOCTYPE is skipped, entities
//! other than the five predefined ones and character references stay as they
//! are (no "billion laughs", no external files). Size, depth and number of
//! elements are limited.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// the text directly inside (all pieces joined)
    pub text: String,
}

impl Element {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
    /// Direct children with this name (case-insensitive).
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name.eq_ignore_ascii_case(name))
    }
    pub fn first(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name.eq_ignore_ascii_case(name))
    }
    /// Every element below (depth first) with this name.
    pub fn descendants<'a>(&'a self, name: &'a str, out: &mut Vec<&'a Element>) {
        for c in &self.children {
            if c.name.eq_ignore_ascii_case(name) {
                out.push(c);
            }
            c.descendants(name, out);
        }
    }
}

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 64;
const MAX_ELEMENTS: usize = 400_000;

/// The predefined entities and character references; anything else stays.
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        // only the next few bytes are searched (linear even for "&&&&…")
        let mut lim = after.len().min(13);
        while !after.is_char_boundary(lim) {
            lim -= 1;
        }
        let Some(end) = after[..lim].find(';') else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let ent = &after[1..end];
        let c = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            // a NUL or other control character from a reference is dropped
            Some(c) if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            Some(c) => out.push(c),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn attributes(tag: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let b = tag.as_bytes();
    let mut i = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let ns = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'/' {
            i += 1;
        }
        let name = &tag[ns..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            i += 1;
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let q = b[i];
        if q != b'"' && q != b'\'' {
            return Err(crate::tr!("Attribut „{name}“ ohne Anführungszeichen"));
        }
        let vs = i + 1;
        let Some(len) = tag[vs..].find(q as char) else { return Err(crate::tr!("Attribut „{name}“ nicht abgeschlossen")) };
        out.push((name.to_string(), unescape(&tag[vs..vs + len])));
        i = vs + len + 1;
    }
    Ok(out)
}

/// Reads `xml` into its root element.
pub fn parse(xml: &str) -> Result<Element, String> {
    if xml.len() > MAX_BYTES {
        return Err(crate::tr!("Die Datei ist zu groß (höchstens {} MB).", MAX_BYTES / 1024 / 1024));
    }
    let xml = xml.trim_start_matches('\u{feff}');
    let mut stack: Vec<Element> = vec![Element { name: "#document".into(), ..Default::default() }];
    let mut count = 0usize;
    let mut rest = xml;
    loop {
        let Some(lt) = rest.find('<') else {
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape(rest));
            }
            break;
        };
        if lt > 0 {
            let t = unescape(&rest[..lt]);
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&t);
            }
        }
        rest = &rest[lt + 1..];
        if let Some(r) = rest.strip_prefix("!--") {
            let e = r.find("-->").ok_or(crate::i18n::t("Kommentar nicht abgeschlossen"))?;
            rest = &r[e + 3..];
            continue;
        }
        if let Some(r) = rest.strip_prefix("![CDATA[") {
            let e = r.find("]]>").ok_or(crate::i18n::t("CDATA nicht abgeschlossen"))?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&r[..e]);
            }
            rest = &r[e + 3..];
            continue;
        }
        if rest.starts_with("!DOCTYPE") || rest.starts_with("!doctype") {
            // skipped – with its internal subset; nothing in it is used
            let mut depth = 0i32;
            let mut end = None;
            for (i, c) in rest.char_indices() {
                match c {
                    '[' => depth += 1,
                    ']' => depth -= 1,
                    '>' if depth <= 0 => {
                        end = Some(i);
                        break;
                    }
                    _ => {}
                }
            }
            let e = end.ok_or(crate::i18n::t("DOCTYPE nicht abgeschlossen"))?;
            rest = &rest[e + 1..];
            continue;
        }
        if let Some(r) = rest.strip_prefix('?') {
            let e = r.find("?>").ok_or(crate::i18n::t("Verarbeitungsanweisung nicht abgeschlossen"))?;
            rest = &r[e + 2..];
            continue;
        }
        // a tag: find its end outside quotes
        let mut q: Option<char> = None;
        let mut gt = None;
        for (i, c) in rest.char_indices() {
            match (q, c) {
                (None, '"' | '\'') => q = Some(c),
                (Some(x), c) if c == x => q = None,
                (None, '>') => {
                    gt = Some(i);
                    break;
                }
                _ => {}
            }
        }
        let gt = gt.ok_or(crate::i18n::t("Tag nicht abgeschlossen"))?;
        let tag = rest[..gt].trim();
        rest = &rest[gt + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim();
            if stack.len() < 2 {
                return Err(crate::tr!("Unerwartetes </{name}>"));
            }
            let el = stack.pop().unwrap_or_default();
            if !el.name.eq_ignore_ascii_case(name) {
                return Err(crate::tr!("</{name}> passt nicht zu <{}>", el.name));
            }
            if let Some(top) = stack.last_mut() {
                top.children.push(el);
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let inner = tag.trim_end_matches('/').trim();
        let name = inner.split(|c: char| c.is_whitespace()).next().unwrap_or("").to_string();
        if name.is_empty() {
            return Err(crate::i18n::t("Tag ohne Namen").into());
        }
        count += 1;
        if count > MAX_ELEMENTS {
            return Err(crate::i18n::t("Zu viele Elemente").into());
        }
        let el = Element { name, attrs: attributes(inner)?, ..Default::default() };
        if self_closing {
            if let Some(top) = stack.last_mut() {
                top.children.push(el);
            }
        } else {
            if stack.len() > MAX_DEPTH {
                return Err("Zu tief verschachtelt".into());
            }
            stack.push(el);
        }
    }
    if stack.len() != 1 {
        return Err(crate::tr!("<{}> nicht abgeschlossen", stack.last().map(|e| e.name.as_str()).unwrap_or("?")));
    }
    let doc = stack.pop().unwrap_or_default();
    doc.children.into_iter().next().ok_or_else(|| crate::i18n::t("Kein XML-Inhalt").to_string())
}

/// Text for XML (attributes and content).
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_elements_attributes_text() {
        let r = parse("<?xml version=\"1.0\"?>\n<!-- c --><a x='1' y=\"&lt;2&gt;\"><b>t&amp;u</b><c/><![CDATA[<raw>]]></a>").unwrap();
        assert_eq!(r.name, "a");
        assert_eq!(r.attr("Y"), Some("<2>"));
        assert_eq!(r.first("b").unwrap().text, "t&u");
        assert!(r.first("c").is_some());
        assert!(r.text.contains("<raw>"));
    }

    #[test]
    fn never_expands_foreign_entities() {
        let x = "<!DOCTYPE a [<!ENTITY e SYSTEM \"file:///etc/passwd\"><!ENTITY l \"lol\">]><a>&e;&l;&#65;&#0;</a>";
        let r = parse(x).unwrap();
        assert_eq!(r.text, "&e;&l;A");
    }

    #[test]
    fn limits_and_errors() {
        assert!(parse("<a><b></a>").is_err());
        assert!(parse("<a").is_err());
        let deep = "<a>".repeat(100) + &"</a>".repeat(100);
        assert!(parse(&deep).is_err());
        assert!(parse(&"x".repeat(MAX_BYTES + 1)).is_err());
        assert_eq!(escape("a<\"b\0"), "a&lt;&quot;b");
    }
}
