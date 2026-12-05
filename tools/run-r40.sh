#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Runde T, issue #40: the update notice with tools/mock-flatpak-portal.py on the
# isolated bus (tools/isolated.sh) – the real portal and session bus are never
# used. Scenarios (lines "kladde-r40: NAME PASS|FAIL"):
#   update   notice → "Aktualisieren" → progress → "Neu starten": the portal's Spawn
#            gets "kladde --after-update" with the flag "latest version", the
#            session holds the unsaved tab; then a second start --after-update
#            restores it although "Sitzung wiederherstellen" is off
#   fail     the update fails: the message says why
#   later    closed: not again in this run; the setting off asks the portal no more
#   restart44 (issue #44, src/checks41.rs) "Neu starten" asks the questions of ending
#            first (unsaved hex window; "Abbrechen" offers it again) and cancels a
#            running replacement before the session is written
#   silent   outside the Flatpak (no KLADDE_TEST_UPDATE_PORTAL) and with a portal
#            that refuses (a bundle without a repository): nothing happens
# Usage (host, from app/): sh tools/run-r40.sh [binary]
set -u
gui=$(cd "$(dirname "${1:-target/debug/kladde-gtk}")" && pwd)/$(basename "${1:-target/debug/kladde-gtk}")
export KLADDE_TEST_NO_LAUNCH=1
mkdir -p .tmp
log=.tmp/r_ROUND40.log
: > "$log"
scenario() {
    name=$1; shift
    # inside the isolated run: the mock first (ready file), then the editor
    timeout --foreground -k5 300 tools/isolated.sh sh -c '
        name=$1; gui=$2; shift 2
        export MOCK_PORTAL_LOG="$KLADDE_ISOLATED/portal.log" MOCK_PORTAL_READY="$KLADDE_ISOLATED/portal.ready"
        # (the mode of the mock before it starts)
        [ "$name" = fail ] && export MOCK_PORTAL_MODE=fail
        python3 -I tools/mock-flatpak-portal.py &
        mock=$!
        i=0; while [ ! -e "$MOCK_PORTAL_READY" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
        run() { env "$@" KLADDE_SCREENSHOT_FRAMES=400 timeout 120 "$gui" --screenshot "$KLADDE_ISOLATED/shot-$name.png" 2>&1; }
        # (the second start after "Neu starten": what the portal starts)
        run_after() { env KLADDE_SCREENSHOT_ROUND40=after KLADDE_SCREENSHOT_FRAMES=400 timeout 120 "$gui" --after-update --screenshot "$KLADDE_ISOLATED/shot-after.png" 2>&1; }
        case $name in
            update)
                run KLADDE_TEST_UPDATE_PORTAL=1 KLADDE_SCREENSHOT_ROUND40=update
                echo "kladde-r40: (portal calls: $(tr "\n" "|" < "$MOCK_PORTAL_LOG"))"
                if grep -q "^Spawn argv=\[.kladde., .--after-update.\] flags=2" "$MOCK_PORTAL_LOG"; then
                    echo "kladde-r40: 40-restart-starts-the-latest-version PASS"
                else
                    echo "kladde-r40: 40-restart-starts-the-latest-version FAIL $(grep Spawn "$MOCK_PORTAL_LOG")"
                fi
                s="$XDG_CONFIG_HOME/kladde/session.json"
                if python3 -c "import json,sys; d=json.load(open(sys.argv[1])); sys.exit(0 if d.get(\"restart\") and any(\"UNGESPEICHERT-40\" in (t.get(\"text\") or \"\") for t in d[\"tabs\"]) else 1)" "$s"; then
                    echo "kladde-r40: 40-restart-writes-the-whole-session PASS"
                else
                    echo "kladde-r40: 40-restart-writes-the-whole-session FAIL $(head -c 300 "$s" 2>/dev/null)"
                fi
                # the new version (what the portal would start)
                run_after
                ;;
            fail) run KLADDE_TEST_UPDATE_PORTAL=1 KLADDE_SCREENSHOT_ROUND40=fail ;;
            restart44)
                # issue #44 (src/checks41.rs): the questions of ending first; a
                # running replacement is cancelled before the session is written
                out=$(run KLADDE_TEST_UPDATE_PORTAL=1 KLADDE_SCREENSHOT_ROUND41=restart44)
                printf "%s\n" "$out"
                for n in 44-restart-asks-about-the-unsaved-hex-window-first 44-cancel-keeps-the-program-and-offers-the-restart-again; do
                    printf "%s\n" "$out" | grep -q "kladde-r41: $n " || echo "kladde-r41: $n FAIL (no line: the program ended before it)"
                done
                echo "kladde-r41: (portal calls: $(tr "\n" "|" < "$MOCK_PORTAL_LOG"))"
                if [ "$(grep -c "^Spawn argv=\[.kladde., .--after-update.\] flags=2" "$MOCK_PORTAL_LOG")" = 1 ]; then
                    echo "kladde-r41: 44-restart-after-the-questions PASS"
                else
                    echo "kladde-r41: 44-restart-after-the-questions FAIL $(grep -c Spawn "$MOCK_PORTAL_LOG") Spawn calls"
                fi
                s="$XDG_CONFIG_HOME/kladde/session.json"
                if python3 -I -c "import json,sys; d=json.load(open(sys.argv[1])); t=[t for t in d[\"tabs\"] if (t.get(\"path\") or \"\").endswith(\"r41-restart.txt\")]; sys.exit(0 if d.get(\"restart\") and len(t) == 1 and t[0].get(\"text\") in (None, open(t[0][\"path\"], encoding=\"utf-8\").read()) else 1)" "$s"; then
                    echo "kladde-r41: 44-no-half-replaced-text-in-the-session PASS"
                else
                    echo "kladde-r41: 44-no-half-replaced-text-in-the-session FAIL $(python3 -I -c "import json,sys; d=json.load(open(sys.argv[1])); print([(t.get(\"path\"), len(t.get(\"text\") or \"\"), (t.get(\"text\") or \"\")[:20]) for t in d[\"tabs\"]])" "$s" 2>&1 | head -c 300)"
                fi
                ;;
            later)
                run KLADDE_TEST_UPDATE_PORTAL=1 KLADDE_SCREENSHOT_ROUND40=later
                n=$(grep -c "^CreateUpdateMonitor" "$MOCK_PORTAL_LOG")
                c=$(grep -c "^Close" "$MOCK_PORTAL_LOG")
                if [ "$n" = 1 ] && [ "$c" = 1 ]; then echo "kladde-r40: 40-setting-off-closes-the-monitor PASS"; else echo "kladde-r40: 40-setting-off-closes-the-monitor FAIL ($n monitors, $c closes)"; fi
                ;;
            silent)
                run KLADDE_SCREENSHOT_ROUND40=silent
                n=$(grep -c . "$MOCK_PORTAL_LOG" 2>/dev/null)
                if [ "${n:-0}" = 0 ]; then echo "kladde-r40: 40-outside-the-flatpak-the-portal-is-not-asked PASS"; else echo "kladde-r40: 40-outside-the-flatpak-the-portal-is-not-asked FAIL $(cat "$MOCK_PORTAL_LOG")"; fi
                kill $mock 2>/dev/null; wait $mock 2>/dev/null
                rm -f "$MOCK_PORTAL_READY"
                MOCK_PORTAL_MODE=refuse; export MOCK_PORTAL_MODE
                python3 -I tools/mock-flatpak-portal.py &
                mock=$!
                i=0; while [ ! -e "$MOCK_PORTAL_READY" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
                run KLADDE_TEST_UPDATE_PORTAL=1 KLADDE_SCREENSHOT_ROUND40=silent
                ;;
        esac
        kill $mock 2>/dev/null; wait $mock 2>/dev/null
    ' sh "$name" "$gui" > ".tmp/r_ROUND40_$name.out" 2>&1 &
    job=$!
    MEMGUARD_MB=${MEMGUARD_MB:-1500} sh tools/memguard.sh $job ".tmp/r_ROUND40_$name.mem"
    wait $job
    head -c 20M ".tmp/r_ROUND40_$name.out" >> "$log"
    grep -a "kladde-r4[01]: \|CRITICAL\|panicked" ".tmp/r_ROUND40_$name.out" | grep -v "kladde-r4[01]: part\|kladde-r4[01]: done"
}
for s in ${PARTS:-update fail later silent restart44}; do
    scenario "$s"
done
