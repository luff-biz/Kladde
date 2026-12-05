#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #39: builds Kladde++ into the signed Flatpak repository that the maintainer
# publishes on GitHub Pages (https://luff-biz.github.io/Kladde/repo/, branch
# "stable"; the GNOME runtime comes from Flathub). Nothing is uploaded.
#
#   sh tools/publish-flatpak-repo.sh REPO GPG-HOMEDIR KEY-ID [--out DIR] [--url URL]
#
#   REPO          the OSTree repository (a copy of the gh-pages "repo" folder; made
#                 when missing)
#   GPG-HOMEDIR   the GnuPG folder with the Kladde++ signing key (used only for this)
#   KEY-ID        that key
#   --out DIR     where the bundle, the public key, kladde.flatpakrepo and
#                 app.kladde.Kladde.flatpakref go (default: REPO/../flatpak-out)
#   --url URL     the address of the repository (default https://luff-biz.github.io/Kladde/repo/;
#                 the test uses file://)
#
# Steps: flatpak-builder --default-branch=stable --gpg-sign into REPO;
# flatpak build-update-repo --generate-static-deltas --prune --prune-depth=2 (the
# Pages site stays small); flatpak build-bundle with --repo-url and
# --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo (a bundle from a
# release page adds the repository and gets updates); the .flatpakrepo (remote
# "kladde") and .flatpakref with the public key. Publish REPO and the two files
# on gh-pages (CONTRIBUTING.md).
# The build uses the SDK of this user's Flatpak installation; nothing is installed.
set -eu
[ $# -ge 3 ] || { sed -n '4,16p' "$0" >&2; exit 2; }
repo=$1
gpghome=$2
key=$3
shift 3
url=https://luff-biz.github.io/Kladde/repo/
out=""
while [ $# -gt 0 ]; do
    case "$1" in
        --out) out=$2; shift 2 ;;
        --url) url=$2; shift 2 ;;
        *) echo "publish-flatpak-repo: unknown option $1" >&2; exit 2 ;;
    esac
done
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$repo"
repo=$(cd "$repo" && pwd)
out=${out:-$(dirname "$repo")/flatpak-out}
mkdir -p "$out"
out=$(cd "$out" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case "$cache" in /*) ;; *) cache=$HOME/.cache ;; esac
fp="$cache/kladde-flatpak"
mkdir -p "$fp"
gpg --homedir "$gpghome" --list-secret-keys "$key" > /dev/null || { echo "publish-flatpak-repo: no secret key $key in $gpghome" >&2; exit 2; }

# 1. build into the repository (signed, branch stable)
# (--disable-rofiles-fuse: also in a user namespace without FUSE, e.g. the test)
(cd "$here/flatpak" && flatpak-builder --force-clean --disable-rofiles-fuse --state-dir="$fp/state" \
    --repo="$repo" --default-branch=stable --gpg-sign="$key" --gpg-homedir="$gpghome" \
    "$fp/build-repo" app.kladde.Kladde.json)

# 2. summary, static deltas, old builds pruned (signed)
flatpak build-update-repo --generate-static-deltas --prune --prune-depth=2 \
    --title="Kladde++" --default-branch=stable \
    --gpg-sign="$key" --gpg-homedir="$gpghome" "$repo"

# 3. the public key, the bundle with the repository's address
gpg --homedir "$gpghome" --export "$key" > "$out/kladde.gpg"
b64=$(base64 -w0 < "$out/kladde.gpg")
flatpak build-bundle --repo-url="$url" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    --gpg-keys="$out/kladde.gpg" "$repo" "$out/Kladde-$version.flatpak" app.kladde.Kladde stable

# 4. the files for a click (and for `flatpak remote-add` / `flatpak install`)
cat > "$out/kladde.flatpakrepo" << EOF
[Flatpak Repo]
Title=Kladde++
Url=$url
Homepage=https://github.com/luff-biz/Kladde
Comment=Native GNOME text and code editor inspired by Notepad++
Description=The Flatpak repository of Kladde++ (the GNOME runtime comes from Flathub)
DefaultBranch=stable
GPGKey=$b64
EOF
cat > "$out/app.kladde.Kladde.flatpakref" << EOF
[Flatpak Ref]
Name=app.kladde.Kladde
Branch=stable
Title=Kladde++
Url=$url
SuggestRemoteName=kladde
Homepage=https://github.com/luff-biz/Kladde
RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo
IsRuntime=false
GPGKey=$b64
EOF
echo "publish-flatpak-repo: $repo (branch stable), $out:"
ls -l "$out"
