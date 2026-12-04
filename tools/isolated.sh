#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs a command (a Kladde check) cut off from the person's desktop:
#  * its own XDG folders (config, data, cache, state) and TMPDIR in a new folder
#    kladde-iso-<PID>.XXXXXX in $XDG_CACHE_HOME/kladde-tmp (default ~/.cache/kladde-tmp:
#    the local disk – never the project, which may lie in a synced folder; Korrekturrunde
#    N, Teil 0); a folder whose isolated.sh was killed hard goes at the next start,
#  * its own D-Bus session bus WITHOUT any activatable services (own configuration,
#    no <servicedir>: no portal, no gvfs, no document portal can be started or
#    unmounted); the bus socket is a fixed short path (unix:path=/tmp/kb.XXXXXX/b –
#    unix socket paths are limited to 108 bytes, the project path is long),
#  * its own invisible display: a headless mutter with a virtual monitor (its own
#    Wayland socket, its own clipboard) – the person's desktop and clipboard are never
#    touched. If mutter does not start, the run STOPS with an error (round 19: it used
#    to fall back to the real display, and test windows appeared on the desktop).
#    Only KLADDE_ISOLATED_DISPLAY=real uses the real display, on purpose.
#    Issue #41: KLADDE_ISOLATED_X11=1 adds an X11 display (Xwayland inside that
#    headless compositor, :90 or the next free one, no TCP) – DISPLAY is set.
#  * the runtime folder (Wayland and bus sockets) is a short /tmp/kl.XXXXXX – unix
#    socket paths are limited to 108 bytes and the project path is long.
#  * GIO/GTK without gvfs and portals, no accessibility bus.
# Everything is removed at the end (KLADDE_KEEP_ISOLATED=1 keeps it).
#  * round 23: KLADDE_ISOLATED_BASE=<folder> places the run's folders there; HOME is
#    the run's own folder too (same file system as the test files – trash).
#  * round 31: a guard – a run never writes outside its own folders. The folders
#    above the project (up to, not including, the home folder; KLADDE_GUARD_DIRS:
#    others, separated by ":") are listed before the run and every 2 seconds:
#    a new entry there stops the run at once, and it ends with exit code 9.
#    (In round 30 an unquoted path with a space made a folder next to the project.)
#    Korrekturrunde M (N7): limits – /tmp, /var/tmp, /dev/shm and the runtime
#    folder (and everything below them) are never watched (other programs write
#    there all the time; the tests' own temporary files are kept out of /tmp by
#    TMPDIR and checked by tools/regress.sh instead); the temporary and log files
#    of sync clients (Nextcloud/ownCloud: .~*, *.part, .sync_*, ._sync_*,
#    .owncloudsync.log*, .nextcloudsync.log*) are ignored – a run that wrote a
#    file with such a name would not be noticed. Only new names count: a run that
#    changes an existing file there is not seen.
# Usage: tools/isolated.sh COMMAND [ARGS …]
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
# Korrekturrunde N (Teil 0): the run's folders on the local disk, outside the project
cache=${XDG_CACHE_HOME:-$HOME/.cache}
case "$cache" in /*) ;; *) cache=$HOME/.cache ;; esac
ktmp="$cache/kladde-tmp"
mkdir -p "$ktmp"
# (the build folder of tools/cargo.sh – a cargo inside the run keeps using it)
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$cache/kladde-target}"
# what a run killed hard (SIGKILL, timeout -k) left: kladde-iso-<PID>.* whose isolated.sh is gone
for d in "$ktmp"/kladde-iso-*; do
    [ -d "$d" ] && [ ! -L "$d" ] || continue
    p=${d##*/kladde-iso-}
    p=${p%%.*}
    case "$p" in '' | *[!0-9]*) continue ;; esac
    kill -0 "$p" 2>/dev/null || rm -rf "$d"
