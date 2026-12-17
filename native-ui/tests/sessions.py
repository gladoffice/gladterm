"""Reopen a real shell, contend for control, and close a window with local drafts."""

import ctypes as c
import os
import subprocess as sp
from contextlib import closing
from time import sleep

from crash import serve, shell, window
from flow import (
    SOCKET,
    Connection,
    capture,
    click,
    discard_draft,
    editable,
    screen,
    terminal_active,
    wait,
    x,
)

from tests.test_daemon import visible


def close_window(wid):
    # Xvfb has no window manager. Send the WM close request, not XDestroyWindow.
    lib = c.CDLL("libX11.so.6")
    lib.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(lib.XOpenDisplay(None))
    protocols = lib.XInternAtom(display, b"WM_PROTOCOLS", 0)
    delete = lib.XInternAtom(display, b"WM_DELETE_WINDOW", 0)
    # XEvent is 24 longs. These are the fields of XClientMessageEvent.
    event = (c.c_long * 24)(33, 0, 0, display.value, int(wid), protocols, 32, delete)
    assert lib.XSendEvent(display, int(wid), 0, 0, c.byref(event))
    lib.XSync(display, 0)
    lib.XCloseDisplay(display)


def exercise(api):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def raw(i):
        return visible(api.call("poll", id=i, after=0, wait=0))

    def title(label):
        wait(label, lambda: x("getwindowname", wid) == f"GladTerm · {label}")

    def browse():
        x("key", "ctrl+shift+o")
        title("Sessions")

    first = shell(api)
    with window(1) as wid:
        x("type", "n=8; echo $((n*3))")
        x("key", "Return")
        wait("first result", lambda: "\n24\n" in raw(1))
        close_window(wid)
        wait("released on window close", lambda: not sessions()[1]["controlled"])

    shell(api)
    with window(2) as wid, closing(Connection(SOCKET)) as other:
        wait("terminal painted", terminal_active)
        click(28, 26)
        wait("Sessions menu", lambda: screen().getpixel((160, 112)) == (27, 40, 57))
        click(98, 70)  # Sessions is the first item on both local and remote hosts.
        title("Sessions")
        x("key", "Up", "Return")
        title("Session 1")
        x("type", "echo $((n*7))")
        x("key", "Return")
        wait("same shell variable", lambda: "\n56\n" in raw(1))
        assert sessions()[1]["pid"] == first["pid"] and len(sessions()) == 2

        x("key", "ctrl+shift+w")
        title("Session 2")
        wait("released on detach", lambda: not sessions()[1]["controlled"])
        browse()
        # The list can become stale before Enter. Only the server may grant control.
        other.call("claim", id=1)
        x("key", "Up", "Return")
        title("Connection failed")
        before = raw(2)
        x("type", "do not execute")
        x("key", "Return", "Escape")
        title("Session 2")
        assert raw(2) == before and "do not execute" not in raw(1)

        shell(api)
        shell(api)
        other.close()
        wait("release race winner", lambda: not sessions()[1]["controlled"])
        api.call("claim", id=4)
        x("key", "F6")
        wait("local editor", editable)
        x("type", "keep draft")
        browse()
        x("key", "Down", "Return")
        title("Session 3")
        api.call("spawn", argv=["/usr/bin/printf", "archived"], cols=100, rows=40)
        wait("finished PTY", lambda: sessions()[5]["exit"] is not None)
        browse()
        capture("sessions")
        x("key", "Down", "Return")
        title("Watching 4")
        x("type", "never sent")
        x("key", "Return", "ctrl+shift+w")
        title("Session 3")
        assert "never sent" not in raw(4)
        browse()
        x("key", "End", "Return")
        title("Session 5")
        # Close Sessions so the terminal fills the window for mouse selection.
        browse()
        x("key", "Escape")
        title("Session 5")
        wait(
            "last screen",
            lambda: screen().crop((20, 64, 92, 82)).getextrema()[0][1] > 160,
        )
        x("mousemove", 40, 72, "click", "--repeat", 2, 1, "key", "ctrl+shift+c")
        assert (
            sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4)
            == b"archived"
        )
        x("key", "ctrl+shift+w")
        title("Session 3")
        wait("released finished PTY", lambda: not sessions()[5]["controlled"])
        api.call("close", id=5)

        click(921, 26)  # Window × must protect drafts in inactive tabs too.
        title("Unsaved drafts")
        capture("close")
        close_window(wid)
        x("key", "Return", "Escape")
        title("Session 3")
        browse()
        x("key", "Up", "Return")
        title("Session 2")
        wait("editor restored", editable)
        x("key", "ctrl+a", "ctrl+c")
        sleep(0.1)
        assert (
            sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4)
            == b"keep draft"
        )
        assert raw(2) == before and len(sessions()) == 4

        close_window(wid)
        title("Unsaved drafts")

        discard_draft()
        wait(
            "window releases both sessions",
            lambda: not any(sessions()[i]["controlled"] for i in (2, 3)),
        )
        assert all(s["exit"] is None for s in sessions().values())
        assert "keep draft" not in raw(2)
    print(
        "Bash PID and state retained, 4 live PTYs, finished output copied, stale claim rejected, hidden draft recovered and explicitly discarded."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-sessions.png")
            raise
