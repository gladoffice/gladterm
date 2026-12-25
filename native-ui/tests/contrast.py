"""Programs in a light window learn its colors, and their gray text is readable."""

import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path

import classic
from flow import Desktop, drag, return_to_main, screen, settings_window, wait, x

SETTINGS = Path.home() / ".config/gladterm/settings.json"
LIGHT = classic.LIGHT["background"]
GRAY = (168, 168, 168)
# It asks at once, and writes every report to its first argument.
ASK = r"""
import os, sys, tty
tty.setraw(0)
os.write(1, b"\x1b[?2031h\x1b]11;?\x07")
with open(sys.argv[1], "wb", buffering=0) as log:
    while data := os.read(0, 4096):
        log.write(data)
"""


def reported(rgb):
    return "\x1b]11;rgb:{0:02x}{0:02x}/{1:02x}{1:02x}/{2:02x}{2:02x}\x07".format(
        *rgb
    ).encode()


@unittest.skipUnless(os.environ.get("GLADTERM_ENGINE") == "alacritty", "default engine")
class Contrast(Desktop):
    def settings(self, **values):
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        chosen = {
            "language": "en",
            "close_tab": "keep",
            "close_window": "keep",
            "appearance": "light",
            "use_scheme_background": True,
        }
        SETTINGS.write_text(json.dumps(chosen | values))

    def test_gray_text_is_readable_and_copied_unchanged(self):
        self.start(
            "sh",
            "-ec",
            r"""printf '\033[?25l\033[38;2;168;168;168m\033[4mHHHH\033[24m\r\n████\033[m'
            exec cat >/dev/null""",
        )

        def darkest():
            """The underline of the text has the exact color."""
            colors = screen().crop((20, 62, 52, 80)).getcolors(1000)
            return min((rgb for _, rgb in colors), key=sum)

        def block():
            return screen().crop((22, 82, 50, 96)).getcolors(1000)

        self.settings()
        with self.window():
            wait("light window", lambda: screen().getpixel((400, 400)) == LIGHT)
            wait("readable gray", lambda: 100 < max(darkest()) < 125)
            self.assertEqual(block(), [(28 * 14, GRAY)])
            drag(21, 71, 51, 71)
            x("key", "ctrl+shift+c")
            paste = ["xclip", "-selection", "clipboard", "-o"]
            wait(
                "original text",
                lambda: (
                    sp.run(paste, check=False, capture_output=True).stdout == b"HHHH"
                ),
            )
            self.assertIn("#a8a8a8", [run[2] for run in self.frame()["lines"][0]])
        self.settings(minimum_contrast="off")
        with self.window():
            wait("light window", lambda: screen().getpixel((400, 400)) == LIGHT)
            # Blending can round a channel up.
            wait("original gray", lambda: 0 <= sum(darkest()) - sum(GRAY) <= 3)
            self.assertEqual(block(), [(28 * 14, GRAY)])

    def test_programs_learn_the_colors_at_the_start_and_when_they_change(self):
        self.settings()
        log = Path.home() / "reports"
        self.start("cat")
        with self.window():
            wait("light window", lambda: screen().getpixel((400, 400)) == LIGHT)
            # The service itself starts this one, before any window shows it.
            self.start(sys.executable, "-c", ASK, str(log))
            wait("answer", lambda: log.exists() and log.read_bytes())
            self.assertEqual(log.read_bytes(), reported(LIGHT))
        with self.window():
            for mode, report in (("dark", b"1"), ("light", b"2")):
                before = log.read_bytes()
                x("key", "ctrl+comma")
                settings_window(self.wid, "GladTerm · Settings")
                # Color mode on the Appearance page.
                x("key", "ctrl+1", "alt+4", "ctrl+s")
                return_to_main(self.wid)
                expected = before + b"\x1b[?997;" + report + b"n"
                wait(mode, lambda expected=expected: log.read_bytes() == expected)


if __name__ == "__main__":
    unittest.main()
