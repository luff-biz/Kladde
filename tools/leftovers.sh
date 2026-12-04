#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Prints how many Kladde editors of THIS project and how many "sleep" test
# processes of the checks (sleep 9xx / 30x) are still running. Other programs that
# happen to have "kladde-gtk" in their command line are not counted.
here=$(cd "$(dirname "$0")/.." && pwd)
# Korrekturrunde N (Teil 0): the programs are built in the cache folder (tools/cargo.sh)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
tdir=${CARGO_TARGET_DIR:-$cache/kladde-target}
k=0
for p in $(pgrep -x kladde-gtk); do
    case "$(readlink "/proc/$p/exe" 2>/dev/null)" in
        "$here"/* | "$tdir"/*) k=$((k + 1)) ;;
    esac
done
s=0
for p in $(pgrep -x sleep); do
    # (issue #18: a process may end meanwhile – no message about its /proc entry)
    case "$({ tr '\0' ' ' < "/proc/$p/cmdline"; } 2>/dev/null)" in
        "sleep 9"[0-9][0-9]*|"sleep 30"[0-9]*) s=$((s + 1)) ;;
    esac
done
echo "kladde=$k sleep=$s"
