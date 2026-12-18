"""Composite a real terminal over a changing X11 window in the private desktop."""

import os
import subprocess as sp
import tkinter as tk

import classic
from crash import serve, shell, window
from flow import click, screen, wait, x
from preferences import settings
from workspace import send, title


def exercise(api, backdrop):
    default = classic.BACKGROUND
    orange = (236, 114, 54)
    blue = (66, 212, 240)

    def blur_enabled():
        # The pointer can still hover On. Read the unhovered Off button.
        return screen().getpixel((567, 541)) == classic.CONTROL

    def check(background, opacity):
        expected = [
            round(a * opacity + b * (1 - opacity)) for a, b in zip(default, background)
        ]

        def painted():
            image = screen()
            actual = image.getpixel((400, 420))
            if all(
                abs(a - b) <= 2 for a, b in zip(actual, expected)
            ) and image.getpixel((40, 90)) == (205, 49, 49):
                return image

        image = wait(f"terminal background near {expected}", painted)
        assert image.getpixel((5, 25)) == classic.TOOLBAR  # Toolbar
        assert image.getpixel((80, 90)) == default  # Explicit RGB matching the theme

    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        send(r"printf '\e[41m     \e[48;2;0;0;0m     \e[0m\n'")
        check(orange, 1)
        settings(wid)
        assert not blur_enabled()
        click(630, 541)  # On
        x("mousemove", 346, 565)
        wait("blur selected", blur_enabled)
        for _ in range(6):
            value = screen().crop((716, 526, 774, 555))
            click(692, 541)
            wait(
                "opacity changed",
                lambda value=value: screen().crop((716, 526, 774, 555)) != value,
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
        click(797, 541)
        x("key", "Escape")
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
        finally:
            compositor.terminate()
    print(
        "Background blending, explicit colors, blur fallback, Cancel, reattach and Reset passed."
    )
