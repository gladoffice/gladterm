"""Edit the accent with the GPUI picker and check a different panel after saving."""

import json
import os
from pathlib import Path

from crash import serve, shell, window
from flow import ROOT, click, count, screen, wait, x
from preferences import settings
from workspace import title


def exercise(wid):
    config = Path.home() / ".config/gladterm/ui.json"
    sky = (56, 189, 248)
    orchid = (197, 165, 255)
    swatch = (662, 249, 688, 279)

    def shown(color):
        return count(color, swatch) > 500

    def spectrum():
        return len(screen().crop((568, 320, 786, 426)).getcolors(30000)) > 8000

    settings(wid)
    click(670, 265)
    wait("open the spectrum from the swatch", spectrum)
    screen().save(ROOT / "native-ui/target/settings-picker.png")
    x("key", "alt+Right", "Down")
    wait("keyboard preview", lambda: not shown(sky))
    x("key", "Escape")
    wait("restore the original accent", lambda: shown(sky) and not spectrum())
    title(wid, "Settings")
    x("key", "alt+1", "Down", "Return")
    wait("Orchid accent", lambda: shown(orchid))
    x("key", "alt+3")
    wait("open the spectrum by keyboard", spectrum)
    # Drag hue from blue to green, then choose a bright shade.
    x(
        "mousemove",
        720,
        465,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        636,
        465,
        "sleep",
        0.1,
        "mouseup",
        1,
    )
    click(756, 328)

    def green():
        r, g, b = screen().getpixel((672, 266))
        if g > 170 and r < 100 and b < 100:
            return (r, g, b)

    picked = wait("green accent preview", green)
    x("key", "Return")
    wait("close picker and keep shade", lambda: not spectrum() and shown(picked))
    assert not config.exists()
    x("key", "ctrl+s")
    title(wid, "Session 1")
    assert (
        json.loads(config.read_bytes())["theme"]["accent"] == "#" + bytes(picked).hex()
    )
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    wait("Orchid panel", lambda: count((37, 31, 54), (210, 265, 735, 564)) > 15000)
    highlight = tuple((4 * a + b) // 5 for a, b in zip((37, 31, 54), picked))
    wait(
        "new accent on selected session",
        lambda: count(highlight, (210, 400, 730, 470)) > 12000,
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
