"""Search real scrollback across tabs and splits, then jump to a background pane."""

import os

from crash import serve, shell, window
from daily import copied
from flow import count, paste, screen, wait, x
from quick_select import highlighted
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
        x("key", "Tab")
        title(wid, "Search tabs")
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


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-search-scope.png")
            raise
