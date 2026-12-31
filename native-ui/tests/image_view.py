"""Open real project images and observe GPUI animation and page changes."""

import os
import shutil
import unittest
from pathlib import Path
from time import sleep
from unittest.mock import patch

import classic
from builtin_views import (
    ProjectDesktop,
    capture_view,
    check_hex,
    hex_address,
    open_row,
)
from editor import check_draft
from flow import ROOT, at_rest, click, count, screen, wait, x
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
                open_row(58, row)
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
            opened.unlink()
            gio.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/opened"\n')
            open_default()
            wait("second default app request", opened.exists)
            wait("no error after it opened", lambda: not error())
            click(380, 380)

    def test_scroll_tall_image_and_fit_it_back_in_the_pane(self):
        image = Image.new("RGB", (240, 1600), "red")
        image.paste("blue", (0, 800, 240, 1600))
        image.save(self.source.with_name("a.png"))
        area = (675, 345, 825, 530)
        with self.project_window():
            open_row(58, 1)

            def whole():
                parts = [count(color, area) for color in ((255, 0, 0), (0, 0, 255))]
                return min(parts) > 2000

            wait("whole image", whole)
            click(888, 842)  # Fit width
            wait("top of image", lambda: count((255, 0, 0), area) > 25000)
            x("mousemove", 760, 440, "click", "--repeat", 35, "--delay", 40, 5)
            wait("bottom of image", lambda: count((0, 0, 255), area) > 25000)
            x("keydown", "ctrl", "click", "--repeat", 12, 5, "keyup", "ctrl")
            wait(
                "fit whole image",
                lambda: (
                    count((255, 0, 0), area) > 1000 and count((0, 0, 255), area) > 1000
                ),
            )
            x("keydown", "ctrl", "click", "--repeat", 12, 4, "keyup", "ctrl")
            wait(
                "larger again around the middle",
                lambda: (
                    count((255, 0, 0), area) > 5000 and count((0, 0, 255), area) > 5000
                ),
            )
            click(380, 380)

    def test_bar_below_a_wide_image_moves_it_sideways(self):
        red, blue = (255, 0, 0), (0, 0, 255)
        image = Image.new("RGB", (2400, 200), red)
        image.paste(blue, (1200, 0, 2400, 200))
        image.save(self.source.with_name("a.png"))
        tall = Image.new("RGB", (800, 2400), red)
        tall.paste(blue, (400, 0, 800, 2400))
        tall.save(self.source.with_name("b.png"))
        area = (675, 345, 825, 530)

        def shown():
            return {color for color in (red, blue) if count(color, area) > 1000}

        with self.project_window():
            open_row(58, 1)
            wait("whole image", lambda: count(red, area) and count(blue, area))
            click(860, 842)  # Original size
            wait("middle at the original size", lambda: shown() == {red, blue})
            capture_view("image-sideways")
            # The hand holds the picture.
            x("mousemove", 640, 440, "mousedown", 1, "mousemove", 780, 440)
            x("mousemove", 900, 440, "mouseup", 1)
            wait("moved to the right by hand", lambda: shown() == {red})
            x("mousemove", 640, 440)
            at_rest(area)
            self.assertEqual(shown(), {red}, "the hand let go")
            click(905, 815)
            wait("right end", lambda: shown() == {blue})
            x("mousemove", 905, 815, "mousedown", 1, "mousemove", 760, 815)
            x("mousemove", 610, 815, "mouseup", 1)
            wait("left end", lambda: shown() == {red})
            # Its height decides how a tall picture fits.
            open_row(58, 2)
            click(916, 842)  # Fit to pane
            wait("whole tall image", lambda: shown() == {red, blue})
            click(860, 842)
            at_rest(area)
            self.assertEqual(shown(), {red, blue}, "the middle stays in place")
            click(380, 380)

    def test_small_image_shows_at_its_original_size_and_smaller(self):
        Image.new("RGB", (60, 40), "red").save(self.source.with_name("a.png"))
        pane = (600, 130, 930, 820)

        def pixels():
            return count((255, 0, 0), pane)

        with self.project_window():
            open_row(58, 1)
            wait("fit to pane", lambda: pixels() > 40000)
            x("mousemove", 760, 440, "keydown", "ctrl")
            x("click", "--repeat", 20, "--delay", 30, 5)
            wait("smaller than the original", lambda: 0 < pixels() < 1200)
            seen = set()
            for _ in range(12):
                x("click", 4, "sleep", 0.1)
                at_rest(pane)
                seen.add(pixels())
            x("keyup", "ctrl")
            # Smoothing can blend the outermost pixels.
            self.assertTrue(any(58 * 38 <= n <= 60 * 40 for n in seen), seen)
            click(860, 842)  # Original size
            wait("original size", lambda: 58 * 38 <= pixels() <= 60 * 40)
            capture_view("image-original")
            click(380, 380)

    def test_the_border_of_an_enlarged_icon_keeps_its_color(self):
        Image.new("RGB", (16, 16), "red").save(self.source.with_name("a.png"))
        pane = (585, 140, 935, 820)

        def red():
            return screen().crop(pane).getchannel("R").point(lambda v: 255 * (v > 250))

        with self.project_window():
            open_row(58, 1)
            wait("fit to pane", lambda: count((255, 0, 0), pane) > 40000)
            at_rest(pane)
            capture_view("image-icon")
            left, top, right, bottom = red().getbbox()
            area = (pane[0] + left, pane[1] + top, pane[0] + right, pane[1] + bottom)
            # The picture is a square, and every pixel of it has the same color.
            self.assertLessEqual(abs((right - left) - (bottom - top)), 1)
            size = (right - left) * (bottom - top)
            self.assertEqual(count((255, 0, 0), area), size)
            click(380, 380)

    def test_a_heic_photo_shows_all_of_its_tiles_the_right_way_up(self):
        photo = ROOT / "native-ui/tests/data/photo.heic"
        shutil.copy(photo, self.source.with_name("a.heic"))
        # Its colors are in Display P3, and these in sRGB.
        colors = {
            (675, 345): (52, 80, 184),
            (825, 345): (212, 114, 68),
            (675, 530): (199, 200, 0),
            (825, 530): (0, 163, 66),
        }

        def shown():
            window = screen()
            return all(
                abs(a - b) < 12
                for point, color in colors.items()
                for a, b in zip(window.getpixel(point), color, strict=True)
            )

        with self.project_window():
            open_row(58, 1)
            wait("all tiles", shown)
            capture_view("image-heic")
            click(838, 110)  # Hex
            wait("HEIC header as bytes", hex_address)
            check_hex(photo.read_bytes()[:8].hex(" ").upper())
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
            open_row(58, 1)
            for color in (red, blue, red):
                wait(f"GIF frame {color}", lambda color=color: count(color, area) > 500)
            click(838, 110)  # Hex
            wait("GIF header as bytes", hex_address)
            check_hex(clip.read_bytes()[:8].hex(" ").upper())
            open_row(58, 2)
            wait("SVG in the same editor", lambda: count((0, 255, 0), area) > 500)
            click(838, 110)  # Text
            check_draft(vector.read_text())
            click(862, 110)  # Image
            wait("SVG rendered again", lambda: count((0, 255, 0), area) > 500)
            click(380, 380)

    def test_an_animation_only_wakes_the_window_for_its_next_frame(self):
        red, blue = (Image.new("RGB", (32, 32), color) for color in ("red", "blue"))
        area = (675, 345, 825, 530)
        red.save(self.source.with_name("a.png"))
        options = {"save_all": True, "append_images": [blue], "duration": 1000}
        red.save(self.source.with_name("b.gif"), loop=0, **options)
        # One repetition, then it stays on its last frame.
        red.save(self.source.with_name("c.gif"), loop=1, **options)

        def wakeups(pid):
            """How often any thread of the desktop woke up in four seconds."""

            def counts():
                result = {}
                for task in Path(f"/proc/{pid}/task").iterdir():
                    try:
                        status = (task / "status").read_text()
                    except OSError:
                        continue  # The thread just ended.
                    line = status.partition("\nvoluntary_ctxt_switches:")[2]
                    result[task.name] = int(line.split()[0])
                return result

            before = counts()
            sleep(4)
            after = counts()
            return sum(n - before.get(task, 0) for task, n in after.items())

        with self.project_window() as wid:
            pid = x("getwindowpid", wid).strip()
            open_row(58, 1)
            wait("still picture", lambda: count((255, 0, 0), area) > 500)
            sleep(2)
            still = wakeups(pid)
            open_row(58, 2)
            for color in ((0, 0, 255), (255, 0, 0), (0, 0, 255)):
                wait(f"frame {color}", lambda color=color: count(color, area) > 500)
            playing = wakeups(pid)
            self.assertLess(playing, 2 * still + 200)
            open_row(58, 3)
            wait("first frame", lambda: count((255, 0, 0), area) > 500)
            sleep(6)
            for _ in range(6):
                self.assertGreater(count((0, 0, 255), area), 500)
                sleep(0.5)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
