"""Keep an old Sessions list apart from a new service with the same numbers."""

import os
from pathlib import Path

import classic
from crash import detached_window, serve, shell
from flow import SOCKET, click, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible

SELECTED = classic.SELECTED


def selected_row():
    image = screen()
    return next(
        (
            y + 24
            for y in range(150, 800)
            if all(
                sum(image.getpixel((col, row)) == SELECTED for col in range(10, 360))
                > 120
                for row in (y, y + 3, y + 44)
            )
        ),
        None,
    )


def exercise():
    # Both services stay alive. Each has a session 1.
    with serve() as (_, original):
        old = shell(original)
        with detached_window(1) as wid:
            wait("old session in the list", selected_row)
            Path(SOCKET).rename(Path.home() / "previous")
            with serve() as (_, replacement):

                def rows(api):
                    return api.call("list")["sessions"]

                # Leave the list, then open a tab on the new service.
                click(650, 500)
                x("key", "ctrl+shift+t")
                title(wid, "Session 1")
                (new,) = rows(replacement)
                assert new["id"] == old["id"] and new["pid"] != old["pid"]
                assert new["controlled"] and not rows(original)[0]["controlled"]

                # The old row is not this tab, although both are session 1.
                click(150, wait("old session still listed", selected_row))
                title(wid, "Cannot open Session 1")
                x("type", "never-sent")
                # The keyboard returns to the list, then to the tab.
                x("key", "Escape")
                title(wid, "Sessions")
                x("key", "Escape")
                title(wid, "Session 1")
                send("echo $((6*7))")
                wait(
                    "the tab kept its own shell",
                    lambda: (
                        "\n42\n"
                        in visible(replacement.call("poll", id=1, after=0, wait=0))
                    ),
                )
                for api, pid in ((original, old["pid"]), (replacement, new["pid"])):
                    assert [row["pid"] for row in rows(api)] == [pid]
                    assert "never-sent" not in visible(
                        api.call("poll", id=1, after=0, wait=0)
                    )
                assert not rows(original)[0]["controlled"]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    try:
        exercise()
    except Exception:
        screen().save("native-ui/target/failed-sessions-replaced.png")
        raise
    print("An old Sessions row never selected a tab of the replacement service.")
