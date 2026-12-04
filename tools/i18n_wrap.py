#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Marks German user-visible texts in src/*.rs for translation (round 21):
format!("…") → crate::tr!("…"), builder texts → crate::i18n::t("…"),
setters and arguments → crate::i18n::t("…").as_str() / &crate::i18n::t("…").
Checks, audits, tests, consts and debug output are left alone.
Usage: tools/i18n_wrap.py [--dry] [files…]"""
import re, sys, os, collections

GERMAN = re.compile(r"[äöüÄÖÜß„“–…]|\b(der|die|das|den|dem|des|und|oder|nicht|kein|keine|keinen|ist|sind|wird|werden|wurde|mit|ohne|für|von|vom|zum|zur|im|ins|am|auf|aus|bei|nach|vor|über|unter|Sie|Ihr|Ihre|ein|eine|einen|einer|alle|Alle|bitte|Bitte|neu|Neu|Neue|Neuer|Neues|Datei|Dateien|Ordner|Zeile|Zeilen|Spalte|Tab|Tabs|Text|Texte|Fehler|Speichern|speichern|gespeichert|Öffnen|öffnen|Schließen|schließen|Suchen|suchen|Ersetzen|ersetzen|Abbrechen|Bearbeiten|Ansicht|Fenster|Hilfe|Sprache|Kodierung|Einstellungen|Werkzeuge|Vergleichen|Makro|Makros|Ausführen|Einfügen|Kopieren|Ausschneiden|Löschen|löschen|Umbenennen|Name|Treffer|Lesezeichen|Markierung|Auswahl|Leerzeichen|Einrückung|Tabbreite|Zeilenende|Zeichen|Wörter|Rückgängig|Wiederholen|Ja|Nein|Weiter|Zurück|Fertig|Schreibschutz|Vorschau|Sitzung|Befehl|Befehle|Kürzel|Tastenkürzel|Farbe|Farben|Schema|Thema|Theme|Standard|Groß|Klein|Anfang|Ende|Mitte|links|rechts|oben|unten|Seite|Seitenleiste|Statusleiste|Menü|Hauptmenü|Ergebnisse|Ergebnis|Aufnahme|Abspielen|Vergleich|Abweichung|gefunden|nichts|Nichts|leer|Leer|Inhalt|Pfad|Verzeichnis|Papierkorb|Verknüpfung|Fehlgeschlagen|fehlgeschlagen|geändert|Änderung|Änderungen|Prüfsumme|Kodieren|Dekodieren|Hex|Formatieren|Prüfen|prüfen|Normaler|Wörter|Zeilennummern|Übersichtskarte|Randlinie|Falten|Block|einklappen|ausklappen|Einklappen|Ausklappen|Vollbild|Vergrößern|Verkleinern|Originalgröße|Alles|alles|Andere|andere|anderen|Neuladen|neu laden|Drucken|Info|Über)\b")

SKIP_FILES = re.compile(r"^(checks\d.*|audit\d.*|i18n|launcher|mcp_bridge|runner)\.rs$")
SKIP_LINE = re.compile(r"\b(eprintln!|println!|panic!|assert\w*!|debug_assert\w*!|unreachable!|todo!|expect\(|log::|tracing::|#\[|concat!|include_str!|include!|env!|matches!)")
STR = re.compile(r'(?<![A-Za-z0-9_#])"((?:[^"\\]|\\.)*)"')
BUILDER = ("title", "subtitle", "label", "description", "tooltip_text", "placeholder_text", "button_label", "heading", "body", "text", "name", "accessible_name")
SETTER = ("set_title", "set_label", "set_subtitle", "set_text", "set_heading", "set_body", "set_placeholder_text", "set_description", "set_button_label")
NOT_TEXT_FN = ("contains", "starts_with", "ends_with", "strip_prefix", "strip_suffix", "split", "split_once", "rsplit", "rsplit_once", "replace", "replacen", "find", "rfind", "matches", "trim_start_matches",
               "trim_end_matches", "eq", "eq_ignore_ascii_case", "get", "insert", "remove", "entry", "lookup", "data", "set_data", "steal_data", "action_name", "set_action_name", "set_widget_name", "widget_name",
               "add_css_class", "css_classes", "icon_name", "set_icon_name", "from_icon_name", "property", "connect_notify_local", "lookup_action", "activate_action", "change_action_state", "set_accels_for_action",
               "new_stateful", "SimpleAction::new", "act", "toggle", "join", "Path::new", "PathBuf::from", "for_path", "for_uri", "language", "scheme", "parse", "Regex::new", "escape", "glob", "add_pattern",
               "set_attribute_value", "item_attribute_value", "env::var", "var", "set_var", "remove_var", "dev_env", "with_file_name", "with_extension", "extension", "file_name", "response", "add_response",
               "set_response_appearance", "sub", "sub_of", "register", "registered", "set_default_response", "set_close_response", "set_visible_child_name", "add_titled", "visible_child_name", "connect_response", "lookup", "page", "set_name", "push_str_if")

def german(s):
    return bool(GERMAN.search(s.replace("_", "")))

UI_FN = ("title", "subtitle", "label", "description", "tooltip_text", "placeholder_text", "button_label", "heading", "body",
         "set_title", "set_label", "set_subtitle", "set_tooltip_text", "set_placeholder_text", "set_description",
         "switch_row", "add_titled_with_icon", "set_title_widget", "toast", "show_error", "choose", "choose_until", "ask_name", "with_label", "new_with_label", "add_titled")

def ui_context(before, lit, out):
    """A literal shown to the person even without a German word in it."""
    if not re.search(r"[A-Za-zÄÖÜäöüß]{2}", lit) or lit.startswith(("win.", "app.")) or re.fullmatch(r"[a-z0-9_.:-]+", lit) or "/" in lit and " " not in lit:
        return False
    m = re.search(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(\s*(?:Some\(\s*)?(?:[^()]*,\s*)?$", before)
    if m and m.group(1) in UI_FN:
        return True
    # an argument alone on its line, the call on the line before
    if before.strip() == "" and out:
        prev = out[-1].rstrip()
        m = re.search(r"([A-Za-z_][A-Za-z0-9_]*)\($", prev)
        if m and m.group(1) in UI_FN:
            return True
    return False

def wrap_file(path, dry, stats):
    src = open(path, encoding="utf-8").read()
    raw_lines = set()
    for m in re.finditer(r'r(#+)"(.*?)"\1', src, re.S):
        a = src[:m.start()].count("\n")
        b = a + m.group(0).count("\n")
        raw_lines.update(range(a, b + 1))
    lines = src.split("\n")
    out = []
    in_tests = False
    in_const = False
    depth_const = 0
    for no, line in enumerate(lines):
        st = line.strip()
        if re.match(r"#\[cfg\(test\)\]", st):
            in_tests = True
        if in_tests or no in raw_lines:
            out.append(line)
            continue
        if not in_const and re.match(r"(pub(\(crate\))? )?(const|static) [A-Z_0-9]+\s*:", st) and not st.endswith(";"):
            in_const = True
        if in_const:
            out.append(line)
            if st.endswith("];") or st.endswith("};") or st == ");" or (st.endswith(";") and not line.startswith(" ")):
                in_const = False
            continue
        if st.startswith("//") or SKIP_LINE.search(line) or re.match(r"(pub(\(crate\))? )?(const|static) ", st):
            out.append(line)
            continue
        new = line
        # 1. format!("German …") → crate::tr!( – also when the template is on the next line
        def fmt(m):
            lit = m.group(1)
            if german(lit):
                stats["format"] += 1
                return "crate::tr!(\"" + lit + "\""
            return m.group(0)
        new = re.sub(r'(?<![A-Za-z0-9_:])format!\("((?:[^"\\]|\\.)*)"', fmt, new)
        # write!(f, "German …", …) → write!(f, "{}", crate::tr!("German …", …))
        wm = re.search(r'(write(?:ln)?!\(\s*[^,()"]+,\s*)"((?:[^"\\]|\\.)*)"', new)
        if wm and german(wm.group(2)):
            open_at = wm.start(0) + wm.group(0).index("(")
            depth, i, in_str = 0, open_at, False
            close_at = None
            while i < len(new):
                c = new[i]
                if in_str:
                    if c == "\\":
                        i += 2
                        continue
                    if c == '"':
                        in_str = False
                elif c == '"':
                    in_str = True
                elif c == "(":
                    depth += 1
                elif c == ")":
                    depth -= 1
                    if depth == 0:
                        close_at = i
                        break
                i += 1
            if close_at is not None:
                new = new[:wm.start(0)] + wm.group(1) + '"{}", crate::tr!("' + wm.group(2) + '"' + new[wm.end(0):close_at] + ")" + new[close_at:]
                stats["write"] += 1
        m0 = STR.match(st)
        if m0 and out and out[-1].rstrip().endswith("format!(") and german(m0.group(1)):
            prev = out[-1].rstrip()
            out[-1] = prev[: -len("format!(")] + ("crate::tr!(" if not prev[: -len("format!(")].endswith("::") else "format!(")
            stats["format"] += 1
            out.append(new)
            continue
        # 2. other literals: crate::i18n::t("…") (a &'static str like the literal)
        res = []
        for m in STR.finditer(new):
            lit = m.group(1)
            s, e = m.span()
            before = new[:s]
            after = new[e:]
            if before.endswith("crate::tr!(") or before.endswith("i18n::t(") or before.endswith("t_owned("):
                continue
            if before.strip() == "" and out and (out[-1].rstrip().endswith("crate::tr!(") or out[-1].rstrip().endswith("format!(") or re.search(r"\bsub(_of)?\($", out[-1].rstrip())):
                continue
            if not german(lit) and not ui_context(before, lit, out):
                continue
            if s > 0 and new[s - 1] in "br#":
                continue
            # comparisons and patterns stay; a value after "=>" or "||" is translated
            if re.search(r"(==|!=|(?<!\|)\|)\s*$", before) or re.match(r"\s*(==|!=|=>|\|(?!\|))", after) or "matches!(" in before:
                stats["compare"] += 1
                continue
            mcall = re.search(r"([A-Za-z_][A-Za-z0-9_:]*)\s*\(\s*(?:[^()]*,\s*)?$", before)
            fn = mcall.group(1) if mcall else None
            fn_last = fn.split("::")[-1] if fn else None
            if fn and (fn in NOT_TEXT_FN or fn_last in NOT_TEXT_FN):
                stats["notext"] += 1
                stats_left.append(f"NOTEXT {path}:{no+1}: {line.strip()[:140]}")
                continue
            res.append((s, e, "crate::i18n::t(\"" + lit + "\")"))
            stats["t"] += 1
        for s, e, r in reversed(res):
            new = new[:s] + r + new[e:]
        out.append(new)
    text = "\n".join(out)
    if text != src and not dry:
        open(path, "w", encoding="utf-8").write(text)
    return text != src

stats_left = []
if __name__ == "__main__":
    dry = "--dry" in sys.argv
    files = [a for a in sys.argv[1:] if not a.startswith("--")] or sorted("src/" + f for f in os.listdir("src") if f.endswith(".rs") and not SKIP_FILES.match(f))
    stats = collections.Counter()
    changed = [f for f in files if wrap_file(f, dry, stats)]
    print(dict(stats), "files changed:", len(changed))
    with open(".tmp/i18n_left.txt", "w") as f:
        f.write("\n".join(stats_left))
