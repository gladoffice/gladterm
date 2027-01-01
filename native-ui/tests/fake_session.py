"""Stand in for the session manager of GNOME on a private bus.

The file "held" in the folder has the JSON list of what holds back a logout now."""

import json
import os
import sys
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME = "org.gnome.SessionManager"


class Session(dbus.service.Object):
    def __init__(self, bus, folder):
        super().__init__(dbus.service.BusName(NAME, bus), "/org/gnome/SessionManager")
        self.folder = folder
        self.held = {}
        self.last = 0
        self.write()

    def write(self):
        new = self.folder / "new"
        new.write_text(json.dumps(list(self.held.values())))
        new.replace(self.folder / "held")

    @dbus.service.method(NAME, in_signature="susu", out_signature="u")
    def Inhibit(self, app, window, reason, flags):
        self.last += 1
        self.held[self.last] = [app, reason, flags]
        self.write()
        return dbus.UInt32(self.last)

    @dbus.service.method(NAME, in_signature="u")
    def Uninhibit(self, cookie):
        del self.held[int(cookie)]
        self.write()


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    DBusGMainLoop(set_as_default=True)
    service = Session(dbus.SessionBus(), Path(sys.argv[1]))
    GLib.MainLoop().run()
