#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Check (round 14, point 1): -nosession and -multiInst never write the session –
# not on SIGTERM, not after a crash. Run INSIDE tools/isolated.sh (own XDG folders,
# own D-Bus): tools/isolated.sh sh tools/check-session.sh
# The editor is started without a window (KLADDE_DEBUG_NO_WINDOW, debug builds).
# Before every step the "real" session gets a new unsaved tab, so every step is
# checked on its own.
set -u
GUI="$PWD/target/debug/kladde-gtk"
dir="$XDG_CONFIG_HOME/kladde"
work="$KLADDE_ISOLATED/work"
mkdir -p "$work"
printf 'Inhalt\n' > "$work/a.txt"
export KLADDE_DEBUG_NO_WINDOW=1
sums() { (cd "$dir" 2>/dev/null && find . -name 'session*' -type f | sort | xargs -r md5sum) ; }
fail=0
seed() {
    KLADDE_DEBUG_SEED_SESSION="$1" timeout --foreground -k5 30 "$GUI" > /dev/null 2>&1
    if grep -q "$1" "$dir/session.json" 2>/dev/null; then :; else echo "check-session: seed '$1' FAIL"; fail=1; fi
}
compare() {
    after=$(sums)
    if [ "$before" = "$after" ]; then
        echo "check-session: $1 PASS session and all generations unchanged"
    else
        echo "check-session: $1 FAIL session changed"
        echo "  before: $before"
        echo "  after:  $after"
        fail=1
    fi
}
run_and_term() {
    label=$1; shift
    seed "unsaved before $label"
    before=$(sums)
    timeout --foreground -k5 30 "$GUI" "$@" > "$work/$label.log" 2>&1 &
    pid=$!
    sleep 3
    kpid=$(pgrep -P "$pid" kladde-gtk || true)
    kill -TERM "${kpid:-$pid}" 2>/dev/null
    wait "$pid" 2>/dev/null
    compare "$label"
}
run_and_term nosession-sigterm -nosession "$work/a.txt"
run_and_term multiinst-sigterm -multiInst "$work/a.txt"
# a crash (panic) in a -nosession editor
seed "unsaved before panic"
before=$(sums)
KLADDE_DEBUG_PANIC=1 timeout --foreground -k5 30 "$GUI" -nosession "$work/a.txt" > "$work/panic.log" 2>&1
grep -q "test panic" "$work/panic.log" || echo "check-session: (no panic seen)"
compare nosession-panic
# the normal editor still writes it (the check itself works)
seed "unsaved normal"
grep -q "unsaved normal" "$dir/session.json" && echo "check-session: normal-still-writes PASS" || { echo "check-session: normal-still-writes FAIL"; fail=1; }
# round 14, point 13: read-only per tab survives a restart
KLADDE_DEBUG_SEED_READONLY=1 KLADDE_DEBUG_SEED_SESSION="schreibgeschuetzt" timeout --foreground -k5 30 "$GUI" > /dev/null 2>&1
tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep "kladde-debug: tab")
if echo "$tabs" | grep -q '"schreibgeschuetzt" readonly=true editable=false'; then
    echo "check-session: readonly-restored PASS"
else
    echo "check-session: readonly-restored FAIL $tabs"; fail=1
fi
# -multiInst gets no session (like Notepad++): the seeded tab is not there
tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" -multiInst 2>&1 | grep "kladde-debug: tab")
if echo "$tabs" | grep -q "schreibgeschuetzt"; then
    echo "check-session: multiinst-no-session FAIL $tabs"; fail=1
else
    echo "check-session: multiinst-no-session PASS"
fi
# round 16 (0b): a -nosession editor must not take over later normal starts
seed "unsaved for 0b"
timeout --foreground -k5 30 "$GUI" -nosession > "$work/nos.log" 2>&1 &
npid=$!
sleep 3
tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 20 "$GUI" 2>&1 | grep "kladde-debug: tab")
kill -TERM $(pgrep -P "$npid" kladde-gtk) 2>/dev/null; wait "$npid" 2>/dev/null
if echo "$tabs" | grep -q "unsaved for 0b"; then
    echo "check-session: 0b-nosession-takes-no-forwarding PASS"
else
    echo "check-session: 0b-nosession-takes-no-forwarding FAIL (the normal start was handed to the -nosession editor: $tabs)"; fail=1
fi
if grep -q "session with all unsaved tabs was saved" "$work/panic.log"; then
    echo "check-session: 0b-panic-message-honest FAIL"; fail=1
else
    echo "check-session: 0b-panic-message-honest PASS"
fi
# round 16 (Paket A): both views with their tabs, the clone, the divider survive a restart
KLADDE_DEBUG_SEED_SPLIT=1 KLADDE_DEBUG_SEED_SESSION="rechts" timeout --foreground -k5 30 "$GUI" > "$work/split-seed.log" 2>&1
out=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep "kladde-debug:")
if echo "$out" | grep -q '"rechts" .* view=1 clone=false' \
   && echo "$out" | grep -q '"geklont" .* view=0 clone=true' \
   && echo "$out" | grep -q 'views second=true vertical=true position=333'; then
    echo "check-session: split-views-restored PASS"
else
    echo "check-session: split-views-restored FAIL $out"; fail=1
fi
# round 18: -openSession loads a named session; the automatic session stays as it is
printf 'erste Datei\n' > "$work/s1.txt"
printf 'zweite Datei\n' > "$work/s2.txt"
printf '{ "kladde_session": 1, "tabs": [ { "path": "%s", "view": 0 }, { "path": "%s", "view": 1 } ] }\n' "$work/s1.txt" "$work/s2.txt" > "$work/benannt.kladde-session"
before=$(sums)
out=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" -openSession "$work/benannt.kladde-session" 2>&1 | grep "kladde-debug:")
after=$(sums)
if echo "$out" | grep -q '"erste Datei\\n" .* view=0' && echo "$out" | grep -q '"zweite Datei\\n" .* view=1' && [ "$before" = "$after" ]; then
    echo "check-session: open-session-cmdline PASS"
else
    echo "check-session: open-session-cmdline FAIL $out"; [ "$before" = "$after" ] || echo "  (the automatic session changed)"; fail=1
fi
echo "check-session: left=$(sh tools/own-count.sh)"
exit $fail
