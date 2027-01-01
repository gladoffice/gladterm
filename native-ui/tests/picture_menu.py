"""Right-click a picture in the terminal and use it in every offered way."""

import base64
import io
import os
import shutil
import subprocess as sp
import unittest
from pathlib import Path
from time import sleep
from unittest.mock import patch

from flow import Desktop, at_rest, capture, click, screen, wait, x
from grid import clipboard
from pictures import (
    CELL,
    LEFT,
    LINE,
    PLACE,
    RED,
    ROWS,
    TOP,
    cells,
    kitty,
    sixel,
    solid,
)
from PIL import Image

FILES = Path.home() / ".cache/gladterm/terminal-pictures"
OPEN, DEFAULT, IMAGE, PATH, SAVE = range(5)


def gradient():
    """Every pixel is different, and the lower half is transparent."""
    image = Image.new("RGBA", (120, 90))
    image.putdata(
        [(c * 2, r * 2, 200, 255 if r < 45 else 90) for r in range(90) for c in range(120)]
    )
    return image


def iterm(image, size):
    png = io.BytesIO()
    image.save(png, "PNG")
    data = base64.b64encode(png.getvalue()).decode()
    return f"\x1b]1337;File=inline=1;{size};preserveAspectRatio=0:{data}\x07"


def menu(col, row, rows, *keys, inside=3):
    """Open the menu in this cell and return where it is."""
    left, top = LEFT + col * CELL + inside, TOP + row * LINE + 5
    down = [part for key in keys for part in ("keydown", key)]
    up = [part for key in keys for part in ("keyup", key)]
    x("mousemove", left, top, *down, "click", 3, *up)
    height = 10 + 32 * rows + (9 if rows > 2 else 0)

    def drawn():
        image = screen()
        first, last, below = (
            image.getpixel((left + 100, top + y)) for y in (3, height - 3, height + 6)
        )
        return first == last != below

    wait(f"menu with {rows} rows", drawn)
    return left, top


def choose(at, row):
    click(at[0] + 60, at[1] + 21 + 32 * row)


