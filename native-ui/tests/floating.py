"""Switch panels over a real Bash and verify input while Sessions is docked."""

import os
import unittest
from contextlib import chdir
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
    def test_about_actions_target_the_original_workspace(self):
        self.shell()
        with self.window():
            parent = x("getwindowfocus")

            def about(*, search):
                x("key", "ctrl+comma")
                settings = settings_window(parent)
                x("windowmove", settings, 0, 0)
                if search:
                    x("key", "ctrl+f")
                    x("type", "documentation")
                    x("key", "Return")
                else:
                    x("key", "ctrl+9")
                wait(
                    "About shows the welcome logo",
                    lambda: count((255, 90, 95), (420, 248, 490, 318)) > 60,
                )

            about(search=False)
            click(490, 362)
            return_to_main(parent)
            title(f"Session {self.sid + 1}")
            self.addCleanup(self.api.call, "close", id=self.sid + 1)
            about(search=True)
            click(641, 362)
            return_to_main(parent)
            title("Sessions")
            self.assertEqual(len(self.api.call("list")["sessions"]), 2)

    def test_dragging_panels_keeps_both_docks_and_live_output(self):
        fd = self.output_trigger()
        self.enterContext(chdir(Path.home()))
        self.start(
            "sh",
            "-c",
            r"""
            exec 3<"$HOME/trigger"
            while read color <&3; do
                printf '\033[H\033[48;5;%sm              \033[0m' "$color"
            done""",
        )
        with self.window():
            parent = x("getwindowfocus")
            x("key", "ctrl+shift+o")
            title("Sessions")
            x("mousemove", 316, 69, "click", 3, "key", "Home", "Return")
            wait(
                "Sessions moved right",
                lambda: (
                    screen().crop((595, 60, 670, 77)).getchannel("G").getextrema()[1]
                    > 170
                ),
            )
            click(390, 360)
            x("key", "ctrl+shift+b")
            wait("two docks and a terminal", lambda: self.frame()["cols"] == 20)
            click(415, 360)
            os.write(fd, b"9\n")
            wait("red stripe", lambda: screen().getpixel((432, 72))[0] > 220)
            x("key", "ctrl+shift+p")
            title("Command palette")
            wait(
                "palette painted", lambda: screen().getpixel((470, 150)) == (47, 47, 47)
            )
            before = screen()
            for rect in [(9, 60, 55, 80), (594, 60, 674, 80)]:
                self.assertGreater(
                    before.crop(rect).getchannel("G").getextrema()[1], 120
                )
            os.write(fd, b"10\n")
            wait(
                "live output behind palette",
                lambda: screen().getpixel((432, 72))[1] > 145,
            )
            x(
                "mousemove",
                470,
                158,
                "mousedown",
                1,
                "sleep",
                0.1,
                "mousemove",
                570,
                248,
                "sleep",
                0.2,
                "mouseup",
                1,
            )
            wait("moved palette", lambda: screen().getpixel((570, 240)) == (47, 47, 47))
            self.assertEqual(visible_windows(parent), [parent])
            click(20, 69)
            title("Command palette")
            x("key", "Escape")
            title(f"Session {self.sid}")
            self.assertEqual(self.frame()["cols"], 20)

            click(681, 675)
            title("Sessions")
            for key, label in [("Delete", "End session"), ("alt+Delete", "End all")]:
                x("key", key)
                title(label)
                wait(
                    "end confirmation",
                    lambda: count((67, 39, 51), (480, 400, 720, 590)) > 700,
                )
                image = screen()
                for rect in [(9, 60, 55, 80), (594, 60, 674, 80)]:
                    self.assertGreater(
                        image.crop(rect).getchannel("G").getextrema()[1], 120
                    )
                self.assertGreater(image.getpixel((432, 72))[1], 145)
                x("key", "Escape")
                title("Sessions")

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
