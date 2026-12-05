#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #41: checks the RPM and the AUR package in rootless podman containers –
# nothing is installed on this system. Run on the host from app/ after
#   sh tools/make-release.sh --worktree --out DIR   (or --ref vX.Y.Z)
#
#   sh tools/check-packages41.sh DIR [rpm43] [rpm45] [aur]      (default: all three)
#
# Fedora (43, 45):
#   - the SRPM is rebuilt WITHOUT network (podman --network=none) in the build image,
#     also as release 2 (--define "kladde_release 2") for the upgrade check
#   - rpmlint on the SRPM and the RPM
#   - in a fresh fedora container: `dnf copr enable lufi77/kladde` writes the reference
#     repo file; then the RPM is installed: the same file, owned by the package
#   - kladde --version, kladde-gtk --paths (translations from /usr/share/locale),
#     a start in the picture mode under Xvfb (headless) gives a picture
#   - dnf upgrade finds release 2 in a local repository
#   - dnf remove: an unchanged repo file goes; a changed one stays as it was
#   - COPR enabled by hand first, then the RPM: one repo, no .rpmnew
# Arch: makepkg builds and installs the package; makepkg --printsrcinfo equals the
# .SRCINFO of make-release.sh.
# Lines "check-packages41: NAME PASS|FAIL detail". Containers go at their end
# (--rm), the build images this script made at the end of the run.
set -u
# (every work folder goes at the end – also after an error or a stop)
tmps=""
trap 'for d in $tmps; do rm -rf "$d"; done' EXIT INT TERM HUP
out=$(cd "$1" && pwd) || exit 2
shift
parts=${*:-"rpm43 rpm45 aur"}
here=$(cd "$(dirname "$0")/.." && pwd)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
fails=0
res() {
    if [ "$2" = yes ]; then echo "check-packages41: $1 PASS $3"; else echo "check-packages41: $1 FAIL $3"; fails=$((fails + 1)); fi
}
made_images=""
srpm=$(ls "$out"/kladde-*.src.rpm 2>/dev/null | head -1)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)

