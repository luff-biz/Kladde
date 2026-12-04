#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 20 (Teil 0j): tools/isolated.sh never falls back to the real display,
# also when the project lies under a very long path (unix sockets are limited
# to 108 bytes). A copy of the tools is put under a path of more than 200
# characters and run there:
#  1. the command inside sees its own runtime folder, bus and display – all
#     socket paths short, none of them the person's;
#  2. without a usable compositor the run STOPS (exit 3) and the command never runs;
#  3. nothing is left behind (runtime and bus folders removed).
# Runs on the host (uses mutter like isolated.sh). Prints "check-tools20: N/M".
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
# Korrekturrunde N (Teil 0): the long project path is made in the cache folder of the
# checks (never in the project, which may be synced); the run's folders go under it
ktop="${XDG_CACHE_HOME:-$HOME/.cache}/kladde-tmp/kladde-r20-$$"
long="$ktop/lang-$(printf 'x%.0s' $(seq 1 60))/$(printf 'y%.0s' $(seq 1 60))/$(printf 'z%.0s' $(seq 1 60))"
trap 'rm -rf "$ktop"' EXIT
trap 'exit 143' INT TERM HUP
export KLADDE_ISOLATED_BASE="$long/.tmp"
mkdir -p "$long/tools" "$long/.tmp"
cp "$here/tools/isolated.sh" "$long/tools/isolated.sh"
ok=0
all=0
t() {
    all=$((all + 1))
    if [ "$2" = yes ]; then
        ok=$((ok + 1))
        echo "  ok   $1"
    else
        echo "  FAIL $1"
    fi
}
real_rt=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
echo "project path: ${#long} characters"
t "the test path is longer than a socket path may be" "$([ ${#long} -gt 108 ] && echo yes || echo no)"

# 1. inside: own runtime, own bus, own display, short socket paths
probe="$long/probe.txt"
timeout --foreground -k5 60 sh "$long/tools/isolated.sh" sh -c '
    echo "rt=$XDG_RUNTIME_DIR"
    echo "wl=$WAYLAND_DISPLAY"
    echo "bus=$DBUS_SESSION_BUS_ADDRESS"
    echo "sock=$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && echo "socket=yes"
    echo "display=${DISPLAY:-none}"
' > "$probe" 2>/dev/null
rc=$?
rt=$(sed -n 's/^rt=//p' "$probe")
wl=$(sed -n 's/^wl=//p' "$probe")
bus=$(sed -n 's/^bus=//p' "$probe")
sock=$(sed -n 's/^sock=//p' "$probe")
t "the run worked (exit $rc)" "$([ $rc -eq 0 ] && echo yes || echo no)"
t "own runtime folder ($rt)" "$([ -n "$rt" ] && [ "$rt" != "$real_rt" ] && echo yes || echo no)"
t "own display kwl, not the person's ($wl)" "$([ "$wl" = kwl ] && echo yes || echo no)"
t "the display socket exists and its path is short (${#sock})" "$(grep -q '^socket=yes' "$probe" && [ ${#sock} -lt 100 ] && echo yes || echo no)"
t "own bus with a short path ($bus)" "$(case "$bus" in unix:path=/tmp/kb.*) [ ${#bus} -lt 100 ] && echo yes || echo no ;; *) echo no ;; esac)"
t "no X display" "$(grep -q '^display=none' "$probe" && echo yes || echo no)"
t "runtime folder removed afterwards" "$([ -n "$rt" ] && [ ! -e "$rt" ] && echo yes || echo no)"
busdir=$(echo "$bus" | sed -n 's/^unix:path=\([^,]*\)\/b\(,.*\)\{0,1\}$/\1/p')
t "bus folder removed afterwards" "$([ -n "$busdir" ] && [ ! -e "$busdir" ] && echo yes || echo no)"

# 2. no compositor: STOP, the command never runs
marker="$long/ran.txt"
KLADDE_TEST_MUTTER=/bin/false timeout --foreground -k5 60 sh "$long/tools/isolated.sh" sh -c "echo ran > '$marker'" 2>/dev/null
rc=$?
t "compositor fails: exit 3 (was $rc)" "$([ $rc -eq 3 ] && echo yes || echo no)"
t "compositor fails: the command did not run" "$([ ! -e "$marker" ] && echo yes || echo no)"
KLADDE_TEST_MUTTER=kladde-no-such-compositor timeout --foreground -k5 60 sh "$long/tools/isolated.sh" sh -c "echo ran > '$marker'" 2>/dev/null
rc=$?
t "compositor missing: exit 3 (was $rc)" "$([ $rc -eq 3 ] && echo yes || echo no)"
t "compositor missing: the command did not run" "$([ ! -e "$marker" ] && echo yes || echo no)"

# 3. a run that is stopped (timeout) stops everything it started
printf 'sleep 37.25\n' > "$long/kladde-r20-sleeper.sh"
timeout --foreground -k5 4 sh "$long/tools/isolated.sh" sh "$long/kladde-r20-sleeper.sh" 2>/dev/null
rc=$?
sleep 1
left=$(pgrep -f "kladde-r20-sleeper|sleep 37.25" | wc -l)
t "a stopped run leaves no process behind (exit $rc, $left left)" "$([ "$left" -eq 0 ] && echo yes || echo no)"
t "a stopped run removes its runtime folders" "$([ -z "$(ls -d "$long"/.tmp/kladde-iso-* 2>/dev/null)" ] && echo yes || echo no)"

# 4. nothing of ours left in the project's long folder
t "no isolated folders left under the long path" "$([ -z "$(ls -d "$long"/.tmp/kladde-iso-* 2>/dev/null)" ] && echo yes || echo no)"
echo "check-tools20: $ok/$all"
[ "$ok" -eq "$all" ]
