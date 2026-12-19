"""Switch panels over a real Bash and verify input while Sessions is docked."""

import unittest
from pathlib import Path

from daily import title
from flow import (
    Desktop,
    click,
    count,
    return_to_main,
    screen,
    settings_window,
    visible_windows,
    wait,
    x,
)
from workspace import palette, send


class FloatingPanels(Desktop):
    def test_palette_uses_surviving_tab_after_ending_current_session(self):
        def end_new_tab_and_open_palette(sid):
            x("key", "ctrl+shift+t")
            title(f"Session {sid}")
            x("key", "ctrl+shift+o")
            title("Sessions")
            x("key", "Delete")
            title("End session")
            x("key", "y")
            title("Sessions")
            x("key", "ctrl+shift+p")
            title("Command palette")

        self.shell()
        with self.window():
            end_new_tab_and_open_palette(self.sid + 1)
            x("key", "Escape")
            title(f"Session {self.sid}")
            x("key", "ctrl+shift+o")
            title("Sessions")
            x("key", "Escape")
            title(f"Session {self.sid}")
            palette(x("getwindowfocus"), "pane.split_right", f"Session {self.sid + 2}")
            self.addCleanup(self.api.call, "close", id=self.sid + 2)
            wait(
                "original shell fills the left pane", lambda: self.frame()["cols"] == 53
            )

            end_new_tab_and_open_palette(self.sid + 3)
            send("pane.next")
            title(f"Session {self.sid}")
            x("type", "echo $((7*8))")
            x("key", "Return")
            wait("left pane receives input", lambda: "\n56\n" in self.raw())

    def test_logo_opens_one_independent_window_and_keeps_drafts(self):
        self.shell()
        with self.window():
            parent = x("getwindowfocus")
            original = x("getwindowgeometry", parent)
            click(332, 26)
            title("Command palette")
            x("key", "Escape")
            title(f"Session {self.sid}")
            click(28, 26)
            child = settings_window(parent, "GladTerm · Settings")
            self.assertNotEqual(child, parent)
            x("windowmove", child, 180, 120, "windowsize", child, 1140, 898)
            wait("larger settings", lambda: "1140x898" in x("getwindowgeometry", child))
            x("key", "alt+4", "ctrl+4")
            x("type", "draft-acp")
            x("key", "ctrl+6")
            title("Plugins")
            x("windowraise", parent, "windowfocus", parent)
            send("echo $((7*9))")
            wait("independent terminal input", lambda: "\n63\n" in self.raw())
            self.assertEqual(original, x("getwindowgeometry", parent))
            x("key", "ctrl+shift+h")
            self.assertEqual(settings_window(parent, "GladTerm · Hosts"), child)
            self.assertCountEqual(visible_windows(parent), [parent, child])
            x("key", "ctrl+4", "ctrl+a", "ctrl+c")
            from editor import clipboard

            wait("preserved ACP draft", lambda: clipboard() == "draft-acp")
            x("key", "ctrl+1", "ctrl+s")
            return_to_main(parent)
            wait(
                "light palette was saved",
                lambda: count((255, 255, 255), (422, 95, 887, 750)) > 150000,
            )
            send("echo $((3*14))")
            wait("same terminal", lambda: "\n42\n" in self.raw())
        (Path.home() / ".config/gladterm/settings.json").unlink()

    def test_sessions_preserves_visible_terminal_and_blocks_pty_input(self):
        received = Path.home() / "keypress"
        self.start(
            "bash",
            "--noprofile",
            "--norc",
            "-c",
            r"""
            printf '\033[48;2;240;54;74m                    \033[0m\r\n'
            printf 'Waiting for one key in Bash.\r\n\033[?1000h\033[?1006h'
            IFS= read -rsn1 answer
            printf '%s' "$answer" > "$HOME/keypress"
            printf '\033[?1000l\033[?1006l'
            exec bash --noprofile --norc -i
            """,
        )
        with self.window():

            def stripe():
                return screen().getpixel((34, 72))

            wait("red terminal stripe", lambda: stripe() == (240, 54, 74))
            x("key", "ctrl+shift+o")
            title("Sessions")
            wait(
                "Sessions takes space beside the terminal",
                lambda: (
                    self.frame()["cols"] < 112
                    and stripe() != (240, 54, 74)
                    and screen().getpixel((420, 72)) == (240, 54, 74)
                ),
            )
            x("key", "Down", "Up")
            title("Sessions")
            self.assertFalse(received.exists())
            x(
                "mousemove", 316, 69, "click", 3, "key", "Home", "Return"
            )  # Move Sessions to the right dock.
            title("Sessions")
            wait(
                "terminal returns to the left without hiding Sessions",
                lambda: self.frame()["cols"] < 112 and stripe() == (240, 54, 74),
            )
            self.assertFalse(received.exists())
            x("key", "Escape")
            title(f"Session {self.sid}")
            wait(
                "terminal fills window",
                lambda: self.frame()["cols"] == 112 and stripe() == (240, 54, 74),
            )
            x("key", "a")
            wait("first byte reached Bash", received.exists)
            self.assertEqual(received.read_bytes(), b"a")
            wait("interactive Bash", lambda: "bracketed" in self.frame()["modes"])
            x("type", "echo $((7*9))")
            x("key", "Return")
            wait("same terminal accepts commands", lambda: "\n63\n" in self.raw())


if __name__ == "__main__":
    unittest.main()
