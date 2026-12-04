#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Paket F: the new command line options in real starts of Kladde, each inside
# tools/isolated.sh (picture mode, so every run ends by itself). Run on the
# host from app/ after `cargo build`. Prints ok/FAIL lines.
cd "$(dirname "$0")/.."
GUI=target/debug/kladde-gtk
mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
base=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp/kladde-cli24-$$.XXXXXX")
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$base" 2>/dev/null; rm -rf "$base"' EXIT
trap 'exit 143' INT TERM HUP
fails=0
ok() { echo "  ok   $1"; }
bad() { echo "  FAIL $1"; fails=$((fails + 1)); }
run() { # name, args …
    n=$1; shift
    env KLADDE_DEBUG_CMDLINE=1 KLADDE_TEST_NO_LAUNCH=1 KLADDE_SCREENSHOT_FRAMES=40 timeout --foreground -k5 120 tools/isolated.sh $GUI --screenshot "$base/$n.png" "$@" 2>&1 | head -c 20M > "$base/$n.log"
}
printf 'eins\nzwei\ndrei\n' > "$base/f.txt"

# -p, -fullReadOnlySavingForbidden, -titleAdd, -notabbar, -monitor, -loadingTime
run a -p7 -fullReadOnlySavingForbidden "-titleAdd=PRÜF 1" -notabbar -monitor -loadingTime "$base/f.txt"
grep -q "opened f.txt .*offset=7 " "$base/a.log" && ok "-p7: byte position 7" || bad "-p7 ($(grep -a 'opened f.txt' "$base/a.log" | head -1))"
grep -q "opened f.txt .*locked=true" "$base/a.log" && ok "-fullReadOnly: the file is locked" || bad "-fullReadOnly"
grep -q "full_readonly=true saving_forbidden=true" "$base/a.log" && ok "-fullReadOnlySavingForbidden: both on" || bad "-fullReadOnlySavingForbidden"
grep -q 'title_add=Some("PRÜF 1")' "$base/a.log" && ok "-titleAdd" || bad "-titleAdd"
grep -q "tabbars_visible=false" "$base/a.log" && ok "-notabbar" || bad "-notabbar"
grep -q "opened f.txt .*monitoring=true" "$base/a.log" && ok "-monitor" || bad "-monitor"
grep -q "f.txt geladen in [0-9]* ms" "$base/a.log" && ok "-loadingTime" || bad "-loadingTime"
[ "$(cat "$base/f.txt")" = "$(printf 'eins\nzwei\ndrei')" ] && ok "the file is unchanged" || bad "the file changed"

# -r with a pattern: files in subfolders, hidden folders left out
mkdir -p "$base/r/a/b" "$base/r/.git"
for f in x.txt a/y.txt a/b/z.txt a/n.rs .git/h.txt; do echo "$f" > "$base/r/$f"; done
run r -r "$base/r/*.txt"
grep -q "recursive_files=3 " "$base/r.log" && ok "-r: 3 files in subfolders" || bad "-r ($(grep -a recursive_files "$base/r.log" | head -1))"
[ "$(grep -c 'opened [xyz].txt' "$base/r.log")" = 3 ] && ok "-r: all 3 opened" || bad "-r opened $(grep -c 'opened [xyz].txt' "$base/r.log")"

# -settingsDir: the whole configuration there
run s "-settingsDir=$base/portabel" "$base/f.txt"
grep -q "config=$base/portabel/config/kladde" "$base/s.log" && ok "-settingsDir: settings folder there" || bad "-settingsDir ($(grep -a 'config=' "$base/s.log" | head -1))"
[ -d "$base/portabel/data" ] && [ -d "$base/portabel/state" ] && ok "-settingsDir: data and state folders there" || bad "-settingsDir folders"

# --help names the new options
$GUI --help > "$base/help.txt" 2>&1
for o in -p -fullReadOnly -fullReadOnlySavingForbidden -udl= -titleAdd= -settingsDir= " -r " -monitor -quickPrint -notabbar -loadingTime; do
    grep -q -- "$o" "$base/help.txt" || { bad "--help lacks $o"; continue; }
done
ok "--help names the new options"
# (only our own temporary folder; Python leaves nothing behind)
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$base"
[ "$fails" = 0 ] && echo "check-cli24: PASS" || echo "check-cli24: FAIL ($fails)"
