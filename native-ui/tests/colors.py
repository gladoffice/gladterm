"""Edit the accent with the GPUI picker and check a different panel after saving."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import ROOT, click, count, screen, wait, x
from preferences import settings
from workspace import title


def exercise(wid):
    config = Path.home() / ".config/gladterm/settings.json"
    orchid = (197, 165, 255)
    swatch = (753, 254, 779, 284)

    def shown(color):
        return count(color, swatch) > 500

    def spectrum():
        return len(screen().crop((660, 328, 875, 433)).getcolors(30000)) > 8000

    settings(wid)
    click(766, 269)
    wait("open the spectrum from the swatch", spectrum)
    screen().save(ROOT / "native-ui/target/settings-picker.png")
    x("key", "alt+Right", "Down")
    wait("keyboard preview", lambda: not shown(classic.ACCENT))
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
        812,
        473,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        727,
        473,
        "sleep",
        0.1,
        "mouseup",
        1,
    )
    click(848, 332)

    def green():
        r, g, b = screen().getpixel((766, 269))
        if g > 170 and r < 100 and b < 100:
            return (r, g, b)

    picked = wait("green accent preview", green)
    x("key", "Return")
    wait("close picker and keep shade", lambda: not spectrum() and shown(picked))
    assert json.loads(config.read_bytes()) == {"language": "en"}
    x("key", "ctrl+s")
    title(wid, "Session 1")
    assert (
        json.loads(config.read_bytes())["theme"]["accent"] == "#" + bytes(picked).hex()
    )
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    wait("Orchid panel", lambda: count((37, 31, 54), (10, 95, 360, 800)) > 15000)
    highlight = tuple((4 * a + b) // 5 for a, b in zip((37, 31, 54), picked))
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
