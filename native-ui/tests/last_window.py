"""Close the last local workspace with live, hidden and detached PTYs."""

import os
import subprocess as sp
from pathlib import Path

from closing import click_end, review_ready
from crash import shell, window
from editor import keys
from flow import CLI, capture, click, count, title, wait, x
from hosts import local_service
from sessions import close_window
from workspace import send, welcome

from tests.test_daemon import visible


def end_and_close(api):
    shell(api)
    with window(1, [CLI[0]]) as wid:
        title(wid, "Session 1")
        pid = x("getwindowpid", wid)
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        click_end()
        welcome(wid)
        assert not api.call("list")["sessions"]

        # The start page stays beside a dock.
        keys("ctrl+shift+b")
        wait(
            "start page beside Files",
            lambda: (
                count((255, 90, 95), (320, 351, 390, 427)) < 20
                and count((255, 90, 95), (400, 300, 700, 480)) > 60
            ),
        )
        capture("start-beside-dock")

        # Two tabs and one shell with no tab must all exit on confirmation.
        shell(api)
        for sid in (3, 4):
            keys("ctrl+shift+t")
            title(wid, f"Session {sid}")
        close_window(wid)
        title(wid, "Close window")
        click_end()
        wait(
            "last window disappeared",
            lambda: (
                sp.run(
                    ["xdotool", "search", "--onlyvisible", "--pid", pid],
                    check=False,
                    capture_output=True,
                    timeout=5,
                ).returncode
                == 1
            ),
        )
        assert not api.call("list")["sessions"]


def exercise(api):
    def sessions():
        return {s["id"]: s["controlled"] for s in api.call("list")["sessions"]}

    shell(api)
    with window(1, [CLI[0]]) as wid:
        title(wid, "Session 1")
        keys("ctrl+shift+t")
        title(wid, "Session 2")
        send("sleep 120")
        wait(
            "job started",
            lambda: api.call("foreground", id=2)["target"]["program"] == "sleep",
        )
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        keys("Return")
        wait("one detached session", lambda: sessions() == {1: True, 2: False})
        close_window(wid)
        title(wid, "Close window")
        wait("close choices", review_ready)
        capture("review-close")
        click(600, 239)  # Show sessions
        title(wid, "Sessions")
        assert sessions() == {1: True, 2: False}
        keys("End", "Return")
        title(wid, "Session 2")
        wait("reattached", lambda: sessions()[2])
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        keys("Return")
        wait("detached again", lambda: not sessions()[2])
        close_window(wid)
        title(wid, "Close window")
        wait("close choices", review_ready)
        keys("Tab", "Tab", "space", "Left", "Left", "Left", "Return")
        wait("only tab ended", lambda: sessions() == {2: False})

    with window(2, [CLI[0]]) as wid:
        title(wid, "Session 2")
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        keys("Return")
        wait("empty window", lambda: x("getwindowname", wid) == "GladTerm")
        close_window(wid)
        title(wid, "Close window")
        wait("close choices", review_ready)
        capture("review-empty")
        keys("Left", "Return")
        wait("ended background session", lambda: not sessions())


def other_process(api):
    for _ in range(3):
        shell(api)
    with window(1, [CLI[0]]) as owner:
        title(owner, "Session 1")
        with window(2, [CLI[0]]) as other:
            title(other, "Session 2")
            close_window(other)
            title(other, "Close window")
            keys("Left", "Return")
            wait(
                "only second window ended",
                lambda: [s["id"] for s in api.call("list")["sessions"]] == [1, 3],
            )
        x("windowfocus", owner)
        close_window(owner)
        title(owner, "Close window")
        api.call("claim", id=3)
        keys("Left", "Return")
        title(owner, "View")
        api.call("input", id=3, data=list(b"echo $((6*9))\n"))
        wait(
            "new controller kept the shell",
            lambda: "\n54\n" in visible(api.call("poll", id=3, after=0, wait=0)),
        )


def layout_not_saved(api):
    """A layout that cannot be saved never keeps the window open."""
    saved = Path.home() / ".local/state/gladterm/last-window.json"
    shell(api)
    with window(1, [CLI[0]]) as wid:
        title(wid, "Session 1")
        saved.unlink(missing_ok=True)
        # No file can replace a folder.
        saved.mkdir(parents=True)
        close_window(wid)
        title(wid, "Close window")
        wait("close choices", review_ready)
        keys("Return")
        title(wid, "Save failed")
        capture("save-failed")
        keys("Tab", "Return")
        wait(
            "closed without saving",
            lambda: not api.call("list")["sessions"][0]["controlled"],
        )
        assert not any(saved.iterdir())
        saved.rmdir()


if __name__ == "__main__":
    assert os.environ["GLADTERM_NATIVE_TEST"] == "1"
    os.chdir(Path.home())
    os.environ["SHELL"] = "/bin/bash"
    with local_service() as api:
        end_and_close(api)
    with local_service() as api:
        exercise(api)
    with local_service() as api:
        other_process(api)
    with local_service() as api:
        layout_not_saved(api)
    print(
        "Reviewed local sessions, closed the last window and protected other clients."
    )
