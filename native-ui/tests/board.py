"""Workspaces on X11 with real shells, a second controller and a Claude hook log."""

import json
import subprocess as sp
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import CLI, click, count, screen, terminal_active, wait, x
from workspace import send, title

from tests.test_daemon import visible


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
            click(92, 166)  # Workspaces, fourth in the application menu
            wait(
                "selected session in projects",
                lambda: count((28, 62, 84), (0, 80, 330, 490)) > 4000,
            )
            sleep(0.25)
            screen().save("native-ui/target/board.png")
            click(58, 277)
            wait(
                "collapsed Web", lambda: count((147, 212, 255), (0, 295, 300, 410)) == 0
            )
            click(58, 277)
            wait(
                "expanded Web", lambda: count((147, 212, 255), (0, 295, 300, 410)) > 15
            )
            click(65, 321)
            title(wid, "Watching 2")
            send("echo blocked")
            api.call("input", id=2, data=list(b"echo $((9*6))\r"))
            wait("original owner can still type", lambda: "\n54\n" in text(2))
            assert "blocked" not in text(2)
            click(285, 278)
            title(wid, "Session 4")
            send("cat launch-ok")
            wait(
                "new tab opened in Web",
                lambda: "Project directory inherited" in text(4),
            )
            assert sessions()[-1]["workspace"] == "Web"
            click(62, 234)
            title(wid, "Session 1")
            assert len(sessions()) == 4

            click(155, 113)
            wait(
                "ready in dashboard",
                lambda: count((147, 212, 255), (0, 170, 290, 245)) > 15,
            )
            event(event="submitted")
            event(event="tool", phase="PermissionRequest", name="Read")
            wait(
                "asks for approval",
                lambda: count((255, 187, 101), (0, 170, 290, 245)) > 15,
            )
            screen().save("native-ui/target/board-agents.png")
            x("key", "ctrl+shift+m")
            event(event="hook", name="Stop")
            wait(
                "completion while hidden", lambda: sessions()[2]["state"] == "completed"
            )
            wait("alert badge while minimized", lambda: count((255, 187, 101), (0, 0, 55, 52)) > 30)
            x("key", "ctrl+shift+m")
            wait("live dashboard updated", lambda: count((112, 222, 186), (0, 170, 290, 245)) > 15)
            click(249, 113)
            wait(
                "completed in inbox",
                lambda: count((112, 222, 186), (0, 160, 290, 235)) > 8,
            )
            assert count((255, 187, 101), (0, 236, 290, 323)) > 8
            screen().save("native-ui/target/board-inbox.png")
            click(92, 196)
            title(wid, "Session 3")
            assert sessions()[2]["controlled"]
            assert len(sessions()) == 4
            click(265, 151)
            wait(
                "inbox cleared", lambda: count((112, 222, 186), (0, 160, 290, 235)) == 0
            )
            assert "submitted" not in text(3)
            print(
                "Projects, Watch, inherited shell, dashboard, background alert and Inbox attach passed"
            )
        except Exception:
            screen().save("native-ui/target/board-error.png")
            raise


if __name__ == "__main__":
    with serve() as (_, api):
        exercise(api)
