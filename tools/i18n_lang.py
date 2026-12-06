#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Paket I: fills the catalogs of the further languages (po/<lang>.po).

  tools/i18n_lang.py source            writes .tmp/tr/source.tsv: N<TAB>English<TAB>German
                                       (the work list; ⏎ stands for a line break)
  tools/i18n_lang.py import LANG FILE… takes "N<TAB>text" lines into po/LANG.po
  tools/i18n_lang.py missing LANG      the numbers still without a translation

The long paragraphs of the help window (src/help.rs, over 160 characters)
stay English in every language but German and English (like the README:
long texts only in de/en); they are filled in automatically. Every import
checks the placeholders ({…}) and the mnemonic underscore."""
import importlib.util
import os
import re
import sys

os.chdir(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
spec = importlib.util.spec_from_file_location("x", "tools/i18n_extract.py")
x = importlib.util.module_from_spec(spec)
spec.loader.exec_module(x)

found, _ = x.collect()
keys = list(found)
en = x.read_po("po/en.po")


def long_help(k):
    refs = found[k]
    return len(k) > 160 and all(r.startswith("src/help.rs") for r in refs)


def ph(s):
    return sorted(re.findall(r"\{[^{}]*\}", s.replace("{{", "").replace("}}", "")))


def write(lang, cat):
    # (issue #51: the plural entries keep all their forms – before, an import
    # wrote them back empty)
    forms = x.read_po(f"po/{lang}.po", forms=True)
    with open(f"po/{lang}.po", "w", encoding="utf-8") as f:
        parts = []
        for k, refs in found.items():
            if k in x.PLURALS:
                fl, fz = forms.get(k, ([], False))
                parts.append(x.entry(k, fl, refs, fz, lang))
            else:
                parts.append(x.entry(k, cat.get(k, ("", False))[0], refs, False, lang))
        f.write(x.header(lang) + "\n" + "\n\n".join(parts) + "\n")


cmd = sys.argv[1]
if cmd == "source":
    os.makedirs(".tmp/tr", exist_ok=True)
    with open(".tmp/tr/source.tsv", "w", encoding="utf-8") as f:
        for i, k in enumerate(keys):
            if long_help(k):
                continue
            e = en.get(k, ("", 0))[0]
            f.write(f"{i}\t{e.replace(chr(10), '⏎')}\t{k.replace(chr(10), '⏎')}\n")
    print(sum(1 for k in keys if not long_help(k)), "texts to translate;", sum(1 for k in keys if long_help(k)), "long help texts stay English")
    sys.exit(0)

lang = sys.argv[2]
cat = x.read_po(f"po/{lang}.po")
if cmd == "missing":
    miss = [i for i, k in enumerate(keys) if not long_help(k) and not cat.get(k, ("", 0))[0]]
    print(len(miss), "missing:", " ".join(map(str, miss[:200])))
    sys.exit(0)
if cmd == "import":
    bad = []
    n = 0
    for path in sys.argv[3:]:
        for line in open(path, encoding="utf-8").read().split("\n"):
            if not line.strip() or line.startswith("#"):
                continue
            num, t = line.split("\t", 1)
            k = keys[int(num)]
            t = t.replace("⏎", "\n")
            if ph(k) != ph(t):
                bad.append(f"{num}: placeholders {ph(k)} → {ph(t)}: {t[:60]!r}")
                continue
            if x.has_mnemonic(k) != x.has_mnemonic(t):
                bad.append(f"{num}: mnemonic underscore: {k!r} → {t!r}")
                continue
            cat[k] = (t, False)
            n += 1
    # the long help paragraphs: English – where there is no translation yet
    # (issue #51: before, an import replaced translated ones with English)
    for k in keys:
        if long_help(k) and not cat.get(k, ("", 0))[0]:
            cat[k] = (en.get(k, ("", 0))[0], False)
    write(lang, cat)
    miss = sum(1 for k in keys if not cat.get(k, ("", 0))[0])
    print(f"{lang}: {n} imported, {len(bad)} refused, {miss} missing")
    for b in bad:
        print("  " + b)
    sys.exit(1 if bad else 0)
print(__doc__)
