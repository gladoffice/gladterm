"""Switch color modes without losing the chosen scheme or custom colors."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import ROOT, click, count, screen, wait, x
from preferences import settings
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible


def exercise(api):
    config = Path.home() / ".config/gladterm/settings.json"
    shell(api)

    def contents():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def preview(rgb):
        wait("preview changed", lambda: count(rgb, (230, 368, 460, 436)) > 5000)

    def grid(rgb):
        wait("terminal repainted", lambda: count(rgb, (60, 200, 860, 620)) > 300000)

    dark, light = classic.BACKGROUND, (255, 255, 255)
    custom = (118, 47, 156)
    with window(1) as wid:
        title(wid, "Session 1")
        send("export COLOR_TEST=preserved")
        wait("shell ready", lambda: "COLOR_TEST=preserved" in contents())
        original = contents()
        settings(wid)
        screen().save(ROOT / "native-ui/target/settings-dark.png")
        x("key", "alt+4")
        preview(light)
        wait(
            "Classic White toolbar",
            lambda: count((238, 238, 238), (460, 310, 580, 345)) > 2500,
        )
        screen().save(ROOT / "native-ui/target/settings-light.png")
        x("key", "Escape")
        title(wid, "Session 1")
        grid(dark)
        assert json.loads(config.read_bytes()) == {"language": "en"}
        settings(wid)
        click(340, 193)
        preview(light)
        click(848, 268)
        x("key", "ctrl+a")
        paste("#762f9c")
        wait("custom accent", lambda: count(custom, (753, 254, 779, 284)) > 650)
        x("key", "alt+4")
        preview(dark)
        x("key", "alt+4")
        wait(
            "unsaved custom accent restored",
            lambda: count(custom, (753, 254, 779, 284)) > 650,
        )
        x("key", "ctrl+s")
        title(wid, "Session 1")
        grid(light)
        saved = json.loads(config.read_bytes())
        assert saved["appearance"] == "light"
        assert saved["light_theme"]["accent"] == "#762f9c"
        assert saved["theme"]["accent"] == "#66ccff"
        assert contents() == original
    with window(1) as wid:
        title(wid, "Session 1")
        grid(light)
        settings(wid, custom)
        x("key", "alt+4")
        preview(dark)
        x("key", "ctrl+s")
        title(wid, "Session 1")
        grid(dark)
        saved = json.loads(config.read_bytes())
        assert saved["appearance"] == "dark"
        assert saved["light_theme"]["accent"] == "#762f9c"
        send("echo shell-$COLOR_TEST")
        wait("shell variable retained", lambda: "shell-preserved" in contents())

    config.write_text('{"appearance":"light","light_theme":{"accent":"#762f9c"}}')
    with window(1) as wid:
        title(wid, "Session 1")
        grid(light)
        settings(wid, custom)
        click(400, 193)
        preview(dark)
        x("key", "ctrl+s")
        title(wid, "Session 1")
        assert json.loads(config.read_bytes())["appearance"] == "dark"


def switch_presets():
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')

    def scheme(name, accent, background):
        wait(
            name,
            lambda: (
                count(accent, (235, 254, 258, 284)) > 110
                and count(background, (230, 348, 560, 425)) > 5000
            ),
        )

    white = (255, 255, 255)
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid)
        x("key", "alt+1", "Home", *(["Down"] * 4), "Return")
        scheme("Ember", (255, 175, 123), (35, 28, 26))
        screen().save(ROOT / "native-ui/target/ember-dark.png")
        click(340, 193)
        scheme("unsaved Ember in Light", (161, 65, 21), white)
        x("key", "alt+1", "Down", "Return")
        scheme("Deep Brown in Light", (133, 83, 46), white)
        x("key", "alt+4")
        scheme("unsaved Deep Brown in Dark", (233, 181, 121), (15, 8, 4))
        screen().save(ROOT / "native-ui/target/deep-brown-dark.png")
        x("key", "alt+4")
        scheme("Deep Brown after round trip", (133, 83, 46), white)
        assert json.loads(config.read_bytes()) == {"language": "en"}
        x("key", "ctrl+s")
        title(wid, "Session 1")

    saved = json.loads(config.read_bytes())
    assert saved["theme"]["background"] == "#0f0804"
    assert saved["light_theme"]["accent"] == "#85532e"
    # Start with a saved light preset but a different dark preset.
    del saved["theme"]
    config.write_text(json.dumps(saved))
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid, (133, 83, 46))
        click(400, 193)
        scheme("saved Deep Brown follows mode", (233, 181, 121), (15, 8, 4))
        x("key", "Escape")
        title(wid, "Session 1")
        assert json.loads(config.read_bytes()) == saved


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
        switch_presets()
    print("Saved and unsaved schemes, custom colors, Cancel and reattach passed.")
