#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: start time of Kladde – from main() to the first drawn frame – five
# times each for the debug and the release build, inside tools/isolated.sh
# (picture mode: no session is restored). Run on the host from app/ after
# `cargo build` and `cargo build --release`. Prints the median.
set -u
for build in debug release; do
    bin=target/$build/kladde-gtk
    [ -x "$bin" ] || { echo "measure-startup: $bin missing"; continue; }
    vals=""
    for i in 1 2 3 4 5; do
        v=$(env KLADDE_DEBUG_STARTUP=1 KLADDE_SCREENSHOT_FRAMES=3 timeout --foreground -k5 60 tools/isolated.sh "$bin" --screenshot .tmp/startup.png 2>&1 | head -c 1M | sed -n 's/^kladde-startup: \([0-9]*\) ms.*/\1/p' | head -1)
        vals="$vals ${v:-?}"
    done
    med=$(echo $vals | tr ' ' '\n' | grep -v '?' | sort -n | sed -n 3p)
    echo "measure-startup: $build:$vals ms (median ${med:-?} ms)"
done
