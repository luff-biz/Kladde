#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde N (Teil 0): builds and installs the Flatpak (for the person who
# develops Kladde++) with flatpak-builder's state and build folders OUTSIDE the
# project – the project may lie in a synced folder:
#   $XDG_CACHE_HOME/kladde-flatpak/{state,build} (default ~/.cache/kladde-flatpak)
# The cargo build inside it (CARGO_TARGET_DIR of the manifest) lies in the state
# folder's build directory, so it is there too.
# Usage: tools/flatpak-install.sh   (on the host; needs org.gnome.Sdk//50 and rust-stable)
set -eu
cd "$(dirname "$0")/../flatpak"
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case "$cache" in /*) ;; *) cache=$HOME/.cache ;; esac
fp="$cache/kladde-flatpak"
mkdir -p "$fp"
exec flatpak-builder --user --install --force-clean --state-dir="$fp/state" "$fp/build" app.kladde.Kladde.json
