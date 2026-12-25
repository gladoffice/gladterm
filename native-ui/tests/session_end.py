"""End a program or remove finished output through the Sessions pane."""

import os
from contextlib import closing
from pathlib import Path

from crash import serve, shell, window
from flow import (
    SOCKET,
    Connection,
    click,
    keep_sessions,
    screen,
    terminal_active,
    wait,
    x,
)

from tests.test_daemon import visible


def exercise(api):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def title(label):
        wait(label, lambda: x("getwindowname", wid) == f"GladTerm · {label}")

    def click_action(confirm=False, cancel=False):
        # End lives in the left dock. Confirmation stays centered over the window.
        def action():
            image = screen()
            column = 687 if confirm else 345
            red = (67, 39, 51)
            for y in range(160, 650, 3):
                if image.getpixel((column, y)) == red:
                    if cancel:
                        left = next(
                            i
                            for i in range(490, column + 1)
                            if image.getpixel((i, y)) == red
                        )
                        return left - 40, y + 10
                    return column, y + 10

        click(*wait("session action", action))

    first = shell(api)
    second = shell(api)
    finished = api.call(
        "spawn", argv=["/usr/bin/printf", "archived"], cols=100, rows=40
    )
    wait("finished output", lambda: sessions()[finished["id"]]["exit"] is not None)

    with window(first["id"]) as wid:
        title("Session 1")
        x("key", "ctrl+shift+o")
        title("Sessions")
        click_action()
        title("End session")
        click_action(confirm=True, cancel=True)
        title("Sessions")
        x("key", "Escape")
        title("Session 1")
        x("type", "echo $((6*8))")
        x("key", "Return")
        wait(
            "same shell after cancellation",
            lambda: "\n48\n" in visible(api.call("poll", id=1, after=0, wait=0)),
        )

        x("key", "ctrl+shift+o")
        title("Sessions")
        x("key", "Down", "Delete")
        title("End session")
        # A competing claim after opening the confirmation must win.
        with closing(Connection(SOCKET)) as other:
            other.call("claim", id=2)
            x("key", "y")
            title("Sessions")
            assert sessions()[2]["controlled"]
            assert sessions()[2]["pid"] == second["pid"]
        wait("second session released", lambda: not sessions()[2]["controlled"])

        x("key", "End", "Delete")
        title("Remove session")
        x("key", "Escape")
        title("Sessions")
        assert "archived" in visible(api.call("poll", id=3, after=0, wait=0))
        x("key", "Delete")
        title("Remove session")
        x("key", "y")
        title("Sessions")
        assert set(sessions()) == {1, 2}

        x("key", "End", "Delete")
        title("End session")
        x("key", "y")
        title("Sessions")
        assert set(sessions()) == {1}
        wait(
            "detached Bash exited", lambda: not Path(f"/proc/{second['pid']}").exists()
        )

        click_action()
        title("End session")
        click_action(confirm=True)
        title("Sessions")
        assert not sessions()
        wait("attached Bash exited", lambda: not Path(f"/proc/{first['pid']}").exists())
        x("key", "ctrl+shift+t")
        title("Session 4")
        assert set(sessions()) == {4}

        # Another client removes the active session. The picker can still
        # create a shell without inheriting the missing session's directory.
        api.call("close", id=4)
        wait("offline pane", lambda: not terminal_active())
        occupied = shell(api)
        api.call("claim", id=occupied["id"])
        x("key", "ctrl+shift+o")
        title("Sessions")
        x("key", "ctrl+shift+t")
        title("Session 6")
        x("key", "ctrl+shift+w")
        title("Session 4")
        wait("new shell released", lambda: not sessions()[6]["controlled"])

        # Enter should choose the first available shell over the occupied row.
        x("key", "ctrl+shift+o")
        title("Sessions")
        x("key", "Return")
        title("Session 6")
        x("type", "echo $((6*7))")
        x("key", "Return")
        wait(
            "reattached shell accepts input",
            lambda: "\n42\n" in visible(api.call("poll", id=6, after=0, wait=0)),
        )

    print(
        "Cancelled safely, protected a competing controller, "
        "removed finished output, ended two shells and recovered from an offline pane."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    keep_sessions()
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-session-end.png")
            raise
