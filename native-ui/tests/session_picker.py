"""Find, rename and act on selected sessions in an isolated GPUI window."""

import os
from contextlib import closing
from pathlib import Path

import classic
from board import ROWS
from crash import serve, window
from flow import (
    SOCKET,
    Connection,
    capture,
    count,
    keep_sessions,
    paste,
    screen,
    wait,
    x,
)
from workspace import send, title

from tests.test_daemon import visible


def exercise(api, wid):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def owners():
        return {sid for sid, row in sessions().items() if row["controlled"]}

    def text(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    def browse():
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")

    def alpha():
        x("key", "ctrl+f")
        paste("aLpHa")
        x("key", "Escape")

    title(wid, "Session 1")
    send("n=14")
    browse()
    # Alphabetic project grouping puts Alpha 2, 4, 5 and 6 before Delta 1 and 3.
    x("key", "g", "Up", "Return", "Home", "Down")
    wait("selected grouped row", lambda: count(classic.SELECTED, ROWS) > 2000)

    # The icon of a terminal, the number and the path. Below them the status and
    # the process. The text ends before the three buttons of the row.
    def two_lines():
        image = screen()
        top = next(
            (
                y
                for y in range(ROWS[1], ROWS[3])
                if image.getpixel((180, y)) == classic.SELECTED
            ),
            None,
        )
        # The second session, below the title of its group. The list can still
        # show its old order.
        if top is None or top < ROWS[1] + 60:
            return False

        def brightest(left, line, right):
            area = (left, line, right, line + 16)
            return image.crop(area).getextrema()[0][1]

        first, second = top + 6, top + 24
        return (
            brightest(35, first + 8, 52) > 100
            and brightest(55, first, 66) > 190
            and 100 < brightest(200, first, 278) < 190
            and 100 < brightest(56, second, 111) < 190
            and brightest(135, second, 185) < 90
            and 100 < brightest(200, second, 278) < 190
            and top
        )

    row = wait("number, path, status and process", two_lines)
    capture("session-picker")
    x("mousemove", 84, row + 24, "sleep", 0.3, "mousemove", 88, row + 25)
    wait(
        "session details extend beyond the pane on hover",
        lambda: screen().crop((395, row + 32, 488, row + 82)).getextrema()[0][1] > 170,
    )
    x("mousemove", 520, 450)
    x("key", "68")  # Physical F2. xdotool sends Alt+F2 for the XKB name here.
    title(wid, "Rename session")
    x("key", "ctrl+a")
    paste("构建日志")
    x("key", "Return")
    title(wid, "Sessions")
    assert sessions()[4]["name"] == "构建日志"
    x("key", "ctrl+f")
    paste("构建")
    x("key", "Return")
    title(wid, "Session 4")
    send("n=8; echo $((n*3))")
    wait("renamed shell active", lambda: "\n24\n" in text(4))
    assert "构建" not in text(1) + text(4)
    x("key", "ctrl+shift+w")
    title(wid, "Session 1")
    wait("renamed shell detached", lambda: owners() == {1})

    # Mark 2, 3 and 4. Session 3 is hidden by the search and 5 is unmarked.
    browse()
    x("key", "g", "Return")  # The last grouping is still on.
    # Switch from an empty Agents list to Terminals in default ID order.
    x("key", "t", "Down", "Return", "Return", "Delete")
    title(wid, "Sessions")
    x("key", "t", "Return", "t", "Down", "Down", "Return")
    x("key", "Home", "Down", "space", "Down", "space", "Down", "space")
    # Names are not part of the background overview. F5 must read the new
    # names, keep the query and attach only the visible marked rows.
    x("key", "ctrl+f")
    paste("filtered")
    wait("empty query result", lambda: count(classic.SELECTED, ROWS) < 2000)
    instance = api.call("list")["instance"]
    for sid in (2, 4, 5):
        api.call("rename", instance=instance, id=sid, name=f"filtered-{sid}")
    x("key", 71)  # Plain F5 on Xvfb.
    wait("refreshed result", lambda: count(classic.SELECTED, ROWS) > 2000)
    x("key", "Escape", "alt+a")
    title(wid, "Session 2")
    assert owners() == {1, 2, 4}
    x("key", "ctrl+Page_Down")
    title(wid, "Session 4")
    send("echo $((n*7))")
    wait("same shell after batch attach", lambda: "\n56\n" in text(4))

    # Check all except 5, then restrict the action to running Alpha sessions.
    browse()
    x("key", "ctrl+a", "End", "Up", "space")
    alpha()
    x("key", "s", "Down", "Down", "Return", "alt+Delete")
    title(wid, "End selected")
    x("key", "Return")
    title(wid, "Sessions")
    assert set(sessions()) == {1, 2, 3, 4, 5, 6}
    x("key", "alt+Delete")
    title(wid, "End selected")
    x("key", "y")
    title(wid, "Sessions")
    assert set(sessions()) == {1, 3, 5, 6}

    # Without marks, only the matching available shell should end.
    alpha()
    x("key", "Tab", "alt+Delete")
    title(wid, "End filtered")
    x("key", "y")
    title(wid, "Sessions")
    assert set(sessions()) == {1, 3, 6}
    x("key", "shift+Tab", "Return")
    title(wid, "Session 6")
    assert "archived" in text(6)
    x("key", "ctrl+shift+w")
    title(wid, "Session 1")
    send("echo $((n*3))")
    wait("original shell untouched", lambda: "\n42\n" in text(1))
    follows_cd(api, wid)


def follows_cd(api, wid):
    """A session is found in the project that its shell went to."""
    source = Path.home() / "shop/src"
    source.mkdir(parents=True)
    (source.parent / ".git").mkdir()
    with closing(Connection(SOCKET)) as other:
        other.call("claim", id=3)
        other.call("input", id=3, data=list(b"cd ~/shop/src; echo $((6*9))\r"))
        wait(
            "changed folder",
            lambda: "\n54\n" in visible(other.call("poll", id=3, after=0, wait=0)),
        )
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "g", "Down", "Down", "Down", "Down", "Return")
    capture("session-projects")
    x("key", "ctrl+f")
    paste("shop")
    x("key", "Escape", "Return")
    title(wid, "Session 3")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        for project in ("Delta", "Alpha", "Delta", "Alpha", "Alpha"):
            api.call(
                "spawn",
                workspace=project,
                argv=["/bin/bash", "--noprofile", "--norc", "-i"],
                cols=100,
                rows=40,
            )
        api.call(
            "spawn",
            workspace="Alpha",
            argv=["/usr/bin/printf", "archived"],
            cols=100,
            rows=40,
        )
        wait(
            "finished output",
            lambda: api.call("poll", id=6, after=0, wait=0)["exit"] is not None,
        )
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save("native-ui/target/failed-session-picker.png")
                raise
    print("Grouped rename, Unicode search and filtered batch attach and end passed.")
