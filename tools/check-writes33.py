#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde M (N6): every place that writes a file goes through the central
check. Run from app/.

Every function outside the tests and checks that writes (atomic_write*, fs::write,
fs::copy, File::create, create_dir_all, replace_contents) must ask
`config_writes_blocked()` (Kladde++'s own configuration: never in a further
instance or a run that writes nothing) or `fs_writes_blocked()` (the person's
files: never in a run that writes nothing) – or say in a comment
`write-check: <who checks it / why it may>` inside the function. The two
switches must be process-wide (not thread-local): writes also happen in worker
threads. Prints every function that writes and FAIL for the ones without."""
import glob
import re
import sys

WRITE = re.compile(r"atomic_write_config\(|atomic_write_private\(|atomic_write\(|std::fs::write\(|fs::copy\(|File::create\(|replace_contents|create_dir_all\(")
FN = re.compile(r"(?m)^\s*(?:pub(?:\([a-z:]+\))? )?(?:async )?fn ([a-z_0-9]+)[^{;]*\{")
problems = []


def body_end(s, i):
    """The index after the brace that closes the one at s[i-1] (strings and chars skipped roughly)."""
    depth = 1
    n = len(s)
    while i < n and depth:
        c = s[i]
        if c == '"':
            i += 1
            while i < n and s[i] != '"':
                i += 2 if s[i] == "\\" else 1
        elif c == "'" and i + 2 < n and (s[i + 2] == "'" or s[i + 1] == "\\"):
            i = s.index("'", i + 2) if s[i + 1] != "\\" else s.index("'", i + 3)
        elif s.startswith("//", i):
            i = s.find("\n", i)
            if i < 0:
                break
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        i += 1
    return i


checked = 0
for p in sorted(glob.glob("src/*.rs")):
    if p.startswith(("src/checks", "src/audit")) or p in ("src/testdir.rs",):
        continue
    s = open(p, encoding="utf-8").read()
    s = s.split("\n#[cfg(test)]\nmod tests")[0]
    for m in FN.finditer(s):
        a = m.end()
        b = body_end(s, a)
        body = s[a:b]
        # (only the function's own lines: an inner fn is checked on its own)
        own = re.sub(r"(?s)\n(\s*)fn [a-z_0-9]+[^{;]*\{.*?\n\1\}", "", body)
        if not WRITE.search(own):
            continue
        checked += 1
        ok = "config_writes_blocked()" in own or "fs_writes_blocked()" in own or "write-check:" in own
        line = s.count("\n", 0, m.start()) + 1
        if not ok:
            problems.append(f"{p}:{line} fn {m.group(1)}")
for x in problems:
    print("  FAIL writes without the central check: " + x)
# the switches are process-wide
fio = open("src/fileio.rs", encoding="utf-8").read()
doc = open("src/document.rs", encoding="utf-8").read()
inst = open("src/instance.rs", encoding="utf-8").read()
for name, text, var in [("fileio SAVING_FORBIDDEN", fio, "SAVING_FORBIDDEN"), ("document FULL_READONLY", doc, "FULL_READONLY"), ("instance FURTHER", inst, "FURTHER")]:
    if not re.search(rf"static {var}: std::sync::atomic::AtomicBool|static {var}: AtomicBool", text):
        problems.append(f"{name} is not process-wide")
        print(f"  FAIL {name} is not process-wide (worker threads would see 'allowed')")
print(f"check-writes33: {checked} functions write, {len(problems)} problems")
sys.exit(1 if problems else 0)
