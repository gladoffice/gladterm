"""Line numbers stay aligned with the editable file in the right dock."""

import unittest

import classic
from builtin_views import ProjectDesktop, file_row, text_at
from editor import check_draft, keys
from file_edit import code_menu
from flow import click, count, screen, wait


def number_width(top, bottom):
    # Measure painted digits between the editor border and the code column.
    ink = screen().crop((586, top, 625, bottom)).getchannel("G")
    bounds = ink.point(lambda g: 255 if g > 110 else 0).getbbox()
    return bounds[2] - bounds[0] if bounds else 0


class FileGutter(ProjectDesktop):
    def test_wrap_button_and_menu_keep_long_lines_intact(self):
        source = "fn main() {}\n\n" + "// wrapped " * 15 + "\n" * 97
        self.source.write_text(source)
        with self.project_window():
            click(58, file_row(1))
            wait("wrapped comment", lambda: text_at((644, 211, 800, 225)))
            # The line and column label before the tools varies in width.
            bar = screen()
            left = next(
                x for x in range(590, 790) if bar.getpixel((x, 852)) == classic.SELECTED
            )
            click(left + 12, 852)
            wait("line four directly below the comment", lambda: number_width(210, 227))
            self.assertFalse(text_at((644, 211, 800, 225)))
            keys("ctrl+End")
            wait("unwrapped line 100", lambda: number_width(808, 837) > 20)
            keys("ctrl+Home", "Down", "Down", "End")
            wait(
                "caret at right edge",
                lambda: count((230, 237, 243), (900, 179, 939, 201)),
            )
            self.assertTrue(0 < number_width(189, 206) < 10)
            keys("x")
            code_menu("End")  # Wrap lines
            wait("wrapped comment again", lambda: text_at((644, 211, 800, 225)))
            self.assertFalse(number_width(210, 227))
            keys("ctrl+s")
            expected = source.rstrip("\n") + "x" + "\n" * 97
            wait(
                "saved without soft breaks", lambda: self.source.read_text() == expected
            )
            check_draft(expected)
            click(380, 380)

    def test_logical_line_numbers_follow_wrapping_and_scrolling(self):
        source = "fn main() {}\n\n" + "// wrapped " * 15 + "\n" * 97
        self.source.write_text(source)
        with self.project_window():
            click(58, file_row(1))
            wait(
                "Rust highlighting",
                lambda: count(classic.FUNCTION, (640, 136, 818, 159)),
            )
            self.assertTrue(number_width(147, 164))
            self.assertTrue(number_width(168, 185))  # Empty second line
            self.assertTrue(number_width(189, 206))
            self.assertTrue(text_at((644, 211, 800, 225)))  # Soft wrap
            self.assertFalse(number_width(210, 227))
            keys("ctrl+End")
            wait("three digits on line 100", lambda: number_width(808, 837) > 20)
            keys("ctrl+Home")
            wait("first line back at top", lambda: 0 < number_width(147, 164) < 10)
            check_draft(source)
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
