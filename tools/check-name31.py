#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Round 31 (Teil U): the visible name is "Kladde++". No text a person sees
contains "Kladde" without "++": the strings of the program (Rust string
literals outside tests, every message catalogue), the desktop file, the
metainfo, the bundled colour schemes' names, README and help. Allowed: the
app id (app.kladde.Kladde), the command `kladde` and paths (lower case), and
lines marked with "name-check: keep" (the MCP server name and other technical
names that must stay). Prints every place and FAIL, or PASS.
Run from app/: python3 tools/check-name31.py"""
import os
import re
import sys

here = os.path.dirname(os.path.abspath(__file__))
root = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(here)
WORD = re.compile(r"(?<![./\w])Kladde(?![+\w])")
# (issue #41: the file names of the AppImage, "Kladde-0.3.0-x86_64.AppImage", "Kladde-*…")
ALLOWED = [re.compile(p) for p in [r"app\.kladde\.Kladde", r"KLADDE_", r"[a-z0-9_]Kladde", r"Kladde-(\*|<|\d)"]]
bad = []


ESC = re.compile(r"\\(u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)")


def decode(text):
    """Korrekturrunde M (N5): the text as it is shown – escapes (\\n, \\t, \\", \\\\,
    \\u{…}) decoded, so that "\\nKladde" is a line break before the name."""
    def one(m):
        e = m.group(1)
        if e.startswith("u{"):
            return chr(int(e[2:-1], 16))
        if e.startswith("x"):
            return chr(int(e[1:], 16))
        return {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(e, e)
    return ESC.sub(one, text)


def hits(text):
    t = decode(text)
    for a in ALLOWED:
        t = a.sub("", t)
    return WORD.findall(t)


def note(where, line):
    bad.append(f"{where}: {line.strip()[:160]}")


# 1. Rust string literals (not in comments, not in the test and check modules)
lit = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
for name in sorted(os.listdir(os.path.join(root, "src"))):
    if not name.endswith(".rs") or re.match(r"(audit|checks)\d", name) or name.startswith("checks"):
        continue
    path = os.path.join(root, "src", name)
    in_tests = False
    lines = open(path, encoding="utf-8").read().split("\n")
    for i, line in enumerate(lines, 1):
        if line.startswith("#[cfg(test)]"):
            in_tests = True
        if in_tests:
            continue
        code = line.split("//")[0] if not re.search(r'"[^"]*//', line) else line
        if line.lstrip().startswith("//"):
            continue
        if "name-check: keep" in line or (i > 1 and "name-check: keep" in lines[i - 2]):
            continue
        for m in lit.finditer(code):
            if hits(m.group(1)):
                note(f"src/{name}:{i}", line)
# raw multi-line strings (the --help text and others): whole file once more for r#"..."# and long "..." blocks
for name in sorted(os.listdir(os.path.join(root, "src"))):
    if not name.endswith(".rs") or name.startswith(("audit", "checks")):
        continue
    text = open(os.path.join(root, "src", name), encoding="utf-8").read()
    text = text.split("\n#[cfg(test)]")[0]
    for m in re.finditer(r'(?s)(?<![A-Za-z0-9_])"((?:[^"\\]|\\.)*\n(?:[^"\\]|\\.)*)"', text):
        for k, l in enumerate(m.group(1).split("\n")):
            if hits(l):
                note(f"src/{name} (multi-line string)", l)
# 2. message catalogues (both sides)
# (N5: every language of po/LINGUAS, not only German and English)
langs = [l.strip() for l in open(os.path.join(root, "po", "LINGUAS"), encoding="utf-8") if l.strip() and not l.startswith("#")]
for po in [f"po/{l}.po" for l in langs] + ["po/kladde.pot"]:
    p = os.path.join(root, po)
    if not os.path.exists(p):
        continue
    for i, line in enumerate(open(p, encoding="utf-8"), 1):
        if line.startswith(("msgid", "msgstr", '"')) and hits(line):
            note(f"{po}:{i}", line)
# 3. desktop file, metainfo, colour schemes' names
for f in ["data/app.kladde.Kladde.desktop", "data/app.kladde.Kladde.metainfo.xml"]:
    if not os.path.exists(os.path.join(root, f)):
        continue
    for i, line in enumerate(open(os.path.join(root, f), encoding="utf-8"), 1):
        if line.strip().startswith("<!--") or line.strip().startswith("#"):
            continue
        if hits(line):
            note(f"{f}:{i}", line)
sd = os.path.join(root, "data", "styles")  # (absent in the test fixture)
for f in sorted(os.listdir(sd)) if os.path.isdir(sd) else []:
    for i, line in enumerate(open(os.path.join(sd, f), encoding="utf-8"), 1):
        if re.search(r"<style-scheme|<author|<description|_name=|name=", line) and hits(line):
            note(f"data/styles/{f}:{i}", line)
# 4. README (code blocks with commands and paths are lower case anyway)
for i, line in enumerate(open(os.path.join(root, "README.md"), encoding="utf-8"), 1):
    if "name-check: keep" in line:
        continue
    if hits(line):
        note(f"README.md:{i}", line)

for b in bad:
    print("  " + b)
print(f"check-name31: {len(bad)} visible places with 'Kladde' without '++'")
print("check-name31: PASS" if not bad else "check-name31: FAIL")
sys.exit(0 if not bad else 1)
