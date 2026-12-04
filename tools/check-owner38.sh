#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #24: saving a group-writable file of another owner keeps its owner and
# group – also on a full disk, where the file stays intact (#11). Runs in its own
# user and mount namespace (unshare --map-auto; nothing is mounted outside):
# a 2 MB tmpfs holds a folder of uid/gid 1001 with files of 1001:1001 and
# 0:1001 (mode 664); the save runs as uid 1000 in group 1001 (setpriv) through
# the debug hook of kladde-gtk (KLADDE_CHECK_SAVE_BYTES). The program folder is
# bind-mounted below /tmp (the home folder is closed to the mapped user).
# Usage (host, from app/): sh tools/check-owner38.sh [folder of kladde-gtk]
set -u
cache=${XDG_CACHE_HOME:-$HOME/.cache}
bindir=$(cd "${1:-${CARGO_TARGET_DIR:-$cache/kladde-target}/debug}" && pwd -P) || exit 1
base=$(mktemp -d /tmp/kladde-own38-$$.XXXXXX) || exit 1
trap 'rm -rf "$base"' EXIT INT TERM HUP
chmod 755 "$base"
mkdir "$base/bin" "$base/data"
unshare --user --map-root-user --map-auto --mount sh -c '
    base=$1; bindir=$2
    mount --bind "$bindir" "$base/bin" || exit 1
    mount -t tmpfs -o size=2m,mode=755 own38 "$base/data" || exit 1
    sh_dir="$base/data/shared"
    mkdir "$sh_dir"; chown 1001:1001 "$sh_dir"; chmod 2775 "$sh_dir"
    old() { head -c 300000 /dev/zero | tr "\0" "a" > "$1"; chown "$2" "$1"; chmod 664 "$1"; }
    old "$sh_dir/f.txt" 1001:1001
    old "$sh_dir/g.txt" 0:1001
    save() { setpriv --reuid=1000 --regid=1000 --groups=1001 env -i PATH=/usr/bin:/bin KLADDE_CHECK_SAVE_BYTES="$1" KLADDE_CHECK_SAVE_SIZE="$2" "$base/bin/kladde-gtk" 2>&1 | grep "^kladde-r38: saved"; }
    own() { stat -c "%u:%g %s" "$1"; }
    res() { if [ "$2" = yes ]; then echo "check-owner38: $1 PASS $3"; else echo "check-owner38: $1 FAIL $3"; fi; }
    for f in f.txt g.txt; do
        before=$(own "$sh_dir/$f" | cut -d" " -f1)
        out=$(save "$sh_dir/$f" 400000)
        after=$(own "$sh_dir/$f")
        res "24-$f-keeps-owner-and-group" "$( [ "${after%% *}" = "$before" ] && [ "${after##* }" = 400000 ] && echo yes)" "($before → $after; $out)"
    done
    # the full disk: the file stays intact and keeps its owner
    sum=$(sha256sum < "$sh_dir/f.txt")
    head -c 3000000 /dev/zero > "$base/data/fill" 2>/dev/null
    out=$(save "$sh_dir/f.txt" 900000)
    after=$(own "$sh_dir/f.txt")
    res "24-full-disk-keeps-file-and-owner" "$( [ "$(sha256sum < "$sh_dir/f.txt")" = "$sum" ] && [ "$after" = "1001:1001 400000" ] && echo "$out" | grep -q "saved Err damaged=false" && echo yes)" "($after; $out)"
    ls -ln "$sh_dir" | grep -c "kladde-" | sed "s/^/temporary files left: /"
' sh "$base" "$bindir"
echo "check-owner38: done (exit $?)"
