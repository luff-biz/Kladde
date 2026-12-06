#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Adds English translations to po/en.po: a file of "N<TAB>text" lines whose
numbers refer to the list of missing texts (.tmp/missing.txt, written by
`tools/i18n_add.py --list`). ⏎ stands for a line break."""
import importlib.util, sys, re
spec = importlib.util.spec_from_file_location("x", "tools/i18n_extract.py")
x = importlib.util.module_from_spec(spec); spec.loader.exec_module(x)
found, _ = x.collect()
en = x.read_po("po/en.po")
miss = [k for k in found if not en.get(k, ("", 0))[0]]
if sys.argv[1] == "--list":
    with open(".tmp/missing.txt", "w") as f:
        for i, k in enumerate(miss):
            f.write(f"{i}\t{k.replace(chr(10), '⏎')}\n")
    print(len(miss), "missing")
    sys.exit(0)
tr = {}
for line in open(sys.argv[1], encoding="utf-8").read().split("\n"):
    if line.strip():
        n, t = line.split("\t", 1)
        tr[int(n)] = t.replace("⏎", "\n")
assert len(tr) == len(miss), (len(tr), len(miss))
ph = lambda s: sorted(re.findall(r"\{[^{}]*\}", s.replace("{{", "").replace("}}", "")))
for i, k in enumerate(miss):
    assert ph(k) == ph(tr[i]), (k, tr[i])
    en[k] = (tr[i], False)
# (issue #51: the plural entries keep all their forms)
forms = x.read_po("po/en.po", forms=True)
with open("po/en.po", "w", encoding="utf-8") as f:
    parts = [x.entry(k, forms.get(k, ([], False))[0], refs, False, "en") if k in x.PLURALS else x.entry(k, en.get(k, ("", 0))[0], refs, False, "en") for k, refs in found.items()]
    f.write(x.header("en") + "\n" + "\n\n".join(parts) + "\n")
print(len(tr), "added")
