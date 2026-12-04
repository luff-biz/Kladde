// SPDX-License-Identifier: GPL-3.0-or-later
//! Autovervollständigung like Notepad++ (round 20), the part without GTK:
//! API lists in Notepad++'s autoCompletion XML format (shipped, self-made:
//! Python, JavaScript, C, PHP, Shell; more can be imported into the user
//! folder and then win over the shipped ones), the keywords of a
//! GtkSourceView language file and of imported UDL languages, the candidates
//! for a typed prefix (case-sensitive or not), the function call around the
//! cursor for the parameter hint (calltip, with overloads) and the entries
//! for the path completion.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::xmlmini;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overload {
    pub ret: String,
    pub descr: String,
    pub params: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApiWord {
    pub name: String,
    pub func: bool,
    pub overloads: Vec<Overload>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Api {
    pub language: String,
    pub ignore_case: bool,
    pub start: char,
    pub stop: char,
    pub sep: char,
    pub words: Vec<ApiWord>,
}

impl Default for Api {
    fn default() -> Self {
        Api { language: String::new(), ignore_case: false, start: '(', stop: ')', sep: ',', words: Vec::new() }
    }
}

impl Api {
    pub fn function(&self, name: &str) -> Option<&ApiWord> {
        self.words.iter().find(|w| w.func && if self.ignore_case { w.name.eq_ignore_ascii_case(name) } else { w.name == name })
    }
}

const MAX_WORDS: usize = 50_000;

/// Reads a Notepad++ autoCompletion file.
pub fn parse(xml: &str) -> Result<Api, String> {
    let root = xmlmini::parse(xml)?;
    let mut acs = Vec::new();
    if root.name.eq_ignore_ascii_case("AutoComplete") {
        acs.push(&root);
    } else {
        root.descendants("AutoComplete", &mut acs);
    }
    let ac = acs.first().ok_or(crate::i18n::t("Keine Autovervollständigungs-Liste von Notepad++ (es fehlt <AutoComplete>)."))?;
    let mut api = Api { language: ac.attr("language").unwrap_or("").to_string(), ..Default::default() };
    if let Some(env) = ac.first("Environment") {
        api.ignore_case = env.attr("ignoreCase").is_some_and(|v| v == "yes");
        let ch = |k: &str, d: char| env.attr(k).and_then(|v| v.chars().next()).unwrap_or(d);
        api.start = ch("startFunc", '(');
        api.stop = ch("stopFunc", ')');
        api.sep = ch("paramSeparator", ',');
    }
    for kw in ac.all("KeyWord").take(MAX_WORDS) {
        let Some(name) = kw.attr("name").map(|n| n.chars().filter(|c| !c.is_control()).collect::<String>()).filter(|n| !n.is_empty() && n.len() <= 200) else { continue };
        let overloads: Vec<Overload> = kw
            .all("Overload")
            .take(50)
            .map(|o| Overload {
                ret: o.attr("retVal").unwrap_or("").to_string(),
                descr: o.attr("descr").unwrap_or("").to_string(),
                params: o.all("Param").filter_map(|p| p.attr("name")).map(str::to_string).take(64).collect(),
            })
            .collect();
        api.words.push(ApiWord { name, func: kw.attr("func").is_some_and(|f| f == "yes"), overloads });
    }
    if api.words.is_empty() {
        return Err(crate::i18n::t("Die Liste enthält keine Wörter (<KeyWord>).").into());
    }
    Ok(api)
}

/// The API file name for a GtkSourceView language id.
pub fn api_name(lang: &str) -> String {
    match lang {
        "python" | "python3" => "python",
        "js" | "javascript" | "typescript" | "jsx" => "javascript",
        "c" | "chdr" | "cpp" | "cpphdr" | "objc" => "c",
        "php" => "php",
        "sh" | "bash" | "zsh" => "bash",
        other => other,
    }
    .to_string()
}

/// The shipped lists.
pub fn bundled(name: &str) -> Option<&'static str> {
    Some(match name {
        "python" => include_str!("../data/api/python.xml"),
        "javascript" => include_str!("../data/api/javascript.xml"),
        "c" => include_str!("../data/api/c.xml"),
        "php" => include_str!("../data/api/php.xml"),
        "bash" => include_str!("../data/api/bash.xml"),
        _ => return None,
    })
}

