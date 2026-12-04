#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde M (N4): tests and check scripts leave nothing in /tmp. Run from app/.

  - no Rust test makes a file or folder at a fixed /tmp path, and only
    src/testdir.rs (the self-deleting test folder), the picture mode in main.rs and the
    GUI checks (they run inside tools/isolated.sh) ask for std::env::temp_dir()
  - tools/isolated.sh gives every run its own TMPDIR inside the run's folder (deleted
    by its trap); a script that makes a folder in /tmp itself also deletes it
  - the MCP self-test deletes its temporary folder"""
import glob
import re
import sys

problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


FIXED = re.compile(r'(?:PathBuf::from|Path::new)\(\s*"/tmp"\s*\)|(?:PathBuf::from|Path::new)\(\s*format!\(\s*"/tmp/')
bad_fixed, bad_tmp = [], []
for p in sorted(glob.glob("src/*.rs")):
    s = open(p, encoding="utf-8").read()
    for i, line in enumerate(s.splitlines(), 1):
        if FIXED.search(line) and "N4-ok:" not in line:
            bad_fixed.append(f"{p}:{i}")
        if "temp_dir()" in line and not (p == "src/testdir.rs" or p == "src/main.rs" or p.startswith("src/checks")):
            bad_tmp.append(f"{p}:{i}")
need(not bad_fixed, f"no fixed /tmp path in the sources {bad_fixed[:6]}")
need(not bad_tmp, f"tests use crate::testdir, not temp_dir() {bad_tmp[:6]}")

iso = open("tools/isolated.sh", encoding="utf-8").read()
need(re.search(r'export TMPDIR="\$base/tmp"', iso) is not None and "trap cleanup EXIT" in iso and 'rm -rf ${base:+"$base"}' in iso, "isolated.sh: own TMPDIR inside the run's folder, deleted by the trap")

for p in sorted(glob.glob("tools/*.sh")):
    s = open(p, encoding="utf-8").read()
    if re.search(r"mktemp -d /tmp", s):
        need("rm -rf" in s or "rmtree" in s, f"{p}: a folder it makes in /tmp is deleted again")
mcp = open("tools/mcp-selftest.sh", encoding="utf-8").read()
need("atexit.register(shutil.rmtree, tmp" in mcp, "mcp-selftest.sh deletes its temporary folder")
reg = open("tools/regress.sh", encoding="utf-8").read()
need("N4-no-new-tmp-folders" in reg, "regress.sh compares /tmp/kladde-* before and after")
print(f"check-tmp33: {len(problems)} problems")
sys.exit(1 if problems else 0)