fedora() {
    rel=$1
    image="kladde-build-f$rel"
    if ! podman image exists "$image"; then
        podman build -q --build-arg FEDORA="$rel" -t "$image" -f "$here/packaging/containers/Containerfile.fedora" "$here/packaging/containers" > /dev/null || { res "$rel-build-image" no ""; return; }
        made_images="$made_images $image"
    fi
    work=$(mktemp -d "$cache/kladde-pkg/check-f$rel.XXXXXX")
    tmps="$tmps $work"
    mkdir -p "$work/r1" "$work/r2"
    cp "$srpm" "$work/"
    # 1. rebuilt without network, release 1 and 2
    for r in 1 2; do
        podman run --rm --network=none -v "$work:/w:Z" "$image" sh -c "
            rpmbuild --rebuild --define '_topdir /w/top$r' --define 'kladde_release $r' /w/$(basename "$srpm") > /w/build$r.log 2>&1 \
            && find /w/top$r/RPMS -name '*.rpm' ! -name '*debug*' -exec cp {} /w/r$r/ \;"
    done
    rpm1=$(ls "$work"/r1/kladde-*.rpm 2>/dev/null | head -1)
    rpm2=$(ls "$work"/r2/kladde-*.rpm 2>/dev/null | head -1)
    res "$rel-offline-rebuild" "$( [ -n "$rpm1" ] && [ -n "$rpm2" ] && echo yes)" "($(basename "${rpm1:-none}"), $(basename "${rpm2:-none}"); log $(tail -2 "$work/build1.log" | tr '\n' ' ' | cut -c1-200))"
    [ -n "$rpm1" ] || { cp "$work/build1.log" "$out/build-f$rel.log"; return; }
    # 2. rpmlint (an rpmlintrc next to the spec would list accepted warnings)
    lint=$(podman run --rm --network=none -v "$work:/w:Z" "$image" sh -c "rpmlint /w/$(basename "$srpm") /w/r1/$(basename "$rpm1") 2>&1")
    echo "$lint" > "$out/rpmlint-f$rel.txt"
    summary=$(echo "$lint" | tail -1)
    res "$rel-rpmlint-no-errors" "$(echo "$summary" | grep -q " 0 errors" && echo yes)" "($summary; full: rpmlint-f$rel.txt)"
    # 3. install, run, upgrade, remove – in a fresh Fedora (network: its dependencies)
    log=$(podman run --rm -v "$work:/w:Z" "registry.fedoraproject.org/fedora:$rel" sh -c '
        set -u
        repo=/etc/yum.repos.d/_copr:copr.fedorainfracloud.org:lufi77:kladde.repo
        say() { echo "RESULT $1 $2"; }
        dnf -q -y install dnf5-plugins createrepo_c xorg-x11-server-Xvfb > /dev/null 2>&1
        # (the container image installs only C.utf8 translations of every package)
        rm -f /etc/rpm/macros.image-language-conf
        dnf -q -y copr enable lufi77/kladde > /dev/null 2>&1 && cp "$repo" /tmp/ref.repo && rm -f "$repo"
        dnf -q -y install /w/r1/'"$(basename "$rpm1")"' > /tmp/install.log 2>&1 || { tail -5 /tmp/install.log; say install no; exit 0; }
        say install yes
        cmp -s "$repo" /tmp/ref.repo && rpm -qf "$repo" | grep -q "^kladde-" && say repo-file-same-as-copr-enable yes || say repo-file-same-as-copr-enable no
        say version "$(kladde --version)"
        say version-gtk "$(kladde-gtk --version)"
        KLADDE_LANG=fr kladde-gtk --paths > /tmp/paths.txt
        grep -q "^translations: /usr/share/locale/fr/LC_MESSAGES/kladde.mo$" /tmp/paths.txt && grep -q "^mcp-command: /usr/bin/kladde --mcp$" /tmp/paths.txt && grep -q "^settings: /root/.config/kladde/settings.json$" /tmp/paths.txt && say paths yes || { cat /tmp/paths.txt; say paths no; }
        # (no GPU and no GLES in the bare container: the software renderer)
        GSK_RENDERER=cairo GDK_BACKEND=x11 timeout 60 xvfb-run -a -s "-screen 0 1280x800x24" kladde-gtk --screenshot /tmp/shot.png > /tmp/start.log 2>&1
        [ -s /tmp/shot.png ] && say headless-start yes || { tail -5 /tmp/start.log; say headless-start no; }
        grep -c "CRITICAL" /tmp/start.log | sed "s/^/RESULT criticals /"
        mkdir /tmp/local && cp /w/r2/*.rpm /tmp/local/ && createrepo_c -q /tmp/local
        dnf -q -y upgrade --repofrompath=local,/tmp/local --setopt=local.gpgcheck=0 kladde > /tmp/up.log 2>&1
        say upgrade "$(rpm -q --qf "%{RELEASE}" kladde)"
        dnf -q -y remove kladde > /dev/null 2>&1
        [ ! -e "$repo" ] && say remove-unchanged-repo-goes yes || say remove-unchanged-repo-goes no
        dnf -q -y install /w/r1/'"$(basename "$rpm1")"' > /dev/null 2>&1
        sed -i "s/^enabled=1/enabled=0/" "$repo"
        dnf -q -y remove kladde > /dev/null 2>&1
        grep -q "^enabled=0" "$repo" 2>/dev/null && say remove-changed-repo-stays yes || say remove-changed-repo-stays no
        rm -f "$repo" "$repo.rpmsave"
        dnf -q -y copr enable lufi77/kladde > /dev/null 2>&1
        dnf -q -y install /w/r1/'"$(basename "$rpm1")"' > /dev/null 2>&1
        n=$(grep -h "^\[copr:copr.fedorainfracloud.org:lufi77:kladde\]" /etc/yum.repos.d/*.repo | wc -l)
        [ "$n" = 1 ] && [ ! -e "$repo.rpmnew" ] && say copr-first-no-duplicate yes || say copr-first-no-duplicate "no ($n sections)"
    ' 2>&1)
    echo "$log" > "$out/install-f$rel.txt"
    r() { echo "$log" | sed -n "s/^RESULT $1 //p" | head -1; }
    for k in install repo-file-same-as-copr-enable paths headless-start remove-unchanged-repo-goes remove-changed-repo-stays copr-first-no-duplicate; do
        res "$rel-$k" "$( [ "$(r "$k")" = yes ] && echo yes)" "$(r "$k")"
    done
    res "$rel-version" "$( [ "$(r version)" = "kladde $version" ] && [ "$(r version-gtk)" = "kladde $version" ] && echo yes)" "($(r version) / $(r version-gtk))"
    res "$rel-no-gtk-critical" "$( [ "$(r criticals)" = 0 ] && echo yes)" "($(r criticals))"
    res "$rel-dnf-upgrade-finds-release-2" "$(r upgrade | grep -q "^2\." && echo yes)" "(release after upgrade: $(r upgrade))"
    rm -rf "$work"
}

aur() {
    work=$(mktemp -d "$cache/kladde-pkg/check-aur.XXXXXX")
    tmps="$tmps $work"
    cp "$out"/kladde-*.tar.gz "$out"/kladde-*-vendor.tar.xz "$out/aur/PKGBUILD" "$out/aur/.SRCINFO" "$work/"
    log=$(podman run --rm -v "$work:/w:Z" docker.io/library/archlinux:latest sh -c '
        say() { echo "RESULT $1 $2"; }
        pacman -Syu --noconfirm --needed base-devel rust gtk4 libadwaita gtksourceview5 libspelling gettext > /tmp/pacman.log 2>&1 || { tail -5 /tmp/pacman.log; say deps no; exit 0; }
        useradd -m builder && cp -r /w /home/builder/pkg && chown -R builder /home/builder/pkg
        su builder -c "cd /home/builder/pkg && makepkg -f --noconfirm > /tmp/makepkg.log 2>&1" || { tail -15 /tmp/makepkg.log; say makepkg no; exit 0; }
        say makepkg yes
        su builder -c "cd /home/builder/pkg && makepkg --printsrcinfo" > /tmp/srcinfo
        cmp -s /tmp/srcinfo /home/builder/pkg/.SRCINFO && say srcinfo-same yes || { diff /tmp/srcinfo /home/builder/pkg/.SRCINFO | head; say srcinfo-same no; }
        # (the container image installs no translations at all: NoExtract usr/share/locale/*)
        sed -i "/^NoExtract/d" /etc/pacman.conf
        pacman -U --noconfirm /home/builder/pkg/kladde-*.pkg.tar.zst > /dev/null 2>&1 && say install yes || say install no
        say version "$(kladde --version)"
        KLADDE_LANG=fr kladde-gtk --paths > /tmp/paths.txt
        grep -q "^translations: /usr/share/locale/fr/LC_MESSAGES/kladde.mo$" /tmp/paths.txt && grep -q "^mcp-command: /usr/bin/kladde --mcp$" /tmp/paths.txt && say paths yes || { cat /tmp/paths.txt; say paths no; }
        [ -f /usr/share/licenses/kladde/THIRD-PARTY-LICENSES.md ] && [ -f /usr/share/applications/app.kladde.Kladde.desktop ] && say files yes || say files no
    ' 2>&1)
    echo "$log" > "$out/install-aur.txt"
    r() { echo "$log" | sed -n "s/^RESULT $1 //p" | head -1; }
    for k in makepkg srcinfo-same install paths files; do
        res "aur-$k" "$( [ "$(r "$k")" = yes ] && echo yes)" "$(r "$k")"
    done
    res "aur-version" "$( [ "$(r version)" = "kladde $version" ] && echo yes)" "($(r version))"
    rm -rf "$work"
}

for p in $parts; do
    case $p in
        rpm43) fedora 43 ;;
        rpm45) fedora 45 ;;
        aur) aur ;;
    esac
done
for i in $made_images; do podman rmi -f "$i" > /dev/null 2>&1; done
echo "check-packages41: $fails failures"
[ "$fails" = 0 ]
