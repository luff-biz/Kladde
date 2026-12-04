#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 30 (Korrekturrunde K, 6): an export into a NEW file that ends in the
# middle (a crash while it writes – KLADDE_DEBUG_EXPORT_CRASH ends the process
# after the first block) leaves no file at the target: neither a half export
# nor a temporary file. Run INSIDE tools/isolated.sh:
#   tools/isolated.sh sh tools/check-export30.sh
set -u
ulimit -c 0 2>/dev/null
GUI="${KLADDE_GUI:-$PWD/target/debug/kladde-gtk}"
dir="$XDG_DATA_HOME/kladde-checks/r30/crash"
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$dir"
KLADDE_SCREENSHOT_ROUND30=exportcrash KLADDE_DEBUG_EXPORT_CRASH=1 timeout --foreground -k5 120 "$GUI" --screenshot "$KLADDE_ISOLATED/x.png" > "$KLADDE_ISOLATED/exportcrash.log" 2>&1
rc=$?
crashed=$(grep -ac "export crash now" "$KLADDE_ISOLATED/exportcrash.log")
left=$(ls -A "$dir" 2>/dev/null | tr '\n' ' ')
if [ "$crashed" -ge 1 ] && [ -z "$left" ]; then
    echo "check-export30: 6-crash-while-exporting-leaves-nothing PASS (exit $rc, the folder is empty)"
else
    echo "check-export30: 6-crash-while-exporting-leaves-nothing FAIL (exit $rc, crashed $crashed, left: $left $(ls -la "$dir" 2>/dev/null | tail -n +4 | awk '{print $5}' | tr '\n' ' '))"
fi
echo "check-export30: left=$(sh tools/own-count.sh)"
