"""End a program or remove finished output through the real Sessions picker."""

import os
from contextlib import closing
from pathlib import Path

from crash import serve, shell, window
from flow import SOCKET, Connection, click, screen, wait, x

from tests.test_daemon import visible


def exercise(api):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def title(label):
        wait(label, lambda: x("getwindowname", wid) == f"GladTerm · {label}")

    def first_action(confirm=False):
        # The confirmation action is wider than the per-row End button.
        image = screen()
        red = (67, 39, 51)
        for y in range(220, 650, 3):
            if image.getpixel((687, y)) != red:
                continue
            left = next(x for x in range(490, 688) if image.getpixel((x, y)) == red)
            if (left < 636) == confirm:
                return left, y + 10

    def click_action(confirm=False, cancel=False):
        left, y = wait("session action", lambda: first_action(confirm))
        click(left - 40 if cancel else left + 10, y)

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

    print(
        "Cancelled safely, protected a competing controller, "
        "removed finished output and ended two shells."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-session-end.png")
            raise
