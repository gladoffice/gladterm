"""Check SIXEL, Kitty placeholders and animations by the pixels in the window."""

import base64
import os
import shutil
import unittest
from pathlib import Path
from time import monotonic, sleep

from flow import Desktop, click, drag, screen, wait, x
from grid import clipboard
from PIL import ImageChops

LEFT, TOP, CELL, LINE = 20, 64, 8, 18
RED, GREEN, BLUE = (255, 0, 0), (0, 255, 0), (0, 0, 255)
PLACE = "\U0010eeee"
ROWS = "\u0305\u030d\u030e"


def cells(col, row, cols=1, rows=1):
    """The pixels of these cells."""
    left, top = LEFT + col * CELL, TOP + row * LINE
    return screen().crop((left, top, left + cols * CELL, top + rows * LINE))


def solid(color, col, row, cols=1, rows=1):
    image = cells(col, row, cols, rows)
    return image.getcolors(4096) == [(image.width * image.height, color)]


def empty(col, row, cols=1, rows=1):
    colors = cells(col, row, cols, rows).getcolors(4096)
    return len(colors) == 1 and max(colors[0][1]) < 60


def sixel(width, bands, color="100;0;0"):
    rows = "-".join([f"!{width}~"] * bands)
    return f'\x1bPq"1;1;{width};{bands * 6}#1;2;{color}{rows}\x1b\\'


def kitty(keys, pixels):
    """RGB pixels, given as rows of colors."""
    data = base64.b64encode(bytes(v for row in pixels for c in row for v in c)).decode()
    size = f"f=24,s={len(pixels[0])},v={len(pixels)}"
    return f"\x1b_G{keys},q=2,{size};{data}\x1b\\"


