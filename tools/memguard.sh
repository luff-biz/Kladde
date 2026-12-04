#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Memory guard for a check run (round 22; Ollama and other programs need memory
# too): while process $1 lives, every kladde-gtk started from THIS folder
# (its working folder is this app/ folder – other projects' instances are never
# touched) that uses more than ${MEMGUARD_MB:-2000} MB of resident memory is
# stopped at once. Prints the highest value seen and "GUARD" when it stopped one.
# Usage: sh tools/memguard.sh <pid> [logfile]
watch=$1
log=${2:-/dev/stderr}
here=$(pwd -P)
limit_kb=$(( ${MEMGUARD_MB:-2000} * 1024 ))
max=0
while kill -0 "$watch" 2>/dev/null; do
    for st in /proc/[0-9]*/status; do
        pid=${st#/proc/}; pid=${pid%/status}
        case "$(cat /proc/$pid/comm 2>/dev/null)" in kladde-gtk) ;; *) continue ;; esac
        [ "$(readlink /proc/$pid/cwd 2>/dev/null)" = "$here" ] || continue
        rss=$(awk '/^VmRSS/ {print $2}' "$st" 2>/dev/null)
        [ -n "$rss" ] || continue
        [ "$rss" -gt "$max" ] && max=$rss
        if [ "$rss" -gt "$limit_kb" ]; then
            kill -KILL "$pid" 2>/dev/null
            echo "memguard: GUARD stopped kladde-gtk $pid at $((rss / 1024)) MB" >> "$log"
        fi
    done
    sleep 0.5
done
echo "memguard: highest resident memory $((max / 1024)) MB (limit ${MEMGUARD_MB:-2000} MB)" >> "$log"
