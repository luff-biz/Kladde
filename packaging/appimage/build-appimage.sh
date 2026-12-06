#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: builds Kladde-<version>-x86_64.AppImage (+ .zsync) from the release
# tarball and the tarball of vendored crates. Runs inside the build container
# packaging/containers/Containerfile.appimage (issue #49: Debian 13, glibc 2.41,
# with GTK 4.20, libadwaita 1.8 and wayland 1.24 built into /usr/local) –
# tools/make-release.sh starts it; the tools linuxdeploy (+ GTK plugin) and
# appimagetool are fetched into the work folder (network for them only; the
# program builds offline).
#
# Usage: sh build-appimage.sh <kladde-V.tar.gz> <kladde-V-vendor.tar.xz> <output folder>
# Bundles GTK 4, libadwaita, GtkSourceView 5 (+ its language specs and styles),
# libspelling, GSettings schemas, gdk-pixbuf loaders, icons and the translations.
set -eu
src=$1
vendor=$2
out=$3
arch=x86_64
work=$(mktemp -d "${TMPDIR:-/var/tmp}/kladde-appimage.XXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$work"
tar -xzf "$src"
dir=$(find . -maxdepth 1 -type d -name 'kladde-*' | head -1)
cd "$dir"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tar -xJf "$vendor"
mkdir -p .cargo
printf '[source.crates-io]\nreplace-with = "vendored-sources"\n\n[source.vendored-sources]\ndirectory = "vendor"\n' > .cargo/config.toml
CARGO_TARGET_DIR=target cargo build --release --locked --offline

appdir="$work/AppDir"
sh packaging/install.sh --destdir "$appdir" --prefix /usr --bindir target/release
# GtkSourceView's language definitions and colour schemes (found through XDG_DATA_DIRS)
mkdir -p "$appdir/usr/share"
cp -r /usr/share/gtksourceview-5 "$appdir/usr/share/"

# the tools (pinned to their continuous releases)
cd "$work"
fetch() { curl -fsSL --retry 3 -o "$1" "$2" && chmod +x "$1"; }
fetch linuxdeploy https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
fetch linuxdeploy-plugin-gtk.sh https://raw.githubusercontent.com/linuxdeploy/linuxdeploy-plugin-gtk/master/linuxdeploy-plugin-gtk.sh
fetch appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
export APPIMAGE_EXTRACT_AND_RUN=1 PATH="$work:$PATH"
export DEPLOY_GTK_VERSION=4
# libspelling is loaded when the program runs (dlopen) – named so that it comes along
spelling=""
for d in /usr/lib/x86_64-linux-gnu /usr/lib64 /usr/local/lib/x86_64-linux-gnu; do
    [ -e "$d/libspelling-1.so.2" ] && { spelling="$d/libspelling-1.so.2"; break; }
done
# issue #49: GTK 4.20 needs wayland 1.24 – the one built into /usr/local goes along
# (linuxdeploy would leave libwayland-* to the system, which may be older)
extra=""
for l in libwayland-client.so.0 libwayland-egl.so.1 libwayland-cursor.so.0; do
    [ -e "/usr/local/lib/x86_64-linux-gnu/$l" ] && extra="$extra --library /usr/local/lib/x86_64-linux-gnu/$l"
done
# shellcheck disable=SC2086
./linuxdeploy --appdir "$appdir" \
    --executable "$appdir/usr/bin/kladde-gtk" \
    --executable "$appdir/usr/bin/kladde" \
    ${spelling:+--library "$spelling"} $extra \
    --desktop-file "$appdir/usr/share/applications/app.kladde.Kladde.desktop" \
    --icon-file "$appdir/usr/share/icons/hicolor/scalable/apps/app.kladde.Kladde.svg" \
    --plugin gtk
# the GTK plugin's start hook may force X11 ("GDK_BACKEND=x11"): Kladde++ runs on
# Wayland too – GTK chooses (Wayland first, X11 when there is no Wayland). It also
# forces the theme ("GTK_THEME=Adwaita:…", issue #46): the style of the system
# applies instead (libadwaita follows the system's light/dark setting itself)
for h in "$appdir"/apprun-hooks/*.sh; do
    [ -f "$h" ] && sed -i -e '/GDK_BACKEND=x11/d' -e '/GTK_THEME/d' "$h"
done
if grep -l -e 'GDK_BACKEND=x11' -e 'GTK_THEME' "$appdir"/apprun-hooks/*.sh 2>/dev/null; then
    echo "build-appimage: a start hook still forces X11 or the theme" >&2
    exit 1
fi
name="Kladde-$version-$arch.AppImage"
mkdir -p "$out"
ARCH=$arch ./appimagetool -u "gh-releases-zsync|luff-biz|Kladde|latest|Kladde-*$arch.AppImage.zsync" "$appdir" "$out/$name"
[ -f "$name.zsync" ] && mv "$name.zsync" "$out/"
ls -l "$out/$name"*
