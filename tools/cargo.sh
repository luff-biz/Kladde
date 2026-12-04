#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde N (Teil 0): cargo with its build folder and the temporary files
# of the tests OUTSIDE the project – the project may lie in a synced folder
# (Nextcloud): every build artefact and every test file there would be uploaded.
#   CARGO_TARGET_DIR = $XDG_CACHE_HOME/kladde-target (default ~/.cache/kladde-target)
#   TMPDIR           = $XDG_CACHE_HOME/kladde-tmp    (default ~/.cache/kladde-tmp)
# – the local disk, not the RAM-backed /tmp, not the synced or a network folder.
# A CARGO_TARGET_DIR that is set already wins. After the command the project's
# target/{debug,release}/{kladde,kladde-gtk} point at the built programs (the
# checks and Craft Anything start them there).
# Usage (from anywhere): tools/cargo.sh build | test | build --release | …
cd "$(dirname "$0")/.." || exit 1
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case "$cache" in /*) ;; *) cache=$HOME/.cache ;; esac
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$cache/kladde-target}"
export TMPDIR="$cache/kladde-tmp"
mkdir -p "$CARGO_TARGET_DIR" "$TMPDIR"
"${CARGO:-${CARGO_HOME:-$HOME/.cargo}/bin/cargo}" "$@"
rc=$?
for prof in debug release; do
    for b in kladde kladde-gtk; do
        if [ -x "$CARGO_TARGET_DIR/$prof/$b" ] && [ "$(cd target/$prof 2>/dev/null && pwd -P)" != "$(cd "$CARGO_TARGET_DIR/$prof" && pwd -P)" ]; then
            mkdir -p "target/$prof"
            ln -sfn "$CARGO_TARGET_DIR/$prof/$b" "target/$prof/$b"
        fi
    done
done
exit $rc
