"""Join a scrolling window from a private screen cast into one tall picture."""

import json
import os
import random
import shutil
import subprocess as sp
import sys
import unittest
from contextlib import suppress
from pathlib import Path
from time import sleep

from flow import ROOT, Desktop, keep_sessions, search_window, visible_windows, wait, x
from PIL import Image, ImageDraw, ImageGrab
from tools import root_open

SHOTS = Path.home() / "Pictures/GladTerm"
FOLDER = Path.home() / "cast"
TOOLS = ("gst-launch-1.0", "gst-inspect-1.0", "pipewire", "pw-dump", "pw-link")
# Leave out the service folders, so the bus cannot start the system portal.
BUS = """<busconfig><type>session</type><listen>unix:dir={}</listen>
<policy context="default"><allow send_destination="*" eavesdrop="true"/>
<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"""
# Shares the picture screen.png, which the test replaces.
PRODUCER = (
    "gst-launch-1.0 -q multifilesrc location=screen.png loop=true"
    " caps=image/png,framerate=20/1 ! pngdec ! videoconvert ! video/x-raw,format=BGRx"
    " ! pipewiresink mode=provide stream-properties=p,node.name=shared"
)
# The picture starts below the title bar and a margin.
LEFT, TOP = 16, 68
WIDTH, HEIGHT, HEAD, FOOT = 800, 600, 40, 24


def tall_page():
    random.seed(3)
    page = Image.new("RGB", (WIDTH, 2600), "#fbfaf7")
    draw = ImageDraw.Draw(page)
    for y in range(4, 2600, 18):
        words = random.choices(["fn", "let", "scroll", "", "0x7f", "return"], k=9)
        draw.text((12, y), " ".join(words[: random.randrange(10)]), "#23303c")
        draw.text((700, y), str(y), "#a04010")
    return page


def show(page, top):
    """Share a window with fixed bars inside the margins that GNOME adds."""
    window = Image.new("RGB", (WIDTH, HEIGHT), "#305080")
    draw = ImageDraw.Draw(window)
    draw.text((12, 14), "A fixed toolbar", "white")
    body = HEIGHT - HEAD - FOOT
    window.paste(page.crop((0, top, WIDTH, top + body)), (0, HEAD))
    draw.text((12, HEIGHT - 18), f"Row {top}", "white")
    screen = Image.new("RGB", (1280, 800))
    screen.paste(window, (14, 12))
    screen.save(FOLDER / "next.png", compress_level=1)
    (FOLDER / "next.png").rename(FOLDER / "screen.png")


def service(cleanup, *argv, **options):
    process = sp.Popen(argv, **options)
    cleanup(process.wait, timeout=5)
    cleanup(process.kill)
    return process


