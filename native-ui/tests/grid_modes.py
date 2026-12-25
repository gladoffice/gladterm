"""Drive terminal mouse tracking and rendering through real PTY programs."""

import json
import os
import subprocess as sp
import unittest
from pathlib import Path

import classic
from flow import CLI, Desktop, screen, wait, x


class GridModes(Desktop):
    def test_the_chosen_engine_counts_for_new_sessions(self):
        def engines():
            """What runs beside `cat`, from the oldest session on."""
            ids = [s["id"] for s in self.api.call("list")["sessions"]]
            get = [*CLI, "terminal", "get", "--json", "--session"]
            return [
                json.loads(sp.check_output([*get, str(i)], timeout=10))["engine"]
                for i in ids
                if i != self.sid
            ]

        settings = Path.home() / ".config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(settings.unlink)
        self.start("cat")
        expected = []
        for engine in ("alacritty", "libghostty"):
            chosen = {"close_window": "keep", "terminal_engine": engine}
            settings.write_text(json.dumps(chosen))
            expected.append(engine)
            with self.window():
                x("key", "ctrl+shift+t")
                wait(engine, lambda: engines() == expected)
        for session in self.api.call("list")["sessions"]:
            if session["id"] != self.sid:
                self.api.call("close", id=session["id"])

    def mouse_capture(self, mode):
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            printf '\033[?1000h\033[?%shready' "$1"
            exec tee "$HOME/received" >/dev/null""",
            "mouse",
            str(mode),
        )
        capture = Path.home() / "received"
        wait("mouse capture ready", lambda: capture.exists() and "ready" in self.raw())
        self.addCleanup(capture.unlink)
        return capture

    def test_sgr_horizontal_wheel_and_individual_button_releases(self):
        capture = self.mouse_capture(1006)
        with self.window():
            x("mousemove", 33, 89, "click", 6, "click", 7)
            x("mousedown", 1, "mousedown", 3, "mouseup", 1, "mouseup", 3)
            x("key", "z")
            wait("mouse events delivered", lambda: capture.read_bytes().endswith(b"z"))
            self.assertEqual(
                capture.read_bytes(),
                b"\x1b[<66;2;2M\x1b[<67;2;2M"
                b"\x1b[<0;2;2M\x1b[<2;2;2M\x1b[<0;2;2m\x1b[<2;2;2mz",
            )

    def test_pixel_mouse_reports_positions_inside_a_cell(self):
        capture = self.mouse_capture(1016)
        with self.window():
            # The second cell in the second row, in cells of 9 by 19 pixels.
            x("mousemove", 33, 89, "click", 1, "click", 4)
            x("mousemove", 34, 92, "click", 1, "key", "z")
            wait("mouse events delivered", lambda: capture.read_bytes().endswith(b"z"))
            self.assertEqual(
                capture.read_bytes(),
                b"\x1b[<0;15;27M\x1b[<0;15;27m\x1b[<64;15;27M"
                b"\x1b[<0;16;30M\x1b[<0;16;30mz",
            )

    def test_utf8_mouse_on_the_right_of_a_wide_grid(self):
        capture = self.mouse_capture(1005)
        with self.window():
            # Column 97 encodes to U+0081. A legacy one-byte report is invalid UTF-8.
            x("mousemove", 791, 89, "click", 1, "key", "z")
            wait("mouse events delivered", lambda: capture.read_bytes().endswith(b"z"))
            self.assertEqual(capture.read_bytes(), b'\x1b[M \xc2\x81"\x1b[M#\xc2\x81"z')

    def test_program_blink_and_cursor_over_a_devanagari_vowel_sign(self):
        fd = self.output_trigger()
        self.start(
            "sh", "-ec", r"""printf 'कि!\033[2G\033[2 q'; exec cat "$HOME/trigger" """
        )
        with self.window():

            def cursor_columns():
                # Devanagari marks can reach the very top of the cell.
                # Measure the solid cursor at the lower edge instead.
                image = screen()
                return [
                    col
                    for col in range(24)
                    if image.getpixel((20 + col, 81)) == classic.CURSOR
                ]

            def full_cluster():
                return cursor_columns() == list(range(16))

            wait("cursor covers both cells of कि", full_cluster)
            os.write(fd, b"\x1b[?12h")
            wait("application-requested blink", lambda: cursor_columns() == [])
            wait("cursor returns", full_cluster)
            os.write(fd, b"\x1b[?12l\x1b[3G")
            wait("next character", lambda: cursor_columns() == list(range(16, 24)))

    def test_diagnostic_underlines_survive_run_boundaries(self):
        self.start(
            "sh",
            "-ec",
            r"""printf '\033[?25l\033[38;2;255;115;125m\033[4:2m    \r\n\033[4:3m    \r\n\033[4:4m \033[1m   \r\n\033[4:5m    \033[m'
            exec cat >/dev/null""",
        )
        with self.window():
            red = classic.RED
            wait("double underline", lambda: screen().getpixel((20, 78)) == red)
            image = screen()

            def pixels(y):
                return [i for i in range(32) if image.getpixel((20 + i, y)) == red]

            self.assertEqual(pixels(78), list(range(32)))
            self.assertEqual(pixels(79), [])
            self.assertEqual(pixels(80), list(range(32)))
            wave = image.crop((20, 97, 52, 100))
            self.assertGreater(len(wave.getcolors()), 2)
            self.assertEqual(pixels(116), list(range(0, 32, 3)))
            self.assertEqual(pixels(134), [i for i in range(32) if i % 6 < 4])


if __name__ == "__main__":
    unittest.main()
