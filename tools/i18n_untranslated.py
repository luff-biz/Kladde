#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Round 23 (audit of Paket E, item 5): a static check for visible texts that
are not marked for translation. It looks at every string literal in src/*.rs
(not in tests, checks, audits, debug output or consts – consts are tables that
are translated where they are shown) and reports a literal when
  - it looks German (umlauts, „…“, common German words – the word list of
    tools/i18n_wrap.py), or
  - it stands in a place where text is shown (a label, title, tooltip, toast,
    dialog, accessible name, a banner button, a menu button, …) and looks
    like words,
and it is not inside crate::i18n::t(…), crate::tr!(…), crate::trn!(…) or t_owned(…).
Known exceptions (texts that are no UI or are translated later) are listed
in tools/i18n_allow.txt as "file<TAB>literal".
Exit status 1 and a list when something is found.
Usage: tools/i18n_untranslated.py [--list] [project root]"""
import os, re, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from i18n_wrap import GERMAN, SKIP_FILES, SKIP_LINE, STR  # noqa: E402

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# (issue #25) another project tree can be checked: tools/i18n_untranslated.py <root>
if len(sys.argv) > 1 and os.path.isdir(sys.argv[1]):
    HERE = os.path.abspath(sys.argv[1])
SRC = os.path.join(HERE, "src")

# calls whose (first) argument is shown
SINKS = re.compile(
    r"(\.(title|subtitle|label|description|tooltip_text|placeholder_text|button_label|heading|body|text|set_title|set_label|set_subtitle|set_tooltip_text|"
    r"set_placeholder_text|set_description|set_button_label|set_text|toast|show_error|add_response|set_heading|set_body)\s*\(\s*(Some\(\s*)?(&)?$"
    r"|Property::Label\(\s*$|Property::Description\(\s*$|AlertDialog::new\(\s*Some\(\s*$|AlertDialog::new\([^)]*,\s*Some\(\s*$"
    r"|flat_menu_button\(\s*$|flat_menu_button\([^)]*,\s*$|ActionRow::builder\(\)\.title\(\s*$|=>\s*Some\(\s*$|Label::new\(\s*Some\(\s*$|Button::with_label\(\s*$"
    r"|ButtonContent::builder\(\)\.label\(\s*$|Toast::new\(\s*&?$|with_mnemonic\(\s*$)"
)
WRAPPED = re.compile(r"(i18n::t\(\s*$|\bt\(\s*$|tr!\(\s*$|trn!\(\s*$|trn!\([^\x22]*,\s*$|trn!\([^\x22]*,\s*\x22(?:[^\x22\\]|\\.)*\x22,\s*$|t_owned\(\s*&?$|sub(_of)?\(\s*$|tr_formatted\(\s*$)")
WORDS = re.compile(r"^[A-ZÄÖÜ][A-Za-zÄÖÜäöüß0-9 .,:;!?()/'„“–…+-]{2,}$")


def _po_words(path, field):
    """Lower-case words (4+ letters) of the msgids (field "msgid") or msgstrs of a catalogue."""
    out = set()
    p = os.path.join(HERE, "po", path)
    if not os.path.exists(p):
        return out
    for line in open(p, encoding="utf-8"):
        if line.startswith(field + " ") or (field == "msgstr" and line.startswith("msgstr[")):
            out.update(w.lower() for w in re.findall(r"[A-Za-zÄÖÜäöüß]{4,}", line.split(" ", 1)[1]))
    return out


# issue #25: a word of the German source texts that the English catalogue never uses
# (verbinden, zulassen, ablehnen …) marks a German literal – not only a fixed word list
GERMAN_ONLY = _po_words("de.po", "msgid") - _po_words("en.po", "msgstr")


def german(s):
    t = s.replace("_", "")
    if GERMAN.search(t):
        return True
    return any(w.lower() in GERMAN_ONLY for w in re.findall(r"[A-Za-zÄÖÜäöüß]{4,}", t))


TABLE_FILES = {"menus.rs", "tabmenu.rs"}


def technical(lit):
    if "::" in lit or lit.lstrip().startswith("<") or lit.startswith("--"):
        return True
    if re.fullmatch(r"\$\([A-Z_]+\)", lit) or (re.fullmatch(r"[a-z0-9_.-]+", lit) and re.search(r"[0-9_.-]", lit)):
        return True
    if not re.search(r"\s", lit) and re.search(r"[{}/<>.$#]", lit):
        return True
    if re.match(r"^[a-z_]+ = ", lit):
        return True
    # only placeholders and punctuation (debug output of checks)
    return not re.search(r"[A-Za-zÄÖÜäöüß]", re.sub(r"\{[^}]*\}", "", lit))


# issue #25: a label with a mnemonic ("_Verwerfen", "Speichern _unter …") is always shown
MNEMONIC = re.compile(r"^(?=.*[A-Za-zÄÖÜäöü]{2})(?:.*[\s(])?_[A-Za-zÄÖÜäöü?]")
# issue #25: the answers of a dialog ("discard", "_Verwerfen") and the fields of a question
TUPLE_OR_FIELD = re.compile(r'\(\s*"[a-z][a-z0-9-]*",\s*&?$|\b(heading|body|accept|title|subtitle|label|tooltip)\s*:\s*&?$')


def allowed():
    out = set()
    p = os.path.join(HERE, "tools", "i18n_allow.txt")
    if os.path.exists(p):
        for l in open(p, encoding="utf-8"):
            l = l.rstrip("\n")
            if l and not l.startswith("#") and "\t" in l:
                f, lit = l.split("\t", 1)
                out.add((f, lit))
    return out


def scan(path, allow):
    name = os.path.basename(path)
    src = open(path, encoding="utf-8").read()
    raw = set()
    for m in re.finditer(r'r(#+)"(.*?)"\1', src, re.S):
        a = src[:m.start()].count("\n")
        raw.update(range(a, a + m.group(0).count("\n") + 1))
    found = []
    prev = ""
    in_tests = in_const = False
    # (Korrekturrunde N: a crate::trn!( spread over lines – its literals are marked)
    in_trn = False
    all_lines = src.split("\n")
    for no, line in enumerate(all_lines):
        st = line.strip()
        if re.search(r"trn!\(\s*$", line):
            in_trn = True
            prev = line
            continue
        if in_trn:
            if st.startswith(")"):
                in_trn = False
            continue
        if re.match(r"#\[cfg\(test\)\]", st):
            nxt = next((x.strip() for x in all_lines[no + 1:] if x.strip()), "")
            # only a test module ends the code (round 23)
            if re.match(r"(pub(\(crate\))? )?mod ", nxt):
                in_tests = True
        if in_tests or no in raw:
            continue
        if not in_const and re.match(r"(pub(\(crate\))? )?(const|static) [A-Z_0-9]+\s*:", st) and not st.endswith(";"):
            in_const = True
        if in_const:
            if st.endswith("];") or st.endswith("};") or st == ");" or (st.endswith(";") and not line.startswith(" ")):
                in_const = False
            continue
        if st.startswith("//") or SKIP_LINE.search(line) or re.match(r"(pub(\(crate\))? )?(const|static) ", st):
            continue
        code = line.split(" // ")[0]
        for m in STR.finditer(code):
            lit = m.group(1)
            before = code[: m.start()]
            if before.strip() == "" and prev:
                # the call stands on the line before ("crate::tr!(\n  \"…\"")
                before = prev.rstrip()
            if WRAPPED.search(before):
                continue
            # compared or searched for – no text that is shown
            if re.search(r"(==|!=)\s*$|\.(contains|starts_with|ends_with|strip_prefix|strip_suffix|find|rfind|split|split_once|replace|eq|eq_ignore_ascii_case|matches|trim_start_matches|trim_end_matches)\(\s*&?$", before):
                continue
            if (name, lit) in allow:
                continue
            # standard abbreviations (control character names like NUL, RLO, ZWSP)
            if re.fullmatch(r"[A-Z0-9]{2,5}", lit):
                continue
            # (issue #25) technical strings: paths, Rust paths, keys, file names, accelerators,
            # $(VARIABLES), command line options, markup templates, pure placeholders
            if technical(lit):
                continue
            # (issue #25) the menu tables of menus.rs and tabmenu.rs translate their labels
            # themselves (section/sub/item → t_owned): ("Label", "win.action")
            after = code[m.end():m.end() + 12]
            if name in TABLE_FILES and (re.match(r'",?\s*"(win|app)\.', '"' + after) or re.search(r"\b(sub|item|section)\(\s*&?\[?\(?\s*$", before)):
                continue
            sink = bool(SINKS.search(before) or TUPLE_OR_FIELD.search(before)) and bool(WORDS.match(lit.lstrip("_"))) and not re.fullmatch(r"[a-z0-9_.:-]+", lit)
            mnemonic = bool(MNEMONIC.match(lit)) and not re.fullmatch(r"[A-Za-z0-9_]+", lit.replace("_", "", 1).replace(" ", "")) or bool(re.fullmatch(r"_[A-ZÄÖÜ][a-zäöüß]+", lit))
            if german(lit) or sink or mnemonic:
                # a German literal used as a key or compared is no text that is shown
                after = code[m.end():m.end() + 6]
                if re.match(r"\s*(=>|==|!=|\))\s*\{?", after) and not sink and re.search(r"(==|!=|match|\bif\b|=>\s*$)", before[-12:] + after):
                    continue
                found.append((name, no + 1, lit))
        if st:
            prev = code
    return found


def main():
    allow = allowed()
    found = []
    for f in sorted(os.listdir(SRC)):
        if f.endswith(".rs") and not SKIP_FILES.match(f):
            found += scan(os.path.join(SRC, f), allow)
    for f, n, lit in found:
        print(f"{f}:{n}\t{lit}")
    print(f"i18n_untranslated: {len(found)} unmarked visible texts")
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