done
# round 23: KLADDE_ISOLATED_BASE puts the run's folders elsewhere (e.g. a tmpfs, to
# check that the checks don't depend on the file system)
# round 28: what a run that was killed hard (SIGKILL: no handler runs) left
# in /tmp goes first – only folders of this user: with an owner note whose
# isolated.sh is gone (its process group goes too, but only when it still runs
# that run's own scripts), or without a note and older than 6 hours
me=$(id -u)
for d in /tmp/kb.* /tmp/kl.*; do
    [ -d "$d" ] && [ ! -L "$d" ] && [ "$(stat -c %u "$d" 2>/dev/null)" = "$me" ] || continue
    if [ -f "$d/owner" ]; then
        read -r opid ogroup obase < "$d/owner" 2>/dev/null
        if [ -n "${opid:-}" ] && ! kill -0 "$opid" 2>/dev/null; then
            if [ -n "${ogroup:-}" ] && [ -n "${obase:-}" ] && pgrep -g "$ogroup" -f "$obase" > /dev/null 2>&1; then
                kill -KILL -- "-$ogroup" 2>/dev/null
            fi
            rm -rf "$d" "${obase:-/nonexistent-kladde}"
        fi
    elif [ -n "$(find "$d" -maxdepth 0 -mmin +360 2>/dev/null)" ]; then
        rm -rf "$d"
    fi
done
base=""; busdir=""; runtime=""; child=""
cleanup() {
    if [ "${KLADDE_KEEP_ISOLATED:-}" != 1 ]; then
        rm -rf ${base:+"$base"} ${busdir:+"$busdir"} ${runtime:+"$runtime"}
    fi
}
# round 28: the cleanup is armed BEFORE anything is made (before, a stop in
# the first moments or a failing step under `set -e` left /tmp/kb.*, /tmp/kl.*)
stop_all() {
    if [ -n "$child" ]; then
        kill -TERM -- "-$child" 2>/dev/null
        i=0
        while kill -0 -- "-$child" 2>/dev/null && [ $i -lt 30 ]; do sleep 0.1; i=$((i + 1)); done
        kill -KILL -- "-$child" 2>/dev/null
        wait "$child" 2>/dev/null
    fi
    cleanup
    exit 143
}
trap stop_all TERM INT HUP
trap cleanup EXIT
base=$(mktemp -d "${KLADDE_ISOLATED_BASE:-$ktmp}/kladde-iso-$$.XXXXXX")
busdir=$(mktemp -d /tmp/kb.XXXXXX)
runtime=$(mktemp -d /tmp/kl.XXXXXX)
# the owner note (this script, later its process group, the run's folder)
echo "$$" > "$busdir/owner"
echo "$$" > "$runtime/owner"
mkdir -p "$base/config" "$base/data" "$base/cache" "$base/state"
# round 31: the folders the guard watches (before HOME becomes the run's own)
if [ -z "${KLADDE_GUARD_DIRS+x}" ]; then
    gd=""
    gdir=$(cd "$here/.." && pwd -P)
    ghome=$(cd "$HOME" 2>/dev/null && pwd -P || echo /nonexistent-home)
    while [ "$gdir" != "/" ] && [ "$gdir" != "$ghome" ]; do
        gd="$gd${gd:+:}$gdir"
        gdir=$(dirname "$gdir")
    done
    KLADDE_GUARD_DIRS=$gd
