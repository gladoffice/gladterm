"""Move a running Bash between two Wayland surfaces under nested Weston."""

import json
import os
import subprocess as sp
from pathlib import Path

import classic
import numpy as np
from automation import APP, panes, run
from crash import shell
from flow import click, compositor_window, drag, wait, x
from hosts import local_service
from PIL import ImageGrab
from toolbar import mapped_window, origin, pixels

from tests.test_daemon import visible


def outlined():
    """Pixels in the color that marks where a view lands and which pane is active."""
    return int((pixels() == classic.ACCENT).all(axis=-1).sum())


def exercise(app, api):
    left, top, _ = mapped_window(app)
    drag(left + 440, top + 25, 450, 105)
    wait("moved window", lambda: (at := origin()) and at[:2] == (10, 80))
    first = pixels()
    logo = first[90:121, 23:54]
    x("key", "ctrl+shift+t")
    wait("two tabs", lambda: len(panes(app.pid)) == 2)
    # The command answers before the window shows the tab.
    strip = np.s_[90:121, 270:320]
    wait("painted tab", lambda: (pixels()[strip] != first[strip]).any())
    drag(293, 106, 510, 106)  # The "New window" target follows "New tab".
    wait(
        "two desktops",
        lambda: len(json.loads(run("cli", "list-windows", "--json"))) == 2,
    )

    def second():
        image = pixels()
        for y, col in zip(*np.where((image == logo[16, 4]).all(axis=-1))):
            if col < 4 or y < 16 or (y, col) == (106, 27):
                continue
            if np.array_equal(image[y - 16 : y + 15, col - 4 : col + 27], logo):
                return int(col - 17), int(y - 26)

    left, top = wait("second logo", second)
    drag(left + 409, top + 25, 1400, 175)
    wait("second window moved", lambda: second() == (991, 150))
    before = outlined()
    x(
        "mousemove",
        1096,
        176,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        1030,
        210,
        "sleep",
        0.1,
        "mousemove",
        953,
        256,
        "sleep",
        0.15,
        "mousemove",
        890,
        320,
        "sleep",
        0.2,
        "mousemove",
        820,
        404,
        "sleep",
        0.2,
    )
    wait("mark where the pane lands", lambda: outlined() > before + 500)
    x("mouseup", 1)
    wait(
        "same two PTYs side by side",
        lambda: (
            len(panes(app.pid)) == 2 and all(r["cols"] < 60 for r in panes(app.pid))
        ),
    )
    click(756, 340)
    x("type", "echo $((7*9))")
    x("key", "Return")
    wait(
        "second shell accepts input",
        lambda: "\n63\n" in visible(api.call("poll", id=2, after=0, wait=0)),
    )


if __name__ == "__main__":
    assert os.getenv("GLADTERM_NATIVE_TEST") == "1"
    os.environ["SHELL"] = "/bin/bash"
    with sp.Popen(
        [
            "weston",
            "--backend=x11",
            "--renderer=pixman",
            "--width=1530",
            "--height=1050",
            "--socket=wltest",
            "--idle-time=0",
            "--no-config",
        ]
    ) as compositor:
        try:
            wait("weston", (Path.home() / "wltest").is_socket)
            wid = compositor_window()
            x("windowfocus", wid, "mousemove", 130, 90)
            env = os.environ | {
                "XDG_SESSION_TYPE": "wayland",
                "WAYLAND_DISPLAY": "wltest",
            }
            del env["DISPLAY"]
            with (
                local_service() as api,
                sp.Popen([APP, "attach", str(shell(api)["id"])], env=env) as app,
            ):
                try:
                    exercise(app, api)
                except Exception:
                    ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(
                        "native-ui/target/failed-drop.png"
                    )
                    raise
                finally:
                    app.terminate()
        finally:
            compositor.terminate()
    print("Wayland moved a shell to the other window without starting another PTY.")
