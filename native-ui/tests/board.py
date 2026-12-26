"""Sessions and Notifications on X11 with real shells, a second controller and a Claude hook log."""

import json
import subprocess as sp
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import (
    CLI,
    clear_all,
    click,
    click_notification,
    count,
    notifications_closed,
    notifications_panel,
    open_notifications,
    screen,
    terminal_active,
    wait,
    x,
)
from workspace import send, title

from tests.test_daemon import visible

FIRST_ROW = 237
READY = (147, 212, 255)
ROWS = (0, FIRST_ROW, 375, 540)
APPROVAL = (255, 187, 101)
COMPLETED = (112, 222, 186)
LOGO = (0, 0, 55, 52)


def dot():
    """The bounds of the mark for unread notifications. Those in tabs are lower."""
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


def bell():
    """Where the bell is while it has a number of one digit."""
    left, top, right, bottom = wait("number on the bell", dot)
    assert right - left < 16 and bottom - top < 16, "one digit"
    return (left + right) // 2 - 10


def first_row(panel):
    return panel, 73, panel + 348, 133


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
            search = title(wid, "Command palette")
            # A normal window has no owner that would keep it in front.
            owner = sp.check_output(
                ["xprop", "-id", search, "WM_TRANSIENT_FOR"], text=True
            )
            assert "not found" in owner, owner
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
            panel = open_notifications()
            row = first_row(panel)
            wait("completed in the list", lambda: count(COMPLETED, row) > 8)
            assert count(APPROVAL, row) == 0, "the completion replaces the request"
            sleep(3)
            assert dot() and notifications_panel(), "an open list reads nothing"
            assert count(APPROVAL, LOGO) == 0
            screen().save("native-ui/target/board-notifications.png")
            click_notification(panel)
            title(wid, "Session 3")
            notifications_closed()
            assert sessions()[2]["controlled"]
            assert len(sessions()) == 3
            wait("read", lambda: not dot())
            row = first_row(open_notifications())
            assert count(COMPLETED, row) == 0, "a read notification is gone"
            x("key", "Escape")
            notifications_closed()
            assert "submitted" not in text(3)

            # Notifications arrive while neither Sessions nor their list is open. Then the
            # window looks every five seconds.
            title(wid, "Session 3")

            # The user sees what happens in the visible terminal.
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="AskUserQuestion")
            sleep(6)
            assert not dot(), "notification of the visible session"
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            sleep(1)
            assert not dot(), "seen before the tab changed"

            # Behind another tab it stays in the list until the user selects it.
            event(event="hook", name="Stop")
            wait("dot for a hidden session", dot)
            x("key", "ctrl+alt+3")
            title(wid, "Session 3")
            wait("selecting the session clears its notifications", lambda: not dot())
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
            button = bell()

            # Hovering shows the list. The way into it does not close it, leaving does.
            x("mousemove", button, 26)
            panel = wait("list from hovering", notifications_panel)
            row = first_row(panel)
            wait("collected completion", lambda: count(COMPLETED, row) > 8)
            assert count(APPROVAL, row) == 0, "one notification per session"
            for y in (34, 40, 42, 44, 58, 71, 100):
                x("mousemove", button, y, "sleep", 0.1)
                assert notifications_panel() == panel, "the list stays open"
            x("sleep", 0.6)
            assert notifications_panel() == panel and dot(), "still unread"
            x("mousemove", 200, 600)
            notifications_closed()
            assert dot(), "still unread"

            # A click keeps it open. Another one closes it for as long as the
            # pointer stays.
            click(button, 26)
            wait("clicked open", notifications_panel)
            x("sleep", 0.6)
            assert notifications_panel() == panel
            x("mousemove", button, 26, "click", 1, "sleep", 0.6)
            assert notifications_panel() is None
            x("mousemove", 200, 600, "sleep", 0.3)

            assert open_notifications() == panel
            clear_all(panel)
            wait("no number", lambda: not dot())
            assert count(COMPLETED, row) == 0 and notifications_panel() == panel
            x("key", "Escape")
            notifications_closed()
            x("mousemove", button, 26, "sleep", 0.6, "key", "Escape")
            notifications_closed()
            x("mousemove", 1200, 980, "sleep", 0.3)
            icon = (button - 12, 26, button + 12, 40)
            same = screen().crop(icon).tobytes() == marked.crop(icon).tobytes()
            assert same, "the icon stays in place"

            # The keyboard follows the row to the next notification of the session.
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="AskUserQuestion")
            wait("number of the request", dot)
            row = first_row(open_notifications())
            wait("request", lambda: count(APPROVAL, row) > 8)
            event(event="hook", name="Stop")
            wait("replaced notification", lambda: count(COMPLETED, row) > 8)
            x("key", "Return")
            title(wid, "Session 3")
            wait("read by the keyboard", lambda: not dot())
            print(
                "Session groups, type filters, Watch and attaching from Notifications passed"
            )
        except Exception:
            screen().save("native-ui/target/board-error.png")
            raise


if __name__ == "__main__":
    with serve() as (_, api):
        exercise(api)
