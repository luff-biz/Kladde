#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde M (N6), O (#10): every place that writes, renames or deletes a
file goes through the central check. Run from app/.

A function outside the tests and checks that writes – atomic_write*, fs::write,
fs::copy, File::create, create_dir_all, OpenOptions with write/create/append,
fs::rename, remove_file, remove_dir_all, trash, replace_contents – must ask
`config_writes_blocked()` or `fs_writes_blocked()` itself, or carry ONE typed
exception that this check verifies (no free text any more):

  // write-check(caller: f, g): <why>    every listed function exists, calls this
                                         one and is itself checked (central check
                                         or a valid exception – transitively)
  // write-check(guard: f): <why>        this function calls f, and f asks the
                                         central check
  // write-check(cache): <why>           it writes below user_cache_dir (itself or
                                         through a function it calls)
  // write-check(settings): <why>        it asks settings_writes_blocked_in() or
                                         instance::is_further() itself
  // write-check(own-process): <why>     the files of this process only (its PID or
                                         its lock) – instance.rs and rescue.rs
  // write-check(leftovers): <why>       files of processes that are gone (it asks
                                         whether the PID still runs or the lock is
                                         free) – instance.rs, rescue.rs, replacefiles.rs
  // write-check(routine): <why>         a shared write routine (textio.rs,
                                         workspace.rs); EVERY call of it outside the
                                         tests is in a checked function
  // write-check(runtime): <why>         the MCP socket and its private folder in the
                                         runtime folder (mcp.rs, mcp_bridge.rs)
  // write-check(cli): <why>             what the command line asked for (main.rs)
  // write-check(debug): <why>           the picture mode of debug builds (main.rs)
  // write-check(empty-dir): <why>       only create_dir_all, nothing else

