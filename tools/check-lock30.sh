#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 30 (Korrekturrunde K, 1 and 8): ONE primary Kladde per configuration
# folder. A second Kladde on the same folder – -settingsDir on the main
# folder, the same portable -settingsDir twice, a -settingsDir reached
# through a link, two plain starts without a session bus – is a further one:
# it writes nothing there (its own seeded tab never gets into the session)
# and says so. After SIGKILL of the main Kladde the next start is primary (no
# stale lock). Temporary files of a crashed Kladde go at the start – only
# Kladde's own names and only when their process is gone.
# Run INSIDE tools/isolated.sh: tools/isolated.sh sh tools/check-lock30.sh
set -u
GUI="${KLADDE_GUI:-$PWD/target/debug/kladde-gtk}"
cfg="$XDG_CONFIG_HOME/kladde"
W="$KLADDE_ISOLATED/lock30"
mkdir -p "$W"
export KLADDE_DEBUG_NO_WINDOW=1
fail=0
kp() { pgrep -P "$1" kladde-gtk || echo "$1"; }
res() { if [ "$2" = 0 ]; then echo "check-lock30: $1 PASS $3"; else echo "check-lock30: $1 FAIL $3"; fail=1; fi; }
fresh() { python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$1"; mkdir -p "$1"; }
has() { grep -qa "$2" "$1/session.json" 2>/dev/null && echo yes || echo no; }
# $1 name, $2 config folder of both, $3 the first's options, $4 the second's options, $5 env of both
pair() {
    name=$1; c=$2; o1=$3; o2=$4; e=$5
    fresh "$c"
    env $e KLADDE_DEBUG_TYPE_LOOP=MAIN timeout --foreground -k5 60 "$GUI" ${o1:+"$o1"} > "$W/$name-1.log" 2>&1 &
    mp=$!
    sleep 4
    # the second: puts a tab of its own into "its" session and ends
    env $e KLADDE_DEBUG_SEED_SESSION="SECOND-$name" timeout --foreground -k5 30 "$GUI" ${o2:+"$o2"} > "$W/$name-2.log" 2>&1
    written=$(has "$c" "SECOND-$name")
    # a second one that stays: its note
    env $e KLADDE_DEBUG_LOG_DIALOGS=1 timeout --foreground -k5 30 "$GUI" ${o2:+"$o2"} > "$W/$name-3.log" 2>&1 &
    sp=$!
    sleep 4
    kill -TERM "$(kp $sp)" 2>/dev/null; wait $sp 2>/dev/null
    said=$(grep -qa "läuft schon mit diesem Einstellungsordner" "$W/$name-3.log" && echo yes || echo no)
    kill -TERM "$(kp $mp)" 2>/dev/null; wait $mp 2>/dev/null
    main=$(has "$c" "MAINx")
    r=0; [ "$written" = no ] || r=1; [ "$said" = yes ] || r=1; [ "$main" = yes ] || r=1
    res "$name" $r "(second wrote into the session: $written; it said so: $said; main's tab kept: $main)"
}
# A: -settingsDir whose config/ IS the main configuration folder
pair "A-settingsDir-on-the-main-folder" "$cfg" "" "-settingsDir=$KLADDE_ISOLATED" ""
# B: no session bus – two plain starts
pair "B-two-plain-starts-without-a-bus" "$cfg" "" "" "DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent-kladde"
# C: the same portable folder twice
P="$W/portable"
pair "C-same-portable-folder-twice" "$P/config/kladde" "-settingsDir=$P" "-settingsDir=$P" ""
# D: the Flatpak's folder reached through a link (like ~/.var/app/app.kladde.Kladde)
mkdir -p "$W/var/app.kladde.Kladde"
ln -sfn "$W/var/app.kladde.Kladde" "$W/link"
pair "D-same-folder-through-a-link" "$W/var/app.kladde.Kladde/config/kladde" "-settingsDir=$W/var/app.kladde.Kladde" "-settingsDir=$W/link" ""
# E: the main Kladde killed (SIGKILL): the next start is the primary one
fresh "$cfg"
KLADDE_DEBUG_TYPE_LOOP=MAIN timeout --foreground -k5 60 "$GUI" > "$W/e1.log" 2>&1 &
mp=$!
sleep 4
kill -KILL "$(kp $mp)"; wait $mp 2>/dev/null
KLADDE_DEBUG_SEED_SESSION="AFTER-KILL" timeout --foreground -k5 30 "$GUI" > "$W/e2.log" 2>&1
r=0; [ "$(has "$cfg" AFTER-KILL)" = yes ] || r=1
res "E-no-stale-lock-after-SIGKILL" $r "(the next start wrote its session: $(has "$cfg" AFTER-KILL))"
# 8: temporary leftovers of a crashed Kladde
fresh "$cfg"
KLADDE_DEBUG_SEED_SESSION="X" timeout --foreground -k5 30 "$GUI" > /dev/null 2>&1
dead=$(sh -c 'echo $$')
live=$$
for n in ".session.json.kladde-$dead-0.tmp" ".session.json.1.kladde-$dead-3.tmp" ".settings.json.kladde-$dead-1.tmp" ".session.json.kladde-$live-0.tmp" ".settings.json.kladde-$live-2.tmp" ".notes.txt.kladde-$dead-0.tmp" "session.json.kladde-$dead-0.tmp"; do
    printf 'x' > "$cfg/$n"
done
KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" > "$W/t.log" 2>&1
left=$(cd "$cfg" && ls -a | grep 'kladde-.*\.tmp$' | sort | tr '\n' ' ')
want=$(printf '%s\n' ".notes.txt.kladde-$dead-0.tmp" ".session.json.kladde-$live-0.tmp" ".settings.json.kladde-$live-2.tmp" "session.json.kladde-$dead-0.tmp" | sort | tr '\n' ' ')
r=0; [ "$left" = "$want" ] || r=1
res "8-temp-leftovers-of-a-dead-kladde-removed" $r "(left: $left)"
echo "check-lock30: left=$(sh tools/own-count.sh)"
[ "$fail" = 0 ] && echo "check-lock30: PASS" || echo "check-lock30: FAIL"
exit $fail
