"""Edit the accent with the GPUI picker and check a different panel after saving."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import ROOT, click, count, screen, wait, x
from preferences import settings
from sessions import close_window
from tab_titles import paste
from workspace import title


def exercise(wid):
    config = Path.home() / ".config/gladterm/settings.json"
    orchid = (197, 165, 255)
    swatch = (594, 316, 623, 345)

    def shown(color):
        return count(color, swatch) > 500

    def spectrum():
        return len(screen().crop((490, 376, 735, 495)).getcolors(30000)) > 8000

    settings(wid)
    click(608, 332)
    wait("open the spectrum from the swatch", spectrum)
    # The button of an open menu closes it, and it stays closed.
    click(608, 332)
    x("sleep", 0.5)
    assert not spectrum()
    click(608, 332)
    wait("open the spectrum again", spectrum)
    screen().save(ROOT / "native-ui/target/settings-picker.png")
    x("key", "alt+Right", "Down")
    wait("keyboard preview", lambda: not shown(classic.ACCENT))
    # The question about closing keeps the picker and the color from before.
    child = x("getwindowfocus")
    close_window(child)
    x("sleep", 0.5)
    assert not spectrum()
    x("key", "Escape")
    wait("the picker again", spectrum)
    close_window(child)
    x("sleep", 0.5)
    click(508, 467)  # Cancel
    wait("the picker after a click", spectrum)
    # An open spectrum still knows the color from before.
    x("key", "alt+3", "sleep", 0.3)
    x("key", "Escape")
    wait(
        "restore the original accent", lambda: shown(classic.ACCENT) and not spectrum()
    )
    title(wid, "Settings")
    x("key", "alt+1", "Home", "Down", "Down", "Down", "Return")
    wait("Orchid accent", lambda: shown(orchid))
    x("key", "alt+3")
    wait("open the spectrum by keyboard", spectrum)
    # Drag hue from blue to green, then choose a bright shade.
    x(
        "mousemove",
        631,
        534,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        570,
        534,
        "sleep",
        0.1,
        "mouseup",
        1,
    )
    click(692, 395)

    def green():
        r, g, b = screen().getpixel((608, 332))
        if g > 170 and r < 100 and b < 100:
            return (r, g, b)

    wait("green accent preview", green)
    x("key", "Return")
    # The preview can differ from the saved hex color by one level.
    picked = wait("close picker and keep shade", lambda: not spectrum() and green())
    assert shown(picked)
    assert json.loads(config.read_bytes()) == {"language": "en"}
    x("key", "ctrl+s")
    title(wid, "Session 1")
    assert (
        classic.theme(config, "color_scheme")["dark"]["ui"]["accent"]
        == "#" + bytes(picked).hex()
    )
    # Resetting the terminal theme keeps edits to an editor theme that follows it.
    settings(wid, picked)
    click(906, 260)
    x("key", "Home", "Return")
    paste("#11ca87")
    wait("edited editor color", lambda: shown((17, 202, 135)))
    click(672, 260)
    x("key", "Home", "Return")
    wait("terminal color", lambda: not shown((17, 202, 135)))
    click(864, 328)
    x("key", "Up", "Return")  # Restore defaults
    x("key", "ctrl+s")
    title(wid, "Session 1")
    assert (
        classic.theme(config, "editor_theme")["dark"]["editor"]["foreground"]
        == "#11ca87"
    )
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    wait("Orchid panel", lambda: count((37, 31, 54), (10, 95, 360, 800)) > 15000)
    highlight = classic.mix((37, 31, 54), picked, 18)
    wait(
        "new accent on selected session",
        lambda: count(highlight, (10, 145, 365, 530)) > 9000,
    )
    screen().save(ROOT / "native-ui/target/settings-sessions.png")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(wid)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-colors.png")
                raise
    print("Picker preview, restore, hue drag, save and themed Sessions passed.")
