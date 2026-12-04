#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 17, point 1: opening never reads devices, FIFOs or /proc files and never
# loads without limit – also when another program of the session hands the file
# over on the bus (org.freedesktop.Application.Open, or a second start, which
# GApplication forwards as org.gtk.Application.CommandLine).
# Run INSIDE tools/isolated.sh (own bus, own display): tools/isolated.sh sh tools/check-open17.sh
# Every case starts its own editor and watches its memory every 0.2 s; above
# 400 MB it is stopped at once (so a failing check can't fill the computer's memory).
set -u
GUI="$PWD/target/debug/kladde-gtk"
work="$KLADDE_ISOLATED/open17"
mkdir -p "$work"
mkfifo "$work/fifo"
truncate -s 70M "$work/big.txt"
export KLADDE_DEBUG_LOG_DIALOGS=1
fail=0
LIMIT_KB=409600

start_gui() {
    "$GUI" > "$work/$1.log" 2>&1 &
    gpid=$!
    i=0
    until gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
        --method org.freedesktop.DBus.NameHasOwner app.kladde.Kladde 2>/dev/null | grep -q true; do
        i=$((i + 1)); [ $i -gt 100 ] && break; sleep 0.1
    done
    sleep 1
}
# the highest memory use within $1 seconds (kB); stops the editor above the limit
watch_rss() {
    max=0; n=0
    while [ $n -lt $(($1 * 5)) ]; do
        rss=$(awk '/^VmRSS/ {print $2}' "/proc/$gpid/status" 2>/dev/null || echo 0)
        [ "${rss:-0}" -gt "$max" ] && max=$rss
        if [ "${rss:-0}" -gt $LIMIT_KB ]; then
            kill -KILL "$gpid" 2>/dev/null
            break
        fi
        n=$((n + 1)); sleep 0.2
    done
}
stop_gui() {
    kill -TERM "$gpid" 2>/dev/null
    i=0; while kill -0 "$gpid" 2>/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
    kill -KILL "$gpid" 2>/dev/null
    wait "$gpid" 2>/dev/null
}
verdict() { # name, expected text in the dialog log
    if [ "$max" -lt 307200 ] && grep -q "$2" "$work/$1.log"; then
        echo "check-open17: $1 PASS max $((max / 1024)) MB, message: $(grep -m1 'kladde-dialog' "$work/$1.log" | cut -c1-160)"
    else
        echo "check-open17: $1 FAIL max $((max / 1024)) MB, dialog: $(grep -m1 'kladde-dialog' "$work/$1.log" | cut -c1-160)"
        fail=1
    fi
}
bus_open() {
    gdbus call --session --dest app.kladde.Kladde --object-path /app/kladde/Kladde \
        --method org.freedesktop.Application.Open "['$1']" "{}" > /dev/null 2>&1 &
}
second_start() {
    timeout --foreground -k5 15 "$GUI" "$1" > /dev/null 2>&1 &
}

for case in "dbus-open-dev-zero|bus_open|file:///dev/zero" \
            "cmdline-dev-urandom|second_start|/dev/urandom" \
            "dbus-open-fifo|bus_open|file://$work/fifo" \
            "cmdline-proc-self-environ|second_start|/proc/self/environ"; do
    name=${case%%|*}; rest=${case#*|}; how=${rest%%|*}; arg=${rest#*|}
    start_gui "$name"
    $how "$arg"
    watch_rss 6
    stop_gui
    verdict "$name" "Keine normale Datei"
done

# a big file (70 MB, over the 64 MB limit) only after a question – also on the bus
start_gui big-file-asks
bus_open "file://$work/big.txt"
watch_rss 4
stop_gui
verdict big-file-asks "Große Datei öffnen?"

wait 2>/dev/null
echo "check-open17: left=$(sh tools/own-count.sh)"
exit $fail
