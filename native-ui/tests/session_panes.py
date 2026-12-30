"""Filter and mark separate PTYs in two Sessions panes in the same window."""

import os

import classic
from board import ROWS
from crash import serve, shell, window
from editor import clipboard
from flow import click, count, keep_sessions, paste, screen, title, wait, x
from launch_menu import hover_panes

# The warning color of a dark theme.
WARNING = (255, 214, 154)


def warning():
    """The button that gives the control of the active session away."""
    right, bottom = ROWS[2], ROWS[1]
    image = screen().convert("RGB")
    spots = [
        (left, top)
        for top in range(60, bottom)
        for left in range(right)
        if all(
            abs(a - b) < 30
            for a, b in zip(image.getpixel((left, top)), WARNING, strict=True)
        )
    ]
    return spots and tuple(sum(side) // len(spots) for side in zip(*spots, strict=True))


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
        click(220, 73)  # Sessions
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

        def owners():
            sessions = api.call("list")["sessions"]
            return {s["id"] for s in sessions if s["controlled"]}

        assert owners() == {1, 3}

        # A press on Release that began for session 3 does not release session 1.
        release = wait("Release", warning)
        x("mousemove", *release, "mousedown", 1)
        x("key", "ctrl+Page_Up")
        title(wid, "Session 1")
        x("sleep", 0.3, "mouseup", 1, "sleep", 0.5)
        assert owners() == {1, 3}
        click(*release)
        wait("only session 1 released", lambda: owners() == {3})


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        exercise(api)
    print("Closing one Sessions pane preserved the other pane's search and marks.")
