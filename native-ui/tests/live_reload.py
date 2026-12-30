"""Change files of the settings folder from outside while windows are open."""

import json
import os
from time import sleep

from cli import FAILED, HOME, main
from flow import (
    at_rest,
    hold_reader,
    screen,
    search_window,
    settings_window,
    title,
    visible_windows,
    wait,
    x,
)
from PIL import ImageChops

CONFIG = HOME / ".config/gladterm"
SETTINGS = CONFIG / "settings.json"
KEYS = CONFIG / "keys.json"
THEME = CONFIG / "themes/Mine.gladtheme.json"


def replace(path, text):
    """Many editors write a new file and rename it."""
    path.parent.mkdir(exist_ok=True)
    other = path.with_name(".new")
    other.write_text(text)
    other.rename(path)


def differs(before):
    image = ImageChops.difference(screen().convert("L"), before.convert("L"))
    return sum(image.point(lambda v: v > 16 and 255).histogram()[128:])


def exercise(cli):
    second = cli.json("window", "new", "--window", cli.window)["window"]
    windows = [cli.window, second]

    def columns():
        sizes = {s["id"]: s for s in map(size, (1, 2))}
        return [sizes[1]["cols"], sizes[2]["cols"]]

    def size(sid):
        frame = cli.api.call("poll", id=sid, after=0, wait=0)
        return {"id": sid, "cols": frame["cols"]}

    def value(name, window=cli.window):
        found = cli.json("settings", "get", name, "--window", window)
        return found["value"]

    settings = json.loads(SETTINGS.read_text())
    wait("both windows drawn", lambda: all(c != 80 for c in columns()))
    before = columns()
    replace(SETTINGS, json.dumps(settings | {"font_size": 22}))
    wait(
        "larger text in both windows",
        lambda: all(new < old for new, old in zip(columns(), before)),
    )
    large = columns()
    # Writing in place counts, too.
    SETTINGS.write_text(json.dumps(settings))
    wait("the old size again", lambda: columns() == before)

    # An invalid file changes nothing and nothing overwrites it.
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid)
    at_rest()
    clean = screen()
    broken = '{\n  "font_size": 22,\n  "wheel'
    replace(SETTINGS, broken)
    wait("the error", lambda: differs(clean) > 1000)
    assert columns() == before
    cli.fails(FAILED, "settings", "set", "wheel_lines=5", "--window", cli.window)
    assert SETTINGS.read_text() == broken
    replace(SETTINGS, json.dumps(settings | {"font_size": 99}))
    sleep(0.6)
    assert columns() == before
    replace(SETTINGS, json.dumps(settings | {"font_size": 22}))
    wait("the corrected file", lambda: columns() == large)
    replace(SETTINGS, json.dumps(settings))
    wait("no error left", lambda: columns() == before and differs(clean) < 500)

    def key(window):
        rows = cli.json("shortcut", "list", "--window", window)["shortcuts"]
        return next(row["keys"] for row in rows if row["action"] == "tab.new")

    # While an external keys file is still being read the palette works.
    # A newer file must win even when the previous read finally completes.
    slow = CONFIG / "slow-keys"
    os.mkfifo(slow)
    slow.replace(KEYS)
    with hold_reader(KEYS) as writer:
        x("key", "ctrl+shift+p")
        palette = wait(
            "palette during reload", lambda: search_window(cli.wid), timeout=5
        )
        x("windowfocus", "--sync", palette, "key", "Escape")
        replace(KEYS, '{"tab.new": "ctrl-shift-y"}')
        writer.write('{"tab.new": "ctrl-alt-y"}')
    wait("the shortcut", lambda: all(key(w) == ["ctrl-shift-y"] for w in windows))
    replace(KEYS, '{"tab.new": "ctrl-alt-y", "no.action": "ctrl-alt-u"}')
    sleep(0.6)
    assert all(key(w) == ["ctrl-shift-y"] for w in windows)
    replace(KEYS, "{}")
    wait(
        "the default shortcut",
        lambda: all("ctrl-shift-y" not in key(w) for w in windows),
    )

    # A color theme that is in use.
    THEME.parent.mkdir(exist_ok=True)
    cli.text("theme", "export", THEME, "--window", cli.window)
    theme = json.loads(THEME.read_text()) | {"name": "Mine"}
    replace(THEME, json.dumps(theme))
    replace(SETTINGS, json.dumps(settings | {"color_scheme": "user:Mine"}))
    wait("the theme in use", lambda: value("color_scheme") == "user:Mine")
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid)
    at_rest()
    plain = screen()
    for mode in ("light", "dark"):
        theme[mode]["ui"]["background"] = "#7a1020"
    replace(THEME, json.dumps(theme))
    wait("the new color", lambda: differs(plain) > 20000)
    replace(SETTINGS, json.dumps(settings))
    wait("the old color", lambda: value("color_scheme") != "user:Mine")

    # The custom theme keeps its ID, so settings.json does not tell of a change.
    set_color = ["theme", "set", "--window", cli.window, "--for", "interface"]
    cli.text(*set_color, "background=#7a1020")
    wait("the custom color", lambda: differs(plain) > 20000)
    cli.text("settings", "open", "appearance", "--window", cli.window)
    page = settings_window(cli.wid, "GladTerm · Settings")
    before_file = SETTINGS.read_bytes()
    file = CONFIG / "themes/custom-interface.json"
    custom = json.loads(file.read_text())
    for mode in ("light", "dark"):
        custom[mode]["ui"]["background"] = "#10207a"
    replace(file, json.dumps(custom))

    def background(window):
        shown = cli.json("theme", "show", "--window", window)
        return shown["dark"]["interface"]["background"]

    wait("the color in use", lambda: all(background(w) == "#10207a" for w in windows))
    assert SETTINGS.read_bytes() == before_file
    # The open Settings window took it over, so its Save keeps it.
    x("windowfocus", "--sync", page, "key", "ctrl+s")
    wait("settings saved", lambda: page not in visible_windows(cli.wid))
    assert json.loads(file.read_text()) == custom
    assert background(cli.window) == "#10207a"
    cli.text("theme", "delete", "custom:interface", "--yes", "--window", cli.window)
    assert not file.exists()

    # An open Settings window keeps its unsaved edit and takes the rest.
    cli.text("settings", "open", "terminal", "--window", cli.window)
    settings_page = settings_window(cli.wid, "GladTerm · Settings")
    x("key", "ctrl+3", "Tab", "Tab", "space", "sleep", 0.3)
    replace(SETTINGS, json.dumps(settings | {"font_size": 22}))
    wait("text behind Settings", lambda: columns() == large)
    title(cli.wid, "Settings")
    x("key", "ctrl+s")
    wait("settings closed", lambda: settings_page not in visible_windows(cli.wid))
    saved = json.loads(SETTINGS.read_text())
    assert saved["font_size"] == 22 and saved["right_click_copy_paste"] is True, saved
    print("Every window applied changed files and kept its values for invalid ones.")


if __name__ == "__main__":
    main(exercise)
