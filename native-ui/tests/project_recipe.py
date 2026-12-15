"""Open two projects from the Lua example while preserving a pending Bash line."""

import os

from automation import APP, HOME, panes, run
from crash import shell, window
from flow import ROOT, wait, x
from hosts import local_service
from workspace import send, title

from tests.test_daemon import visible


def exercise(api, wid):
    pid = int(x("getwindowpid", wid))
    recipe = ("lua", "--window", pid, ROOT / "examples/project.lua")
    web, api_dir = HOME / "Web app $HOME", HOME / "API"
    web.mkdir()
    api_dir.mkdir()

    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def cli(*args):
        return run("cli", "--window", pid, *args)

    title(wid, "Session 1")
    x("type", "echo $((7*6))")
    wait("pending Bash line", lambda: "echo $((7*6))" in visible(frame(1)))
    assert "absolute" in run(*recipe, web, "relative", reject=True)
    assert len(panes(pid)) == 1
    run(*recipe, f"{web}/", api_dir)
    title(wid, f"Session 2 · {web.name}")
    layout = panes(pid)
    assert [p["tab"] for p in layout] == [1, 2, 2, 3, 3]

    for pane, project in ((layout[1], web), (layout[3], api_dir)):
        if not pane["active"]:
            cli("activate-pane", "--pane-id", pane["pane"])
        left = pane["session"]
        wait(
            "two equal columns",
            lambda left=left: (
                frame(left)["cols"] == frame(left + 1)["cols"] < frame(1)["cols"]
            ),
        )
        for sid in (left, left + 1):
            if sid != left:
                cli("activate-pane-direction", "right")
            title(wid, f"Session {sid} · {project.name}")
            wait("shell prompt", lambda sid=sid: "bracketed" in frame(sid)["modes"])
            send("pwd")
            wait(
                "project directory",
                lambda sid=sid, project=project: (
                    f"\n{project}\n" in visible(frame(sid))
                ),
            )

    cli("activate-tab", "--tab-index", 1)
    title(wid, "Session 1")
    assert "\n42\n" not in visible(frame(1))
    x("key", "Return")
    wait("original Bash line", lambda: "\n42\n" in visible(frame(1)))


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    os.environ["SHELL"] = "/bin/bash"
    with local_service() as api, window(shell(api)["id"], cli=[APP]) as wid:
        exercise(api, wid)
    print("Two project tabs, four live shells and the pending Bash line passed")
