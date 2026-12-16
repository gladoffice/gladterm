"""Rename, search and restore split tab groups in a real GPUI window."""

import os
import subprocess as sp
from contextlib import contextmanager
from time import sleep

from crash import serve, shell, window
from flow import click, count, screen, terminal_active, wait, x
from sessions import close_window
from workspace import send, title

from tests.test_daemon import visible


def paste(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    x("key", "ctrl+v")


@contextmanager
def tab_window(sid=None):
    with window(sid) as wid:
        try:
            yield wid
        except Exception:
            screen().save("native-ui/target/failed-tab-titles.png")
            raise


def exercise(api):
    def shell_text(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    shell(api)
    with tab_window(1) as wid:
        title(wid, "Session 1")
        wait("terminal painted", terminal_active)
        for pos in (224, 260):
            for button in (2, 3):
                x("mousemove", pos, 26, "click", button)
        send("echo $((7*9))")
        wait("auxiliary clicks keep keyboard focus", lambda: "63" in shell_text(1))
        assert len(api.call("list")["sessions"]) == 1
        click(260, 26)
        title(wid, "Search tabs")
        x("type", "session")
        x("key", "Tab")
        title(wid, "Find")
        x("key", "ctrl+c")
        wait(
            "query kept between tabs",
            lambda: (
                sp.run(
                    ["xclip", "-selection", "clipboard", "-o"],
                    capture_output=True,
                    timeout=3,
                    check=False,
                ).stdout
                == b"session"
            ),
        )
        x("key", "ctrl+Tab")
        title(wid, "Search tabs")
        x("key", "Escape")
        title(wid, "Session 1")
        assert "session" not in shell_text(1)
        click(27, 24)
        wait(
            "application menu", lambda: count((27, 40, 57), (18, 72, 260, 208)) > 15000
        )
        x("key", "End", "Up", "Up", "Up")
        wait(
            "keyboard selection",
            lambda: count((28, 62, 84), (15, 70, 284, 470)) > 1500,
        )
        screen().save("native-ui/target/tab-menu.png")
        x("key", "Return")
        title(wid, "Command palette")
        x("key", "Escape")
        title(wid, "Session 1")
        x("mousemove", 122, 28, "click", 3, "mousemove", 1200, 980)
        x("key", "Home", "Return")
        title(wid, "Rename tab")
        paste("客户端")
        x("key", "Return")
        title(wid, "Session 1 · 客户端")
        x("key", "ctrl+shift+Right")
        title(wid, "Session 2 · 客户端")
        x("key", "ctrl+shift+t")
        title(wid, "Session 3")
        # Double-click the second tab without triggering a window move or zoom.
        x("mousemove", 287, 28, "click", "--repeat", 2, 1, "mousemove", 1200, 980)
        title(wid, "Rename tab")
        send("Build")
        title(wid, "Session 3 · Build")

        # Rename an inactive group, leaving its selected split intact.
        x("mousemove", 122, 28, "click", 3, "mousemove", 1200, 980)
        x("key", "Home", "Return")
        title(wid, "Rename tab")
        paste("服务端")
        sleep(0.18)
        screen().save("native-ui/target/tab-rename.png")
        x("key", "Return")
        title(wid, "Session 3 · Build")
        click(482, 26)  # search from the tab strip
        title(wid, "Search tabs")
        wait("search panel", lambda: count((21, 31, 44), (200, 320, 730, 540)) > 13000)
        click(855, 87)  # Dismiss with × and type into the same Bash.
        title(wid, "Session 3 · Build")
        send("echo $((7*11))")
        wait("keyboard returned to Build", lambda: "\n77\n" in shell_text(3))
        x("key", "ctrl+shift+g")
        title(wid, "Search tabs")
        x("type", "nothing")
        x("key", "Return")
        title(wid, "Search tabs")
        x("key", "ctrl+a")
        paste("服务")
        x("key", "Return")
        title(wid, "Session 2 · 服务端")
        send("echo $((20+7))")
        wait("kept the selected split", lambda: "\n27\n" in shell_text(2))
        x("key", "ctrl+shift+space")
        title(wid, "Session 1 · 服务端")
        x("key", "ctrl+shift+g")
        title(wid, "Search tabs")
        sleep(0.2)
        screen().save("native-ui/target/tab-search.png")
        send("bUiLd")
        title(wid, "Session 3 · Build")
        for sid in (1, 2, 3):
            assert all(
                text not in shell_text(sid)
                for text in ("服务", "客户端", "nothing", "bUiLd", "Build")
            )
        close_window(wid)
        wait(
            "saved layout",
            lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
        )

    with tab_window() as wid:
        title(wid, "Sessions")
        x("key", "r")
        title(wid, "Session 3 · Build")
        x("windowsize", wid, 540, 360)
        wait(
            "active tab visible after shrinking",
            lambda: count((56, 189, 248), (167, 9, 278, 12)) > 80,
        )
        click(213, 28)
        title(wid, "Session 3 · Build")
        x("key", "ctrl+shift+g")
        title(wid, "Search tabs")
        x("key", "Down", "Up", "Return")
        title(wid, "Session 1 · 服务端")
        x("windowsize", wid, 940, 866)
        x("key", "ctrl+shift+w")
        title(wid, "Session 2 · 服务端")
        sleep(0.2)
        screen().save("native-ui/target/tabs-named.png")
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        paste("not\nallowed")
        x("key", "Return")
        title(wid, "Rename tab")
        x("key", "ctrl+a", "BackSpace", "Return")
        title(wid, "Session 2")
        send("echo $((7*9))")
        wait("renaming returned to the same shell", lambda: "\n63\n" in shell_text(2))
    print("Unicode tab names, search, restore and split focus passed.")


if __name__ == "__main__":
    if not os.getenv("GLADTERM_NATIVE_TEST"):
        raise SystemExit("Use native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
