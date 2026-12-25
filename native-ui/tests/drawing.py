"""Shades are one even color, and borders have no gap between their cells."""

import subprocess as sp
import unittest
from pathlib import Path

from flow import Desktop, capture, drag, screen, wait, x

LEFT, TOP, WIDTH, HEIGHT = 20, 64, 8, 18
INK, BACK = (200, 100, 40), (20, 30, 40)
SHADES = "░░░░▒▒▒▒▓▓▓▓████"
TEXT = f"{SHADES}\n{SHADES}\n╭──╮╔══╗\n│  │║  ║\n╰──╯╚══╝\n⣿⣿╬╬\n"


def cells(column, row, columns, rows=1):
    left, top = LEFT + column * WIDTH, TOP + row * HEIGHT
    area = (left, top, left + columns * WIDTH, top + rows * HEIGHT)
    return screen().crop(area).convert("RGB")


def frame(image, left, top, right, bottom):
    """The colors along a rectangle, both ends included."""
    points = [(at, y) for at in range(left, right + 1) for y in (top, bottom)]
    points += [(at, y) for y in range(top, bottom + 1) for at in (left, right)]
    return {image.getpixel(point) for point in points}


class Drawing(Desktop):
    def shade(self, column, strength):
        colors = cells(column, 0, 4, 2).getcolors(1000)
        self.assertEqual(len(colors), 1, f"{SHADES[column]} {colors}")
        for got, ink, back in zip(colors[0][1], INK, BACK, strict=True):
            want = back + (ink - back) * strength
            self.assertLessEqual(abs(got - want), 1.5, SHADES[column])

    def test_shades_and_borders_have_no_seams(self):
        text = Path.home() / "drawing"
        colors = "\x1b[?25l\x1b[38;2;{};{};{};48;2;{};{};{}m".format(*INK, *BACK)
        text.write_text(colors + TEXT)
        self.start("sh", "-c", 'cat "$0"; exec cat >/dev/null', str(text))
        with self.window():
            wait("blocks", lambda: cells(12, 0, 4, 2).getcolors(1000) == [(1152, INK)])
            capture("drawing")
            for column, strength in ((0, 0.25), (4, 0.5), (8, 0.75), (12, 1)):
                self.shade(column, strength)

            # The straight sides and the last pixels of the round corners.
            rounded = cells(0, 2, 4, 3)
            for y in (8, 44):
                line = {rounded.getpixel((at, y)) for at in range(7, 25)}
                self.assertEqual(line, {INK})
            for at in (3, 27):
                line = {rounded.getpixel((at, y)) for y in range(17, 37)}
                self.assertEqual(line, {INK})
            # The arc itself reaches every column and row in between.
            corner = rounded.crop((3, 8, 8, 18))
            for y in range(corner.height):
                row = corner.crop((0, y, corner.width, y + 1))
                self.assertNotEqual(row.getcolors(), [(corner.width, BACK)])

            double = cells(4, 2, 4, 3)
            self.assertEqual(frame(double, 2, 7, 28, 45), {INK})
            self.assertEqual(frame(double, 3, 8, 27, 44), {BACK})
            self.assertEqual(frame(double, 4, 9, 26, 43), {INK})

            # Shapes from the atlas have sharp edges, too: 16 dots of 2 by 2.
            dots = cells(0, 5, 2).getcolors(1000)
            self.assertEqual(sorted(dots), [(64, INK), (224, BACK)])
            self.assertEqual({c for _, c in cells(2, 5, 2).getcolors()}, {INK, BACK})

            # A selection keeps the shade even and the text unchanged.
            drag(21, 71, 51, 71)
            wait("selection", lambda: cells(0, 0, 4) != cells(0, 1, 4))
            self.assertEqual(len(cells(0, 0, 4).getcolors(1000)), 1)
            x("key", "ctrl+shift+c")
            paste = ["xclip", "-selection", "clipboard", "-o"]
            wait(
                "copied shades",
                lambda: (
                    sp.run(paste, check=False, capture_output=True).stdout
                    == "░░░░".encode()
                ),
            )


if __name__ == "__main__":
    unittest.main()
