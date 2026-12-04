#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 23 (audit of Paket E, item 12): the checks of ROUND19 (C4/C5) and
# ROUND21 (0h) must not depend on the file system of the test folders. This
# runs both with the isolated folders on a tmpfs (/tmp here) – GLib's trash
# then needs the isolated HOME on the same file system as the test files.
# Run on the host from app/. Prints ok/FAIL lines.
cd "$(dirname "$0")/.."
fs=$(findmnt -n -o FSTYPE --target /tmp 2>/dev/null)
echo "  info /tmp is $fs"
place=$(mktemp -d /tmp/kladde-tmpfs-$$.XXXXXX)
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$place" 2>/dev/null; rm -rf "$place"' EXIT
trap 'exit 143' INT TERM HUP
fails=0
for r in ROUND19 ROUND21; do
    # (the picture goes to .tmp – nothing of ours stays in /tmp)
    env KLADDE_ISOLATED_BASE="$place" KLADDE_SCREENSHOT_$r=1 KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 300 tools/isolated.sh target/debug/kladde-gtk --screenshot ".tmp/r_TMPFS_$r.png" 2>&1 | head -c 20M > ".tmp/r_TMPFS_$r.log"
    for c in $(grep -aoE "(C4|C5|0h)-[a-z0-9-]+ (PASS|FAIL)" ".tmp/r_TMPFS_$r.log" | tr ' ' '='); do
        n=${c%=*}; v=${c#*=}
        if [ "$v" = PASS ]; then echo "  ok   $r $n"; else echo "  FAIL $r $n"; fails=$((fails + 1)); fi
    done
    if ! grep -aqE "(C4|C5|0h)-" ".tmp/r_TMPFS_$r.log"; then echo "  FAIL $r: no result"; fails=$((fails + 1)); fi
done
# round 26: our folder goes completely, and so do older ones of this check
# (only folders named kladde-tmpfs.* in /tmp that belong to this user)
python3 - "$place" <<'PYEOF'
import glob, os, shutil, sys
mine = os.getuid()
for d in set([sys.argv[1]] + glob.glob("/tmp/kladde-tmpfs.*") + glob.glob("/tmp/kladde-tmpfs-*")):
    try:
        st = os.lstat(d)
    except FileNotFoundError:
        continue
    if os.path.isdir(d) and not os.path.islink(d) and st.st_uid == mine:
        shutil.rmtree(d, ignore_errors=True)
PYEOF
left=$(ls -d /tmp/kladde-tmpfs.* /tmp/kladde-tmpfs-* 2>/dev/null | grep -v "^$place\$" | wc -l)
if [ "$left" = 0 ]; then echo "  ok   no /tmp/kladde-tmpfs.* folder left"; else echo "  FAIL $left /tmp/kladde-tmpfs.* folders left"; fails=$((fails + 1)); fi
[ "$fails" = 0 ] && echo "check-tmpfs23: PASS" || echo "check-tmpfs23: FAIL ($fails)"
