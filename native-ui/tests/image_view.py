"""Open real project images and observe GPUI animation and page changes."""

import os
import unittest
from pathlib import Path
from unittest.mock import patch

import classic
from builtin_views import ProjectDesktop, capture_view, check_hex, file_row, hex_address
from editor import check_draft
from flow import click, count, screen, wait, x
from PIL import Image


def open_default():
    click(920, 110)  # Editor menu
    wait("Editor menu", lambda: screen().getpixel((929, 180)) == classic.TOOLBAR)
    click(830, 153)


class ImageView(ProjectDesktop):
    def test_open_any_file_in_the_default_app(self):
        # Record the request instead of launching a real application.
        tools = Path.home() / "tools"
        tools.mkdir()
        gio = tools / "gio"
        gio.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/opened"\n')
        gio.chmod(0o755)
        opened = Path.home() / "opened"
        image = self.source.with_name("a.png")
        Image.new("RGB", (240, 160), "red").save(image)
        path = f"{tools}:{os.environ['PATH']}"
        with patch.dict(os.environ, PATH=path), self.project_window():
            for row, file in [(1, image), (2, self.source)]:
                click(58, file_row(row))
                x("sleep", 0.6)
                capture_view(f"open-default-{row}")
                opened.unlink(missing_ok=True)
                open_default()
                wait("default app request", opened.exists)
                self.assertEqual(
                    opened.read_text().splitlines(), ["open", str(file.resolve())]
                )

            def error():
                return count((255, 178, 181), (600, 120, 935, 200)) > 2

            self.assertFalse(error())
            gio.write_text("#!/bin/sh\nexit 3\n")
            open_default()
            wait("default app error above the file", error)
            capture_view("open-default-failed")
            click(380, 380)

    def test_scroll_tall_image_and_fit_it_back_in_the_pane(self):
        image = Image.new("RGB", (240, 1600), "red")
        image.paste("blue", (0, 800, 240, 1600))
        image.save(self.source.with_name("a.png"))
        area = (675, 345, 825, 530)
        with self.project_window():
            click(58, file_row(1))
            wait("top of image", lambda: count((255, 0, 0), area) > 25000)
            x("mousemove", 760, 440, "click", "--repeat", 35, "--delay", 40, 5)
            wait("bottom of image", lambda: count((0, 0, 255), area) > 25000)
            x("keydown", "ctrl", "click", 5, "keyup", "ctrl")
            wait(
                "fit whole image",
                lambda: (
                    count((255, 0, 0), area) > 1000 and count((0, 0, 255), area) > 1000
                ),
            )
            x("keydown", "ctrl", "click", 4, "keyup", "ctrl")
            wait("fit width again", lambda: count((255, 0, 0), area) > 25000)
            click(380, 380)

    def test_opening_gif_plays_frames_and_selecting_svg_replaces_it(self):
        clip = self.source.with_name("a.gif")
        vector = self.source.with_name("b.svg")
        red, blue = (255, 0, 0), (0, 0, 255)
        Image.new("RGB", (32, 32), red).save(
            clip,
            save_all=True,
            append_images=[Image.new("RGB", (32, 32), blue)],
            duration=250,
            loop=0,
        )
        vector.write_text(
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">'
            '<rect width="32" height="32" fill="lime"/></svg>'
        )
        with self.project_window():
            area = (675, 345, 825, 530)
            click(58, file_row(1))
            for color in (red, blue, red):
                wait(f"GIF frame {color}", lambda color=color: count(color, area) > 500)
            click(838, 110)  # Hex
            wait("GIF header as bytes", hex_address)
            check_hex(clip.read_bytes()[:8].hex(" ").upper())
            click(58, file_row(2))
            wait("SVG in the same editor", lambda: count((0, 255, 0), area) > 500)
            click(838, 110)  # Text
            check_draft(vector.read_text())
            click(862, 110)  # Image
            wait("SVG rendered again", lambda: count((0, 255, 0), area) > 500)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
