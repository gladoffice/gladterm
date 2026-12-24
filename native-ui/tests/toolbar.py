"""Exercise title bar controls with Weston or --openbox under Xvfb."""

import os
import subprocess as sp
import sys
from pathlib import Path
from time import monotonic, sleep

import classic
import numpy as np
from crash import serve, shell
from flow import CLI, click, wait, x
from PIL import ImageGrab


def pixels():
    return np.asarray(ImageGrab.grab(xdisplay=os.environ["DISPLAY"]))


def origin():
    # The compositor picks the origin and returns a different size in full screen.
    red, green, blue = pixels().transpose(2, 0, 1)
    r, g, b = classic.TOOLBAR
    mask = (red == r) & (green == g) & (blue == b)
    # Weston's wallpaper has single pixels in the same gray. Take unbroken runs.
    for y in np.flatnonzero(mask.sum(axis=1) > 900):
        edges = np.flatnonzero(np.diff(np.pad(mask[y].astype(int), 1)))
        starts, widths = edges[::2], edges[1::2] - edges[::2]
        if widths.max() > 900:
            return int(starts[widths.argmax()]), int(y), int(widths.max())


def mapped_window(app):
    # Software rendering can take longer to start than subsequent interactions.
    deadline = monotonic() + 60
    while app.poll() is None and monotonic() < deadline:
        if bounds := origin():
            break
        sleep(0.25)
    else:
        raise TimeoutError("GladTerm failed to paint its first title bar")
    # Weston delivers no pointer events while its desktop fades in.
    left, top, width = bounds
    x("mousemove", left + 27, top + 25)
    wait(
        "pointer over the logo",
        lambda: tuple(pixels()[top + 26, left + 13]) != classic.TOOLBAR,
    )
    x("mousemove", left + width // 2, top + 300)
    # A fading wallpaper can have the color of the title bar next to it.
    return wait("bounds at rest", origin)


def maximized_drag(api, desktop, bounds):
    left, _, width = bounds
    dx = 40 if left < 300 else -40
    click(left + width - 57, bounds[1] + 25)
    large = wait("maximized", lambda: window_of_width(desktop))
    y = large[1] + 24
    # A click with a little jitter must not restore the window.
    x("mousemove", 540, y, "mousedown", 1, "mousemove_relative", 2, 1, "mouseup", 1)
    sleep(0.25)
    assert origin() == large
    x("mousemove", 430, y, "click", "--repeat", 2, 1)
    wait("double-click restored", lambda: window_of_width(width))
    left, top, _ = origin()
    click(left + width - 57, top + 25)
    wait("button maximized", lambda: origin() == large)
    click(large[0] + desktop - 57, y)
    wait("button restored", lambda: window_of_width(width))
    x("key", "ctrl+shift+y")
    wait("maximized again", lambda: origin() == large)
    # The compositor picks the restored origin. Check that the *same* press
    # both restores the old width and tracks subsequent pointer displacement.
    x("mousemove", 700, y, "mousedown", 1, "sleep", 0.1, "mousemove", 708, y + 7)
    try:
        restored = wait("restored while dragging", lambda: window_of_width(width))
        x("sleep", 0.15, "mousemove", 708 + dx, y + 30)
        wait("restored window moved", lambda: origin() != restored)
        moved = wait("restored window still visible", lambda: window_of_width(width))
        x("mousemove", 708 + 2 * dx, y + 45)
        wait(
            "followed pointer",
            lambda: origin() == (moved[0] + dx, moved[1] + 15, width),
        )
    finally:
        x("mouseup", 1)
    # True fullscreen stays locked even when the pointer leaves the toolbar.
    x("key", "ctrl+shift+i")
    wait("fullscreen", lambda: origin() == (0, 0, desktop))
    x("mousemove", 700, 25, "mousedown", 1, "mousemove", 800, 95, "mouseup", 1)
    sleep(0.25)
    assert origin() == (0, 0, desktop)
    assert api.call("list")["sessions"][0]["controlled"]
    print("Maximized click, double-click, drag to restore and locked fullscreen OK.")


def exercise(api, bounds):
    left, top, width = bounds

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
        # Nobody clicks in the moment the pointer arrives.
        x("mousemove", left + xpos, top + 25, "sleep", 0.2, "click", 1)
        x("mousemove", left + 180, top + 30)

    def settings_visible():
        image = pixels()
        return ((image == classic.PANEL).all(axis=-1)).sum() > 80_000

    choose(27)
    wait("independent Settings window", settings_visible)
    x("type", "ignored")
    x("key", "Escape")
    wait("closed without typing", lambda: not settings_visible())
    x("type", "echo $((7*9))")
    x("key", "Return")

    def output():
        rows = api.call("poll", id=1, after=0, wait=0)["lines"]
        return any("".join(run[1] for run in row) == "63" for row in rows)

    wait("typing reaches original Bash", output)
    dx = 130 if left < 330 else -130
    x(
        "mousemove",
        left + 440,
        top + 25,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        left + 440 + dx,
        top + 60,
    )
    left, top = left + dx, top + 35
    # The window follows only while the button is down.
    wait("window moved", lambda: origin() == (left, top, width))
    x("mouseup", 1)
    choose(width - 57)
    large = wait("maximized", lambda: window_of_width(1440))
    click(1440 - 57, large[1] + 25)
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
    )
    left, top, width = wait("window resized", lambda: window_of_width(width + 50))
    x("mouseup", 1)
    choose(width - 95)
    wait("minimized", lambda: not origin())
    assert api.call("list")["sessions"][0]["controlled"]
    print("Settings, Bash, move, full screen, resize and minimize OK")


def window_of_width(width):
    bounds = origin()
    if bounds and bounds[2] == width:
        return bounds


def run_app(env, desktop):
    with serve() as (_, api):
        shell(api)
        with sp.Popen([*CLI, "attach", "1"], env=env) as app:
            try:
                bounds = mapped_window(app)
                if "--restore" in sys.argv or "--openbox" in sys.argv:
                    maximized_drag(api, desktop, bounds)
                else:
                    exercise(api, bounds)
            except Exception:
                ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(
                    "native-ui/target/failed-toolbar.png"
                )
                raise
            finally:
                app.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh in an isolated desktop")
    if {"--actions", "--restore", "--openbox"}.intersection(sys.argv):
        config = Path.home() / ".config/gladterm"
        config.mkdir(parents=True)
        (config / "keys.json").write_text(
            '{"window.maximize":"ctrl-shift-y","window.minimize":"ctrl-shift-i"}'
            if "--actions" in sys.argv
            else '{"window.maximize":"ctrl-shift-y","window.fullscreen":"ctrl-shift-i"}'
        )
    if "--openbox" in sys.argv:
        with sp.Popen(["openbox", "--sm-disable"]) as wm:
            try:
                wait(
                    "openbox",
                    lambda: (
                        "window id #"
                        in sp.check_output(
                            ["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], text=True
                        )
                    ),
                )
                run_app(os.environ, 1600)
            finally:
                wm.terminate()
        sys.exit()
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
            env = os.environ | {
                "XDG_SESSION_TYPE": "wayland",
                "WAYLAND_DISPLAY": "wltest",
            }
            del env["DISPLAY"]
            run_app(env, 1440)
        finally:
            compositor.terminate()
