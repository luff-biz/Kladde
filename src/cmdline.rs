// SPDX-License-Identifier: GPL-3.0-or-later
//! The command line, Notepad++ style: `kladde datei:zeile[:spalte]`,
//! `-n<zeile>`, `-c<spalte>`, `-l<sprache>`, `-ro`, `-nosession`,
//! `-multiInst`. Pure parsing (tested without GTK); main.rs opens the files –
//! also when the command line is handed to an already running Kladde++.

/// One file of the command line with its own position (from `datei:12:3`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileArg {
    pub path: String,
    pub line: Option<i32>,
    pub column: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cmd {
    pub files: Vec<FileArg>,
    /// -n / -c: for every file without its own position
    pub line: Option<i32>,
    pub column: Option<i32>,
    /// -l: language (GtkSourceView id or name, e.g. "python")
    pub lang: Option<String>,
    /// -ro: the files open read-only
    pub readonly: bool,
    /// -nosession: the last session is neither restored nor overwritten
    pub nosession: bool,
    /// -multiInst: a further Kladde++ instead of a new window of the running one
    pub multi_inst: bool,
    /// -openSession <file>: a named session (Kladde++ or Notepad++); the
    /// automatic session is then neither restored nor overwritten
    pub open_session: Option<String>,
    /// --new: a new empty tab (the desktop action „Neues Dokument“, round 21)
    pub new_tab: bool,
    pub help: bool,
    pub version: bool,
    /// issue #41: `--paths` – where settings, session, data and translations are
    pub paths: bool,
    /// issue #40: started by the restart after an update (waits for the old one)
    pub after_update: bool,
    pub mcp: bool,
    pub screenshot: Option<String>,
    /// unknown options (reported, otherwise ignored)
    pub errors: Vec<String>,
    // ---- Paket F ----
    /// -p<pos>: to this byte position (like Notepad++/Scintilla)
    pub byte_pos: Option<i64>,
    /// -fullReadOnly: every file of this run read-only (also later ones)
    pub full_readonly: bool,
    /// -fullReadOnlySavingForbidden: read-only and no saving at all
    pub saving_forbidden: bool,
    /// -udl=<name>: an imported (user defined) language by its name
    pub udl: Option<String>,
    /// -titleAdd=<text>: added to the window title
    pub title_add: Option<String>,
    /// -settingsDir=<folder>: the whole configuration there (portable; an
    /// own instance that never touches the session of the main one)
    pub settings_dir: Option<String>,
    /// -r: the file arguments are patterns, searched in subfolders too
    pub recursive: bool,
    /// -monitor: the files open with "Überwachen (tail -f)"
    pub monitor: bool,
    /// -quickPrint: print without the dialog when a printer is known
    pub quick_print: bool,
    /// -notabbar: no tab bar
    pub notabbar: bool,
    /// -loadingTime: show how long opening took
    pub loading_time: bool,
}

/// Paket F: most files -r opens without asking, and at all.
pub const RECURSIVE_ASK: usize = 50;
pub const RECURSIVE_MAX: usize = 1000;

/// Round 26: the result of -r.
#[derive(Debug, Default)]
pub struct Expanded {
    pub files: Vec<std::path::PathBuf>,
    pub more: bool,
    pub reason: Option<String>,
}

/// Round 26: -r looks at most at this many folders and this long.
pub const RECURSIVE_DIRS: usize = 20_000;
pub const RECURSIVE_TIME: std::time::Duration = std::time::Duration::from_secs(5);

