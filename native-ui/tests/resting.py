"""A window with nothing to draw rests, and still shows the last frame of a burst."""

import os
import unittest
from pathlib import Path
from time import sleep

from flow import Desktop, screen, wait, x

SECONDS = 4


def wakeups(app):
    """How often the main thread of the window woke up."""

    def count():
        status = Path(f"/proc/{app.pid}/status").read_text()
        return int(status.partition("\nvoluntary_ctxt_switches:")[2].split()[0])

    before = count()
    sleep(SECONDS)
    return count() - before


def filled(color):
    """Whether the rows below the cursor have only this background."""
    colors = screen().crop((100, 200, 600, 600)).getcolors()
    return bool(colors) and [c for _, c in colors] == [color]


class Resting(Desktop):
    def setUp(self):
        fd = self.output_trigger()
        self.start("sh", "-c", 'stty raw -echo; exec cat "$HOME/trigger"')

        def fill(*color):
            red, green, blue = color
            frame = f"\x1b[48;2;{red};{green};{blue}m\x1b[H\x1b[2J"
            data = frame.encode()
            while data:
                try:
                    data = data[os.write(fd, data) :]
                except BlockingIOError:
                    sleep(0.01)

        self.fill = fill

    def burst(self, *last):
        for i in range(60):
            self.fill(i, i, 90)
            sleep(0.002)
        self.fill(*last)
        wait(f"last frame {last}", lambda: filled(last))

    def test_a_window_rests_between_frames(self):
        with self.window() as app:
            for i in range(4):
                self.burst(200, 40 * i, 20)
                # Long enough for the refresh timer to rest before the next burst.
                sleep(0.8)
                self.assertTrue(filled((200, 40 * i, 20)))
            resting = wakeups(app)
            print(f"{resting / SECONDS:.1f} wakeups per second at rest")
            # The refresh timer alone took about 60 before it could rest.
            self.assertLess(resting, 25 * SECONDS)

            # Nothing asks a hidden window for this frame again.
            x("windowunmap", "--sync", Desktop.wid)
            self.fill(20, 160, 90)
            sleep(0.8)
            x("windowmap", "--sync", Desktop.wid)
            wait("frame drawn while hidden", lambda: filled((20, 160, 90)))
            sleep(0.8)
            self.burst(30, 60, 200)


if __name__ == "__main__":
    unittest.main()
