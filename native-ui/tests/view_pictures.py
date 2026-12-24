"""Save a whole file or Git diff as one picture from the Tools menu."""

import subprocess as sp
import unittest
from pathlib import Path

from builtin_views import ProjectDesktop, click, committed_row, open_row, text_at
from editor import keys
from flow import capture, wait, x
from PIL import Image

SHOTS = Path.home() / "Pictures/GladTerm"
LINES = 200


def git(*args):
    user = ("-c", "user.name=Demo", "-c", "user.email=demo@example.org")
    sp.run(["git", *user, *args], check=True)


class ViewPictures(ProjectDesktop):
    def save(self, name, *move):
        """Tools, Screenshot, All scrollback, then a view. The current one is first."""
        before = set(SHOTS.glob("*.png"))
        keys("ctrl+shift+j", "Right", "Down", "Right", *move)
        x("sleep", 0.3)
        capture(f"view-pictures-{name}")
        keys("Return")
        path = wait("PNG", lambda: next(iter(set(SHOTS.glob("*.png")) - before), None))
        with Image.open(path) as picture:
            picture.load()
            return picture.convert("RGB")

    def test_editor_saves_the_whole_text_or_the_selected_lines(self):
        self.source.write_text("".join(f"let v{i} = {i};\n" for i in range(LINES)))
        with self.project_window():
            open_row(142, 1)
            wait("opened", lambda: text_at((625, 140, 900, 164)))
            x("sleep", 0.5)
            whole = self.save("editor")
            row = whole.height / (LINES + 1)
            self.assertTrue(12 < row < 40, whole.size)
            keys("ctrl+Home", *["shift+Down"] * 2, "shift+End")
            lines = self.save("selection")
            self.assertAlmostEqual(lines.height / row, 3, delta=1)
            click(380, 380)

    def test_git_saves_the_whole_diff(self):
        git("init", "-qb", "main")
        self.source.write_text("one\n")
        git("add", ".")
        git("commit", "-qm", "Base")
        self.source.write_text("".join(f"added {i}\n" for i in range(LINES)))
        git("commit", "-qam", "Add lines")
        with self.project_window():
            keys("ctrl+shift+g")
            wait("history", lambda: text_at((10, 738, 215, 783)))
            click(96, 709)
            wait("patch", committed_row)
            diff = self.save("git", "Down")
            self.assertGreater(diff.height, LINES * 12)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
