"""Export a scrolled grid and compare it with the same rows in the full PNG."""

import os
import shutil
import unittest
from pathlib import Path

from flow import ROOT, Desktop, capture, screen, wait, x
from PIL import Image


class Screenshot(Desktop):
    def test_scrolled_view_matches_colored_rows_in_full_image(self):
        self.start(
            "python3",
            "-c",
            r"""
for i in range(310):
    print(f"\033[48;2;12;58;83m row {i:03d} \033[m  中文  \033[38;2;255;89;42m┌──┐\033[m   Hello")
print("\033[48;2;81;127;63m done \033[m",flush=True)
input()
""",
        )
        wait("output", lambda: "done" in self.raw())
        folder = Path.home() / "Pictures/GladTerm"
        with self.window():
            x("mousemove", 230, 160, "click", 4)
            wait("scroll up", lambda: self.frame()["offset"] > 0)
            frame = self.frame()
            self.assertGreater(frame["history"], 256)
            x("keydown", "Shift", "click", 3, "keyup", "Shift")
            wait("terminal menu", lambda: screen().getpixel((520, 200)) != (0, 0, 0))
            capture("screenshot-menu")
            x("key", "End", "Up", "Return")
            visible = wait("visible PNG", lambda: next(folder.glob("*.png"), None))
            x("click", 3, "key", "End", "Return")
            full = wait(
                "scrollback PNG",
                lambda: next((p for p in folder.glob("*.png") if p != visible), None),
            )
            self.assertEqual(full.stat().st_mode & 0o777, 0o600)
            self.assertEqual(self.frame()["offset"], frame["offset"])
            self.assertEqual(self.frame()["seq"], frame["seq"])
            with Image.open(visible) as view, Image.open(full) as all_rows:
                h = view.height // frame["rows"]
                y = (frame["history"] - frame["offset"]) * h
                self.assertEqual(
                    all_rows.size, (view.width, h * (frame["history"] + frame["rows"]))
                )
                self.assertEqual(
                    view.tobytes(),
                    all_rows.crop((0, y, view.width, y + view.height)).tobytes(),
                )
                self.assertEqual(all_rows.getpixel((1, 1)), (12, 58, 83))
                self.assertIn(
                    (255, 89, 42),
                    [c for _, c in view.crop((0, 0, view.width, h)).getcolors(65536)],
                )
                self.assertGreater(
                    len(view.crop((0, 0, view.width, h)).getcolors(65536)), 12
                )
                self.assertEqual(
                    all_rows.getpixel((1, all_rows.height - 2 * h)), (81, 127, 63)
                )
            if os.getenv("GLADTERM_CAPTURE"):
                for src, name in [(visible, "visible"), (full, "scrollback")]:
                    shutil.copy(src, ROOT / "native-ui/target" / f"terminal-{name}.png")


if __name__ == "__main__":
    unittest.main()
