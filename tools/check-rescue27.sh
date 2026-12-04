#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 27 (audit of Paket G, item 3): a hard end – SIGKILL (as by the
# out-of-memory killer), SIGSEGV, SIGABRT, SIGBUS – while the person types
# without a pause loses at most about 5 seconds of typing. Run INSIDE
# tools/isolated.sh (own XDG folders, own D-Bus):
#   tools/isolated.sh sh tools/check-rescue27.sh
# A debug hook (KLADDE_DEBUG_TYPE_LOOP) types one character every 250 ms into
# an unsaved tab; after 8 s the process gets the signal; the next start
# (KLADDE_DEBUG_PRINT_TABS) must show the tab with nearly all characters.
set -u
GUI="$PWD/target/debug/kladde-gtk"
cfg="$XDG_CONFIG_HOME/kladde"
work="$KLADDE_ISOLATED/rescue27"
mkdir -p "$work"
export KLADDE_DEBUG_NO_WINDOW=1
fail=0
fresh() {
    python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$cfg"
    mkdir -p "$cfg"
    if [ "$1" = off ]; then
        printf '{ "restore_session": false }\n' > "$cfg/settings.json"
    fi
}
one() {
    sig=$1; mode=$2; label="$sig-$mode"
    fresh "$mode"
    case $sig in
        SEGV) crash=segv ;; ABRT) crash=abort ;; BUS) crash=bus ;; *) crash= ;;
    esac
    env ${crash:+KLADDE_DEBUG_CRASH=$crash} timeout --foreground -k5 40 "$GUI" > "$work/$label.log" 2>&1 &
    pid=$!
    sleep 1
    kpid=$(pgrep -P "$pid" kladde-gtk || true)
    [ -n "$kpid" ] || kpid=$pid
    # (the hook starts typing once the editor runs)
    kill -0 "$kpid" 2>/dev/null || { echo "check-rescue27: $label FAIL editor did not start"; fail=1; return; }
    if [ "$sig" = KILL ]; then
        sleep 8
        kill -KILL "$kpid" 2>/dev/null
    fi
    # (SEGV, ABRT, BUS: the editor crashes by itself after 8 s – KLADDE_DEBUG_CRASH)
    wait "$pid" 2>/dev/null
    typed=$(grep -a "kladde-debug: typed" "$work/$label.log" | tail -1 | awk '{print $3}')
    typed=${typed:-0}
    # the run must really have ended by the crash (not by the time limit)
    if [ -n "$crash" ] && { ! grep -aq "kladde-debug: crash" "$work/$label.log" || [ "$typed" -gt 60 ]; }; then
        echo "check-rescue27: $label FAIL the editor did not crash (typed $typed)"; fail=1; return
    fi
    tabs=$(env -u KLADDE_DEBUG_TYPE_LOOP KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep -a "kladde-debug: tab")
    got=$(printf '%s\n' "$tabs" | grep -ao '"RETTUNG[x]*' | head -1 | tr -cd x | wc -c)
    lost=$((typed - got))
    # one character per 250 ms: 5 s are 20 characters (+2 for the timing of the kill)
    if [ "$typed" -gt 20 ] && [ "$got" -gt 0 ] && [ "$lost" -le 22 ]; then
        echo "check-rescue27: $label PASS typed $typed, restored $got (lost $lost = about $((lost / 4)) s)"
    else
        echo "check-rescue27: $label FAIL typed $typed, restored $got (lost $lost) tabs: $(printf '%s' "$tabs" | head -c 300)"
        fail=1
    fi
}
export KLADDE_DEBUG_TYPE_LOOP=RETTUNG
for s in KILL SEGV ABRT BUS; do
    one $s on
done
one KILL off
unset KLADDE_DEBUG_TYPE_LOOP
# a clean end leaves no rescue files behind (and restores nothing twice)
fresh on
KLADDE_DEBUG_SEED_SESSION="sauber beendet" timeout --foreground -k5 30 "$GUI" > "$work/clean.log" 2>&1
left=$(find "$cfg" -path '*rescue*' -type f 2>/dev/null | grep -v '\.lock$' | wc -l)
tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep -a "kladde-debug: tab")
n=$(printf '%s\n' "$tabs" | grep -c "sauber beendet")
if [ "$left" = 0 ] && [ "$n" = 1 ]; then
    echo "check-rescue27: clean-end PASS no rescue file left, the tab once"
else
    echo "check-rescue27: clean-end FAIL rescue files $left, tab $n times"
    fail=1
fi
echo "check-rescue27: left=$(sh tools/own-count.sh)"
[ "$fail" = 0 ] && echo "check-rescue27: PASS" || echo "check-rescue27: FAIL"
exit $fail
