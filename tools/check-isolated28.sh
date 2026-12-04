#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 28 (item 11): tools/isolated.sh leaves nothing in /tmp – not when the
# run ends, not when it is stopped (TERM/INT), and what a run that was killed
# hard (SIGKILL, no handler possible) left is cleared by the next run. Run on
# the host from app/ (NOT inside isolated.sh). Prints ok/FAIL lines.
# Round 30 (Korrekturrunde K, 7): only the folders of the runs THIS check
# started count (their owner note names the run's process) – other checks
# running at the same time make and remove folders of their own.
cd "$(dirname "$0")/.."
fails=0
ok() { echo "  ok   $1"; }
bad() { echo "  FAIL $1"; fails=$((fails + 1)); }
mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
T=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp/kladde-iso28-$$.XXXXXX")
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$T" 2>/dev/null; rm -rf "$T"' EXIT
trap 'exit 143' INT TERM HUP
: > "$T/pids"
# a run of isolated.sh whose process number is noted (exec: the same process)
iso() {
    n=$1
    shift
    sh -c 'echo $$ > "$0"; exec tools/isolated.sh "$@"' "$T/run$n" "$@"
}
note() { cat "$T/run$1" >> "$T/pids" 2>/dev/null; }
# the folders in /tmp whose owner note names one of this check's runs
mine() {
    for d in /tmp/kb.* /tmp/kl.*; do
        [ -d "$d" ] || continue
        o=$(cut -d' ' -f1 "$d/owner" 2>/dev/null)
        [ -n "$o" ] && grep -qx "$o" "$T/pids" && echo "$d"
    done | sort
}
# 1: a normal end
iso 1 sh -c 'echo $KLADDE_ISOLATED > /dev/null; ls /tmp > /dev/null' > /dev/null 2>&1 &
p=$!
sleep 1
note 1
wait $p
[ -z "$(mine)" ] && ok "normal end: nothing left" || bad "normal end left: $(mine | tr '\n' ' ')"
# 2: stopped with TERM and with INT while the command runs
k=2
for sig in TERM INT; do
    timeout --foreground -k5 60 sh -c 'echo $$ > "$0"; exec tools/isolated.sh sleep 20.3' "$T/run$k" > /dev/null 2>&1 &
    p=$!
    sleep 2
    note $k
    seen=$(mine | wc -l)
    kill "-$sig" "$(cat "$T/run$k")" 2>/dev/null
    wait "$p" 2>/dev/null
    sleep 1
    [ "$seen" -ge 1 ] && [ -z "$(mine)" ] && ok "stopped with $sig: nothing left (it had $seen folders)" || bad "stopped with $sig left: $(mine | tr '\n' ' ') (it had $seen)"
    k=$((k + 1))
done
# 3: killed hard: its folders and its processes stay – the next run clears them
timeout --foreground -k5 60 sh -c 'echo $$ > "$0"; exec tools/isolated.sh sleep 25.7' "$T/run9" > /dev/null 2>&1 &
p=$!
sleep 2
note 9
kill -KILL "$(cat "$T/run9")" 2>/dev/null
wait "$p" 2>/dev/null
left=$(mine | grep -c .)
iso 10 true > /dev/null 2>&1
note 10
sleep 1
[ "$left" -ge 1 ] && [ -z "$(mine)" ] && ok "after SIGKILL the next run cleared the $left folders" || bad "after SIGKILL ($left folders) left: $(mine | tr '\n' ' ')"
n=$(pgrep -u "$(id -u)" -f "^sleep 25.7$" | wc -l)
[ "$n" = 0 ] && ok "after SIGKILL no process of that run is left" || { bad "$n processes of the killed run left"; pkill -u "$(id -u)" -f "^sleep 25.7$"; }
# 4: old folders of this user without an owner (older than 6 h) are gone too
old=$(find /tmp -maxdepth 1 \( -name 'kb.*' -o -name 'kl.*' \) -user "$(id -u)" -mmin +360 2>/dev/null | wc -l)
[ "$old" = 0 ] && ok "no folder older than 6 h" || bad "$old folders older than 6 h"
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$T"
[ "$fails" = 0 ] && echo "check-isolated28: PASS" || echo "check-isolated28: FAIL ($fails)"
