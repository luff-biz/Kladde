#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Checks of round 15 with real processes: orphans after SIGKILL, D-Bus action
# export, keys of saved commands from settings.json. Run INSIDE tools/isolated.sh
# (own XDG folders, own D-Bus without activatable services):
#   tools/isolated.sh sh tools/check-run15.sh
set -u
GUI="$PWD/target/debug/kladde-gtk"
cfg="$XDG_CONFIG_HOME/kladde"
work="$KLADDE_ISOLATED/work"
mkdir -p "$cfg" "$work"
export KLADDE_DEBUG_NO_WINDOW=1
fail=0
settings() { # profile accel
    cat > "$cfg/settings.json" <<EOF
{ "run_enabled": true, "shortcut_profile": $1, "restore_session": false,
  "run_commands": [ { "name": "Marker", "command": "touch '$work/marker'", "accel": "$2" } ] }
EOF
}
# this run's own test processes ("sleep 301.<token>"): parallel runs don't disturb each other
tok="$$$(date +%N)"
count_sleeps() { pgrep -fc "^sleep 30[12]\\.$tok\$" || true; }
start_gui() { # log, env…
    log=$1; shift
    env "$@" timeout --foreground -k5 60 "$GUI" > "$work/$log" 2>&1 &
    tpid=$!
    sleep 3
    gpid=$(pgrep -P "$tpid" kladde-gtk || echo "$tpid")
}

# 1. a running command and its children end when Kladde is killed (SIGKILL)
settings 0 ""
start_gui orphan.log KLADDE_DEBUG_RUN="sleep 301.$tok & sleep 302.$tok"
before=$(count_sleeps)
kill -KILL "$gpid" 2>/dev/null
wait "$tpid" 2>/dev/null
sleep 2
left=$(count_sleeps)
if [ "$before" = 2 ] && [ "$left" = 0 ]; then echo "check-run15: 1-no-orphans-after-sigkill PASS"; else echo "check-run15: 1-no-orphans-after-sigkill FAIL before=$before left=$left"; fail=1; fi
pkill -KILL -f "^sleep 30[12]\\.$tok\$" 2>/dev/null

# 2. no "Ausführen" (and no saving/closing/replacing) through org.gtk.Actions
settings 0 ""
rm -f "$work/marker"
start_gui dbus.log
path=/app/kladde/Kladde/window/1
list=$(gdbus call --session --dest app.kladde.Kladde --object-path "$path" --method org.gtk.Actions.List 2>&1)
gdbus call --session --dest app.kladde.Kladde --object-path "$path" --method org.gtk.Actions.Activate run-saved "[<0>]" "{}" > /dev/null 2>&1
gdbus call --session --dest app.kladde.Kladde --object-path "$path" --method org.gtk.Actions.Activate run-dialog "[]" "{}" > /dev/null 2>&1
sleep 2
exported=""
for a in run-saved run-dialog open-terminal run-manage run-enable open-browser save save-as save-all close close-all replace-all replace-all-docs reload macro-play preferences; do
    case "$list" in *"'$a'"*) exported="$exported $a" ;; esac
done
if [ ! -e "$work/marker" ] && [ -z "$exported" ]; then
    echo "check-run15: 2-no-dbus-activation PASS"
else
    echo "check-run15: 2-no-dbus-activation FAIL marker=$( [ -e "$work/marker" ] && echo created || echo none) exported:$exported"
    fail=1
fi
echo "check-run15:   window actions exported now: $(echo "$list" | tr -d '\n' | cut -c1-400)"
echo "check-run15:   app actions exported now: $(gdbus call --session --dest app.kladde.Kladde --object-path /app/kladde/Kladde --method org.gtk.Actions.List 2>&1 | tr -d '\n' | cut -c1-400)"
kill -TERM "$gpid" 2>/dev/null
wait "$tpid" 2>/dev/null

# 4. a key from settings.json that a command of Kladde uses (GNOME: Ctrl+Q quits)
settings 1 "<Ctrl>q"
keys=$(KLADDE_DEBUG_PRINT_ACCELS=1 timeout --foreground -k5 30 "$GUI" 2>&1 | grep "kladde-debug: accel")
case "$keys" in
    *'run-saved(0)=[]'*) echo "check-run15: 4-conflicting-key-from-settings-dropped PASS" ;;
    *) echo "check-run15: 4-conflicting-key-from-settings-dropped FAIL $keys"; fail=1 ;;
esac
echo "check-run15: left kladde=$(sh tools/own-count.sh) sleep=$(pgrep -fc "^sleep 30[12]\\.$tok" || true)"
exit $fail
