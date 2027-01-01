"""Two independent GPUI Editor panes viewing the same real files."""

import shutil
import unittest
from pathlib import Path

import classic
from automation import APP, BASH
from builtin_views import (
    ProjectDesktop,
    capture_view,
    check_hex,
    file_row,
    file_visible,
    hex_address,
    open_files,
    open_row,
    text_at,
)
from cli import Cli
from crash import title, window
from editor import check_draft, check_kept_draft, clipboard, keys
from file_edit import error_message, paste, toolbar
from file_previews import dominant
from flow import child_window, click, count, drag, editor_at_right, screen, wait, x
from hosts import local_service
from image_edit import BASE, CROP, PANE, PENCIL, RECTANGLE, RED, bounds
from launch_menu import hover_panes, stack_editor_on_files
from PIL import Image
from PIL.PngImagePlugin import PngInfo
from sessions import close_window


class SharedEditor(ProjectDesktop):
    def open_left(self, path, ready=None):
        # The first document is in the right dock. Stack another Editor with
        # Files in the left dock so both document bodies remain visible.
        stack_editor_on_files()
        keys("ctrl+l")
        paste(str(path.resolve()))
        keys("Return")
        wait("left editor", ready or (lambda: text_at((49, 140, 185, 164))))

    def open_source(self):
        open_row(58, 1)
        wait("right text editor", lambda: text_at((625, 140, 815, 164)))

    def test_shared_edits_undo_and_save_keep_each_selection(self):
        with self.project_window():
            self.open_source()
            paste("one\ntwo\nthree")
            keys("ctrl+Home", "shift+End")
            self.open_left(self.source)
            check_draft("one\ntwo\nthree")
            keys("ctrl+End", "x", "ctrl+s")
            wait(
                "saved from left",
                lambda: self.source.read_text() == "one\ntwo\nthreex",
            )
            click(602, 68)  # Focus the right editor without moving its caret.
            keys("ctrl+c")
            wait("right selection retained", lambda: clipboard() == "one")
            check_draft("one\ntwo\nthreex")
            keys("ctrl+z", "ctrl+s")
            wait(
                "undo saved from right",
                lambda: self.source.read_text() == "one\ntwo\nthree",
            )
            click(73, 147)
            check_draft("one\ntwo\nthree")
            click(380, 380)

    def test_discard_prompt_never_reloads_a_document_opened_from_another_window(self):
        original = self.source.read_text()
        other = self.source.with_name("other.rs")
        other.write_text("fn other() {}\n")
        with self.project_window() as wid:
            hover_panes()
            click(380, 164)
            click(260, 73)
            files = child_window(wid, "Files")
            wait("Files in the second window", lambda: text_at((26, 170, 85, 186)))
            keys("ctrl+l")
            paste(str(self.source.parent.resolve()))
            keys("Return")
            wait("source folder", lambda: text_at((26, 212, 85, 228)))

            def focus(window):
                x("windowraise", window, "windowfocus", window, "sleep", 0.2)

            focus(wid)
            self.open_source()
            paste("fn kept_first() {}")
            open_row(58, 2)
            wait("second document", lambda: text_at((640, 166, 733, 188)))
            click(700, 176)
            paste("fn kept_second() {}")
            click(627, 149)
            check_draft("fn kept_first() {}")
            click(879, 104)  # Discard
            wait(
                "discard confirmation",
                lambda: count(classic.ACCENT, (490, 400, 720, 590)) > 700,
            )
            focus(files)
            open_row(58, 1)
            x("sleep", 0.5)
            focus(wid)
            keys("Tab", "Return", "Escape")
            # The open question kept the other document out. Only this one reloads.
            click(700, 176)
            check_draft(original)
            open_row(58, 2)
            wait("other document", lambda: text_at((640, 166, 733, 188)))
            click(700, 176)
            check_draft("fn kept_second() {}")
            self.assertEqual(self.source.read_text(), original)
            keys("ctrl+s")
            wait("draft saved", lambda: other.read_text() == "fn kept_second() {}")
            click(380, 380)

    def test_discard_keeps_edits_made_after_the_question(self):
        original = self.source.read_text()
        cli = [APP, "open", "--cd", Path.cwd(), "--", *BASH]
        with local_service(), window(cli=cli) as wid:
            open_files()
            click(142, file_row(0))
            wait("source file", lambda: file_visible(1))
            self.open_source()
            paste("fn first() {}")
            check_draft("fn first() {}")
            click(879, 104)  # Discard
            wait(
                "discard confirmation",
                lambda: count(classic.ACCENT, (490, 400, 720, 590)) > 700,
            )
            path = self.source.resolve()
            Cli(None, wid).text("editor", "insert", " // more", "--end", "--file", path)
            x("key", "Tab", "Return", "sleep", 0.5, "key", "Escape")
            click(700, 149)
            check_draft("fn first() {} // more")
            self.assertEqual(self.source.read_text(), original)
            click(380, 380)

    def test_scrolling_and_typing_in_one_view_keep_the_other_at_eof(self):
        source = "// start\n" + "// line\n" * 16000 + "// end"
        self.source.write_text(source)
        with self.project_window():
            self.open_source()
            keys("ctrl+End")

            def at_end():
                return count(classic.CURRENT_LINE, (930, 800, 931, 840)) >= 19

            wait("right editor at the end", at_end)
            self.open_left(self.source)
            keys("ctrl+Home", "End", "x", "ctrl+s")
            wait(
                "first line saved from the left",
                lambda: self.source.read_text() == source.replace("start", "startx"),
            )
            self.assertTrue(at_end())
            click(602, 68)
            keys("Home", "shift+End", "ctrl+c")
            wait("right editor still on the last line", lambda: clipboard() == "// end")
            click(380, 380)

    def test_saving_from_the_other_view_separates_undo_groups(self):
        original = self.source.read_text()
        with self.project_window():
            self.open_source()
            self.open_left(self.source)
            click(602, 68)
            keys("ctrl+Home", "x")
            click(74, 148)
            keys("ctrl+s")
            wait(
                "saved the first letter",
                lambda: self.source.read_text() == "x" + original,
            )
            click(602, 68)
            keys("y", "ctrl+z")
            check_draft("x" + original)
            click(380, 380)

    def test_only_last_document_view_asks_before_discard(self):
        with self.project_window() as wid:
            self.open_source()
            self.open_left(self.source)
            paste("only one prompt")
            keys("ctrl+70")  # Physical Ctrl+F4 closes the left document.
            click(602, 68)
            check_draft("only one prompt")
            keys("ctrl+70")
            title(wid, "Unsaved changes")
            keys("Return")
            wait(
                "last view saved the shared text",
                lambda: self.source.read_text() == "only one prompt",
            )
            wait("empty document", lambda: not text_at((650, 140, 815, 164)))
            click(380, 380)

    def test_new_document_asks_for_a_path_and_before_discard(self):
        path = Path.cwd() / "new.txt"
        self.addCleanup(path.unlink, missing_ok=True)
        with self.project_window() as wid:
            keys("ctrl+shift+k")
            editor_at_right()
            paste("first")
            check_draft("first")
            keys("ctrl+70")  # Physical Ctrl+F4 closes the document.
            title(wid, "Unsaved changes")
            keys("Return")
            x("sleep", 0.3)
            paste(str(path))
            keys("Return")
            wait("saved", lambda: path.exists() and path.read_text() == "first")
            title(wid, f"Session {self.sid}")
            wait("empty document", lambda: not text_at((650, 140, 815, 164)))
            paste("second")
            check_draft("second")
            self.open_source()  # The edited document stays in its own tab.
            close_window(wid)
            title(wid, "Unsaved changes")
            keys("Left", "Return")
            title(wid, "Close window")
            keys("Escape")
            click(602, 68)
            check_kept_draft("second")
            keys("ctrl+a", "BackSpace")
            click(380, 380)
            self.assertEqual(path.read_text(), "first")

    def test_closing_both_views_asks_once_and_cancel_preserves_both(self):
        original = self.source.read_text()
        with self.project_window() as wid:
            self.open_source()
            self.open_left(self.source)
            paste("keep both")
            close_window(wid)
            title(wid, "Unsaved changes")
            keys("Left", "Return")
            title(wid, "Close window")
            keys("Escape")
            self.assertEqual(self.source.read_text(), original)
            click(602, 68)
            check_kept_draft("keep both")
            click(74, 148)
            check_kept_draft("keep both")
            keys("ctrl+s")
            wait(
                "both buffers retained",
                lambda: self.source.read_text() == "keep both",
            )
            click(380, 380)

    def test_hex_views_share_overwrites_and_save_baseline(self):
        path = Path("src/z.bin")
        original = path.read_bytes()
        with self.project_window():
            open_row(58, 2)
            wait("right hex editor", hex_address)
            saved = toolbar()
            keys("Right", "4", "1")
            self.open_left(
                path, lambda: count(classic.ACCENT, (53, 136, 104, 161)) > 150
            )
            check_hex("00 41 47 6C 61 64 21 21")
            keys("ctrl+s")
            wait(
                "left saved overwrite",
                lambda: path.read_bytes() == b"\x00A" + original[2:],
            )
            # The file changes before the save ends, and Ctrl+S does nothing until then.
            wait("save ended", lambda: toolbar() == saved)
            click(602, 68)
            keys("ctrl+z", "ctrl+s")
            wait("right undid overwrite", lambda: path.read_bytes() == original)
            click(65, 149)
            check_hex("00 FF 47 6C 61 64 21 21")
            click(380, 380)

    @unittest.skipUnless(
        shutil.which("pdftoppm") and shutil.which("pdfinfo"), "Poppler"
    )
    def test_pdf_page_turns_do_not_change_the_other_view(self):
        pdf = self.source.with_name("a.pdf")
        red = Image.new("RGB", (200, 320), "red")
        blue = Image.new("RGB", (200, 320), "blue")
        red.save(pdf, "PDF", save_all=True, append_images=[blue])

        def red_on_left():
            r, g, b = screen().getpixel((122, 467))
            return r > 220 and g + b < 60

        with self.project_window():
            open_row(58, 1)
            wait("first page on right", lambda: dominant(0))
            self.open_left(pdf, red_on_left)
            click(822, 160)
            wait("second page on right", lambda: dominant(2))
            self.assertTrue(red_on_left())
            click(380, 380)

    def test_an_unsaved_drawing_appears_in_the_other_view(self):
        file = self.source.with_name("a.png")
        Image.new("RGB", (240, 160), BASE).save(file)
        left = (45, 300, 255, 800)

        def tools():
            return count(RED, (586, 170, 612, 200)) > 40

        with self.project_window():
            open_row(58, 1)
            wait("picture on the right", bounds)
            self.open_left(file, lambda: bounds(left))
            click(*PENCIL)
            wait("editing tools", tools)
            x0, y0, x1, y1 = wait("picture below the tools", bounds)
            click(*RECTANGLE)
            drag(x0 + 40, y0 + 40, x1 - 40, y1 - 40)
            wait("drawn on the right", lambda: count(RED, PANE) > 300)
            wait("drawn on the left", lambda: count(RED, left) > 150)
            capture_view("image-edit-shared")
            keys("ctrl+s")
            wait("both saved", lambda: not tools() and bounds(left))
            self.assertIn(RED, dict(map(reversed, Image.open(file).getcolors())))
            click(380, 380)

    def test_a_crop_stays_while_the_other_view_reloads_and_draws(self):
        file = self.source.with_name("a.png")
        Image.new("RGB", (240, 160), BASE).save(file)
        original = file.read_bytes()
        left = (45, 300, 255, 800)
        with self.project_window():
            open_row(58, 1)
            wait("picture on the right", bounds)
            self.open_left(file, lambda: bounds(left))
            bottom = (5, 822, 250, 862)
            click(*PENCIL)
            wait("editing tools", lambda: count(RED, (586, 170, 612, 200)) > 40)
            x0, y0, x1, y1 = wait("picture below the tools", bounds)
            click(*CROP)
            drag(x0 + 40, y0 + 40, x1 - 40, y1 - 40)
            self.assertFalse(error_message(bottom))
            click(204, 110)  # Refresh
            wait("notice below the preview", lambda: error_message(bottom))
            capture_view("image-preview-notice")
            click(228, 770)  # Edit
            wait("tools on the left", lambda: count(RED, (5, 140, 40, 290)) > 40)
            wait("no notice", lambda: not error_message(bottom))
            click(204, 110)  # Refresh
            wait("notice on the left", lambda: error_message(bottom))
            drag(100, 450, 160, 490)
            wait("line on the right", lambda: count(RED, PANE) > 100)
            capture_view("image-edit-shared-crop")
            click(890, 186)  # Apply the crop
            keys("ctrl+s")
            wait("saved", lambda: file.read_bytes() != original)
            with Image.open(file) as image:
                self.assertLess(image.width, 200)
                self.assertGreater(image.width, 100)
                self.assertIn(
                    RED, dict(map(reversed, image.convert("RGB").getcolors()))
                )
            click(380, 380)

    def test_two_crops_of_one_picture_are_two_questions(self):
        file = self.source.with_name("a.png")
        Image.new("RGB", (240, 160), BASE).save(file)
        left = (45, 300, 255, 800)
        with self.project_window() as wid:
            open_row(58, 1)
            wait("picture on the right", bounds)
            self.open_left(file, lambda: bounds(left))
            click(*PENCIL)
            wait("tools on the right", lambda: count(RED, (586, 170, 612, 200)) > 40)
            click(228, 814)  # Edit
            wait("tools on the left", lambda: count(RED, (5, 140, 40, 290)) > 40)
            x0, y0, x1, y1 = wait("picture below the tools", bounds)
            click(*CROP)
            drag(x0 + 40, y0 + 40, x1 - 40, y1 - 40)
            click(172, 152)  # Crop
            drag(60, 480, 180, 560)
            capture_view("image-edit-two-crops")
            close_window(wid)
            for _ in range(2):
                title(wid, "Unsaved changes")
                keys("Left", "Return")  # Don't save
                x("sleep", 0.5)
            title(wid, "Close window")
            keys("Escape")
            click(380, 380)

    def test_a_saved_large_picture_is_read_again_in_the_other_view(self):
        file = self.source.with_name("a.png")
        # A file too large for Hex, so the other view has only a preview.
        info = PngInfo()
        info.add_text("Comment", "x" * 300_000)
        Image.new("RGB", (240, 160), BASE).save(file, pnginfo=info)
        original = file.read_bytes()
        left = (45, 300, 255, 800)
        with self.project_window():
            open_row(58, 1)
            wait("picture on the right", bounds)
            self.open_left(file, lambda: bounds(left))
            click(*PENCIL)
            wait("editing tools", lambda: count(RED, (586, 170, 612, 200)) > 40)
            x0, y0, x1, y1 = wait("picture below the tools", bounds)
            click(*RECTANGLE)
            drag(x0 + 40, y0 + 40, x1 - 40, y1 - 40)
            wait("drawn on the right", lambda: count(RED, PANE) > 300)
            keys("ctrl+s")
            wait("saved", lambda: file.read_bytes() != original)
            wait("saved picture on the left", lambda: count(RED, left) > 150)
            click(380, 380)

    def test_opening_edited_svg_shows_the_draft_instead_of_the_saved_image(self):
        svg = self.source.with_name("a.svg")
        original = (
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">'
            '<rect width="32" height="32" fill="lime"/></svg>'
        )
        svg.write_text(original)
        updated = original.replace("lime", "red")
        with self.project_window():
            open_row(58, 1)
            wait("SVG preview", lambda: count((0, 255, 0), (675, 345, 825, 530)) > 500)
            click(838, 110)
            check_draft(original)
            paste(updated)
            self.open_left(svg)
            check_draft(updated)
            keys("ctrl+s")
            wait("saved the updated SVG", lambda: svg.read_text() == updated)
            # Without Save and Discard, the buttons for text and picture move.
            wait(
                "buttons of the saved file",
                lambda: count(classic.ACCENT, (826, 98, 850, 122)) > 200,
            )
            click(862, 110)
            wait(
                "shared preview",
                lambda: count((255, 0, 0), (675, 345, 825, 530)) > 500,
            )
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
