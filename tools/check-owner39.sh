#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #32: every writer of the person's files keeps owner and group of a
# group-writable file of another user – "In Dateien ersetzen", its undo, the
# export and a session/project file – and a full disk leaves the file intact.
# Runs in its own user and mount namespace (unshare --map-auto; nothing is
# mounted outside): a 4 MB tmpfs holds a folder of uid/gid 1001 with files of
# 1001:1001 and 0:1001 (mode 664); the writes run as uid 1000 in group 1001
# (setpriv) through the debug hook of kladde-gtk (KLADDE_CHECK_WRITE39). The
# program folder is bind-mounted below /tmp (the home folder is closed to the
# mapped user).
# Usage (host, from app/): sh tools/check-owner39.sh [folder of kladde-gtk]
set -u
cache=${XDG_CACHE_HOME:-$HOME/.cache}
bindir=$(cd "${1:-${CARGO_TARGET_DIR:-$cache/kladde-target}/debug}" && pwd -P) || exit 1
base=$(mktemp -d /tmp/kladde-own39-$$.XXXXXX) || exit 1
trap 'rm -rf "$base"' EXIT INT TERM HUP
chmod 755 "$base"
mkdir "$base/bin" "$base/data" "$base/home"
unshare --user --map-root-user --map-auto --mount sh -c '
    base=$1; bindir=$2
    mount --bind "$bindir" "$base/bin" || exit 1
    mount -t tmpfs -o size=4m,mode=755 own39 "$base/data" || exit 1
    sh_dir="$base/data/shared"
    mkdir "$sh_dir"; chown 1001:1001 "$sh_dir"; chmod 2775 "$sh_dir"
    # the private folders of the writing user (backups of "In Dateien ersetzen", cache of the
    # export) on a tmpfs of their own: a full shared disk does not stop the backup
    mount -t tmpfs -o size=4m,mode=755 own39h "$base/home" || exit 1
    chown 1000:1000 "$base/home"
    w() {
        setpriv --reuid=1000 --regid=1000 --groups=1001 env -i PATH=/usr/bin:/bin HOME="$base/home" \
            XDG_CACHE_HOME="$base/home/cache" XDG_DATA_HOME="$base/home/data" XDG_CONFIG_HOME="$base/home/config" \
            KLADDE_CHECK_WRITE39="$1" KLADDE_CHECK_PATH="$2" KLADDE_CHECK_BACKUP="$base/home/backup" \
            "$base/bin/kladde-gtk" 2>&1 | grep "^kladde-r39:" | head -3
    }
    mk() { printf "alt Zeile\n%s\n" "$(head -c 20000 /dev/zero | tr "\0" "a")" > "$1"; chown "$2" "$1"; chmod 664 "$1"; }
    own() { stat -c "%u:%g" "$1"; }
    res() { if [ "$2" = yes ]; then echo "check-owner39: $1 PASS $3"; else echo "check-owner39: $1 FAIL $3"; fi; }
    for o in 1001:1001 0:1001; do
        t=${o%%:*}
        # "In Dateien ersetzen" and its undo
        f="$sh_dir/rif-$t.txt"; mk "$f" $o
        out=$(w rif "$f"); after=$(own "$f")
        res "32-replace-in-files-keeps-owner-$o" "$( [ "$after" = "$o" ] && grep -q "^NEU Zeile" "$f" && echo yes)" "($o → $after; $out)"
        out=$(w rifundo "$f"); after=$(own "$f")
        res "32-undo-keeps-owner-$o" "$( [ "$after" = "$o" ] && grep -q "^alt Zeile" "$f" && echo yes)" "($o → $after; $out)"
        # export
        f="$sh_dir/export-$t.html"; mk "$f" $o
        out=$(w export "$f"); after=$(own "$f")
        res "32-export-keeps-owner-$o" "$( [ "$after" = "$o" ] && grep -q "EXPORT" "$f" && echo yes)" "($o → $after; $out)"
        # a session or project file the person names
        f="$sh_dir/session-$t.json"; mk "$f" $o
        out=$(w config "$f"); after=$(own "$f")
        res "32-session-file-keeps-owner-$o" "$( [ "$after" = "$o" ] && grep -q "SESSION" "$f" && echo yes)" "($o → $after; $out)"
    done
    # the full disk: "In Dateien ersetzen" leaves the file intact and keeps its owner
    f="$sh_dir/big.txt"
    { echo "alt"; head -c 600000 /dev/zero | tr "\0" "b"; echo; } > "$f"; chown 1001:1001 "$f"; chmod 664 "$f"
    sum=$(sha256sum < "$f")
    head -c 8000000 /dev/zero > "$base/data/fill" 2>/dev/null
    out=$(w rif "$f"); after=$(own "$f")
    res "32-full-disk-keeps-file-and-owner" "$( [ "$(sha256sum < "$f")" = "$sum" ] && [ "$after" = 1001:1001 ] && echo "$out" | grep -q "skipped=\[(" && ! echo "$out" | grep -q "backup" && echo yes)" "($after; $out)"
    rm -f "$base/data/fill"
    echo "temporary files left: $(ls -lna "$sh_dir" | grep -c "kladde-")"
' sh "$base" "$bindir"
echo "check-owner39: done (exit $?)"
