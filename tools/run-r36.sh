#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde O: one ROUND36 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r36.sh <part> [binary] [log-prefix]
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND36}
export KLADDE_TEST_NO_LAUNCH=1
( env KLADDE_SCREENSHOT_ROUND36="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 400 tools/isolated.sh "$gui" --screenshot ".tmp/${pre}_$part.png" 2>&1 | head -c 20M > ".tmp/${pre}_$part.log" ) &
job=$!
sh tools/memguard.sh $job ".tmp/${pre}_$part.mem"
wait $job
grep -a "kladde-r36: \|CRITICAL\|panicked" ".tmp/${pre}_$part.log" | grep -v "kladde-r36: part\|kladde-r36: done" | cut -c1-260
