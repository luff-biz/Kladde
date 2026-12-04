#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde P: one ROUND37 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r37.sh <part> [binary] [log-prefix]
# The part "fulldisk" runs inside its own user and mount namespace with a 4 MB
# tmpfs as working folder (unshare -rm; nothing is mounted outside the run).
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND37}
export KLADDE_TEST_NO_LAUNCH=1
log=".tmp/${pre}_$part.log"
if [ "$part" = fulldisk ]; then
    cache=${XDG_CACHE_HOME:-$HOME/.cache}
    mnt=$(mktemp -d "$cache/kladde-tmp/kladde-full-$$.XXXXXX") || exit 1
    # (outside the namespace the mount point is an empty folder)
    trap 'rm -rf "$mnt"' EXIT INT TERM HUP
    ( unshare -rm sh -c 'mount -t tmpfs -o size=4m kladde-full "$1" && shift && exec env KLADDE_R37_DIR="$0" "$@"' "$mnt" "$mnt" \
        env KLADDE_SCREENSHOT_ROUND37="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 400 tools/isolated.sh "$gui" --screenshot ".tmp/${pre}_$part.png" 2>&1 | head -c 20M > "$log" ) &
else
    ( env KLADDE_SCREENSHOT_ROUND37="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 400 tools/isolated.sh "$gui" --screenshot ".tmp/${pre}_$part.png" 2>&1 | head -c 20M > "$log" ) &
fi
job=$!
sh tools/memguard.sh $job ".tmp/${pre}_$part.mem"
wait $job
grep -a "kladde-r37: \|CRITICAL\|panicked" "$log" | grep -v "kladde-r37: part\|kladde-r37: done" | cut -c1-300
