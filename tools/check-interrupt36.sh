#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #9: an interrupted run leaves nothing behind.
#  A  SIGTERM to a running `cargo test`: its kladde-tests-<PID> folders go.
#  B  SIGKILL to tools/isolated.sh: the run's process group (here a marker
#     `sleep`) stops and its folders (/tmp/kb.*, /tmp/kl.*, kladde-iso-*) go.
# Run on the host from app/ (NOT inside isolated.sh).
cd "$(dirname "$0")/.."
fails=0
cache=${XDG_CACHE_HOME:-$HOME/.cache}
# --- A
sh tools/cargo.sh test --bin kladde-gtk -- --ignored i9_wait_for_a_signal > /dev/null 2>&1 &
cargo_job=$!
pid=""
i=0
while [ -z "$pid" ] && [ $i -lt 600 ]; do
    for p in $(pgrep -f "i9_wait_for_a_signal"); do
        case "$(readlink /proc/$p/exe 2>/dev/null)" in */kladde_gtk-*) pid=$p ;; esac
    done
    if [ -z "$pid" ] || [ ! -d "$cache/kladde-tmp/kladde-tests-$pid" ]; then
        pid=""
        sleep 0.5
    fi
    i=$((i + 1))
done
if [ -z "$pid" ]; then
    echo "check-interrupt36: A-test-started FAIL"
    fails=1
else
    kill -TERM "$pid"
    sleep 2
    left=$(ls -d "$cache/kladde-tmp/kladde-tests-$pid" "/var/tmp/kladde-tests-$pid" 2>/dev/null)
    if [ -z "$left" ]; then echo "check-interrupt36: A-sigterm-test-folders-go PASS"; else echo "check-interrupt36: A-sigterm-test-folders-go FAIL $left"; fails=1; fi
fi
wait $cargo_job 2>/dev/null
# --- B
timeout --foreground -k5 120 tools/isolated.sh sh -c 'sleep 37.31' > /dev/null 2>&1 &
sleep 5
iso=""
base=""
bus=""
for d in /tmp/kb.*; do
    [ -f "$d/owner" ] || continue
    read -r o g b < "$d/owner"
    if [ -n "$g" ] && pgrep -g "$g" -f "sleep 37.31" > /dev/null 2>&1; then iso=$o; base=$b; bus=$d; fi
done
rt=""
for d in /tmp/kl.*; do
    [ -f "$d/owner" ] || continue
    read -r o g b < "$d/owner"
    [ "$o" = "$iso" ] && rt=$d
done
if [ -z "$iso" ] || [ -z "$base" ]; then
    echo "check-interrupt36: B-run-started FAIL (pid '$iso' base '$base')"
    fails=1
else
    kill -KILL "$iso"
    sleep 5
    running=$(pgrep -f "sleep 37.31" | wc -l)
    left=$(ls -d "$base" "$bus" "$rt" 2>/dev/null)
    if [ "$running" = 0 ] && [ -z "$left" ]; then
        echo "check-interrupt36: B-sigkill-run-group-and-folders-go PASS"
    else
        echo "check-interrupt36: B-sigkill-run-group-and-folders-go FAIL ($running running, left: $left)"
        fails=1
    fi
fi
[ "$fails" = 0 ] && echo "check-interrupt36: PASS" || echo "check-interrupt36: FAIL"
