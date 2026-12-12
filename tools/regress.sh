#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# All GUI checks, each in its own isolated environment (tools/isolated.sh: own XDG
# folders, own D-Bus without activatable services, no portals/gvfs), with a hard
# time limit and capped output. Logs: .tmp/r_<name>.log. Run on the host from app/.
set -u
mkdir -p .tmp
# round 28: the logs of THIS run (for the CRITICAL check at the end)
touch .tmp/regress.start
# Korrekturrunde N (Teil 0): temporary files of every check and test in the cache
# folder (the local disk; never the project, which may lie in a synced folder)
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case "$cache" in /*) ;; *) cache=$HOME/.cache ;; esac
export TMPDIR="$cache/kladde-tmp"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$cache/kladde-target}"
mkdir -p "$TMPDIR"
# the kladde-* entries before the run in TMPDIR, /tmp, /var/tmp and the project (none may be added)
leftover_list() {
    {
        ls -d "$TMPDIR"/kladde-* /tmp/kladde-* /tmp/kladde_* /var/tmp/kladde-* 2>/dev/null
        find . -maxdepth 2 -name 'kladde-*' ! -path './target/*' ! -path './data/*' ! -path './tools/*' 2>/dev/null
        # (issue #9) the bus and runtime folders of isolated runs, the helper files of the scripts
        find /tmp -maxdepth 1 \( -name 'kb.*' -o -name 'kl.*' \) -user "$(id -u)" 2>/dev/null
        ls -d .tmp/hidpi-inner.sh .tmp/lang-* 2>/dev/null
        # (issue #9) processes of isolated runs whose script is gone (compositor, bus, cargo)
        for p in $(pgrep -u "$(id -u)" -f "kladde-iso-" 2>/dev/null); do
            echo "process: $({ tr '\0' ' ' < /proc/$p/cmdline; } 2>/dev/null | cut -c1-80)"
        done | grep -v "process: $" | grep -v "regress" 
    } | sort
}
leftover_list > .tmp/regress.left-before
# a stopped regression (Ctrl+C, timeout) stops its runs; their folders go with them
# (isolated.sh's own trap) or at the next start (the PID in their names is gone)
stopped() {
    sh tools/stop-stray.sh > /dev/null 2>&1
    exit 143
}
trap stopped INT TERM HUP
trap 'sh tools/stop-stray.sh > /dev/null 2>&1' EXIT
# Korrekturrunde N (Teil 0b): the unit tests of EVERY target (the launcher too –
# testing only the kladde-gtk binary hid that the launcher's tests no longer built)
# (issue #18: --no-fail-fast – a failure in one target never hides the tests of the other)
timeout --foreground -k5 1500 tools/isolated.sh sh tools/cargo.sh test --no-fail-fast 2>&1 | head -c 20M > .tmp/r_UNIT34.log
echo "UNIT34 done"
GUI=target/debug/kladde-gtk
run() {
    name=$1; frames=$2; shift 2
    env "$@" KLADDE_SCREENSHOT_FRAMES=$frames timeout --foreground -k5 ${LIMIT:-170} tools/isolated.sh $GUI --screenshot .tmp/r_$name.png 2>&1 | head -c 20M > .tmp/r_$name.log
    echo "$name done"
}
run MULTI 300 KLADDE_SCREENSHOT_MULTI=1
run MULTI2 300 KLADDE_SCREENSHOT_MULTI2=1
run MULTI3 300 KLADDE_SCREENSHOT_MULTI3=1
run MULTI4 300 KLADDE_SCREENSHOT_MULTI4=1
run ROUND12 900 KLADDE_SCREENSHOT_ROUND12=1
run RUN13 1500 KLADDE_SCREENSHOT_RUN13=1
run ROUND14 4000 KLADDE_SCREENSHOT_ROUND14=1
run ROUND14_NUL_MCP 200 KLADDE_SCREENSHOT_ROUND14=1 KLADDE_R14_NUL=mcp
run ROUND14_NUL_TOOL 200 KLADDE_SCREENSHOT_ROUND14=1 KLADDE_R14_NUL=tool
run ROUND15 3000 KLADDE_SCREENSHOT_ROUND15=1
run ROUND16 300 KLADDE_SCREENSHOT_ROUND16=1
run ROUND18 300 KLADDE_SCREENSHOT_ROUND18=1
run ROUND19 300 KLADDE_SCREENSHOT_ROUND19=1
LIMIT=240 run ROUND20 300 KLADDE_SCREENSHOT_ROUND20=1
LIMIT=240 run ROUND21 300 KLADDE_SCREENSHOT_ROUND21=1
LIMIT=240 run ROUND21EN 300 KLADDE_SCREENSHOT_ROUND21=1 LANG=en_GB.UTF-8 LANGUAGE=en_GB:en
# round 22: big files and imports – with the memory guard (tools/memguard.sh)
( LIMIT=300 run ROUND22 300 KLADDE_SCREENSHOT_ROUND22=1 ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND22.mem
wait $job
# round 23: .editorconfig bombs, sidebar, shortcut overview, apply() leak – with the guard
( LIMIT=300 run ROUND23 300 KLADDE_SCREENSHOT_ROUND23=1 ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND23.mem
wait $job
# Paket F: links, In Auswahl, backup, sorting, preferences, file/edit commands
( LIMIT=300 run ROUND24 300 KLADDE_SCREENSHOT_ROUND24=1 ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND24.mem
wait $job
timeout --foreground -k5 700 sh tools/check-cli24.sh > .tmp/r_CLI24.log 2>&1
echo "CLI24 done"
# round 26: read-only runs, sorting speed, copy onto the own file; own instances
( LIMIT=400 run ROUND26 300 KLADDE_SCREENSHOT_ROUND26=1 ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND26.mem
wait $job
timeout --foreground -k5 200 sh tools/check-cli26.sh > .tmp/r_CLI26.log 2>&1
echo "CLI26 done"
# Paket G: spelling, tags, results, function list, export, symbols, clipboard
( LIMIT=300 run ROUND25 300 KLADDE_SCREENSHOT_ROUND25=1 ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND25.mem
wait $job
# round 27 (audit of Paket G): every part in its own run, with the memory guard
for part in tags tagsbig export exportbig clip nonprint spell bidi results; do
    ( LIMIT=300 run ROUND27_$part 300 KLADDE_SCREENSHOT_ROUND27=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND27_$part.mem
    wait $job
done
# round 28 (final audit of rounds 26/27): export of big documents, the
# dictionary link, sorting by the locale, the preferences' texts
for part in exportline exportbig spelladd sortlocale prefs; do
    ( LIMIT=300 run ROUND28_$part 300 KLADDE_SCREENSHOT_ROUND28=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND28_$part.mem
    wait $job
done
# Paket H: UDL editor, style configurator, hex view, JSON tree, projects,
# context menu, printing, debug info
for part in menus udl styles hex hexbig json projects ctxmenu print debug; do
    ( LIMIT=300 run ROUND29_$part 300 KLADDE_SCREENSHOT_ROUND29=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND29_$part.mem
    wait $job
done
# round 30 (Korrekturrunde K): colours of export and copy, the sort lock
for part in colours sortlock sortdiscard stylelink; do
    ( LIMIT=300 run ROUND30_$part 300 KLADDE_SCREENSHOT_ROUND30=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND30_$part.mem
    wait $job
done
# round 30: one primary Kladde per folder, temporary leftovers; a crash while exporting
for c in lock30 export30; do
    ( timeout --foreground -k5 600 tools/isolated.sh sh tools/check-$c.sh 2>&1 | head -c 20M > .tmp/r_$(echo $c | tr a-z A-Z).log ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_$c.mem
    wait $job
    echo "$c done"
done
# round 31 (Korrekturrunde L): hex view, project panels, styles, debug info, fold words
for part in hexdoc hexfile hexbig ws wsquit misc fold; do
    ( LIMIT=300 run ROUND31_$part 300 KLADDE_SCREENSHOT_ROUND31=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND31_$part.mem
    wait $job
done
# round 33 (Korrekturrunde M): hex format changes, quitting with a project file that can't
# be written, unsaved hex bytes, hex saving in the background, 100 MB hex, fold-all
for part in hexenc wsquit hexquit hexsave hexbig fold; do
    ( LIMIT=400 run ROUND33_$part 300 KLADDE_SCREENSHOT_ROUND33=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND33_$part.mem
    wait $job
done
# N6: a run with -fullReadOnly stores nothing (also from worker threads)
( env KLADDE_SCREENSHOT_ROUND33=ro KLADDE_SCREENSHOT_FRAMES=300 timeout --foreground -k5 240 tools/isolated.sh $GUI -fullReadOnly --screenshot .tmp/r_ROUND33_ro.png 2>&1 | head -c 20M > .tmp/r_ROUND33_ro.log ) &
job=$!
sh tools/memguard.sh $job .tmp/r_ROUND33_ro.mem
wait $job
python3 tools/check-writes33.py > .tmp/r_WRITES33.log 2>&1
python3 tools/check-docs33.py > .tmp/r_DOCS33.log 2>&1
timeout --foreground -k5 300 sh tools/check-guard33.sh > .tmp/r_GUARD33.log 2>&1
echo "ROUND33 done"
# round 35 (Korrekturrunde N): build/test folders outside the project, the facts and texts of
# the audit of Paket I, the own dark palette, the crates' licences; the chosen colour scheme is
# never cut off (ru, ja, de, en); choosing the language in the preferences works after a restart
python3 tools/check-tmp34.py > .tmp/r_TMP34.log 2>&1
python3 tools/check-round35.py > .tmp/r_ROUND35S.log 2>&1
python3 tools/check-scheme35.py > .tmp/r_SCHEME35.log 2>&1
python3 tools/gen_crate_licenses.py --check > .tmp/r_CRATES35.log 2>&1 || echo "check-crates35: FAIL" >> .tmp/r_CRATES35.log
# (issue #21: also the four new languages – Arabic right to left)
for l in ru ja de en ar el hu zh_TW; do
    ( LIMIT=200 run ROUND35_scheme_$l 300 KLADDE_SCREENSHOT_ROUND35=scheme KLADDE_LANG=$l ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND35_scheme_$l.mem
    wait $job
done
timeout --foreground -k5 200 tools/isolated.sh sh tools/check-lang35.sh 2>&1 | head -c 20M > .tmp/r_LANG35.log
echo "ROUND35 done"
# round 36 (Korrekturrunde O, GitHub issues): every part of ROUND36, and the
# interruption check of issue #9 (SIGTERM to cargo test, SIGKILL to isolated.sh)
for part in reload filerace race quit eol mcpclose longline; do
    ( LIMIT=400 run ROUND36_$part 300 KLADDE_SCREENSHOT_ROUND36=$part ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_ROUND36_$part.mem
    wait $job
done
timeout --foreground -k5 900 sh tools/check-interrupt36.sh > .tmp/r_INTERRUPT36.log 2>&1
python3 tools/check-writes33.py > .tmp/r_WRITES36.log 2>&1
# (issue #10) the write check finds OpenOptions, rename, remove_file, a check that is only a
# comment and free-text exceptions (five functions of the fixture)
out=$(cd tools/testdata/writes36 && python3 ../../check-writes33.py 2>&1)
n=$(echo "$out" | grep "src/demo.rs:[0-9]* fn" | grep -vc "writes a file directly")
if [ "$n" = 5 ]; then echo "kladde-check: 10-write-check-fixture PASS" >> .tmp/r_WRITES36.log; else echo "kladde-check: 10-write-check-fixture FAIL ($n of 5 found)" >> .tmp/r_WRITES36.log; fi
# (issue #32) the direct writers of the fixture: the three functions that write a file
n=$(echo "$out" | grep -c "src/demo.rs:[0-9]* fn [a-z_]*: writes a file directly")
if [ "$n" = 3 ]; then echo "kladde-check: 32-write-path-fixture PASS" >> .tmp/r_WRITES36.log; else echo "kladde-check: 32-write-path-fixture FAIL ($n of 3 found)" >> .tmp/r_WRITES36.log; fi
echo "ROUND36 done"
# round 37 (Korrekturrunde P, GitHub issues #11–#21): every part of ROUND37 (fulldisk in its
# own user and mount namespace with a 4 MB tmpfs; mcperr with a German interface; rtl in
# Arabic), the appdata and environment checks
for part in fulldisk clipboard deleted readonly badutf8 mcperr rtl about; do
    case $part in mcperr) lang=de ;; rtl) lang=ar ;; *) lang= ;; esac
    env ${lang:+KLADDE_LANG=$lang} timeout --foreground -k5 500 sh tools/run-r37.sh $part > /dev/null 2>&1
done
sh tools/check-appdata37.sh > .tmp/r_APPDATA37.log 2>&1 || echo "check-appdata37: FAIL" >> .tmp/r_APPDATA37.log
timeout --foreground -k5 2000 sh tools/check-env37.sh > .tmp/r_ENV37.log 2>&1 || echo "check-env37: FAIL" >> .tmp/r_ENV37.log
echo "ROUND37 done"
# round 38 (Korrekturrunde R, GitHub issues #24–#31): every part of ROUND38 (labels with an
# English interface; macro and f1 with real keys through mutter's RemoteDesktop API on the
# isolated bus), the owner check in its own user and mount namespace
for part in labels macro primary guess raw f1; do
    case $part in labels) lang=en ;; *) lang= ;; esac
    case $part in macro | f1) keys=1 ;; *) keys= ;; esac
    env ${lang:+KLADDE_LANG=$lang} ${keys:+KLADDE_CHECK_KEYS=1} timeout --foreground -k5 500 sh tools/run-r38.sh $part > /dev/null 2>&1
done
timeout --foreground -k5 300 sh tools/check-owner38.sh > .tmp/r_OWNER38.log 2>&1 || echo "check-owner38: FAIL" >> .tmp/r_OWNER38.log
echo "ROUND38 done"
# round 39 (Korrekturrunde S, GitHub issues #32–#38): every part of ROUND39 (small36 with an
# English interface, dotdot38 with ".." in every XDG folder, big with 50 MB and the time
# limits of #34), the owner check of every writer of the person's files
for part in replace big raw35 small36 mcp37 dotdot38; do
    case $part in small36) lang=en ;; *) lang= ;; esac
    case $part in dotdot38) dd=1 ;; *) dd= ;; esac
    case $part in big) to=900 ;; *) to=400 ;; esac
    env ${lang:+KLADDE_LANG=$lang} ${dd:+RUN_R39_DOTDOT=1} RUN_R39_TIMEOUT=$to timeout --foreground -k5 $((to + 100)) sh tools/run-r39.sh $part > /dev/null 2>&1
done
timeout --foreground -k5 300 sh tools/check-owner39.sh > .tmp/r_OWNER39.log 2>&1 || echo "check-owner39: FAIL" >> .tmp/r_OWNER39.log
echo "ROUND39 done"
# round 40 (Runde T): the update notice with the mock portal on the isolated bus (#40);
# the folders outside the Flatpak, installed below /usr (#41). The packages themselves
# (RPM, AUR, AppImage, Flatpak repository) are checked in containers at release time
# (CONTRIBUTING.md: tools/check-packages41.sh, check-paths41.sh with the AppImage,
# check-flatpak-repo39.sh) – they need network and much time.
# (run-r40.sh also runs the scenario restart44 of Korrekturrunde U, issue #44)
timeout --foreground -k5 1800 sh tools/run-r40.sh > /dev/null 2>&1
timeout --foreground -k5 600 sh tools/check-paths41.sh > .tmp/r_PATHS41.log 2>&1 || echo "check-paths41: FAIL" >> .tmp/r_PATHS41.log
echo "ROUND40 done"
# round 41 (Korrekturrunde U, GitHub issues #42–#46): "Alle ersetzen" in a 50 MB selection
# in the background and the quiet undo (#43), "Abbrechen" in sight and the dropped step
# (#45); the RPM's %changelog generated from CHANGELOG.md (#46). The package checks
# (tools/check-copr42.sh, check-packages41.sh, check-appimage46.sh) need network and
# much time: release checklist in CONTRIBUTING.md
for part in insel cancel45; do
    RUN_R41_TIMEOUT=600 timeout --foreground -k5 700 sh tools/run-r41.sh $part > /dev/null 2>&1
done
python3 tools/rpm-changelog.py packaging/rpm/kladde.spec --check > .tmp/r_RPMCL46.log 2>&1 || echo "rpm-changelog: FAIL" >> .tmp/r_RPMCL46.log
echo "ROUND41 done"
# round 42 (Korrekturrunde W, GitHub issues #47–#51): the left margin at scale 1 and 2 for 2,
# 3 and 5 digits (#51), the audit's sequence of cancelled replacements (#47, #48), the search
# from a cursor near the end of 50 MB (#48). The AppImage of #49 is checked at release time
# (tools/check-appimage46.sh --start, CONTRIBUTING.md) – it needs network and containers
for sc in 1 2; do
    for n in 50 156 12000; do
        RUN_R42_SCALE=$sc KLADDE_R42_LINES=$n timeout --foreground -k5 500 sh tools/run-r42.sh gutter51 > /dev/null 2>&1
    done
done
# (Korrekturrunde X: cancel53 and redo53 – #53, cancelling without holding the window,
# a user action after a redo is a step of its own)
for part in seq47 end48 cancel53 redo53; do
    RUN_R42_TIMEOUT=800 timeout --foreground -k5 900 sh tools/run-r42.sh $part > /dev/null 2>&1
done
echo "ROUND42 done"
# round 43 (Korrekturrunde Y, GitHub issues #55–#60, the audit before 0.3.1): the line ending
# after undo, the save point, cancelled replacements in the history, the shared column with
# badges, the search of big documents (anchors, look-behinds, pauses)
for part in eol redoempty modsmall modflag modflag2 undo find gutter persist; do
    RUN_R43_TIMEOUT=1200 timeout --foreground -k5 1300 sh tools/run-r43.sh $part > /dev/null 2>&1
done
echo "ROUND43 done"
# round 44 (Korrekturrunde Z, GitHub issue #61): "Zeilenende umwandeln" of 3 MB, its undo and
# redo keep the window drawing (the 50 MB measurement belongs to the release build:
# KLADDE_R44_MB=50 KLADDE_R44_MAXPAUSE=100 with the profile releasechk, CONTRIBUTING.md)
RUN_R44_TIMEOUT=900 timeout --foreground -k5 1000 sh tools/run-r44.sh eol61 > /dev/null 2>&1
echo "ROUND44 done"
# round 45 (Korrekturrunde AA, GitHub issues #62–#64, the second audit before 0.3.1): no
# reload while a job or a big undo runs, the save point with encoding/BOM/line ending, the
# actions greyed during a big undo (4 MB; the issues' 20 MB: KLADDE_R45_MB=20 with releasechk)
for part in reload62 savepoint63 busy64; do
    RUN_R45_TIMEOUT=1500 timeout --foreground -k5 1600 sh tools/run-r45.sh $part > /dev/null 2>&1
done
echo "ROUND45 done"
# round 46 (Korrekturrunde AC, GitHub issues #65 and #66, the third audit): the remaining
# actions greyed while a job holds the document, quick multi-all, encoding there and back
for part in held65 multi65 sp66; do
    RUN_R46_TIMEOUT=1500 timeout --foreground -k5 1600 sh tools/run-r46.sh $part > /dev/null 2>&1
done
echo "ROUND46 done"
# round 47 (Runde AD, GitHub issue #71): "An Agent übergeben" with fake agents and a fake
# terminal only (menu, calls, saving first, Flatpak clipboard)
for part in menu71 start71 unsaved71 flatpak71; do
    RUN_R47_TIMEOUT=600 timeout --foreground -k5 700 sh tools/run-r47.sh $part > /dev/null 2>&1
done
echo "ROUND47 done"
# round 48 (Korrekturrunde AE, GitHub issue #72): tests never reach a real terminal – a
# sentinel terminal outside the folder of fakes is never started
RUN_R48_TIMEOUT=300 timeout --foreground -k5 400 sh tools/run-r48.sh guard72 > /dev/null 2>&1
echo "ROUND48 done"
# round 49 (Korrekturrunde AF, GitHub issues #73–#82): the hand-over to an agent after its audit
# – fakes only; login74 with the fake login shell of tools/testdata
for part in guard79 flatpak75 flatpak76 terminal78 home80 bytes81 codex82; do
    RUN_R49_TIMEOUT=300 timeout --foreground -k5 400 sh tools/run-r49.sh $part > /dev/null 2>&1
done
KLADDE_TEST_AGENT_SHELL="$PWD/tools/testdata/agent-login-shell" RUN_R49_TIMEOUT=300 timeout --foreground -k5 400 sh tools/run-r49.sh login74 > /dev/null 2>&1
echo "ROUND49 done"
# issue #85: the picture of the hand-over to an agent (into .tmp; data/screenshots stays)
sh tools/check-shot85.sh > .tmp/r_SHOT85.log 2>&1 || echo "check-shot85: FAIL" >> .tmp/r_SHOT85.log
echo "SHOT85 done"
# round 50 (Korrekturrunde AH, GitHub issue #86): a click on the unsaved indicator saves
RUN_R50_TIMEOUT=300 timeout --foreground -k5 400 sh tools/run-r50.sh indicator86 > /dev/null 2>&1
echo "ROUND50 done"
# round 31: the visible name (static), checks never write outside, settings of before load unchanged
python3 tools/check-name31.py > .tmp/r_NAME31.log 2>&1
# Korrekturrunde M (N5): the name check finds the name after an escaped line break, in every language
if python3 tools/check-name31.py tools/testdata/name33 2>&1 | grep -q "3 visible places"; then
    echo "kladde-check: N5-name-check-decodes PASS" > .tmp/r_NAME33.log
else
    echo "kladde-check: N5-name-check-decodes FAIL" > .tmp/r_NAME33.log
fi
timeout --foreground -k5 300 sh tools/check-guard31.sh > .tmp/r_GUARD31.log 2>&1
if [ -x .tmp/before31/bin/kladde-gtk ]; then
    KLADDE_OLD_GUI=.tmp/before31/bin/kladde-gtk timeout --foreground -k5 300 tools/isolated.sh sh tools/check-rename31.sh 2>&1 | head -c 20M > .tmp/r_RENAME31.log
fi
echo "ROUND31 done"
# round 28: further instances never touch the main one; big emergency copies
( timeout --foreground -k5 900 tools/isolated.sh sh tools/check-inst28.sh 2>&1 | head -c 20M > .tmp/r_INST28.log ) &
job=$!
sh tools/memguard.sh $job .tmp/r_INST28.mem
wait $job
echo "INST28 done"
( timeout --foreground -k5 500 tools/isolated.sh sh tools/check-rescue28.sh 2>&1 | head -c 20M > .tmp/r_RESCUE28.log ) &
job=$!
sh tools/memguard.sh $job .tmp/r_RESCUE28.mem
wait $job
echo "RESCUE28 done"
timeout --foreground -k5 300 sh tools/check-isolated28.sh > .tmp/r_ISOLATED28.log 2>&1
echo "ISOLATED28 done"
python3 tools/markup_check.py > .tmp/r_MARKUP28.log 2>&1
echo "MARKUP28 done"
# round 27: the emergency copies after SIGKILL/SIGSEGV/SIGABRT/SIGBUS
timeout --foreground -k5 400 tools/isolated.sh sh tools/check-rescue27.sh 2>&1 | head -c 20M > .tmp/r_RESCUE27.log
echo "RESCUE27 done"
# round 27: ROUND22's timing check while every processor is busy
timeout --foreground -k5 400 sh tools/check-load22.sh 2>&1 | head -c 20M > .tmp/r_LOAD22SUM.log
echo "LOAD22 done"
# round 23: ROUND19 C4/C5 and ROUND21 0h with the isolated folders on a tmpfs
timeout --foreground -k5 700 sh tools/check-tmpfs23.sh > .tmp/r_TMPFS23.log 2>&1
echo "TMPFS23 done"
run ROUND17 300 KLADDE_SCREENSHOT_ROUND17=1
run MACRO 300 KLADDE_SCREENSHOT_MACRO=1
run DEMO 300 KLADDE_SCREENSHOT_DEMO=1
run F8 300 KLADDE_SCREENSHOT_F8=1
run F8CLOSE 300 KLADDE_SCREENSHOT_F8CLOSE=1
timeout --foreground -k5 250 tools/isolated.sh sh tools/check-session.sh > .tmp/r_SESSION.log 2>&1
echo "SESSION done"
timeout --foreground -k5 250 tools/isolated.sh sh tools/check-run15.sh > .tmp/r_RUN15PROC.log 2>&1
echo "RUN15PROC done"
timeout --foreground -k5 250 tools/isolated.sh sh tools/mcp-selftest.sh 2>&1 | head -c 20M > .tmp/r_MCPSELF.log
# (a self test that ends without its summary – a traceback – is a failure too)
grep -q "^ALL PASSED" .tmp/r_MCPSELF.log || echo "mcp-selftest: FAIL (no ALL PASSED)" >> .tmp/r_MCPSELF.log
echo "MCPSELF done"
timeout --foreground -k5 250 tools/isolated.sh sh tools/check-open17.sh 2>&1 | head -c 20M > .tmp/r_OPEN17.log
echo "OPEN17 done"
timeout --foreground -k5 300 sh tools/check-tools17.sh 2>&1 | head -c 20M > .tmp/r_TOOLS17.log
echo "TOOLS17 done"
timeout --foreground -k5 120 sh tools/check-tools19.sh 2>&1 | head -c 20M > .tmp/r_TOOLS19.log
echo "TOOLS19 done"
timeout --foreground -k5 150 tools/isolated.sh sh tools/check-mem19.sh 2>&1 | head -c 20M > .tmp/r_MEM19.log
echo "MEM19 done"
timeout --foreground -k5 150 tools/isolated.sh sh tools/check-settings20.sh 2>&1 | head -c 20M > .tmp/r_SETTINGS20.log
echo "SETTINGS20 done"
timeout --foreground -k5 200 sh tools/check-tools20.sh 2>&1 | head -c 20M > .tmp/r_TOOLS20.log
echo "TOOLS20 done"
sh tools/check-po.sh > .tmp/r_PO21.log 2>&1
echo "PO21 done"
timeout --foreground -k5 120 sh tools/check-desktop21.sh > .tmp/r_DESKTOP21.log 2>&1
echo "DESKTOP21 done"
timeout --foreground -k5 200 sh tools/check-hidpi21.sh > .tmp/r_HIDPI21.log 2>&1
echo "HIDPI21 done"
# Paket I (round 32): translations, project addresses, licences – static
python3 tools/check-translations.py > .tmp/r_TR32.log 2>&1
python3 tools/check-urls.py > .tmp/r_URLS32.log 2>&1
python3 tools/check-license.py > .tmp/r_LICENSE32.log 2>&1
python3 tools/gen_appdata.py --check > .tmp/r_APPDATA32.log 2>&1
echo "STATIC32 done"
# Paket I: the interface in every language – menus, preferences, dialogs, help
# (untranslated texts, cut-off buttons, menu bar letters); a picture per language
for l in $(grep -v '^#' po/LINGUAS); do
    ( LIMIT=240 run LANG32_$l 300 KLADDE_SCREENSHOT_ROUND32=1 KLADDE_LANG=$l ) &
    job=$!
    sh tools/memguard.sh $job .tmp/r_LANG32_$l.mem
    wait $job
done
# Paket I: the key tests with the menu bar letters of French, Russian and Japanese
# (issue #21: and Hungarian, Greek, Arabic, Chinese Traditional)
for l in fr ru ja hu el ar zh_TW; do
    for t in keymap_with_gtk p9_menu_mnemonics_are_reserved; do
        KLADDE_LANG=$l timeout --foreground -k5 300 tools/isolated.sh sh tools/cargo.sh test -- --ignored $t 2>&1 | head -c 20M > .tmp/r_KEYS32_${l}_$t.log
    done
done
echo "LANG32 done"
# the key tests that need GTK (one test per run: GTK belongs to one thread)
for t in no_shortcut_twice keymap_with_gtk p9_menu_mnemonics_are_reserved; do
    timeout --foreground -k5 300 tools/isolated.sh sh tools/cargo.sh test -- --ignored $t 2>&1 | head -c 20M > .tmp/r_KEYS_$t.log
done
echo "KEYS done"
# round 28: a Gtk-CRITICAL, a GtkSourceView-CRITICAL or text GTK could not
# read as markup fails the run that logged it
for f in $(find .tmp -maxdepth 1 -name 'r_*.log' -newer .tmp/regress.start); do
    n=$(grep -ac -e '-CRITICAL \*\*' -e 'Failed to set text' "$f")
    if [ "$n" != 0 ]; then
        echo "kladde-check: gtk-critical-or-markup FAIL $n" >> "$f"
        echo "CRITICAL in $f ($n)"
    fi
done
# Korrekturrunde M (N4), N (Teil 0): no new kladde-* entry in TMPDIR, /tmp, /var/tmp or the project
sh tools/stop-stray.sh > /dev/null 2>&1
leftover_list > .tmp/regress.left-after
new=$(comm -13 .tmp/regress.left-before .tmp/regress.left-after)
if [ -z "$new" ]; then
    echo "kladde-check: N4-no-new-tmp-folders PASS" > .tmp/r_TMP33.log
else
    echo "kladde-check: N4-no-new-tmp-folders FAIL $(echo "$new" | tr '\n' ' ')" > .tmp/r_TMP33.log
    echo "new leftovers: $new"
fi
if grep -q "^test result: ok" .tmp/r_UNIT34.log && ! grep -q "test result: FAILED\|^error" .tmp/r_UNIT34.log; then
    echo "kladde-check: 0b-cargo-test-all-targets PASS $(grep -c '^test result: ok' .tmp/r_UNIT34.log) targets" >> .tmp/r_TMP33.log
else
    echo "kladde-check: 0b-cargo-test-all-targets FAIL" >> .tmp/r_TMP33.log
fi
python3 tools/check-tmp34.py >> .tmp/r_TMP33.log 2>&1
python3 tools/check-tmp33.py >> .tmp/r_TMP33.log 2>&1
sh tools/stop-stray.sh > /dev/null
sh tools/leftovers.sh
# issue #18: the run's result is its exit code – every FAIL line, failed test
# target and panic of THIS run is listed in .tmp/regress.fails, and the run
# ends with 1 when there is one (before, a run with failures ended with 0)
find .tmp -maxdepth 1 -name 'r_*.log' -newer .tmp/regress.start | sort | while read -r f; do
    grep -aE ' FAIL( |$)|^ *FAIL |: FAIL|^test result: FAILED|panicked at' "$f" | sed "s|^|$f: |"
done > .tmp/regress.fails
n=$(wc -l < .tmp/regress.fails)
if [ "$n" -gt 0 ]; then
    echo "regress: $n failure lines (.tmp/regress.fails):"
    head -40 .tmp/regress.fails
    exit 1
fi
echo "regress: no failure"
exit 0
