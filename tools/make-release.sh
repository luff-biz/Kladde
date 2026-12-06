#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: makes every artifact of a release in one output folder – nothing is
# uploaded. Run on the host from app/ (podman rootless for the RPM and the AppImage):
#
#   sh tools/make-release.sh [--ref v0.3.0 | --worktree] [--out DIR] [--fedora 43]
#                            [--only tarballs|rpm|appimage|aur] [--keep-image]
#
#   kladde-V.tar.gz           source (git archive of the tag; --worktree: the files
#                             of the working tree, for tests before a tag exists)
#   kladde-V-vendor.tar.xz    the vendored crates (cargo vendor) – the RPM, the AUR
#                             package and the AppImage build offline with them
#   kladde-V-R.fcNN.src.rpm   SRPM (COPR: copr-cli build lufi77/kladde <srpm>)
#   kladde-V-R.fcNN.x86_64.rpm  built from the SRPM WITHOUT network (podman --network=none)
#   Kladde-V-x86_64.AppImage (+ .zsync)
#   aur/PKGBUILD, aur/.SRCINFO   with the checksums of these tarballs
#   SHA256SUMS
# The tarballs are reproducible: the same ref gives the same bytes (file times of
# the commit, sorted names, owner 0, gzip -n, xz single-threaded).
# The build images (packaging/containers/Containerfile.fedora for the RPM,
# Containerfile.appimage – Debian 13 – for the AppImage, issue #49) are removed at
# the end unless --keep-image.
set -eu
# (every work folder goes at the end – also after an error or a stop)
tmps=""
trap 'for d in $tmps; do rm -rf "$d"; done' EXIT INT TERM HUP
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
ref=""
worktree=0
out=""
fedora=43
only=""
keep=0
while [ $# -gt 0 ]; do
    case "$1" in
        --ref) ref=$2; shift 2 ;;
        --worktree) worktree=1; shift ;;
        --out) out=$2; shift 2 ;;
        --fedora) fedora=$2; shift 2 ;;
        --only) only=$2; shift 2 ;;
        --keep-image) keep=1; shift ;;
        *) echo "make-release: unknown option $1" >&2; exit 2 ;;
    esac
done
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
[ -n "$ref" ] || ref="v$version"
cache=${XDG_CACHE_HOME:-$HOME/.cache}
out=${out:-$cache/kladde-pkg/release-$version}
# (issue #42: the work folders live there – also with --out, also on a first run)
work_root="$cache/kladde-pkg"
mkdir -p "$out" "$work_root"
out=$(cd "$out" && pwd)
want() { [ -z "$only" ] || [ "$only" = "$1" ]; }
# issue #42: cargo of rustup (~/.cargo/bin) or of the system (/usr/bin – COPR's builder)
cargo=${CARGO:-}
if [ -z "$cargo" ]; then
    if [ -x "${CARGO_HOME:-$HOME/.cargo}/bin/cargo" ]; then
        cargo="${CARGO_HOME:-$HOME/.cargo}/bin/cargo"
    else
        cargo=$(command -v cargo) || { echo "make-release: no cargo found (install cargo or rustup)" >&2; exit 2; }
    fi
fi
image="kladde-build-f$fedora"
# issue #49: the AppImage is built on Debian 13 (glibc 2.41), not on Fedora (2.42)
aimage="kladde-appimage-debian13"
name="kladde-$version"
tarball="$out/$name.tar.gz"
vendor="$out/$name-vendor.tar.xz"

if want tarballs || [ ! -f "$tarball" ]; then
    # --- 1. the source tarball -------------------------------------------------
    if [ "$worktree" = 1 ]; then
        epoch=$(git log -1 --format=%ct)
        git ls-files -co --exclude-standard -z \
            | tar --null -T - --sort=name --mtime="@$epoch" --owner=0 --group=0 --numeric-owner \
                  --format=gnu --transform "s,^,$name/," -cf - \
            | gzip -n -9 > "$tarball"
    else
        git rev-parse --verify -q "$ref^{commit}" > /dev/null || { echo "make-release: no ref $ref (a tag v$version, or --worktree)" >&2; exit 2; }
        epoch=$(git log -1 --format=%ct "$ref")
        git archive --format=tar --prefix="$name/" "$ref" | gzip -n -9 > "$tarball"
    fi
    # --- 2. the vendored crates (from the tarball's own Cargo.lock) ----------
    tmp=$(mktemp -d "$work_root/vendor.XXXXXX")
    tmps="$tmps $tmp"
    tar -xzf "$tarball" -C "$tmp"
    # (cargo itself – tools/cargo.sh works in this project's folder)
    "$cargo" vendor --quiet --locked --manifest-path "$tmp/$name/Cargo.toml" "$tmp/$name/vendor" > /dev/null
    [ -d "$tmp/$name/vendor" ] || { echo "make-release: cargo vendor made nothing" >&2; exit 1; }
    (cd "$tmp/$name" && find vendor -print0 | sort -z \
        | tar --null --no-recursion -T - --mtime="@$epoch" --owner=0 --group=0 --numeric-owner --format=gnu -cf - \
        | xz -T1 -9 > "$vendor")
    rm -rf "$tmp"
    echo "make-release: $(basename "$tarball") $(du -h "$tarball" | cut -f1), $(basename "$vendor") $(du -h "$vendor" | cut -f1)"