/// Imported lists: Kladde++'s user folder ("<name>.xml").
pub fn user_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("kladde").join("autoCompletion")
}

thread_local! {
    static APIS: std::cell::RefCell<HashMap<String, Option<Rc<Api>>>> = std::cell::RefCell::new(HashMap::new());
    static KEYWORDS: std::cell::RefCell<HashMap<String, Rc<Vec<String>>>> = std::cell::RefCell::new(HashMap::new());
}

/// The API list for language `lang` (an imported one wins over the shipped one).
pub fn api_for(lang: &str) -> Option<Rc<Api>> {
    let name = api_name(lang);
    if let Some(a) = APIS.with(|m| m.borrow().get(&name).cloned()) {
        return a;
    }
    let user = std::fs::read_to_string(user_dir().join(format!("{name}.xml"))).ok().and_then(|t| parse(&t).ok());
    let api = user.or_else(|| bundled(&name).and_then(|t| parse(t).ok())).map(Rc::new);
    APIS.with(|m| m.borrow_mut().insert(name, api.clone()));
    api
}

/// Forget cached lists (after an import).
pub fn reload() {
    APIS.with(|m| m.borrow_mut().clear());
    KEYWORDS.with(|m| m.borrow_mut().clear());
}

/// Imports an autoCompletion list for `lang` into the user folder. Ok(words).
pub fn import_for(lang: &str, xml: &str) -> Result<usize, String> {
    let n = store_api(lang, xml)?;
    reload();
    Ok(n)
}

/// Round 22: checks and stores an API list without the window (worker thread);
/// `reload()` afterwards in the window's thread.
pub fn store_api(lang: &str, xml: &str) -> Result<usize, String> {
    // Korrekturrunde M (N6): never in a further instance or a run that writes nothing
    if let Some(why) = crate::fileio::config_writes_blocked() {
        return Err(why.to_string());
    }
    if xml.len() > crate::udl::MAX_IMPORT {
        return Err(crate::tr!("Die Datei ist zu groß (höchstens {} MB).", crate::udl::MAX_IMPORT / 1024 / 1024));
    }
    let api = parse(xml)?;
    let dir = user_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::textio::atomic_write_config(&dir.join(format!("{}.xml", api_name(lang))), xml.as_bytes(), false).map_err(|e| e.to_string())?;
    Ok(api.words.len())
}

/// Plain words among the `<keyword>`s of a GtkSourceView language file.
pub fn lang_file_keywords(xml: &str) -> Vec<String> {
    let Ok(root) = xmlmini::parse(xml) else { return Vec::new() };
    let mut ks = Vec::new();
    root.descendants("keyword", &mut ks);
    let mut out: Vec<String> = ks
        .iter()
        .map(|k| k.text.trim().to_string())
        .filter(|w| !w.is_empty() && w.len() <= 64 && w.chars().all(|c| c.is_alphanumeric() || c == '_'))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The keywords of language `lang` from its .lang file (search path of the
/// language manager) or of an imported UDL language.
pub fn keywords_for(lang: &str, search_path: &[String]) -> Rc<Vec<String>> {
    if let Some(k) = KEYWORDS.with(|m| m.borrow().get(lang).cloned()) {
        return k;
    }
    let mut words = Vec::new();
    if lang.starts_with("udl-") {
        if let Some(s) = crate::udl::stored().iter().find(|s| s.id == lang) {
            words = s.words.clone();
        }
    } else {
        for dir in search_path {
            if let Some(res) = dir.strip_prefix("resource://") {
                let path = format!("{}/{lang}.lang", res.trim_end_matches('/'));
                if let Ok(b) = gtk::gio::resources_lookup_data(&path, gtk::gio::ResourceLookupFlags::NONE) {
                    if let Ok(t) = std::str::from_utf8(&b) {
                        words = lang_file_keywords(t);
                        break;
                    }
                }
                continue;
            }
            let p = Path::new(dir).join(format!("{lang}.lang"));
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.len() <= 4 * 1024 * 1024 {
                    if let Ok(t) = std::fs::read_to_string(&p) {
                        words = lang_file_keywords(&t);
                        break;
                    }
                }
            }
        }
    }
    let k = Rc::new(words);
    KEYWORDS.with(|m| m.borrow_mut().insert(lang.to_string(), k.clone()));
    k
}

/// One proposal: the word and whether it is a function (with its overloads).
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub word: String,
    pub func: bool,
    pub detail: String,
}

