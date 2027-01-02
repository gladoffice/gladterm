"""Open the Tools menu by hovering, clicking and typing, and save pictures."""

import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

import classic
import picture_menu
from editor import clipboard
from flow import (
    ROOT,
    Desktop,
    area,
    capture,
    click,
    count,
    keep_sessions,
    screen,
    terminal_active,
    wait,
    x,
)
from pictures import BLUE, RED, kitty, solid
from PIL import Image, ImageChops
from workspace import send

BUTTON = 332
SHOTS = Path.home() / "Pictures/GladTerm"
# Leave out the service folders, so the bus cannot start the system portal.
BUS = """<busconfig><type>session</type><listen>unix:dir={}</listen>
<policy context="default"><allow send_destination="*" eavesdrop="true"/>
<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"""
ROWS = r"""
for i in range(310):
    print(f"\033[48;2;12;58;83m row {i:03d} \033[m  中文  \033[38;2;255;89;42m┌──┐\033[m   Hello")
print("\033[48;2;81;127;63m done \033[m",flush=True)
input()
"""


def popup(left, top, right, bottom):
    """Whether a menu covers this part of the terminal."""
    area = screen().crop((left, top, right, bottom))
    return sum(n for n, rgb in area.getcolors(100000) if rgb != classic.BACKGROUND) > (
        0.9 * area.width * area.height
    )


def notice_links():
    """The columns of the links in the notice, which grows with the path."""
    # A link in the terminal beside the notice is blue too.
    edge = area(classic.TOOLBAR, (150, 62, 930, 88))[0]
    # Thin letters are not in full color, but nothing else here is blue.
    r, _, b = screen().convert("RGB").crop((edge, 90, 930, 106)).split()
    blue = ImageChops.subtract(b, r).point(lambda v: 255 * (v > 50))
    left, _, right, _ = blue.getbbox()
    return edge + left, edge + right


# Inside the first menu and its submenu, clear of any row's text.
def root_open(button=BUTTON):
    return popup(button, 53, button + 200, 56)


def shots_open():
    return popup(640, 53, 880, 56)


def hover_button():
    x("mousemove", BUTTON, 26)
    wait("Tools preview", root_open)


