"""Close a real multi-tab window, then restore it through a fresh SSH tunnel."""

import json
import os
import signal
import subprocess as sp
import sys
from contextlib import closing
from pathlib import Path
from time import monotonic, sleep

from crash import serve, shell, window
from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    count,
    discard_draft,
    editable,
    terminal_active,
    wait,
    x,
)
from sessions import close_window

from tests.ssh_tunnel import tunnel
from tests.test_daemon import visible


def title(wid, expected):
    wait(expected, lambda: x("getwindowname", wid) == f"GladTerm · {expected}")


def send(text):
    x("type", text)
    x("key", "Return")


def palette(wid, action, expected):
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    send(action)
    title(wid, expected)


def exercise(api, saved):
    pids = [shell(api)["pid"] for _ in range(3)]

    def owners():
        return {s["id"] for s in api.call("list")["sessions"] if s["controlled"]}

    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    with window(2) as wid:
        title(wid, "Session 2")
        send("n=14; echo $((n*3))")
        wait("second result", lambda: "\n42\n" in visible(frame(2)))
        x("key", "ctrl+equal")
        wait("zoomed shell", lambda: frame(2)["cols"] == 90)
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "Home", "Return")
        title(wid, "Session 1")
        # Save a detached observer and a controller that will later be occupied.
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "End", "w")
        title(wid, "Watching 3")
        x("key", "ctrl+Page_Down")
        title(wid, "Session 2")
        wait("Sessions beside shell", lambda: frame(2)["cols"] < 90)
        columns = frame(2)["cols"]
        x("key", "F6")
        wait("draft box", editable)
        x("type", "private draft")
        close_window(wid)
        title(wid, "Unsaved drafts")
        x("key", "Escape")
        title(wid, "Session 2")
        assert not saved.exists()
        close_window(wid)
        title(wid, "Unsaved drafts")
        discard_draft()
        wait("saved and detached", lambda: saved.exists() and not owners())

    data = json.loads(saved.read_bytes())
    assert [t["id"] for t in data["tabs"]] == [2, 1, 3]
    assert data["active"] == 2 and data["tabs"][0]["font"] == 16
    assert "private draft" not in saved.read_text() and "echo" not in saved.read_text()
    assert saved.stat().st_mode & 0o077 == 0
    with closing(Connection(SOCKET)) as other:
        other.call("claim", id=1)
        # Different client-side socket path, same running service.
        path = Path.home() / "via-ssh"
        with tunnel(SOCKET, path), window(cli=[CLI[0], "--socket", str(path)]) as wid:
            title(wid, "Session 2")
            wait("Reader restored without the discarded draft", editable)
            x("key", "F6")
            wait("original terminal", terminal_active)
            wait("restored owners", lambda: owners() == {1, 2})
            send("echo $((n*4))")
            wait("restored variable", lambda: "\n56\n" in visible(frame(2)))
            assert frame(2)["cols"] == columns
            assert sorted(s["pid"] for s in api.call("list")["sessions"]) == sorted(
                pids
            )
            capture("restored")
            for sid in (1, 3):
                x("key", "ctrl+Page_Down")
                title(wid, f"Watching {sid}")
                before = frame(sid)
                send("read only")
                sleep(0.1)
                assert frame(sid) == before
            x("key", "ctrl+Page_Down")
            title(wid, "Session 2")
            assert owners() == {1, 2}
    wait("released after SSH disconnect", lambda: not owners())
    api.call("close", id=2)
    with window() as wid:
        title(wid, "Session 1")
        send("echo $((7*9))")
        wait("survivor", lambda: "\n63\n" in visible(frame(1)))
        x("key", "ctrl+Page_Down")
        title(wid, "Watching 3")
    print(
        "Restored order, zoom, roles and same Bash over SSH. Closed PTY skipped, Reader and Sessions restored."
    )


def scale(api, saved):
    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        for i in range(2, 101):
            x("key", "ctrl+shift+t")
            title(wid, f"Session {i}")
        x("key", "ctrl+Page_Up")
        title(wid, "Session 99")
        close_window(wid)
        wait(
            "all released",
            lambda: (
                saved.exists()
                and not any(s["controlled"] for s in api.call("list")["sessions"])
            ),
        )
    start = monotonic()
    with window() as wid:
        title(wid, "Session 99")
        elapsed = monotonic() - start
        rows = api.call("list")["sessions"]
        assert len(rows) == 100 and all(s["controlled"] for s in rows)
        send("echo $((9*9))")
        wait(
            "working PTY 99",
            lambda: "\n81\n" in visible(api.call("poll", id=99, after=0, wait=0)),
        )
        print(
            f"Restored 100 PTYs, selected 99 in {elapsed:.3f}s, original command result 81"
        )


