"""Stand in for the ScreenCast portal on a private bus and a private PipeWire.

The shared "window" is the PipeWire node named shared. The next answer comes
from the file "answer": ok, cancel or refuse."""

import json
import os
import socket
import subprocess as sp
import sys
from pathlib import Path
from threading import Thread
from time import sleep

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DESKTOP = "/org/freedesktop/portal/desktop"
SCREENCAST = "org.freedesktop.portal.ScreenCast"
PIPEWIRE = f"{os.environ['XDG_RUNTIME_DIR']}/pipewire-0"


def node():
    for item in json.loads(sp.check_output(["pw-dump", "Node"]) or "[]"):
        if item["info"]["props"].get("node.name") == "shared":
            return item["id"]
    return None


def link():
    """A desktop has a session manager that connects the streams.

    PipeWire asks the portal for realtime scheduling, so this must not keep the
    main loop from answering."""
    while True:
        ports = [
            sp.check_output(["pw-link", side], text=True).split()
            for side in ["-o", "-i"]
        ]
        if all(ports) and not sp.call(["pw-link", ports[0][0], ports[1][0]]):
            return
        sleep(0.1)


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass


class Session(dbus.service.Object):
    def __init__(self, portal, path):
        super().__init__(portal.bus, path)
        self.portal = portal

    @dbus.service.method("org.freedesktop.portal.Session")
    def Close(self):
        self.portal.log("Close", {})
        self.remove_from_connection()
        self.portal.session = None

    @dbus.service.signal("org.freedesktop.portal.Session", signature="a{sv}")
    def Closed(self, details):
        pass


class Portal(dbus.service.Object):
    def __init__(self, bus, folder, node):
        name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
        super().__init__(name, DESKTOP)
        self.bus = bus
        self.folder = folder
        self.session = None
        self.node = node

    def log(self, method, options):
        with (self.folder / "calls").open("a") as log:
            log.write(json.dumps([method, options]) + "\n")

    def reply(self, method, options, sender, results):
        self.log(method, options)
        client = sender.removeprefix(":").replace(".", "_")
        path = f"{DESKTOP}/request/{client}/{options['handle_token']}"
        answer = (self.folder / "answer").read_text() if method == "Start" else "ok"
        request = Request(self.bus, path)
        code = ["ok", "cancel", "refuse"].index(answer)
        # The signal goes out before the method returns, as a fast portal may do.
        request.Response(code, {} if code else results)
        request.remove_from_connection()
        return dbus.ObjectPath(path)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, _interface, name):
        return dbus.UInt32({"AvailableSourceTypes": 7, "AvailableCursorModes": 7}[name])

    @dbus.service.method(
        SCREENCAST, in_signature="a{sv}", out_signature="o", sender_keyword="sender"
    )
    def CreateSession(self, options, sender=None):
        path = f"{DESKTOP}/session/test/{options['session_handle_token']}"
        self.session = Session(self, path)
        return self.reply("CreateSession", options, sender, {"session_handle": path})

    @dbus.service.method(
        SCREENCAST, in_signature="oa{sv}", out_signature="o", sender_keyword="sender"
    )
    def SelectSources(self, _session, options, sender=None):
        return self.reply("SelectSources", options, sender, {})

    @dbus.service.method(
        SCREENCAST, in_signature="osa{sv}", out_signature="o", sender_keyword="sender"
    )
    def Start(self, _session, _parent, options, sender=None):
        about = dbus.Dictionary({"source_type": dbus.UInt32(2)}, signature="sv")
        stream = dbus.Struct((dbus.UInt32(self.node), about), signature="ua{sv}")
        streams = dbus.Array([stream], signature="(ua{sv})")
        return self.reply("Start", options, sender, {"streams": streams})

    @dbus.service.method(SCREENCAST, in_signature="oa{sv}", out_signature="h")
    def OpenPipeWireRemote(self, _session, _options):
        Thread(target=link, daemon=True).start()
        with socket.socket(socket.AF_UNIX) as remote:
            remote.connect(PIPEWIRE)
            return dbus.types.UnixFd(remote)

    @dbus.service.method("test.Desktop")
    def EndSharing(self):
        """The user presses the sharing indicator of the desktop."""
        self.session.Closed({})


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    DBusGMainLoop(set_as_default=True)
    while (shared := node()) is None:
        sleep(0.1)
    service = Portal(dbus.SessionBus(), Path(sys.argv[1]), shared)
    GLib.MainLoop().run()