fi
# (N7) never the temporary folders: other programs write there all the time
gd=""
rt_real=$(cd "${XDG_RUNTIME_DIR:-/nonexistent-runtime}" 2>/dev/null && pwd -P || echo /nonexistent-runtime)
oldifs=$IFS
IFS=:
for g in $KLADDE_GUARD_DIRS; do
    case "$g" in
        /tmp | /tmp/* | /var/tmp | /var/tmp/* | /dev/shm | /dev/shm/* | "$rt_real" | "$rt_real"/*) ;;
        *) gd="$gd${gd:+:}$g" ;;
    esac
done
IFS=$oldifs
KLADDE_GUARD_DIRS=$gd
export KLADDE_GUARD_WATCHING="$KLADDE_GUARD_DIRS"
guard_list() {
    (
        IFS=:
        for g in $KLADDE_GUARD_DIRS; do
            [ -d "$g" ] && ls -A "$g" 2>/dev/null | sed "s|^|$g/|"
        done
        true
    ) | grep -Ev '/(\.~[^/]*|[^/]*\.part|\.sync_[^/]*|\._sync_[^/]*|\.owncloudsync\.log[^/]*|\.nextcloudsync\.log[^/]*)$' | sort
}
guard_list > "$busdir/guard.before"
chmod 700 "$runtime" "$busdir"
real_rt=${XDG_RUNTIME_DIR:-/run/user/$(id -u)}
wl=${WAYLAND_DISPLAY:-wayland-0}
case "$wl" in
    /*) ;;
    *) wl="$real_rt/$wl" ;;
esac
cat > "$base/bus.conf" <<EOF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:path=$busdir/b</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF
# inside the bus: start the headless compositor, run the command, stop the compositor
cat > "$base/inner.sh" <<'EOF'
mpid=""
if [ "${KLADDE_ISOLATED_DISPLAY:-}" = real ]; then
    echo "isolated: KLADDE_ISOLATED_DISPLAY=real – windows appear on the real display" >&2
else
    # never the real display: without our own compositor nothing runs
    unset DISPLAY XAUTHORITY
    export WAYLAND_DISPLAY=kwl-missing
    m=${KLADDE_TEST_MUTTER:-mutter}
    if ! command -v "$m" >/dev/null 2>&1; then
        echo "isolated: ABORT – no headless compositor ($m not found); the real display is never used" >&2
        exit 3
    fi
    "$m" --headless --wayland --no-x11 --wayland-display=kwl --virtual-monitor "${KLADDE_TEST_MONITOR:-1400x900}" > "$KLADDE_ISOLATED/mutter.log" 2>&1 &
    mpid=$!
    i=0
    while [ ! -S "$XDG_RUNTIME_DIR/kwl" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i + 1)); done
    if [ ! -S "$XDG_RUNTIME_DIR/kwl" ]; then
        # (round 21: the log is shown here – the folder is removed at the end)
        echo "isolated: ABORT – the headless compositor did not start; the real display is never used. Its last messages:" >&2
        tail -n 15 "$KLADDE_ISOLATED/mutter.log" 2>/dev/null | sed 's/^/  mutter: /' >&2
        kill "$mpid" 2>/dev/null
        exit 3
    fi
    export WAYLAND_DISPLAY=kwl
    export KLADDE_ISOLATED_COMPOSITOR=mutter
    # issue #41: KLADDE_ISOLATED_X11=1 – an X11 display too: Xwayland (rootful, one
    # window in the headless compositor), a free number from :90, no TCP
    if [ "${KLADDE_ISOLATED_X11:-}" = 1 ]; then
        n=90
        while [ $n -lt 120 ] && { [ -e "/tmp/.X11-unix/X$n" ] || [ -e "/tmp/.X$n-lock" ]; }; do n=$((n + 1)); done
        Xwayland ":$n" -geometry "${KLADDE_TEST_MONITOR:-1400x900}" -noreset -nolisten tcp > "$KLADDE_ISOLATED/xwayland.log" 2>&1 &
        xpid=$!
        i=0
        while [ ! -S "/tmp/.X11-unix/X$n" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i + 1)); done
        if [ ! -S "/tmp/.X11-unix/X$n" ]; then
            echo "isolated: ABORT – Xwayland did not start:" >&2
            tail -n 10 "$KLADDE_ISOLATED/xwayland.log" 2>/dev/null | sed 's/^/  xwayland: /' >&2
            kill "$xpid" "$mpid" 2>/dev/null
            exit 3
        fi
        export DISPLAY=":$n"
    fi
fi
"$@"
rc=$?
if [ -n "${xpid:-}" ]; then
    kill "$xpid" 2>/dev/null
    wait "$xpid" 2>/dev/null
fi
if [ -n "$mpid" ]; then
    kill "$mpid" 2>/dev/null
    wait "$mpid" 2>/dev/null
fi
exit $rc
EOF
echo "isolated: $base" >&2
export XDG_RUNTIME_DIR="$runtime"
export XDG_CONFIG_HOME="$base/config" XDG_DATA_HOME="$base/data" XDG_CACHE_HOME="$base/cache" XDG_STATE_HOME="$base/state"
export WAYLAND_DISPLAY="$wl"
export GIO_USE_VFS=local GTK_USE_PORTAL=0 GDK_DEBUG=no-portals NO_AT_BRIDGE=1 GTK_A11Y=none
export KLADDE_ISOLATED="$base"
# Korrekturrunde M (N4): temporary files of the run (tests, scripts, GLib) in
# its own folder – deleted with the run's folder at the end (trap cleanup)
mkdir -p "$base/tmp"
export TMPDIR="$base/tmp"
# Paket F: a check never hands an address or a folder to the desktop (links,
# "Im Internet suchen", "Enthaltenden Ordner öffnen" are only noted)
export KLADDE_TEST_NO_LAUNCH=1
# round 23: an own HOME on the same file system as the test files (GLib uses the
# home trash only for files on the device of HOME; on a tmpfs it refuses
# otherwise); cargo and rustup keep their real folders
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
mkdir -p "$base/home"
export HOME="$base/home"
set +e
# round 20: everything of the run in its own process group – when the run is
# stopped (timeout --foreground only signals its direct child), the editor,
# the compositor and the bus stop too instead of running on
setsid dbus-run-session --config-file="$base/bus.conf" -- sh "$base/inner.sh" "$@" &
child=$!
echo "$$ $child $base" > "$busdir/owner"
echo "$$ $child $base" > "$runtime/owner"
# Issue #9: a keeper outside the run – when this script is killed hard (SIGKILL,
# timeout -k), nothing of it runs any more: the keeper then stops the run's
# process group (cargo test, mutter, the editor) and deletes its folders. It
# is started with setsid, so stopping this script's group does not stop it.
keeper_pid=$$
[ "${KLADDE_KEEP_ISOLATED:-}" = 1 ] || setsid sh -c '
    while kill -0 "$1" 2>/dev/null; do sleep 1; done
    if pgrep -g "$2" -f "$3" > /dev/null 2>&1; then
        kill -TERM -- "-$2" 2>/dev/null
        sleep 1
        kill -KILL -- "-$2" 2>/dev/null
    fi
    rm -rf "$3" "$4" "$5"
' keeper "$keeper_pid" "$child" "$base" "$busdir" "$runtime" < /dev/null > /dev/null 2>&1 &
# round 31: the guard runs beside the run
(
    while kill -0 "$child" 2>/dev/null; do
        sleep 2
        new=$(guard_list | comm -13 "$busdir/guard.before" -)
        if [ -n "$new" ]; then
            echo "$new" > "$busdir/guard.hit"
            echo "isolated: GUARD – the run wrote outside its own folders and is stopped: $(echo "$new" | tr '\n' ' ')" >&2
            kill -TERM -- "-$child" 2>/dev/null
            break
        fi
    done
) &
gpid=$!
wait "$child"
rc=$?
kill "$gpid" 2>/dev/null
wait "$gpid" 2>/dev/null
new=$(guard_list | comm -13 "$busdir/guard.before" -)
if [ -n "$new" ] || [ -f "$busdir/guard.hit" ]; then
    echo "isolated: GUARD – written outside the run's own folders: $(cat "$busdir/guard.hit" 2>/dev/null | tr '\n' ' ')$(echo "$new" | tr '\n' ' ')" >&2
    rc=9
fi
trap - TERM INT HUP
cleanup
exit $rc
