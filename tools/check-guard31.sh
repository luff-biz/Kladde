#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 31 (Zusatz): tools/isolated.sh stops a run that writes outside its
# own folders. The guard watches the folders above the project (KLADDE_GUARD_DIRS
# names other folders – here a folder in the cache folder of the checks). Run on the host from app/ (NOT inside isolated.sh).
cd "$(dirname "$0")/.."
fails=0
# (issue #18) the guard never watches /tmp, /var/tmp or /dev/shm – a cache folder
# there (XDG_CACHE_HOME below /tmp) can't hold the watched folder: ~/.cache then
gbase="${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
case "$gbase" in /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm/*) gbase="$HOME/.cache/kladde-tmp" ;; esac
case "$gbase" in
    /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm/*)
        echo "check-guard31: SKIP (no folder outside /tmp for the watched folder: $gbase)"
        exit 0
        ;;
esac
mkdir -p "$gbase"
T=$(mktemp -d "$gbase/kladde-guard31-$$.XXXXXX")
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$T" 2>/dev/null; rm -rf "$T"' EXIT
trap 'exit 143' INT TERM HUP
mkdir -p "$T/eltern ordner"
export KLADDE_GUARD_DIRS="$T/eltern ordner"
# 1: a run that writes outside: stopped, with a message, exit code not 0
out=$(KLADDE_GUARD_TEST_DIR="$T/eltern ordner" timeout --foreground -k5 60 tools/isolated.sh sh -c 'touch "$KLADDE_GUARD_TEST_DIR/eindringling"; sleep 8; echo still-running' 2>&1)
rc=$?
if [ "$rc" != 0 ] && echo "$out" | grep -q "GUARD" && ! echo "$out" | grep -q still-running; then
    echo "check-guard31: writing-outside-stops-the-run PASS (exit $rc: $(echo "$out" | grep GUARD | head -1))"
else
    echo "check-guard31: writing-outside-stops-the-run FAIL (exit $rc; $(echo "$out" | tail -2 | tr '\n' ' '))"
    fails=1
fi
# 2: a run that writes only its own folders: exit 0, no message
out=$(timeout --foreground -k5 60 tools/isolated.sh sh -c 'touch "$HOME/x" "$XDG_CONFIG_HOME/y"' 2>&1)
rc=$?
if [ "$rc" = 0 ] && ! echo "$out" | grep -q "GUARD"; then
    echo "check-guard31: own-folders-only-passes PASS"
else
    echo "check-guard31: own-folders-only-passes FAIL (exit $rc; $out)"
    fails=1
fi
# 3: the default folders are the ones above the project (with spaces in their names)
out=$(timeout --foreground -k5 60 env -u KLADDE_GUARD_DIRS tools/isolated.sh sh -c 'echo "WATCHING:$KLADDE_GUARD_WATCHING"' 2>&1 | grep '^WATCHING:')
parent=$(cd .. && pwd -P)
case "$parent" in
    /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm/*)
        # (issue #18) a project below /tmp: the guard never watches there – by design
        echo "check-guard31: watches-the-folders-above-the-project SKIP (the project lies below /tmp, /var/tmp or /dev/shm, which the guard never watches)"
        ;;
    *)
if echo "$out" | grep -qF "$parent"; then
    echo "check-guard31: watches-the-folders-above-the-project PASS"
else
    echo "check-guard31: watches-the-folders-above-the-project FAIL ($out)"
    fails=1
fi
        ;;
esac
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$T"
[ "$fails" = 0 ] && echo "check-guard31: PASS" || echo "check-guard31: FAIL"
