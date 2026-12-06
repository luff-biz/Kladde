#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde W: one ROUND42 part, isolated, with the memory guard.
# Usage (on the host, from app/): sh tools/run-r42.sh <part> [binary] [log-prefix]
#   RUN_R42_SCALE=2   the headless compositor's monitor at scale 2 (as tools/check-hidpi21.sh)
#   KLADDE_R42_LINES  the number of lines of the gutter51 document (2, 3, 5 digits)
#   RUN_R42_TIMEOUT   seconds (default 400)
# Log .tmp/<prefix>_<part><suffix>.log and picture .png; suffix "-<lines>-s<scale>" for gutter51.
part=$1
gui=${2:-target/debug/kladde-gtk}
pre=${3:-r_ROUND42}
scale=${RUN_R42_SCALE:-1}
suffix=""
[ "$part" = gutter51 ] && suffix="-${KLADDE_R42_LINES:-156}-s$scale"
export KLADDE_TEST_NO_LAUNCH=1 KLADDE_R42_SCALE="$scale"
log=".tmp/${pre}_$part$suffix.log"
kt="${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
mkdir -p "$kt"
inner=$(mktemp "$kt/kladde-r42-$$.XXXXXX")
trap 'rm -f "$inner"' EXIT
trap 'exit 143' INT TERM HUP
cat > "$inner" <<'IN'
if [ "$KLADDE_R42_SCALE" = 2 ]; then
    i=0
    while [ $i -lt 50 ]; do
        st=$(gdbus call --session --dest org.gnome.Mutter.DisplayConfig --object-path /org/gnome/Mutter/DisplayConfig --method org.gnome.Mutter.DisplayConfig.GetCurrentState 2>/dev/null) && break
        sleep 0.2; i=$((i + 1))
    done
    serial=$(echo "$st" | sed -n 's/^(uint32 \([0-9]*\),.*/\1/p')
    mode=$(echo "$st" | grep -o "'2800x1800@[0-9.]*'" | head -1 | tr -d "'")
    gdbus call --session --dest org.gnome.Mutter.DisplayConfig --object-path /org/gnome/Mutter/DisplayConfig --method org.gnome.Mutter.DisplayConfig.ApplyMonitorsConfig \
        "$serial" 1 "[(0, 0, 2.0, 0, true, [('Meta-0', '$mode', @a{sv} {})])]" "@a{sv} {}" > /dev/null && echo "kladde-r42: (scale 2 applied)"
fi
exec "$@"
IN
monitor=""
[ "$scale" = 2 ] && monitor=2800x1800
( env ${monitor:+KLADDE_TEST_MONITOR=$monitor} KLADDE_SCREENSHOT_ROUND42="$part" KLADDE_SCREENSHOT_FRAMES=300 \
    timeout --foreground -k5 "${RUN_R42_TIMEOUT:-400}" tools/isolated.sh sh "$inner" "$gui" --screenshot ".tmp/${pre}_$part$suffix.png" 2>&1 | head -c 20M > "$log" ) &
job=$!
MEMGUARD_MB=${MEMGUARD_MB:-1500} sh tools/memguard.sh $job ".tmp/${pre}_$part$suffix.mem"
wait $job
grep -a "kladde-r42: \|CRITICAL\|panicked" "$log" | grep -v "kladde-r42: part\|kladde-r42: done" | cut -c1-400
