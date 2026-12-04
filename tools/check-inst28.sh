#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 28 (final audit of rounds 26/27, item 1): a Kladde started with an
# option of its own run (-fullReadOnly, -fullReadOnlySavingForbidden, -notabbar,
# -titleAdd) is a further instance: it never reads or writes the main Kladde's
# session, emergency copies, recent list or settings. Both orders of ending are
# checked: the main session stays byte-identical to what the main Kladde wrote.
# Run INSIDE tools/isolated.sh: tools/isolated.sh sh tools/check-inst28.sh
set -u
GUI="$PWD/target/debug/kladde-gtk"
cfg="$XDG_CONFIG_HOME/kladde"
W="$KLADDE_ISOLATED/inst28"
mkdir -p "$W"
printf 'datei\n' > "$W/f.txt"
export KLADDE_DEBUG_NO_WINDOW=1
fail=0
kp() { pgrep -P "$1" kladde-gtk || echo "$1"; }
# everything of the main Kladde: session and settings with their generations, the copies
snap() {
    ( cd "$cfg" 2>/dev/null && for f in $(ls -a | grep -E '^(session|settings)\.json' | sort); do echo "$f $(md5sum < "$f")"; done; ls rescue 2>/dev/null | sort )
}
fresh() {
    python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1], ignore_errors=True)" "$cfg"
    mkdir -p "$cfg"
    # the main Kladde's state: an unsaved tab, a recent file
    KLADDE_DEBUG_SEED_SESSION="SEED-TEXT" timeout --foreground -k5 30 "$GUI" "$W/f.txt" > /dev/null 2>&1
}
res() { if [ "$2" = 0 ]; then echo "check-inst28: $1 PASS $3"; else echo "check-inst28: $1 FAIL $3"; fail=1; fi; }
for opt in "-fullReadOnly" "-fullReadOnlySavingForbidden" "-notabbar" "-titleAdd=ZWEI"; do
    # (a) what the further instance shows: never the main session's tabs
    fresh
    timeout --foreground -k5 60 "$GUI" > "$W/main.log" 2>&1 &
    mp=$!
    sleep 4
    before=$(snap)
    tabs=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" "$opt" "$W/f.txt" 2>&1 | grep -a "kladde-debug: tab")
    after=$(snap)
    r=0; echo "$tabs" | grep -q "SEED-TEXT" && r=1; [ "$before" = "$after" ] || r=1
    res "$opt-reads-and-writes-nothing-of-the-main-instance" $r "(tabs: $(echo "$tabs" | cut -c1-60 | tr '\n' ' '); state unchanged: $([ "$before" = "$after" ] && echo yes || echo no))"
    kill -TERM "$(kp $mp)" 2>/dev/null; wait $mp 2>/dev/null
    for order in further-first main-first; do
        fresh
        timeout --foreground -k5 60 "$GUI" > "$W/main.log" 2>&1 &
        mp=$!
        sleep 4
        timeout --foreground -k5 60 "$GUI" "$opt" "$W/f.txt" > "$W/second.log" 2>&1 &
        sp=$!
        sleep 5
        s1=$(snap)
        if [ "$order" = further-first ]; then
            kill -TERM "$(kp $sp)"; wait $sp 2>/dev/null
            s2=$(snap)
            kill -TERM "$(kp $mp)"; wait $mp 2>/dev/null
        else
            kill -TERM "$(kp $mp)"; wait $mp 2>/dev/null
            s1=$(snap)
            kill -TERM "$(kp $sp)"; wait $sp 2>/dev/null
            s2=$(snap)
        fi
        n=$(KLADDE_DEBUG_PRINT_TABS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep -ac '"SEED-TEXT"')
        r=0; [ "$s1" = "$s2" ] || r=1; [ "$n" = 1 ] || r=1
        res "$opt-$order" $r "(main state byte-identical across the further instance's end: $([ "$s1" = "$s2" ] && echo yes || echo no); unsaved main tab restored $n times)"
    done
done
echo "check-inst28: left=$(sh tools/own-count.sh)"
[ "$fail" = 0 ] && echo "check-inst28: PASS" || echo "check-inst28: FAIL"
exit $fail
