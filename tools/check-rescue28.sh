#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 28 (item 5): the emergency copies of a BIG unsaved document. 50 MB,
# typed into for 30 s (one character every 200 ms): before, a copy every 5 s
# (about 300 MB in 30 s – 36 GB an hour); now documents over 5 MB get a copy at
# most every 30 s. Everything Kladde writes in these 30 s is counted (/proc/self/io:
# copies and session). Run INSIDE tools/isolated.sh with the memory guard outside:
#   tools/isolated.sh sh tools/check-rescue28.sh
set -u
GUI="${KLADDE_GUI:-$PWD/target/debug/kladde-gtk}"
export KLADDE_DEBUG_NO_WINDOW=1
if [ "${RESCUE28:-1}" = 1 ]; then
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$XDG_CONFIG_HOME/kladde"
out=$(KLADDE_DEBUG_BIG_MB=50 timeout --foreground -k5 90 "$GUI" 2>&1 | grep -a "kladde-debug: big")
w=$(echo "$out" | sed -n 's/.*written \([0-9]*\) MB.*/\1/p')
c=$(echo "$out" | sed -n 's/.*emergency copies \([0-9]*\) MB.*/\1/p')
w=${w:-9999}
# (before round 28 there was no counter of the copies alone: the whole was 417 MB)
c=${c:-$w}
echo "check-rescue28: ($out)"
# the emergency copies: at most two of 50 MB in the 30 s (one at the start, one after 30 s)
if [ "$c" -le 110 ]; then
    echo "check-rescue28: 50mb-typed-30s PASS emergency copies $c MB (all writes $w MB, with the session's own save)"
else
    echo "check-rescue28: 50mb-typed-30s FAIL emergency copies $c MB (all writes $w MB)"
fi
echo "check-rescue28: left=$(sh tools/own-count.sh)"
fi

# Round 30 (Korrekturrunde K, 4): copies of a big document and the session
# are never written at the same moment – 70 s of typing, every write logged
# (KLADDE_DEBUG_TIMES); every copy at least 11 s away from every session write
# (Kladde keeps 12 s between the starts of the writes; the log has their ends).
if [ "${RESCUE30:-1}" = 1 ]; then
    python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$XDG_CONFIG_HOME/kladde"
    log=$(KLADDE_DEBUG_TIMES=1 KLADDE_DEBUG_BIG_SECS=70 KLADDE_DEBUG_BIG_MB=50 timeout --foreground -k5 130 "$GUI" 2>&1 | grep -a "kladde-debug: \(rescue\|session\) written")
    res=$(printf '%s\n' "$log" | python3 -c '
import sys
r=[]; s=[]
for l in sys.stdin:
    t=int(l.split(" at ")[1])
    (r if "rescue" in l else s).append(t)
if not r or not s:
    print("FAIL copies %d, session writes %d" % (len(r), len(s)))
else:
    d=min(abs(a-b) for a in r for b in s)/1000
    t0=min(r+s)
    rel=lambda v: ",".join("%.1f" % ((x-t0)/1000) for x in v)
    print(("PASS" if d >= 11 and len(r) >= 2 else "FAIL") + " copies %d, session writes %d, closest %.1f s (copies at %s; session at %s)" % (len(r), len(s), d, rel(r), rel(s)))
')
    echo "check-rescue28: 30-copies-apart-from-the-session $res"
    echo "check-rescue28: left=$(sh tools/own-count.sh)"
fi
