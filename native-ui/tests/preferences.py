"""Edit a real GPUI theme and inspect the same Bash cells and a new Chat window."""

import json
import os
from pathlib import Path

from crash import serve, shell, window
from editor import clipboard
from flow import CLI, ROOT, click, count, screen, wait, x
from harness import plugin
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible


def exercise(api):
    config = Path.home() / ".config/gladterm/ui.json"
    shell(api)

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def visible_color(rgb):
        return count(rgb, (20, 65, 155, 140)) > 400

    with window(1) as wid:
        title(wid, "Session 1")
        # Indexed red and an explicit RGB of exactly the same colour.
        send(r"printf '\e[41m     \e[48;2;247;125;135m     \e[0m\n'")
        wait("colour blocks", lambda: visible_color((247, 125, 135)))
        original = frame()
        x("key", "ctrl+comma")
        title(wid, "Settings")
        wait("preview", lambda: count((104, 213, 165), (110, 150, 810, 760)) > 300)
        screen().save(ROOT / "native-ui/target/settings.png")
        x("key", "Tab")
        paste("invalid")
        x("key", "Return")

        # Subpixel rendering blends the orange correction hint with the card.
        def correction_hint():
            hint = screen().crop((180, 699, 675, 746))
            return (
                sum(r > 190 and r > g > b for r, g, b in hint.get_flattened_data()) > 20
            )

        wait("reject invalid colour", correction_hint)
        assert not config.exists()
        x("key", "Escape")
        title(wid, "Session 1")
        assert frame()["lines"] == original["lines"]

        x("key", "ctrl+comma")
        title(wid, "Settings")
        wait(
            "settings form", lambda: count((104, 213, 165), (110, 150, 810, 760)) > 300
        )
        x("key", "Tab", "Tab")
        paste("DejaVu Sans")
        x("key", "Return")
        wait("reject proportional font", correction_hint)
        assert not config.exists()
        x("key", "ctrl+a")
        paste("DejaVu Sans Mo")
        click(245, 675)  # Choose the installed monospace family.
        x("key", "ctrl+c")
        wait("font completed", lambda: clipboard() == "DejaVu Sans Mono")
        click(707, 192)  # Orchid
        wait("Orchid preview", lambda: count((23, 20, 32), (100, 160, 810, 760)) > 5000)
        click(180, 460)  # ANSI 1
        paste("#11ca87")
        wait("custom swatch", lambda: count((17, 202, 135), (100, 160, 810, 760)) > 300)
        click(593, 628)  # Font size +1
        click(810, 628)  # Wheel lines +1
        screen().save(ROOT / "native-ui/target/settings-custom.png")
        x("key", "ctrl+s")
        title(wid, "Session 1")
        saved = json.loads(config.read_bytes())
        assert saved["font_size"] == 16 and saved["wheel_lines"] == 4, saved
        assert saved["theme"]["ansi"][1] == "#11ca87"
        assert config.stat().st_mode & 0o077 == 0
        wait(
            "only indexed red is repainted",
            lambda: visible_color((17, 202, 135)) and visible_color((247, 125, 135)),
        )
        wait("resized PTY", lambda: frame()["cols"] == 90)
        assert frame()["lines"][1] == original["lines"][1]
        assert "11ca87" not in visible(frame())
        screen().save(ROOT / "native-ui/target/settings-terminal.png")
        send("echo $((7*9))")
        wait("original shell input restored", lambda: "\n63\n" in visible(frame()))
        x("key", "ctrl+comma")
        title(wid, "Settings")
        click(730, 143)  # Remote hosts
        title(wid, "Hosts")
        x("key", "Escape")
        title(wid, "Session 1")

    plugin("install", ROOT / "plugins/length.chat.lua")
    with window(cli=[*CLI, "run", "length"]) as wid:
        wait("themed Chat", lambda: count((30, 25, 44), (25, 125, 890, 525)) > 10000)
        wait("themed composer", lambda: count((45, 37, 61), (25, 540, 890, 830)) > 500)

        def chat():
            return api.call("poll", id=2, after=0, wait=0)

        def input_height():
            image = screen()
            return sum(
                image.getpixel((850, y)) == (23, 20, 32) for y in range(560, 760)
            )

        x("type", "answer")
        before = chat()
        height = input_height()
        x("key", "ctrl+comma")
        title(wid, "Settings")
        wait(
            "Chat settings", lambda: count((104, 213, 165), (110, 150, 810, 760)) > 300
        )
        for _ in range(4):
            click(700, 629)  # Chat size +4
        x("key", "ctrl+s")
        wait("larger composer", lambda: input_height() >= height + 8)
        assert json.loads(config.read_bytes())["chat_size"] == 20
        assert (chat()["cols"], chat()["rows"]) == (before["cols"], before["rows"])
        x("key", "ctrl+a", "ctrl+c")
        wait("draft survived changing font size", lambda: clipboard() == "answer")
        x("key", "End", "Return")
        wait(
            "Chat send",
            lambda: "6 characters" in visible(api.call("poll", id=2, after=0, wait=0)),
        )
        wait(
            "themed user message",
            lambda: count((62, 50, 83), (30, 120, 900, 520)) > 3000,
        )
        screen().save(ROOT / "native-ui/target/settings-chat.png")
        x("key", "ctrl+comma")
        title(wid, "Settings")
        wait(
            "current settings",
            lambda: count((17, 202, 135), (100, 160, 810, 760)) > 300,
        )
        click(146, 723)
        wait("reset preview", lambda: count((17, 202, 135), (100, 160, 810, 760)) == 0)
        x("key", "Escape")
        wait(
            "cancel restores Chat",
            lambda: count((30, 25, 44), (25, 125, 890, 525)) > 10000,
        )
        assert json.loads(config.read_bytes())["chat_size"] == 20
        x("windowsize", wid, 540, 360)
        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "Tab", "Tab", "ctrl+c")
        wait(
            "font accessible at minimum size", lambda: clipboard() == "DejaVu Sans Mono"
        )
        click(68, 265)
        x("key", "ctrl+s")
        wait(
            "saved defaults", lambda: json.loads(config.read_bytes())["chat_size"] == 16
        )
        assert json.loads(config.read_bytes())["theme"]["ansi"][1] == "#f77d87"


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
    print(
        "Settings preview, error recovery, ANSI and RGB separation, Bash and Chat passed."
    )
