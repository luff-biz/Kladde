#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde N (3): the dark scheme "Kladde++ Klassisch (dunkel)" is an own palette.
Run from app/.

  - no colour of the Notepad++ dark mode theme (DarkModeDefault.xml, GPL-2-only,
    "based on Zenburn") – the values the scheme had before – and no colour close to one
    of them (distance in RGB < 12) is used (#FFFFFF only as the translucent map overlay)
  - every text colour reaches a contrast of at least 4.5:1 (WCAG AA) on the background,
    on the current line and on the selection; the line numbers on their background too
  - THIRD-PARTY.md no longer says the dark scheme uses Notepad++'s dark mode colours"""
import re
import sys

OLD = "#0C0C0C #101010 #3F3F3F #4C4C4C #4F5F5F #585858 #5F5F5F #7F9F7F #808040 #808080 #8A8A8A #8C2659 #8CD0D3 #8FAF9F #93E0E3 #9F9D6D #A3DCA3 #BFEBBF #C2BE9E #C89191 #CC9393 #CEDF99 #CFBFAF #DCA3A3 #DCDCCC #DFC47D #DFDFDF #E3CEAB #F09F9F #F0F9F9 #FF8000 #FFCFAF".split()
problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


def rgb(c):
    c = c.lstrip("#")[:6]
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


def lum(c):
    def ch(v):
        v /= 255
        return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
    r, g, b = (ch(v) for v in rgb(c))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    la, lb = sorted([lum(a), lum(b)], reverse=True)
    return (la + 0.05) / (lb + 0.05)


x = open("data/styles/kladde-classic-dark.xml", encoding="utf-8").read()
styles = dict(re.findall(r'<style name="([^"]+)"([^/]*)/>', x))
attr = lambda n, a: (re.search(a + r'="(#[0-9A-Fa-f]{6})', styles.get(n, "")) or [None, None])[1]
colours = {c.upper() for c in re.findall(r'#[0-9A-Fa-f]{6}(?![0-9A-Fa-f])', x)}
same = sorted(colours & set(OLD))
close = sorted({c for c in colours for o in OLD if c not in same and sum((p - q) ** 2 for p, q in zip(rgb(c), rgb(o))) ** 0.5 < 12})
need(not same, f"no colour of the old (Notepad++ dark mode / Zenburn) palette {same}")
need(not close, f"no colour close to one of them {close}")
bg, cur, sel = attr("text", "background"), attr("current-line", "background"), attr("selection", "background")
low = []
for n, a in styles.items():
    fg = re.search(r'foreground="(#[0-9A-Fa-f]{6})"', a)
    if not fg or n in ("right-margin", "draw-spaces", "line-numbers", "current-line-number"):
        continue
    for back in (bg, cur, sel):
        if contrast(fg.group(1), back) < 4.5:
            low.append(f"{n} {fg.group(1)} on {back}: {contrast(fg.group(1), back):.2f}")
need(not low, f"every text colour ≥ 4.5:1 on the background, the current line and the selection {low[:6]}")
ln = contrast(attr("line-numbers", "foreground"), attr("line-numbers", "background"))
need(ln >= 4.5, f"line numbers ≥ 4.5:1 ({ln:.2f})")
sm = contrast(attr("text", "foreground"), attr("search-match", "background") or bg)
need(sm >= 4.5, f"text on a search match ≥ 4.5:1 ({sm:.2f})")
t = open("THIRD-PARTY.md", encoding="utf-8").read()
need("dark mode theme; only colour values were taken" not in t and "own palette" in t, "THIRD-PARTY.md describes the dark scheme as an own palette")
print(f"check-scheme35: {len(colours)} colours, {len(problems)} problems")
sys.exit(1 if problems else 0)
