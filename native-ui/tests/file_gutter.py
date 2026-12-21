"""Line numbers stay aligned with the editable file in the right dock."""

import subprocess as sp
import unittest

import classic
from builtin_views import ProjectDesktop, file_row, text_at
from editor import check_draft, keys
from file_edit import code_menu, paste
from flow import click, count, screen, wait


def number_width(top, bottom):
    # Measure painted digits between the editor border and the code column.
    ink = screen().crop((586, top, 625, bottom)).getchannel("G")
    bounds = ink.point(lambda g: 255 if g > 110 else 0).getbbox()
    return bounds[2] - bounds[0] if bounds else 0


class FileGutter(ProjectDesktop):
    def test_unsaved_git_marks_follow_the_index_and_undo(self):
        def git(*args):
            sp.run(
                [
                    "git",
                    "-c",
                    "user.name=Demo",
                    "-c",
                    "user.email=demo@example.org",
                    *args,
                ],
                check=True,
                timeout=5,
            )

        git("init", "-q")
        git("commit", "--allow-empty", "-qm", "base")
        staged = "first\nold\nsecond\nremoved\nlast\n"
        self.source.write_text(staged)
        git("add", "src/main.rs")
        with self.project_window():
            click(58, file_row(1))
            wait("indexed file opened", lambda: text_at((625, 140, 737, 164)))
            colors = [(82, 199, 123), (233, 185, 73), (243, 108, 112)]

            def marks():
                return [
                    count(color, (610, top, 635, top + 23))
                    for color, top in zip(colors, [140, 180, 218])
                ]

            paste("new\nfirst\nchanged\nsecond\nlast\n")
            wait(
                "added, modified and deleted lines in an unsaved draft",
                lambda: min(marks()) > 5,
            )
            self.assertEqual(self.source.read_text(), staged)
            keys("ctrl+z")
            wait("undo clears all marks", lambda: not any(marks()))
            check_draft(staged)
            click(380, 380)

    def test_current_line_fills_blank_space_and_follows_clicks_and_wrapping(self):
        self.source.write_text("fn main() {}\n\n" + "// wrapped " * 10 + "\nend")
        with self.project_window():
            click(58, file_row(1))
            wait(
                "highlighted Rust function",
                lambda: count(classic.FUNCTION, (624, 138, 816, 165)),
            )

            def highlighted(*rows):
                frame = screen()
                return all(
                    (frame.getpixel((930, 155 + row * 21)) == classic.CURRENT_LINE)
                    == (row in rows)
                    for row in range(4)
                )

            wait("short first line reaches the right edge", lambda: highlighted(0))
            click(831, 176)
            wait("empty second line spans the editor", lambda: highlighted(1))
            self.assertEqual(count(classic.CURRENT_LINE, (653, 171, 930, 180)), 277 * 9)
            click(681, 218)
            wait("both wrapped rows share the highlight", lambda: highlighted(2, 3))
            keys("shift+Right")
            wait("selection replaces the current line highlight", lambda: highlighted())
            click(380, 380)

    def test_current_line_tracks_scrolling_to_the_end_of_a_large_file(self):
        self.source.write_text("// short\n" * 16000 + "end")
        with self.project_window():
            click(58, file_row(1))
            wait(
                "first line highlighted",
                lambda: screen().getpixel((930, 155)) == classic.CURRENT_LINE,
            )
            keys("ctrl+End")
            wait(
                "only the final row is highlighted at the right edge",
                lambda: count(classic.CURRENT_LINE, (930, 800, 931, 840)) >= 19,
            )
            self.assertNotEqual(screen().getpixel((930, 155)), classic.CURRENT_LINE)
            click(380, 380)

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
                lambda: count(classic.CURSOR, (900, 179, 939, 201)),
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
