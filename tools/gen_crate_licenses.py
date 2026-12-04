#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde N (5): the licences of the Rust crates that are compiled into
Kladde++ on Linux. Run from app/ (on the host: reads the local cargo registry,
~/.cargo/registry/src – nothing is downloaded).

  python3 tools/gen_crate_licenses.py          writes THIRD-PARTY-LICENSES.md (every crate
                                               with version, licence, authors, repository and
                                               the full text of its licence files) and the
                                               crate table of THIRD-PARTY.md
  python3 tools/gen_crate_licenses.py --check  both up to date?

Which crates: the dependency graph of Cargo.lock from Kladde++ itself, where a
dependency that a crate's Cargo.toml lists only for other targets (cfg(windows),
target_os = "redox", wasm, …) is left out – the same set as
`cargo metadata --filter-platform x86_64-unknown-linux-gnu`, without running cargo."""
import glob
import os
import re
import sys
import tomllib

TARGET = {"unix": True, "windows": False, "target_os": "linux", "target_family": "unix", "target_arch": "x86_64",
          "target_env": "gnu", "target_vendor": "unknown", "target_pointer_width": "64", "target_endian": "little",
          "target_has_atomic": None, "panic": "unwind", "debug_assertions": True, "test": False, "miri": False,
          "doc": False, "docsrs": False, "feature": None}


def cfg_true(expr):
    """A cfg(...) expression for x86_64-unknown-linux-gnu (unknown keys: false)."""
    e = expr.strip()
    m = re.fullmatch(r"(all|any|not)\((.*)\)", e, re.S)
    if m:
        parts, depth, cur = [], 0, ""
        for ch in m.group(2):
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            if ch == "," and depth == 0:
                parts.append(cur)
                cur = ""
            else:
                cur += ch
        if cur.strip():
            parts.append(cur)
        vals = [cfg_true(p) for p in parts]
        return all(vals) if m.group(1) == "all" else any(vals) if m.group(1) == "any" else not vals[0]
    m = re.fullmatch(r'(\w+)\s*=\s*"([^"]*)"', e)
    if m:
        k, v = m.groups()
        if k == "target_has_atomic":
            return v in ("8", "16", "32", "64", "ptr")
        return TARGET.get(k) == v
    return TARGET.get(e) is True


def target_ok(t):
    t = t.strip()
    if t.startswith("cfg("):
        return cfg_true(t[4:-1])
    return t == "x86_64-unknown-linux-gnu"


def registry_dir(name, ver):
    for r in glob.glob(os.path.expanduser("~/.cargo/registry/src/*")):
        p = os.path.join(r, f"{name}-{ver}")
        if os.path.isdir(p):
            return p
    return None


def main():
    check = "--check" in sys.argv
    lock = tomllib.load(open("Cargo.lock", "rb"))
    pkgs = {}
    for p in lock["package"]:
        pkgs.setdefault(p["name"], []).append(p)

    def resolve(dep):
        # "name" or "name version" or "name version (source)"
        parts = dep.split(" ")
        cands = pkgs.get(parts[0], [])
        if len(parts) > 1:
            cands = [c for c in cands if c["version"] == parts[1]]
        return cands[0] if cands else None

    me = tomllib.load(open("Cargo.toml", "rb"))["package"]["name"]
    root = pkgs[me][0]
    seen, todo, missing = {}, [root], []
    while todo:
        p = todo.pop()
        key = (p["name"], p["version"])
        if key in seen:
            continue
        seen[key] = p
        if p.get("source") is None:
            manifest = tomllib.load(open("Cargo.toml", "rb"))
        else:
            d = registry_dir(p["name"], p["version"])
            if d is None:
                missing.append(f"{p['name']} {p['version']}")
                continue
            manifest = tomllib.load(open(os.path.join(d, "Cargo.toml"), "rb"))
        # the names a dependency has on Linux (renamed dependencies: package = "…")
        linux, other = set(), set()
        def names(table):
            out = set()
            for k, v in (table or {}).items():
                out.add(v.get("package", k) if isinstance(v, dict) else k)
            return out
        linux |= names(manifest.get("dependencies")) | names(manifest.get("build-dependencies"))
        for t, tab in (manifest.get("target") or {}).items():
            n = names(tab.get("dependencies")) | names(tab.get("build-dependencies"))
            (linux if target_ok(t) else other).update(n)
        for dep in p.get("dependencies", []):
            q = resolve(dep)
            if q is None:
                continue
            if q["name"] in linux:
                todo.append(q)
    crates = sorted((v for k, v in seen.items() if v.get("source")), key=lambda p: (p["name"], p["version"]))
    # (an optional dependency whose feature nobody turns on is in Cargo.lock but never
    # built: the crates of the last build in the build folder decide, when there is one)
    cache = os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache")
    tdir = os.environ.get("CARGO_TARGET_DIR") or os.path.join(cache, "kladde-target")
    built = set()
    for prof in ("release", "debug"):
        for sub in ("build", ".fingerprint"):
            for e in glob.glob(os.path.join(tdir, prof, sub, "*")):
                built.add(re.sub(r"-[0-9a-f]{16}$", "", os.path.basename(e)))
    if built:
        not_built = [f"{c['name']} {c['version']}" for c in crates if c["name"] not in built]
        crates = [c for c in crates if c["name"] in built]
    else:
        not_built = []
    rows = {}
    full = ["# Licences of the Rust crates in Kladde++", "",
            "Generated by `tools/gen_crate_licenses.py` from `Cargo.lock` and the crates' own files",
            "(the crates compiled into Kladde++ for x86_64 Linux, as the last build in the build folder shows). Every crate is used unchanged from",
            "crates.io. The texts below are the licence and notice files the crates ship.", ""]
    texts = {}
    for p in crates:
        d = registry_dir(p["name"], p["version"])
        m = tomllib.load(open(os.path.join(d, "Cargo.toml"), "rb")).get("package", {})
        lic = m.get("license") or ("see licence file" if m.get("license-file") else "?")
        rows.setdefault(lic, []).append(f"{p['name']} {p['version']}")
        files = sorted(f for f in os.listdir(d) if re.match(r"(?i)(licen[cs]e|copying|notice|copyright|unlicense)", f) and os.path.isfile(os.path.join(d, f)))
        authors = ", ".join(m.get("authors", [])) if isinstance(m.get("authors"), list) else ""
        full.append(f"## {p['name']} {p['version']}")
        full.append("")
        full.append(f"- licence: {lic}")
        if authors:
            full.append(f"- authors: {authors}")
        if isinstance(m.get("repository"), str):
            full.append(f"- source: {m['repository']}")
        full.append("")
        if not files:
            full.append("(The crate ships no licence file; its licence is the SPDX expression above – the standard texts of these licences are at the end of this file.)")
            full.append("")
        for f in files:
            t = open(os.path.join(d, f), encoding="utf-8", errors="replace").read().strip()
            key = t
            if key in texts:
                full.append(f"`{f}`: the same text as {texts[key]}.")
                full.append("")
                continue
            texts[key] = f"`{f}` of {p['name']} {p['version']}"
            full.append(f"`{f}`:")
            full.append("")
            full.append("```text")
            full.append(t.replace("```", "'''"))
            full.append("```")
            full.append("")
    out = "\n".join(full).rstrip() + "\n"
    table = ["| licence | crates | names |", "|---|---|---|"]
    for lic, names in sorted(rows.items(), key=lambda x: (-len(x[1]), x[0])):
        table.append(f"| {lic} | {len(names)} | {', '.join(names)} |")
    table = "\n".join(table)
    tp = open("THIRD-PARTY.md", encoding="utf-8").read()
    a, b = "<!-- crates:begin -->", "<!-- crates:end -->"
    if a not in tp:
        i = tp.index("| licence | crates | names |")
        j = tp.index("\n\n", i)
        tp = tp[:i] + a + "\n" + tp[i:j] + "\n" + b + tp[j:]
    new_tp = tp[: tp.index(a) + len(a)] + "\n" + table + "\n" + tp[tp.index(b):]
    total = len(crates)
    note = f"Linux build: {total} crates (crates only built for other targets – Windows, Redox, wasm – are not part of the program and not listed). The full licence texts are in [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) (installed with the Flatpak in /app/share/licenses/app.kladde.Kladde/)."
    new_tp = re.sub(r"(?m)^Linux build: \d+ crates.*\n\n+", "", new_tp)
    new_tp = new_tp.replace(a, note + "\n\n" + a, 1)
    if check:
        old = open("THIRD-PARTY-LICENSES.md", encoding="utf-8").read() if os.path.exists("THIRD-PARTY-LICENSES.md") else ""
        ok = old == out and new_tp == open("THIRD-PARTY.md", encoding="utf-8").read() and not missing
        print(f"gen_crate_licenses: {total} crates for Linux, {'up to date' if ok else 'OUT OF DATE'}{' – missing in the registry: ' + str(missing) if missing else ''}")
        sys.exit(0 if ok else 1)
    open("THIRD-PARTY-LICENSES.md", "w", encoding="utf-8").write(out)
    open("THIRD-PARTY.md", "w", encoding="utf-8").write(new_tp)
    print(f"gen_crate_licenses: {total} crates for Linux, {len(texts)} different licence texts; missing: {missing}; in Cargo.lock but not built: {not_built}")


main()
