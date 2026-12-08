#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: the screenshots of the AppStream metainfo, made in the picture
# mode (KLADDE_SCREENSHOT_DEMO) inside tools/isolated.sh – light and dark, in
# English (the language of the store pages). Run on the host from app/ after
# `cargo build`: sh tools/make-screenshots.sh [light|dark|agents …]
# Issue #85: "agents" – the hand-over to an agent (KLADDE_SCREENSHOT_AGENTS: dark,
# the classic menu bar, the agent menu open; the agents are scripts that do
# nothing in the isolated run's folder, never started – KLADDE_TEST_NO_LAUNCH).
# Without arguments all three are made.
set -u
mkdir -p data/screenshots
[ $# -gt 0 ] || set -- light dark agents
for mode in "$@"; do
    case $mode in
        light) scheme=prefer-light; out=kladde-light.png; switch=KLADDE_SCREENSHOT_DEMO ;;
        dark) scheme=prefer-dark; out=kladde-dark.png; switch=KLADDE_SCREENSHOT_DEMO ;;
        agents) scheme=prefer-dark; out=kladde-agents-dark.png; switch=KLADDE_SCREENSHOT_AGENTS ;;
        *) echo "make-screenshots: unknown picture $mode"; continue ;;
    esac
    env LANG=en_GB.UTF-8 LANGUAGE=en_GB:en ADW_DEBUG_COLOR_SCHEME=$scheme "$switch=1" KLADDE_SCREENSHOT_FRAMES=200 KLADDE_TEST_NO_LAUNCH=1 \
        timeout --foreground -k5 120 tools/isolated.sh target/debug/kladde-gtk --screenshot "data/screenshots/$out" 2>&1 | head -c 2M > ".tmp/shot-$mode.log"
    if [ -s "data/screenshots/$out" ]; then echo "make-screenshots: $mode ok"; else echo "make-screenshots: $mode FAILED (.tmp/shot-$mode.log)"; fi
done