/// The language's words that start with `prefix` (functions first, then
/// keywords; alphabetically; without duplicates). `ignore_case`: also
/// other case.
pub fn candidates(api: Option<&Api>, keywords: &[String], prefix: &str, ignore_case: bool, max: usize) -> Vec<Candidate> {
    if prefix.is_empty() {
        return Vec::new();
    }
    let lp = prefix.to_lowercase();
    let starts = |w: &str| if ignore_case { w.to_lowercase().starts_with(&lp) } else { w.starts_with(prefix) };
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(api) = api {
        for w in api.words.iter().filter(|w| starts(&w.name) && w.name != prefix) {
            if seen.insert(w.name.clone()) {
                let detail = w.overloads.first().map(|o| signature(&w.name, o, api, None)).unwrap_or_default();
                out.push(Candidate { word: w.name.clone(), func: w.func, detail });
            }
        }
    }
    for k in keywords.iter().filter(|k| starts(k) && k.as_str() != prefix) {
        if seen.insert(k.clone()) {
            out.push(Candidate { word: k.clone(), func: false, detail: String::new() });
        }
    }
    out.sort_by(|a, b| b.func.cmp(&a.func).then_with(|| a.word.to_lowercase().cmp(&b.word.to_lowercase())));
    out.truncate(max);
    out
}

/// "ret name(a, b, c)" – with `current` the parameter in [ ] for the hint.
pub fn signature(name: &str, o: &Overload, api: &Api, current: Option<usize>) -> String {
    let sep = if api.sep == ' ' { " ".to_string() } else { format!("{} ", api.sep) };
    let params: Vec<String> = o.params.iter().enumerate().map(|(i, p)| if current == Some(i) { format!("[{p}]") } else { p.clone() }).collect();
    let stop = if api.stop == ';' && api.start == ' ' { String::new() } else { api.stop.to_string() };
    let start = if api.start == ' ' { " ".to_string() } else { api.start.to_string() };
    let ret = if o.ret.is_empty() { String::new() } else { format!("{} ", o.ret) };
    format!("{ret}{name}{start}{}{stop}", params.join(&sep))
}

