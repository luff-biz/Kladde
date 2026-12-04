#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde R: one ROUND38 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r38.sh <part> [binary] [log-prefix]
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND38}
export KLADDE_TEST_NO_LAUNCH=1
log=".tmp/${pre}_$part.log"
( env KLADDE_SCREENSHOT_ROUND38="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 400 tools/isolated.sh "$gui" --screenshot ".tmp/${pre}_$part.png" 2>&1 | head -c 20M > "$log" ) &
job=$!
sh tools/memguard.sh $job ".tmp/${pre}_$part.mem"
wait $job
grep -a "kladde-r38: \|CRITICAL\|panicked" "$log" | grep -v "kladde-r38: part\|kladde-r38: done" | cut -c1-300
