#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 26 (audit of Paket F, item 4): options that change a whole run
# (-titleAdd, -notabbar, -fullReadOnly …) start a Kladde of their own and
# never switch over a running main Kladde. Inside one isolated environment:
# a main Kladde runs, then a second start with such options. Run on the host
# from app/ after `cargo build`. Prints ok/FAIL lines.
cd "$(dirname "$0")/.."
mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp"
base=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp/kladde-cli26-$$.XXXXXX")
# Korrekturrunde N (Teil 0): the folder goes also when the check is stopped
trap 'chmod -R u+w "$base" 2>/dev/null; rm -rf "$base"' EXIT
trap 'exit 143' INT TERM HUP
printf 'eins\n' > "$base/haupt.txt"
printf 'zwei\n' > "$base/zweit.txt"
cat > "$base/inner.sh" <<EOF
export KLADDE_DEBUG_CMDLINE=1
target/debug/kladde-gtk "$base/haupt.txt" > "$base/main.log" 2>&1 &
main=\$!
sleep 3
for opt in "-titleAdd=ZWEITER" "-notabbar" "-fullReadOnly" "-fullReadOnlySavingForbidden"; do
    timeout 5 target/debug/kladde-gtk "\$opt" "$base/zweit.txt" > "$base/second\$opt.log" 2>&1
    echo "\$opt exit \$?" >> "$base/exits.txt"
done
kill \$main 2>/dev/null
wait \$main 2>/dev/null
EOF
timeout --foreground -k5 120 tools/isolated.sh sh "$base/inner.sh" 2>&1 | head -c 20M > "$base/run.log"
fails=0
ok() { echo "  ok   $1"; }
bad() { echo "  FAIL $1"; fails=$((fails + 1)); }
grep -q "opened haupt.txt" "$base/main.log" && ok "the main Kladde runs" || bad "the main Kladde did not start"
for opt in "-titleAdd=ZWEITER" "-notabbar" "-fullReadOnly" "-fullReadOnlySavingForbidden"; do
    # an own instance: it opened the file itself (and ran until the time-out)
    if grep -q "opened zweit.txt" "$base/second$opt.log" && ! grep -q "opened zweit.txt" "$base/main.log"; then
        ok "$opt starts an own Kladde"
    else
        bad "$opt went to the running Kladde ($(grep "^$opt" "$base/exits.txt"))"
    fi
done
grep -q 'title_add=Some("ZWEITER")' "$base/main.log" && bad "the main Kladde got -titleAdd" || ok "the main Kladde was not switched over"
grep -q "full_readonly=true" "$base/main.log" && bad "the main Kladde became read-only" || ok "the main Kladde stays writable"
cp "$base/main.log" .tmp/r_CLI26_main.log 2>/dev/null
python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$base"
[ "$fails" = 0 ] && echo "check-cli26: PASS" || echo "check-cli26: FAIL ($fails)"
