#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: installs Kladde++ into a prefix – the one list of installed files
# for the RPM (packaging/rpm/kladde.spec), the AUR package (packaging/aur/PKGBUILD),
# the AppImage (packaging/appimage/build-appimage.sh) and the path test
# (tools/check-paths41.sh). The Flatpak manifest installs the same files below /app.
#
# Usage (from the source tree): sh packaging/install.sh [options]
#   --destdir DIR      staging root (default: none)
#   --prefix DIR       prefix (default: /usr)
#   --bindir DIR       folder with the built kladde and kladde-gtk (default: target/release)
#   --licensedir DIR   where the licences go (default: PREFIX/share/licenses/kladde);
#                      "none" leaves them out (the RPM lists them with %license)
# Needs: install, msgfmt (gettext).
set -eu
destdir=""
prefix=/usr
bindir=target/release
licensedir=""
while [ $# -gt 0 ]; do
    case "$1" in
        --destdir) destdir=$2; shift 2 ;;
        --prefix) prefix=$2; shift 2 ;;
        --bindir) bindir=$2; shift 2 ;;
        --licensedir) licensedir=$2; shift 2 ;;
        *) echo "install.sh: unknown option $1" >&2; exit 2 ;;
    esac
done
[ -f Cargo.toml ] && [ -d po ] || { echo "install.sh: run it from the source tree" >&2; exit 2; }
for b in kladde kladde-gtk; do
    [ -x "$bindir/$b" ] || { echo "install.sh: $bindir/$b is missing (build first)" >&2; exit 2; }
done
root="$destdir$prefix"
install -Dm755 "$bindir/kladde" "$root/bin/kladde"
install -Dm755 "$bindir/kladde-gtk" "$root/bin/kladde-gtk"
install -Dm644 data/app.kladde.Kladde.desktop "$root/share/applications/app.kladde.Kladde.desktop"
install -Dm644 data/app.kladde.Kladde.metainfo.xml "$root/share/metainfo/app.kladde.Kladde.metainfo.xml"
install -Dm644 data/app.kladde.Kladde.svg "$root/share/icons/hicolor/scalable/apps/app.kladde.Kladde.svg"
# the translations: one .mo per language of po/LINGUAS (the program finds them
# in <prefix>/share/locale next to its bin folder)
for l in $(grep -v '^#' po/LINGUAS); do
    install -d "$root/share/locale/$l/LC_MESSAGES"
    msgfmt --check "po/$l.po" -o "$root/share/locale/$l/LC_MESSAGES/kladde.mo"
done
if [ "$licensedir" != none ]; then
    ld="${licensedir:-$prefix/share/licenses/kladde}"
    for f in LICENSE COPYING THIRD-PARTY.md THIRD-PARTY-LICENSES.md; do
        install -Dm644 "$f" "$destdir$ld/$f"
    done
    install -Dm644 data/npp-themes/SOURCES.md "$destdir$ld/THEMES-SOURCES.md"
fi
