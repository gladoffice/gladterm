"""Open and edit a TypeScript file, checking actual GPUI text colors."""

import os
import unittest

from builtin_views import ProjectDesktop, file_row
from editor import keys
from file_edit import paste
from flow import click, count, wait


class CodeSyntax(ProjectDesktop):
    def test_editing_typescript_recolors_the_changed_text(self):
        path = self.source.with_suffix(".ts")
        self.source.rename(path)
        path.write_text('export const name = "你好";\n')
        area = (585, 124, 924, 188)
        with self.project_window():
            click(58, file_row(1))
            wait("TypeScript keyword", lambda: count((212, 173, 255), area) > 5)
            paste("// modified comment")
            wait("comment highlighted", lambda: count((145, 163, 186), area) > 5)
            keys("ctrl+s")
            wait("saved replacement", lambda: path.read_text() == "// modified comment")
            click(380, 380)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main()
