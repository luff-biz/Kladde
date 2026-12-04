#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 19 (0a): memory of one big document, measured in fresh editors.
# Run INSIDE tools/isolated.sh: tools/isolated.sh sh tools/check-mem19.sh
# A guard stops an editor above 1.5 GB at once (other programs need memory too).
set -u
GUI="$PWD/target/debug/kladde-gtk"
work="$KLADDE_ISOLATED/mem19"
mkdir -p "$work"
printf 'klein\n' > "$work/klein.txt"
line="0123456789 abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ"
# 60 MB of text
awk -v l="$line" 'BEGIN { n = int(60 * 1024 * 1024 / (length(l) + 1)); for (i = 0; i < n; i++) print l }' > "$work/gross.txt"
LIMIT_KB=1572864
measure() { # file, seconds → max RSS in MB
    "$GUI" -multiInst "$1" > "$work/log" 2>&1 &
    pid=$!
    max=0; n=0
    while [ $n -lt $(($2 * 5)) ]; do
        rss=$(awk '/^VmRSS/ {print $2}' "/proc/$pid/status" 2>/dev/null || echo 0)
        [ "${rss:-0}" -gt "$max" ] && max=$rss
        if [ "${rss:-0}" -gt $LIMIT_KB ]; then kill -KILL "$pid" 2>/dev/null; echo "GUARD"; break; fi
        n=$((n + 1)); sleep 0.2
    done
    last=$(awk '/^VmRSS/ {print $2}' "/proc/$pid/status" 2>/dev/null || echo 0)
    kill -TERM "$pid" 2>/dev/null
    i=0; while kill -0 "$pid" 2>/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
    kill -KILL "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
    echo "$((max / 1024)) $((last / 1024))"
}
base=$(measure "$work/klein.txt" 6)
big=$(measure "$work/gross.txt" 12)
echo "check-mem19: small file: peak/after ${base% *}/${base#* } MB"
echo "check-mem19: 60 MB file: peak/after ${big% *}/${big#* } MB"
b=${base#* }; g=${big#* }
extra=$((g - b))
echo "check-mem19: measure +${extra} MB for 60 MB of text"
if [ "$extra" -lt 400 ] && ! echo "$big" | grep -q GUARD; then
    echo "check-mem19: memory-per-document PASS"
else
    echo "check-mem19: memory-per-document FAIL"; exit 1
fi
echo "check-mem19: left=$(sh tools/own-count.sh)"
