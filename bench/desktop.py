#!/usr/bin/python3
"""Compare the two unmodified GladTerm clients in a private Xvfb session."""

import ctypes as c
import json
import os
import random
import shlex
import subprocess as sp
import sys
import tempfile
from contextlib import closing, contextmanager
from pathlib import Path
from time import monotonic as now
from time import sleep

from daemon import Client, memory, report, wait_until
from gui import DURATION, HERE, ROOT, calibrate, cpu, measure, paint_control, process

CLIENTS = {
    "gtk": [sys.executable, "-m", "ui.app"],
    "gpui": [ROOT / "native-ui/target/release/gladterm-ui"],
}


def xdo(*args):
    return sp.check_output(["xdotool", *args], text=True, timeout=15).strip()


def until(check, *, timeout=4):
    deadline = now() + timeout
    while not check():
        if now() > deadline:
            raise TimeoutError("Expected pixels or process state missing")
        sleep(0.001)


@contextmanager
def controls(title="GladTerm.*Session"):
    window = xdo("search", "--sync", "--onlyvisible", "--name", title)
    xdo("windowmove", window, "0", "0", "windowfocus", window)
    x = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.restype = c.c_void_p
    d = c.c_void_p(x.XOpenDisplay(None))
    x.XDefaultRootWindow.restype = x.XCreateSimpleWindow.restype = c.c_ulong
    root = c.c_ulong(x.XDefaultRootWindow(d))
    cover = c.c_ulong(x.XCreateSimpleWindow(d, root, 0, 0, 1600, 1100, 0, 0, 0))
    target = c.c_ulong(int(window))
    codes = {s: x.XKeysymToKeycode(d, s) for s in (ord("x"), 0xFF08, 0xFFC3)}

    def press(symbol):
        xt.XTestFakeKeyEvent(d, codes[symbol], 1, 0)
        xt.XTestFakeKeyEvent(d, codes[symbol], 0, 0)
        x.XFlush(d)

    def unmap(hidden):
        (x.XUnmapWindow if hidden else x.XMapWindow)(d, target)
        x.XSync(d, 0)

    def obscure(hidden):
        (x.XMapRaised if hidden else x.XUnmapWindow)(d, cover)
        x.XSync(d, 0)

    try:
        yield window, press, unmap, obscure
    finally:
        x.XCloseDisplay(d)


def timed(press, symbol, grab, wanted):
    start = now()
    press(symbol)
    until(lambda: grab() == wanted)
    return round((now() - start) * 1000, 2)


def keyboard(name, press, grab, *, check=None):
    blank = grab()
    press(ord("x"))
    if check:
        check()
    sleep(0.4)
    typed = grab()
    if typed == blank:
        raise ValueError("No visible shell echo")
    timed(press, 0xFF08, grab, blank)

    rng = random.Random(47)
    times = []
    for _ in range(50):
        for symbol, image in ((ord("x"), typed), (0xFF08, blank)):
            sleep(rng.uniform(0, 0.035))
            times.append(timed(press, symbol, grab, image))
    times.sort()
    report(name, events=len(times), ms=[times[i] for i in [49, 94, 98, 99]])


def hidden(name, hide, processes, send, serial):
    send("set 0")
    until(lambda: serial() == 0)
    hide(True)
    start = now() + 0.3
    send(f"120 {start} rich")
    wait_until(start)
    before = {k: cpu(p) for k, p in processes.items()}
    wait_until(start + DURATION)
    cpu_pct = {
        k: round(100 * (cpu(p) - before[k]) / DURATION, 2) for k, p in processes.items()
    }
    stamps = Path.home() / "stamps"
    until(stamps.exists)
    count = len(json.loads(stamps.read_text()))
    stamps.unlink()
    if count != 120 * DURATION:
        raise ValueError("Incomplete hidden workload")
    pss = {k: memory(p)["Pss"] for k, p in processes.items()}
    start = now()
    hide(False)
    until(lambda: serial() == count)
    report(
        name,
        cpu_pct=cpu_pct,
        pss_kib=pss,
        restore_ms=round((now() - start) * 1000, 2),
    )


def exercise(name, sock, daemon, client):
    import gi

    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk

    root = Gdk.get_default_root_window()

    def grab():
        return Gdk.pixbuf_get_from_window(root, 0, 60, 170, 110).get_pixels()

    info = client.call(
        op="spawn", cols=100, rows=40, argv=["bash", "--noprofile", "--norc", "-i"]
    )
    sid = info["id"]
    client.see(sid, "$")

    with (
        paint_control(Path.home()) as send,
        process(
            *CLIENTS[name], sock, str(sid), cwd=ROOT
        ) as gui,
        controls() as (window, press, unmap, obscure),
    ):
        sleep(2)
        report(
            name + "/env", load=os.getloadavg(), geo=xdo("getwindowgeometry", window)
        )
        keyboard(name + "/bash", press, grab, check=lambda: client.see(sid, "$ x"))
        cmd = shlex.join([sys.executable, str(HERE), "--paint"])
        xdo("type", "--delay", "10", r"printf '\033[2J\033[H' && exec " + cmd)
        xdo("key", "Return")
        frame = client.see(sid, ">>> Frame")
        if (frame["cols"], frame["rows"]) != (100, 40):
            raise ValueError("Unexpected PTY geometry")
        sleep(0.6)
        processes = {"gladtermd": daemon, "cli": info["pid"], "gui": gui}
        grid = calibrate(send)
        for rate in (0, 20, 120):
            measure(name + "/grid", rate, processes, send, grid, Path.home())

        hidden(name + "/obscured", obscure, processes, send, grid)
        hidden(name + "/unmapped", unmap, processes, send, grid)
    client.call(op="close", id=sid)


def run(order):
    sock = Path.home() / "sock"
    for name in order:
        with process(ROOT / "target/release/gladtermd", sock, cwd=Path.home()) as daemon:
            until(sock.exists)
            with closing(Client(sock)) as client:
                exercise(name, sock, daemon, client)


if __name__ == "__main__":
    if "--private" in sys.argv:
        run(sys.argv[2:])
    else:
        with tempfile.TemporaryDirectory() as home:
            sp.run(
                [
                    "xvfb-run",
                    "-a",
                    "-n",
                    "140",
                    "-s",
                    "-screen 0 1600x1100x24",
                    "dbus-run-session",
                    "--",
                    sys.executable,
                    __file__,
                    "--private",
                    *(sys.argv[1:] or CLIENTS),
                ],
                check=True,
                env={
                    "HOME": home,
                    "XDG_RUNTIME_DIR": home,
                    "PATH": os.environ["PATH"],
                    "PS1": "$ ",
                    "LANG": "C.UTF-8",
                    "GDK_BACKEND": "x11",
                    "GIO_USE_VFS": "local",
                    "NO_AT_BRIDGE": "1",
                    "GLADTERM_GPU": "1",
                    "GLADTERM_UPDATE_PORT": "0",
                    "PIPEWIRE_REMOTE": "none",
                    "PULSE_SERVER": "unix:/dev/null",
                    "ALSA_CONFIG_PATH": "/dev/null",
                    "LP_NUM_THREADS": "3",
                    "VK_DRIVER_FILES": "/usr/share/vulkan/icd.d/lvp_icd.json",
                },
            )
