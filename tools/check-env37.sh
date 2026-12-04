#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #18: the unit tests don't depend on where the cache folder lies. Runs
# the tests that did (testdir, the terminal choice of runner) with
# XDG_CACHE_HOME (1) below /tmp and (2), (3) with ".." in the path (issue #38: also
# without a hidden folder in it). The build stays
# in the normal cache folder (CARGO_TARGET_DIR); the temporary folders are
# removed at the end – also when the run is stopped.
# Usage (host, from app/ or a project root): sh tools/check-env37.sh [project root]
set -u
root=$(cd "${1:-.}" && pwd) || exit 1
cache=${XDG_CACHE_HOME:-$HOME/.cache}
target=${CARGO_TARGET_DIR:-$cache/kladde-target}
[ "$root" != "$(pwd)" ] && target="${BEFORE_TARGET:-$cache/kladde-before/P-target}"
t1=$(mktemp -d /tmp/kladde-env37-$$.XXXXXX) || exit 1
t2=$(mktemp -d "$cache/kladde-tmp/kladde-env37-$$.XXXXXX") || exit 1
trap 'rm -rf "$t1" "$t2"' EXIT INT TERM HUP
mkdir -p "$t2/a" "$t1/a"
ok=0; all=0
# (issue #38: "$t1/a/../cache" – ".." in a path without a hidden folder; and a path
# that starts with the project folder but leads out of it with ".." into $t2 – as in
# the audit, "app/../cache": the folders must compare as they really are)
via_project="$root/$(realpath --relative-to="$root" "$t2")/b"
for c in "$t1/cache" "$t2/a/../cache" "$t1/a/../cache" "$via_project"; do
    all=$((all + 1))
    out=$(cd "$root" && XDG_CACHE_HOME="$c" CARGO_TARGET_DIR="$target" timeout --foreground -k5 900 sh tools/cargo.sh test --bin kladde-gtk -- testdir:: runner::tests::terminal_choice 2>&1 | head -c 2M)
    if echo "$out" | grep -q "^test result: ok. [1-9]" && ! echo "$out" | grep -q "FAILED"; then
        ok=$((ok + 1)); echo "  ok   18-tests-pass-with-XDG_CACHE_HOME=$c"
    else
        echo "  FAIL 18-tests-pass-with-XDG_CACHE_HOME=$c"
        echo "$out" | grep -E "FAILED|panicked|left|right" | head -8 | sed 's/^/       /'
    fi
done
echo "check-env37: $ok/$all"
[ "$ok" -eq "$all" ]