/// The function call the cursor is in: (name, index of the parameter) from
/// the text of the line before the cursor. Nested calls and strings count.
pub fn call_at(before: &str, api: &Api) -> Option<(String, usize)> {
    let chars: Vec<char> = before.chars().collect();
    let mut depth = 0i32;
    let mut param = 0usize;
    let mut i = chars.len();
    let mut quote: Option<char> = None;
    // strings are skipped from the right (simple: count quotes first)
    while i > 0 {
        i -= 1;
        let c = chars[i];
        if let Some(q) = quote {
            if c == q && (i == 0 || chars[i - 1] != '\\') {
                quote = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            continue;
        }
        if c == api.stop && api.stop != api.start {
            depth += 1;
        } else if c == api.start {
            if depth == 0 {
                // the name before it
                let mut e = i;
                while e > 0 && chars[e - 1] == ' ' && api.start != ' ' {
                    e -= 1;
                }
                let mut s = e;
                while s > 0 && (chars[s - 1].is_alphanumeric() || matches!(chars[s - 1], '_' | '.' | '$' | '-')) {
                    s -= 1;
                }
                let name: String = chars[s..e].iter().collect();
                if name.is_empty() {
                    if api.start == ' ' {
                        continue;
                    }
                    return None;
                }
                return api.function(&name).map(|w| (w.name.clone(), param));
            }
            depth -= 1;
        } else if c == api.sep && depth == 0 && api.sep != ' ' {
            param += 1;
        }
    }
    None
}

/// The hint text for overload `which` of `name` (with "n/m" when there are more).
pub fn calltip(api: &Api, name: &str, which: usize, param: usize) -> Option<(String, usize)> {
    let w = api.function(name)?;
    let n = w.overloads.len();
    if n == 0 {
        return None;
    }
    let o = &w.overloads[which % n];
    let mut t = signature(&w.name, o, api, Some(param));
    if !o.descr.is_empty() {
        t.push_str("\n");
        t.push_str(&o.descr);
    }
    Some((t, n))
}

// ---------------------------------------------------------------------------
// path completion (Ctrl+Alt+Space)
// ---------------------------------------------------------------------------

/// The path-like text right before the cursor (from the last space, quote or bracket).
pub fn path_before(line_before: &str) -> &str {
    let start = line_before.rfind(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | '<' | '>' | '=' | ',' | ';')).map(|i| i + 1).unwrap_or(0);
    &line_before[start..]
}