/// -r: the files below the folder of `pattern` whose name matches it. Hidden
/// folders, links to folders (no loops) and other file systems (mount points)
/// are not entered; at most `max_dirs` folders, `max_time` and RECURSIVE_MAX
/// files – `more` and `reason` say when it stopped early.
pub fn expand_recursive_with(pattern: &str, cwd: &std::path::Path, max_dirs: usize, max_time: std::time::Duration) -> Expanded {
    use std::os::unix::fs::MetadataExt;
    let mut r = Expanded::default();
    let p = std::path::Path::new(pattern);
    let p = if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) };
    let (dir, name) = match (p.parent(), p.file_name()) {
        (Some(d), Some(n)) => (d.to_path_buf(), n.to_string_lossy().to_string()),
        _ => return r,
    };
    let Ok(glob) = regex::Regex::new(&format!("^{}$", wildcard_regex(&name))) else { return r };
    let Ok(dev) = std::fs::metadata(&dir).map(|m| m.dev()) else { return r };
    let until = std::time::Instant::now() + max_time;
    let mut stack = vec![dir];
    let mut dirs = 0usize;
    while let Some(d) = stack.pop() {
        dirs += 1;
        if dirs > max_dirs {
            r.more = true;
            r.reason = Some(crate::tr!("nach {max_dirs} Ordnern beendet"));
            break;
        }
        if std::time::Instant::now() >= until {
            r.more = true;
            r.reason = Some(crate::tr!("nach {} s beendet", max_time.as_secs_f64()));
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            // the type of the entry itself: a link to a folder is never entered
            let Ok(t) = e.file_type() else { continue };
            let n = e.file_name().to_string_lossy().to_string();
            if t.is_dir() {
                let same_fs = e.metadata().is_ok_and(|m| m.dev() == dev);
                if !n.starts_with('.') && same_fs {
                    stack.push(e.path());
                }
            } else if (t.is_file() || (t.is_symlink() && e.path().is_file())) && glob.is_match(&n) {
                if r.files.len() >= RECURSIVE_MAX {
                    r.more = true;
                    r.reason = Some(crate::tr!("nach {} Dateien beendet", RECURSIVE_MAX));
                    break;
                }
                r.files.push(e.path());
            }
        }
        if r.more {
            break;
        }
    }
    r.files.sort();
    r
}

/// Round 26: no control, invisible or direction characters in -titleAdd.
fn clean_title(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}' | '\u{2028}' | '\u{2029}'))
        .take(200)
        .collect()
}

/// Round 26: "~" and "~/…" at the start of a path (the shell does not expand
/// it after "-settingsDir=").
fn expand_home(p: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if p == "~" {
        home
    } else if let Some(rest) = p.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        p.to_string()
    }
}

/// Paket F: whether `s` is a wildcard pattern (* ? [).
pub fn is_pattern(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

/// Paket F: "-r src/*.rs": the files below the folder of the pattern whose
/// name matches it (subfolders too; hidden folders and links to folders are
/// not entered). At most RECURSIVE_MAX; the bool says whether there were more.
#[cfg_attr(not(test), allow(dead_code))]
pub fn expand_recursive(pattern: &str, cwd: &std::path::Path) -> (Vec<std::path::PathBuf>, bool) {
    let r = expand_recursive_with(pattern, cwd, RECURSIVE_DIRS, RECURSIVE_TIME);
    (r.files, r.more)
}

fn wildcard_regex(name: &str) -> String {
    let mut r = String::new();
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => r.push_str(".*"),
            '?' => r.push('.'),
            '[' => {
                let mut class = String::new();
                for d in chars.by_ref() {
                    if d == ']' {
                        break;
                    }
                    class.push(d);
                }
                let class = class.strip_prefix('!').map(|c| format!("^{c}")).unwrap_or(class);
                r.push('[');
                r.push_str(&class.replace('\\', "\\\\"));
                r.push(']');
            }
            c => r.push_str(&regex::escape(&c.to_string())),
        }
    }
    r
}

/// One file argument: the longest existing file wins – "a:12:3" is "a:12" at
/// line 3 when only "a:12" exists, and "a" at 12:3 when only "a" exists; a
/// name with colons that exists ("log:2024.txt") stays as it is.
fn file_arg(a: &str, exists: &impl Fn(&str) -> bool) -> FileArg {
    if exists(a) {
        return FileArg { path: a.to_string(), line: None, column: None };
    }
    let num = |s: &str| s.parse::<i32>().ok().filter(|n| *n > 0);
    if let Some((p1, n1)) = a.rsplit_once(':') {
        if let Some(l) = num(n1) {
            if !p1.is_empty() && exists(p1) {
                return FileArg { path: p1.to_string(), line: Some(l), column: None };
            }
            if let Some((p2, n2)) = p1.rsplit_once(':') {
                if let Some(l2) = num(n2) {
                    if !p2.is_empty() && exists(p2) {
                        return FileArg { path: p2.to_string(), line: Some(l2), column: Some(l) };
                    }
                }
            }
        }
    }
    // nothing exists: the usual reading (a new file at that position)
    match split_position(a) {
        Some((name, line, column)) => FileArg { path: name.to_string(), line: Some(line), column },
        None => FileArg { path: a.to_string(), line: None, column: None },
    }
}

