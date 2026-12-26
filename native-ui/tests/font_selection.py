"""Browse and search installed fonts in a private GPUI Settings window."""

import json
import os
import subprocess as sp
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard
from flow import ROOT, click, count, screen, wait, x
from tab_titles import paste
from workspace import title


def highlighted():
    return count(classic.SELECTED, (234, 269, 792, 294)) > 1600


def exercise(wid):
    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+2", "ctrl+c")
    wait("selected terminal family", lambda: clipboard() == "JetBrains Mono")
    x("key", "alt+3", "ctrl+c")
    wait("bundled interface family", lambda: clipboard() == "Inter")
    # The interface has the same family, so the clipboard must hold another text.
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unchanged", check=True)
    x("key", "alt+7", "ctrl+c")
    wait("status bar defaults to Inter", lambda: clipboard() == "Inter")
    x("key", "alt+8", "ctrl+c")
    wait("status line defaults to Geist Mono", lambda: clipboard() == "Geist Mono")
    for role, families in [
        ("alt+1", ["JetBrains Mono", "Geist Mono", "Cascadia Code"]),
        ("alt+8", ["JetBrains Mono", "Geist Mono", "Cascadia Code"]),
        ("alt+7", ["Inter", "IBM Plex Sans", "Geist"]),
        ("alt+3", ["Inter", "IBM Plex Sans", "Geist"]),
    ]:
        x("key", role)
        for index, name in enumerate(families):
            x("key", "Down", *(["Down"] * index), "Return", "ctrl+c")
            wait(
                f"selected {name} at row {index + 1}",
                lambda name=name: clipboard() == name,
            )
    paste("思源黑体")
    wait("regional font results", highlighted)
    x("key", "Return", "ctrl+c")
    wait("bundled Chinese family", lambda: clipboard() == "Source Han Sans SC")
    x("key", "alt+1")

    # The same partial query offers a grid font first for Terminal and a
    # proportional face first for Global UI. Copy reads the actual field.
    paste("dejavu sans")
    wait("terminal results", highlighted)
    x("key", "Return", "ctrl+c")
    wait("keyboard choice", lambda: clipboard() == "DejaVu Sans Mono")
    x("key", "alt+3")
    paste("DEJAVU SANS")
    wait("interface results", highlighted)
    screen().save(ROOT / "native-ui/target/font-results.png")
    click(650, 282)  # Click past the name to exercise the full row.
    x("key", "ctrl+c")
    wait("mouse choice", lambda: clipboard() == "DejaVu Sans")

    click(897, 240)
    wait("browse all families", highlighted)
    area = (236, 268, 801, 450)
    first = screen().crop(area)
    x("key", "End")
    wait("last installed family visible", lambda: screen().crop(area) != first)
    x("key", "Home")
    wait("first families visible again", lambda: screen().crop(area) == first)
    x("mousemove", 460, 372, "click", "--repeat", 4, "5")
    wait("scroll through samples", lambda: screen().crop(area) != first)
    click(407, 190)  # Outside the dropdown.
    wait("dismissed", lambda: not highlighted())
    x("key", "Down")
    wait("keyboard opens the picker", highlighted)
    x("key", "Escape")
    wait("Escape dismisses only the list", lambda: not highlighted())
    title(wid, "Settings")

    child = x("getwindowfocus")
    x("windowmove", child, 0, 0, "windowsize", child, 680, 410)
    x("key", "alt+5")
    paste("DejaVu Ser")
    wait(
        "compact search results",
        lambda: count(classic.SELECTED, (185, 160, 543, 242)) > 1600,
    )
    screen().crop((0, 0, 680, 410)).save(ROOT / "native-ui/target/font-compact.png")
    x("key", "Return", "ctrl+c")
    wait("compact choice", lambda: clipboard() == "DejaVu Serif")
    for index in range(1, 9):
        x("key", f"alt+{index}", "Tab", "Tab")
        x("type", "Source Han Sans TC")
        x("key", "Tab", "Tab")
        x("type", "Inter")
        x("key", "Tab", "Tab", "Tab", "space")
    x("key", "alt+3", *(["Tab"] * 6), *(["Right"] * 6), "ctrl+s")
    title(wid, "Session 1")
    config = json.loads((Path.home() / ".config/gladterm/settings.json").read_bytes())
    for role in ["font", "ui", "pane", "chat", "composer", "editor", "bar", "status"]:
        assert config[f"{role}_ligatures"] == (role == "font"), role
        assert config[f"{role}_fallbacks"] == ["Source Han Sans TC", "Inter"], config
    assert config["editor_family"] == "JetBrains Mono"
    assert config["ui_size"] == 20
    assert config["chat_family"] == "DejaVu Serif"
    assert config["ui_family"] == "DejaVu Sans"
    assert config["font_family"] == "DejaVu Sans Mono"

    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+2")

    # At 20 px, both digits of the terminal size must fit on one line.
    def single_line_size():
        ink = screen().crop((299, 397, 337, 437)).getchannel("G")
        bounds = ink.point(lambda n: 255 if n > 160 else 0).getbbox()
        return bounds and bounds[2] - bounds[0] >= 16 and bounds[3] - bounds[1] <= 20

    wait("two-digit font size on one line", single_line_size)
    click(304, 756)  # Reset Fonts & layout at the new 20 px UI size.
    x("key", "ctrl+c")
    wait("default terminal family restored", lambda: clipboard() == "JetBrains Mono")
    x("key", "ctrl+s")
    title(wid, "Session 1")
    reset = json.loads((Path.home() / ".config/gladterm/settings.json").read_bytes())
    for role, expected in {
        "font": "JetBrains Mono",
        "editor": "JetBrains Mono",
        "ui": "Inter",
        "pane": "Inter",
        "chat": "Inter",
        "composer": "Inter",
        "bar": "Inter",
        "status": "Geist Mono",
    }.items():
        assert reset[f"{role}_size"] == (12 if role == "bar" else 14), role
        assert reset[f"{role}_family"] == expected, role
        assert reset[f"{role}_ligatures"] == (role != "font"), role

    roles = ["font", "editor", "ui", "pane", "chat", "composer", "bar", "status"]
    for key, steps in [("Left", 6), ("Right", 23)]:
        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "ctrl+2")
        for index in range(1, 9):
            x("key", f"alt+{index}", *(["Tab"] * 6), *([key] * steps))
        x("key", "ctrl+s")
        title(wid, "Session 1")
        saved = json.loads(
            (Path.home() / ".config/gladterm/settings.json").read_bytes()
        )
        sizes = [saved[f"{role}_size"] for role in roles]
        assert sizes == ([10] * 8 if key == "Left" else [32, 32] + [24] * 6), sizes
    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+2", "alt+4", "ctrl+c")
    wait("pane font at the largest UI size", lambda: clipboard() == "Inter")
    x("key", "Escape")
    title(wid, "Session 1")


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(wid)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-font-selection.png")
                raise
    print("Selected installed fonts by role, mouse and keyboard in two window sizes.")
