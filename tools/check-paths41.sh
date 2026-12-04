#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: outside the Flatpak the program's folders are right – installed below
# /usr (packaging/install.sh into a staging root, as the RPM and the AUR package do)
# and started from the AppImage:
#   - `kladde-gtk --paths`: settings and session in $XDG_CONFIG_HOME/kladde, data in
#     $XDG_DATA_HOME/kladde, cache in $XDG_CACHE_HOME/kladde, the translations from
#     <prefix>/share/locale next to the program, the MCP command (the launcher next
#     to the program; from the AppImage: the AppImage file itself)
#   - a start in the picture mode (tools/isolated.sh): Wayland; the AppImage under
#     Wayland and under X11 (KLADDE_ISOLATED_X11=1); no Gtk-CRITICAL
# Usage (host, from app/): sh tools/check-paths41.sh [Kladde-…-x86_64.AppImage]
# Uses the debug build ($CARGO_TARGET_DIR/debug) for the /usr part.
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
cache=${XDG_CACHE_HOME:-$HOME/.cache}
bin=${CARGO_TARGET_DIR:-$cache/kladde-target}/debug
appimage=${1:-}
fails=0
res() {
    if [ "$2" = yes ]; then echo "check-paths41: $1 PASS $3"; else echo "check-paths41: $1 FAIL $3"; fails=$((fails + 1)); fi
}
t=$(mktemp -d "$cache/kladde-tmp/kladde-paths41-$$.XXXXXX")
trap 'rm -rf "$t"' EXIT INT TERM HUP
mkdir -p "$t/root" "$t/config" "$t/data" "$t/cache"
# --- installed below /usr ---------------------------------------------------------
sh packaging/install.sh --destdir "$t/root" --prefix /usr --bindir "$bin" > "$t/install.log" 2>&1
res "usr-install" "$( [ -x "$t/root/usr/bin/kladde-gtk" ] && [ -f "$t/root/usr/share/locale/fr/LC_MESSAGES/kladde.mo" ] && [ -f "$t/root/usr/share/licenses/kladde/THIRD-PARTY-LICENSES.md" ] && echo yes)" "($(tail -1 "$t/install.log"))"
p=$(env -u FLATPAK_ID -u APPIMAGE KLADDE_LANG=fr XDG_CONFIG_HOME="$t/config" XDG_DATA_HOME="$t/data" XDG_CACHE_HOME="$t/cache" "$t/root/usr/bin/kladde" --paths 2>&1)
echo "$p" > "$t/usr-paths.txt"
want() { echo "$p" | grep -qxF "$1"; }
ok=yes
for line in \
    "settings: $t/config/kladde/settings.json" \
    "session: $t/config/kladde/session.json" \
    "data: $t/data/kladde" \
    "cache: $t/cache/kladde" \
    "translations: $t/root/usr/share/locale/fr/LC_MESSAGES/kladde.mo" \
    "mcp-command: $t/root/usr/bin/kladde --mcp" \
    "flatpak: no"; do
    want "$line" || { ok=no; echo "  missing: $line"; }
done
res "usr-paths" "$ok" "$(echo "$p" | tr '\n' ';' | cut -c1-400)"
# a start from the prefix: the picture mode in the isolated session
log=$(KLADDE_LANG=fr timeout --foreground -k5 120 tools/isolated.sh sh -c "\"$t/root/usr/bin/kladde-gtk\" --screenshot \"$t/usr.png\"" 2>&1)
res "usr-start-wayland" "$( [ -s "$t/usr.png" ] && ! echo "$log" | grep -q CRITICAL && echo yes)" "($(echo "$log" | grep -c CRITICAL) CRITICAL)"
# --- the AppImage --------------------------------------------------------------------
if [ -n "$appimage" ]; then
    ai=$(cd "$(dirname "$appimage")" && pwd)/$(basename "$appimage")
    p=$(env -u FLATPAK_ID KLADDE_LANG=fr XDG_CONFIG_HOME="$t/config" XDG_DATA_HOME="$t/data" XDG_CACHE_HOME="$t/cache" timeout --foreground -k5 60 "$ai" --paths 2>&1)
    echo "$p" > "$t/appimage-paths.txt"
    ok=yes
    for line in "settings: $t/config/kladde/settings.json" "data: $t/data/kladde" "appimage: $ai" "mcp-command: $ai --mcp"; do
        echo "$p" | grep -qxF "$line" || { ok=no; echo "  missing: $line"; }
    done
    echo "$p" | grep -q "^translations: /tmp/\.mount_[^/]*/usr/share/locale/fr/LC_MESSAGES/kladde.mo$" || { ok=no; echo "  translations not from the AppImage"; }
    res "appimage-paths" "$ok" "$(echo "$p" | tr '\n' ';' | cut -c1-400)"
    # the MCP bridge through the AppImage (`--mcp` – the command --paths names)
    m=$(echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' | env -u FLATPAK_ID XDG_RUNTIME_DIR="$t/rt" timeout --foreground -k5 30 "$ai" --mcp 2>&1 | head -c 2000)
    # (no editor runs: the bridge of the AppImage says so – it started and looked)
    res "appimage-mcp-bridge-starts" "$(echo "$m" | grep -q "does not answer at $t/rt/" && echo yes)" "($(echo "$m" | head -1 | cut -c1-160))"
    for be in wayland x11; do
        x=""
        [ "$be" = x11 ] && x=1
        log=$(env ${x:+KLADDE_ISOLATED_X11=1} timeout --foreground -k5 180 tools/isolated.sh sh -c "GDK_BACKEND=$be \"$ai\" --screenshot \"$t/ai-$be.png\"" 2>&1)
        echo "$log" > "$t/ai-$be.log"
        res "appimage-start-$be" "$( [ -s "$t/ai-$be.png" ] && ! echo "$log" | grep -q CRITICAL && echo yes)" "($(echo "$log" | grep -c CRITICAL) CRITICAL; $(echo "$log" | grep -v "^isolated" | tail -2 | tr '\n' ' ' | cut -c1-200))"
    done
fi
echo "check-paths41: $fails failures"
[ "$fails" = 0 ]
