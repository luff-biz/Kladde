#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 20 (Teil 0a): a damaged settings.json is never overwritten silently.
# Run INSIDE tools/isolated.sh (own XDG folders): tools/isolated.sh sh tools/check-settings20.sh
#  1. the editor shows the question "Einstellungen beschädigt", keeps a copy
#     settings.json.bad-<UTC time> and leaves settings.json as it is;
#  2. a normal run that ends (and saves its session) still leaves it as it is;
#  3. the last good generation (settings.json.1) is the one in use meanwhile.
set -u
GUI="$PWD/target/debug/kladde-gtk"
dir="$XDG_CONFIG_HOME/kladde"
work="$KLADDE_ISOLATED/s20"
mkdir -p "$dir" "$work"
printf '{ "tab_width": 3, "saved_macros": [ kaputt' > "$dir/settings.json"
printf '{"tab_width": 5}' > "$dir/settings.json.1"
sum() { md5sum < "$dir/settings.json" | cut -d' ' -f1; }
before=$(sum)
ok=0
all=0
t() {
    all=$((all + 1))
    if [ "$2" = yes ]; then ok=$((ok + 1)); echo "  ok   $1"; else echo "  FAIL $1"; fi
}
# (the picture mode never reads the person's settings: a normal run without a
# window – it shows the question, writes its session and ends)
KLADDE_DEBUG_NO_WINDOW=1 KLADDE_DEBUG_LOG_DIALOGS=1 KLADDE_DEBUG_SEED_SESSION="nach kaputten Einstellungen" timeout --foreground -k5 30 "$GUI" > "$work/seed.log" 2>&1
t "the question \"Einstellungen beschädigt\" is shown" "$(grep -q 'kladde-dialog: Einstellungen beschädigt' "$work/seed.log" && echo yes || echo no)"
t "a copy settings.json.bad-<time> was kept" "$(ls "$dir"/settings.json.bad-* > /dev/null 2>&1 && echo yes || echo no)"
t "the copy has the damaged content" "$(grep -q kaputt "$dir"/settings.json.bad-* 2>/dev/null && echo yes || echo no)"
t "a run that ends leaves settings.json unchanged" "$([ "$(sum)" = "$before" ] && echo yes || echo no)"
t "the session of that run was written (the run itself worked)" "$(grep -q 'nach kaputten Einstellungen' "$dir/session.json" 2>/dev/null && echo yes || echo no)"
# a second run: one more copy at most, still unchanged
KLADDE_DEBUG_NO_WINDOW=1 KLADDE_DEBUG_SEED_SESSION="zweiter Lauf" timeout --foreground -k5 30 "$GUI" > "$work/seed2.log" 2>&1
t "a second run leaves settings.json unchanged too" "$([ "$(sum)" = "$before" ] && echo yes || echo no)"
t "the good generation settings.json.1 is untouched" "$(grep -q '"tab_width": 5' "$dir/settings.json.1" && echo yes || echo no)"
echo "check-settings20: $ok/$all"
[ "$ok" -eq "$all" ]
