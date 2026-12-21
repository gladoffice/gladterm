"""Fold actual files, then select, search and edit using original coordinates."""

import unittest

import classic
from builtin_views import ProjectDesktop, file_row, text_at
from editor import check_draft, clipboard, keys
from flow import click, screen, wait, x


def arrow_x():
    # The digit count changes the left edge of the code column.
    def code_left():
        image = screen()
        return next(
            (
                x
                for x in range(600, 700)
                if any(
                    image.getpixel((x, y)) == classic.CURRENT_LINE
                    for y in range(148, 160)
                )
            ),
            None,
        )

    return wait("editor current line", code_left) - 18


class FileFolds(ProjectDesktop):
    def test_nested_blocks_copy_and_find_use_original_lines(self):
        source = 'fn main() {\n    if ready {\n        print!("needle");\n    }\n}\nend'
        self.source.write_text(source)
        with self.project_window():
            click(58, file_row(1))
            arrow = arrow_x()
            x("mousemove", arrow, 176)
            wait(
                "expanded block arrow",
                lambda: text_at((arrow - 7, 170, arrow + 7, 182)),
            )
            click(arrow, 176)
            wait("inner body hidden", lambda: not text_at((710, 187, 860, 205)))
            click(arrow, 155)
            wait("outer body hidden", lambda: not text_at((679, 165, 810, 185)))
            keys("ctrl+Home", "Down", "ctrl+c")
            wait("skip folded lines", lambda: clipboard() == "}\n")
            keys("ctrl+Home", "shift+Down", "ctrl+c")
            wait(
                "selection includes hidden text",
                lambda: clipboard() == source[: source.rindex("}")],
            )
            click(arrow, 155)
            wait("outer expanded", lambda: text_at((679, 165, 810, 185)))
            self.assertFalse(text_at((710, 187, 860, 205)))
            keys("ctrl+Home", "ctrl+f", *"needle", "Return", "Escape", "ctrl+c")
            wait("search selected folded text", lambda: clipboard() == "needle")
            wait(
                "search expanded the inner block", lambda: text_at((710, 187, 860, 205))
            )
            keys("x", "ctrl+z")
            check_draft(source)
            click(380, 380)

    def test_fold_across_layout_blocks_and_save_outside(self):
        source = "fn main() {\n" + "    work();\n" * 25000 + "}\nend"
        self.source.write_text(source)
        with self.project_window():
            click(58, file_row(1))
            arrow = arrow_x()
            click(arrow, 155)
            wait("large body hidden", lambda: not text_at((703, 165, 787, 185)))
            keys("ctrl+Home", "Down", "Down", "Home", "x", "ctrl+s")
            wait(
                "saved whole file",
                lambda: self.source.read_text() == source[:-3] + "xend",
            )
            keys("ctrl+g", *"16000", "Return", "ctrl+c")
            wait("jump expanded the body", lambda: clipboard() == "    work();\n")
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
