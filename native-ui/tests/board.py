"""Sessions and Inbox on X11 with real shells, a second controller and a Claude hook log."""

import json
import subprocess as sp
from pathlib import Path

from crash import serve, shell, window
from flow import CLI, click, count, screen, terminal_active, wait, x
from workspace import send, title

from tests.test_daemon import visible

FIRST_ROW = 237
READY = (147, 212, 255)
ROWS = (0, FIRST_ROW, 375, 540)
APPROVAL = (255, 187, 101)
COMPLETED = (112, 222, 186)


def exercise(api):
    def sessions():
        return json.loads(sp.check_output([*CLI, "list", "--json"]))["sessions"]

    def text(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    shell(api)
    work = Path.home() / "frontend"
    work.mkdir()
    (work / "launch-ok").write_text("Project directory inherited\n")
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
            click(26, 23)
            wait("app menu", lambda: count((27, 40, 57), (18, 72, 260, 208)) > 15000)
            click(92, 70)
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
            x("key", "End", "Return")
            title(wid, "Watching 2")
            send("echo blocked")
            api.call("input", id=2, data=list(b"echo $((9*6))\r"))
            wait("original owner can still type", lambda: "\n54\n" in text(2))
            assert "blocked" not in text(2)
            x("key", "ctrl+shift+o")
            title(wid, "Sessions")
            x("key", "Home", "Down")
            click(20, FIRST_ROW + 96 + 10)
            title(wid, "Session 4")
            send("cat launch-ok")
            wait(
                "new tab opened in Web",
                lambda: "Project directory inherited" in text(4),
            )
            assert sessions()[-1]["workspace"] == "Web"
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            assert len(sessions()) == 4

            # Keep Inbox monitoring the host after switching back to Sessions.
            x("key", "ctrl+shift+m")
            wait("Inbox open", lambda: count((28, 62, 84), ROWS) == 0)
            x("key", "ctrl+shift+o")
            title(wid, "Sessions")
            x("key", "t", "Down", "Return")
            wait(
                "Agents puts Claude first",
                lambda: count(READY, (0, FIRST_ROW, 375, FIRST_ROW + 48)) > 15,
            )
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="Read")
            wait("asks for approval", lambda: count(APPROVAL, ROWS) > 15)
            screen().save("native-ui/target/board-agents.png")
            x("key", "Escape")
            title(wid, "Session 1")
            event(event="hook", name="Stop")
            wait("completion while hidden", lambda: sessions()[2]["state"] == "ready")
            wait(
                "alert badge while minimized",
                lambda: count(APPROVAL, (0, 0, 55, 52)) > 30,
            )
            x("key", "ctrl+shift+m")
            alerts = (0, 116, 375, 300)
            wait("completed in Inbox", lambda: count(COMPLETED, alerts) > 8)
            assert count(APPROVAL, alerts) > 8
            screen().save("native-ui/target/board-inbox.png")
            click(92, 150)
            title(wid, "Session 3")
            assert sessions()[2]["controlled"]
            assert len(sessions()) == 4
            click(347, 100)
            wait("Inbox cleared", lambda: count(COMPLETED, alerts) == 0)
            assert "submitted" not in text(3)
            print(
                "Session groups, type filters, Watch, inherited shell, alerts and Inbox attach passed"
            )
        except Exception:
            screen().save("native-ui/target/board-error.png")
            raise


if __name__ == "__main__":
    with serve() as (_, api):
        exercise(api)
