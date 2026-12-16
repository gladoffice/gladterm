"""Combine directory and status filters, then open a session in reverse directory order."""

import os
from pathlib import Path

from crash import serve, window
from flow import terminal_active, wait, x
from workspace import send, title

from tests.test_daemon import visible


def exercise(api):
    for name in ("charlie", "bravo", "alpha", "delta"):
        folder = Path.home() / name
        folder.mkdir()
        api.call(
            "spawn",
            argv=["/bin/bash", "--norc", "-i"],
            cwd=str(folder),
            rows=40,
            cols=100,
        )
    with window(1) as wid:
        wait("active terminal", terminal_active)
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        # Choose alpha and bravo. Exclude both the current shell and detached delta.
        x("key", "d", "Down", "space", "Down", "Return")
        x("key", "s", "Down", "Return")
        x("key", "o", "Down", "Down", "Down", "Return", "i", "Home", "Return")
        title(wid, "Session 2")
        send("printf 'chosen-%s\\n' \"${PWD##*/}\"")
        wait(
            "bravo shell receives input",
            lambda: "chosen-bravo" in visible(api.call("poll", id=2, after=0, wait=0)),
        )
        assert [s["id"] for s in api.call("list")["sessions"] if s["controlled"]] == [
            1,
            2,
        ]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
    print("Combined filters and reverse directory order opened the right shell.")
