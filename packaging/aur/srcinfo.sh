#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: writes the .SRCINFO of a PKGBUILD (the fields this PKGBUILD uses, in
# the order of `makepkg --printsrcinfo`) – without makepkg, so that
# tools/make-release.sh runs on any system. tools/check-packages41.sh compares it
# with makepkg's own output in an Arch container.
# Usage: bash packaging/aur/srcinfo.sh PKGBUILD > .SRCINFO
set -eu
# shellcheck disable=SC1090
source "$1"
field() { local k=$1; shift; for v in "$@"; do printf '\t%s = %s\n' "$k" "$v"; done; }
printf 'pkgbase = %s\n' "$pkgname"
field pkgdesc "$pkgdesc"
field pkgver "$pkgver"
field pkgrel "$pkgrel"
field url "$url"
field arch "${arch[@]}"
field license "${license[@]}"
field makedepends "${makedepends[@]}"
field depends "${depends[@]}"
field options "${options[@]}"
field source "${source[@]}"
field sha256sums "${sha256sums[@]}"
printf '\npkgname = %s\n' "$pkgname"
