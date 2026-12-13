"""Linux PRIMARY and CLIPBOARD are independent. Never paste an implicit Enter."""

import subprocess as sp
import unittest
from pathlib import Path

from flow import Desktop, wait, x


def put(selection, text):
    sp.run(["xclip", "-selection", selection, "-i"], input=text.encode(), check=True)


def primary():
    return sp.check_output(["xclip", "-selection", "primary", "-o"], timeout=3).decode()


class Primary(Desktop):
    def test_motion_reports_cells_not_pixels(self):
        path = Path.home() / "motion"
        self.start(
            "sh",
            "-ec",
            r"""
            stty raw -echo
            : >motion
            printf '\033[?1003h\033[?1006h'
            exec tee motion >/dev/null
        """,
        )
        wait("motion reporting", lambda: "mouse_motion" in self.frame()["modes"])
        with self.window():
            # Nine pixels per column. Keep crossing the same two cells.
            for col in (21, 22, 23, 24, 30, 31, 32, 24):
                x("mousemove", col, 72, "sleep", "0.035")
            x("key", "z")
            wait("motion followed by typing", lambda: path.read_bytes().endswith(b"z"))
            start = b"\x1b[<35;1;1M"
            reports = path.read_bytes()
            self.assertEqual(
                reports[reports.index(start) :], start + b"\x1b[<35;2;1M" + start + b"z"
            )

    def test_select_then_paste_without_sharing_the_regular_clipboard(self):
        path = Path.home() / "bytes"
        self.start(
            "sh",
            "-ec",
            r"""
            stty raw -echo
            : >bytes
            printf '\033[?2004h中hello world'
            exec tee bytes
        """,
        )
        wait("ready", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            put("clipboard", "private")
            put("primary", "before")
            x("mousemove", 54, 72, "click", "--repeat", 2, "--delay", 55, 1)
            wait(
                "copy selected Unicode word to PRIMARY", lambda: primary() == "中hello"
            )
            x("key", "shift+Insert")
            first = b"\x1b[200~" + "中hello".encode() + b"\x1b[201~"
            wait("Shift Insert", lambda: path.read_bytes() == first)
            put("primary", "second")
            x("click", 2)
            both = first + b"\x1b[200~second\x1b[201~"
            wait("middle button", lambda: path.read_bytes() == both)
            self.assertEqual(
                sp.check_output(["xclip", "-selection", "clipboard", "-o"]), b"private"
            )
            put("primary", "\x1b[201~\n")
            x("click", 2)
            x("key", "ctrl+3", "ctrl+4", "ctrl+5", "ctrl+6", "ctrl+7", "ctrl+8")
            wait(
                "no injected Enter",
                lambda: path.read_bytes() == both + bytes([27, 28, 29, 30, 31, 127]),
            )

    def test_terminal_mouse_reporting_owns_middle_click(self):
        path = Path.home() / "bytes"
        self.start(
            "sh",
            "-ec",
            r"""
            stty raw -echo
            : >bytes
            printf '\033[?1000h\033[?1006h'
            exec tee bytes
        """,
        )
        wait("mouse", lambda: "sgr_mouse" in self.frame()["modes"])
        with self.window():
            put("primary", "never paste")
            x("mousemove", 24, 72, "click", 2)
            wait("SGR click and release", lambda: path.read_bytes().endswith(b"m"))
            self.assertEqual(path.read_bytes(), b"\x1b[<1;1;1M\x1b[<1;1;1m")


if __name__ == "__main__":
    unittest.main(verbosity=2)
