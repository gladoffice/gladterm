"""Check actual glyphs while scrolling, editing a moving row and resizing."""

import sys
import unittest
from pathlib import Path

from crash import window
from flow import Desktop, screen, terminal_active, wait, x

PROBE = r"""
import os, termios, tty
tty.setraw(0)
os.write(1, b'press any key')
os.read(0, 1)
height, _ = termios.tcgetwinsize(0)
rows = [f"\x1b[48;2;{i+20};70;104m{i:03d} 你好 e\u0301 4!=9 -> \x1b[m" for i in range(height)]
os.write(1, ("\x1b[?25l\x1b[H\x1b[2J\x1b[3J" + "\r\n".join(rows)).encode())
os.read(0, 1)
os.write(1, b'\r\nnext\x1b[3;1H\x1b[2Kchanged')
os.read(0, 1)
os.write(1, (
    '\x1b[3;1H\x1b[2K\x1b[48;2;25;140;91mupdated\x1b[m'
    '\x1b[5;1H\x1b[38;2;232;61;71m███\x1b[6;1H───\x1b[m'
).encode())
os.read(0, 1)
os.write(1, b'\x1b[3;4H\x1b[2 q\x1b[?25h')
os.read(0, 1)
os.write(1, b'\x1b[?25l')
os.read(0, 1)
"""


class GridReuse(Desktop):
    def test_scrolling_moves_styled_text_and_resize_preserves_the_edit(self):
        profile = Path.home() / ".config/gladterm"
        profile.mkdir(parents=True, exist_ok=True)
        (profile / "settings.json").write_text('{"font_size":16,"font_ligatures":true}')
        self.start(sys.executable, "-c", PROBE)
        wait("probe", lambda: "press any key" in self.raw())
        with window(self.sid) as wid:
            wait("ready", terminal_active)
            x("key", "n")
            wait("first row", lambda: screen().getpixel((21, 65)) == (20, 70, 104))
            initial = screen()

            def row(number, image):
                top = 64 + 20 * number
                return image.crop((20, top, 210, top + 20)).tobytes()

            x("key", "m")
            wait("second row moved up", lambda: row(0, screen()) == row(1, initial))
            moved = screen()
            self.assertEqual(row(1, moved), row(2, initial))
            self.assertNotEqual(row(2, moved), row(3, initial))
            self.assertEqual(row(3, moved), row(4, initial))
            x("key", "shift+Home")
            wait("first row restored", lambda: row(0, screen()) == row(0, initial))
            x("key", "shift+End")
            wait("return to live output", lambda: row(0, screen()) == row(1, initial))
            x("windowsize", wid, 720, 866)
            wait("narrow viewport", lambda: self.frame()["cols"] == 68)
            x("key", "r")
            wait(
                "edit after resize",
                lambda: screen().getpixel((21, 105)) == (25, 140, 91),
            )
            resized = screen()
            self.assertEqual(row(3, resized), row(4, initial))
            red = (232, 61, 71)
            self.assertEqual(resized.crop((20, 144, 50, 164)).getcolors(), [(600, red)])
            self.assertTrue(
                any(
                    resized.crop((20, y, 50, y + 1)).getcolors() == [(30, red)]
                    for y in range(164, 184)
                ),
                "The horizontal border should meet both cell edges",
            )
            x("key", "c")
            wait("block cursor", lambda: screen().getpixel((51, 105)) != (25, 140, 91))
            caret = screen()
            self.assertGreater(len(caret.crop((50, 104, 60, 124)).getcolors()), 1)
            for bounds in [(20, 104, 50, 124), (60, 104, 90, 124)]:
                self.assertEqual(caret.crop(bounds), resized.crop(bounds))
            x("key", "h")
            wait("cursor hidden", lambda: row(2, screen()) == row(2, resized))


if __name__ == "__main__":
    unittest.main()
