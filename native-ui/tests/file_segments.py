"""Edit one page of a real 65 MiB text file on the isolated GPUI desktop."""

import unittest

import classic
from builtin_views import ProjectDesktop, file_row, text_at
from editor import clipboard, keys
from file_edit import error_message, toolbar
from flow import click, paste, screen, wait


def block(n):
    # Every MiB starts and ends on a line boundary. Distinct markers make
    # gaps, wrong-page navigation and accidentally repeated ranges visible.
    line = f"// block {n:02}\n".encode()
    return line + b"/" * (1024 - len(line) - 1) + b"\n" + (b"/" * 63 + b"\n") * 16368


def expect_line(expected):
    def matches():
        keys("ctrl+Home", "shift+End", "ctrl+c")
        return clipboard() == expected

    wait(f"copied {expected} from the active page", matches)


class Segments(ProjectDesktop):
    def setUp(self):
        super().setUp()
        with self.source.open("wb") as file:
            for n in range(65):
                file.write(block(n))

    def test_seek_bar_and_keyboard_navigation(self):
        with self.project_window():
            click(58, file_row(1))

            wait(
                "position bar", lambda: screen().getpixel((592, 164)) == classic.ACCENT
            )
            click(760, 164)  # Middle of the file
            expect_line("// block 32")
            for key, block_id in [
                ("Page_Up", 30),
                ("Page_Down", 32),
                ("End", 64),
                ("Home", 0),
            ]:
                keys(f"alt+{key}")
                expect_line(f"// block {block_id:02}")
            click(380, 380)

    def test_seek_edit_and_preserve_unloaded_pages(self):
        with self.project_window():
            click(58, file_row(1))
            wait("page navigation", lambda: text_at((910, 136, 928, 160)))
            clean = toolbar()
            expect_line("// block 00")
            click(919, 143)  # Last page
            expect_line("// block 64")
            click(602, 143)  # First page
            expect_line("// block 00")
            click(892, 143)  # Next page
            expect_line("// block 02")
            replacement = "// edited 中文"
            paste(replacement)
            wait("page has edits", lambda: toolbar() != clean)
            click(919, 143)
            wait("dirty page must be saved or discarded", error_message)
            expect_line(replacement)
            keys("ctrl+s")
            wait("save completed", lambda: toolbar() == clean, timeout=30)
            click(630, 143)  # Previous page
            expect_line("// block 00")
            click(380, 380)
        with self.source.open("rb") as file:
            for n in range(65):
                expected = block(n)
                if n == 2:
                    expected = expected.replace(b"// block 02", replacement.encode(), 1)
                self.assertEqual(file.read(len(expected)), expected)
            self.assertEqual(file.read(1), b"")


if __name__ == "__main__":
    unittest.main(verbosity=2)
