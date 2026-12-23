"""Filter and mark separate PTYs in two Sessions panes in the same window."""

import os

import classic
from board import ROWS
from crash import serve, shell, window
from editor import clipboard
from flow import click, count, keep_sessions, paste, title, wait, x
from launch_menu import hover_panes


def exercise(api):
    for _ in range(4):
        shell(api)
    instance = api.call("list")["instance"]
    for sid, name in enumerate(("frontend-build", "frontend-test", "backend"), 2):
        api.call("rename", instance=instance, id=sid, name=name)

    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        wait("left Sessions", lambda: count(classic.SELECTED, ROWS) > 2000)
        x("key", "ctrl+f")
        paste("frontend")
        x("key", "Escape", "End", "space")

        hover_panes()
        click(220, 122)  # Right fixed dock
        click(200, 73)  # Sessions
        right_rows = (600, ROWS[1], 910, ROWS[3])
        wait("right Sessions", lambda: count(classic.SELECTED, right_rows) > 2000)
        x("key", "ctrl+f")
        paste("backend")
        x("key", "Escape", "alt+Delete")
        title(wid, "End filtered")
        x("key", "Escape")
        title(wid, "Sessions")
        x("key", "Escape")
        wait(
            "only left Sessions remains",
            lambda: count(classic.SELECTED, right_rows) < 2000,
        )

        click(110, 475)
        x("key", "ctrl+f", "ctrl+c")
        wait("left search text", lambda: clipboard() == "frontend")
        x("key", "Escape", "alt+a")
        title(wid, "Session 3")
        owners = {s["id"] for s in api.call("list")["sessions"] if s["controlled"]}
        assert owners == {1, 3}


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        exercise(api)
    print("Closing one Sessions pane preserved the other pane's search and marks.")
