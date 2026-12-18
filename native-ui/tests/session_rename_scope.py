"""Refreshing and renaming sessions must never silently widen a batch action."""

import os

import classic
from board import FIRST_ROW
from crash import serve, window
from flow import click, count, wait, x
from workspace import title


def exercise(api, wid):
    title(wid, "Session 1")
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    # A different client closes the only marked session. The user must
    # explicitly select the remaining sessions before a batch can reach them.
    selected = classic.SELECTED
    x("key", "End", "space")
    wait(
        "last row selected",
        lambda: count(selected, (0, FIRST_ROW + 96, 375, FIRST_ROW + 144)) > 2000,
    )
    api.call("close", id=3)
    x("key", 71)  # Plain F5 on Xvfb.
    wait(
        "selection returned to first row",
        lambda: count(selected, (0, FIRST_ROW, 375, FIRST_ROW + 48)) > 2000,
    )
    x("key", "alt+Delete", "ctrl+a", "alt+Delete")
    title(wid, "End selected")
    x("key", "Escape", "ctrl+a")
    title(wid, "Sessions")

    x("key", "g", "Up", "Return")
    wait(
        "first session under workspace heading",
        lambda: count(classic.ACCENT, (0, FIRST_ROW, 85, FIRST_ROW + 30)) > 10,
    )
    click(58, FIRST_ROW + 16)  # Collapse Alpha.
    x("key", "Home", "68")  # Physical F2 on the remaining Beta session.
    title(wid, "Rename session")
    x("key", "ctrl+a")
    x("type", "Renamed")
    x("key", "Return")
    title(wid, "Sessions")
    names = {s["id"]: s.get("name") for s in api.call("list")["sessions"]}
    assert names == {1: None, 2: "Renamed"}
    x("key", "alt+Delete")
    title(wid, "End filtered")
    x("key", "y")
    title(wid, "Sessions")
    assert [s["id"] for s in api.call("list")["sessions"]] == [1]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        for project in ("Alpha", "Beta", "Gamma"):
            api.call(
                "spawn",
                workspace=project,
                argv=["/bin/bash", "--noprofile", "--norc", "-i"],
                cols=100,
                rows=40,
            )
        with window(1) as wid:
            exercise(api, wid)
    print("Refresh and rename preserved the batch scope.")
