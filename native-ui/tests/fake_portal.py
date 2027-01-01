"""Stand in for xdg-desktop-portal on a private bus. Never run it on a real one.

The next answer comes from the file "answer": ok, cancel, refuse or wait."""

import json
import os
import sys
from pathlib import Path

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

SCREENSHOT = "org.freedesktop.portal.Screenshot"
CHOOSER = "org.freedesktop.portal.FileChooser"


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass


class Portal(dbus.service.Object):
    def __init__(self, bus, folder):
        name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
        super().__init__(name, "/org/freedesktop/portal/desktop")
        self.bus = bus
        self.folder = folder

    def reply(self, method, parent, options, sender, results):
        with (self.folder / "calls").open("a") as log:
            log.write(json.dumps([method, parent, options]) + "\n")
        client = sender.removeprefix(":").replace(".", "_")
        token = options["handle_token"]
        path = f"/org/freedesktop/portal/desktop/request/{client}/{token}"
        answer = (self.folder / "answer").read_text()
        request = Request(self.bus, path)
        # The signal goes out before the method returns, as a fast portal may do.
        if answer != "wait":
            code = ["ok", "cancel", "refuse"].index(answer)
            request.Response(code, {} if code else results)
        request.remove_from_connection()
        return dbus.ObjectPath(path)

    @dbus.service.method(
        SCREENSHOT, in_signature="sa{sv}", out_signature="o", sender_keyword="sender"
    )
    def Screenshot(self, parent, options, sender=None):
        shot = self.folder / "Shot 1.png"
        if shot.exists():
            shot.touch()  # A desktop writes the file during the request.
        uri = shot.as_uri()
        return self.reply("Screenshot", parent, options, sender, {"uri": uri})

    @dbus.service.method(
        SCREENSHOT, in_signature="sa{sv}", out_signature="o", sender_keyword="sender"
    )
    def PickColor(self, parent, options, sender=None):
        color = dbus.Struct((0.2, 0.4, 0.8), signature="ddd")
        return self.reply("PickColor", parent, options, sender, {"color": color})

    @dbus.service.method(
        CHOOSER, in_signature="ssa{sv}", out_signature="o", sender_keyword="sender"
    )
    def SaveFile(self, parent, _title, options, sender=None):
        uris = dbus.Array([(self.folder / "mine.png").as_uri()], signature="s")
        return self.reply("SaveFile", parent, options, sender, {"uris": uris})


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    DBusGMainLoop(set_as_default=True)
    service = Portal(dbus.SessionBus(), Path(sys.argv[1]))
    GLib.MainLoop().run()
