"""Switch color modes without losing the running shell or either palette."""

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


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
    print("Light and Dark, Cancel, independent palettes and reattach passed.")
