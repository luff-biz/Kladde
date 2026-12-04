#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 17, point 6: the test environment itself. Run on the host from app/:
#   timeout --foreground -k5 300 sh tools/check-tools17.sh
# 1. tools/isolated.sh listens on unix:path= with a short socket path
# 2. no check uses fixed, global "sleep 30x / 9xx" process patterns any more
# 3. two runs of the process check of round 15 in parallel don't disturb each other
set -u
cd "$(dirname "$0")/.."
fail=0
mkdir -p .tmp

# 1
info=$(tools/isolated.sh sh -c 'grep -o "<listen>[^<]*" "$KLADDE_ISOLATED/bus.conf"; echo "$DBUS_SESSION_BUS_ADDRESS"' 2>/dev/null)
listen=$(echo "$info" | head -1)
sock=$(echo "$info" | tail -1 | sed -n 's/^unix:path=\([^,]*\).*/\1/p')
case "$listen" in
    "<listen>unix:path="*)
        if [ -n "$sock" ] && [ ${#sock} -lt 100 ]; then
            echo "check-tools17: 1-bus-unix-path PASS $listen (${#sock} characters)"
        else
            echo "check-tools17: 1-bus-unix-path FAIL socket '$sock'"; fail=1
        fi ;;
    *) echo "check-tools17: 1-bus-unix-path FAIL $listen"; fail=1 ;;
esac

# 2
fixed=$(grep -nE 'sleep (30[0-9]|9[0-9][0-9](\.[0-9]+)?)([^0-9.{]|$)' src/*.rs tools/*.sh 2>/dev/null | grep -v '^tools/leftovers.sh' | grep -v '^tools/check-tools17.sh')
if [ -z "$fixed" ]; then
    echo "check-tools17: 2-no-global-sleep-patterns PASS"
else
    echo "check-tools17: 2-no-global-sleep-patterns FAIL"; echo "$fixed" | head -10 | sed 's/^/    /'; fail=1
fi

# 3
timeout --foreground -k5 200 tools/isolated.sh sh tools/check-run15.sh > .tmp/r17_par_a.log 2>&1 &
a=$!
timeout --foreground -k5 200 tools/isolated.sh sh tools/check-run15.sh > .tmp/r17_par_b.log 2>&1 &
b=$!
wait $a; ra=$?
wait $b; rb=$?
if [ $ra = 0 ] && [ $rb = 0 ]; then
    echo "check-tools17: 3-parallel-runs-independent PASS"
else
    echo "check-tools17: 3-parallel-runs-independent FAIL (a=$ra b=$rb)"
    grep -h "FAIL" .tmp/r17_par_a.log .tmp/r17_par_b.log | sed 's/^/    /'
    fail=1
fi
exit $fail
