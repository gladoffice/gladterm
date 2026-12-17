"""Open real project images and observe GPUI animation and page changes."""

import unittest

from builtin_views import ProjectDesktop, check_hex, file_row, hex_address
from editor import check_draft
from flow import click, count, wait
from PIL import Image


class ImageView(ProjectDesktop):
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
            click(824, 110)  # Hex
            wait("GIF header as bytes", hex_address)
            check_hex(clip.read_bytes()[:8].hex(" ").upper())
            click(58, file_row(2))
            wait("SVG in the same editor", lambda: count((0, 255, 0), area) > 500)
            click(824, 110)  # Text
            check_draft(vector.read_text())
            click(875, 110)  # Image
            wait("SVG rendered again", lambda: count((0, 255, 0), area) > 500)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