fi

# --- 3. AUR: PKGBUILD and .SRCINFO with this release's checksums ---------------
if want aur; then
    mkdir -p "$out/aur"
    s1=$(sha256sum "$tarball" | cut -d' ' -f1)
    s2=$(sha256sum "$vendor" | cut -d' ' -f1)
    sed -e "s/^pkgver=.*/pkgver=$version/" -e "s/^pkgrel=.*/pkgrel=1/" \
        -e "/^sha256sums=/,/)/c\\sha256sums=('$s1'\\n            '$s2')" packaging/aur/PKGBUILD > "$out/aur/PKGBUILD"
    sh packaging/aur/srcinfo.sh "$out/aur/PKGBUILD" > "$out/aur/.SRCINFO"
fi

build_image() {
    podman image exists "$image" || podman build -q --build-arg FEDORA="$fedora" -t "$image" -f packaging/containers/Containerfile.fedora packaging/containers > /dev/null
}

# --- 4. SRPM and RPM (the RPM built from the SRPM without network) --------------
# (issue #46: the version of Cargo.toml, the %changelog generated from CHANGELOG.md –
# an entry for this version too when it is not released yet)
if [ -z "${epoch:-}" ]; then
    if [ "$worktree" = 1 ]; then epoch=$(git log -1 --format=%ct); else epoch=$(git log -1 --format=%ct "$ref" 2>/dev/null || git log -1 --format=%ct); fi
fi
spec_for() {
    python3 tools/rpm-changelog.py packaging/rpm/kladde.spec --version "$version" --epoch "$epoch" \
        | sed "s/^Version:.*/Version:        $version/"
}
if [ "$only" = srpm ]; then
    # only the SRPM, with this system's rpmbuild (COPR: .copr/Makefile – no podman there)
    work=$(mktemp -d "$work_root/srpm.XXXXXX")
    tmps="$tmps $work"
    mkdir -p "$work/SOURCES" "$work/SPECS" "$work/SRPMS"
    cp "$tarball" "$vendor" "$work/SOURCES/"
    spec_for > "$work/SPECS/kladde.spec"
    rpmbuild -bs --define "_topdir $work" "$work/SPECS/kladde.spec" > /dev/null
    cp "$work"/SRPMS/*.src.rpm "$out/"
    rm -rf "$work"
fi
if want rpm; then
    build_image
    work=$(mktemp -d "$work_root/rpm.XXXXXX")
    tmps="$tmps $work"
    mkdir -p "$work/SOURCES" "$work/SPECS" "$work/SRPMS" "$work/RPMS"
    cp "$tarball" "$vendor" "$work/SOURCES/"
    spec_for > "$work/SPECS/kladde.spec"
    podman run --rm --network=none -v "$work:/w:Z" "$image" \
        rpmbuild -bs --define "_topdir /w" /w/SPECS/kladde.spec > /dev/null
    podman run --rm --network=none -v "$work:/w:Z" "$image" \
        sh -c 'rpmbuild --rebuild --define "_topdir /w" /w/SRPMS/*.src.rpm > /w/rpmbuild.log 2>&1 || { tail -40 /w/rpmbuild.log; exit 1; }'
    cp "$work"/SRPMS/*.src.rpm "$out/"
    find "$work/RPMS" -name '*.rpm' ! -name '*debug*' -exec cp {} "$out/" \;
    rm -rf "$work"
fi

# --- 5. AppImage (+ zsync) -----------------------------------------------------
if want appimage; then
    podman image exists "$aimage" || podman build -q -t "$aimage" -f packaging/containers/Containerfile.appimage packaging/containers > /dev/null
    work=$(mktemp -d "$work_root/appimage.XXXXXX")
    tmps="$tmps $work"
    cp "$tarball" "$vendor" "$work/"
    podman run --rm -v "$work:/w:Z" -v "$here/packaging/appimage:/recipe:ro,Z" -e TMPDIR=/w "$aimage" \
        sh /recipe/build-appimage.sh "/w/$name.tar.gz" "/w/$name-vendor.tar.xz" /w/out > "$out/appimage.log" 2>&1 \
        || { tail -30 "$out/appimage.log"; exit 1; }
    cp "$work"/out/Kladde-* "$out/"
    rm -rf "$work"
fi

if [ "$keep" != 1 ]; then
    for i in "$image" "$aimage"; do
        podman image exists "$i" && podman rmi -f "$i" > /dev/null || true
    done
fi
(cd "$out" && find . -maxdepth 1 -type f \( -name '*.tar.*' -o -name '*.rpm' -o -name '*.AppImage' -o -name '*.zsync' \) | sort | sed 's,^\./,,' | xargs -r sha256sum > SHA256SUMS)
echo "make-release: done – $out"
ls -l "$out"
