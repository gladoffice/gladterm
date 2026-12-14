"""Use native-ui/tests/run.sh native-ui/tests/toolbar.py with Weston and Xvfb."""

import os
import subprocess as sp
from pathlib import Path
from time import sleep

import numpy as np
from crash import serve, shell
from flow import CLI, click, wait, x
from PIL import ImageGrab


def pixels():
    return np.asarray(ImageGrab.grab(xdisplay=os.environ["DISPLAY"]))


def origin():
    # The toolbar bottom border spans the whole window. The compositor
    # decides where the window goes on first map.
    mask = (pixels() == (39, 53, 70)).all(axis=-1)
    y = mask.sum(axis=1).argmax()
    if mask[y].sum() > 900:
        return int(np.where(mask[y])[0][0]), int(y) - 51


def exercise(api):
    left, top = wait("mapped GladTerm", origin)

    def choose(xpos):
        click(left + xpos, top + 25)
        x("mousemove", left + 180, top + 30)

    def active(xpos):
        image = pixels()[top + 10 : top + 40, left + xpos : left + xpos + 80]
        return ((image == (132, 230, 206)).all(axis=-1)).sum() > 1500

    choose(571)
    wait("Plugins panel", lambda: not origin())
    x("key", "Escape")
    wait("return from Plugins", lambda: active(623))
    choose(780)
    wait("Reader by click", lambda: active(735))
    choose(668)
    wait("Terminal by click", lambda: active(623))
    x("type", "echo $((7*9))")
    x("key", "Return")

    def output():
        rows = api.call("poll", id=1, after=0, wait=0)["lines"]
        return any("".join(run[1] for run in row) == "63" for row in rows)

    wait("typing reaches original Bash", output)
    dx = 130 if left < 330 else -130
    x(
        "mousemove",
        left + 220,
        top + 25,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        left + 220 + dx,
        top + 60,
        "sleep",
        0.2,
        "mouseup",
        1,
    )
    wait("window moved", lambda: origin() == (left + dx, top + 35))
    print("Plugins, Reader, Bash and Wayland window drag OK")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh in an isolated desktop")
    with sp.Popen(
        [
            "weston",
            "--backend=x11",
            "--renderer=pixman",
            "--width=1440",
            "--height=1020",
            "--socket=wltest",
            "--idle-time=0",
            "--no-config",
        ]
    ) as compositor:
        try:
            wait("weston", (Path.home() / "wltest").is_socket)
            sleep(0.6)
            wid = x("search", "--onlyvisible", "--name", ".*").splitlines()[-1]
            x("windowfocus", wid, "mousemove", 130, 90)
            with serve() as (_, api):
                shell(api)
                env = os.environ | {
                    "XDG_SESSION_TYPE": "wayland",
                    "WAYLAND_DISPLAY": "wltest",
                }
                del env["DISPLAY"]
                with sp.Popen([*CLI, "attach", "1"], env=env) as app:
                    try:
                        exercise(api)
                    finally:
                        app.terminate()
        finally:
            compositor.terminate()
