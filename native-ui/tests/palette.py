"""Search commands, edit shortcuts and filter Help in an isolated GPUI window."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import click, count, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible


def selected_row(color=classic.SELECTED):
    return count(color, (160, 240, 780, 640)) > 8000


def conflict_warning(region=(220, 616, 912, 746)):
    footer = screen().crop(region)
    return sum(n for n, (r, _, b) in footer.getcolors(100000) if r - b > 80) > 40


def exercise(api):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    keys = Path.home() / ".config/gladterm/keys.json"
    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+p")
        title(wid, "Command palette")
        wait("commands painted", selected_row)
        screen().save("native-ui/target/commands.png")
        send("split right")
        title(wid, "Session 2")
        wait("side-by-side shells", lambda: frame(1)["cols"] == frame(2)["cols"] == 53)
        assert "split right" not in visible(frame(1))

        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        send("tab.new")

        def recording():
            # Both horizontal edges of the keycap are two pixels thick.
            box = screen().crop((360, 390, 580, 480))
            edges = [
                y
                for y in range(box.height)
                if sum(box.getpixel((x, y)) == classic.ACCENT for x in range(box.width))
                > 55
            ]
            return len(edges) == 4 and edges[-1] - edges[0] > 15

        wait("recording shortcut", recording)
        assert count(classic.ACCENT, (235, 260, 245, 288)) == 0
        screen().save("native-ui/target/shortcut-recording.png")
        click(668, 506)
        wait("Cancel restored the normal keycap", lambda: not recording())
        x("mousemove", 414, 274)
        wait(
            "row highlighted on hover",
            lambda: screen().getpixel((500, 274)) == classic.HOVER,
        )
        assert not recording() and not keys.exists()
        click(414, 274)
        wait("record again", recording)
        x("key", "Escape")
        wait("Escape keeps the hovered row without recording", lambda: not recording())
        click(414, 274)
        wait("record after Escape", recording)
        x("key", "ctrl+shift+f")
        wait("Find shortcut conflict", lambda: conflict_warning((234, 460, 711, 530)))
        assert not keys.exists()
        x("key", "ctrl+shift+l")
        wait("saved binding", keys.is_file)
        assert json.loads(keys.read_text()) == {"tab.new": "ctrl-shift-l"}
        x("key", "Escape")
        title(wid, "Session 2")
        x("key", "ctrl+shift+l")
        title(wid, "Session 3")
        wait("full-width tab", lambda: frame(3)["cols"] == 112)

        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        send("tab.new")
        x("key", "BackSpace")
        wait("default restored", lambda: json.loads(keys.read_text()) == {})
        # The plus takes another key, and Delete removes the selected one.
        x("key", "Return")
        wait("record a second key", recording)
        x("key", "Right", "ctrl+alt+n")
        several = {"tab.new": ["ctrl-shift-t", "ctrl-alt-n"]}
        wait("two keys", lambda: json.loads(keys.read_text()) == several)
        screen().save("native-ui/target/shortcut-keys.png")
        x("key", "Return")
        wait("record with two keys", recording)
        x("key", "Delete")
        only = {"tab.new": "ctrl-alt-n"}
        wait("first key removed", lambda: json.loads(keys.read_text()) == only)
        x("key", "Return")
        wait("record again after Delete", recording)
        x("key", "BackSpace")
        wait("default restored again", lambda: json.loads(keys.read_text()) == {})
        x("key", "Escape")
        title(wid, "Session 3")
        x("key", "ctrl+shift+t")
        title(wid, "Session 4")
        x("key", "ctrl+shift+Page_Up", "ctrl+alt+3")
        title(wid, "Session 3")
        x("key", "ctrl+alt+2", "ctrl+shift+Page_Down", "ctrl+alt+2")
        title(wid, "Session 3")
        x("key", "ctrl+alt+3")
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

        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "alt+1", "Home", "Down", "Down", "Down", "Return", "ctrl+s")
        title(wid, "Session 4")
        x("key", "ctrl+shift+p")
        title(wid, "Command palette")
        panel = (37, 31, 54)
        selected = classic.mix(panel, (197, 165, 255), 18)
        wait("Orchid selection", lambda: selected_row(selected))
        assert count(panel, (160, 240, 780, 640)) > 80000
        screen().save("native-ui/target/commands-orchid.png")
        send("tab.new")
        title(wid, "Session 5")

    # One unusable entry keeps the others working and survives a later change.
    keys.write_text('{"tab.new": "ctrl-shift-f", "tab.rename": "x"}')
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        wait("skipped entry reported", conflict_warning)
        send("pane.balance")
        wait(
            "an unassigned action also gets a highlighted keycap",
            lambda: count((197, 165, 255), (355, 390, 590, 480)) > 110,
        )
        x("key", "ctrl+alt+b")
        saved = {
            "tab.new": "ctrl-shift-f",
            "tab.rename": "x",
            "pane.balance": "ctrl-alt-b",
        }
        wait("saved beside it", lambda: json.loads(keys.read_text()) == saved)
        x("key", "Escape")
        title(wid, "Session 1")
        x("key", "ctrl+shift+f")
        title(wid, "Session 6")

        # Reset includes overrides outside the filter. Cancel must keep them all.
        prefs = Path.home() / ".config/gladterm/settings.json"
        appearance = prefs.read_bytes()
        x("key", "ctrl+alt+k")
        title(wid, "Keyboard shortcuts")
        x("type", "pane.balance")

        def confirming():
            return count((197, 165, 255), (490, 400, 720, 590)) > 700

        click(260, 725)
        wait("confirm resetting all bindings", confirming)
        x("key", "Escape")
        wait("cancel kept custom shortcuts", lambda: not confirming())
        assert json.loads(keys.read_text()) == saved
        x("key", "alt+r")
        wait("confirm by keyboard", confirming)
        x("key", "Tab", "Return")
        wait("all overrides removed", lambda: json.loads(keys.read_text()) == {})
        assert prefs.read_bytes() == appearance
        x("key", "Escape")
        title(wid, "Session 6")
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        x("key", "Escape")
        title(wid, "Session 6")
        x("key", "ctrl+shift+t")
        title(wid, "Session 7")
    print("Themed command search, shortcut conflict, rebind, reset and Help passed.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