/// Splits "name:12" or "name:12:3" into the name and the position.
fn split_position(arg: &str) -> Option<(&str, i32, Option<i32>)> {
    let (rest, last) = arg.rsplit_once(':')?;
    let last: i32 = last.parse().ok().filter(|n| *n > 0)?;
    if let Some((name, mid)) = rest.rsplit_once(':') {
        if let Some(line) = mid.parse::<i32>().ok().filter(|n| *n > 0) {
            if !name.is_empty() {
                return Some((name, line, Some(last)));
            }
        }
    }
    (!rest.is_empty()).then_some((rest, last, None))
}

/// Parses the arguments (without the program name). `exists` tells whether a
/// path exists – a file that is really called "a:1" is opened as it is.
pub fn parse(args: &[String], exists: impl Fn(&str) -> bool) -> Cmd {
    let mut c = Cmd::default();
    let mut i = 0;
    let mut only_files = false;
    while i < args.len() {
        let a = args[i].as_str();
        i += 1;
        if !only_files && a.starts_with('-') && a.len() > 1 {
            let lower = a.to_ascii_lowercase();
            match lower.as_str() {
                "--" => only_files = true,
                "--mcp" => c.mcp = true,
                "--help" | "-h" | "-help" | "--hilfe" => c.help = true,
                "--version" | "-v" => c.version = true,
                "--paths" => c.paths = true,
                "--after-update" => c.after_update = true,
                "--screenshot" => {
                    c.screenshot = args.get(i).cloned();
                    i += 1;
                    if c.screenshot.is_none() {
                        c.errors.push(crate::i18n::t("--screenshot braucht einen Dateinamen").into());
                    }
                }
                "-ro" => c.readonly = true,
                // Paket F
                "-fullreadonly" => c.full_readonly = true,
                "-fullreadonlysavingforbidden" => {
                    c.full_readonly = true;
                    c.saving_forbidden = true;
                }
                "-r" => c.recursive = true,
                "-monitor" => c.monitor = true,
                "-quickprint" => c.quick_print = true,
                "-notabbar" => c.notabbar = true,
                "-loadingtime" => c.loading_time = true,
                _ if lower.starts_with("-udl=") => c.udl = Some(a[5..].trim_matches('"').to_string()).filter(|x| !x.is_empty()),
                _ if lower.starts_with("-titleadd=") => c.title_add = Some(clean_title(a[10..].trim_matches('"'))).filter(|t| !t.is_empty()),
                _ if lower.starts_with("-settingsdir=") => {
                    let v = a[13..].trim_matches('"').trim();
                    if v.is_empty() {
                        c.errors.push(crate::i18n::t("-settingsDir= braucht einen Ordner (z. B. -settingsDir=~/kladde-portabel)").into());
                    } else {
                        c.settings_dir = Some(expand_home(v));
                    }
                }
                _ if lower.starts_with("-p") && lower[2..].parse::<i64>().is_ok_and(|n| n >= 0) => c.byte_pos = lower[2..].parse().ok(),
                _ if lower.starts_with("-p") && lower.len() > 2 && !lower.starts_with("-pos") => {
                    c.errors.push(crate::tr!("„{a}“: -p braucht eine Byte-Position als Zahl ab 0 (z. B. -p1500)"));
                }
                "--new" | "-new" => c.new_tab = true,
                "-nosession" => c.nosession = true,
                "-multiinst" => c.multi_inst = true,
                "-opensession" => {
                    c.open_session = args.get(i).cloned();
                    i += 1;
                    if c.open_session.is_none() {
                        c.errors.push(crate::i18n::t("-openSession braucht eine Sitzungsdatei").into());
                    }
                }
                _ if lower.starts_with("-n") && lower[2..].parse::<i32>().is_ok() => c.line = lower[2..].parse().ok(),
                _ if lower.starts_with("-c") && lower[2..].parse::<i32>().is_ok() => c.column = lower[2..].parse().ok(),
                _ if lower.starts_with("-l") && lower.len() > 2 => c.lang = Some(a[2..].to_string()),
                _ => c.errors.push(crate::tr!("Unbekannte Option „{a}“ (ignoriert)")),
            }
            continue;
        }
        let file = file_arg(a, &exists);
        c.files.push(file);
    }
    c
}

