#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: Kladde at scale 2 (HiDPI). Run on the host from app/ (it starts
# its own isolated run): the headless compositor gets a 2800x1800 virtual
# monitor, which is switched to scale 2 over its display configuration
# interface; then the picture mode KLADDE_SCREENSHOT_HIDPI draws Kladde's own
# layer (indentation guides, a comparison with gaps, several cursors, a
# rectangle, wrap and line-end symbols) and checks the scale.
set -u
# Issue #9: the inner script in the cache folder of the checks, deleted on exit
kt="${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
mkdir -p "$kt"
inner=$(mktemp "$kt/kladde-hidpi-$$.XXXXXX")
trap 'rm -f "$inner"' EXIT
trap 'exit 143' INT TERM HUP
cat > "$inner" <<'IN'
i=0
while [ $i -lt 50 ]; do
    st=$(gdbus call --session --dest org.gnome.Mutter.DisplayConfig --object-path /org/gnome/Mutter/DisplayConfig --method org.gnome.Mutter.DisplayConfig.GetCurrentState 2>/dev/null) && break
    sleep 0.2; i=$((i + 1))
done
serial=$(echo "$st" | sed -n 's/^(uint32 \([0-9]*\),.*/\1/p')
mode=$(echo "$st" | grep -o "'2800x1800@[0-9.]*'" | head -1 | tr -d "'")
echo "hidpi: serial=$serial mode=$mode"
gdbus call --session --dest org.gnome.Mutter.DisplayConfig --object-path /org/gnome/Mutter/DisplayConfig --method org.gnome.Mutter.DisplayConfig.ApplyMonitorsConfig \
    "$serial" 1 "[(0, 0, 2.0, 0, true, [('Meta-0', '$mode', @a{sv} {})])]" "@a{sv} {}" > /dev/null && echo "hidpi: scale 2 applied"
KLADDE_SCREENSHOT_HIDPI=1 KLADDE_SCREENSHOT_FRAMES=200 target/debug/kladde-gtk --screenshot .tmp/r_HIDPI.png
IN
KLADDE_TEST_MONITOR=2800x1800 timeout --foreground -k5 150 tools/isolated.sh sh "$inner" 2>&1 | head -c 20M > .tmp/r_HIDPI.log
grep -a "hidpi\|kladde-hidpi\|panicked" .tmp/r_HIDPI.log
if grep -q "FAIL" .tmp/r_HIDPI.log || ! grep -q "kladde-hidpi: done" .tmp/r_HIDPI.log; then echo "check-hidpi21: FAIL"; exit 1; fi
echo "check-hidpi21: PASS"