class Tools(Desktop):
    @classmethod
    def setUpClass(cls):
        keep_sessions()
        super().setUpClass()
        cls.folder = Path.home() / "portal"
        cls.folder.mkdir()
        config = cls.folder / "bus.conf"
        config.write_text(BUS.format(cls.folder))
        bus = sp.Popen(
            ["dbus-daemon", "--nofork", "--print-address", f"--config-file={config}"],
            stdout=sp.PIPE,
            text=True,
        )
        cls.addClassCleanup(bus.stdout.close)
        cls.addClassCleanup(bus.wait, timeout=5)
        cls.addClassCleanup(bus.terminate)
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
        cls.addClassCleanup(os.environ.pop, "DBUS_SESSION_BUS_ADDRESS")
        Image.effect_noise((60, 40), 80).convert("RGB").save(cls.folder / "Shot 1.png")

    def portal(self):
        service = sp.Popen(
            [sys.executable, ROOT / "native-ui/tests/fake_portal.py", self.folder]
        )
        self.addCleanup(service.wait, timeout=5)
        self.addCleanup(service.terminate)
        query = "org.freedesktop.DBus.NameHasOwner"
        wait(
            "fake portal",
            lambda: (
                "true"
                in sp.check_output(
                    [
                        *("dbus-send", "--session", "--print-reply"),
                        *("--dest=org.freedesktop.DBus", "/", query),
                        "string:org.freedesktop.portal.Desktop",
                    ],
                    text=True,
                )
            ),
        )
        self.answer("ok")
        return service

    def answer(self, value):
        (self.folder / "answer").write_text(value)

    def calls(self):
        log = self.folder / "calls"
        return [json.loads(line) for line in log.read_text().splitlines()]

    def added(self, action):
        before = set(SHOTS.glob("*.png"))
        action()
        return wait(
            "new PNG", lambda: next(iter(set(SHOTS.glob("*.png")) - before), None)
        )

    def notice(self):
        return count(classic.TOOLBAR, (420, 62, 930, 112)) > 3000

    def close_notice(self):
        x("mousemove", 908, 77, "click", 1, "mousemove", 1200, 980)
        wait("notice closed", lambda: not self.notice())

    def test_system_dialog_saves_an_area_and_copies_a_color(self):
        service = self.portal()
        self.shell()
        original = self.folder / "Shot 1.png"
        picture = original.read_bytes()
        opened = self.folder / "opened"
        opener = self.folder / "xdg-open"
        opener.write_text(f'#!/bin/sh\nprintf "%s\\n" "$*" > "{opened}"\n')
        opener.chmod(0o755)
        path = f"{self.folder}:{os.environ['PATH']}"
        with patch.dict(os.environ, PATH=path), self.window():
            saved = self.added(lambda: x("key", "ctrl+shift+s"))
            pictures = set(SHOTS.glob("*.png"))
            self.assertRegex(saved.name, r"^GladTerm-\d+\.png$")
            self.assertEqual(saved.read_bytes(), picture)
            wait("only one file is left", lambda: not original.exists())
            self.assertEqual(saved.stat().st_mode & 0o777, 0o600)
            [(method, parent, options)] = self.calls()
            self.assertEqual((method, parent), ("Screenshot", ""))
            self.assertTrue(options["interactive"])
            wait("notice", self.notice)
            capture("tools-notice")
            click(notice_links()[1] - 20, 98)  # Open containing folder
            wait("containing folder", opened.exists)
            self.assertIn(str(SHOTS), opened.read_text())
            self.close_notice()

            self.answer("cancel")
            x("key", "ctrl+shift+s")
            wait("second request", lambda: len(self.calls()) == 2)
            x("sleep", 0.5)
            self.assertFalse(self.notice(), "Canceling is not an error")
            self.answer("refuse")
            x("key", "ctrl+shift+s")
            wait("refused", self.notice)
            capture("tools-refused")
            self.assertEqual(set(SHOTS.glob("*.png")), pictures)

            self.answer("ok")
            x("key", "ctrl+shift+j")
            wait("menu from keyboard", root_open)
            x("key", "Down", "Return")
            wait("color copied", lambda: clipboard() == "#3366cc")
            wait("color notice", self.notice)
            wait("swatch", lambda: count((0x33, 0x66, 0xCC), (600, 62, 930, 110)) > 150)
            capture("tools-color")

            # The portal can stop while its dialog is open, or be missing.
            self.answer("wait")
            x("key", "ctrl+shift+s")
            wait("waiting", lambda: len(self.calls()) == 5)
            service.terminate()
            service.wait(timeout=5)
            wait("stopped", self.notice)
            self.close_notice()
            x("key", "ctrl+shift+s")
            wait("missing portal explained", self.notice)
            capture("tools-missing")
            self.assertEqual(set(SHOTS.glob("*.png")), pictures)
            send("echo $((6*7))")
            wait("typing still reaches Bash", lambda: "\n42\n" in self.raw())

    def test_menu_opens_by_hover_click_and_keyboard(self):
        self.shell()
        with self.window():
            hover_button()
            # A preview leaves the keyboard with the terminal.
            x("key", "Escape")
            wait("Escape closes the preview", lambda: not root_open())
            x("mousemove", 600, 500, "sleep", 0.3)
            hover_button()
            x("type", "echo $((5*5))")
            wait("typing closes the preview", lambda: not root_open())
            x("key", "Return")
            wait("typing reached Bash", lambda: "\n25\n" in self.raw())

            x("mousemove", 600, 500, "sleep", 0.3)
            hover_button()
            x("mousemove", 400, 65)
            wait("submenu", shots_open)
            capture("tools-hover")
            # Cross the rows below on the way to the last entry of the submenu.
            for step in range(12):
                x("mousemove", 470 + step * 11, 68 + step * 6, "sleep", 0.06)
            self.assertTrue(shots_open(), "A diagonal move closed the submenu")
            x("mousemove", 400, 97, "sleep", 0.6)
            self.assertFalse(shots_open(), "Resting on another row keeps it open")
            x("mousemove", 600, 500)
            wait("leaving closes it", lambda: not root_open())

            click(BUTTON, 26)
            wait("clicked open", root_open)
            x("sleep", 0.6)
            self.assertTrue(root_open(), "A clicked menu stays open")
            x("key", "Down", "Right")
            wait("submenu from keyboard", shots_open)
            x("key", "Escape")
            wait("one level closed", lambda: not shots_open())
            self.assertTrue(root_open())
            x("key", "Escape")
            wait("menu closed", lambda: not root_open())
            send("echo $((6*7))")
            wait("focus returned", lambda: "\n42\n" in self.raw())

            # A second click closes the menu and does not hover it open again.
            x("mousemove", BUTTON, 26, "click", 1)
            wait("clicked open", root_open)
            x("click", 1, "sleep", 0.6)
            self.assertFalse(root_open())

    def test_all_scrollback_of_a_background_terminal(self):
        self.start("python3", "-c", ROWS)
        wait("output", lambda: "done" in self.raw())
        colored = self.sid
        with self.window() as app:
            wid = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("mousemove", 230, 160, "click", 4)
            wait("scroll up", lambda: self.frame()["offset"] > 0)
            frame = self.frame()

            def choose(*keys, button=BUTTON):
                # Screenshot, All scrollback, then a view.
                x("key", "ctrl+shift+j")
                wait("menu", lambda: root_open(button))
                x("key", "Right", "Down", "Right", *keys)
                capture("tools-views")
                x("key", "Return")

            visible = self.added(choose)
            self.assertEqual(self.frame()["offset"], frame["offset"])
            self.assertEqual(self.frame()["seq"], frame["seq"])
            with Image.open(visible) as full:
                h = full.height // (frame["history"] + frame["rows"])
                self.assertEqual(full.height % h, 0)
                self.assertEqual(full.getpixel((1, 1)), (12, 58, 83))
                self.assertEqual(full.getpixel((1, full.height - 2 * h)), (81, 127, 63))
                row = full.crop((0, 0, full.width, h)).getcolors(65536)
                self.assertIn((255, 89, 42), [c for _, c in row])
                self.assertGreater(len(row), 12)
            x("key", "ctrl+shift+t")
            wait(
                "second tab",
                lambda: x("getwindowname", wid) == f"GladTerm · Session {colored + 1}",
            )
            self.addCleanup(self.api.call, "close", id=colored + 1)
            name = x("getwindowname", wid)
            frame = self.frame()
            x("sleep", 0.5)
            background = self.added(lambda: choose("Down", button=BUTTON + 153))
            self.assertEqual(x("getwindowname", wid), name, "The tab changed")
            self.assertEqual(self.frame()["seq"], frame["seq"])
            self.assertEqual(background.read_bytes(), visible.read_bytes())
            self.assertTrue(terminal_active())

    def test_open_shows_the_picture_without_moving_files(self):
        self.shell()
        with self.window():
            x("key", "ctrl+shift+b")
            files = (4, 120, 215, 830)
            wait("Files", lambda: count(classic.PANEL, (4, 56, 240, 80)) > 500)
            x("sleep", 0.8)
            click(600, 500)
            x("key", "ctrl+shift+j", "Right", "Down", "Right")
            saved = self.added(lambda: x("key", "Return"))
            x("sleep", 0.6)
            before = screen().crop(files)
            capture("tools-open-before")
            click(notice_links()[0] + 10, 98)  # Open
            wait("picture in Editor", lambda: popup(600, 56, 640, 60))
            x("sleep", 1)
            capture("tools-open-after")
            self.assertTrue(saved.exists())
            # Text can shift by a shade when it is drawn again.
            change = ImageChops.difference(before, screen().crop(files)).getextrema()
            self.assertLess(max(high for _, high in change), 8, "Files changed")

    def test_submenus_fit_a_narrow_window(self):
        self.shell()
        with self.window() as app:
            wid = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("windowsize", "--sync", wid, 640, 480, "sleep", 0.5)
            x("key", "ctrl+shift+j", "Right", "Down", "Right", "sleep", 0.3)
            capture("tools-narrow")
            picture = self.added(lambda: x("key", "Return"))
            self.assertTrue(picture.exists())

    def test_a_picture_of_the_terminal_is_saved_like_a_screenshot(self):
        self.portal()
        self.addCleanup((self.folder / "calls").unlink)
        target = self.folder / "mine.png"
        target.write_text("old")
        # An animation gives the frame that is shown.
        text = (
            "\x1b[?25l"
            + kitty("a=T,i=1,c=4,r=2,C=1", [[RED] * 36] * 38)
            + kitty("a=f,i=1,z=250", [[BLUE] * 36] * 38)
            + "\x1b_Ga=a,i=1,s=1,c=2\x1b\\"
        )
        shown = Path.home() / "animation"
        shown.write_text(text)
        self.start("sh", "-c", 'stty raw -echo; cat "$HOME/animation"; exec cat')
        with self.window():
            wait("second frame", lambda: solid(BLUE, 0, 0, 4, 2))
            picture_menu.choose(picture_menu.menu(1, 1, 7), picture_menu.SAVE)
            wait("saved", lambda: target.read_bytes()[:4] == b"\x89PNG")
            wait("notice", self.notice)
            capture("picture-menu-saved")
            method, _, options = self.calls()[-1]
            self.assertEqual(method, "SaveFile")
            name = options["current_name"]
            self.assertRegex(name, r"^terminal-picture-[-\d]+\.png$")
            with Image.open(target) as image:
                self.assertEqual(image.size, (36, 38))
                self.assertEqual(image.convert("RGB").getcolors(), [(1368, BLUE)])
            # The links are the same as after a screenshot.
            self.assertGreater(len(range(*notice_links())), 250)


if __name__ == "__main__":
    unittest.main()
