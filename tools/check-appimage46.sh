#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #46: what the AppImage takes from the system, and its start hooks.
#   - the start hooks (apprun-hooks) force neither X11 (GDK_BACKEND=x11) nor a theme
#     (GTK_THEME): the style of the system applies
#   - in a bare fedora container (rootless podman, nothing installed): every library
#     the program and its bundled libraries need that is neither in the AppImage nor
#     in the container ("not found" of ldd), and the GL libraries GTK loads at run
#     time (libEGL.so.1, libGLESv2.so.2) when the AppImage leaves them out – README.md
#     and README.de.md name each of them
#   - the newest glibc version any file of the AppImage asks for (the system's C
#     library is never bundled) – both READMEs name it
# Usage (host, from app/): sh tools/check-appimage46.sh Kladde-…-x86_64.AppImage [--fedora 43]
# Lines "check-appimage46: NAME PASS|FAIL detail"; the container goes at its end (--rm).
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
ai=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
fedora=43
[ "${1:-}" = --fedora ] && fedora=$2
fails=0
res() {
    if [ "$2" = yes ]; then echo "check-appimage46: $1 PASS $3"; else echo "check-appimage46: $1 FAIL $3"; fails=$((fails + 1)); fi
}
log=$(podman run --rm --network=none -v "$ai:/a/Kladde.AppImage:ro,Z" "registry.fedoraproject.org/fedora:$fedora" sh -c '
    cd /tmp && /a/Kladde.AppImage --appimage-extract > /dev/null 2>&1 || { echo "RESULT extract no"; exit 0; }
    r=/tmp/squashfs-root
    echo "RESULT extract yes"
    echo "RESULT hooks $(grep -l -e "GDK_BACKEND=x11" -e "GTK_THEME" $r/apprun-hooks/*.sh 2>/dev/null | xargs -r -n1 basename | tr "\n" " ")"
    # every ELF file of the AppImage, with its own libraries first
    find $r/usr -type f \( -name "*.so*" -o -path "*/bin/*" \) | while read -r f; do
        head -c 4 "$f" | grep -q "ELF" || continue
        LD_LIBRARY_PATH=$r/usr/lib:$r/usr/lib64 ldd "$f" 2>/dev/null | sed -n "s/^[[:space:]]*\([^ ]*\) => not found.*/\1/p"
    done | sort -u | sed "s/^/RESULT missing /"
    echo "RESULT glibc $(find $r/usr -type f -exec grep -aoh "GLIBC_2\.[0-9]*" {} + 2>/dev/null | sort -u -t. -k2,2n | tail -1 | sed "s/GLIBC_//")"
    for l in libEGL.so.1 libGLESv2.so.2; do
        if ! find $r/usr -name "$l" | grep -q .; then
            ldconfig -p | grep -q "$l" || echo "RESULT missing $l"
        fi
    done
' 2>&1)
r() { echo "$log" | sed -n "s/^RESULT $1 //p"; }
res extract "$( [ "$(r extract)" = yes ] && echo yes)" ""
hooks=$(r hooks | sed 's/ *$//')
res hooks-force-neither-x11-nor-a-theme "$( [ -z "$hooks" ] && echo yes)" "(${hooks:-none})"
missing=$(r missing | sort -u | tr '\n' ' ' | sed 's/ *$//')
echo "check-appimage46: (from the system in a bare fedora:$fedora: ${missing:-nothing})"
undoc=""
for l in $missing; do
    grep -q "\`$l\`" "$here/README.md" && grep -q "\`$l\`" "$here/README.de.md" || undoc="$undoc $l"
done
glibc=$(r glibc)
res readme-names-the-glibc-version "$( [ -n "$glibc" ] && grep -q "glibc $glibc or newer" "$here/README.md" && grep -q "glibc $glibc oder neuer" "$here/README.de.md" && echo yes)" "(glibc $glibc)"
res readme-names-what-the-appimage-needs "$( [ -z "$undoc" ] && echo yes)" "(${undoc:+not named:}${undoc:-all named})"
echo "check-appimage46: $fails failures"
[ "$fails" = 0 ]
