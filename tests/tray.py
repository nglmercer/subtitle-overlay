"""Stand in for a Linux panel on the test's private D-Bus session."""

import os
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").exists()
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
interface = "org.kde.StatusNotifierWatcher"
name = dbus.service.BusName(interface, bus, do_not_queue=True)


class Watcher(dbus.service.Object):
    @dbus.service.method(interface, in_signature="s", out_signature="")
    def RegisterStatusNotifierItem(self, item):
        (runtime / "registered").write_text(str(item))

    @dbus.service.method(
        "org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v"
    )
    def Get(self, iface, prop):
        return self.GetAll(iface)[prop]

    @dbus.service.method(
        "org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}"
    )
    def GetAll(self, iface):
        return {
            "IsStatusNotifierHostRegistered": dbus.Boolean(True),
            "ProtocolVersion": 0,
            "RegisteredStatusNotifierItems": dbus.Array([], signature="s"),
        }


obj = Watcher(name, "/StatusNotifierWatcher")
print("ready", flush=True)
GLib.MainLoop().run()
