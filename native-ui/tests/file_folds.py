"""Fold actual files, then select, search and edit using original coordinates."""

import unittest
from time import sleep

import classic
from builtin_views import ProjectDesktop, open_row, text_at
from editor import check_draft, clipboard, keys
from flow import click, screen, wait, x
from resize_corners import cursor, open_display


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
            open_row(58, 1)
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
            open_row(58, 1)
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

    def test_markdown_headings_fences_marker_and_keys(self):
        # Rows are 21 pixels apart. The first one is centered at 155.
        lines = ["# Title", "", "```sh", "# text", "```", "## 二", "text", "# End"]
        self.source.with_name("a.md").write_text("\n".join(lines))
        display = open_display()

        def row(number):
            return 134 + number * 21

        def shape(xpos, ypos):
            x("mousemove", xpos, ypos)
            sleep(0.3)
            return cursor(display)

        with self.project_window():
            open_row(58, 1)
            arrow = arrow_x()
            left = arrow + 18

            def shown(number):
                y = row(number)
                return text_at((left, y - 9, left + 150, y + 9))

            def arrow_at(number):
                y = row(number)
                return text_at((arrow - 7, y - 6, arrow + 7, y + 6))

            x("mousemove", left + 100, row(4))
            wait("arrows", lambda: all(map(arrow_at, (1, 3, 6))))
            self.assertFalse(any(map(arrow_at, (2, 4, 5, 7, 8))))

            hand = shape(arrow, row(3))
            number = shape(arrow - 16, row(3))
            text = shape(left + 20, row(3))
            self.assertNotIn(hand, (number, text))
            self.assertNotEqual(shape(arrow, row(4)), hand)

            click(arrow, row(3))
            wait("fence hidden", lambda: shown(4) and shown(5) and not shown(6))
            marker = next(
                (
                    xpos
                    for xpos in range(left + 36, left + 100, 5)
                    if shape(xpos, row(3)) == hand
                ),
                None,
            )
            self.assertIsNotNone(marker)
            click(marker + 5, row(3))
            wait("fence shown", lambda: all(map(shown, (3, 4, 5, 6, 7, 8))))

            keys("ctrl+End", "Up", "ctrl+shift+bracketleft")
            wait("section hidden", lambda: shown(7) and not shown(8))
            keys("ctrl+shift+bracketleft")
            wait("title hidden", lambda: shown(2) and not shown(3))
            keys("ctrl+shift+bracketright")
            wait("inner fold kept", lambda: shown(7) and not shown(8))
            keys("ctrl+End", "x", "ctrl+z")
            check_draft("\n".join(lines))
            self.assertFalse(shown(8))
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