class PictureMenu(Desktop):
    engine = "libghostty"

    @classmethod
    def setUpClass(cls):
        with patch.dict(os.environ, GLADTERM_ENGINE=cls.engine):
            super().setUpClass()

    def begin(self, text):
        fd = self.output_trigger()
        self.start("sh", "-c", 'stty raw -echo; exec cat "$HOME/trigger"')
        os.write(fd, b"\x1b[?25l" + text.encode())
        return lambda text: os.write(fd, text.encode())

    def copied_path(self, old):
        wait("path in the clipboard", lambda: clipboard() not in (b"", old))
        path = Path(clipboard().decode())
        self.assertEqual(path.parent, FILES)
        self.assertRegex(path.name, r"^terminal-picture-[-\d]+-[\da-f]{16}\.png$")
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(path.parent.stat().st_mode & 0o777, 0o700)
        return path

    def test_every_entry_uses_the_picture_that_was_clicked(self):
        red = kitty("a=T,i=1,c=4,r=2,C=1", [[RED] * 7] * 5)
        original = gradient()
        shutil.rmtree(FILES, ignore_errors=True)
        before = clipboard()
        # The program takes the mouse, as Claude Code does. The pictures are below
        # the place of a notice.
        send = self.begin(
            f"\x1b[?1000h\x1b[?1006h\x1b[7;3H{red}\x1b[7;20H"
            + iterm(original, "width=6;height=3")
        )
        tools = Path.home() / "tools"
        tools.mkdir(exist_ok=True)
        gio = tools / "gio"
        gio.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/opened"\n')
        gio.chmod(0o755)
        opened = Path.home() / "opened"
        opened.unlink(missing_ok=True)
        path = f"{tools}:{os.environ['PATH']}"
        with patch.dict(os.environ, PATH=path), self.window():
            wait("Kitty picture", lambda: solid(RED, 2, 6, 4, 2))
            wait("iTerm2 picture", lambda: cells(20, 6).getpixel((4, 4))[2] > 150)

            # Without Shift, the click belongs to the program.
            # A busy computer can still be painting the new window.
            last = None

            def settled():
                nonlocal last
                before, last = last, screen().tobytes()
                return before == last

            wait("a quiet window", settled)
            still = screen()
            x("mousemove", LEFT + 3 * CELL, TOP + 6 * LINE + 5, "click", 3)
            sleep(0.5)
            self.assertEqual(screen().tobytes(), still.tobytes())

            at = menu(21, 7, 7, "shift")
            capture(f"picture-menu-{self.engine}")
            self.assertFalse(FILES.exists(), "Nothing is written before the choice")
            choose(at, PATH)
            first = self.copied_path(before)
            with Image.open(first) as image:
                self.assertEqual((image.mode, image.size), ("RGBA", original.size))
                self.assertEqual(image.tobytes(), original.tobytes())

            # The picture goes while its menu is open.
            at = menu(3, 6, 7, "shift")
            send("\x1b_Ga=d,d=I,i=1,q=2\x1b\\")
            wait("picture gone", lambda: not solid(RED, 2, 6))
            choose(at, PATH)
            second = self.copied_path(bytes(first))
            with Image.open(second) as image:
                self.assertEqual(image.size, (7, 5))
                self.assertEqual(image.convert("RGB").getcolors(), [(35, RED)])

            # The same picture stays one file, also with the keyboard.
            x("mousemove", 1200, 980)
            at = menu(21, 7, 7, "shift")
            x("key", "Down", "Down", "Down", "Down", "Return")
            self.assertEqual(self.copied_path(bytes(second)), first)
            self.assertEqual(set(FILES.iterdir()), {first, second})

            choose(menu(21, 7, 7, "shift"), IMAGE)
            png = ["xclip", "-selection", "clipboard", "-t", "image/png", "-o"]

            def image():
                done = sp.run(png, capture_output=True, timeout=4, check=False)
                return done.stdout

            wait("PNG in the clipboard", lambda: image() == first.read_bytes())

            choose(menu(21, 7, 7, "shift"), DEFAULT)
            wait("default app request", opened.exists)
            self.assertEqual(opened.read_text().splitlines(), ["open", str(first)])

            # Text covers a part of the SIXEL picture, and the cells of the other one
            # show only its first half.
            half = kitty("a=T,U=1,i=42,c=4,r=1", [[RED] * 18 + [(0, 255, 0)] * 18] * 19)
            send(f"\x1b[21;3H{sixel(36, 19)}\x1b[22;3H  \x1b[21;20H{half}")
            send(f"\x1b[21;20H\x1b[38;5;42m{PLACE}{ROWS[0]}{PLACE}\x1b[39m")
            wait("half a picture", lambda: solid(RED, 19, 20, 2))
            wait("SIXEL picture", lambda: solid(RED, 4, 21, 2, 5))
            for col, size in [(3, (36, 114)), (19, (36, 19))]:
                before = clipboard()
                choose(menu(col, 20, 7, "shift"), PATH)
                with Image.open(self.copied_path(before)) as image:
                    self.assertEqual(image.size, size)

            # A picture can cover a part of its cell, and only that part counts.
            send("\x1b[7;31H" + kitty("a=T,i=2,C=1", [[RED] * 2] * 19))
            wait("narrow picture", lambda: cells(30, 6).getpixel((0, 9)) == RED)
            before = clipboard()
            choose(menu(30, 6, 7, "shift", inside=0), PATH)
            with Image.open(self.copied_path(before)) as image:
                self.assertEqual(image.size, (2, 19))
            x("mousemove", 1200, 980)
            menu(30, 6, 2, "shift", inside=5)
            x("key", "Escape")
            at_rest()

            # A cell without a picture has the usual menu.
            x("mousemove", 1200, 980)
            menu(3, 6, 2, "shift")
            x("key", "Escape")
            at_rest()

            choose(menu(21, 7, 7, "shift"), OPEN)
            # Its upper left corner in the pane on the left.
            wait("picture in Editor", lambda: screen().getpixel((20, 330))[2] > 180)
            capture(f"picture-menu-editor-{self.engine}")


class PictureMenuAlacritty(PictureMenu):
    engine = "alacritty"


if __name__ == "__main__":
    unittest.main()
