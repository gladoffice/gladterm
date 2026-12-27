"""Follow diagnostic references from a live local PTY into the built-in editor."""

import os
import unittest

import classic
from builtin_views import ProjectDesktop, text_at
from crash import window
from editor import keys
from flow import CLI, click, count, editor_at_right, screen, wait, x
from hosts import local_service


def follow(y):
    x("keydown", "Control_L", "mousemove", 45, y, "click", 1, "keyup", "Control_L")


class TerminalLocations(ProjectDesktop):
    def test_ctrl_click_resolves_live_directory_and_opens_exact_line(self):
        # The process changes directory after launch. A terminal-reported
        # directory must not override its actual local working directory.
        self.source.write_text("fn main() {\n    let x = 1;\n}\n")
        cli = [
            CLI[0],
            "open",
            "--",
            "/bin/sh",
            "-ec",
            r"""
            cd src
            stty raw -echo
            printf '\033]7;file://localhost/incorrect\007'
            printf 'main.rs:2:5: warning\r\n%s/main.rs#L3\r\n' "$PWD"
            exec tee "$HOME/received"
            """,
        ]
        with local_service(), window(cli=cli):
            wait(
                "diagnostics",
                lambda: self.received.exists() and text_at((21, 64, 86, 82)),
            )
            follow(72)
            editor_at_right()
            wait("source editor", lambda: count(classic.FUNCTION, (500, 139, 780, 165)))
            keys("x", "ctrl+s")
            wait("exact column", lambda: "    xlet x = 1;" in self.source.read_text())
            click(120, 310)
            follow(90)
            wait(
                "third line",
                lambda: screen().getpixel((930, 197)) == classic.CURRENT_LINE,
            )
            keys("y", "ctrl+s")
            wait("absolute reference", lambda: self.source.read_text().endswith("y}\n"))
            self.assertEqual(self.received.read_bytes(), b"")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main(verbosity=2)
