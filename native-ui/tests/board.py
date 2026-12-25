"""Sessions and Inbox on X11 with real shells, a second controller and a Claude hook log."""

import json
import subprocess as sp
from pathlib import Path
from time import sleep

import classic
from crash import serve, shell, window
from flow import CLI, click, count, screen, terminal_active, wait, x
from workspace import send, title

from tests.test_daemon import visible

FIRST_ROW = 237
READY = (147, 212, 255)
ROWS = (0, FIRST_ROW, 375, 540)
APPROVAL = (255, 187, 101)
COMPLETED = (112, 222, 186)
LOGO = (0, 0, 55, 52)


def dot():
    """The bounds of the mark for unread alerts. Those in tabs are lower."""
    image = screen()
    spots = [
        (left, top)
        for left in range(54, 820)
        for top in range(8, 24)
        if image.getpixel((left, top)) == APPROVAL
    ]
    if len(spots) > 30:
        xs, ys = zip(*spots, strict=True)
        return min(xs), min(ys), max(xs) + 1, max(ys) + 1
    return None


def exercise(api):
    def sessions():
        return json.loads(sp.check_output([*CLI, "list", "--json"]))["sessions"]

    def text(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    shell(api)
    work = Path.home() / "frontend"
    work.mkdir()
    sp.check_call(
        [
            *CLI,
            "open",
            "--workspace",
            "Web",
            "--cd",
            work,
            "--detach",
            "--",
            "/bin/bash",
            "--norc",
            "-i",
        ]
    )
    api.call("claim", id=2)
    api.call(
        "spawn",
        argv=["/bin/bash", "--norc", "-i"],
        workspace="Web",
        cwd=str(work),
        events="claude",
        rows=40,
        cols=100,
    )
    log = next(Path.home().glob("events-*/events.jsonl"))

    def event(**fields):
        with log.open("a") as out:
            print(json.dumps(fields), file=out)

    event(event="ready")
    with window(1) as wid:
        try:
            title(wid, "Session 1")
            wait("painted", terminal_active)
            x("key", "ctrl+shift+p")
            title(wid, "Command palette")
            send("session.list")
            title(wid, "Sessions")
            wait("Web agent ready", lambda: count(READY, ROWS) > 15)
            x("key", "g", "Down", "Return")
            wait(
                "Agents group first",
                lambda: count(READY, (0, FIRST_ROW + 32, 375, FIRST_ROW + 80)) > 15,
            )
            screen().save("native-ui/target/board.png")
            click(58, FIRST_ROW + 16)
            wait("collapsed Agents", lambda: count(READY, ROWS) == 0)
            click(58, FIRST_ROW + 16)
            wait("expanded Agents", lambda: count(READY, ROWS) > 15)
            x("key", "t", "Up", "Return")
            wait("Terminals excludes Claude", lambda: count(READY, ROWS) == 0)
            # Selecting the first row keeps the next session immediately below it.
            x("key", "Home")
            click(60, FIRST_ROW + 32 + 48 + 10)
            title(wid, "Watching 2")
            send("echo blocked")
            api.call("input", id=2, data=list(b"echo $((9*6))\r"))
            wait("original owner can still type", lambda: "\n54\n" in text(2))
            assert "blocked" not in text(2)
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            assert len(sessions()) == 3

            # Keep an Inbox behind Sessions.
            x("key", "ctrl+shift+m")
            wait("Inbox open", lambda: count(classic.SELECTED, ROWS) == 0)
            x("key", "ctrl+shift+o")
            title(wid, "Sessions")
            x("key", "t", "Down", "Return")
            wait(
                "Claude below the heading of the last grouping",
                lambda: count(READY, (0, FIRST_ROW + 32, 375, FIRST_ROW + 80)) > 15,
            )
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="Read")
            wait("asks for approval", lambda: count(APPROVAL, ROWS) > 15)
            screen().save("native-ui/target/board-agents.png")
            x("key", "Escape")
            title(wid, "Session 1")
            event(event="hook", name="Stop")
            wait(
                "completed after closing Sessions",
                lambda: sessions()[2]["state"] == "ready",
            )
            # Closing the Sessions view reveals the Inbox tab in the same dock.
            alerts = (0, 116, 375, 300)
            wait("completed in Inbox", lambda: count(COMPLETED, alerts) > 8)
            # The dot of an unread row is left of its title and status.
            dots, status = (0, 116, 30, 300), (30, 116, 375, 300)
            assert count(APPROVAL, status) == 0, "the completion replaces the request"
            sleep(3)
            assert dot() and count(APPROVAL, dots) > 20, "an open Inbox reads nothing"
            assert count(APPROVAL, LOGO) == 0
            screen().save("native-ui/target/board-inbox.png")
            click(92, 150)
            title(wid, "Session 3")
            assert sessions()[2]["controlled"]
            assert len(sessions()) == 3
            wait("read", lambda: not dot() and count(APPROVAL, dots) == 0)
            assert count(COMPLETED, alerts) > 8, "the entry stays"
            click(355, 108)
            wait("read entries cleared", lambda: count(COMPLETED, alerts) == 0)
            assert "submitted" not in text(3)

            # Alerts arrive while neither Sessions nor Inbox is open. Then the
            # window looks every five seconds.
            x("key", "ctrl+shift+m")
            title(wid, "Session 3")

            # The user sees what happens in the visible terminal.
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="AskUserQuestion")
            sleep(6)
            assert not dot(), "alert of the visible session"
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            sleep(1)
            assert not dot(), "seen before the tab changed"

            # Behind another tab it stays unread until the user selects it.
            event(event="hook", name="Stop")
            wait("dot for a hidden session", dot)
            x("key", "ctrl+alt+3")
            title(wid, "Session 3")
            wait("selecting the session clears its alerts", lambda: not dot())
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            for fields in (
                {"event": "submitted"},
                {
                    "event": "tool",
                    "phase": "PermissionRequest",
                    "name": "AskUserQuestion",
                },
                {"event": "hook", "name": "Stop"},
            ):
                event(**fields)
                sleep(6)
            assert count(APPROVAL, LOGO) == 0
            marked = screen()
            left, top, right, bottom = wait("dot on the Inbox button", dot)
            assert right - left < 16 and bottom - top < 16, "one digit"
            button = (left + right) // 2 - 8
            click(button, 26)
            x("mousemove", 700, 500)  # Leave the button inside the window.
            wait("collected completion", lambda: count(COMPLETED, alerts) > 8)
            assert count(APPROVAL, status) == 0, "one alert per session"
            assert dot(), "still unread"
            x("key", "Down", "Return")  # Mark all read.
            wait("dot gone", lambda: not dot())
            icon = (button - 12, 26, button + 12, 40)
            same = screen().crop(icon).tobytes() == marked.crop(icon).tobytes()
            assert same, "the icon stays in place"

            # The button shows an open Inbox and never closes it.
            click(button, 26)
            x("sleep", 0.3)
            assert count(COMPLETED, alerts) > 8

            # The keyboard follows the row to the next alert of the session.
            x("key", "Down", "Down", "Down")
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="AskUserQuestion")
            wait("replaced alert", lambda: count(APPROVAL, status) > 8)
            x("key", "Delete")
            wait("Delete removes the new row", lambda: count(APPROVAL, status) == 0)

            # A row that something else removes leaves the keyboard in the Inbox.
            event(event="hook", name="Stop")
            wait("alert for the focus", lambda: count(COMPLETED, alerts) > 8)
            x("key", "Down", "Down", "Down")
            sp.check_call([*CLI, "notification", "clear"])
            wait("cleared by a command", lambda: count(COMPLETED, alerts) == 0)
            x("type", "leaked")
            sleep(0.5)
            assert "leaked" not in text(1) + text(3)

            # A held Delete removes one row.
            def left():
                reply = sp.check_output([*CLI, "notification", "list", "--json"])
                return [e["title"] for e in json.loads(reply)["notifications"]]

            for name in ("One", "Two", "Three"):
                sp.check_call([*CLI, "notification", "show", name])
            sleep(0.5)
            x("key", "Down", "Down", "Down")
            x("keydown", "Delete", "sleep", 1.5, "keyup", "Delete")
            wait("one row gone", lambda: left() == ["Two", "One"])
            print("Session groups, type filters, Watch, alerts and Inbox attach passed")
        except Exception:
            screen().save("native-ui/target/board-error.png")
            raise


if __name__ == "__main__":
    with serve() as (_, api):
        exercise(api)
