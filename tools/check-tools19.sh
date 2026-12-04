#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 19, 0h: the test environment never falls back to the person's real
# display. Run on the host from app/:  timeout --foreground -k5 120 sh tools/check-tools19.sh
# 1. the runtime folder (Wayland and bus sockets) has a short path in /tmp
# 2. when the headless compositor can't start, isolated.sh STOPS with an error
#    (simulated with KLADDE_TEST_MUTTER=/nonexistent) – the command never runs
# 3. everything is removed afterwards
set -u
cd "$(dirname "$0")/.."
fail=0
rt=$(tools/isolated.sh sh -c 'echo "$XDG_RUNTIME_DIR|$WAYLAND_DISPLAY|$KLADDE_ISOLATED_COMPOSITOR"' 2>/dev/null)
dir=${rt%%|*}
case "$dir" in
    /tmp/*) if [ ${#dir} -lt 30 ]; then echo "check-tools19: 1-short-runtime-dir PASS $rt"; else echo "check-tools19: 1-short-runtime-dir FAIL $rt (${#dir} characters)"; fail=1; fi ;;
    *) echo "check-tools19: 1-short-runtime-dir FAIL $rt"; fail=1 ;;
esac
case "$rt" in
    *"|kwl|mutter") echo "check-tools19: 1b-own-compositor PASS" ;;
    *) echo "check-tools19: 1b-own-compositor FAIL $rt"; fail=1 ;;
esac
out=$(KLADDE_TEST_MUTTER=/nonexistent tools/isolated.sh sh -c 'echo "RAN on $WAYLAND_DISPLAY"' 2>&1)
rc=$?
if [ $rc -ne 0 ] && ! echo "$out" | grep -q "RAN on"; then
    echo "check-tools19: 2-no-fallback-to-real-display PASS (exit $rc: $(echo "$out" | tail -1))"
else
    echo "check-tools19: 2-no-fallback-to-real-display FAIL (exit $rc: $out)"; fail=1
fi
if [ -e "$dir" ]; then
    echo "check-tools19: 3-cleaned-up FAIL $dir is still there"; fail=1
else
    echo "check-tools19: 3-cleaned-up PASS"
fi
exit $fail
