"""Draw on real pictures in the Editor and check the pixels of the saved files."""

import unittest
from time import sleep

from builtin_views import ProjectDesktop, capture_view, file_row
from crash import title
from editor import keys
from file_edit import error_message
from file_previews import dominant
from flow import click, count, drag, screen, wait, x
from PIL import Image, ImageChops, ImageDraw
from primary import put
from resize_corners import cursor, open_display, x11

BASE = (20, 110, 60)
MARK = (30, 60, 200)
RED = (255, 59, 48)
PANE = (582, 215, 938, 825)

PENCIL = (776, 842)
RECTANGLE, TEXT, CROP, TURN_RIGHT = ((x, 151) for x in (654, 708, 739, 820))


def bounds(pane=PANE):
    """The picture on screen, found by the colors only it has."""
    image = screen().crop(pane)
    found = Image.new("1", image.size)
    for color in (BASE, MARK):
        other = ImageChops.difference(image, Image.new("RGB", image.size, color))
        r, g, b = other.split()
        same = ImageChops.lighter(ImageChops.lighter(r, g), b).point(
            lambda v: 255 * (v == 0)
        )
        found = ImageChops.logical_or(found, same.convert("1", dither=0))
    box = found.getbbox()
    return box and tuple(v + pane[i % 2] for i, v in enumerate(box))


