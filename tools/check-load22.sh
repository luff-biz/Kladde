#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 27 (audit of Paket G, item 11): the timing check
# "4-next-change-does-not-block" of ROUND22 must also pass while the computer
# is busy. Runs ROUND22 (isolated, with the memory guard) while one busy loop
# per processor runs (each ends by itself after at most 300 s; all are stopped
# at the end). Run on the host from app/ after `cargo build`.
cd "$(dirname "$0")/.."
n=$(nproc)
pids=""
i=0
while [ "$i" -lt "$n" ]; do
    timeout -k5 300 sh -c 'while :; do :; done' &
    pids="$pids $!"
    i=$((i + 1))
done
( env KLADDE_SCREENSHOT_ROUND22=1 KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 300 tools/isolated.sh target/debug/kladde-gtk --screenshot .tmp/r_LOAD22.png 2>&1 | head -c 20M > .tmp/r_LOAD22.log ) &
job=$!
sh tools/memguard.sh $job .tmp/r_LOAD22.mem
wait $job
for p in $pids; do kill "$p" 2>/dev/null; done
wait 2>/dev/null
line=$(grep -a "4-next-change-does-not-block" .tmp/r_LOAD22.log | head -1)
echo "  $line"
case "$line" in
    *PASS*) echo "check-load22: PASS" ;;
    *) echo "check-load22: FAIL" ;;
esac
