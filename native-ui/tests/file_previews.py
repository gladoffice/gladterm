"""Inspect real documents in the native editor with optional Linux tools."""

import shutil
import subprocess
import unittest
from pathlib import Path
from zipfile import ZipFile

from builtin_views import ProjectDesktop, file_row, text_at
from editor import clipboard
from flow import click, count, screen, wait
from PIL import Image


def dominant(channel):
    rgb = screen().getpixel((762, 467))
    return rgb[channel] > 220 and sum(rgb) - rgb[channel] < 60


class FilePreviews(ProjectDesktop):
    @unittest.skipUnless(
        shutil.which("pdftoppm") and shutil.which("pdfinfo"), "Poppler"
    )
    def test_next_and_previous_pdf_page(self):
        pdf = self.source.with_name("a.bin")  # No useful extension
        red = Image.new("RGB", (200, 320), "red")
        blue = Image.new("RGB", (200, 320), "blue")
        red.save(pdf, "PDF", save_all=True, append_images=[blue])
        with self.project_window():
            click(58, file_row(1))
            wait("first page", lambda: dominant(0))
            click(822, 160)
            wait("second page", lambda: dominant(2))
            click(697, 160)
            wait("back on first page", lambda: dominant(0))
            click(380, 380)

    @unittest.skipUnless(shutil.which("7z") or shutil.which("7zz"), "7-Zip")
    def test_zip_entry_is_copyable_without_extracting(self):
        with ZipFile(self.source.with_name("a.zip"), "w") as archive:
            archive.writestr("docs/项目.md", "hello")
        with self.project_window():
            click(58, file_row(1))
            wait("archive contents", lambda: text_at((701, 140, 931, 175)))
            click(781, 153)
            wait(
                "file name and size", lambda: clipboard().strip() == "5 B  docs/项目.md"
            )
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
            click(58, file_row(1))
            wait("video still", lambda: dominant(2))
            click(380, 380)

    @unittest.skipUnless(
        shutil.which("magick") and shutil.which("fc-match"), "Font tools"
    )
    def test_font_sheet(self):
        font = subprocess.check_output(["fc-match", "-f", "%{file}", "sans"], text=True)
        shutil.copyfile(font, self.source.with_name("a.ttf"))
        with self.project_window():
            click(58, file_row(1))
            wait(
                "light font specimen",
                lambda: count((246, 247, 251), (660, 458, 873, 504)) > 1000,
            )
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
