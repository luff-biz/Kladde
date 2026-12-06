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
#   - issue #49, --start IMAGE (more than once): the AppImage starts in a fresh
#     container of IMAGE (debian:trixie, ubuntu:24.04 …) that has only the packages
#     README.md names for Debian/Ubuntu: --version, and a picture in the picture
#     mode under Xvfb (X11) without Gtk-CRITICAL. Network: the packages.
# Usage (host, from app/): sh tools/check-appimage46.sh Kladde-…-x86_64.AppImage [--fedora 43] [--start IMAGE]…
# Lines "check-appimage46: NAME PASS|FAIL detail"; the containers go at their end (--rm),
# base images this run pulled at the end of the run.
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
ai=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
shift
fedora=43
starts=""
while [ $# -gt 0 ]; do
    case "$1" in
        --fedora) fedora=$2; shift 2 ;;
        --start) starts="$starts $2"; shift 2 ;;
        *) shift ;;
    esac
done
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
# issue #49: the start in other distributions, with the packages of the README
# (the Debian/Ubuntu names of its list, plus Xvfb for the picture)
debs=$(sed -n '/^### AppImage/,/^### Flatpak/p' "$here/README.md" | tr '\n' ' ' | grep -o "Debian/Ubuntu: *\`[^\`]*\`" | sed 's/.*`\(.*\)`/\1/' | tr '\n' ' ')
pulled=""
for img in $starts; do
    podman image exists "$img" || pulled="$pulled $img"
    slog=$(podman run --rm -v "$ai:/a/Kladde.AppImage:ro,Z" -e DEBS="$debs" "$img" sh -c '
        export DEBIAN_FRONTEND=noninteractive
        apt-get -qq update > /dev/null 2>&1
        apt-get -qq install -y --no-install-recommends $DEBS xvfb xauth > /tmp/apt.log 2>&1 || { tail -3 /tmp/apt.log; echo "RESULT apt no"; exit 0; }
        echo "RESULT glibc $(ldd --version | head -1 | grep -o "[0-9.]*$")"
        echo "RESULT version $(/a/Kladde.AppImage --appimage-extract-and-run --version 2>&1 | tail -1)"
        export HOME=/tmp/h XDG_RUNTIME_DIR=/tmp/rt KLADDE_TEST_NO_LAUNCH=1 GSK_RENDERER=cairo GDK_BACKEND=x11
        mkdir -p $HOME /tmp/rt && chmod 700 /tmp/rt
        timeout 90 xvfb-run -a -s "-screen 0 1280x800x24" /a/Kladde.AppImage --appimage-extract-and-run --screenshot /tmp/shot.png > /tmp/run.log 2>&1
        [ -s /tmp/shot.png ] && echo "RESULT picture yes" || { tail -5 /tmp/run.log; echo "RESULT picture no"; }
        echo "RESULT criticals $(grep -c CRITICAL /tmp/run.log)"
    ' 2>&1)
    sr() { echo "$slog" | sed -n "s/^RESULT $1 //p" | head -1; }
    name=$(echo "$img" | sed 's,.*/,,; s/:/-/')
    ok=yes
    [ "$(sr picture)" = yes ] && [ "$(sr criticals)" = 0 ] && echo "$(sr version)" | grep -q "^kladde [0-9]" || ok=no
    res "starts-in-$name" "$ok" "(glibc $(sr glibc); $(sr version); picture $(sr picture); $(sr criticals) CRITICAL$( [ "$ok" = no ] && echo "; $(echo "$slog" | grep -v '^RESULT' | tail -3 | tr '\n' ' ' | cut -c1-300)"))"
done
for img in $pulled; do podman rmi "$img" > /dev/null 2>&1; done
echo "check-appimage46: $fails failures"
[ "$fails" = 0 ]
