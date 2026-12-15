"""Search commands, edit shortcuts and filter Help in an isolated GPUI window."""

import json
import os
from pathlib import Path

from crash import serve, shell, window
from flow import count, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible


def selected_row():
    return count((33, 59, 85), (160, 240, 780, 640)) > 8000


def conflict_warning():
    footer = screen().crop((160, 600, 780, 730))
    return sum(n for n, (r, _, b) in footer.getcolors(100000) if r - b > 80) > 40


def exercise(api):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    keys = Path.home() / ".config/gladterm/keys.json"
    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+x")
        title(wid, "Command palette")
        wait("commands painted", selected_row)
        screen().save("native-ui/target/commands.png")
        send("split right")
        title(wid, "Session 2")
        wait("side-by-side shells", lambda: frame(1)["cols"] == frame(2)["cols"] == 47)
        assert "split right" not in visible(frame(1))

        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        send("tab.new")
        x("key", "ctrl+shift+l")
        wait("Layout shortcut conflict", conflict_warning)
        assert not keys.exists()
        x("key", "ctrl+shift+y")
        wait("saved binding", keys.is_file)
        assert json.loads(keys.read_text()) == {"tab.new": "ctrl-shift-y"}
        x("key", "Escape")
        title(wid, "Session 2")
        x("key", "ctrl+shift+y")
        title(wid, "Session 3")
        wait("full-width tab", lambda: frame(3)["cols"] == 100)

        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        send("tab.new")
        x("key", "BackSpace")
        wait("default restored", lambda: json.loads(keys.read_text()) == {})
        x("key", "Escape")
        title(wid, "Session 3")
        x("key", "ctrl+shift+t")
        title(wid, "Session 4")

        x("key", "ctrl+alt+h")
        title(wid, "Help")
        wait("help topics", selected_row)
        x("type", "reconnectsz")
        wait("no matching topic", lambda: not selected_row())
        x("key", "BackSpace")
        wait("F5 reconnect instructions", selected_row)
        x("key", "Escape")
        title(wid, "Session 4")
        send("echo $((6*7))")
        wait("shell focus restored", lambda: "\n42\n" in visible(frame(4)))
        assert "reconnects" not in visible(frame(4))
    print("Command search, shortcut conflict, rebind, reset and Help passed.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
