#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde S: one ROUND39 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r39.sh <part> [binary] [log-prefix]
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND39}
export KLADDE_TEST_NO_LAUNCH=1
log=".tmp/${pre}_$part.log"
( env KLADDE_SCREENSHOT_ROUND39="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 "${RUN_R39_TIMEOUT:-400}" tools/isolated.sh "$gui" --screenshot ".tmp/${pre}_$part.png" 2>&1 | head -c 20M > "$log" ) &
job=$!
MEMGUARD_MB=${MEMGUARD_MB:-1500} sh tools/memguard.sh $job ".tmp/${pre}_$part.mem"
wait $job
grep -a "kladde-r39: \|CRITICAL\|panicked" "$log" | grep -v "kladde-r39: part\|kladde-r39: done" | cut -c1-300
