#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Stops editors of THIS project that a check left running (only those whose
# program file lies in this project – never other programs).
here=$(cd "$(dirname "$0")/.." && pwd)
# Korrekturrunde N (Teil 0): the programs are built in the cache folder (tools/cargo.sh)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
tdir=${CARGO_TARGET_DIR:-$cache/kladde-target}
for p in $(pgrep -x kladde-gtk); do
    case "$(readlink "/proc/$p/exe" 2>/dev/null)" in
        "$here"/* | "$tdir"/*) echo "stopping $p"; kill -TERM "$p" 2>/dev/null; sleep 1; kill -KILL "$p" 2>/dev/null ;;
    esac
done