@unittest.skipUnless(all(map(shutil.which, TOOLS)), "needs GStreamer and PipeWire")
class ScrollSelect(Desktop):
    @classmethod
    def setUpClass(cls):
        keep_sessions()
        super().setUpClass()
        FOLDER.mkdir()
        cls.page = tall_page()
        show(cls.page, 0)
        config = FOLDER / "bus.conf"
        config.write_text(BUS.format(FOLDER))
        bus = service(
            cls.addClassCleanup,
            "dbus-daemon",
            "--nofork",
            "--print-address",
            f"--config-file={config}",
            stdout=sp.PIPE,
            text=True,
        )
        os.environ["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
        cls.addClassCleanup(os.environ.pop, "DBUS_SESSION_BUS_ADDRESS")
        # This test has a PipeWire of its own, run.sh turns off the usual one.
        os.environ.pop("PIPEWIRE_REMOTE", None)
        # PipeWire otherwise asks the system and the portal for realtime scheduling.
        silent = "unix:path=/nonexistent"
        os.environ["DBUS_SYSTEM_BUS_ADDRESS"] = silent
        cls.addClassCleanup(os.environ.pop, "DBUS_SYSTEM_BUS_ADDRESS")
        env = os.environ | {"DBUS_SESSION_BUS_ADDRESS": silent}
        service(cls.addClassCleanup, "pipewire", env=env, stderr=sp.DEVNULL)
        wait("PipeWire", (Path.home() / "pipewire-0").exists)
        # The first run in a new home directory indexes every plugin.
        sp.run(["gst-inspect-1.0", "--exists", "pngenc"], check=True, timeout=120)
        cls.env = env

    @staticmethod
    def send(target, method, *args):
        command = ["dbus-send", "--session", "--print-reply", f"--dest={target}"]
        path = (
            "/"
            if target == "org.freedesktop.DBus"
            else "/org/freedesktop/portal/desktop"
        )
        return sp.check_output(
            [*command, path, method, *args], text=True, stderr=sp.DEVNULL
        )

    @staticmethod
    def answer(value):
        (FOLDER / "answer").write_text(value)

    def setUp(self):
        self.answer("ok")

    def share(self):
        """Offer a new stream. The producer cannot serve a second reader."""
        (FOLDER / "calls").write_text("")
        show(self.page, 0)
        service(self.addCleanup, *PRODUCER.split(), cwd=FOLDER, env=self.env)
        fake = ROOT / "native-ui/tests/fake_screencast.py"
        portal = service(self.addCleanup, sys.executable, fake, FOLDER)
        query = "org.freedesktop.DBus.GetConnectionUnixProcessID"
        name = "string:org.freedesktop.portal.Desktop"

        def ready():
            with suppress(sp.CalledProcessError):
                return f"uint32 {portal.pid}\n" in self.send(
                    "org.freedesktop.DBus", query, name
                )

        wait("fake portal", ready, timeout=30)

    def calls(self):
        return [
            json.loads(line) for line in (FOLDER / "calls").read_text().splitlines()
        ]

    def closed(self):
        return any(method == "Close" for method, _ in self.calls())

    def toggle(self):
        x("windowfocus", "--sync", self.main, "key", "ctrl+shift+p", "sleep", 0.4)
        x("type", "screenshot.scroll")
        x("sleep", 0.3, "key", "Return")
        wait("command chosen", lambda: not search_window(self.main))

    def choose(self):
        """Start and return the window that asks for the area."""
        self.share()
        self.main = x("getwindowfocus")
        self.toggle()
        child = wait(
            "area window",
            lambda: next(
                (v for v in visible_windows(self.main) if v != self.main), None
            ),
            timeout=30,
        )
        x(
            "windowmove",
            child,
            0,
            0,
            "windowraise",
            child,
            "windowfocus",
            "--sync",
            child,
        )
        x("sleep", 0.3)
        return child

    def picture(self, name):
        if os.getenv("GLADTERM_CAPTURE"):
            sleep(0.2)
            image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
            image.save(ROOT / f"native-ui/target/native-{name}.png")

    def scroll(self, tops):
        for top in tops:
            show(self.page, top)
            sleep(0.25)

    def saved(self):
        found = wait("PNG", lambda: next(iter(SHOTS.glob("*.png")), None))
        self.addCleanup(found.unlink)
        with Image.open(found) as image:
            return image.convert("RGB")

    def test_marked_area_becomes_one_picture(self):
        self.shell()
        with self.window():
            child = self.choose()
            self.picture("scroll-select")
            # Leave out the toolbar and keep the changing status line.
            x("mousemove", LEFT, TOP + HEAD, "mousedown", 1)
            x("mousemove", 400, 300, "mousemove", LEFT + WIDTH + 9, TOP + HEIGHT + 9)
            x("mouseup", 1, "sleep", 0.2)
            self.picture("scroll-select-area")
            x("key", "Return")
            wait("area window closed", lambda: child not in visible_windows(self.main))
            x("sleep", 0.3)
            self.picture("scroll-select-running")
            self.scroll([0, 60, 170, 300, 240, 130, 260, 420, 560, 700, 845])
            # The Stop button stands in for the Tools button.
            x("windowfocus", "--sync", self.main, "mousemove", 332, 26, "click", 1)
            image = self.saved()
            wait("sharing ended", self.closed)
            x("sleep", 0.5)
            self.picture("scroll-select-saved")
            self.assertFalse(root_open(), "The Tools menu covers the notice")
        body = HEIGHT - HEAD - FOOT
        self.assertEqual(image.size, (WIDTH, 845 + body + FOOT))
        expected = self.page.crop((0, 0, WIDTH, 845 + body))
        self.assertEqual(
            image.crop((0, 0, *expected.size)).tobytes(), expected.tobytes()
        )
        options = dict(self.calls())
        self.assertEqual(options["SelectSources"]["types"], 3)
        self.assertEqual(options["SelectSources"]["cursor_mode"], 1)
        # Nothing may be remembered for the next time.
        self.assertFalse(
            {"persist_mode", "restore_token"} & set(options["SelectSources"])
        )

    def canceled(self, child):
        wait("area window closed", lambda: child not in visible_windows(self.main))
        wait("sharing ended", self.closed)
        self.assertFalse(list(SHOTS.glob("*.png")))

    def test_escape_ends_the_sharing_without_a_picture(self):
        self.shell()
        with self.window():
            child = self.choose()
            x("key", "Escape")
            self.canceled(child)

    def test_stopping_before_an_area_is_chosen_cancels(self):
        self.shell()
        with self.window():
            child = self.choose()
            self.toggle()
            self.canceled(child)

    def test_ending_the_sharing_before_an_area_is_chosen_closes_the_window(self):
        self.shell()
        with self.window():
            child = self.choose()
            self.send("org.freedesktop.portal.Desktop", "test.Desktop.EndSharing")
            wait("area window closed", lambda: child not in visible_windows(self.main))
            self.assertFalse(list(SHOTS.glob("*.png")))

    def test_canceling_the_system_dialog_leaves_nothing_open(self):
        self.answer("cancel")
        self.shell()
        with self.window():
            self.share()
            self.main = x("getwindowfocus")
            self.toggle()
            self.canceled(None)
            self.assertEqual(visible_windows(self.main), [self.main])

    def test_ending_the_sharing_from_the_desktop_saves_the_picture(self):
        self.shell()
        with self.window():
            self.choose()
            # Without a marked area Enter takes the whole window.
            x("key", "Return")
            x("windowfocus", "--sync", self.main)
            self.scroll([0, 80, 190, 300])
            self.send("org.freedesktop.portal.Desktop", "test.Desktop.EndSharing")
            image = self.saved()
            self.assertEqual(image.size, (WIDTH, 300 + HEIGHT))
            body = 300 + HEIGHT - HEAD - FOOT
            self.assertEqual(
                image.crop((0, HEAD, WIDTH, HEAD + body)).tobytes(),
                self.page.crop((0, 0, WIDTH, body)).tobytes(),
            )


if __name__ == "__main__":
    unittest.main()
