#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Creates sysdeps/: minimal pkg-config files + linker symlinks that point at the
# GTK4 / libadwaita / GtkSourceView runtime libraries that are already installed.
# Only needed on machines WITHOUT the -devel packages
# (Fedora: sudo dnf install gtk4-devel libadwaita-devel gtksourceview5-devel).
set -e
HERE="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$HERE/sysdeps"
LIBDIR=/usr/lib64
[ -e "$LIBDIR/libgtk-4.so.1" ] || LIBDIR=/usr/lib/x86_64-linux-gnu
mkdir -p "$OUT/pkgconfig" "$OUT/lib"

# name  version  libname  sofile  requires
while read -r name version lib so requires; do
  [ -z "$name" ] && continue
  ln -sf "$LIBDIR/$so" "$OUT/lib/lib$lib.so"
  req=""
  [ "$requires" != "-" ] && req="Requires: $(echo "$requires" | tr ',' ' ')"
  cat > "$OUT/pkgconfig/$name.pc" <<EOF
prefix=/usr
libdir=\${pcfiledir}/../lib
Name: $name
Description: runtime stub for $name
Version: $version
$req
Libs: -L\${libdir} -l$lib
Cflags:
EOF
done <<'LIST'
glib-2.0 2.90.1 glib-2.0 libglib-2.0.so.0 -
gobject-2.0 2.90.1 gobject-2.0 libgobject-2.0.so.0 glib-2.0
gio-2.0 2.90.1 gio-2.0 libgio-2.0.so.0 gobject-2.0
gio-unix-2.0 2.90.1 gio-2.0 libgio-2.0.so.0 gio-2.0
gmodule-2.0 2.90.1 gmodule-2.0 libgmodule-2.0.so.0 glib-2.0
cairo 1.18.6 cairo libcairo.so.2 -
cairo-gobject 1.18.6 cairo-gobject libcairo-gobject.so.2 cairo
pango 1.58.2 pango-1.0 libpango-1.0.so.0 gobject-2.0
pangocairo 1.58.2 pangocairo-1.0 libpangocairo-1.0.so.0 pango,cairo
gdk-pixbuf-2.0 2.44.8 gdk_pixbuf-2.0 libgdk_pixbuf-2.0.so.0 gobject-2.0
graphene-1.0 1.10.8 graphene-1.0 libgraphene-1.0.so.0 -
graphene-gobject-1.0 1.10.8 graphene-1.0 libgraphene-1.0.so.0 graphene-1.0
harfbuzz 15.0.0 harfbuzz libharfbuzz.so.0 -
gtk4 4.24.1 gtk-4 libgtk-4.so.1 gio-2.0,pango,cairo
libadwaita-1 1.10.0 adwaita-1 libadwaita-1.so.0 gtk4
gtksourceview-5 5.22.0 gtksourceview-5 libgtksourceview-5.so.0 gtk4
LIST
echo "sysdeps written to $OUT (libraries from $LIBDIR)"
