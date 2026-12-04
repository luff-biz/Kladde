#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Round 28 (item 6): texts that GTK reads as Pango markup must be valid
markup – a "<br>" or a bare "&" in a row's title or subtitle makes GTK drop
the text (only a warning on the terminal). Looks at every literal text
(also inside crate::i18n::t("…") and crate::tr!("…")) on a line that sets a
title/subtitle of a libadwaita row, calls a `row(` helper or `set_markup`,
unless the line escapes it (markup_escape_text) or the line above notes
"markup-escaped" (a helper that escapes its texts itself). Prints the places; exit 1
when there are any. Run from app/: python3 tools/markup_check.py"""
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

SITES = re.compile(r"(\.subtitle\(|set_subtitle\(|\brow\(|set_markup\(|ActionRow::builder\(\)\.title\(|\.title\(crate::i18n|\.title\(&crate::tr)")
LIT = re.compile(r'"((?:[^"\\]|\\.)*)"')


def valid_markup(s: str) -> bool:
    s = s.replace("\\n", "\n").replace('\\"', '"').replace("\\\\", "\\")
    s = re.sub(r"\{[a-z_0-9]*\}", "x", s)
    try:
        ET.fromstring("<markup>" + s + "</markup>")
        return True
    except ET.ParseError:
        return False


def main() -> int:
    bad = []
    for path in sorted(pathlib.Path("src").glob("*.rs")):
        if path.name.startswith(("checks", "audit")):
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        for i, line in enumerate(lines):
            if "#[test]" in line:
                break
            # (a helper that escapes itself: "markup-escaped" noted on the line above)
            if not SITES.search(line) or "markup_escape" in line or (i > 0 and "markup-escaped" in lines[i - 1]):
                continue
            for m in LIT.finditer(line):
                text = m.group(1)
                if ("<" in text or "&" in text) and not valid_markup(text):
                    bad.append(f"{path}:{i + 1}: {text[:90]}")
    for b in bad:
        print("  not valid markup:", b)
    print(f"markup_check: {'PASS' if not bad else 'FAIL'} ({len(bad)} places)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
