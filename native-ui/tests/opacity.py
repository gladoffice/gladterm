"""Composite a real terminal over a changing X11 window in the private desktop."""

import json
import os
import subprocess as sp
import tkinter as tk
from contextlib import chdir
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import CLI, ROOT, click, count, discard_settings, screen, wait, x
from harness import plugin
from preferences import settings
from workspace import send, title


def exercise(api, backdrop):
    default = classic.BACKGROUND
    orange = (236, 114, 54)
    blue = (66, 212, 240)

    def blur_enabled():
        # The pointer can still hover On. Read the unhovered Off button.
        return count(classic.CONTROL, (652, 559, 698, 592)) > 750

    def check(background, opacity):
        expected = [
            round(a * opacity + b * (1 - opacity)) for a, b in zip(default, background)
        ]

        def painted():
            image = screen()
            actual = image.getpixel((400, 420))
            if (
                all(abs(a - b) <= 2 for a, b in zip(actual, expected))
                and image.getpixel((40, 90)) == classic.RED
            ):
                return image

        image = wait(f"terminal background near {expected}", painted)
        assert image.getpixel((5, 25)) == classic.TOOLBAR  # Toolbar
        assert image.getpixel((80, 90)) == default  # Explicit RGB matching the theme

    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        rgb = ";".join(map(str, default))
        send(rf"printf '\e[41m     \e[48;2;{rgb}m     \e[0m\n'")
        check(orange, 1)
        settings(wid)
        assert not blur_enabled()
        click(735, 578)  # On
        x("mousemove", 346, 565)
        wait("blur selected", blur_enabled)
        for _ in range(6):
            value = screen().crop((828, 565, 875, 592))
            click(800, 578)
            wait(
                "opacity changed",
                lambda value=value: screen().crop((828, 565, 875, 592)) != value,
            )
        x("key", "ctrl+s")
        title(wid, "Session 1")
        check(orange, 0.7)
        backdrop.configure(background="#42d4f0")
        backdrop.update()
        check(blue, 0.7)
        x("windowfocus", "--sync", wid)
        settings(wid)
        wait("blur saved on a desktop without blur support", blur_enabled)
        x("key", "alt+5")
        wait("keyboard disables blur", lambda: not blur_enabled())
        click(904, 578)
        discard_settings(wid)
        title(wid, "Session 1")

    with window(1) as wid:
        title(wid, "Session 1")
        check(blue, 0.7)
        x("windowfocus", "--sync", wid)
        settings(wid)
        wait("Cancel preserved blur on reattach", blur_enabled)
        click(256, 724)  # Reset
        wait("Reset disables blur", lambda: not blur_enabled())
        x("key", "ctrl+s")
        title(wid, "Session 1")
        check(blue, 1)


def panes(backdrop):
    config = Path.home() / ".config/gladterm/settings.json"
    prefs = json.loads(config.read_bytes())
    prefs["background_opacity"] = 70
    theme = {}
    theme.update(
        background="#142838", input="#381028", chat="#102848", status="#382814"
    )
    prefs.update(classic.custom(config, theme, theme["input"]))
    config.write_text(json.dumps(prefs))
    project = Path.home() / "project"
    project.mkdir()
    (project / "test.rs").write_text("fn main() {}\n")

    def check(wid, points):
        for desktop in ["#ec7236", "#42d4f0"]:
            backdrop.configure(background=desktop)
            backdrop.update()
            expected = {}
            for point, key in points.items():
                expected[point] = tuple(
                    round(0.7 * a + 0.3 * b)
                    for a, b in zip(
                        bytes.fromhex(theme[key][1:]), bytes.fromhex(desktop[1:])
                    )
                )

            def painted(expected=expected):
                image = screen()
                return all(
                    abs(a - b) <= 2
                    for point, color in expected.items()
                    for a, b in zip(image.getpixel(point), color)
                )

            wait(f"one background layer at {expected}", painted)
        x("windowfocus", "--sync", wid)

    with chdir(project), window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        check(wid, {(200, 595): "status", (480, 595): "background"})
        click(364, 69)  # Close Sessions.
        title(wid, "Session 1")
        click(480, 400)
        x("key", "ctrl+shift+b")
        wait("Files address", lambda: count((56, 16, 40), (15, 126, 332, 156)) > 4500)
        click(65, 178)
        check(
            wid,
            {
                (200, 595): "background",
                (480, 595): "background",
                (800, 595): "background",
            },
        )
        click(480, 380)
        x("key", "ctrl+shift+g")
        check(wid, {(800, 780): "background"})
    plugin("install", ROOT / "plugins/length.chat.lua")
    with window(cli=[*CLI, "run", "length"]) as wid:
        wait(
            "opaque composer",
            lambda: count(classic.COMPOSER, (25, 760, 890, 830)) > 500,
        )
        check(wid, {(240, 420): "chat"})


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with sp.Popen(["xcompmgr", "-n"]) as compositor, serve() as (_, api):
        try:
            backdrop = tk.Tk()
            backdrop.geometry("1200x960+0+0")
            backdrop.configure(background="#ec7236")
            backdrop.update()
            exercise(api, backdrop)
            panes(backdrop)
        finally:
            compositor.terminate()
    print(
        "Pane blending, explicit colors, blur fallback, Cancel, reattach and Reset passed."
    )