impl Cmd {
    /// Line and column for a file: its own, else -n/-c.
    pub fn position(&self, f: &FileArg) -> Option<(i32, i32)> {
        let line = f.line.or(self.line)?;
        Some((line, f.column.or(self.column).unwrap_or(1)))
    }
}

pub const HELP: &str = "Aufruf: kladde [OPTIONEN] [DATEIEN …]

  datei:zeile[:spalte]  Datei öffnen und zur Zeile (und Spalte) springen
  -n<zeile>             zur Zeile springen (z. B. -n120)
  -c<spalte>            zur Spalte springen (z. B. -c5)
  -l<sprache>           Sprache der Syntaxhervorhebung (z. B. -lpython)
  -p<position>          zur Byte-Position springen (z. B. -p1500)
  -ro                   Dateien schreibgeschützt öffnen
  -fullReadOnly         alle Dateien dieses Laufs schreibgeschützt (auch später geöffnete)
  -fullReadOnlySavingForbidden
                        wie -fullReadOnly, dazu ist Speichern ganz gesperrt
  -udl=NAME             importierte (benutzerdefinierte) Sprache nach Namen
  -titleAdd=TEXT        Text an den Fenstertitel anhängen
  -settingsDir=ORDNER   die ganze Konfiguration in ORDNER (portabel; eigenes
                        Fenster, die Sitzung des Hauptfensters bleibt unberührt)
  -r                    Muster in den Dateinamen auch in Unterordnern suchen
                        (z. B. -r \"src/*.rs\"; ab 50 Dateien mit Rückfrage; höchstens
                        1000 Dateien, 20 000 Ordner, 5 s; ohne verlinkte Ordner)
  -monitor              Dateien überwachen (wie „tail -f“)
  -quickPrint           drucken – ohne Dialog, wenn schon ein Drucker gewählt wurde
  -notabbar             ohne Tab-Leiste
  -loadingTime          anzeigen, wie lange das Öffnen gedauert hat
  --new                 einen neuen leeren Tab öffnen
  -nosession            letzte Sitzung weder laden noch überschreiben
  -multiInst            eigenes Kladde++-Fenster statt des laufenden
  -openSession DATEI    benannte Sitzung laden (Kladde++ oder Notepad++ session.xml);
                        die automatische Sitzung bleibt unberührt
  --                    alles Weitere sind Dateinamen
  --mcp                 MCP-Server über stdin/stdout (verbindet sich mit dem laufenden Editor)
  --screenshot DATEI    Fenster zeichnen, als PNG speichern und beenden
  --help                diese Hilfe
  --version             Version anzeigen

