"""Discard shared terminal history from the desktop while a raw PTY stays live."""

import unittest
from contextlib import closing
from pathlib import Path

from daily import copied, title
from flow import SOCKET, Connection, Desktop, wait, x
from forms import paste
from quick_select import highlighted
from workspace import send


class Scrollback(Desktop):
    def test_controller_clears_earlier_rows_but_preserves_screen_and_input(self):
        received = Path.home() / "received"
        self.start(
            "sh",
            "-ec",
            """
            echo marker-old
            seq 1 101
            echo marker-live
            stty raw -echo
            exec tee received >/dev/null
            """,
        )
        wait("history", lambda: received.exists() and self.frame()["history"] > 40)
        with self.assertRaisesRegex(ValueError, "Take control"):
            self.api.call("clear_scrollback", id=self.sid)
        with closing(Connection(SOCKET)) as observer:
            observer.call("watch", id=self.sid)
            with self.assertRaisesRegex(ValueError, "Read only"):
                observer.call("clear_scrollback", id=self.sid)

        with self.window():
            with self.assertRaisesRegex(ValueError, "already controlled"):
                self.api.call("clear_scrollback", id=self.sid)
            live = self.frame()
            x("key", "shift+Home")
            wait("oldest row", lambda: self.raw().startswith("marker-old"))
            x("key", "ctrl+shift+p")
            title("Command palette")
            send("clear scrollback")
            title(f"Session {self.sid}")
            wait("cleared history", lambda: self.frame()["history"] == 0)
            after = self.frame()
            self.assertEqual(after["offset"], 0)
            self.assertEqual(after["lines"], live["lines"])
            self.assertEqual(after["cursor"], live["cursor"])

            x("key", "ctrl+shift+f")
            title("Find")
            paste("marker-live")
            wait("live row found", highlighted)
            copied("marker-live")
            x("key", "ctrl+a")
            paste("marker-old")
            wait("discarded row absent", lambda: not highlighted())
            x("key", "Escape")
            title(f"Session {self.sid}")
            x("key", "x")
            wait("input resumed", lambda: received.read_bytes())
            self.assertEqual(received.read_bytes(), b"x")


if __name__ == "__main__":
    unittest.main()
