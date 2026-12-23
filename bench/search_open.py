"""Shortcut to the first pixels of Search. Run inside native-ui/tests/run.sh.

The same script measures builds that drew Search as a panel in the main window.
"""

import ctypes as c
import os
import sys
from pathlib import Path
from time import monotonic as now
from time import sleep

import gi

gi.require_version("Gdk", "3.0")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "native-ui/tests"))
from crash import serve, shell, window
from flow import terminal_active, wait
from gi.repository import Gdk

ROUNDS = 40
KEYSYMS = {"ctrl": 0xFFE3, "shift": 0xFFE1, "escape": 0xFF1B, "p": 0x70, "f": 0x66}


def exercise():
    x = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(x.XOpenDisplay(None))
    codes = {name: x.XKeysymToKeycode(display, s) for name, s in KEYSYMS.items()}
    root = Gdk.get_default_root_window()

    def press(*names):
        for name in names:
            xt.XTestFakeKeyEvent(display, codes[name], 1, 0)
        for name in reversed(names):
            xt.XTestFakeKeyEvent(display, codes[name], 0, 0)
        x.XFlush(display)

    def grab():
        # Both designs cover this part of an empty terminal.
        return Gdk.pixbuf_get_from_window(root, 300, 500, 200, 60).get_pixels()

    def until(check):
        deadline = now() + 5
        while not check():
            if now() > deadline:
                raise TimeoutError("Expected pixels missing")
            sleep(0.0005)

    wait("terminal", terminal_active)
    sleep(1)
    blank = grab()
    for name, key in (("Commands", "p"), ("Terminal", "f")):
        times = []
        for _ in range(ROUNDS):
            start = now()
            press("ctrl", "shift", key)
            until(lambda: grab() != blank)
            times.append((now() - start) * 1000)
            sleep(0.3)
            press("escape")
            until(lambda: grab() == blank)
            sleep(0.3)
        first, *rest = times
        rest.sort()
        print(
            f"{name}: first {first:.1f} ms, median {rest[len(rest) // 2]:.1f},"
            f" p95 {rest[int(len(rest) * 0.95)]:.1f}, max {rest[-1]:.1f}",
            flush=True,
        )
    x.XCloseDisplay(display)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        sys.exit("Run via native-ui/tests/run.sh on a private display.")
    with serve() as (_, api):
        shell(api)
        with window(1):
            exercise()