The switches of -fullReadOnly/-fullReadOnlySavingForbidden and of further
instances must be process-wide (writes also happen in worker threads)."""
import glob
import re
import sys

WRITE = re.compile(
    r"atomic_write_config\(|atomic_write_private\(|atomic_write\(|std::fs::write\(|fs::copy\(|File::create\(|replace_contents|create_dir_all\("
    r"|\.write\(true\)|\.create\(true\)|\.create_new\(true\)|\.append\(true\)|fs::rename\(|remove_file\(|remove_dir_all\(|\.trash\(|\.trash_future\(|DirBuilder::new\(\)|\.replace_future\(|\.replace\(None"
)
CENTRAL = ("config_writes_blocked()", "fs_writes_blocked()")
FN = re.compile(r"(?m)^\s*(?:pub(?:\([a-z:]+\))? )?(?:async )?fn ([a-z_0-9]+)[^{;]*\{")
EXC = re.compile(r"write-check\(([a-z-]+)(?::\s*([a-z_0-9, ]+))?\):\s*\S")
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
            j = s.find("\n", i)
            i = j if j >= 0 else n
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        i += 1
    return i


funcs = []  # (file, name, own body, line)
for p in sorted(glob.glob("src/*.rs")):
    if p.startswith(("src/checks", "src/audit")) or p in ("src/testdir.rs",):
        continue
    s = open(p, encoding="utf-8").read()
    s = s.split("\n#[cfg(test)]\nmod tests")[0]
    for m in FN.finditer(s):
        a = m.end()
        b = body_end(s, a)
        own = re.sub(r"(?s)\n(\s*)fn [a-z_0-9]+[^{;]*\{.*?\n\1\}", "", s[a:b])
        funcs.append((p, m.group(1), own, s.count("\n", 0, m.start()) + 1))


def code(body):
    """The body without its comments (a comment naming a check is no check)."""
    return re.sub(r"//[^\n]*", "", body)
by_name = {}
for f in funcs:
    by_name.setdefault(f[1], []).append(f)


def calls(body, name):
    return re.search(r"\b" + re.escape(name) + r"\s*\(", code(body)) is not None


def central(body):
    return any(c in code(body) for c in CENTRAL)


def exception(body):
    m = EXC.search(body)
    return (m.group(1), [x.strip() for x in (m.group(2) or "").split(",") if x.strip()]) if m else None


ok_cache = {}


def checked(f, seen=()):
    """(ok, why) for a function: central check or a valid typed exception."""
    p, name, body, _ = f
    if central(body):
        return True, "central"
    exc = exception(body)
    if "write-check:" in body or ("write-check(" in body and not exc):
        return False, "free-text or malformed write-check (use write-check(<kind>): …)"
    if not exc:
        return False, "no central check and no exception"
    kind, args = exc
    if kind == "caller":
        if not args:
            return False, "caller: no function named"
        for c in args:
            cs = by_name.get(c, [])
            if not cs:
                return False, f"caller: {c} does not exist"
            if not any(calls(x[2], name) for x in cs):
                return False, f"caller: {c} does not call {name}"
            if (c, name) in seen or not any(checked(x, seen + ((c, name),))[0] for x in cs):
                return False, f"caller: {c} is not checked"
        return True, "caller"
    if kind == "guard":
        for g in args:
            gs = by_name.get(g, [])
            if not calls(body, g) or not any(central(x[2]) for x in gs):
                return False, f"guard: {g} is not called here or asks no central check"
        return bool(args), "guard"
    if kind == "cache":
        if "user_cache_dir" in body:
            return True, "cache"
        called = [n for n in by_name if calls(body, n)]
        return any("user_cache_dir" in x[2] for n in called for x in by_name[n]), "cache (through a called function)"
    if kind == "settings":
        return "settings_writes_blocked" in code(body) or "is_further()" in code(body), "settings"
    if kind == "own-process":
        return p in ("src/instance.rs", "src/rescue.rs") and ("process::id()" in body or "lock" in body or "STATE" in body or "me" in body), "own-process"
    if kind == "leftovers":
        return p in ("src/instance.rs", "src/rescue.rs", "src/replacefiles.rs") and any(x in code(body) for x in ("pid_alive", "alive", "free", "lock", "orphan")), "leftovers"
    if kind == "routine":
        if p not in ("src/textio.rs", "src/workspace.rs"):
            return False, "routine: only in textio.rs or workspace.rs"
        bad = []
        for q in funcs:
            if q[1] != name and calls(q[2], name):
                ok, _ = checked(q, seen + ((name, q[1]),)) if (name, q[1]) not in seen else (True, "")
                if not ok and not calls(q[2], name + "_"):
                    bad.append(f"{q[0]}:{q[3]} fn {q[1]}")
        if bad:
            return False, f"routine: unchecked callers {bad[:4]}"
        return True, "routine"
    if kind == "runtime":
        return any(x in code(body).lower() for x in ("runtime", "sock", "self.path")) and p in ("src/mcp.rs", "src/mcp_bridge.rs"), "runtime"
    if kind == "cli":
        return p == "src/main.rs", "cli"
    if kind == "debug":
        return p == "src/main.rs" and ("KLADDE_ISOLATED" in body or "dev_env(" in body or "debug_assertions" in body or "screenshot" in body), "debug"
    if kind == "empty-dir":
        others = [m.group(0) for m in WRITE.finditer(body) if m.group(0) != "create_dir_all("]
        return not others, f"empty-dir (other writes: {others[:3]})"
    return False, f"unknown kind {kind}"


n = 0
for f in funcs:
    p, name, body, line = f
    if not WRITE.search(body):
        continue
    n += 1
    ok, why = checked(f)
    if not ok:
        problems.append(f"{p}:{line} fn {name}: {why}")
        print(f"  FAIL {p}:{line} fn {name}: {why}")
# no free text anywhere
free = [f"{p}:{i}" for p in glob.glob("src/*.rs") for i, l in enumerate(open(p, encoding="utf-8"), 1) if "write-check:" in l]
if free:
    problems.append(f"free-text write-check: {free}")
    print(f"  FAIL free-text exceptions left: {free}")
# issue #32: the person's files go through ONE write path, textio::write_user_file
# (owner and group of another user's file, hard links, a full disk – #11, #24).
# Any function outside textio.rs that writes a file directly – the low routines
# atomic_write*/write_in_place*, fs::write, File::create, OpenOptions with
# write/create/append, GIO's replace – must say why that is not a file of the
# person, with ONE typed marker:
#   // write-path(own): <why>      Kladde++'s own files (settings, caches, backups,
#                                  styles, locks, temporary files)
#   // write-path(remote): <why>   a target without a local path (GIO), next to a
#                                  local one that goes through write_user_file
#                                  (or its wrapper save_bytes)
#   // write-path(new): <why>      a new file the person named, made with
#                                  create_new only (nothing existing is written)
# and the known writers of the person's files must call write_user_file.
LOW = re.compile(
    r"\batomic_write\(|\batomic_write_if\(|\batomic_write_if_nofollow\(|\batomic_write_nofollow\(|\batomic_write_stream\("
    r"|\bwrite_in_place\(|\bwrite_in_place_from\(|std::fs::write\(|File::create\(|\.write\(true\)|\.create\(true\)"
    r"|\.create_new\(true\)|\.append\(true\)|replace_contents|\.replace_future\(|\.replace\(None"
)
MARK = re.compile(r"write-path\((own|remote|new)\):\s*\S")
direct = 0
for p, name, body, line in funcs:
    if p == "src/textio.rs" or not LOW.search(code(body)):
        continue
    direct += 1
    m = MARK.search(body)
    if not m:
        problems.append(f"{p}:{line} fn {name}: writes directly, outside textio::write_user_file")
        print(f"  FAIL {p}:{line} fn {name}: writes a file directly – the person's files go through textio::write_user_file; Kladde++'s own: // write-path(own): <why>")
    elif m.group(1) == "new" and sorted(set(x.group(0) for x in LOW.finditer(code(body)))) not in ([".create_new(true)"], [".create_new(true)", ".write(true)"]):
        problems.append(f"{p}:{line} fn {name}: write-path(new) writes more than a new file")
        print(f"  FAIL {p}:{line} fn {name}: write-path(new) but it writes more than create_new")
    elif m.group(1) == "remote" and not (calls(body, "write_user_file") or calls(body, "save_bytes")):
        problems.append(f"{p}:{line} fn {name}: write-path(remote) without write_user_file for local targets")
        print(f"  FAIL {p}:{line} fn {name}: write-path(remote) but local targets don't go through write_user_file")
for p, name in [("src/textio.rs", "save_bytes"), ("src/textio.rs", "atomic_write_config"), ("src/replacefiles.rs", "write_file"), ("src/export.rs", "write_export")]:
    fs_ = [f for f in by_name.get(name, []) if f[0] == p]
    if not fs_ or not any(calls(f[2], "write_user_file") for f in fs_):
        problems.append(f"{p} fn {name} does not use write_user_file")
        print(f"  FAIL {p} fn {name}: a writer of the person's files that does not use textio::write_user_file")
print(f"check-writes33: issue #32 – {direct} functions write directly outside textio.rs")
fio = open("src/fileio.rs", encoding="utf-8").read()
doc = open("src/document.rs", encoding="utf-8").read()
inst = open("src/instance.rs", encoding="utf-8").read()
for name, text, var in [("fileio SAVING_FORBIDDEN", fio, "SAVING_FORBIDDEN"), ("document FULL_READONLY", doc, "FULL_READONLY"), ("instance FURTHER", inst, "FURTHER")]:
    if not re.search(rf"static {var}: std::sync::atomic::AtomicBool|static {var}: AtomicBool", text):
        problems.append(f"{name} is not process-wide")
        print(f"  FAIL {name} is not process-wide (worker threads would see 'allowed')")
print(f"check-writes33: {n} functions write, {len(problems)} problems")
sys.exit(1 if problems else 0)
