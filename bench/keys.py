#!/usr/bin/python3
"""Measure XTest key-down to X11 pixel readback, not panel latency."""

import ctypes as c
import os
import subprocess as sp
import sys
import tempfile
from contextlib import closing
from pathlib import Path
from time import monotonic, sleep

from daemon import Client, painters, report
from gui import ROOT, process


def measure(client):
    import gi

    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk

    x = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = c.c_void_p
    d = c.c_void_p(x.XOpenDisplay(None))
    root = Gdk.get_default_root_window()
    add, erase = (x.XKeysymToKeycode(d, code) for code in (ord("x"), 0xFF08))

    def grab():
        return Gdk.pixbuf_get_from_window(root, 0, 60, 170, 110).get_pixels()

    def key(code):
        xt.XTestFakeKeyEvent(d, code, 1, 0)
        xt.XTestFakeKeyEvent(d, code, 0, 0)
        x.XFlush(d)

    def toggle(target, code):
        start = monotonic()
        key(code)
        while grab() != target:
            if monotonic() - start > 2:
                raise TimeoutError("expected shell image missing")
            sleep(0.001)
        return (monotonic() - start) * 1000

    def spawn(argv, marker):
        sid = client.call(op="spawn", cols=100, rows=40, argv=argv)["id"]
        client.see(sid, marker)
        return sid

    def shell():
        return spawn(["bash", "--noprofile", "--norc", "-i"], "$")

    def sample(name):
        times = []
        for _ in range(50):
            times.append(toggle(typed, add))
            times.append(toggle(blank, erase))
        times.sort()
        report(
            name,
            events=len(times),
            ms=[round(times[i], 2) for i in [49, 94, 98, 99]],
            load=os.getloadavg()[0],
        )

    sid = shell()
    with process(
        sys.executable, "-m", "ui.app", Path.home() / "socket", str(sid), cwd=ROOT
    ):
        sp.run(
            [
                "xdotool",
                "search",
                "--sync",
                "--onlyvisible",
                "--name",
                "GladTerm · Session",
                "windowfocus",
            ],
            check=True,
            timeout=10,
        )
        sleep(0.6)
        blank = grab()
        key(add)
        client.see(sid, "$ x")
        sleep(0.3)
        typed = grab()
        assert typed != blank
        toggle(blank, erase)
        sample("one")
        other = [shell() for _ in range(49)]
        sample("fifty")
        painters(client, other[:10])
        then = monotonic() + 0.2
        for session in other[:10]:
            client.send(session, f"background {then}")
        sleep(0.3)
        sample("forty shell plus ten painters")
        report("seconds_since_paint_start", seconds=monotonic() - then)
    x.XCloseDisplay(d)


if __name__ == "__main__":
    if "--private" in sys.argv:
        with process(
            ROOT / "target/release/gladtermd", Path.home() / "socket", cwd=Path.home()
        ):
            sleep(0.2)
            with closing(Client(Path.home() / "socket")) as client:
                measure(client)
    else:
        with tempfile.TemporaryDirectory() as home:
            sp.run(
                [
                    "xvfb-run",
                    "-a",
                    "-s",
                    "-screen 0 1600x1100x24",
                    sys.executable,
                    __file__,
                    "--private",
                ],
                env={
                    "GDK_BACKEND": "x11",
                    "PATH": os.environ["PATH"],
                    "PS1": "$ ",
                    "LANG": "C.UTF-8",
                    "GLADTERM_UPDATE_PORT": "0",
                    "PIPEWIRE_REMOTE": "none",
                    "PULSE_SERVER": "unix:/dev/null",
                    "ALSA_CONFIG_PATH": "/dev/null",
                    "HOME": home,
                },
                check=True,
            )
