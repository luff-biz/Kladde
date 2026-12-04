#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Paket I: static check of every catalog of po/LINGUAS. Run from app/.

  - msgfmt --check accepts the file (format, plural forms, c-format)
  - complete: every text has a translation, nothing is fuzzy
  - placeholders: the same {…} as the German source text (Kladde++'s tr! maps
    unnamed {} by position – their order is checked by hand, see TRANSLATING.md)
  - markup: the same <tags> and &entities; as the source text
  - mnemonics: a text with "_" keeps one; the letters of one dialog (the answers
    of a question, the buttons of a dialog) and of the classic menu bar are
    unique per language (case does not matter)
Exit 1 on any problem; prints one line per problem and a summary per language."""
import collections
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(__file__))


def parse_po(path):
    """[(msgid, msgstr, fuzzy)] without the header."""
    out, cur, field, fuzzy = [], None, None, False
    def unq(s):
        return bytes(s[1:-1], "utf-8").decode("unicode_escape").encode("latin-1").decode("utf-8")
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("#,") and "fuzzy" in line:
            fuzzy = True
        elif line.startswith("msgid "):
            if cur:
                out.append(cur)
            cur, field = {"id": unq(line[6:]), "str": "", "fuzzy": fuzzy}, "id"
            fuzzy = False
        elif line.startswith("msgid_plural "):
            cur["plural"], field = unq(line[13:]), "plural"
        elif line.startswith("msgstr["):
            k = int(line[7:line.index("]")])
            cur.setdefault("forms", {})[k] = unq(line[line.index("]") + 2:])
            field = ("form", k)
        elif line.startswith("msgstr "):
            cur["str"], field = unq(line[7:]), "str"
        elif line.startswith('"') and cur is not None:
            if isinstance(field, tuple):
                cur["forms"][field[1]] += unq(line)
            else:
                cur[field] += unq(line)
    if cur:
        out.append(cur)
    # (Korrekturrunde N: a plural entry gives one tuple per form – every form is checked)
    res = []
    for e in out:
        if not e["id"]:
            continue
        if "forms" in e:
            forms = [e["forms"][k] for k in sorted(e["forms"])]
            if e["id"] and all(not f for f in forms):
                forms = [""]
            res += [(e["id"], f, e["fuzzy"]) for f in forms]
        else:
            res.append((e["id"], e["str"], e["fuzzy"]))
    return res


PH = re.compile(r"\{[^{}]*\}")
# Pango markup only (texts like "-n<line>" or "<UserLang>" are literal and may change)
TAG = re.compile(r"</?(?:b|i|u|s|tt|big|small|sub|sup|span|a)(?:\s[^<>]*)?>")
ENT = re.compile(r"&[a-zA-Z#0-9]+;")
MNEM_ID = re.compile(r"(?:^|[\s(])_[^\s_]|[^\W\d_]_[^\W\d_]")


def placeholders(s):
    return collections.Counter(PH.findall(s.replace("{{", "").replace("}}", "")))


def mnemonic(s):
    i = s.find("_")
    while i != -1 and i + 1 < len(s):
        c = s[i + 1]
        if c != "_" and not c.isspace():
            return c.casefold()
        i = s.find("_", i + 2)
    return None


def string_literals(text):
    return re.findall(r'"((?:[^"\\]|\\.)*)"', text)


def bracket_groups(src, ids):
    """Arrays `&[ … ]` and runs of `x.add_response(…)` with at least two mnemonic texts."""
    groups = []
    for m in re.finditer(r"&\[", src):
        depth, j = 0, m.start() + 1
        while j < len(src):
            if src[j] == "[":
                depth += 1
            elif src[j] == "]":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        inner = src[m.end():j]
        g = [s for s in string_literals(inner) if s in ids and MNEM_ID.search(s)]
        if len(g) >= 2:
            groups.append(g)
    # runs of add_response on one receiver
    runs = collections.defaultdict(list)
    for m in re.finditer(r"(\w+)\.add_response\(\s*\"[^\"]*\"\s*,\s*(?:crate::i18n::t\()?\"((?:[^\"\\]|\\.)*)\"", src):
        recv, label = m.group(1), m.group(2)
        line = src.count("\n", 0, m.start())
        runs[(recv, line // 40)].append(label)
    for g in runs.values():
        g = [s for s in g if s in ids and MNEM_ID.search(s)]
        if len(g) >= 2:
            groups.append(g)
    return groups


# dialogs whose buttons are built one by one (not a response array)
EXTRA_GROUPS = [
    ["_Alle markieren", "Markierten Text _kopieren", "Alle Markierungen _löschen"],
]


def top_labels():
    src = open("src/menubar.rs", encoding="utf-8").read()
    block = src[src.index("pub const TOP"):src.index("];", src.index("pub const TOP"))]
    return re.findall(r'\(\s*"([^"]+)"\s*,', block)


def main():
    langs = [l.strip() for l in open("po/LINGUAS", encoding="utf-8") if l.strip() and not l.startswith("#")]
    de = {i: s for i, s, _ in parse_po("po/de.po")}
    ids = set(de)
    groups = []
    for root, _, files in os.walk("src"):
        for f in files:
            if f.endswith(".rs") and not f.startswith(("checks", "audit")):
                groups += bracket_groups(open(os.path.join(root, f), encoding="utf-8").read(), ids)
    groups += EXTRA_GROUPS
    top = top_labels()
    groups.append(top)
    # the Alt+letter shortcuts of both profiles: a menu of the bar must not take one
    alt_keys = {c.casefold() for c in re.findall(r'"<Alt>([a-zA-Z])"', open("src/shortcuts.rs", encoding="utf-8").read())}
    # every group's texts exist in the catalog
    problems = 0
    for g in groups:
        for s in g:
            if s not in ids:
                print(f"source: {s!r} of a mnemonic group is not in po/de.po")
                problems += 1
    total = 0
    for lang in langs:
        path = f"po/{lang}.po"
        n = 0
        r = subprocess.run(["msgfmt", "--check", "-o", os.devnull, path], capture_output=True, text=True)
        if r.returncode != 0:
            print(f"{lang}: msgfmt --check: {r.stderr.strip()[:500]}")
            n += 1
        entries = parse_po(path)
        tr = {}
        for i, s, fuzzy in entries:
            tr[i] = s or (i if lang == "de" else "")
            if fuzzy:
                print(f"{lang}: fuzzy: {i!r}")
                n += 1
            if not s and lang != "de":
                print(f"{lang}: missing: {i!r}")
                n += 1
                continue
            s = s or i
            if placeholders(i) != placeholders(s):
                print(f"{lang}: placeholders differ: {i!r} → {s!r}")
                n += 1
            if collections.Counter(TAG.findall(i)) != collections.Counter(TAG.findall(s)):
                print(f"{lang}: markup differs: {i!r} → {s!r}")
                n += 1
            if collections.Counter(ENT.findall(i)) != collections.Counter(ENT.findall(s)):
                print(f"{lang}: entities differ: {i!r} → {s!r}")
                n += 1
            if MNEM_ID.search(i) and mnemonic(s) is None:
                print(f"{lang}: mnemonic lost: {i!r} → {s!r}")
                n += 1
        missing_ids = ids - set(tr)
        for i in sorted(missing_ids):
            print(f"{lang}: not in the catalog: {i!r}")
            n += 1
        for i in top:
            c = mnemonic(tr.get(i) or i)
            if c in alt_keys:
                print(f"{lang}: menu bar letter '{c}' of {tr.get(i) or i!r} is the Alt+{c} shortcut")
                n += 1
        for g in groups:
            letters = collections.defaultdict(list)
            for i in g:
                s = tr.get(i) or i
                c = mnemonic(s)
                if c:
                    letters[c].append(s)
            for c, labels in letters.items():
                if len(labels) > 1:
                    print(f"{lang}: mnemonic '{c}' twice in one dialog/menu bar: {labels}")
                    n += 1
        print(f"check-translations: {lang}: {len(entries)} texts, {n} problems")
        total += n
    print(f"check-translations: {len(langs)} languages, {len(groups)} mnemonic groups, {problems + total} problems")
    return 1 if problems + total else 0


if __name__ == "__main__":
    sys.exit(main())
