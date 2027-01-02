"""Dismiss panels and windows with the pointer and continue typing in the same shell."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import (
    SEARCH_TITLES,
    SETTINGS_TITLES,
    click,
    count,
    screen,
    terminal_active,
    wait,
    x,
)
from workspace import send, title

from tests.test_daemon import visible


def corner():
    # Panels have different widths and heights. Locate their outside border.
    image = screen()
    border = classic.BORDER
    top = next((y for y in range(52, 420) if image.getpixel((470, y)) == border), None)
    if top:
        right = next(
            (x for x in range(918, 630, -1) if image.getpixel((x, 430)) == border), None
        )
        if right:
            return right - 34, top + 36


def exercise(api, wid):
    def close(name, destination="Session 1"):
        title(wid, name)
        if name in SETTINGS_TITLES:
            button = 918, 132
        elif name in SEARCH_TITLES:
            button = 890, 139
        else:
            button = wait(name + " panel", corner)
        click(*button)
        if name == "Settings":
            # The edited color gets a question, with Save as the first answer.
            x("sleep", 0.4, "key", "Left", "Return")
        title(wid, destination)

    title(wid, "Session 1")
    send("n=14")
    for action, name in [
        ("ctrl+shift+h", "Hosts"),
        ("ctrl+shift+x", "Plugins"),
        ("ctrl+shift+r", "Rename tab"),
        ("ctrl+shift+f", "Find"),
        ("ctrl+shift+p", "Command palette"),
        ("ctrl+alt+k", "Keyboard shortcuts"),
        ("ctrl+alt+h", "Help"),
        ("ctrl+comma", "Settings"),
        ("ctrl+shift+o", "Sessions"),
    ]:
        x("key", action)
        if name == "Settings":
            title(wid, name)
            x("key", "Tab")
            x("type", "#eeaabb")
        if name == "Sessions":
            title(wid, name)
            x("key", "Delete")
            wait(
                "confirmation", lambda: count((67, 39, 51), (510, 420, 720, 575)) > 1300
            )
            close("End session", "Sessions")
            wait(
                "cancel returned to list",
                lambda: count((67, 39, 51), (510, 420, 720, 575)) < 1300,
            )
            click(362, 68)  # Sessions dock close button
            title(wid, "Session 1")
        else:
            close(name)
        print(name, flush=True)
        wait("active grid", terminal_active)
    config = Path.home() / ".config/gladterm/settings.json"
    assert json.loads(config.read_bytes()) == {"language": "en"}
    send("echo $((n*3))")
    wait(
        "focus in the original Bash",
        lambda: "\n42\n" in visible(api.call("poll", id=1, after=0, wait=0)),
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save("native-ui/target/failed-panel-close.png")
                raise
