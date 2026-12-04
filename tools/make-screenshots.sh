#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: the screenshots of the AppStream metainfo, made in the picture
# mode (KLADDE_SCREENSHOT_DEMO) inside tools/isolated.sh – light and dark, in
# English (the language of the store pages). Run on the host from app/ after
# `cargo build`: sh tools/make-screenshots.sh
set -u
mkdir -p data/screenshots
for mode in light dark; do
    if [ "$mode" = dark ]; then scheme=prefer-dark; else scheme=prefer-light; fi
    env LANG=en_GB.UTF-8 LANGUAGE=en_GB:en ADW_DEBUG_COLOR_SCHEME=$scheme KLADDE_SCREENSHOT_DEMO=1 KLADDE_SCREENSHOT_FRAMES=200 \
        timeout --foreground -k5 120 tools/isolated.sh target/debug/kladde-gtk --screenshot "data/screenshots/kladde-$mode.png" 2>&1 | head -c 2M > ".tmp/shot-$mode.log"
    if [ -s "data/screenshots/kladde-$mode.png" ]; then echo "make-screenshots: $mode ok"; else echo "make-screenshots: $mode FAILED (.tmp/shot-$mode.log)"; fi
done
