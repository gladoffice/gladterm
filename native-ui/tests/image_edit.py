"""Draw on real pictures in the Editor and check the pixels of the saved files."""

import unittest
from time import sleep

import classic
from builtin_views import ProjectDesktop, capture_view, open_row
from crash import title
from editor import check_draft, clipboard, keys
from file_edit import error_message
from file_previews import dominant
from flow import at_rest, click, count, drag, screen, wait, x
from PIL import Image, ImageChops, ImageDraw
from primary import put
from resize_corners import cursor, open_display, x11

BASE = (20, 110, 60)
MARK = (30, 60, 200)
RED = (255, 59, 48)
PANE = (582, 215, 938, 825)

PENCIL = (776, 842)
SELECT = (625, 151)
RECTANGLE, TEXT, CROP, TURN_RIGHT = ((x, 151) for x in (675, 725, 752, 827))

PICKER = (748, 185)
FONT = (780, 185)
ZOOM_IN = (832, 842)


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


def red(image):
    """Where the red covers most of the picture. Thin lines are not full red."""
    r, _, b = image.convert("RGB").split()
    return ImageChops.subtract(r, b).point(lambda v: 255 * (v > 90))


def inked():
    """How much of the picture on screen is red."""
    return red(screen().crop(PANE)).histogram()[255]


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

    def test_the_keyboard_picks_a_color_in_one_step(self):
        def spectrum():
            colors = screen().crop((590, 215, 740, 345)).getcolors(30000)
            return len(colors) > 2000

        with self.project_window():
            open_row(58, 1)
            self.edit()
            self.draw_rectangle()
            click(*PICKER)
            wait("color picker", spectrum)
            keys("Escape")
            wait("closed color picker", lambda: not spectrum())
            self.assertGreater(count(RED, PANE), 300)
            click(*PICKER)
            wait("color picker again", spectrum)
            # From red to green, and darker.
            keys(*["alt+Right"] * 7, *["Down"] * 4)
            capture_view("image-edit-picker")
            keys("Return")
            wait("closed color picker", lambda: not spectrum())
            wait("another color", lambda: count(RED, PANE) == 0)
            keys("ctrl+z")
            wait("red again in one step", lambda: count(RED, PANE) > 300)
            keys("ctrl+shift+z")
            wait("the new color again", lambda: count(RED, PANE) == 0)
            keys("ctrl+s")
            wait("saved", lambda: self.file.read_bytes() != self.original)
            wait("preview of the saved picture", lambda: self.closed() and bounds())
            r, g, b = Image.open(self.file).convert("RGB").getpixel((70, 20))
            self.assertTrue(r < 80 and 180 < g < 230 and b < 100, (r, g, b))
            click(380, 380)

    def test_draw_a_rectangle_and_chinese_text_undo_redo_and_save(self):
        with self.project_window():
            open_row(58, 1)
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
            before = wait("rectangle and caret", inked)
            keys("ctrl+v")
            wait("text on the picture", lambda: inked() > before + 200)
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

            def drawn(area):
                colors = image.crop(area).getcolors(10000)
                return sum(n for n, (r, _, _) in colors if r > 200)

            self.assertGreater(drawn((128, 28, 198, 52)), 60)  # 中文注释
            self.assertGreater(drawn((128, 52, 150, 74)), 20)  # Hi
            click(380, 380)

    def write(self, text, left, top):
        """Start a text at a place of the picture and paste into it."""
        click(*TEXT)
        click(*self.spot(left, top))
        put("clipboard", text)
        keys("ctrl+v")
        sleep(0.4)

    def ink(self):
        """The bounds of everything red on the picture."""
        box = red(screen().crop(PANE)).getbbox()
        return box and tuple(v + PANE[i % 2] for i, v in enumerate(box))

    def test_type_select_and_replace_in_the_text_itself(self):
        # Each of these characters is 16 pixels wide in the picture.
        with self.project_window():
            open_row(58, 1)
            self.edit()
            self.write("中文字号", 30, 40)
            fourth, _ = self.spot(30 + 50, 40)
            wait("pasted text", lambda: (box := self.ink()) and box[2] > fourth)
            click(*self.spot(30 + 32, 50))
            keys("A")
            check_draft("中文A字号")
            keys("ctrl+z")
            drag(*self.spot(30, 50), *self.spot(30 + 16, 50))
            capture_view("image-edit-selection")
            keys("B")
            check_draft("B文字号")
            # Drag past both ends of the text.
            keys("End")
            drag(*self.spot(30 + 26, 50), *self.spot(30 + 120, 50))
            keys("ctrl+x")
            wait("cut text", lambda: clipboard() == "字号")
            check_draft("B文")
            put("clipboard", "字号")
            keys("End", "Return", "ctrl+v", "Up", "Home", "C", "Down", "End", "D")
            check_draft("CB文\n字号D")
            x("mousemove", *self.spot(34, 70), "click", "--repeat", 2, 1)
            keys("E")
            check_draft("CB文\nE")
            keys("Right", "BackSpace", "BackSpace")
            check_draft("CB文")
            keys("Escape")
            keys("ctrl+z")
            wait("typing undone in one step", lambda: inked() == 0)
            keys("ctrl+shift+z")
            # A blank text leaves nothing behind.
            before = wait("typing redone", inked)
            click(*TEXT)
            click(*self.spot(30, 120))
            keys("space", "Return", "Escape", "ctrl+z")
            wait("blank text was no step", lambda: inked() == 0)
            keys("ctrl+shift+z")
            wait("only the first text", lambda: inked() == before)
            click(380, 380)

    def test_choose_a_font_and_find_it_in_the_file(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            self.write("iiii", 30, 40)
            keys("Escape")
            left, _, right, _ = wait("text", self.ink)
            narrow = right - left
            click(*FONT)
            sleep(0.4)
            capture_view("image-edit-fonts")
            keys(*"jetbrains")
            sleep(0.3)
            capture_view("image-edit-fonts-search")
            keys("Return")

            def width():
                box = self.ink()
                return box and box[2] - box[0]

            wait("fixed width", lambda: width() > 1.5 * narrow)
            keys("ctrl+z")
            wait("font undone", lambda: width() == narrow)
            keys("ctrl+shift+z")
            wait("font redone", lambda: width() > 1.5 * narrow)
            # The next text has the same font, and one step up is another one.
            self.write("iiii", 30, 90)
            keys("Escape")
            keys("ctrl+s")
            wait("saved", lambda: self.file.read_bytes() != self.original)
            image = Image.open(self.file).convert("RGB")
            widths = []
            for top in (40, 90):
                box = red(image.crop((20, top, 180, top + 25))).getbbox()
                widths.append(box[2] - box[0])
            self.assertEqual(*widths)
            # Four characters of 0.6 em, less the space beside the outer ones.
            self.assertTrue(30 <= widths[0] <= 39, widths)
            click(380, 380)

    def test_edit_turned_text_in_its_place(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            self.write("中文", 30, 40)
            keys("Escape")
            click(*TURN_RIGHT)

            def tall():
                box = bounds()
                return box and box[3] - box[1] > box[2] - box[0]

            wait("turned", tall)
            sleep(0.3)
            left, top, right, bottom = wait("turned text", self.ink)
            self.assertGreater(bottom - top, right - left)
            # The text goes down now, so its second character is the lower one.
            click(*TEXT)
            click((left + right) // 2, (top + 3 * bottom) // 4 - 6)
            keys("H", "i")
            check_draft("中Hi文")
            capture_view("image-edit-turned")
            keys("Escape")

            def longer():
                """All of the text is red again once its selection is gone."""
                box = self.ink()
                return box and box[3] - box[1] > bottom - top + 10 and box

            box = wait("longer text without a selection", longer)
            self.assertLess(box[2] - box[0], right - left + 12)
            keys("ctrl+s")
            wait("saved", lambda: self.file.read_bytes() != self.original)
            image = Image.open(self.file).convert("RGB")
            self.assertEqual(image.size, (160, 240))
            box = red(image).getbbox()
            self.assertGreater(box[3] - box[1], 1.8 * (box[2] - box[0]))
            click(380, 380)

    def caret(self):
        """The middle of the caret on screen, the only full red line this tall."""
        image = screen().crop(PANE)
        for left in range(image.width):
            column = image.crop((left, 0, left + 1, image.height))
            red_pixels = sum(n for n, p in column.getcolors(10000) if p == RED)
            if red_pixels > 70:
                box = column.point(lambda v: 255 * (v == RED[0])).getbbox()
                return PANE[0] + left, PANE[1] + (box[1] + box[3]) // 2
        return None

    def test_scroll_to_the_caret_and_choose_a_font_with_the_mouse(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            for _ in range(5):
                click(*ZOOM_IN)
            sleep(0.3)
            click(*TEXT)
            click(620, 480)
            wait("caret", self.caret)
            # The end of this text is outside the pane at first.
            put("clipboard", "中文字" * 2)
            keys("ctrl+v")
            wait("caret at the end", lambda: (at := self.caret()) and at[0] > 880)
            capture_view("image-edit-zoomed")
            keys("Return", "Return", "Return", "A")
            sleep(0.4)
            wait("caret below", self.caret)
            keys("Up", "Up", "Up", "End", "Home")
            wait("caret at the start", lambda: (at := self.caret()) and at[0] < 660)
            # Choose the second row, then type on in the same text.
            menu = (900, 500)
            at_rest((600, 460, 940, 540))
            closed = screen().getpixel(menu)
            click(*FONT)
            wait("font menu", lambda: screen().getpixel(menu) != closed)
            click(720, 294)
            keys("B")
            check_draft("B" + "中文字" * 2 + "\n" * 3 + "A")
            keys("Escape")
            at_rest((600, 460, 940, 540))
            closed = screen().getpixel(menu)
            click(*FONT)
            wait("font menu again", lambda: screen().getpixel(menu) != closed)
            click(*FONT)
            wait("menu closed", lambda: screen().getpixel(menu) == closed)
            keys("ctrl+z")
            click(380, 380)

    def test_start_with_the_brush_and_escape_to_move_an_enlarged_picture(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            drag(*self.spot(30, 40), *self.spot(130, 40))
            wait("stroke", lambda: count(RED, PANE) > 100)
            keys("ctrl+z")
            wait("no stroke", lambda: count(RED, PANE) == 0)
            keys("Escape")
            for _ in range(5):
                click(*ZOOM_IN)
            wait("mark outside of the pane", lambda: count(MARK, PANE) == 0)
            for _ in range(2):
                drag(880, 500, 640, 500)
            wait("mark moved into the pane", lambda: count(MARK, PANE) > 1000)
            capture_view("image-edit-hand")
            at_rest(PANE)
            before = bounds()
            click(*SELECT)
            drag(640, 500, 880, 500)
            at_rest(PANE)
            self.assertEqual(bounds(), before, "only the hand moves the picture")
            click(924, 69)  # Close the Editor, which has no unsaved changes.
            wait("closed", lambda: not bounds())
            click(380, 380)

    def test_compose_a_letter_on_the_picture(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            click(*TEXT)
            click(*self.spot(30, 40))
            caret = wait("caret", inked)
            # A dead key composes in the window like an input method.
            keys("dead_acute")
            wait("underlined accent on the picture", lambda: inked() > caret)
            capture_view("image-edit-composition")
            keys("e")
            check_draft("é")
            keys("Escape", "ctrl+z")
            wait("undone in one step", lambda: inked() == 0)
            click(924, 69)  # Close the Editor, which has no unsaved changes.
            wait("closed", lambda: not bounds())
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
            open_row(58, 1)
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
            open_row(58, 1)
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
            open_row(58, 1)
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

    def test_a_crop_that_is_not_applied_is_an_unsaved_change(self):
        with self.project_window() as wid:
            open_row(58, 1)
            self.edit()
            click(*CROP)
            drag(*self.spot(60, 40), *self.spot(180, 120))
            # Another program replaces the file. The crop stays.
            changed = Image.new("RGB", (240, 160), MARK)
            new = self.file.with_name("new.tmp")
            changed.save(new, "PNG")
            new.replace(self.file)
            wait("notice of the change", error_message)
            # The new picture is all MARK. The crop dims the old one.
            self.assertEqual(count(MARK, PANE), 0, "the picture was loaded again")
            click(924, 69)  # Close the Editor
            title(wid, "Unsaved changes")
            keys("Escape")
            title(wid, f"Session {self.sid}")
            click(924, 69)
            title(wid, "Unsaved changes")
            keys("Left", "Return")  # Don't save
            title(wid, f"Session {self.sid}")
            wait("closed", lambda: not bounds())
            click(380, 380)

    def test_an_open_crop_without_a_change_asks_nothing(self):
        with self.project_window() as wid:
            open_row(58, 1)
            self.edit()
            click(*CROP)
            sleep(0.3)
            click(924, 69)  # Close the Editor
            wait("closed", lambda: not bounds())
            title(wid, f"Session {self.sid}")
            click(380, 380)

    def test_saving_takes_the_stroke_that_is_still_held(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            drag(*self.spot(30, 40), *self.spot(130, 40))
            before = wait("stroke", lambda: count(RED, PANE))
            x("mousemove", *self.spot(30, 100), "mousedown", 1)
            x("mousemove", *self.spot(80, 100), "sleep", 0.2)
            x("mousemove", *self.spot(130, 100), "sleep", 0.2)
            wait("second stroke", lambda: count(RED, PANE) > 1.5 * before)
            keys("ctrl+s")
            wait("saved", lambda: self.closed() and bounds())
            x("mouseup", 1)
            image = Image.open(self.file)
            for top in (30, 90):
                box = red(image.crop((0, top, 200, top + 20))).getbbox()
                self.assertTrue(box and box[2] - box[0] > 90, (top, box))
            click(380, 380)

    def test_a_stroke_beside_the_picture_changes_nothing(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            drag(*self.spot(30, -40), *self.spot(130, -40))
            keys("ctrl+s")
            sleep(0.6)
            self.assertFalse(self.closed(), "there was nothing to save")
            self.assertEqual(self.file.read_bytes(), self.original)
            # A stroke can still come from there.
            drag(*self.spot(80, -40), *self.spot(80, 60))
            wait("stroke on the picture", lambda: count(RED, PANE) > 40)
            keys("ctrl+z")
            wait("no stroke", lambda: count(RED, PANE) == 0)
            click(380, 380)

    def test_a_text_beside_the_picture_changes_nothing(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            self.write("Hi", 30, -40)
            keys("ctrl+s")
            sleep(0.6)
            self.assertFalse(self.closed(), "there was nothing to save")
            self.assertEqual(self.file.read_bytes(), self.original)
            click(380, 380)

    def test_escape_cancels_a_crop_drag(self):
        with self.project_window():
            open_row(58, 1)
            self.edit()
            click(*CROP)
            x("mousemove", *self.spot(60, 40), "mousedown", 1)
            x("mousemove", *self.spot(120, 80), "sleep", 0.2)
            x("mousemove", *self.spot(180, 120), "sleep", 0.2)
            keys("Escape")
            x("mouseup", 1)
            # The crop has its first area again, which is the whole picture.
            keys("Return", "ctrl+s")
            sleep(0.4)
            self.assertGreater(count(MARK, PANE), 0)
            self.assertFalse(error_message())
            self.assertEqual(self.file.read_bytes(), self.original)
            click(380, 380)

    def test_moved_and_deleted_objects_then_discard(self):
        with self.project_window():
            open_row(58, 1)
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
            open_row(58, 1)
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
            open_row(58, 1)
            self.edit()
            self.draw_rectangle()
            click(920, 110)  # Editor menu
            wait(
                "Editor menu", lambda: screen().getpixel((929, 180)) == classic.TOOLBAR
            )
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
            open_row(58, 1)
            wait("animation", lambda: dominant(0))
            click(*PENCIL)
            x("sleep", 0.5)
            self.assertTrue(self.closed())
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