class ImageEdit(ProjectDesktop):
    def setUp(self):
        super().setUp()
        self.file = self.source.with_name("a.png")
        image = Image.new("RGB", (240, 160), BASE)
        ImageDraw.Draw(image).rectangle((200, 0, 239, 159), fill=MARK)
        image.save(self.file)
        self.original = self.file.read_bytes()

    def edit(self):
        # Let the picture settle in its place before aiming at it.
        wait("picture", bounds)
        click(*PENCIL)
        wait("editing tools", lambda: count(RED, (586, 170, 612, 200)) > 40)
        self.box = wait("picture below the tools", bounds)

    def spot(self, left, top):
        x0, y0, x1, _ = self.box
        scale = (x1 - x0) / 240
        return round(x0 + left * scale), round(y0 + top * scale)

    def draw_rectangle(self):
        click(*RECTANGLE)
        drag(*self.spot(20, 20), *self.spot(120, 100))
        wait("rectangle", lambda: count(RED, PANE) > 300)

    def closed(self):
        return count(RED, (586, 170, 612, 200)) == 0

    def test_draw_a_rectangle_and_chinese_text_undo_redo_and_save(self):
        with self.project_window():
            click(58, file_row(1))
            self.edit()
            capture_view("image-edit")
            self.draw_rectangle()
            capture_view("image-edit-rectangle")
            keys("ctrl+z")
            wait("undone", lambda: count(RED, PANE) == 0)
            keys("ctrl+shift+z")
            wait("redone", lambda: count(RED, PANE) > 300)
            click(*TEXT)
            click(*self.spot(130, 30))
            put("clipboard", "中文注释\nHi")
            before = count(RED, PANE)
            keys("ctrl+v")
            wait("text on the picture", lambda: count(RED, PANE) > before + 40)
            capture_view("image-edit-text")
            keys("Escape")
            self.assertEqual(self.file.read_bytes(), self.original)
            keys("ctrl+s")
            wait("saved", lambda: self.file.read_bytes() != self.original)
            wait("preview of the saved picture", lambda: self.closed() and bounds())
            capture_view("image-edit-saved")
            image = Image.open(self.file).convert("RGB")
            self.assertEqual(image.size, (240, 160))
            for spot in [(70, 20), (70, 100), (20, 60), (120, 60)]:
                self.assertEqual(image.getpixel(spot), RED, spot)
            for spot in [(0, 0), (70, 60), (150, 120)]:
                self.assertEqual(image.getpixel(spot), BASE, spot)
            self.assertEqual(image.getpixel((230, 150)), MARK)

            def inked(area):
                colors = image.crop(area).getcolors(10000)
                return sum(n for n, (r, _, _) in colors if r > 200)

            self.assertGreater(inked((128, 28, 198, 52)), 60)  # 中文注释
            self.assertGreater(inked((128, 52, 150, 74)), 20)  # Hi
            click(380, 380)

    def test_grips_show_where_they_can_go(self):
        display = open_display()
        self.addCleanup(x11.XCloseDisplay, display)

        def arrows(area, away):
            """The cursor over each grip, by its place around the area."""
            (x0, y0), (x1, y1) = area
            columns, rows = (x0, (x0 + x1) // 2, x1), (y0, (y0 + y1) // 2, y1)
            x("mousemove", *away)
            sleep(0.2)
            idle = cursor(display)
            shown = {}
            for column, left in enumerate(columns):
                for row, top in enumerate(rows):
                    if column == row == 1:
                        continue
                    x("mousemove", left, top)
                    wait("arrows over a grip", lambda: cursor(display) != idle)
                    shown[column, row] = tuple(cursor(display))
                    x("mousemove", *away)
                    wait("cursor of the tool", lambda: cursor(display) == idle)
            return shown

        def check(shown):
            pairs = [((0, 0), (2, 2)), ((2, 0), (0, 2)), ((0, 1), (2, 1))]
            pairs.append(((1, 0), (1, 2)))
            for one, other in pairs:
                self.assertEqual(shown[one], shown[other], (one, other))
            self.assertEqual(len(set(shown.values())), 4)

        with self.project_window():
            click(58, file_row(1))
            self.edit()
            self.draw_rectangle()
            area = self.spot(20, 20), self.spot(120, 100)
            shape = arrows(area, self.spot(160, 130))
            check(shape)
            # The arrows stay while a side is pulled away from the pointer's row.
            x("mousemove", area[1][0], (area[0][1] + area[1][1]) // 2, "mousedown", 1)
            x("mousemove", *self.spot(150, 140))
            sleep(0.2)
            held = tuple(cursor(display))
            x("mouseup", 1)
            self.assertEqual(held, shape[2, 1])
            click(*CROP)
            drag(*self.spot(60, 40), *self.spot(180, 120))
            crop = arrows((self.spot(60, 40), self.spot(180, 120)), self.spot(20, 140))
            self.assertEqual(crop, shape)
            keys("Escape")
            click(380, 380)

    def test_crop_then_turn_and_save_from_the_close_prompt(self):
        with self.project_window() as wid:
            click(58, file_row(1))
            self.edit()
            click(*CROP)
            drag(*self.spot(60, 40), *self.spot(180, 120))
            capture_view("image-edit-crop")
            keys("Return")
            wait("mark cropped away", lambda: count(MARK, PANE) == 0)
            click(*TURN_RIGHT)

            def tall():
                box = bounds()
                return box and box[3] - box[1] > box[2] - box[0]

            wait("turned", tall)
            click(924, 69)  # Close the Editor
            title(wid, "Unsaved changes")
            keys("Escape")
            title(wid, f"Session {self.sid}")
            self.assertEqual(self.file.read_bytes(), self.original)
            click(924, 69)
            title(wid, "Unsaved changes")
            keys("Return")
            title(wid, f"Session {self.sid}")
            with Image.open(self.file) as image:
                width, height = image.size
            self.assertLessEqual(max(abs(width - 80), abs(height - 120)), 1)

    def test_saving_waits_for_an_open_crop(self):
        with self.project_window():
            click(58, file_row(1))
            self.edit()
            click(*CROP)
            drag(*self.spot(60, 40), *self.spot(180, 120))
            keys("ctrl+s")
            wait("notice", error_message)
            capture_view("image-edit-crop-notice")
            self.assertEqual(self.file.read_bytes(), self.original)
            keys("Return")
            wait("mark cropped away", lambda: count(MARK, PANE) == 0)
            wait("no notice", lambda: not error_message())
            keys("ctrl+s")
            wait("saved", lambda: self.file.read_bytes() != self.original)
            with Image.open(self.file) as image:
                width, height = image.size
            self.assertLessEqual(max(abs(width - 120), abs(height - 80)), 1)
            click(380, 380)

    def test_moved_and_deleted_objects_then_discard(self):
        with self.project_window():
            click(58, file_row(1))
            self.edit()
            self.draw_rectangle()
            # Between the handles at the corner and in the middle of the side.
            left = self.spot(20, 40)
            around = (left[0] - 4, left[1] - 10, left[0] + 5, left[1] + 10)
            wait("left side", lambda: count(RED, around) > 20)
            drag(*left, *self.spot(50, 50))
            wait("moved away", lambda: count(RED, around) == 0)
            keys("Delete")
            wait("deleted", lambda: count(RED, PANE) == 0)
            keys("ctrl+z")
            wait("restored", lambda: count(RED, PANE) > 300)
            click(879, 104)  # Discard
            x("sleep", 0.4)
            keys("Tab", "Return")
            wait("discarded", lambda: self.closed() and bounds())
            self.assertEqual(self.file.read_bytes(), self.original)
            click(380, 380)

    def test_a_picture_changed_by_another_program_is_not_overwritten(self):
        with self.project_window():
            click(58, file_row(1))
            self.edit()
            self.draw_rectangle()
            Image.new("RGB", (50, 50), "white").save(self.file)
            other = self.file.read_bytes()
            keys("ctrl+s")
            wait("save conflict", error_message)
            self.assertEqual(self.file.read_bytes(), other)
            self.assertGreater(count(RED, PANE), 300)
            click(380, 380)

    def test_save_a_copy_in_another_format(self):
        copy = self.file.with_name("copy.jpg")
        with self.project_window() as wid:
            click(58, file_row(1))
            self.edit()
            self.draw_rectangle()
            click(920, 110)  # Editor menu
            x("sleep", 0.4)
            capture_view("image-edit-menu")
            click(830, 153)  # Save as…
            x("sleep", 0.4)
            put("clipboard", "copy.jpg")
            keys("ctrl+a", "ctrl+v", "Return")
            wait("copy", copy.exists)
            title(wid, f"Session {self.sid}")
            wait("copy in the Editor", self.closed)
            image = Image.open(copy)
            self.assertEqual((image.format, image.size), ("JPEG", (240, 160)))
            r, g, b = image.convert("RGB").getpixel((70, 20))
            self.assertTrue(r > 180 and g < 120 and b < 120, (r, g, b))
            self.assertEqual(self.file.read_bytes(), self.original)
            click(380, 380)

    def test_animations_have_no_editor(self):
        self.no_editor("a.gif")

    def test_animated_png_has_no_editor(self):
        self.no_editor("a.png")

    def no_editor(self, name):
        clip = self.source.with_name(name)
        self.file.unlink()
        frames = [Image.new("RGB", (32, 32), color) for color in ("red", "blue")]
        frames[0].save(clip, save_all=True, append_images=frames[1:], duration=250)
        with self.project_window():
            click(58, file_row(1))
            wait("animation", lambda: dominant(0))
            click(*PENCIL)
            x("sleep", 0.5)
            self.assertTrue(self.closed())
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
