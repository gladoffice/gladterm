"""Rename, search and restore split tab groups in a real GPUI window."""

import os
import subprocess as sp
from contextlib import contextmanager
from time import sleep

import classic
from crash import serve, shell, window
from daily import copied
from flow import (
    click,
    count,
    keep_sessions,
    pick,
    screen,
    terminal_active,
    wait,
    x,
)
from sessions import close_window
from workspace import palette, send, title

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
        for pos in (224, 260, 296):
            for button in (2, 3):
                x("mousemove", pos, 26, "click", button)
        send("echo $((7*9))")
        wait("auxiliary clicks keep keyboard focus", lambda: "63" in shell_text(1))
        assert len(api.call("list")["sessions"]) == 1
        click(296, 26)
        title(wid, "Find")
        x("type", "pty 1")
        copied("PTY 1")
        x("key", "ctrl+a")
        x("type", "BASH")
        copied("PTY 1")
        for target in ("File", "AI conversations", "Command palette", "Help", "Find"):
            x("key", "ctrl+Tab")
            title(wid, target)
        x("key", "Escape")
        title(wid, "Session 1")
        assert "pty 1" not in shell_text(1)
        x("mousemove", 296, 26)
        wait(
            "search shortcuts",
            lambda: count(classic.TOOLBAR, (155, 62, 393, 183)) > 12000,
        )
        click(213, 167)
        title(wid, "Command palette")
        x("key", "Escape")
        title(wid, "Session 1")
        x("mousemove", 122, 28, "click", 3, "mousemove", 1200, 980)
        x("key", "Home", "Return")
        title(wid, "Rename tab")
        paste("客户端")
        x("key", "Return")
        title(wid, "Session 1 · 客户端")
        palette(wid, "pane.split_right", "Session 2 · 客户端")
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
        click(518, 26)  # search from the tab strip
        title(wid, "Find")
        wait(
            "search window", lambda: count(classic.PANEL, (200, 320, 730, 540)) > 13000
        )
        click(890, 139)  # Dismiss with × and type into the same Bash.
        title(wid, "Session 3 · Build")
        send("echo $((7*11))")
        wait("keyboard returned to Build", lambda: "\n77\n" in shell_text(3))
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        x("key", "alt+a")
        x("type", "nothing")
        x("key", "Return")
        title(wid, "Find")

        def query():
            return screen().crop((55, 184, 885, 214))

        entered = query()
        x("key", "ctrl+a")
        wait("query selected", lambda: query() != entered)
        selected = query()
        paste("服务")
        # Copying replaces the clipboard, so the query must be pasted first.
        wait("query pasted", lambda: query() != selected)
        copied("服务端")
        pick(wid, "Session 2 · 服务端")
        send("echo $((20+7))")
        wait("kept the selected split", lambda: "\n27\n" in shell_text(2))
        # A session number can also select an inactive split inside a named tab.
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        x("type", "1")  # Search still covers all sessions.
        copied("服务端")
        pick(wid, "Session 1 · 服务端")
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        sleep(0.2)
        screen().save("native-ui/target/tab-search.png")
        x("type", "bUiLd")
        pick(wid, "Session 3 · Build")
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
        title(wid, "Session 3 · Build")
        x("windowsize", wid, 540, 360)
        wait(
            "active tab visible after shrinking",
            lambda: count(classic.ACCENT, (146, 9, 230, 12)) > 80,
        )
        click(180, 28)
        title(wid, "Session 3 · Build")
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        # The last query is selected and all sessions stay checked.
        x("key", "BackSpace", "Down", "Up")
        pick(wid, "Session 1 · 服务端")
        x("windowsize", wid, 940, 866)
        x("key", "ctrl+shift+w")
        title(wid, "Session 2 · 服务端")
        sleep(0.2)
        screen().save("native-ui/target/tabs-named.png")
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        paste("one\nline")  # Names stay on one line.
        x("key", "Return")
        title(wid, "Session 2 · one line")
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        x("key", "ctrl+a", "BackSpace", "Return")
        title(wid, "Session 2")
        send("echo $((7*9))")
        wait("renaming returned to the same shell", lambda: "\n63\n" in shell_text(2))
    print("Unicode tab names, search, restore and split focus passed.")


if __name__ == "__main__":
    if not os.getenv("GLADTERM_NATIVE_TEST"):
        raise SystemExit("Use native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        exercise(api)
