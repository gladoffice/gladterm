"""Ctrl+click on a place in a file that an SSH terminal shows.

The fixture of host_files.py has the same paths on both computers.
"""

import os
import subprocess as sp
from time import sleep

import gi
import host_files
from accessibility import accessibility_bus
from crash import window
from flow import CLI, capture, title, wait, x
from host_files import (
    HOST,
    ROW,
    SHOP,
    cli,
    helpers,
    row,
    shown,
    shows,
)
from screen_reader import everything, find

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

OUTSIDE = SHOP.parent / "logs"
NAMES = (
    "src/main.rs:2:3",
    "../logs/day.txt:3",
    "../logs/gone.txt:1",
    "../latest/day.txt:1",
    "./way-out:1",
    f"{SHOP}/long.txt:90000",
    "src/[id]/etc/hosts:1",
    f"file://{SHOP}/src/main.rs:2",
)


def follow(line, across=290):
    """Click on one of the names, in the order above."""
    x("keydown", "Control_L", "mousemove", across, 73 + 18 * line)
    sleep(0.2)
    x("click", 1, "keyup", "Control_L")


def exercise(front, accept, _ssh_pid):
    (HOST / "src/main.rs").write_text("the first line\nthe text of the host\n")
    logs = HOST.parent / "logs"
    logs.mkdir()
    (logs / "day.txt").write_text("one\ntwo\na line of the host\n")
    (logs / "only-logs").touch()
    (HOST.parent / "latest").symlink_to("logs")
    # None of this computer may appear.
    OUTSIDE.mkdir()
    for name in ("day.txt", "gone.txt"):
        (OUTSIDE / name).write_text("this computer\n" * 3)
    (SHOP.parent / "latest").symlink_to("logs")
    with window(1, cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        opened = sp.Popen(
            [CLI[0], "host", "open", "workstation", "--attach", "1", "--focus"]
        )
        with accept():
            assert opened.wait(30) == 0
            title(wid, "Session 1 · workstation")
            x("mousemove", 600, 500, "click", 1)
            x("type", f"clear; printf '%s\\n' {' '.join(NAMES)}")
            x("key", "Return")
            sleep(1)
            capture("host-locations")
            # The first click also opens the view.
            follow(0, 70)
            wait("the file", lambda: "the text of the host\n" in shown())
            row("main.rs")
            row("only-here")
            capture("host-location-inside")
            wait("no helper", lambda: helpers() == 0)

            asked = front.files
            x("keydown", "Control_L", "mousemove", 290, 73)
            shows("Ctrl+click to open on the host · src/main.rs:2")
            x("keyup", "Control_L")
            assert front.files == asked, "a hint asked the host"

            # The end of a path with brackets is no path of its own.
            follow(6, 354)
            sleep(0.5)
            assert front.files == asked and "Ctrl+click" not in everything()

            # Hiding the view drops a click that still waits for the host.
            front.mode = "first"
            follow(1)
            wait("a waiting click", lambda: helpers() == 1)
            x("key", "ctrl+shift+b")
            wait("no helper", lambda: helpers() == 0)
            front.mode = None
            # Close the local Files in front of it.
            x("key", "ctrl+shift+w")
            row("only-here")
            wait("the same file", lambda: "the text of the host\n" in shown())
            sleep(0.5)
            assert find(ROW, "only-logs") is None

            # Outside the project the view goes to the folder of the file.
            follow(1)
            wait("the other file", lambda: "a line of the host\n" in shown())
            row("only-logs")
            assert find(ROW, "only-here") is None
            capture("host-location-outside")

            # Nothing to show: the view stays.
            follow(2)
            shows("Cannot preview ")
            row("only-logs")
            assert "a line of the host\n" in shown()
            follow(3)
            shows("Links are not followed here.")
            row("only-logs")

            # Back in the project, also with a whole path and far down.
            follow(5)
            wait("far down", lambda: "\nline 90000\n" in shown())
            row("only-here")
            assert "Links are not followed here." not in everything()
            sleep(0.5)
            capture("host-location-far")
            follow(4)
            # The text from before stays, as after a press on a link in the list.
            shows("Links are not followed here.")
            assert "root:" not in shown()
            capture("host-location-link")
            # An address without a computer names a file of the host here.
            follow(7)
            wait("its address", lambda: "the text of the host\n" in shown())
            assert "this computer" not in everything()
            wait("no helper", lambda: helpers() == 0)
            assert cli("dock", "list")["views"]
    print("Places in files of an SSH host: inside, outside, gone and links OK")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        host_files.main(exercise)
    finally:
        Atspi.exit()
        bus.down()