class Pictures(Desktop):
    def begin(self):
        fd = self.output_trigger()
        self.start("sh", "-c", 'stty raw -echo; exec cat "$HOME/trigger"')

        def send(text):
            data = text.encode()
            while data:
                try:
                    data = data[os.write(fd, data) :]
                except BlockingIOError:
                    sleep(0.01)

        # The cursor would cover the measured pixels.
        send("\x1b[?25l")
        return send

    def test_sixel_scrolls_with_text_and_survives_a_closed_window(self):
        send = self.begin()
        # 36 by 114 pixels cover four columns and six rows exactly.
        send("\r\nab" + sixel(36, 19) + "\r\n")
        with self.window():
            wait("red picture", lambda: solid(RED, 2, 1, 4, 6))
            self.assertTrue(empty(6, 1, 4, 6))
            self.assertTrue(empty(2, 7, 4, 1))
            # Later text and erased cells replace what they cover.
            send("\x1b[3;4H \x1b[4;3H\x1b[K\x1b[H")
            wait("hole", lambda: empty(3, 2) and empty(2, 3, 4))
            self.assertTrue(solid(RED, 2, 2) and solid(RED, 4, 2, 2))
            self.assertTrue(solid(RED, 2, 4, 4, 3))
            # Rows without text are empty in the clipboard.
            drag(LEFT + 1, TOP + LINE + 5, LEFT + 7 * CELL, TOP + 5 * LINE - 4)
            x("key", "ctrl+shift+c")
            wait("copied", lambda: clipboard().strip() == b"ab")
            self.assertEqual(clipboard().rstrip(b"\n"), b"ab")
            click(LEFT + 60 * CELL, TOP + 20 * LINE)
        with self.window():
            wait("picture after reopening", lambda: solid(RED, 2, 4, 4, 3))
            rows = self.frame()["rows"]
            send(f"\x1b[{rows}H\r\n\r\n")
            wait("scrolled", lambda: solid(RED, 2, 2, 4, 3) and empty(2, 5, 4))
            send("\x1b[2J")
            wait("cleared", lambda: empty(0, 0, 20, 8))

    def test_placeholders_split_a_picture_between_cells(self):
        send = self.begin()
        # Left half red and right half green, in four columns and two rows.
        row = [RED] * 18 + [GREEN] * 18
        send(kitty("a=T,U=1,i=42,c=4,r=2", [row] * 38))
        first = f"\x1b[38;5;42m{PLACE}{ROWS[0]}{PLACE}{PLACE}{PLACE}\x1b[39m"
        second = f"\x1b[38;5;42m{PLACE}{ROWS[1]}{PLACE}{PLACE}{PLACE}\x1b[39m"
        send(f"\x1b[2;3H{first}|\x1b[3;3H{second}|")
        # Only the third column of the first row, far from the rest.
        send(f"\x1b[6;11H\x1b[38;5;42m{PLACE}{ROWS[0]}{ROWS[2]}\x1b[39m")
        with self.window():
            wait("left half", lambda: solid(RED, 2, 1, 2, 2))
            self.assertTrue(solid(GREEN, 4, 1, 2, 2))
            self.assertTrue(solid(GREEN, 10, 5))
            self.assertTrue(empty(11, 5) and empty(9, 5))
            # A program such as tmux moves it like any text.
            send("\x1b[H\x1b[L")
            wait("moved down", lambda: solid(RED, 2, 2, 2, 2))
            self.assertTrue(empty(2, 1, 4) and solid(GREEN, 10, 6))
            send("\x1b_Ga=d,d=I,i=42,q=2\x1b\\")
            wait("deleted", lambda: empty(2, 2, 4, 2))

    @unittest.skipUnless(shutil.which("tmux"), "needs tmux")
    def test_placeholders_scroll_inside_tmux(self):
        picture = kitty("a=T,U=1,i=42,c=4,r=2", [[RED] * 36] * 38)
        rows = "\r\n".join(
            f"  \x1b[38;5;42m{PLACE}{mark}{PLACE}{PLACE}{PLACE}\x1b[39m"
            for mark in ROWS[:2]
        )
        escaped = picture.replace("\x1b", "\x1b\x1b")
        home = Path.home()
        (home / "show").write_text(
            f"\x1b[?25l\x1bPtmux;{escaped}\x1b\\\r\n\r\n{rows}\r\n"
        )
        (home / "tmux.conf").write_text(
            "set -g allow-passthrough on\nset -g status off\n"
            "set -g default-terminal tmux-256color\n"
        )
        fd = self.output_trigger()
        inner = f"cat {home}/show; exec cat {home}/trigger"
        tmux = ["tmux", "-S", f"{home}/tmux", "-f", f"{home}/tmux.conf"]
        self.start(*tmux, "new-session", inner)
        with self.window():
            wait("picture in tmux", lambda: solid(RED, 2, 2, 4, 2))
            self.assertTrue(empty(2, 1, 4) and empty(6, 2, 4, 2))
            lines = self.frame()["rows"]
            os.write(fd, f"\x1b[{lines}H\n".encode())
            wait("scrolled by tmux", lambda: solid(RED, 2, 1, 4, 2))
            self.assertTrue(empty(2, 3, 4))

    def test_animations_run_stop_and_follow_the_program(self):
        send = self.begin()

        def whole(color):
            return [[color] * 36 for _ in range(38)]

        send(kitty("a=T,i=1,c=4,r=2,C=1", whole(RED)))
        send(kitty("a=f,i=1,z=250", whole(BLUE)))
        # Put a green square into a copy of the first frame.
        send(kitty("a=f,i=1,c=1,x=12,y=12,z=250", [[GREEN] * 8] * 8))

        def shown():
            image = cells(0, 0, 4, 2)
            if solid(BLUE, 0, 0, 4, 2):
                return "blue"
            if solid(RED, 0, 0, 4, 2):
                return "red"
            green = any(c[1] > 100 for _, c in image.getcolors(4096))
            return "point" if green and image.getpixel((1, 1)) == RED else None

        def seen(seconds):
            found = set()
            end = monotonic() + seconds
            while monotonic() < end:
                found.add(shown())
                sleep(0.02)
            return found

        with self.window():
            wait("first frame", lambda: shown() == "red")
            self.assertEqual(seen(0.8), {"red"})
            send("\x1b_Ga=a,i=1,r=1,z=250,s=3\x1b\\")
            wait("second frame", lambda: shown() == "blue")
            self.assertEqual(seen(1.6) - {None}, {"red", "blue", "point"})
            send("\x1b_Ga=a,i=1,s=1,c=2\x1b\\")
            wait("stopped", lambda: shown() == "blue")
            self.assertEqual(seen(0.8), {"blue"})
            # One round, then the last frame stays.
            send("\x1b_Ga=a,i=1,s=3,v=2,c=1\x1b\\")
            wait("last frame", lambda: shown() == "point")
            sleep(0.4)
            before = screen()
            self.assertEqual(seen(0.8), {"point"})
            self.assertIsNone(ImageChops.difference(before, screen()).getbbox())

    def test_a_hidden_tab_has_no_animation_timer(self):
        send = self.begin()
        send(kitty("a=T,i=1,c=4,r=2,C=1", [[RED] * 36] * 38))
        send(kitty("a=f,i=1,z=20", [[BLUE] * 36] * 38))
        send("\x1b_Ga=a,i=1,r=1,z=20,s=3\x1b\\")

        def wakeups(app):
            """How often the main thread of the window woke up in two seconds."""

            def count():
                status = Path(f"/proc/{app.pid}/status").read_text()
                return int(status.partition("\nvoluntary_ctxt_switches:")[2].split()[0])

            before = count()
            sleep(2)
            return count() - before

        with self.window() as app:
            wait("animation", lambda: solid(BLUE, 0, 0, 4, 2))
            visible = wakeups(app)
            x("key", "ctrl+shift+t")
            wait(
                "other tab",
                lambda: not any(solid(c, 0, 0, 4, 2) for c in (RED, BLUE)),
            )
            self.addCleanup(self.api.call, "close", id=self.sid + 1)
            sleep(1)
            hidden = wakeups(app)
            send("\x1b_Ga=a,i=1,s=1\x1b\\")
            sleep(1)
            stopped = wakeups(app)
            # The window also wakes for other reasons, equally often in both.
            self.assertLess((hidden - stopped) * 2, visible - stopped)


if __name__ == "__main__":
    unittest.main()
