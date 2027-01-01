"""Linux PRIMARY and CLIPBOARD are independent. Never paste an implicit Enter."""

import base64
import os
import subprocess as sp
import threading
import unittest
from pathlib import Path
from time import sleep

import classic
from editor import clipboard, keys
from flow import Desktop, count, return_to_main, settings_window, wait, x


def put(selection, text):
    sp.run(["xclip", "-selection", selection, "-i"], input=text.encode(), check=True)


def primary():
    return sp.check_output(["xclip", "-selection", "primary", "-o"], timeout=3).decode()


class Primary(Desktop):
    def test_settings_menu_does_not_submit_search_or_close_the_window(self):
        self.shell()
        with self.window():
            parent = x("getwindowfocus")
            keys("ctrl+comma")
            settings_window(parent)
            keys("ctrl+f")
            put("clipboard", "Fonts")
            # Nobody presses a key in the few milliseconds before the menu is there.
            x("mousemove", 57, 196, "click", 3, "sleep", 0.3)
            keys("Home", "Return", "ctrl+a")
            put("clipboard", "untouched")
            x("click", 3, "sleep", 0.3)
            keys("Down", "Down", "Return")
            wait("copy from the search field", lambda: clipboard() == "Fonts")
            x("click", 3, "sleep", 0.3)
            keys("Escape")
            put("clipboard", "again")
            keys("ctrl+c")
            wait("selection survives dismissal", lambda: clipboard() == "Fonts")
            keys("Escape", "Escape")
            return_to_main(parent)

    def test_context_menu_navigation_only_pastes_the_chosen_text(self):
        path = Path.home() / "menu-keys"
        self.start(
            "sh",
            "-ec",
            r"""
            stty raw -echo
            : >menu-keys
            printf '\033[?2004h'
            exec tee menu-keys >/dev/null
            """,
        )
        wait("bracketed paste", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            put("clipboard", "中文")
            paste = b"\x1b[200~" + "中文".encode() + b"\x1b[201~"
            x("mousemove", 130, 115, "click", 3)
            # No default Enter action. Down must skip the disabled Copy.
            x("key", "Return", "Down", "Return")
            wait("paste without menu keystrokes", lambda: path.read_bytes() == paste)
            x("click", 3, "key", "ctrl+shift+v")
            wait("paste shortcut", lambda: path.read_bytes() == paste * 2)
            x("click", 3, "key", "End", "Home", "Up", "Escape", "z")
            wait("typing after dismissal", lambda: path.read_bytes().endswith(b"z"))
            self.assertEqual(path.read_bytes(), paste * 2 + b"z")
            # A held Return chooses once. Its repeats would run a command line.
            x("click", 3, "key", "Down")
            x("keydown", "Return", "sleep", 1.5, "keyup", "Return", "key", "y")
            wait("typing after a held key", lambda: path.read_bytes().endswith(b"y"))
            self.assertEqual(path.read_bytes(), paste * 2 + b"z" + paste + b"y")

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
            # Eight pixels per column. Keep crossing the same two cells.
            for col in (21, 22, 23, 24, 30, 31, 32, 24):
                x("mousemove", col, 72, "sleep", "0.035")
            x("key", "z")
            wait("motion followed by typing", lambda: path.read_bytes().endswith(b"z"))
            start = b"\x1b[<35;1;1M"
            reports = path.read_bytes()
            self.assertEqual(
                reports[reports.index(start) :], start + b"\x1b[<35;2;1M" + start + b"z"
            )

    def test_scrollback_keeps_mouse_selection_and_wheel_local(self):
        path = Path.home() / "reports"
        self.start(
            "sh",
            "-ec",
            r"""
            printf '\033[48;2;255;0;0molder\033[m\n'
            seq 1 101
            stty raw -echo
            : >reports
            printf '\033[?1003h\033[?1006h'
            exec tee reports >/dev/null
            """,
        )
        wait("motion reporting", lambda: "mouse_motion" in self.frame()["modes"])
        with self.window():
            put("primary", "before")
            x("key", "shift+Home")
            wait(
                "oldest row painted", lambda: count((255, 0, 0), (20, 64, 65, 83)) > 200
            )
            oldest = self.frame()["offset"]
            before = path.read_bytes()
            x("mousemove", 24, 72, "click", "--repeat", 2, "--delay", 55, 1)
            wait("selected history word", lambda: primary() == "older")
            x("click", 5)
            wait(
                "scrolled through history", lambda: 0 < self.frame()["offset"] < oldest
            )
            put("clipboard", "unrelated")
            x("key", "ctrl+shift+c")
            wait("offscreen word still selected", lambda: clipboard() == "older")
            x("mousemove", 1200, 980, "key", "z")
            wait("typing resumed", lambda: path.read_bytes().endswith(b"z"))
            self.assertEqual(path.read_bytes(), before + b"z")
            self.assertEqual(self.frame()["offset"], 0)

    def test_right_click_copies_then_pastes_and_shift_opens_menu(self):
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)
        path = Path.home() / "pasted"
        self.start(
            "sh",
            "-ec",
            r"""
            stty raw -echo
            : >pasted
            printf '\033[?2004h中hello world'
            exec tee pasted >/dev/null
        """,
        )
        wait("bracketed paste", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            wid = x("getwindowfocus").strip()
            keys("ctrl+comma")
            settings_window(wid)
            keys("ctrl+3", "Tab", "Tab", "space", "ctrl+s")
            return_to_main(wid)
            put("clipboard", "unrelated")
            x("mousemove", 54, 72, "click", "--repeat", 2, "--delay", 55, 1)
            wait("word selected", lambda: primary() == "中hello")
            x("click", 3)
            wait("right-click copied", lambda: clipboard() == "中hello")
            self.assertEqual(path.read_bytes(), b"")
            x("click", 3)
            pasted = b"\x1b[200~" + "中hello".encode() + b"\x1b[201~"
            wait("next click pasted once", lambda: path.read_bytes() == pasted)
            x("keydown", "Shift", "click", 3, "keyup", "Shift")
            keys("Escape", "z")
            wait("menu dismissed", lambda: path.read_bytes() == pasted + b"z")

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
            # The child can receive bytes before the GUI leaves Sending.
            # Wait for the echoed text to move the visible cursor by 7 cells.
            wait(
                "first paste on screen",
                lambda: count(classic.CURSOR, (179, 64, 189, 82)) > 20,
            )
            put("primary", "second")
            x("click", 2)
            both = first + b"\x1b[200~second\x1b[201~"
            wait("middle button", lambda: path.read_bytes() == both)
            wait(
                "second paste on screen",
                lambda: count(classic.CURSOR, (227, 64, 237, 82)) > 20,
            )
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

    def test_focused_program_copies_with_osc_52_but_never_reads(self):
        settings = Path.home() / ".config/gladterm/settings.json"
        settings.unlink(missing_ok=True)  # Another test may have saved it.
        self.addCleanup(settings.unlink, missing_ok=True)
        path = Path.home() / "bytes"
        fd = self.output_trigger()
        os.set_blocking(fd, True)  # The long copy does not fit in the pipe.
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo; cat "$HOME/trigger" & exec cat >bytes""",
        )

        def copy(target, text):
            data = base64.b64encode(text.encode()).decode()
            os.write(fd, f"\x1b]52;{target};{data}\x07".encode())

        put("clipboard", "before")
        put("primary", "before")
        with self.window():
            wid = x("getwindowfocus")
            text = "你好\n" + "line\n" * 20_000  # Longer than other commands may be.
            threading.Thread(target=copy, args=("c", text), daemon=True).start()
            wait("clipboard", lambda: clipboard() == text)
            self.assertEqual(primary(), "before")
            copy("p", "selection")
            wait("primary selection", lambda: primary() == "selection")
            self.assertEqual(clipboard(), text)
            os.write(fd, b"\x1b]52;c;?\x07")

            # A copy helper can take the focus for a moment.
            root = sp.check_output(["xwininfo", "-root"], text=True)
            root = root.split("Window id: ")[1].split()[0]
            x("windowfocus", root)
            sleep(0.3)
            copy("c", "delayed")
            sleep(0.5)
            self.assertEqual(clipboard(), text)
            x("windowfocus", wid)
            wait("copy after focus returns", lambda: clipboard() == "delayed")

            x("windowfocus", root)
            sleep(0.3)
            copy("c", "background")
            sleep(2.5)
            x("windowfocus", wid)
            sleep(0.5)
            self.assertEqual(clipboard(), "delayed")
            x("key", "z")
            wait("nothing but the key", lambda: path.read_bytes() == b"z")

        # The session still holds the background copy. A new window ignores it.
        # The clipboard needs a new owner because the first window is gone.
        put("clipboard", "kept")
        with self.window():
            sleep(1)
            self.assertEqual(clipboard(), "kept")

        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text('{"program_copy":false}')
        with self.window():
            copy("c", "disabled")
            sleep(1)
            self.assertEqual(clipboard(), "kept")

    def second_tab(self, *confirm):
        """Open a tab with a shell. Returns the function that goes back."""
        wid = x("getwindowfocus").strip()

        def name():
            return x("getwindowname", wid)

        def others():
            return {s["id"] for s in self.api.call("list")["sessions"]} - before

        before = {s["id"] for s in self.api.call("list")["sessions"]}
        first = name()
        x("key", "ctrl+shift+t", *confirm)
        (sid,) = wait("second session", others)
        self.addCleanup(self.api.call, "close", id=sid)
        wait("second tab", lambda: name() != first)
        sleep(0.5)  # Its terminal gets the keyboard after the title.

        def back(*confirm):
            x("key", "ctrl+Prior")
            if confirm:
                x(*confirm)
            wait("first tab", lambda: name() == first)

        return back

    def test_copy_in_a_hidden_tab_never_replaces_a_newer_one(self):
        fd = self.output_trigger()
        self.start("sh", "-ec", r"""exec cat "$HOME/trigger" """)

        def copy(text):
            data = base64.b64encode(text.encode()).decode()
            os.write(fd, f"\x1b]52;c;{data}\x07".encode())

        with self.window():
            back = self.second_tab()
            copy("hidden")
            sleep(0.5)
            put("clipboard", "newer")
            back()
            sleep(1)
            self.assertEqual(clipboard(), "newer")
            copy("shown")
            wait("copy in the visible tab", lambda: clipboard() == "shown")

    def test_escape_that_confirms_a_switch_does_not_repeat_in_the_next_tab(self):
        path = Path.home() / "escapes"
        self.start(
            "sh", "-ec", "stty raw -echo; : >escapes; exec tee escapes >/dev/null"
        )
        # An input method that may hide a candidate makes GladTerm ask first.
        os.environ["XMODIFIERS"] = "@im=none-here"
        self.addCleanup(os.environ.pop, "XMODIFIERS")
        with self.window():
            back = self.second_tab("Escape")
            back("keydown", "Escape", "sleep", 1.5, "keyup", "Escape")
            x("key", "z")
            wait("typing in the first tab", lambda: path.read_bytes().endswith(b"z"))
            self.assertEqual(path.read_bytes(), b"z")

    def test_a_key_that_closes_something_does_not_repeat_in_the_terminal(self):
        path = Path.home() / "held"
        self.start("sh", "-ec", "stty raw -echo; : >held; exec cat >held")

        def hold(key, last):
            # Without a window manager, a closed window passes on no keyboard.
            back = ("windowfocus", wid)
            x("keydown", key, "sleep", 0.1, *back, "sleep", 1.5, "keyup", key)
            return_to_main(wid)
            x("key", last)
            wait("typing goes on", lambda: path.read_bytes().endswith(last.encode()))

        with self.window():
            wid = x("getwindowfocus").strip()
            x("key", "ctrl+shift+p")
            settings_window(wid)
            x("type", "clear scrollback")
            sleep(0.5)
            hold("Return", "a")
            x("key", "ctrl+alt+shift+n")
            sleep(0.5)
            hold("Escape", "b")
            self.assertEqual(path.read_bytes(), b"ab")

    def test_a_key_that_leaves_a_dialog_does_not_repeat_in_the_terminal(self):
        path = Path.home() / "left"
        self.start("sh", "-ec", "stty raw -echo; : >left; exec cat >left")
        with self.window():
            # Save a tab name, cancel one, and go to the attached session.
            for shortcut, key, last in (
                ("ctrl+shift+r", "Return", "a"),
                ("ctrl+shift+r", "Escape", "b"),
                ("ctrl+shift+o", "Return", "c"),
            ):
                x("key", shortcut)
                sleep(1)
                x("keydown", key, "sleep", 1.5, "keyup", key)
                x("key", last)
                wait(
                    shortcut,
                    lambda last=last: path.read_bytes().endswith(last.encode()),
                )
            self.assertEqual(path.read_bytes(), b"abc")

    def test_escape_that_ends_a_paste_review_or_a_pause_does_not_repeat(self):
        path = Path.home() / "review"
        self.start("sh", "-ec", "stty raw -echo; : >review; exec cat >review")
        # With an input method that may hide a candidate, a paste is reviewed.
        os.environ["XMODIFIERS"] = "@im=none-here"
        self.addCleanup(os.environ.pop, "XMODIFIERS")
        with self.window():
            put("clipboard", "text")
            x("key", "ctrl+shift+v")
            sleep(0.5)
            # The first Escape cancels the review, the second one ends the pause.
            for _ in range(2):
                x("keydown", "Escape", "sleep", 1.5, "keyup", "Escape")
                self.assertEqual(path.read_bytes(), b"")
            x("key", "z")
            wait("typing goes on", lambda: path.read_bytes() == b"z")

    def test_a_paste_for_a_program_that_ended_never_blocks_typing(self):
        path = Path.home() / "after"
        fd = self.output_trigger()
        # The update stays open, so the window still shows the first program.
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo; : >after; tee written <"$HOME/trigger" & exec cat >after""",
        )
        os.write(fd, b"\x1b[?2004hready")
        wait("bracketed paste", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            put("clipboard", "one\ntwo")
            os.write(fd, b"\x1b[?2026h\x1b[?2004l")
            # The file gets it after the terminal.
            written = Path.home() / "written"
            wait("end of the program", lambda: written.read_bytes().endswith(b"4l"))
            x("key", "ctrl+shift+v")
            os.write(fd, b"\x1b[?2026l")
            # A Return that follows at once must not run what is at the prompt.
            x("key", "Return")
            sleep(1.5)
            self.assertEqual(path.read_bytes(), b"")
            # Typing goes on without a click.
            x("key", "z", "Return")
            wait("typing after the message", lambda: path.read_bytes() == b"z\r")

    def test_a_copy_during_a_quick_tab_switch_never_replaces_a_newer_one(self):
        fd = self.output_trigger()
        self.start("sh", "-ec", r"""exec cat "$HOME/trigger" """)

        def copy(text):
            data = base64.b64encode(text.encode()).decode()
            os.write(fd, f"\x1b]52;c;{data}\x07".encode())

        with self.window():
            back = self.second_tab()
            back()
            sleep(2)
            # The service still waits for a change when the tab returns.
            put("clipboard", "newer")
            x("key", "ctrl+Next")
            copy("hidden")
            back()
            sleep(1.5)
            self.assertEqual(clipboard(), "newer")
            copy("shown")
            wait("copy in the visible tab", lambda: clipboard() == "shown")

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
