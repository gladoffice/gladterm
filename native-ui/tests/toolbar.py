"""Use native-ui/tests/run.sh native-ui/tests/toolbar.py with Weston and Xvfb."""

import os
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

import numpy as np
from crash import serve, shell
from flow import CLI, click, wait, x
from PIL import ImageGrab


def pixels():
    return np.asarray(ImageGrab.grab(xdisplay=os.environ["DISPLAY"]))


def origin():
    # The compositor picks the origin and returns a different size in full screen.
    mask = (pixels() == (27, 40, 57)).all(axis=-1)
    y = mask.sum(axis=1).argmax()
    if mask[y].sum() > 900:
        xs = np.where(mask[y])[0]
        return int(xs[0]), int(y), int(xs[-1] - xs[0] + 1)


def exercise(api):
    left, top, width = wait("mapped GladTerm", origin)

    if "--actions" in sys.argv:
        x("key", "ctrl+shift+y")
        wait("maximized to desktop width", lambda: window_of_width(1440))
        x("key", "ctrl+shift+y")
        wait("unmaximized", lambda: window_of_width(width))
        x("key", "ctrl+shift+i")
        wait("minimized by shortcut", lambda: not origin())
        assert api.call("list")["sessions"][0]["controlled"]
        print("Maximize, restore and minimize shortcuts kept the PTY attached.")
        return

    def choose(xpos):
        click(left + xpos, top + 25)
        x("mousemove", left + 180, top + 30)

    def active(xpos):
        image = pixels()[top + 10 : top + 40, left + xpos : left + xpos + 80]
        return ((image == (56, 189, 248)).all(axis=-1)).sum() > 1500

    def menu_visible():
        body = pixels()[top + 72 : top + 208, left + 18 : left + 260]
        return ((body == (27, 40, 57)).all(axis=-1)).sum() > 15_000

    choose(27)
    wait("application menu", menu_visible)
    x("type", "ignored")
    x("key", "Escape")
    wait("closed without typing", lambda: not menu_visible())
    choose(27)
    wait("reopened menu", menu_visible)
    click(left + 86, top + 174)
    wait("Plugins panel", lambda: not active(623) and not menu_visible())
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
        left + 340,
        top + 25,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        left + 340 + dx,
        top + 60,
        "sleep",
        0.2,
        "mouseup",
        1,
    )
    left, top = left + dx, top + 35
    wait("window moved", lambda: origin() == (left, top, width))
    choose(width - 57)
    wait("full screen", lambda: origin() == (0, 0, 1440))
    click(1440 - 57, 25)
    left, top, width = wait("restored", lambda: window_of_width(width))
    x(
        "mousemove",
        left + width - 2,
        top + 420,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove_relative",
        50,
        0,
        "sleep",
        0.2,
        "mouseup",
        1,
    )
    left, top, width = wait("window resized", lambda: window_of_width(width + 50))
    choose(width - 95)
    wait("minimized", lambda: not origin())
    assert api.call("list")["sessions"][0]["controlled"]
    print("Menu, Plugins, Reader, Bash, move, full screen, resize and minimize OK")


def window_of_width(width):
    bounds = origin()
    if bounds and bounds[2] == width:
        return bounds


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh in an isolated desktop")
    if "--actions" in sys.argv:
        config = Path.home() / ".config/gladterm"
        config.mkdir(parents=True)
        (config / "keys.json").write_text(
            '{"window.maximize":"ctrl-shift-y","window.minimize":"ctrl-shift-i"}'
        )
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
                    except Exception:
                        ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(
                            "native-ui/target/failed-toolbar.png"
                        )
                        raise
                    finally:
                        app.terminate()
        finally:
            compositor.terminate()
