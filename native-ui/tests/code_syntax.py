"""Open and edit a TypeScript file, checking actual GPUI text colors."""

import os
import unittest

import classic
from builtin_views import ProjectDesktop, open_row
from editor import check_draft, keys
from file_edit import paste
from flow import click, count, screen, wait


class CodeSyntax(ProjectDesktop):
    def test_select_text_then_auto_restores_rust_colors_and_keeps_edits(self):
        area = (585, 136, 924, 360)

        def keywords():
            return count(classic.KEYWORD, area)

        with self.project_window():
            open_row(58, 1)
            wait("Rust syntax", lambda: keywords() > 5)
            changed = 'fn edited() { let greeting = "你好"; }'
            before = screen().crop(area).tobytes()
            paste(changed)
            wait(
                "Rust keywords after editing",
                lambda: screen().crop(area).tobytes() != before and keywords() > 5,
            )
            keys("ctrl+shift+y", "t", "e", "x", "t", "Return")
            wait("plain text without Rust colors", lambda: keywords() == 0)
            keys("ctrl+shift+y", "Return")
            wait("automatic Rust colors", lambda: keywords() > 5)
            check_draft(changed)
            keys("ctrl+s")
            wait("saved edits", lambda: self.source.read_text() == changed)
            click(380, 380)

    def test_editing_typescript_recolors_the_changed_text(self):
        path = self.source.with_suffix(".ts")
        self.source.rename(path)
        path.write_text('export const name = "你好";\n')
        area = (585, 136, 924, 188)
        with self.project_window():
            open_row(58, 1)
            wait("TypeScript keyword", lambda: count(classic.KEYWORD, area) > 5)
            paste("// modified comment")
            wait("comment highlighted", lambda: count(classic.COMMENT, area) > 5)
            keys("ctrl+s")
            wait("saved replacement", lambda: path.read_text() == "// modified comment")
            click(380, 380)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main()
