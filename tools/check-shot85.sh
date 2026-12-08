#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Issue #85: the picture of the hand-over to an agent can still be made – in .tmp (the
# file in data/screenshots/ stays as it is): the agent menu is drawn into the window
# picture, 1100x720, no path of the home folder or the run in the file. Inside
# tools/isolated.sh with KLADDE_TEST_NO_LAUNCH (the agents are scripts that do nothing,
# never started). Run on the host from app/: sh tools/check-shot85.sh [binary]
gui=${1:-target/debug/kladde-gtk}
out=.tmp/r_SHOT85.png
log=.tmp/r_SHOT85-run.log
env LANG=en_GB.UTF-8 LANGUAGE=en_GB:en ADW_DEBUG_COLOR_SCHEME=prefer-dark KLADDE_SCREENSHOT_AGENTS=1 KLADDE_SCREENSHOT_FRAMES=200 KLADDE_TEST_NO_LAUNCH=1 \
    timeout --foreground -k5 120 tools/isolated.sh "$gui" --screenshot "$out" 2>&1 | head -c 2M > "$log"
python3 - "$out" "$log" <<'PY'
import struct, sys
png, log = sys.argv[1], sys.argv[2]
text = open(log, encoding="utf-8", errors="replace").read()
try:
    b = open(png, "rb").read()
except OSError:
    b = b""
ok_png = b[:8] == b"\x89PNG\r\n\x1a\n"
w, h = struct.unpack(">II", b[16:24]) if ok_png else (0, 0)
drawn = "agent menu drawn at" in text
print("kladde-check: 85-agent-menu-in-the-picture", "PASS" if ok_png and drawn else "FAIL", f"png {ok_png}, menu drawn {drawn}")
print("kladde-check: 85-picture-size", "PASS" if (w, h) == (1100, 720) else "FAIL", f"{w}x{h}")
clean = ok_png and b"/home" not in b and b".cache" not in b
print("kladde-check: 85-no-paths-in-the-file", "PASS" if clean else "FAIL")
PY
