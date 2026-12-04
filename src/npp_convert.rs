// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer tool (tests only, never part of the app): converts Notepad++ theme
//! XML files into GtkSourceView style schemes and vendors them into
//! `data/npp-themes/`, so the app ships them and needs no network at runtime.
//!
//! Sources (both GPL-3.0-or-later):
//! * github.com/notepad-plus-plus/notepad-plus-plus – PowerEditor/installer/themes
//! * github.com/notepad-plus-plus/nppThemes – themes/ (index themes/.toc.json)
//!
//! Refresh with: `cargo test --bin kladde-gtk vendor_themes -- --ignored`

use std::collections::HashMap;

use gtk::gio;
use gtk::prelude::*;

/// Theme file name ("Dark+ Modern.xml") -> scheme id ("nppt-dark-modern").
pub fn scheme_id(prefix: &str, file: &str) -> String {
    let stem = file.strip_suffix(".xml").unwrap_or(file);
    let mut id = String::from(prefix);
    let mut dash = false;
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
            dash = false;
        } else if !dash {
            id.push('-');
            dash = true;
        }
    }
    id.trim_end_matches('-').to_string()
}

pub fn display_name(file: &str) -> String {
    file.strip_suffix(".xml").unwrap_or(file).to_string()
}

// ---------------------------------------------------------------------------
// download (blocking)
// ---------------------------------------------------------------------------
fn encode_path(p: &str) -> String {
    let mut out = String::new();
    for b in p.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn http_get(host: &str, path: &str, redirects: u32) -> Result<Vec<u8>, String> {
    let client = gio::SocketClient::new();
    client.set_tls(true);
    client.set_timeout(30);
    let conn = client
        .connect_to_host(host, 443, None::<&gio::Cancellable>)
        .map_err(|e| crate::tr!("Keine Verbindung zu {host}: {}", e.message()))?;
    let req = format!(
        // name-check: keep (the HTTP client name stays)
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Kladde/{}\r\nAccept: */*\r\nConnection: close\r\n\r\n",
        env!("CARGO_PKG_VERSION")
    );
    conn.output_stream()
        .write_all(req.as_bytes(), None::<&gio::Cancellable>)
        .map_err(|e| e.message().to_string())?;
    let input = conn.input_stream();
    let mut raw = Vec::new();
    loop {
        let b = input
            .read_bytes(64 * 1024, None::<&gio::Cancellable>)
            .map_err(|e| e.message().to_string())?;
        if b.is_empty() {
            break;
        }
        raw.extend_from_slice(&b);
        if raw.len() > 8 * 1024 * 1024 {
            return Err(crate::i18n::t("Antwort ist zu groß").into());
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(crate::i18n::t("Ungültige Antwort vom Server"))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body = raw[split + 4..].to_vec();
    let mut lines = head.lines();
    let status: u32 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    if (300..400).contains(&status) && redirects > 0 {
        let loc = headers.get("location").ok_or(crate::i18n::t("Weiterleitung ohne Ziel"))?;
        let rest = loc.strip_prefix("https://").ok_or(crate::i18n::t("Weiterleitung auf unsichere Adresse"))?;
        let (h, p) = rest.split_once('/').map(|(h, p)| (h.to_string(), format!("/{p}"))).unwrap_or((rest.to_string(), "/".into()));
        return http_get(&h, &p, redirects - 1);
    }
    if status != 200 {
        return Err(crate::tr!("Server antwortet mit Status {status}"));
    }
    if headers.get("transfer-encoding").map(|v| v.to_ascii_lowercase().contains("chunked")).unwrap_or(false) {
        return dechunk(&body);
    }
    Ok(body)
}

fn dechunk(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let nl = data.windows(2).position(|w| w == b"\r\n").ok_or(crate::i18n::t("Defekte Chunk-Kodierung"))?;
        let size_str = String::from_utf8_lossy(&data[..nl]);
        let size = usize::from_str_radix(size_str.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| crate::i18n::t("Defekte Chunk-Kodierung"))?;
        data = &data[nl + 2..];
        if size == 0 {
            return Ok(out);
        }
        if data.len() < size {
            return Err(crate::i18n::t("Antwort unvollständig").into());
        }
        out.extend_from_slice(&data[..size]);
        data = data.get(size + 2..).unwrap_or(&[]);
    }
}

/// The theme file names listed in `themes/.toc.json`.

// ---------------------------------------------------------------------------
// conversion
// ---------------------------------------------------------------------------

#[derive(Clone, Default, Debug)]
struct St {
    fg: Option<String>,
    bg: Option<String>,
    font_style: u32,
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn attrs(tag: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].split_whitespace().last().unwrap_or("").to_string();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(end) = after[1..].find(q) else { break };
        out.insert(key, unescape(&after[1..1 + end]));
        rest = &after[1 + end + 1..];
    }
    out
}

fn color(v: Option<&String>) -> Option<String> {
    let v = v?.trim().trim_start_matches('#');
    (v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", v.to_ascii_uppercase()))
}

fn style_of(a: &HashMap<String, String>) -> St {
    St {
        fg: color(a.get("fgColor")),
        bg: color(a.get("bgColor")),
        font_style: a.get("fontStyle").and_then(|s| s.trim().parse().ok()).unwrap_or(0),
    }
}

type Parsed = (HashMap<String, St>, HashMap<(String, String), St>);

fn parse(xml: &str) -> Parsed {
    // drop comments
    let mut text = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(s) = rest.find("<!--") {
        text.push_str(&rest[..s]);
        match rest[s..].find("-->") {
            Some(e) => rest = &rest[s + e + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);

    let mut global = HashMap::new();
    let mut lexers = HashMap::new();
    let mut lexer: Option<String> = None;
    let mut rest = text.as_str();
    while let Some(lt) = rest.find('<') {
        let Some(gt) = rest[lt..].find('>') else { break };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        let name: String = tag.chars().take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>').collect();
        match name.as_str() {
            "LexerType" => lexer = attrs(tag).get("name").map(|s| s.to_ascii_lowercase()),
            "" if tag.starts_with("/LexerType") => lexer = None,
            "WordsStyle" => {
                if let Some(l) = &lexer {
                    let a = attrs(tag);
                    if let Some(n) = a.get("name") {
                        lexers.insert((l.clone(), n.to_ascii_uppercase()), style_of(&a));
                    }
                }
            }
            "WidgetStyle" => {
                let a = attrs(tag);
                if let Some(n) = a.get("name") {
                    global.insert(n.to_ascii_lowercase(), style_of(&a));
                }
            }
            _ => {}
        }
    }
    (global, lexers)
}

fn blend(a: &str, b: &str, t: f64) -> String {
    let p = |s: &str, i: usize| u8::from_str_radix(&s[1 + i * 2..3 + i * 2], 16).unwrap_or(0) as f64;
    let c = |i: usize| (p(a, i) * t + p(b, i) * (1.0 - t)).round() as u8;
    format!("#{:02X}{:02X}{:02X}", c(0), c(1), c(2))
}

/// GtkSourceView style names filled from one Notepad++ style, per lexer.
const LEXER_MAP: &[(&str, &str, &[&str])] = &[
    ("cpp", "DEFAULT", &["def:identifier", "def:function", "def:variable"]),
    ("cpp", "COMMENT", &["def:comment"]),
    ("cpp", "COMMENT LINE", &["def:shebang"]),
    ("cpp", "COMMENT DOC", &["def:doc-comment"]),
    ("cpp", "COMMENT DOC KEYWORD", &["def:doc-comment-element"]),
    ("cpp", "INSTRUCTION WORD", &["def:keyword", "def:statement", "def:boolean", "def:special-constant", "def:heading"]),
    ("cpp", "TYPE WORD", &["def:type", "def:builtin"]),
    ("cpp", "NUMBER", &["def:number", "def:floating-point", "def:decimal", "def:base-n-integer", "def:constant"]),
    ("cpp", "STRING", &["def:string", "def:inline-code"]),
    ("cpp", "CHARACTER", &["def:character", "def:special-char"]),
    ("cpp", "OPERATOR", &["def:operator"]),
    ("cpp", "PREPROCESSOR", &["def:preprocessor"]),
    ("rust", "LINE COMMENT", &["rust:comment"]),
    ("rust", "KEYWORDS 1", &["rust:keyword", "rust:boolean", "rust:self"]),
    ("rust", "KEYWORDS 2", &["rust:type"]),
    ("rust", "NUMBER", &["rust:number"]),
    ("rust", "REGULAR STRING", &["rust:string"]),
    ("rust", "CHARACTER", &["rust:char"]),
    ("rust", "LIFETIME", &["rust:lifetime"]),
    ("rust", "MACRO", &["rust:macro", "rust:attribute"]),
    ("rust", "IDENTIFIER", &["rust:identifier", "rust:scope"]),
    ("python", "KEYWORDS", &["python:keyword", "python:boolean"]),
    ("python", "NUMBER", &["python:decimal", "python:floating-point", "python:base-n-integer", "python:complex"]),
    ("python", "STRING", &["python:string"]),
    ("python", "TRIPLE", &["python:multiline-string"]),
    ("python", "DEF NAME", &["python:function-name"]),
    ("python", "CLASS NAME", &["python:class-name"]),
    ("python", "BUILTINS", &["python:builtin-function", "python:builtin-object", "python:builtin-constant"]),
    ("python", "DECORATOR", &["python:decorator"]),
    ("python", "OPERATOR", &["python:operator"]),
    ("html", "TAG", &["xml:element-name", "html:tag"]),
    ("html", "ATTRIBUTE", &["xml:attribute-name", "html:attrib-name"]),
    ("html", "DOUBLE STRING", &["xml:attribute-value", "html:attrib-value"]),
    ("html", "ENTITY", &["xml:entity"]),
    ("html", "SGML COMMAND", &["xml:doctype", "html:dtd"]),
    ("html", "CDATA", &["xml:cdata"]),
    ("css", "TAG", &["css:type-selector"]),
    ("css", "CLASS", &["css:class-selector"]),
    ("css", "ID", &["css:id-selector"]),
    ("css", "PSEUDOCLASS", &["css:pseudo-class", "css:pseudo-selector"]),
    ("css", "PSEUDOELEMENT", &["css:pseudo-element"]),
    ("css", "IDENTIFIER", &["css:property-name"]),
    ("css", "VALUE", &["css:keyword", "css:color", "css:number", "css:dimension", "css:integer"]),
    ("css", "DIRECTIVE", &["css:at-rule"]),
    ("css", "DOUBLE STRING", &["css:string"]),
];

/// Paket I: themes that are not bundled – their own license is not clearly
/// compatible with GPL-3.0 (the file name in the Notepad++ repository, why).
pub const EXCLUDED: &[(&str, &str)] = &[
    ("DansLeRuSH-Dark.xml", "CC BY-NC-SA 3.0 (non-commercial) besides an MIT text"),
    ("DarkModeDefault.xml", "GPL2 (without \"or later\")"),
    ("Zenburn.xml", "GPL2 (without \"or later\")"),
    ("Deep Black.xml", "\"GNU Free License\" (unclear which; GFDL is not GPL-compatible)"),
    ("Ruby Blue.xml", "\"GNU Free License\" (unclear which; GFDL is not GPL-compatible)"),
    ("Vibrant Ink.xml", "\"GNU Free License\" (unclear which; GFDL is not GPL-compatible)"),
    ("HotFudgeSundae.xml", "CC BY 3.0"),
    ("MossyLawn.xml", "CC BY 3.0"),
    ("Navajo.xml", "CC BY 3.0"),
    ("Solarized-light.xml", "CC BY 3.0"),
    ("Solarized.xml", "CC BY 3.0"),
    ("khaki.xml", "CC BY 3.0"),
];

/// Paket I: the theme's own notes – author and license – from the first
/// comment of the original file: an MIT text whole (it has to go along),
/// else the lines that name the author or the license. (author, note)
pub fn license_note(xml: &str) -> (Option<String>, String) {
    // (every comment before the styles: some themes name their license in a second one)
    let head_end = xml.find("<LexerStyles").or_else(|| xml.find("<GlobalStyles")).unwrap_or(xml.len()).min(16_000);
    let mut c = String::new();
    let mut rest = &xml[..xml.floor_char_boundary(head_end)];
    while let Some(start) = rest.find("<!--") {
        let Some(len) = rest[start + 4..].find("-->") else { break };
        c.push_str(&rest[start + 4..start + 4 + len]);
        c.push('\n');
        rest = &rest[start + 4 + len + 3..];
    }
    if c.is_empty() {
        return (None, String::new());
    }
    let c: String = c.chars().take(6000).collect();
    let lines: Vec<&str> = c.lines().map(str::trim).filter(|l| !l.is_empty() && *l != "//").collect();
    let is_note = |l: &str| {
        let low = l.to_lowercase();
        ["author", "created by", "copyright", "licence", "license", "theme by", "source:"].iter().any(|k| low.contains(k))
    };
    let note = if c.contains("Permission is hereby granted") {
        lines.join("\n")
    } else {
        lines.iter().filter(|l| is_note(l)).take(8).cloned().collect::<Vec<_>>().join("\n")
    };
    let author = lines.iter().find_map(|l| {
        let low = l.to_lowercase();
        for key in ["author:", "created by:", "theme by"] {
            if let Some(i) = low.find(key) {
                let v = l[i + key.len()..].trim().trim_start_matches(':').trim();
                if !v.is_empty() {
                    return Some(v.chars().take(80).collect::<String>());
                }
            }
        }
        if let Some(i) = low.find("copyright (c)") {
            return Some(l[i + "copyright (c)".len()..].trim().chars().take(80).collect::<String>());
        }
        None
    });
    // (a comment can't hold "--")
    (author.map(|a| a.replace("--", "-")), note.replace("--", "-"))
}

pub fn convert(xml: &str, id: &str, name: &str, source: &str) -> Result<String, String> {
    let (global, lexers) = parse(xml);
    let default = global.get("default style").ok_or(crate::i18n::t("Kein Notepad++-Theme (\"Default Style\" fehlt)"))?;
    let fg = default.fg.clone().unwrap_or_else(|| "#000000".into());
    let bg = default.bg.clone().unwrap_or_else(|| "#FFFFFF".into());
    let g = |n: &str| global.get(n).cloned().unwrap_or_default();

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    // Paket I: the theme's own author and license go along (an MIT text whole)
    let (author, note) = license_note(xml);
    let note_text = if note.is_empty() {
        "  (no own notes – the license of the repository it comes from applies)".to_string()
    } else {
        note.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n")
    };
    out.push_str(&format!(
        "<!--\n  Converted by Kladde++ from a Notepad++ theme: {}\n  The theme's own notes (author, license), as in the original:\n{}\n  See THIRD-PARTY.md and data/npp-themes/SOURCES.md.\n-->\n",
        source.replace("--", "-"),
        note_text
    ));
    out.push_str(&crate::tr!(
        "<style-scheme id=\"{}\" name=\"{}\" version=\"1.0\">\n  <author>{}</author>\n  <description>{} – Notepad++-Theme</description>\n",
        escape(id),
        escape(name),
        escape(author.as_deref().unwrap_or("Notepad++ themes")),
        escape(name)
    ));
    let mut line = |style: &str, fg: Option<&str>, bg: Option<&str>, font_style: u32| {
        if fg.is_none() && bg.is_none() && font_style == 0 {
            return;
        }
        let mut s = format!("  <style name=\"{style}\"");
        if let Some(c) = fg {
            s.push_str(&format!(" foreground=\"{c}\""));
        }
        if let Some(c) = bg {
            s.push_str(&format!(" background=\"{c}\""));
        }
        if font_style & 1 != 0 {
            s.push_str(" bold=\"true\"");
        }
        if font_style & 2 != 0 {
            s.push_str(" italic=\"true\"");
        }
        if font_style & 4 != 0 {
            s.push_str(" underline=\"single\"");
        }
        s.push_str("/>\n");
        out.push_str(&s);
    };

    // global styles
    line("text", Some(&fg), Some(&bg), 0);
    line("selection", None, g("selected text colour").bg.as_deref(), 0);
    line("current-line", None, g("current line background colour").bg.as_deref(), 0);
    let ln = g("line number margin");
    line("line-numbers", ln.fg.as_deref(), ln.bg.as_deref(), 0);
    line("current-line-number", Some(&fg), ln.bg.as_deref(), 1);
    line("cursor", g("caret colour").fg.as_deref(), None, 0);
    line("secondary-cursor", g("multi-edit carets color").fg.as_deref(), None, 0);
    line("right-margin", g("edge colour").fg.as_deref(), Some(&bg), 0);
    line("draw-spaces", g("white space symbol").fg.as_deref(), None, 0);
    let brace = g("brace highlight style");
    line("bracket-match", brace.fg.as_deref(), None, brace.font_style & 3);
    line("bracket-mismatch", g("bad brace colour").fg.as_deref(), None, 0);
    if let Some(mark) = g("find mark style").bg {
        line("search-match", None, Some(&blend(&mark, &bg, 0.45)), 0);
    }

    // token styles
    for (lexer, npp_name, gsv_names) in LEXER_MAP {
        let Some(st) = lexers.get(&(lexer.to_string(), npp_name.to_string())) else { continue };
        let token_bg = st.bg.as_deref().filter(|b| !b.eq_ignore_ascii_case(&bg));
        for gsv in gsv_names.iter() {
            line(gsv, st.fg.as_deref(), token_bg, st.font_style);
        }
    }
    out.push_str("</style-scheme>\n");
    Ok(out)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_small_theme() {
        let xml = r#"<NotepadPlus><LexerStyles>
            <LexerType name="cpp" desc="C++" ext="">
              <WordsStyle name="INSTRUCTION WORD" styleID="5" fgColor="0000FF" bgColor="FFFFFF" fontStyle="1">if else</WordsStyle>
              <!-- <WordsStyle name="NUMBER" fgColor="123456"/> -->
              <WordsStyle name="NUMBER" styleID="4" fgColor="FF8000" bgColor="FFFFFF" fontStyle="0" />
            </LexerType></LexerStyles>
            <GlobalStyles><WidgetStyle name="Default Style" styleID="32" fgColor="000000" bgColor="FFFFFF" fontStyle="0"/>
            <WidgetStyle name="Find Mark Style" styleID="31" bgColor="FF0000" /></GlobalStyles></NotepadPlus>"#;
        let out = convert(xml, "npp-test", "Test & Co", "test").unwrap();
        assert!(out.contains(r##"<style name="def:keyword" foreground="#0000FF" bold="true"/>"##));
        assert!(out.contains(r##"<style name="def:number" foreground="#FF8000"/>"##));
        assert!(!out.contains("123456"));
        assert!(out.contains("Test &amp; Co"));
        assert_eq!(scheme_id("nppt-", "Dark+ Modern.xml"), "nppt-dark-modern");
    }
}


#[cfg(test)]
mod vendor {
    use super::*;
    use serde_json::Value;

    fn api(path: &str) -> Value {
        let (p, q) = path.split_once('?').map(|(p, q)| (p, format!("?{q}"))).unwrap_or((path, String::new()));
        let body = http_get("api.github.com", &format!("{}{q}", encode_path(p)), 3).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_slice(&body).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn head_sha(repo: &str, branch: &str) -> String {
        api(&format!("/repos/{repo}/commits/{branch}"))["sha"].as_str().expect("sha").to_string()
    }

    fn raw(repo: &str, sha: &str, path: &str) -> String {
        // Paket I: KLADDE_THEMES_FROM=<folder> reads the originals saved there
        // (<scheme id>.xml, fetched at the pinned commits) instead of GitHub
        if let Ok(dir) = std::env::var("KLADDE_THEMES_FROM") {
            let file = path.rsplit('/').next().unwrap_or(path);
            let prefix = if repo.ends_with("nppThemes") { "nppt-" } else { "npp-" };
            let p = std::path::Path::new(&dir).join(format!("{}.xml", scheme_id(prefix, file)));
            if let Ok(b) = std::fs::read(&p) {
                return String::from_utf8_lossy(&b).into_owned();
            }
        }
        let body = http_get("raw.githubusercontent.com", &encode_path(&format!("/{repo}/{sha}/{path}")), 3)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        String::from_utf8_lossy(&body).into_owned()
    }

    /// The license column of SOURCES.md from the theme's own notes.
    fn license_of(note: &str, repo_license: &str) -> String {
        let low = note.to_lowercase();
        if note.contains("Permission is hereby granted") || (low.contains("mit") && !low.contains("collection")) && low.contains("licen") {
            "MIT".into()
        } else if low.contains("mit") && low.contains("collection") {
            "MIT (source), GPL-3.0 (collection)".into()
        } else if low.contains("gpl-3") || low.contains("gpl v3") {
            "GPL-3.0".into()
        } else {
            format!("{repo_license} (repository)")
        }
    }

    /// Downloads both theme collections at their current commit and writes the
    /// converted schemes plus SOURCES.md into data/npp-themes/.
    #[test]
    #[ignore]
    fn vendor_themes() {
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join("npp-themes");
        std::fs::create_dir_all(&out).unwrap();
        let mut listing = Vec::new();

        let npp = "notepad-plus-plus/notepad-plus-plus";
        // (KLADDE_THEMES_PINNED=1: the commits of the bundled set, not the newest)
        let pinned = std::env::var_os("KLADDE_THEMES_PINNED").is_some();
        let npp_sha = if pinned { "373b4e9aa038f2167270e5fb3edec0b568f770c9".to_string() } else { head_sha(npp, "master") };
        let dir = api(&format!("/repos/{npp}/contents/PowerEditor/installer/themes?ref={npp_sha}"));
        let mut npp_files: Vec<String> = dir
            .as_array()
            .expect("listing")
            .iter()
            .filter_map(|e| e["name"].as_str().map(|s| s.to_string()))
            .filter(|n| n.ends_with(".xml") && !EXCLUDED.iter().any(|(x, _)| x == n))
            .collect();
        npp_files.sort();
        for f in &npp_files {
            let xml = raw(npp, &npp_sha, &format!("PowerEditor/installer/themes/{f}"));
            let id = scheme_id("npp-", f);
            let scheme = convert(&xml, &id, &display_name(f), &format!("{npp} @ {npp_sha}, PowerEditor/installer/themes/{f}"))
                .unwrap_or_else(|e| panic!("{f}: {e}"));
            std::fs::write(out.join(format!("{id}.xml")), scheme).unwrap();
            let (author, note) = license_note(&xml);
            listing.push(format!("| `{id}` | {f} | notepad-plus-plus | {} | {} |", author.unwrap_or_else(|| "–".into()).replace('|', "/"), license_of(&note, "GPL-3.0")));
        }

        let nppt = "notepad-plus-plus/nppThemes";
        let nppt_sha = if pinned { "925cdd35712fc1e0083caafcf53f3f85266ddb56".to_string() } else { head_sha(nppt, "main") };
        let toc: Vec<String> = serde_json::from_str(&raw(nppt, &nppt_sha, "themes/.toc.json")).expect("toc");
        for f in toc.iter().filter(|f| f.ends_with(".xml")) {
            let xml = raw(nppt, &nppt_sha, &format!("themes/{f}"));
            let id = scheme_id("nppt-", f);
            let scheme = convert(&xml, &id, &display_name(f), &format!("{nppt} @ {nppt_sha}, themes/{f}"))
                .unwrap_or_else(|e| panic!("{f}: {e}"));
            std::fs::write(out.join(format!("{id}.xml")), scheme).unwrap();
            let (author, note) = license_note(&xml);
            listing.push(format!("| `{id}` | {f} | nppThemes | {} | {} |", author.unwrap_or_else(|| "–".into()).replace('|', "/"), license_of(&note, "GPL-3.0")));
        }

        let doc = format!(
            "# Bundled colour themes\n\nConverted from Notepad++ theme XML to GtkSourceView style schemes by\n`src/npp_convert.rs` (`cargo test --bin kladde-gtk vendor_themes -- --ignored`).\n\n\
             * github.com/{npp}, commit `{npp_sha}`, folder `PowerEditor/installer/themes` ({} themes)\n\
             * github.com/{nppt}, commit `{nppt_sha}`, folder `themes/`, index `themes/.toc.json` ({} themes)\n\n\
             Licenses: the Notepad++ repository is GNU GPL version 3 (its `LICENSE`: \"Version 3\"); the\n\
             nppThemes collection is GNU GPL version 3. Several themes carry a license of their own (MIT,\n\
             MIT in their source repository): the column below, from each file's own notes, which every\n\
             converted file keeps in its header (an MIT text whole). See `THIRD-PARTY.md`.\n\
             Copyright: the authors named below, Don Ho and the Notepad++ contributors, the nppThemes authors.\n\n\
             | scheme id | original file | source | author | license |\n|---|---|---|---|---|\n{}\n\n\
             ## Not bundled\n\n\
             These themes of the Notepad++ repository carry a license that is not clearly compatible with\n\
             GPL-3.0, so Kladde++ does not ship them (a person may still import them themselves):\n\n{}\n",
            npp_files.len(),
            toc.len(),
            listing.join("\n"),
            EXCLUDED.iter().map(|(f, why)| format!("* {f}: {why}")).collect::<Vec<_>>().join("\n")
        );
        std::fs::write(out.join("SOURCES.md"), doc).unwrap();

        // the list that embeds the schemes into the program
        let mut names: Vec<String> = std::fs::read_dir(&out)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".xml"))
            .collect();
        names.sort();
        let mut list = String::from(
            "// Generated by `cargo test --bin kladde-gtk vendor_themes -- --ignored` (src/npp_convert.rs).\npub const BUNDLED: &[(&str, &str)] = &[\n",
        );
        for n in &names {
            list.push_str(&format!("    ({n:?}, include_str!(\"../data/npp-themes/{n}\")),\n"));
        }
        list.push_str("];\n");
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("npp_bundled.rs");
        std::fs::write(src, list).unwrap();
        println!("{} themes vendored", listing.len());
    }
}
