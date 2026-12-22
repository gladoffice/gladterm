"""Draw whole bullets, color emoji, flags and prompt icons without system fonts."""

import os
import unittest
from pathlib import Path

from flow import Desktop, capture, screen, wait

# One row each: bullets, emoji, flags and Nerd Font icons.
TEXT = "⏺●✻✶✢✳✽|\n😀 👍 ✅ ⚡|\n🇨🇳 🇯🇵 🇺🇸|\n\uf07b \ue0a0 \ue7a8 \U000f024b|\n"


def row(index, cells):
    left, top, width, height = 20, 64, 8, 18
    y = top + index * height
    return screen().crop((left, y, left + cells * width, y + height)).convert("RGB")


def colorful(image):
    return sum(max(p) - min(p) > 90 for p in image.getdata())


def lit(image):
    return sum(max(p) > 110 for p in image.getdata())


class Symbols(Desktop):
    def test_symbols_use_the_bundled_fonts(self):
        # Hide every system font so that only the bundled ones can answer.
        config = Path.home() / "fonts.conf"
        config.write_text(
            '<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">'
            f"<fontconfig><cachedir>{Path.home()}/fonts</cachedir></fontconfig>"
        )
        os.environ["FONTCONFIG_FILE"] = str(config)
        self.addCleanup(os.environ.pop, "FONTCONFIG_FILE")
        text = Path.home() / "symbols"
        text.write_text(TEXT)
        self.start("sh", "-c", 'cat "$0"; exec cat', str(text))
        with self.window():
            wait("color emoji", lambda: colorful(row(1, 11)) > 150)
            capture("symbols")
            self.assertGreater(colorful(row(2, 8)), 150)
            icons = row(3, 8)
            for column in range(0, 8, 2):
                cell = icons.crop((column * 8, 0, column * 8 + 8, 18))
                self.assertGreater(lit(cell), 8, f"icon {column // 2}")
            bullets = row(0, 7)
            for column in range(7):
                cell = bullets.crop((column * 8, 0, column * 8 + 8, 18))
                sides = [lit(cell.crop((x, 0, x + 4, 18))) for x in (0, 4)]
                # A clipped star has far more ink on its left side.
                self.assertLess(max(sides), 2 * min(sides) + 4, f"bullet {column}")


if __name__ == "__main__":
    unittest.main()
