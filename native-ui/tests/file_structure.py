"""Editor decorations in real GPUI layouts, including the virtualized viewport."""

import unittest

from builtin_views import ProjectDesktop, file_row, text_at
from editor import clipboard, keys
from flow import click, count, screen, wait

PAIR = (30, 64, 94)  # GladTerm editor selection background.


class FileStructure(ProjectDesktop):
    def open_source(self):
        click(58, file_row(1))
        wait("first source line", lambda: text_at((625, 140, 815, 164)))

    def test_pair_ignores_strings_and_comments_and_follows_undo(self):
        source = 'fn main() {\n    let x = "}"; // }\n    f(x);\n}'
        self.source.write_text(source)
        with self.project_window():
            self.open_source()

            def paired():
                return (
                    count(PAIR, (625, 140, 860, 164)) > 40
                    and count(PAIR, (625, 205, 710, 227)) > 40
                    and not count(PAIR, (625, 165, 910, 204))
                )

            keys("End")
            wait("matching outer braces", paired)
            keys("ctrl+End", "BackSpace", "ctrl+Home", "End")
            wait(
                "deleting the closer removes both marks",
                lambda: not count(PAIR, (625, 139, 910, 228)),
            )
            keys("ctrl+z")
            wait("undo restores the matched braces", paired)
            self.assertEqual(self.source.read_text(), source)
            click(380, 380)

    def test_wide_pair_on_different_wrapped_rows_of_a_large_file(self):
        source = "// filler\n" * 17000 + "门（" + "x" * 75 + "）"
        self.source.write_text(source)
        with self.project_window():
            self.open_source()
            keys("ctrl+End")

            def separate_rows():
                area = screen().crop((625, 143, 938, 840))
                pixels = area.load()
                rows = [
                    y
                    for y in range(area.height)
                    if any(pixels[x, y] == PAIR for x in range(area.width))
                ]
                return rows and rows[-1] - rows[0] > 28

            wait("both full-width brackets on separate soft wraps", separate_rows)
            keys("shift+Left", "ctrl+c")
            wait("one original character selected", lambda: clipboard() == "）")
            self.assertEqual(self.source.read_text(), source)
            click(380, 380)

    def test_nested_guides_follow_real_indentation(self):
        self.source.write_text("fn main() {\n    first();\n        second();\n}")
        with self.project_window():
            self.open_source()

            def guides(frame, top):
                # The editor draws one continuous one-pixel stroke per level.
                background = frame.getpixel((885, top))
                return {
                    x
                    for x in range(622, 690)
                    if frame.getpixel((x, top)) != background
                    and frame.crop((x, top, x + 1, top + 16)).getcolors(1)
                }

            def nested():
                frame = screen()
                outer = guides(frame, 167)
                inner = guides(frame, 188)
                return len(outer) == 1 and len(inner) == 2 and outer < inner

            wait("outer and inner levels", nested)
            keys("Down", "Home", "shift+End", "BackSpace", "ctrl+Home")
            wait("no guide on the emptied row", lambda: not guides(screen(), 167))
            keys("ctrl+z", "ctrl+Home")
            wait("guides restored", nested)
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
