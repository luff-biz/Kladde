#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Paket I: licence facts stay consistent. Run from app/.

  - LICENSE is the full GPL-3.0 text (same as COPYING)
  - Cargo.toml says GPL-3.0-or-later; the metainfo GPL-3.0-or-later / CC0-1.0
  - every Rust source and every script carries the SPDX line
  - the twelve excluded Notepad++ themes are not bundled; every bundled theme is listed
    in SOURCES.md; THIRD-PARTY.md names the MIT copyright holders
  - the project files exist (README in English and German, CONTRIBUTING, SECURITY,
    CODE_OF_CONDUCT, TRANSLATING, THIRD-PARTY, CHANGELOG)"""
import glob
import os
import re
import sys

problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


lic = open("LICENSE", encoding="utf-8").read() if os.path.exists("LICENSE") else ""
need("GNU GENERAL PUBLIC LICENSE" in lic and "Version 3, 29 June 2007" in lic and "END OF TERMS AND CONDITIONS" in lic, "LICENSE is the full GPL-3.0 text")
need(lic == open("COPYING", encoding="utf-8").read(), "LICENSE and COPYING are the same text")
cargo = open("Cargo.toml", encoding="utf-8").read()
need(re.search(r'^license\s*=\s*"GPL-3.0-or-later"', cargo, re.M) is not None, "Cargo.toml license = GPL-3.0-or-later")
meta = open("data/app.kladde.Kladde.metainfo.xml", encoding="utf-8").read()
need("<project_license>GPL-3.0-or-later</project_license>" in meta and "<metadata_license>CC0-1.0</metadata_license>" in meta, "metainfo licences")
missing = []
# (Korrekturrunde N, 7: also every file in tools/ without an extension – the wrappers)
noext = [p for p in glob.glob("tools/*") if os.path.isfile(p) and "." not in os.path.basename(p)]
for p in glob.glob("src/**/*.rs", recursive=True) + glob.glob("tools/*.sh") + glob.glob("tools/*.py") + noext:
    head = "".join(open(p, encoding="utf-8").readlines()[:3])
    if "SPDX-License-Identifier: GPL-3.0-or-later" not in head:
        missing.append(p)
need(not missing, f"SPDX line in every source file and script ({missing[:5]})")
conv = open("src/npp_convert.rs", encoding="utf-8").read()
excluded = re.findall(r'\("([^"]+\.xml)",\s*"', conv[conv.index("pub const EXCLUDED"):conv.index("];", conv.index("pub const EXCLUDED"))])
sources = open("data/npp-themes/SOURCES.md", encoding="utf-8").read()
table = re.findall(r"^\| `([^`]+)` \| ([^|]+?) \|", sources, re.M)
files = {os.path.basename(p)[:-4] for p in glob.glob("data/npp-themes/*.xml")}
need(len(excluded) == 12, f"12 themes are excluded ({len(excluded)})")
need(not any(orig.strip() in excluded for _, orig in table), "no excluded theme is listed as bundled")
need({sid for sid, _ in table} == files, f"every bundled theme file is in SOURCES.md ({len(files)} files, {len(table)} rows)")
third = open("THIRD-PARTY.md", encoding="utf-8").read() if os.path.exists("THIRD-PARTY.md") else ""
need(all(h in third for h in ["Fabio Zendhi Nagao", "Oren Farhi", "Andrzej Piontek", "shythulu", "CASK"]), "THIRD-PARTY.md names the MIT copyright holders")
need("Permission is hereby granted, free of charge" in third, "THIRD-PARTY.md carries the MIT text")
need("no Notepad++ program code" in " ".join(third.split()) and "stylers.model.xml" in third, "THIRD-PARTY.md says: no Notepad++ program code, the default colours are converted")
for f in ["README.md", "README.de.md", "CONTRIBUTING.md", "SECURITY.md", "CODE_OF_CONDUCT.md", "TRANSLATING.md", "THIRD-PARTY.md", "CHANGELOG.md", "docs/FEATURES.md"]:
    need(os.path.exists(f) and os.path.getsize(f) > 500, f"{f} exists")
readme = open("README.md", encoding="utf-8").read()
need("README.de.md" in readme and "README.md" in open("README.de.md", encoding="utf-8").read(), "the two READMEs link to each other")
need("trademark of its owner" in readme and "not affiliated" in readme, "README: trademark note")
need(not re.search(r"chameleon|chamäleon", readme, re.I), "README shows no Notepad++ mascot")
# Korrekturrunde N (5): the crates' licence texts are shipped; only crates of the Linux build are listed
tpl = open("THIRD-PARTY-LICENSES.md", encoding="utf-8").read() if os.path.exists("THIRD-PARTY-LICENSES.md") else ""
need(tpl.count("\n## ") > 100 and "```text" in tpl, "THIRD-PARTY-LICENSES.md carries the licence texts of the crates")
table = third[third.find("<!-- crates:begin -->"):third.find("<!-- crates:end -->")]
need(table and not re.search(r"\b(windows-sys|windows-link|windows-targets|winapi-util|winapi)\b", table), "THIRD-PARTY.md lists only crates of the Linux build")
man = open("flatpak/app.kladde.Kladde.json", encoding="utf-8").read()
need("THIRD-PARTY-LICENSES.md /app/share/licenses/app.kladde.Kladde/" in man, "the Flatpak installs THIRD-PARTY-LICENSES.md")
print(f"check-license: {len(problems)} problems")
sys.exit(1 if problems else 0)
