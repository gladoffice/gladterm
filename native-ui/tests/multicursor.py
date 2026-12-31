"""Drive multi-selection editing, undo and save through the native editor."""

import unittest

from builtin_views import ProjectDesktop, open_row, text_at
from editor import check_draft, clipboard, keys
from file_edit import paste
from flow import click, wait, x


class MultiCursor(ProjectDesktop):
    def open_source(self):
        open_row(58, 1)
        wait("file contents", lambda: text_at((640, 140, 733, 162)))

    def test_select_next_type_undo_then_select_every_occurrence_and_save(self):
        source = "fn demo() {}\r\ncat(cat, 猫, cat)\r\n"
        self.source.write_bytes(source.encode())
        with self.project_window():
            self.open_source()
            keys("ctrl+Home", "Down", "Home", "ctrl+d", "ctrl+d", "ctrl+c")
            wait("two selected words", lambda: clipboard() == "cat\ncat")
            keys("x", "y", "Escape")
            check_draft(source.replace("cat", "xy", 2))
            keys("ctrl+z")
            check_draft(source)
            keys("ctrl+Home", "Down", "Home", "ctrl+shift+l", "z", "Escape", "ctrl+s")
            expected = source.replace("cat", "z")
            wait(
                "all three saved", lambda: self.source.read_bytes() == expected.encode()
            )
            click(380, 380)

    def test_alt_click_adds_caret_and_escape_leaves_only_newest(self):
        self.source.write_text("fn demo() {}\ncat\n")
        with self.project_window():
            self.open_source()
            keys("ctrl+Home", "End")
            x("mousemove", 749, 176, "keydown", "Alt_L", "click", 1, "keyup", "Alt_L")
            keys("x", "Escape", "y", "ctrl+s")
            expected = "fn demo() {}x\ncatxy\n"
            wait("two carets, then one", lambda: self.source.read_text() == expected)
            click(380, 380)

    def test_up_keeps_the_column_of_the_newest_caret(self):
        self.source.write_text("fn demo() {}\n\ncat cat cat\n")
        with self.project_window():
            self.open_source()
            keys("ctrl+Home", "End")
            x("mousemove", 800, 196, "keydown", "Alt_L", "click", 1, "keyup", "Alt_L")
            keys("Up", "Up", "x", "ctrl+s")
            expected = "fn demo() {x}\n\ncat cat cat\n"
            wait("one letter", lambda: self.source.read_text() == expected)
            click(380, 380)

    def test_control_moves_selects_and_deletes_by_word(self):
        self.source.write_text("fn demo() {}\ncat 我们使用 cat\n")
        with self.project_window():
            self.open_source()
            keys("ctrl+Home", "Down", "End", *["ctrl+Left"] * 2, "ctrl+shift+Left")
            keys("ctrl+c")
            wait("one Chinese word", lambda: clipboard() == "我们")
            keys("Left", "ctrl+Delete", "End", "ctrl+BackSpace", "ctrl+s")
            expected = "fn demo() {}\ncat 使用 \n"
            wait("two deleted words", lambda: self.source.read_text() == expected)
            click(380, 380)

    def test_find_regex_to_editable_selections(self):
        source = "fn demo() {}\nleft1 left10\nleft2 猫\n"
        self.source.write_text(source)
        with self.project_window():
            self.open_source()
            keys("ctrl+f")
            paste(r"left\d+")
            keys("alt+r", "alt+Return", "ctrl+c")
            wait("regex selection", lambda: clipboard() == "left1\nleft10\nleft2")
            keys("q", "Escape", "ctrl+s")
            expected = "fn demo() {}\nq q\nq 猫\n"
            wait(
                "three replacements saved", lambda: self.source.read_text() == expected
            )
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
