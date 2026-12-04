#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde M (N7): the guard of tools/isolated.sh has no false alarms –
# the temporary and log files of sync clients (Nextcloud/ownCloud) in a watched
# folder don't stop a run, /tmp is never watched; a real stray file still does.
# The watched folder is in the cache folder of the checks (~/.cache/kladde-tmp).
# Run on the host from app/ (NOT inside isolated.sh).
cd "$(dirname "$0")/.."
fails=0
# (issue #18) the guard never watches /tmp, /var/tmp or /dev/shm – a cache folder
# there (XDG_CACHE_HOME below /tmp) can't hold the watched folder: ~/.cache then
gbase="${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
case "$gbase" in /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm/*) gbase="$HOME/.cache/kladde-tmp" ;; esac
case "$gbase" in
    /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm/*)
        echo "check-guard33: SKIP (no folder outside /tmp for the watched folder: $gbase)"
        exit 0
        ;;
esac
mkdir -p "$gbase"
T=$(mktemp -d "$gbase/kladde-guard33-$$.XXXXXX")
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$T" 2>/dev/null; rm -rf "$T"' EXIT
trap 'exit 143' INT TERM HUP
mkdir -p "$T/nextcloud wurzel"
export KLADDE_GUARD_DIRS="$T/nextcloud wurzel"
# 1: what a sync client writes beside the run: no alarm
out=$(KLADDE_G="$T/nextcloud wurzel" timeout --foreground -k5 60 tools/isolated.sh sh -c 'for n in ".~lock.Brief.odt#" "Bild.jpg.part" ".sync_4a5b6c.db" ".sync_4a5b6c.db-wal" "._sync_77.db" ".owncloudsync.log" ".owncloudsync.log.1" ".nextcloudsync.log"; do : > "$KLADDE_G/$n"; done; sleep 3' 2>&1)
rc=$?
if [ "$rc" = 0 ] && ! echo "$out" | grep -q "GUARD"; then
    echo "check-guard33: sync-files-are-no-alarm PASS"
else
    echo "check-guard33: sync-files-are-no-alarm FAIL (exit $rc; $(echo "$out" | grep GUARD | head -1))"
    fails=1
fi
# 2: a real file still stops the run
out=$(KLADDE_G="$T/nextcloud wurzel" timeout --foreground -k5 60 tools/isolated.sh sh -c 'touch "$KLADDE_G/eindringling.txt"; sleep 8; echo still-running' 2>&1)
rc=$?
if [ "$rc" != 0 ] && echo "$out" | grep -q "GUARD" && ! echo "$out" | grep -q still-running; then
    echo "check-guard33: a-real-file-still-stops PASS"
else
    echo "check-guard33: a-real-file-still-stops FAIL (exit $rc)"
    fails=1
fi
# 3: /tmp (and the folders below it) are never watched – also when named
out=$(KLADDE_GUARD_DIRS="/tmp:/tmp/x:/var/tmp:$T/nextcloud wurzel" timeout --foreground -k5 60 tools/isolated.sh sh -c 'echo "WATCHING:$KLADDE_GUARD_WATCHING"' 2>&1 | grep '^WATCHING:')
if [ "$out" = "WATCHING:$T/nextcloud wurzel" ]; then
    echo "check-guard33: tmp-is-never-watched PASS"
else
    echo "check-guard33: tmp-is-never-watched FAIL ($out)"
    fails=1
fi
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$T"
[ "$fails" = 0 ] && echo "check-guard33: PASS" || echo "check-guard33: FAIL"
