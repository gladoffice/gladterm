"""Copy individual items from real scrollback without sending them to the PTY."""

import unittest
from pathlib import Path

from daily import copied, title
from editor import clipboard
from flow import Desktop, capture, count, wait, x
from forms import paste


def highlighted():
    return count((101, 80, 43), (40, 100, 905, 740)) > 250


class QuickSelect(Desktop):
    def test_enter_while_watching_copies_only_the_path(self):
        self.start("sh", "-ec", "echo 'Compiled src/app.rs:18'; seq 1 101; exec cat")
        wait("scrollback", lambda: self.frame()["history"] > 40)
        with self.window("--watch"):
            before = self.frame()
            x("key", "ctrl+shift+f")
            title("Find")
            x("key", "alt+q")
            wait("path ready", highlighted)
            x("key", "Return")
            wait("path copied", lambda: clipboard() == "src/app.rs")
            title("Find")
            x("key", "Escape")
            title(f"Watching {self.sid}")
            self.assertEqual(self.frame(), before)

    def test_quick_select_copies_one_item_and_find_still_copies_the_line(self):
        url = "https://example.org/build/42?mode=all#summary"
        commit = "ab37d12"
        path = "src/中文/main.rs"
        line = f"Build ({url}), commit {commit} at {path}:23:5"
        received = Path.home() / "received"
        self.start(
            "sh",
            "-ec",
            r"""
            printf '%s\n' "$1"
            seq 1 101
            stty raw -echo
            exec tee received >/dev/null
            """,
            "report",
            line,
        )
        wait(
            "report in scrollback",
            lambda: received.exists() and self.frame()["history"] > 40,
        )
        with self.window():
            before = self.frame()
            x("key", "ctrl+shift+f")
            title("Find")
            x("key", "alt+q")
            wait("highlighted items", highlighted)
            capture("quick-select")
            copied(url)
            x("key", "Down", "Return")
            wait("commit ID from the same line", lambda: clipboard() == commit)
            title("Find")
            paste("missing")
            wait("no matching items", lambda: not highlighted())
            x("key", "ctrl+a")
            paste("main.rs")
            wait("matching path", highlighted)
            copied(path)
            x("key", "alt+q")
            copied(line)
            x("key", "Escape")
            title(f"Session {self.sid}")
            self.assertEqual(self.frame(), before)
            x("key", "x")
            wait("terminal input resumed", lambda: received.read_bytes())
            self.assertEqual(received.read_bytes(), b"x")


if __name__ == "__main__":
    unittest.main()