def failures(api, saved):
    shell(api)
    saved.mkdir(parents=True)
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+t")
        title(wid, "Session 2")
        close_window(wid)
        title(wid, "Save failed")
        assert saved.is_dir()
        x("key", "Escape")
        title(wid, "Session 2")
        send("echo $((6*8))")
        wait(
            "kept working after save error",
            lambda: "\n48\n" in visible(api.call("poll", id=2, after=0, wait=0)),
        )
        saved.rename(saved.with_name("obstruction"))
        close_window(wid)
        wait(
            "all released",
            lambda: (
                saved.is_file()
                and not any(s["controlled"] for s in api.call("list")["sessions"])
            ),
        )
    data = saved.read_bytes()
    saved.write_bytes(data[:9])
    with window() as wid:
        title(wid, "Connection failed")
        send("never sent")
        assert not any(s["controlled"] for s in api.call("list")["sessions"])
        assert "never sent" not in visible(api.call("poll", id=2, after=0, wait=0))
        assert saved.read_bytes() == data[:9]
    saved.write_bytes(data)
    with window() as wid:
        title(wid, "Session 2")
        send("echo $((9*6))")
        wait(
            "interactive after repairing the layout",
            lambda: "\n54\n" in visible(api.call("poll", id=2, after=0, wait=0)),
        )
        x("key", "ctrl+shift+w")
        title(wid, "Session 1")
        x("key", "ctrl+shift+w")
        title(wid, "Sessions")
        close_window(wid)
        wait("saved empty window", lambda: not json.loads(saved.read_bytes())["tabs"])
    with window() as wid:
        wait(
            "empty window with Sessions on the left",
            lambda: count((28, 62, 84), (0, 237, 375, 540)) > 2000,
        )
        sessions = api.call("list")["sessions"]
        assert len(sessions) == 2 and not any(s["controlled"] for s in sessions)
        x("key", "ctrl+shift+t")
        title(wid, "Session 3")
        send("echo $((7*8))")
        wait(
            "new shell from empty window",
            lambda: "\n56\n" in visible(api.call("poll", id=3, after=0, wait=0)),
        )
    print("Save error, damaged file, recovery and empty window restore passed")


def handoff(daemon, api, saved):
    shell(api)
    shell(api)
    api.call("claim", id=2)
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "End", "Return")
        title(wid, "Watching 2")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        # Let the observer's last in-flight long poll finish behind the picker.
        sleep(1.25)
        api.call("resize", id=2, cols=72, rows=20)
        api.call("watch")
        x("key", "a")
        title(wid, "Session 2")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "Escape")
        title(wid, "Session 2")
        wait(
            "full grid", lambda: api.call("poll", id=2, after=0, wait=0)["cols"] == 100
        )
        send("stty size")
        wait(
            "new controller's geometry",
            lambda: "\n40 100\n" in visible(api.call("poll", id=2, after=0, wait=0)),
        )
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        sleep(0.2)
        daemon.send_signal(signal.SIGSTOP)
        try:
            x("key", "a")
            title(wid, "Connecting")
            close_window(wid)
            title(wid, "Closing")
        finally:
            daemon.send_signal(signal.SIGCONT)
        wait("layout saved after release", saved.is_file)
    wait(
        "all released",
        lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
    )
    with window() as wid:
        title(wid, "Watching 2")
        send("echo should-not-run")
        sleep(0.15)
        assert "should-not-run" not in visible(api.call("poll", id=2, after=0, wait=0))
        # A refused claim must not cancel the close that is waiting for it.
        api.call("claim", id=2)
        saved.unlink()
        pid = x("getwindowpid", wid)
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        sleep(0.2)
        daemon.send_signal(signal.SIGSTOP)
        try:
            x("key", "a")
            title(wid, "Connecting")
            close_window(wid)
            title(wid, "Closing")
        finally:
            daemon.send_signal(signal.SIGCONT)
        wait("layout saved after a refused claim", saved.is_file)
        wait(
            "window closed after a refused claim",
            lambda: (
                sp.run(
                    ["xdotool", "search", "--onlyvisible", "--pid", pid],
                    capture_output=True,
                    check=False,
                    timeout=5,
                ).returncode
                == 1
            ),
        )
        owner = next(s for s in api.call("list")["sessions"] if s["id"] == 2)
        assert owner["controlled"]
    print(
        "New controller has its own size. Window close survives a release and a refused claim"
    )


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    os.environ["XDG_STATE_HOME"] = str(Path.home() / "state")
    saved = Path(os.environ["XDG_STATE_HOME"]) / "gladterm/last-window.json"
    with serve() as (daemon, api):
        if "--scale" in sys.argv:
            return scale(api, saved)
        if "--failures" in sys.argv:
            return failures(api, saved)
        if "--handoff" in sys.argv:
            return handoff(daemon, api, saved)
        exercise(api, saved)
    with serve() as (_, api):
        shell(api)
        shell(api)
        with window() as wid:
            title(wid, "Session 3")
            assert [s["id"] for s in api.call("list")["sessions"] if s["controlled"]] == [3]
            send("echo $((8*9))")
            wait(
                "new instance usable",
                lambda: "\n72\n" in visible(api.call("poll", id=3, after=0, wait=0)),
            )
    print("Reused IDs on a new daemon are never restored")


if __name__ == "__main__":
    main()