Läuft Kladde++ schon, öffnet es die Dateien dort. Diese Optionen starten dagegen
ein eigenes Fenster und lassen das laufende unverändert: -nosession, -multiInst,
-openSession, -settingsDir, -fullReadOnly, -fullReadOnlySavingForbidden,
-notabbar, -titleAdd. Außer -settingsDir (ein eigener Ordner) lesen und schreiben
diese Fenster weder die Sitzung noch die Notfallkopien, die Zuletzt-Liste oder
die Einstellungen des Hauptfensters.
Nutzt schon eine andere Kladde++ denselben Einstellungsordner (auch über eine
Verknüpfung oder ohne Sitzungsbus), ist dieses Fenster ebenfalls ein weiteres:
es schreibt dort nichts.";

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn notepadpp_options() {
        let c = parse(&args(&["-n12", "-c3", "-lpython", "-ro", "-nosession", "-multiInst", "a.py"]), |_| true);
        assert_eq!((c.line, c.column, c.lang.as_deref()), (Some(12), Some(3), Some("python")));
        assert!(c.readonly && c.nosession && c.multi_inst);
        // round 18: -openSession <file>
        let o = parse(&["-openSession".to_string(), "arbeit.kladde-session".to_string(), "x.txt".to_string()], |_| true);
        assert_eq!(o.open_session.as_deref(), Some("arbeit.kladde-session"));
        assert_eq!(o.files.len(), 1);
        assert!(!parse(&["-openSession".to_string()], |_| true).errors.is_empty());
        assert_eq!(c.files, vec![FileArg { path: "a.py".into(), line: None, column: None }]);
        assert_eq!(c.position(&c.files[0]), Some((12, 3)));
        assert!(c.errors.is_empty());
    }

    #[test]
    fn file_with_position() {
        let none = |_: &str| false;
        let c = parse(&args(&["src/main.rs:42", "b.txt:7:9", "c.txt", "-n5"]), none);
        assert_eq!(c.files[0], FileArg { path: "src/main.rs".into(), line: Some(42), column: None });
        assert_eq!(c.files[1], FileArg { path: "b.txt".into(), line: Some(7), column: Some(9) });
        assert_eq!(c.position(&c.files[0]), Some((42, 1)));
        assert_eq!(c.position(&c.files[1]), Some((7, 9)));
        // -n applies to files without their own position
        assert_eq!(c.position(&c.files[2]), Some((5, 1)));
        // a file that really has such a name stays as it is
        let c = parse(&args(&["odd:12"]), |p| p == "odd:12");
        assert_eq!(c.files[0].path, "odd:12");
        assert_eq!(c.files[0].line, None);
        // Windows-like names and plain colons are no positions
        let c = parse(&args(&["C:", "x:y", ":5"]), none);
        assert_eq!(c.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["C:", "x:y", ":5"]);
    }

    #[test]
    fn paket_f_options() {
        let c = parse(&args(&["-p1500", "-fullReadOnlySavingForbidden", "-udl=Meine Sprache", "-titleAdd=Test 1", "-settingsDir=/tmp/k", "-r", "-monitor", "-quickPrint", "-notabbar", "-loadingTime", "*.txt"]), |_| false);
        assert_eq!(c.byte_pos, Some(1500));
        assert!(c.full_readonly && c.saving_forbidden && c.recursive && c.monitor && c.quick_print && c.notabbar && c.loading_time);
        assert_eq!((c.udl.as_deref(), c.title_add.as_deref(), c.settings_dir.as_deref()), (Some("Meine Sprache"), Some("Test 1"), Some("/tmp/k")));
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert!(parse(&args(&["-fullReadOnly"]), |_| false).full_readonly && !parse(&args(&["-fullReadOnly"]), |_| false).saving_forbidden);
        // -ro and -r stay apart; -p needs a number
        let c = parse(&args(&["-ro", "-px"]), |_| false);
        assert!(c.readonly && !c.recursive && c.byte_pos.is_none() && c.errors.len() == 1 && c.errors[0].contains("-p"));
        // -r with a pattern: files in subfolders, sorted; hidden folders skipped
        let d = crate::testdir::root().join(format!("kladde-cmd-r-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        for f in ["x.txt", "a/y.txt", "a/b/z.txt", "a/n.rs", ".git/h.txt"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let (files, more) = expand_recursive("*.txt", &d);
        let names: Vec<String> = files.iter().map(|p| p.strip_prefix(&d).unwrap().display().to_string()).collect();
        assert_eq!(names, ["a/b/z.txt", "a/y.txt", "x.txt"]);
        assert!(!more && is_pattern("*.txt") && !is_pattern("a.txt"));
        let (f2, _) = expand_recursive(&d.join("a/[!x]*.rs").display().to_string(), Path::new("/"));
        assert_eq!(f2, vec![d.join("a/n.rs")]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unknown_options_and_double_dash() {
        assert!(parse(&args(&["--new"]), |_| false).new_tab);
        let c = parse(&args(&["-zap", "--", "-n3"]), |_| false);
        assert_eq!(c.errors.len(), 1);
        assert_eq!(c.files[0].path, "-n3");
        assert_eq!(c.line, None);
        let c = parse(&args(&["--screenshot", "x.png", "--help"]), |_| false);
        assert_eq!(c.screenshot.as_deref(), Some("x.png"));
        assert!(c.help && c.files.is_empty());
    }
}
