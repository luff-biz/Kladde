#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #17: tools/gen_appdata.py takes version and release date from ONE source
# (Cargo.toml, CHANGELOG.md), refuses unknown arguments and never rewrites the
# files then. Runs on a copy in the cache folder (the project stays untouched).
# Usage (from app/): sh tools/check-appdata37.sh [project root, default .]
set -u
root=$(cd "${1:-.}" && pwd) || exit 1
cache=${XDG_CACHE_HOME:-$HOME/.cache}
w=$(mktemp -d "$cache/kladde-tmp/kladde-appdata-$$.XXXXXX") || exit 1
trap 'rm -rf "$w"' EXIT INT TERM HUP
mkdir -p "$w/tools" "$w/data" "$w/po"
cp "$root/tools/gen_appdata.py" "$w/tools/"
cp "$root/Cargo.toml" "$root/CHANGELOG.md" "$w/"
cp "$root/po/LINGUAS" "$w/po/"
cp "$root/data/app.kladde.Kladde.metainfo.xml" "$root/data/app.kladde.Kladde.desktop" "$w/data/"
ok=0; all=0
t() { all=$((all + 1)); if [ "$2" = yes ]; then ok=$((ok + 1)); echo "  ok   $1"; else echo "  FAIL $1"; fi; }
sums() { cat "$w/data/app.kladde.Kladde.metainfo.xml" "$w/data/app.kladde.Kladde.desktop" | sha256sum; }
cd "$w" || exit 1
t "17-committed-files-are-up-to-date (gen_appdata.py --check)" "$(python3 tools/gen_appdata.py --check > /dev/null 2>&1 && echo yes || echo no)"
version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -1)
date=$(sed -n "s/^## $version [–-] \([0-9-]*\).*/\1/p" CHANGELOG.md | head -1)
t "17-release-in-metainfo-is-cargo-version-and-changelog-date ($version, $date)" "$(grep -q "<release version=\"$version\" date=\"$date\">" data/app.kladde.Kladde.metainfo.xml && echo yes || echo no)"
before=$(sums)
python3 tools/gen_appdata.py --bogus > /dev/null 2>&1
rc=$?
t "17-unknown-argument-is-refused (exit $rc)" "$([ "$rc" -ne 0 ] && echo yes || echo no)"
t "17-unknown-argument-writes-nothing" "$([ "$(sums)" = "$before" ] && echo yes || echo no)"
# a changed date in the CHANGELOG is what the generated metainfo then says
sed -i "s/^## $version [–-] $date/## $version – 2099-01-02/" CHANGELOG.md
python3 tools/gen_appdata.py > /dev/null 2>&1
t "17-the-date-comes-from-the-changelog" "$(grep -q "<release version=\"$version\" date=\"2099-01-02\">" data/app.kladde.Kladde.metainfo.xml && echo yes || echo no)"
echo "check-appdata37: $ok/$all"
[ "$ok" -eq "$all" ]
