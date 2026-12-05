#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #42: COPR's "make srpm" exactly as COPR runs it – in a fresh fedora
# container (rootless podman, network on like COPR's SRPM step), as root, in a
# plain git checkout, cargo from dnf:
#     make -f .copr/Makefile srpm outdir=/out spec=/src/packaging/rpm/kladde.spec
# then the SRPM is rebuilt WITHOUT network (podman --network=none) in the build
# image (packaging/containers/Containerfile.fedora), as COPR builds the RPM.
# Usage (host, from app/): sh tools/check-copr42.sh [REF | --worktree] [--fedora 43]
#   REF (default HEAD): a commit/tag; --worktree: the files of the working tree
# Lines "check-copr42: NAME PASS|FAIL"; containers go at their end (--rm), the
# build image when this script made it, the work folder on exit.
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
ref=HEAD
fedora=43
while [ $# -gt 0 ]; do
    case "$1" in
        --fedora) fedora=$2; shift 2 ;;
        *) ref=$1; shift ;;
    esac
done
cache=${XDG_CACHE_HOME:-$HOME/.cache}
mkdir -p "$cache/kladde-pkg"
t=$(mktemp -d "$cache/kladde-pkg/copr42.XXXXXX")
trap 'rm -rf "$t"' EXIT INT TERM HUP
fails=0
res() {
    if [ "$2" = yes ]; then echo "check-copr42: $1 PASS $3"; else echo "check-copr42: $1 FAIL $3"; fails=$((fails + 1)); fi
}
# the checkout COPR would clone: one commit, nothing else of this repository
mkdir -p "$t/src" "$t/out"
if [ "$ref" = --worktree ]; then
    git ls-files -co --exclude-standard -z | tar --null -T - -cf - | tar -xf - -C "$t/src"
else
    git archive "$ref" | tar -xf - -C "$t/src"
fi
(cd "$t/src" && git init -q && git add -A && git -c user.name="check-copr42" -c user.email="check@invalid" commit -q -m "checkout for check-copr42")
# 1. make srpm in a fresh fedora (as root, like COPR's builder)
podman run --rm -v "$t/src:/src:Z" -v "$t/out:/out:Z" -w /src "registry.fedoraproject.org/fedora:$fedora" sh -c '
    dnf -y -q install make git > /dev/null 2>&1
    make -f .copr/Makefile srpm outdir=/out spec=/src/packaging/rpm/kladde.spec
' > "$t/make-srpm.log" 2>&1
srpm=$(ls "$t"/out/kladde-*.src.rpm 2>/dev/null | head -1)
res "$fedora-make-srpm" "$( [ -n "$srpm" ] && echo yes)" "($(basename "${srpm:-none}"); $(grep -v '^\s*$' "$t/make-srpm.log" | tail -2 | tr '\n' ' ' | cut -c1-220))"
[ -n "$srpm" ] || { echo "check-copr42: $fails failures"; exit 1; }
files=$(rpm -qpl "$srpm" 2>/dev/null)
res "$fedora-srpm-carries-the-vendored-crates" "$(echo "$files" | grep -q -- "-vendor.tar.xz$" && echo "$files" | grep -q "^kladde-.*\.tar\.gz$" && echo yes)" "($(echo "$files" | tr '\n' ' '))"
# 2. the RPM from the SRPM without network
image="kladde-build-f$fedora"
made=""
if ! podman image exists "$image"; then
    podman build -q --build-arg FEDORA="$fedora" -t "$image" -f packaging/containers/Containerfile.fedora packaging/containers > /dev/null && made=1
fi
podman run --rm --network=none -v "$t/out:/w:Z" "$image" sh -c \
    "rpmbuild --rebuild --define '_topdir /w/top' /w/$(basename "$srpm") > /w/rebuild.log 2>&1"
rpm=$(find "$t/out/top/RPMS" -name 'kladde-*.rpm' ! -name '*debug*' 2>/dev/null | head -1)
res "$fedora-offline-rebuild" "$( [ -n "$rpm" ] && echo yes)" "($(basename "${rpm:-none}"); $(tail -2 "$t/out/rebuild.log" 2>/dev/null | tr '\n' ' ' | cut -c1-200))"
[ -n "$made" ] && podman rmi -f "$image" > /dev/null 2>&1
echo "check-copr42: $fails failures"
[ "$fails" = 0 ]
