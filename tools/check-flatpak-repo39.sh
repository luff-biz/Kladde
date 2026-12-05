#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #39: tools/publish-flatpak-repo.sh with a THROWAWAY key into a local
# repository (file://), installed into Flatpak folders of its own
# (FLATPAK_USER_DIR) – never the real installation:
#   - remote-add with the public key + install --no-deps works (branch stable)
#   - the .flatpakrepo (remote "kladde") and the .flatpakref (SuggestRemoteName
#     kladde) install the app; the bundle brings the repository's address
#   - with the WRONG key the signature check fails and nothing is installed
#   - the summary is signed, static deltas exist
# Runs in its own user and mount namespaces: a tmpfs over /run/user/UID takes the
# gpg-agent sockets (never the real runtime folder); everything goes at the end.
# Usage (host, from app/): sh tools/check-flatpak-repo39.sh
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
mkdir -p "$cache/kladde-pkg"
t=$(mktemp -d "$cache/kladde-pkg/fprepo39.XXXXXX")
trap 'rm -rf "$t"' EXIT INT TERM HUP
uid=$(id -u)
gid=$(id -g)
cat > "$t/inner.sh" << 'INNER'
    set -u
    here=$1; t=$2; uid=$3
    export XDG_RUNTIME_DIR="/run/user/$uid"
    unset DBUS_SESSION_BUS_ADDRESS
    fails=0
    res() { if [ "$2" = yes ]; then echo "check-flatpak-repo39: $1 PASS $3"; else echo "check-flatpak-repo39: $1 FAIL $3"; fails=$((fails + 1)); fi; }
    mkkey() { mkdir -m 700 "$1"; gpg --homedir "$1" --batch --passphrase "" --quick-gen-key "$2" ed25519 sign 1d > /dev/null 2>&1; gpg --homedir "$1" --list-keys --with-colons | awk -F: "/^fpr/ {print \$10; exit}"; }
    key=$(mkkey "$t/gnupg" "Kladde++ throwaway test key <test@invalid>")
    wrong=$(mkkey "$t/gnupg-wrong" "Some other key <other@invalid>")
    gpg --homedir "$t/gnupg-wrong" --export "$wrong" > "$t/wrong.gpg"
    sh "$here/tools/publish-flatpak-repo.sh" "$t/repo" "$t/gnupg" "$key" --out "$t/out" --url "file://$t/repo/" > "$t/publish.log" 2>&1
    res publish "$( [ -f "$t/out/kladde.flatpakrepo" ] && echo yes)" "($(tail -1 "$t/publish.log"))"
    refs=$(ostree --repo="$t/repo" refs 2>/dev/null)
    res stable-branch "$(echo "$refs" | grep -q "^app/app.kladde.Kladde/[a-z0-9_]*/stable$" && echo yes)" "($(echo "$refs" | tr "\n" " "))"
    res summary-signed "$( [ -s "$t/repo/summary.sig" ] && echo yes)" ""
    res static-deltas "$( [ -n "$(ls "$t/repo/deltas" 2>/dev/null)" ] && echo yes)" ""
    grep -q -- "--prune-depth=2" "$here/tools/publish-flatpak-repo.sh" && grep -q -- "--generate-static-deltas" "$here/tools/publish-flatpak-repo.sh"
    # 1. remote with the right key: installs
    export FLATPAK_USER_DIR="$t/fp1"
    flatpak --user remote-add --gpg-import="$t/out/kladde.gpg" kladde "file://$t/repo/" > /dev/null 2>&1
    flatpak --user install -y --noninteractive --no-deps kladde app.kladde.Kladde > "$t/i1.log" 2>&1
    res install-with-key "$(flatpak --user info app.kladde.Kladde 2>/dev/null | grep -q "stable" && echo yes)" "($(tail -1 "$t/i1.log"))"
    # 2. the wrong key: the signature check fails, nothing installed
    export FLATPAK_USER_DIR="$t/fp2"
    flatpak --user remote-add --gpg-import="$t/wrong.gpg" kladde "file://$t/repo/" > /dev/null 2>&1
    flatpak --user install -y --noninteractive --no-deps kladde app.kladde.Kladde > "$t/i2.log" 2>&1
    rc=$?
    res wrong-key-refused "$( [ -s "$t/repo/summary.sig" ] && [ $rc != 0 ] && ! flatpak --user info app.kladde.Kladde > /dev/null 2>&1 && grep -qi "gpg\|signature" "$t/i2.log" && echo yes)" "(exit $rc: $(grep -i "gpg\|signature" "$t/i2.log" | head -1 | cut -c1-160))"
    # 3. the .flatpakrepo: remote "kladde"
    export FLATPAK_USER_DIR="$t/fp3"
    flatpak --user remote-add kladde "$t/out/kladde.flatpakrepo" > /dev/null 2>&1
    flatpak --user install -y --noninteractive --no-deps kladde app.kladde.Kladde > "$t/i3.log" 2>&1
    res flatpakrepo "$( [ "$(flatpak --user info --show-origin app.kladde.Kladde 2>/dev/null)" = kladde ] && echo yes)" "($(tail -1 "$t/i3.log"))"
    # 4. the .flatpakref: SuggestRemoteName kladde
    export FLATPAK_USER_DIR="$t/fp4"
    flatpak --user install -y --noninteractive --no-deps "$t/out/app.kladde.Kladde.flatpakref" > "$t/i4.log" 2>&1
    res flatpakref "$( [ "$(flatpak --user info --show-origin app.kladde.Kladde 2>/dev/null)" = kladde ] && echo yes)" "($(tail -1 "$t/i4.log"))"
    # 5. the bundle: installs and knows the repository (updates come from there)
    export FLATPAK_USER_DIR="$t/fp5"
    flatpak --user install -y --noninteractive --no-deps --bundle "$t/out/"Kladde-*.flatpak > "$t/i5.log" 2>&1
    origin=$(flatpak --user info --show-origin app.kladde.Kladde 2>/dev/null)
    rurl=$(flatpak --user remote-list --columns=name,url 2>/dev/null | awk -v o="$origin" "\$1 == o {print \$2}")
    res bundle-knows-the-repository "$( [ -n "$origin" ] && [ "$rurl" = "file://$t/repo/" ] && echo yes)" "(origin $origin → $rurl)"
    gpgconf --homedir "$t/gnupg" --kill all 2>/dev/null
    gpgconf --homedir "$t/gnupg-wrong" --kill all 2>/dev/null
    echo "check-flatpak-repo39: $fails failures"
    [ "$fails" = 0 ]
INNER
# outer namespace: root there may mount the tmpfs; the inner one is this user again
unshare --user --map-root-user --mount sh -c '
    mount -t tmpfs -o mode=700,uid=0,gid=0 kladde-rt39 "/run/user/$3" || exit 1
    exec unshare --user --map-user="$3" --map-group="$4" sh "$2/inner.sh" "$1" "$2" "$3"
' sh "$here" "$t" "$uid" "$gid"
