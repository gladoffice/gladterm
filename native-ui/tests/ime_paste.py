"""Verify CJK clipboard data and the next typed key at a real X11 PTY."""

import unittest
from pathlib import Path

from flow import Desktop, wait, x
from primary import put


class Paste(Desktop):
    def test_multiline_without_enter(self):
        path = Path.home() / "paste"
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            : >paste
            printf '\033[?2004h'
            exec tee paste >/dev/null""",
        )
        wait("bracketed mode", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            put("clipboard", "甲\r\n乙")
            x("key", "ctrl+shift+v")
            paste = "\x1b[200~甲\n乙\x1b[201~".encode()
            wait("bracketed CJK", lambda: path.read_bytes() == paste)
            x("key", "z")
            wait("typing resumed", lambda: path.read_bytes().endswith(b"z"))
            self.assertEqual(path.read_bytes(), paste + b"z")


if __name__ == "__main__":
    unittest.main()
