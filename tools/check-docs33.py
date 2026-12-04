#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde M (13, N7): what the documents say is true. Run from app/.

  - no document says a file with hard links gets a new inode when it is saved
    (GIO writes such a file in place – the inode stays; checked in ROUND33 hexsave)
  - both READMEs name the limits of the checks' guard and the temporary files"""
import re
import sys

problems = []
WRONG = re.compile(r"hard links? (?:gets?|bekommt|erhält) (?:a )?(?:new|neue) inode", re.I)
for f in ["README.md", "README.de.md", "CHANGELOG.md", "docs/FEATURES.md", "SECURITY.md", "CONTRIBUTING.md"]:
    for i, line in enumerate(open(f, encoding="utf-8"), 1):
        if WRONG.search(line):
            problems.append(f"{f}:{i}: {line.strip()[:120]}")
            print(f"  FAIL {f}:{i}: says hard links get a new inode")
for f, words in [("README.md", ["never watches `/tmp`", ".owncloudsync.log", "TMPDIR"]), ("README.de.md", ["beobachtet nie `/tmp`", ".owncloudsync.log", "TMPDIR"])]:
    t = " ".join(open(f, encoding="utf-8").read().split())
    for w in words:
        if w not in t:
            problems.append(f"{f}: {w}")
            print(f"  FAIL {f} does not name {w!r}")
print(f"check-docs33: {len(problems)} problems")
sys.exit(1 if problems else 0)
