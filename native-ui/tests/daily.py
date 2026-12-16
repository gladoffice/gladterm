"""Find in real scrollback, customize the grid and navigate live Bash tabs."""

import json
import os
import signal
import subprocess as sp
import unittest
from pathlib import Path
from time import sleep

from editor import clipboard
from flow import CLI, Desktop, capture, count, reader, wait, x
from forms import paste

HOME = Path.home()


def title(label):
    wait(
        label, lambda: x("getwindowname", x("getwindowfocus")) == f"GladTerm · {label}"
    )


def copied(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unchanged", check=True)
    x("key", "ctrl+shift+c")
    wait(f"copied {text}", lambda: clipboard() == text)


class Daily(Desktop):
    def test_reader_tab_reports_focus_without_forwarding_draft(self):
        events = HOME / "reader-focus"
        self.start(
            "sh",
            "-ec",
            r"stty raw -echo; printf 'notes\033[?1004h'; exec tee reader-focus >/dev/null",
        )
        wait("focus reports", lambda: "focus" in self.frame()["modes"])
        with self.window():
            x("key", "F6")
            wait("Reader open", reader)
            initial = events.read_bytes()
            x("type", "draft")
            x("key", "ctrl+shift+t")
            title(f"Session {self.sid + 1}")
            self.addCleanup(self.api.call, "close", id=self.sid + 1)
            x("key", "ctrl+Page_Up")
            title(f"Session {self.sid}")
            wait("Reader restored", reader)
            wait(
                "focus restored",
                lambda: events.read_bytes() == initial + b"\x1b[O\x1b[I",
            )

    def test_end_follows_home_before_the_next_frame(self):
        self.log()
        with self.window():
            before = self.frame()["seq"]
            self.daemon.send_signal(signal.SIGSTOP)
            try:
                x("key", "shift+Home", "shift+End")
                sleep(0.25)
            finally:
                self.daemon.send_signal(signal.SIGCONT)
            wait("history moved", lambda: self.frame()["seq"] > before)
            wait("back at live output", lambda: self.frame()["offset"] == 0)

    def test_focus_reports_preserve_history_and_search_position(self):
        events = HOME / "focus"
        self.start(
            "sh",
            "-ec",
            r"""
            seq 1 101
            stty raw -echo
            : >focus
            printf '\033[?1004h'
            exec tee focus >/dev/null
        """,
        )
        wait("focus reports", lambda: "focus" in self.frame()["modes"])
        with self.window():
            x("key", "shift+Home")
            wait("oldest screen", lambda: self.frame()["offset"] > 0)
            original = self.frame()["offset"]
            x("key", "ctrl+shift+f")
            title("Find")
            wait("focus out", lambda: events.read_bytes().endswith(b"\x1b[O"))
            self.assertEqual(self.frame()["offset"], original)
            paste("37")
            wait("matching row", lambda: count((101, 80, 43), (40, 100, 905, 740)) > 60)
            copied("37")
            x("key", "Return")
            title(f"Session {self.sid}")
            wait("focus in", lambda: events.read_bytes().endswith(b"\x1b[O\x1b[I"))
            self.assertEqual(self.raw().splitlines()[0], "37")
            x("key", "q")
            wait(
                "typing returns to live",
                lambda: (
                    self.frame()["offset"] == 0
                    and events.read_bytes().endswith(b"\x1b[Iq")
                ),
            )

    def log(self, background=False):
        self.line = "a" * 95 + "build中文 on a wrapped line"
        text = [f"compile step {i:02}" for i in range(90)]
        text[1] = self.line
        text[3] = "build中文 failed on linux"
        text[8] = "build中文 passed on retry"
        (HOME / "report").write_text("\n".join(text) + "\n")
        trigger = (
            r"(read go < trigger; printf '\nbuild中文 update\n') &" if background else ""
        )
        self.start("sh", "-c", f"cat report; {trigger} exec bash --noprofile --norc -i")
        wait(
            "log in scrollback",
            lambda: (
                self.frame()["history"] > 40 and "bracketed" in self.frame()["modes"]
            ),
        )

    def find(self, query):
        x("key", "ctrl+shift+f")
        title("Find")
        paste(query)
        # Wait until GPUI consumed the paste before replacing the clipboard.
        wait(
            "highlighted search text",
            lambda: count((101, 80, 43), (40, 100, 905, 740)) > 250,
        )
        copied("build中文 passed on retry")

    def test_find_and_copy_wrapped_unicode_then_jump_to_result(self):
        self.log()
        with self.window():
            before = self.frame()
            self.find("build中文")
            x("key", "Down")
            copied("build中文 failed on linux")
            capture("find")
            x("key", "Down")
            copied(self.line)
            self.assertEqual(self.frame(), before)
            x("key", "Return")
            title(f"Session {self.sid}")
            wait("jump", lambda: self.frame()["offset"] > 0)
            self.assertTrue(self.raw().startswith("a" * 95 + "build"))
            x("key", "shift+End")
            wait("live again", lambda: self.frame()["offset"] == 0)
            x("type", "echo $((7*9))")
            x("key", "Return")
            wait("live input", lambda: "\n63\n" in self.raw())

    def test_find_case_regex_refresh_and_recover_from_invalid_pattern(self):
        def selected():
            return count((28, 62, 84), (40, 100, 905, 740)) > 10000

        self.log()
        with self.window():
            before = self.frame()
            x("key", "ctrl+shift+f")
            title("Find")
            wait("initial results", selected)
            paste("BUILD中文")
            wait("case-sensitive search excludes lowercase", lambda: not selected())
            x("key", "alt+c")
            wait("case-insensitive match", selected)
            copied("build中文 passed on retry")
            x("key", "ctrl+a")
            paste(r"^BUILD中文 fail(ed|ure)")
            wait("no literal match", lambda: not selected())
            x("key", "alt+r")
            wait("combined regex and case-insensitive match", selected)
            copied("build中文 failed on linux")
            x("key", "ctrl+a")
            paste("[")
            wait(
                "visible pattern error",
                lambda: count((72, 45, 52), (40, 450, 905, 865)) > 1500,
            )
            x("key", "ctrl+shift+c", "Return")
            title("Find")
            self.assertEqual(clipboard(), "[")
            self.assertEqual(self.frame(), before)
            x("key", "ctrl+a")
            paste(r"^BUILD中文 pass")
            x("key", 71)  # Physical F5 on Xvfb.
            wait("refresh retains query and both options", selected)
            copied("build中文 passed on retry")
            x("key", "Return")
            title(f"Session {self.sid}")
            self.assertTrue(self.raw().startswith("build中文 passed on retry"))

    def test_stale_search_cannot_jump_or_execute_input(self):
        def highlights():
            return count((101, 80, 43), (40, 100, 905, 740))

        fd = self.output_trigger()
        self.log(True)
        with self.window():
            x("key", "ctrl+shift+t")
            title(f"Session {self.sid + 1}")
            self.addCleanup(self.api.call, "close", id=self.sid + 1)
            # Search only the first shell while the second one has focus.
            x("key", "ctrl+shift+f")
            title("Find")
            x("key", "alt+3", "space", "Up", "space", "Return")
            paste("build中文")
            wait("matches in the first shell", lambda: highlights() > 250)
            original = highlights()
            copied("build中文 passed on retry")
            os.write(fd, b"change\n")
            wait("new output", lambda: "update" in self.raw())
            latest = self.frame()
            x("key", "Return")
            wait(
                "stale result warning",
                lambda: count((72, 45, 52), (40, 450, 905, 865)) > 1500,
            )
            title("Find")
            x("key", "ctrl+a", "ctrl+c")
            wait("focus returned to the query", lambda: clipboard() == "build中文")
            self.assertEqual(self.frame(), latest)
            x("key", 71)  # Physical F5 on Xvfb.
            wait("new match after refresh", lambda: highlights() > original * 1.15)
            copied("build中文 update")
            x("key", "Escape")
            title(f"Session {self.sid + 1}")
            self.assertEqual(self.frame(), latest)

    def test_watcher_copies_a_match_without_moving_the_shared_view(self):
        self.log()
        with self.window("--watch"):
            before = self.frame()
            self.find("build中文")
            x("key", "Return")
            title("Find")
            x("key", "Escape")
            title(f"Watching {self.sid}")
            self.assertEqual(self.frame(), before)

    def test_ui_preferences_affect_zoom_new_tabs_and_scroll_not_tui_keys(self):
        config = HOME / ".config/gladterm/ui.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(config.unlink)
        config.write_text(
            json.dumps(
                {"font_family": "DejaVu Sans Mono", "font_size": 18, "wheel_lines": 5}
            )
        )
        self.log()
        with self.window():
            wait("configured font", lambda: self.frame()["cols"] == 81)
            x("mousemove", 150, 300, "click", 4)
            wait("5-line wheel", lambda: self.frame()["offset"] == 5)
            x("key", "ctrl+minus")
            wait("zoom out", lambda: self.frame()["cols"] > 81)
            x("key", "ctrl+0")
            wait("zoom reset to config", lambda: self.frame()["cols"] == 81)
            x("key", "ctrl+shift+t")
            sid = self.sid + 1
            self.addCleanup(self.api.call, "close", id=sid)
            title(f"Session {sid}")

            def other():
                return self.api.call("poll", id=sid, after=0, wait=0)

            wait("configured new tab", lambda: other()["cols"] == 81)
            x("key", "ctrl+shift+Tab")
            title(f"Session {self.sid}")
            x("key", "ctrl+Tab")
            title(f"Session {sid}")
            x("key", "ctrl+alt+1")
            title(f"Session {self.sid}")
            x("type", "echo $((51*4))")
            x("key", "Return")
            wait("only first PTY", lambda: "\n204\n" in self.raw())
            self.assertNotIn("51*4", str(other()))
        config.write_text('{"font_size": 0}')
        result = sp.run(
            [*CLI, "attach", str(self.sid)], check=False, capture_output=True, timeout=5
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"font_size", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
