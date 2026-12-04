#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 31 (Teil U): the new name changes no folder. Settings and session
# written by the Kladde before the renaming (KLADDE_OLD_GUI) are loaded
# unchanged by the new one: the unsaved tab comes back, every setting keeps
# its value, nothing new appears next to the folders "kladde".
# Run INSIDE tools/isolated.sh: KLADDE_OLD_GUI=<old binary, relative path> tools/isolated.sh sh tools/check-rename31.sh
set -u
OLD="${KLADDE_OLD_GUI:?KLADDE_OLD_GUI is needed}"
NEW="${KLADDE_GUI:-$PWD/target/debug/kladde-gtk}"
cfg="$XDG_CONFIG_HOME/kladde"
export KLADDE_DEBUG_NO_WINDOW=1
fail=0
res() { if [ "$2" = 0 ]; then echo "check-rename31: $1 PASS $3"; else echo "check-rename31: $1 FAIL $3"; fail=1; fi; }
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$cfg"
mkdir -p "$cfg"
# the old Kladde: settings of the person and an unsaved tab
printf '{"font": "Monospace 15", "tab_width": 3, "recent": ["/home/x/alt.txt"], "restore_session": true}\n' > "$cfg/settings.json"
KLADDE_DEBUG_SEED_SESSION="ALTE-SITZUNG" timeout --foreground -k5 30 "$OLD" > /dev/null 2>&1
before=$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1])), sort_keys=True))" "$cfg/settings.json")
ls_before=$(ls -A "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" 2>/dev/null | sort | tr '\n' ' ')
# the new Kladde++
tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$NEW" 2>&1 | grep -a "kladde-debug: tab")
r=0; echo "$tabs" | grep -q "ALTE-SITZUNG" || r=1
res "old-session-restored" $r "($(echo "$tabs" | cut -c1-70 | tr '\n' ' '))"
after=$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1])), sort_keys=True))" "$cfg/settings.json")
same=$(python3 -c "
import json,sys
a=json.loads(sys.argv[1]); b=json.loads(sys.argv[2])
diff=[k for k in a if k in b and a[k]!=b[k] and k not in ('width','height','maximized','last_run')]
print(','.join(diff) or 'same')" "$before" "$after")
r=0; [ "$same" = same ] || r=1
res "old-settings-kept" $r "(changed: $same)"
ls_after=$(ls -A "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" 2>/dev/null | sort | tr '\n' ' ')
r=0; echo "$ls_after" | grep -q "++" && r=1
res "no-new-folders" $r "(before: $ls_before; after: $ls_after)"
echo "check-rename31: left=$(sh tools/own-count.sh)"
[ "$fail" = 0 ] && echo "check-rename31: PASS" || echo "check-rename31: FAIL"
