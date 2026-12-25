"""Stand in for the notifications of a desktop on a private bus.

Prints "ready", then one JSON line per notification and per withdrawal. The file
"click" in the folder makes it click the next one."""

import json
import os
import sys
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME = "org.freedesktop.Notifications"


class Notifications(dbus.service.Object):
    def __init__(self, bus, folder):
        super().__init__(
            dbus.service.BusName(NAME, bus), "/org/freedesktop/Notifications"
        )
        self.folder = folder
        self.last = 0

    @dbus.service.method(NAME, in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, replaces, icon, title, body, actions, hints, timeout):
        self.last += 1
        shown = {"id": self.last, "title": title, "body": body}
        shown["transient"] = bool(hints.get("transient", False))
        print(json.dumps(shown), flush=True)
        click = self.folder / "click"
        if click.exists():
            click.unlink()
            GLib.timeout_add(200, self.click, self.last)
        return self.last

    def click(self, number):
        self.ActionInvoked(number, "default")
        self.NotificationClosed(number, 2)

    @dbus.service.method(NAME, in_signature="u")
    def CloseNotification(self, number):
        print(json.dumps({"withdrawn": number}), flush=True)
        self.NotificationClosed(number, 3)

    @dbus.service.method(NAME, out_signature="as")
    def GetCapabilities(self):
        return ["actions", "body", "body-markup"]

    @dbus.service.method(NAME, out_signature="ssss")
    def GetServerInformation(self):
        return "fake", "GladTerm", "1", "1.2"

    @dbus.service.signal(NAME, signature="us")
    def ActionInvoked(self, number, action):
        pass

    @dbus.service.signal(NAME, signature="uu")
    def NotificationClosed(self, number, reason):
        pass


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    DBusGMainLoop(set_as_default=True)
    service = Notifications(dbus.SessionBus(), Path(sys.argv[1]))
    print("ready", flush=True)
    GLib.MainLoop().run()
