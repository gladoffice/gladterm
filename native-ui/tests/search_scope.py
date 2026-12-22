"""Search real scrollback across tabs and splits, then jump to a background pane."""

import os

from crash import serve, shell, window
from daily import copied
from flow import count, highlighted, paste, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible


def exercise(api):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def highlights():
        return count((101, 80, 43), (40, 100, 905, 740))

    shell(api)
    with window(1) as wid:
        for sid in (1, 2, 3, 4):
            if sid == 3:
                # The second tab now has 3 on the left and 2 on the right.
                x("key", "ctrl+shift+p")
                title(wid, "Command palette")
                send("pane.split_left")
            elif sid > 1:
                x("key", "ctrl+shift+t")
            title(wid, f"Session {sid}")
            # Only the output matches. Leave it well above the live viewport.
            send(f'echo build"scope" {sid}; seq 1 101')
            wait("scrollback", lambda sid=sid: frame(sid)["history"] > 40)

        x("key", "ctrl+Page_Down")
        title(wid, "Session 1")
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        paste("buildscope")
        wait("current session highlighted", highlighted)
        copied("buildscope 1")
        # Compare identical highlighted words, independent of the installed font.
        single = highlights()
        x("key", "alt+2")
        title(wid, "Find")
        wait("all four sessions", lambda: highlights() > 3.5 * single)
        copied("buildscope 1")
        x("key", "Down")
        copied("buildscope 3")
        x("key", "Down")
        copied("buildscope 2")
        screen().save("native-ui/target/search-scope.png")
        x("key", "alt+1")
        wait("current session only", lambda: 0.5 * single < highlights() < 1.5 * single)
        copied("buildscope 1")

        x("key", "alt+3", "Down", "Down", "space", "Return")
        wait("two sessions", lambda: 1.5 * single < highlights() < 2.5 * single)
        x("key", "ctrl+a")
        paste("buildscope 3")
        wait("left pane excluded", lambda: not highlighted())
        x("key", "ctrl+a")
        paste("buildscope 2")
        wait("right pane included", highlighted)
        copied("buildscope 2")
        assert all(frame(i)["offset"] == 0 for i in (1, 2, 3, 4))

        x("key", "Return")
        title(wid, "Session 2")
        wait("visible result", lambda: visible(frame(2)).startswith("buildscope 2"))
        assert frame(2)["offset"] > 0
        assert frame(1)["offset"] == frame(3)["offset"] == frame(4)["offset"] == 0

        # Title hits and transcript hits share one list. F3 must go to
        # the output, while Enter on the title returns to the active split.
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        send("BuildScope")
        title(wid, "Session 2 · BuildScope")
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        paste("buildscope")
        wait(
            "matching lines under both split titles",
            lambda: highlights() > 3.5 * single,
        )
        copied("BuildScope")
        x("key", 69)
        copied("buildscope 2")
        x("key", "Up")
        copied("BuildScope")
        x("key", "Up", "Return")
        title(wid, "Session 2 · BuildScope")
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        x("key", "ctrl+a", "BackSpace", "Return")
        title(wid, "Session 2")

        # A session no tab owns is available only in the Sessions scope.
        extra = api.call(
            "spawn",
            argv=["sh", "-c", "echo detachedscope; seq 101; exec cat"],
            cols=100,
            rows=40,
        )["id"]
        wait("detached scrollback", lambda: frame(extra)["history"] > 40)
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        paste("detachedscope")
        x("key", "alt+4")
        wait("detached result", highlighted)
        copied("detachedscope")
        x("key", "Return")
        title(wid, "Find")
        assert frame(extra)["offset"] == 0
        assert not next(s for s in api.call("list")["sessions"] if s["id"] == extra)[
            "controlled"
        ]
        x("key", "Escape")
        title(wid, "Session 2")

        # The wide glyph cannot fit in the last column. F3 must reach the
        # second occurrence after that soft wrap without duplicating rows.
        width = frame(2)["cols"]
        history = frame(2)["history"]
        # POSIX printf accepts octal bytes for 中 even in a non-UTF-8 shell.
        send(rf"printf 'rep''eat%0*d\344\270\255rep''eat\n' {width - 7} 0; seq 101")
        wait("wrapped line", lambda: frame(2)["history"] > history + 95)
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        paste("repeat")
        wait(
            "active occurrence",
            lambda: count((255, 223, 140), (40, 100, 905, 740)) > 250,
        )
        copied("repeat" + "0" * (width - 7) + "中repeat")
        x("key", 69, "Return")  # Physical F3 on Xvfb.
        title(wid, "Session 2")
        wait(
            "matching continuation row",
            lambda: visible(frame(2)).startswith("中repeat"),
        )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-search-scope.png")
            raise
