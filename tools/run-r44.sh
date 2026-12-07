#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde Z: one ROUND44 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r44.sh <part> [binary] [log-prefix]
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND44}
export KLADDE_TEST_NO_LAUNCH=1
log=".tmp/${pre}_$part.log"
# RUN_R44_DOTDOT=1 (issue #38): every XDG folder of the isolated run as "<folder>/x/.."
dotdot='mkdir -p "$XDG_DATA_HOME/x" "$XDG_CONFIG_HOME/x" "$XDG_CACHE_HOME/x" && XDG_DATA_HOME="$XDG_DATA_HOME/x/.." XDG_CONFIG_HOME="$XDG_CONFIG_HOME/x/.." XDG_CACHE_HOME="$XDG_CACHE_HOME/x/.." KLADDE_R39_DOTDOT_SET=1 exec "$0" "$@"'
if [ "${RUN_R44_DOTDOT:-}" = 1 ]; then
    set -- sh -c "$dotdot" "$gui" --screenshot ".tmp/${pre}_$part.png"
else
    set -- "$gui" --screenshot ".tmp/${pre}_$part.png"
fi
( env KLADDE_SCREENSHOT_ROUND44="$part" KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 "${RUN_R44_TIMEOUT:-400}" tools/isolated.sh "$@" 2>&1 | head -c 20M > "$log" ) &
job=$!
MEMGUARD_MB=${MEMGUARD_MB:-1500} sh tools/memguard.sh $job ".tmp/${pre}_$part.mem"
wait $job
grep -a "kladde-r44: \|CRITICAL\|panicked" "$log" | grep -v "kladde-r44: part\|kladde-r44: done" | cut -c1-300
