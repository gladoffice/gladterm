"""Follow live color changes on a private D-Bus without changing desktop settings."""

import os
import subprocess
import sys
import threading

import dbus
import dbus.service
from crash import serve, shell, window
from dbus.mainloop.glib import DBusGMainLoop
from flow import count, wait, x
from gi.repository import GLib
from preferences import settings
from workspace import title

iface = "org.freedesktop.portal.Settings"
ns = "org.freedesktop.appearance"
key = "color-scheme"


class Portal(dbus.service.Object):
    mode = 1

    @dbus.service.method(
        "org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v"
    )
    def Get(self, interface, name):
        return dbus.UInt32(2)

    @dbus.service.method(
        "org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}"
    )
    def GetAll(self, interface):
        return {"version": dbus.UInt32(2)}

    @dbus.service.method(iface, in_signature="ss", out_signature="v")
    def ReadOne(self, n, k):
        if k == key:
            return dbus.UInt32(self.mode)
        raise dbus.exceptions.DBusException("Unknown setting")

    @dbus.service.method(iface, in_signature="ss", out_signature="v")
    def Read(self, n, k):
        return dbus.UInt32(self.ReadOne(n, k), variant_level=2)

    @dbus.service.signal(iface, signature="ssv")
    def SettingChanged(self, n, k, value):
        pass

    def switch(self, mode):
        self.mode = mode
        self.SettingChanged(ns, key, dbus.UInt32(mode))


def exercise():
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus=bus)
    p = Portal(name, "/org/freedesktop/portal/desktop")
    loop = GLib.MainLoop()
    threading.Thread(target=loop.run, daemon=True).start()
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            settings(wid)
            x("key", "alt+4", "ctrl+s")
            title(wid, "Session 1")

            def grid(rgb):
                return count(rgb, (60, 200, 860, 620)) > 300000

            dark, light = (16, 21, 30), (255, 255, 255)
            wait("initial dark from private portal", lambda: grid(dark))
            p.switch(2)
            wait("light from XDG", lambda: grid(light))
            settings(wid, (3, 105, 177))
            p.switch(1)
            wait(
                "changed while editing",
                lambda: count((16, 21, 30), (116, 345, 460, 420)) > 5000,
            )
            x("key", "ctrl+s")
            title(wid, "Session 1")
            wait("dark after settings", lambda: grid(dark))
            p.switch(2)
            wait("restore light", lambda: grid(light))
    print("Live XDG Settings signal re-rendered System, including while editing.")
    loop.quit()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if len(sys.argv) == 1:
        subprocess.run(
            ["dbus-run-session", "--", sys.executable, __file__, "--private"],
            check=True,
        )
    else:
        exercise()
