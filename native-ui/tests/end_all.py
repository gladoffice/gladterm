"""Attach and end batches in an isolated GPUI window with real Bash sessions."""

import os
from contextlib import closing
from pathlib import Path

from crash import serve, shell, window
from editor import check_draft
from flow import SOCKET, Connection, click, count, editable, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible


def footer():
    image = screen()
    control = (34, 49, 70)
    for y in range(865, 720, -2):
        if all(image.getpixel((col, y)) == control for col in (196, 339)):
            return y - 10


def batch(attach=False):
    click(196 if attach else 339, wait("session actions", footer))


def confirm(color):
    def action():
        image = screen()
        for y in range(620, 430, -2):
            if image.getpixel((720, y)) == color:
                return y - 10

    click(683, wait("confirmation", action))


def exercise(api):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def owners():
        return {i for i, row in sessions().items() if row["controlled"]}

    def raw(i):
        return visible(api.call("poll", id=i, after=0, wait=0))

    for _ in range(7):
        shell(api)
    api.call("spawn", argv=["/usr/bin/printf", "finished"], cols=100, rows=40)
    wait("finished output", lambda: sessions()[8]["exit"] is not None)

    with closing(Connection(SOCKET)) as other, window(1) as wid:
        other.call("claim", id=7)
        title(wid, "Session 1")
        x("key", "F6")
        wait("draft", editable)
        x("type", "keep this draft")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        batch(attach=True)
        title(wid, "Attach available")
        x("key", "Return", "Escape")
        title(wid, "Sessions")
        assert owners() == {1, 7}
        x("key", "alt+a")
        title(wid, "Attach available")
        confirm((56, 189, 248))
        title(wid, "Session 2")
        assert owners() == set(range(1, 8))
        send("echo $((7*9))")
        wait("interactive first new tab", lambda: "\n63\n" in raw(2))
        x("key", "ctrl+Page_Down")
        title(wid, "Session 3")
        shell(api)
        shell(api)
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        batch()
        title(wid, "End all")
        x("windowsize", wid, 540, 360)
        wait(
            "visible confirmation in a compact window",
            lambda: count((67, 39, 51), (400, 185, 516, 310)) > 1500,
        )
        screen().crop((0, 0, 540, 360)).save("native-ui/target/end-all-compact.png")
        x("windowsize", wid, 940, 866)
        x("key", "Return", "Escape")
        title(wid, "Sessions")
        assert set(sessions()) == set(range(1, 11))
        x("key", "alt+Delete")
        title(wid, "End all")
        with closing(Connection(SOCKET)) as racing:
            racing.call("claim", id=9)
            new = shell(api)
            confirm((67, 39, 51))
            title(wid, "Sessions")
            assert set(sessions()) == {1, 7, 9, 11}
            assert sessions()[11]["pid"] == new["pid"]
            assert owners() == {1, 7, 9}
            x("key", "Escape")
            title(wid, "Session 1")
            wait("draft still open", editable)
            check_draft("keep this draft")
            assert "keep this draft" not in raw(1)

    wait("released on exit", lambda: not owners())
    with window() as wid:
        title(wid, "Sessions")
        x("key", "alt+a")
        title(wid, "Session 1")  # Four new tabs need no warning.
        assert owners() == {1, 7, 9, 11}
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        batch()
        title(wid, "End all")
        x("key", "y")
        title(wid, "Sessions")
        assert not sessions()
        x("key", "ctrl+shift+t")
        title(wid, "Session 12")


def replaced_service():
    # Keep both daemons alive. The same socket path now resolves to another
    # daemon with its own session 1. The pending action must not target it.
    with serve() as (_, original):
        shell(original)
        with window() as wid:
            title(wid, "Sessions")
            x("key", "alt+Delete")
            title(wid, "End all")
            Path(SOCKET).rename(Path.home() / "previous")
            with serve() as (_, replacement):
                shell(replacement)
                x("key", "y")
                title(wid, "Sessions")
                for api in (original, replacement):
                    assert len(api.call("list")["sessions"]) == 1
                    assert not api.call("list")["sessions"][0]["controlled"]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    try:
        with serve() as (_, api):
            exercise(api)
        replaced_service()
    except Exception:
        screen().save("native-ui/target/failed-end-all.png")
        raise
    print(
        "Attach warning, draft protection, controller race and service replacement passed."
    )
