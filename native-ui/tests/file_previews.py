"""Inspect real documents in the native editor with optional Linux tools."""

import json
import shutil
import subprocess
import unittest
from pathlib import Path
from time import sleep
from zipfile import ZipFile

import classic
from builtin_views import ProjectDesktop, open_row, text_at
from editor import clipboard, keys
from flow import click, count, screen, wait, x
from PIL import Image


def dominant(channel):
    rgb = screen().getpixel((762, 467))
    return rgb[channel] > 220 and sum(rgb) - rgb[channel] < 60


class FilePreviews(ProjectDesktop):
    def test_large_single_line_json_can_edit_both_ends_and_undo_across_blocks(self):
        path = self.source.with_name("a.json")
        text = json.dumps({"data": "x" * (4 * 1024 * 1024), "end": True})
        path.write_text(text)
        with self.project_window():
            open_row(58, 1)
            wait("wrapped JSON value", lambda: text_at((766, 168, 890, 191)))
            keys("ctrl+End", "Left", *(["shift+Left"] * 4), "ctrl+c")
            wait("last property selected", lambda: clipboard() == "true")
            keys("0", "shift+Left", "ctrl+c")
            wait("changed property", lambda: clipboard() == "0")
            keys("ctrl+Home", "Right", "space", "ctrl+z", "ctrl+z")
            keys("ctrl+c")
            wait("undo restores the original selection", lambda: clipboard() == "true")
            keys("ctrl+y", "ctrl+y", "ctrl+s")
            expected = "{ " + text[1:-5] + "0}"
            wait("both edits saved", lambda: path.read_text() == expected)
            keys("ctrl+a", "a", "ctrl+z", "ctrl+Home", *(["shift+Right"] * 8), "ctrl+c")
            wait("undo whole file replacement", lambda: clipboard() == expected[:8])
            click(380, 380)

    @unittest.skipUnless(
        shutil.which("pdftoppm") and shutil.which("pdfinfo"), "Poppler"
    )
    def test_next_and_previous_pdf_page(self):
        pdf = self.source.with_name("a.bin")  # No useful extension
        red = Image.new("RGB", (200, 320), "red")
        blue = Image.new("RGB", (200, 320), "blue")
        red.save(pdf, "PDF", save_all=True, append_images=[blue])
        with self.project_window():
            open_row(58, 1)
            wait("first page", lambda: dominant(0))
            click(822, 160)
            wait("second page", lambda: dominant(2))
            click(697, 160)
            wait("back on first page", lambda: dominant(0))
            x("mousemove", 760, 440, "click", "--repeat", 5, "--delay", 90, 5)
            sleep(0.7)
            self.assertTrue(
                dominant(0), "scrolling stops at the foot of the first page"
            )
            click(759, 160)
            keys("2", "Return")
            wait("jump by page number", lambda: dominant(2))
            x("mousemove", 760, 440)
            x("click", "--repeat", 5, "--delay", 90, 4)
            sleep(0.7)
            self.assertTrue(
                dominant(2), "scrolling stops at the top of the second page"
            )
            click(759, 160)
            keys("1", "Escape")
            sleep(0.3)
            self.assertTrue(dominant(2))
            click(759, 160)
            keys("9", "Return", "1", "Return")
            wait("correct invalid page and jump", lambda: dominant(0))
            click(380, 380)

    def test_zip_entry_is_copyable_without_extracting(self):
        with ZipFile(self.source.with_name("a.zip"), "w") as archive:
            archive.writestr("docs/项目.md", "hello")
        with self.project_window():
            open_row(58, 1)
            wait("archive contents", lambda: text_at((701, 180, 931, 240)))

            def copied():
                # The buttons above take one or two lines, the titles one.
                for y in (215, 245):
                    click(781, y)
                sleep(0.2)
                return clipboard() == "docs/项目.md"

            wait("path", copied)
            self.assertFalse(Path("docs").exists())
            click(380, 380)

    @unittest.skipUnless(shutil.which("ffmpeg"), "FFmpeg")
    def test_movie_thumbnail(self):
        subprocess.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:s=96x64:d=1",
                "-c:v",
                "mpeg4",
                "-threads",
                "1",
                self.source.with_name("a.mp4"),
            ],
            check=True,
        )
        with self.project_window():
            open_row(58, 1)
            wait("video still", lambda: dominant(2))
            click(380, 380)

    def test_font_samples_follow_the_theme(self):
        fonts = Path(__file__).parents[2] / "assets/fonts"
        shutil.copyfile(fonts / "Geist-Regular.ttf", self.source.with_name("a.ttf"))
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text("{}")
        self.addCleanup(config.unlink)
        with self.project_window():
            open_row(58, 1)
            area = (620, 200, 920, 800)
            x("mousemove", 760, 440, "keydown", "ctrl")
            wait("samples", lambda: count(classic.TEXT, area) > 0)
            x("click", "--repeat", 8, "--delay", 90, 4, "keyup", "ctrl")
            wait("samples at full size", lambda: count(classic.TEXT, area) > 200)
            colors = {"foreground": "#ffe08a", "background": "#171420"}
            theme = classic.custom(config, colors, "#171420")
            config.write_text(json.dumps(theme))
            wait(
                "samples in the new color",
                lambda: count((255, 224, 138), area) > 200,
            )
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
