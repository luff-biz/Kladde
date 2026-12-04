#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Paket I: the project address is kept in ONE place – `repository` in Cargo.toml (the
program reads it as CARGO_PKG_REPOSITORY, tools/gen_appdata.py writes it into the
metainfo). This check fails when another place disagrees or a placeholder address is
left. Run from app/."""
import os
import re
import sys

repo = re.search(r'^repository\s*=\s*"([^"]+)"', open("Cargo.toml", encoding="utf-8").read(), re.M).group(1)
problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


need(repo == "https://github.com/luff-biz/Kladde", f"Cargo.toml repository is the GitHub project ({repo})")
meta = open("data/app.kladde.Kladde.metainfo.xml", encoding="utf-8").read()
need(f'<url type="homepage">{repo}</url>' in meta, "metainfo homepage = repository")
need(f'<url type="bugtracker">{repo}/issues</url>' in meta, "metainfo bug tracker = repository/issues")
need(f'<url type="vcs-browser">{repo}</url>' in meta, "metainfo source code = repository")
for readme in ["README.md", "README.de.md", "SECURITY.md", "CONTRIBUTING.md"]:
    text = open(readme, encoding="utf-8").read() if os.path.exists(readme) else ""
    need(repo in text and f"{repo}/issues" in text, f"{readme} names the repository and its issues")
main = open("src/main.rs", encoding="utf-8").read()
need('env!("CARGO_PKG_REPOSITORY")' in main, "the program takes the address from Cargo.toml")
dialogs = open("src/dialogs.rs", encoding="utf-8").read()
need("crate::REPOSITORY" in dialogs and "issues" in dialogs, "the About dialog uses it for website and bug reports")
# no second copy of the address in the program, no placeholder anywhere
literal, placeholder = [], []
for root, dirs, files in os.walk("."):
    dirs[:] = [d for d in dirs if d not in {"target", ".tmp", "sysdeps", "shots", ".git", "flatpak"} and not d.startswith(".flatpak")]
    for f in files:
        p = os.path.join(root, f)[2:]
        if not f.endswith((".rs", ".md", ".xml", ".desktop", ".json", ".toml", ".sh", ".py", ".po", ".pot", ".txt")):
            continue
        if p in {"tools/check-urls.py"}:
            continue
        try:
            text = open(p, encoding="utf-8").read()
        except UnicodeDecodeError:
            continue
        if "kladde.example.org" in text:
            placeholder.append(p)
        if p.startswith("src/") and "github.com/luff-biz" in text:
            literal.append(p)
need(not placeholder, f"no placeholder address kladde.example.org ({placeholder})")
need(not literal, f"the address is not written into the program a second time ({literal})")
print(f"check-urls: {len(problems)} problems ({repo})")
sys.exit(1 if problems else 0)