/// Entries for `typed` (absolute, ~/…, or relative to `base`): (what to insert
/// after the cursor, shown name, is a folder). At most `max`, folders first.
pub fn path_entries(typed: &str, base: Option<&Path>, home: Option<&Path>, max: usize) -> Vec<(String, String, bool)> {
    let (dir_part, name_part) = match typed.rfind('/') {
        Some(i) => (&typed[..=i], &typed[i + 1..]),
        None => ("", typed),
    };
    let dir: PathBuf = if let Some(rest) = dir_part.strip_prefix("~/") {
        match home {
            Some(h) => h.join(rest),
            None => return Vec::new(),
        }
    } else if dir_part.starts_with('/') {
        PathBuf::from(dir_part)
    } else {
        match base {
            Some(b) => b.join(dir_part),
            None => return Vec::new(),
        }
    };
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    // round 22: the name filter comes first, the limit after it (a big folder
    // no longer hides the wanted entry); links to folders get "/" too; at most
    // 2 s and 500 000 entries are looked at
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut v: Vec<(String, String, bool)> = Vec::new();
    for (k, e) in rd.flatten().enumerate() {
        if k >= 500_000 || (k % 1024 == 1023 && std::time::Instant::now() > until) {
            break;
        }
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with(name_part) || (name_part.is_empty() && n.starts_with('.')) {
            continue;
        }
        let is_dir = match e.file_type() {
            Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).is_ok_and(|m| m.is_dir()),
            Ok(t) => t.is_dir(),
            Err(_) => false,
        };
        let rest = format!("{}{}", &n[name_part.len()..], if is_dir { "/" } else { "" });
        v.push((rest, format!("{n}{}", if is_dir { "/" } else { "" }), is_dir));
        if v.len() >= 20_000 {
            break;
        }
    }
    v.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    v.truncate(max);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_lists_parse() {
        for n in ["python", "javascript", "c", "php", "bash"] {
            let a = parse(bundled(n).unwrap()).unwrap_or_else(|e| panic!("{n}: {e}"));
            assert!(a.words.len() >= 45, "{n}: {}", a.words.len());
            assert!(a.words.iter().filter(|w| w.func).count() >= 15, "{n}");
            // sorted like Notepad++ expects (case-insensitive for PHP)
            let names: Vec<String> = a.words.iter().map(|w| if a.ignore_case { w.name.to_lowercase() } else { w.name.clone() }).collect();
            let mut s = names.clone();
            s.sort();
            assert_eq!(names, s, "{n} not sorted");
        }
        assert_eq!(api_name("python3"), "python");
        assert_eq!(api_name("sh"), "bash");
        assert_eq!(api_name("cpp"), "c");
    }

    #[test]
    fn candidates_functions_first_and_case() {
        let a = parse(bundled("python").unwrap()).unwrap();
        let kw = vec!["print_it".to_string(), "pass".to_string()];
        let c = candidates(Some(&a), &kw, "pr", false, 50);
        assert_eq!(c.iter().map(|c| c.word.as_str()).collect::<Vec<_>>(), ["print", "print_it"]);
        assert!(c[0].func && c[0].detail.contains("print(*objects"));
        assert!(candidates(Some(&a), &kw, "PR", false, 50).is_empty());
        assert_eq!(candidates(Some(&a), &kw, "PR", true, 50).len(), 2);
        // the exact word itself is no proposal
        assert!(candidates(Some(&a), &[], "print", false, 50).is_empty());
    }

    #[test]
    fn calltip_with_overloads_and_parameter() {
        let a = parse(bundled("python").unwrap()).unwrap();
        assert_eq!(call_at("x = range(", &a), Some(("range".into(), 0)));
        assert_eq!(call_at("x = range(1, len(s), ", &a), Some(("range".into(), 2)));
        assert_eq!(call_at("print(\"a, (b\", ", &a), Some(("print".into(), 1)));
        assert_eq!(call_at("foo(", &a), None);
        let (t, n) = calltip(&a, "range", 0, 0).unwrap();
        assert_eq!(n, 2);
        assert!(t.starts_with("range range([stop])"), "{t}");
        let (t, _) = calltip(&a, "range", 1, 1).unwrap();
        assert!(t.contains("range(start, [stop], step=1)"), "{t}");
        // JavaScript: dotted names
        let j = parse(bundled("javascript").unwrap()).unwrap();
        assert_eq!(call_at("console.log(", &j), Some(("console.log".into(), 0)));
        assert_eq!(calltip(&j, "parseInt", 0, 0).unwrap().1, 2);
        // PHP ignores case
        let p = parse(bundled("php").unwrap()).unwrap();
        assert_eq!(call_at("$n = STRLEN(", &p), Some(("strlen".into(), 0)));
    }

    #[test]
    fn lang_file_words() {
        let x = "<language><definitions><context id=\"k\"><keyword>if</keyword><keyword>else</keyword><keyword>\\%[x</keyword></context></definitions></language>";
        assert_eq!(lang_file_keywords(x), ["else", "if"]);
    }

    #[test]
    fn imported_list_rejects_garbage() {
        assert!(parse("<NotepadPlus><nothing/></NotepadPlus>").is_err());
        assert!(parse("<AutoComplete><KeyWord/></AutoComplete>").is_err());
        let a = parse("<NotepadPlus><AutoComplete language=\"X\"><KeyWord name=\"f\" func=\"yes\"><Overload retVal=\"int\"><Param name=\"a\"/></Overload></KeyWord></AutoComplete></NotepadPlus>").unwrap();
        assert_eq!(signature("f", &a.words[0].overloads[0], &a, None), "int f(a)");
    }

    #[test]
    fn paths() {
        let d = crate::testdir::root().join(format!("kladde-ac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("unterordner")).unwrap();
        std::fs::write(d.join("text.txt"), "").unwrap();
        std::fs::write(d.join("tabelle.csv"), "").unwrap();
        std::fs::write(d.join(".versteckt"), "").unwrap();
        assert_eq!(path_before("open(\"./t"), "./t");
        assert_eq!(path_before("cat ~/Dok"), "~/Dok");
        let v = path_entries("t", Some(&d), None, 10);
        assert_eq!(v.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["tabelle.csv", "text.txt"]);
        assert_eq!(v[1].0, "ext.txt");
        let v = path_entries("", Some(&d), None, 10);
        assert_eq!(v.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["unterordner/", "tabelle.csv", "text.txt"]);
        let abs = format!("{}/u", d.display());
        assert_eq!(path_entries(&abs, None, None, 10)[0].0, "nterordner/");
        assert_eq!(path_entries("~/u", None, Some(&d), 10)[0].1, "unterordner/");
        let _ = std::fs::remove_dir_all(&d);
    }
}
