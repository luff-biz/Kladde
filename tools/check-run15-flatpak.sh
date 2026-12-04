#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 15, point 1 for the Flatpak path: run INSIDE a Flatpak sandbox that may
# use flatpak-spawn --host (debug build of the launcher). Starts
# "sleep 303.<token> & sleep 304.<token>" on the host through `kladde --run-orphan-test`, kills
# that process with SIGKILL and checks that no sleep is left on the host.
set -u
bin="$(dirname "$0")/../target/debug/kladde"
tok="$$$(date +%N)"
export KLADDE_TEST_TOKEN="$tok"
hostcount() { flatpak-spawn --host pgrep -fc "^sleep 30[34]\\.$tok\$" 2>/dev/null || true; }
timeout --foreground -k5 90 "$bin" --run-orphan-test > /dev/null 2>&1 &
p=$!
sleep 3
before=$(hostcount)
kill -KILL "$p" 2>/dev/null
wait "$p" 2>/dev/null
sleep 2
left=$(hostcount)
if [ "$before" = 2 ] && [ "$left" = 0 ]; then
    echo "check-run15-flatpak: 1-no-host-orphans-after-sigkill PASS"
else
    echo "check-run15-flatpak: 1-no-host-orphans-after-sigkill FAIL before=$before left=$left"
fi
flatpak-spawn --host pkill -KILL -f "^sleep 30[34]\\.$tok\$" 2>/dev/null
echo "check-run15-flatpak: left=$(hostcount)"
