"""Inspect real documents in the native editor with optional Linux tools."""

import json
import shutil
import subprocess
import unittest
from pathlib import Path
from time import sleep
from zipfile import ZipFile

import classic
from builtin_views import ProjectDesktop, copy_row, file_row, text_at
from editor import clipboard, keys
from flow import click, count, screen, wait, x
from PIL import Image


def dominant(channel):
    rgb = screen().getpixel((762, 467))
    return rgb[channel] > 220 and sum(rgb) - rgb[channel] < 60


class FilePreviews(ProjectDesktop):
    def test_large_single_line_json_can_reach_end_and_return(self):
        path = self.source.with_name("a.json")
        text = json.dumps({"data": "x" * (4 * 1024 * 1024), "end": True})
        path.write_text(text)
        with self.project_window():
            click(58, file_row(1))
            wait("first text page", lambda: text_at((608, 136, 764, 158)))
            copy_row(653, 144, text[:112])
            click(909, 850)
            wait(
                "short final page",
                lambda: (
                    not text_at((608, 180, 764, 208)) and text_at((608, 136, 764, 158))
                ),
            )
            copy_row(653, 144, text[4 * 1024 * 1024 :])
            x("mousemove", 660, 144, "click", 3)
            wait(
                "preview menu", lambda: screen().getpixel((668, 152)) == classic.TOOLBAR
            )
            x("key", "Down", "Down", "Return")
            wait("last segment still belongs to line 1", lambda: clipboard() == "1")
            x("mousemove", 660, 144, "click", 3)
            wait(
                "reopened page menu",
                lambda: screen().getpixel((668, 152)) == classic.TOOLBAR,
            )
            x("key", "End", "Up", "Up", "Return")
            wait(
                "copy original path and line on the last page",
                lambda: clipboard() == f"{path.resolve()}#L1",
            )
            x("mousemove", 704, 430, "click", 4)
            wait(
                "scroll back from a short last page",
                lambda: text_at((608, 180, 764, 208)),
            )
            x("click", 5)
            wait(
                "return to final page",
                lambda: (
                    not text_at((608, 180, 764, 208)) and text_at((608, 136, 764, 158))
                ),
            )
            click(600, 850)
            wait("first page again", lambda: text_at((608, 180, 764, 208)))
            copy_row(653, 144, text[:112])
            click(380, 380)
        self.assertEqual(path.read_text(), text)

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
