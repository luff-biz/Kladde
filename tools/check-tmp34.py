#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde N (Teil 0, 0b): builds, tests and checks write nothing into the
project (it may lie in a synced folder) and clean up also after a hard stop.
Run from app/.

  - .cargo/config.toml sets no TMPDIR or build folder inside the project; tools/cargo.sh
    derives CARGO_TARGET_DIR and TMPDIR from $XDG_CACHE_HOME (default ~/.cache)
  - the unit tests' folder (src/testdir.rs) is derived the same way, carries the PID,
    sweeps folders of processes that are gone, and the 25 000-file tree of audit22 is
    deleted by a guard right after its test
  - tools/isolated.sh puts its runs into the cache folder (kladde-iso-<PID>.*) and sweeps
    the folders of dead runs; no check script makes its folders in the project, and every
    folder made with mktemp -d goes in a trap on EXIT
  - tools/regress.sh exports TMPDIR, traps INT/TERM, runs `cargo test` of every target
    (no --bin), and compares the kladde-* entries of TMPDIR, /tmp, /var/tmp and the
    project before and after
  - the launcher binary has the test folder module (`cargo test` of all targets builds)
  - the Flatpak is built with its state and build folders in the cache (tools/flatpak-install.sh)"""
import glob
import re
import sys

problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


def read(p):
    try:
        return open(p, encoding="utf-8").read()
    except OSError:
        return ""


cfg = read(".cargo/config.toml")
need(not re.search(r"(?m)^\s*TMPDIR\s*=", cfg) and "target-dir" not in cfg, ".cargo/config.toml: no TMPDIR and no build folder in the project")
cs = read("tools/cargo.sh")
need("XDG_CACHE_HOME" in cs and "kladde-target" in cs and "kladde-tmp" in cs and "CARGO_TARGET_DIR" in cs and "TMPDIR" in cs, "tools/cargo.sh: build and temporary folders from $XDG_CACHE_HOME")
td = read("src/testdir.rs")
need("XDG_CACHE_HOME" in td and "fn sweep" in td and "kladde-tests-{}" in td and "struct Gone" in td and "temp_dir()" not in td.split("#[test]")[0], "src/testdir.rs: cache folder, PID in the name, sweep of dead ones, Gone guard")
a22 = read("src/audit22.rs")
need(re.search(r'let d = tmp\("pc"\);\s*\n(?:\s*//[^\n]*\n)*\s*let _gone = crate::testdir::Gone\(', a22) is not None, "audit22: the 25 000-file tree has a Gone guard")
need("mod testdir;" in read("src/launcher.rs"), "launcher binary has the test folder module (cargo test of all targets)")
iso = read("tools/isolated.sh")
need('ktmp="$cache/kladde-tmp"' in iso and "kladde-iso-$$" in iso and "XDG_CACHE_HOME" in iso and 'kill -0 "$p" 2>/dev/null || rm -rf "$d"' in iso and '$here/.tmp}' not in iso, "isolated.sh: runs in the cache folder with the PID, dead runs swept")
bad, notrap = [], []
for p in sorted(glob.glob("tools/*.sh")):
    s = read(p)
    if re.search(r'mktemp -d "\$(?:PWD|here)/\.tmp|\$here/\.tmp/lang|"\$PWD/\.tmp/[a-z0-9]+\.XXXX', s):
        bad.append(p)
    if re.search(r"\w+=\$\(mktemp -d", s) and p != "tools/isolated.sh" and not re.search(r"trap '[^']*rm -rf[^']*' EXIT|trap \"[^\"]*rm -rf[^\"]*\" EXIT", s):
        notrap.append(p)
need(not bad, f"no check script makes its folders in the project {bad}")
need(not notrap, f"every mktemp -d folder of a script goes on EXIT {notrap}")
reg = read("tools/regress.sh")
need("--bin" not in reg and "tools/cargo.sh test" in reg, "regress.sh: cargo test of every target (no --bin)")
need("export TMPDIR=\"$cache/kladde-tmp\"" in reg and "trap stopped INT TERM HUP" in reg and "leftover_list" in reg and "/var/tmp/kladde-" in reg and "find . -maxdepth 2 -name 'kladde-*'" in reg, "regress.sh: TMPDIR in the cache, traps, leftovers in TMPDIR, /tmp, /var/tmp and the project")
fi = read("tools/flatpak-install.sh")
need("--state-dir=" in fi and "XDG_CACHE_HOME" in fi, "Flatpak build folders in the cache (tools/flatpak-install.sh)")
rd = read("README.md") + read("README.de.md")
need("tools/cargo.sh" in rd and "tools/flatpak-install.sh" in rd and "kladde-target" in rd, "README: the build section names tools/cargo.sh, the cache folders and tools/flatpak-install.sh")
print(f"check-tmp34: {len(problems)} problems")
sys.exit(1 if problems else 0)
