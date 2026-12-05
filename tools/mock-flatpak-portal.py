#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Issue #40: a stand-in for the Flatpak portal (org.freedesktop.portal.Flatpak)
on the ISOLATED session bus of tools/isolated.sh – the checks of the update
notice (tools/run-r40.sh). Never run it on the real session bus.

  MOCK_PORTAL_LOG   file: one line per call (CreateUpdateMonitor, Update, Close, Spawn …)
  MOCK_PORTAL_MODE  ok (default) | fail (Update ends with an error) |
                    refuse (CreateUpdateMonitor refuses, like a bundle without a
                    repository)
  MOCK_PORTAL_READY file written once the name is owned

After CreateUpdateMonitor: UpdateAvailable after 0.5 s and again after 3 s.
Update: Progress 40 %, 80 %, then done (status 2) – or an error (status 3).
Spawn: noted, answers a process id.
"""
import os
import sys

from gi.repository import Gio, GLib

if "kl." not in os.environ.get("DBUS_SESSION_BUS_ADDRESS", "") and "kb." not in os.environ.get("DBUS_SESSION_BUS_ADDRESS", ""):
    sys.exit("mock-flatpak-portal: only on the isolated bus of tools/isolated.sh")

XML = """
<node>
  <interface name="org.freedesktop.portal.Flatpak">
    <method name="CreateUpdateMonitor"><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
    <method name="Spawn">
      <arg type="ay" direction="in"/><arg type="aay" direction="in"/><arg type="a{uh}" direction="in"/>
      <arg type="a{ss}" direction="in"/><arg type="u" direction="in"/><arg type="a{sv}" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
    <property name="version" type="u" access="read"/>
  </interface>
  <interface name="org.freedesktop.portal.Flatpak.UpdateMonitor">
    <method name="Update"><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/></method>
    <method name="Close"/>
    <signal name="UpdateAvailable"><arg type="a{sv}"/></signal>
    <signal name="Progress"><arg type="a{sv}"/></signal>
  </interface>
</node>
"""
node = Gio.DBusNodeInfo.new_for_xml(XML)
mode = os.environ.get("MOCK_PORTAL_MODE", "ok")
log_path = os.environ.get("MOCK_PORTAL_LOG", "/dev/null")
loop = GLib.MainLoop()
conn = None
monitors = []


def log(line):
    with open(log_path, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def emit(path, name, d):
    conn.emit_signal(None, path, "org.freedesktop.portal.Flatpak.UpdateMonitor", name, GLib.Variant("(a{sv})", (d,)))
    return False


def monitor_call(c, sender, path, iface, method, params, inv):
    log(f"{method} {path}")
    if method == "Update":
        inv.return_value(None)
        steps = [(200, {"status": GLib.Variant("u", 0), "progress": GLib.Variant("u", 40), "n_ops": GLib.Variant("u", 1), "op": GLib.Variant("u", 0)}),
                 (400, {"status": GLib.Variant("u", 0), "progress": GLib.Variant("u", 80), "n_ops": GLib.Variant("u", 1), "op": GLib.Variant("u", 0)})]
        if mode == "fail":
            steps.append((600, {"status": GLib.Variant("u", 3), "error": GLib.Variant("s", "org.freedesktop.Flatpak.Error.Mock"),
                                "error_message": GLib.Variant("s", "mock: the repository could not be reached")}))
        else:
            steps.append((600, {"status": GLib.Variant("u", 2), "progress": GLib.Variant("u", 100)}))
        for ms, d in steps:
            GLib.timeout_add(ms, emit, path, "Progress", d)
    else:
        inv.return_value(None)


def portal_call(c, sender, path, iface, method, params, inv):
    if method == "CreateUpdateMonitor":
        opts = params.unpack()[0]
        log(f"CreateUpdateMonitor {sorted(opts)}")
        if mode == "refuse":
            inv.return_dbus_error("org.freedesktop.portal.Error.Failed", "mock: not installed from a repository")
            return
        token = opts.get("handle_token", "t")
        mpath = "/org/freedesktop/portal/Flatpak/update_monitor/" + sender[1:].replace(".", "_") + "/" + token
        if mpath not in monitors:
            c.register_object(mpath, node.interfaces[1], monitor_call, None, None)
            monitors.append(mpath)
        inv.return_value(GLib.Variant("(o)", (mpath,)))
        info = {"running-commit": GLib.Variant("s", "a" * 64), "local-commit": GLib.Variant("s", "a" * 64), "remote-commit": GLib.Variant("s", "b" * 64)}
        GLib.timeout_add(500, emit, mpath, "UpdateAvailable", info)
        GLib.timeout_add(3000, emit, mpath, "UpdateAvailable", info)
    elif method == "Spawn":
        cwd, argv, fds, envs, flags, opts = params.unpack()
        args = [bytes(a).rstrip(b"\0").decode() for a in argv]
        log(f"Spawn argv={args} flags={flags} cwd={bytes(cwd).rstrip(bytes([0])).decode()}")
        inv.return_value(GLib.Variant("(u)", (4242,)))


def get_prop(c, sender, path, iface, name):
    return GLib.Variant("u", 7)


def on_bus(c, name):
    global conn
    conn = c
    c.register_object("/org/freedesktop/portal/Flatpak", node.interfaces[0], portal_call, get_prop, None)


def on_name(c, name):
    ready = os.environ.get("MOCK_PORTAL_READY")
    if ready:
        open(ready, "w").close()


Gio.bus_own_name(Gio.BusType.SESSION, "org.freedesktop.portal.Flatpak", Gio.BusNameOwnerFlags.NONE, on_bus, on_name, lambda c, n: loop.quit())
GLib.timeout_add_seconds(int(os.environ.get("MOCK_PORTAL_SECONDS", "120")), loop.quit)
loop.run()
