"""Fold actual files, then select, search and edit using original coordinates."""

import json
import unittest
from pathlib import Path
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


def row_y(row):
    """The center of a visible row, from 1."""
    return 135 + row * 20


def keyword(row):
    """Whether the text in a row has the color of a keyword."""
    y = row_y(row)
    colors = screen().crop((640, y - 9, 900, y + 9)).getcolors(10000)
    # Only the red of keywords passes. Font smoothing tints other text less.
    return sum(n for n, (red, green, _) in colors if red > green + 100) > 20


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

    def test_typing_in_colors_beyond_the_highlighted_window(self):
        # The visible lines after the fold start beyond the first 128 KiB. An
        # edit there moves the window over all of them.
        body = "    work();\n" * 12000
        after = "".join(f"fn a{i:03}() {{}} // 中文中\n" for i in range(400))
        source = f"fn main() {{\n{body}}}\n{after}"
        self.assertGreater(len(source[: source.index("fn a")]), 128 * 1024)
        self.assertLess(len(source.encode()), 220 * 1024)
        self.source.write_text(source)
        with self.project_window():
            open_row(58, 1)
            click(arrow_x(), 155)

            def colored():
                # The first edit can scroll by one row.
                return sum(map(keyword, range(4, 15)))

            wait("colors far down", lambda: colored() == 11)
            click(850, row_y(5))
            keys("Home", "x")
            wait("one keyword less", lambda: colored() == 10)
            keys("ctrl+z")
            wait("undone", lambda: colored() == 11)
            keys("x", "ctrl+s")
            expected = source.replace("fn a002", "xfn a002")
            wait("saved", lambda: self.source.read_text() == expected)
            click(380, 380)

    def test_fold_all_colors_headers_across_a_large_file(self):
        config = Path.home() / ".config/gladterm/keys.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps({"editor.fold_all": "ctrl-alt-j"}))
        self.addCleanup(config.unlink)
        body = "    work();\n" * 1700
        self.source.write_text(f"fn main() {{\n{body}}}\n" * 30)
        with self.project_window():
            open_row(58, 1)
            arrow_x()
            keys("ctrl+alt+j")
            # Every second row is a header, 20 KB after the one before it.
            headers = range(1, 26, 2)
            wait("colored headers", lambda: all(map(keyword, headers)))
            self.assertFalse(any(map(keyword, range(2, 26, 2))))
            click(380, 380)

    def test_markdown_headings_fences_marker_and_keys(self):
        lines = ["# Title", "", "```sh", "# text", "```", "## 二", "text", "# End"]
        self.source.with_name("a.md").write_text("\n".join(lines))
        display = open_display()

        def shape(xpos, ypos):
            x("mousemove", xpos, ypos)
            sleep(0.3)
            return cursor(display)

        with self.project_window():
            open_row(58, 1)
            arrow = arrow_x()
            left = arrow + 18

            def shown(number):
                y = row_y(number)
                return text_at((left, y - 9, left + 150, y + 9))

            def arrow_at(number):
                y = row_y(number)
                return text_at((arrow - 7, y - 6, arrow + 7, y + 6))

            x("mousemove", left + 100, row_y(4))
            wait("arrows", lambda: all(map(arrow_at, (1, 3, 6))))
            self.assertFalse(any(map(arrow_at, (2, 4, 5, 7, 8))))

            text = shape(left + 20, row_y(3))
            x("mousemove", arrow, row_y(3))
            wait("hand", lambda: cursor(display) != text)
            hand = cursor(display)
            x("mousemove", arrow - 16, row_y(3))
            wait("no hand over the number", lambda: cursor(display) != hand)
            number = cursor(display)
            self.assertNotIn(hand, (number, text))
            self.assertNotEqual(shape(arrow, row_y(4)), hand)

            click(arrow, row_y(3))
            wait("fence hidden", lambda: shown(6) and not shown(7))
            marker = next(
                (
                    xpos
                    for xpos in range(left + 36, left + 100, 5)
                    if shape(xpos, row_y(3)) == hand
                ),
                None,
            )
            self.assertIsNotNone(marker)
            click(marker + 5, row_y(3))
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
