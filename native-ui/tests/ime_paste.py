"""Verify CJK clipboard data and the next typed key at a real X11 PTY."""

import json
import os
import signal
import unittest
from pathlib import Path

from editor import clipboard
from flow import Desktop, wait, x
from primary import put
from selection import click


class Paste(Desktop):
    def terminal_keys(self, **options):
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps(options))
        self.addCleanup(config.unlink, missing_ok=True)
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            : >keys
            printf '\033[?2004hSelection\r\n'
            exec tee keys""",
        )
        wait("selectable text", lambda: "Selection" in self.raw())
        self.enterContext(self.window())
        click(2, 0, 2)
        put("clipboard", "unchanged")
        return Path.home() / "keys"

    def test_ctrl_c_and_v_default_to_terminal_input(self):
        path = self.terminal_keys()
        x("key", "ctrl+c", "ctrl+v")
        wait("ordinary control bytes", lambda: path.read_bytes() == b"\x03\x16")
        self.assertEqual(clipboard(), "unchanged")
        click(2, 0, 2)
        x("key", "ctrl+shift+c")
        wait("classic copy", lambda: clipboard() == "Selection")

    def test_ctrl_c_copies_only_with_a_selection(self):
        path = self.terminal_keys(ctrl_c_copy=True)
        x("key", "ctrl+c")
        wait("copy", lambda: clipboard() == "Selection")
        click(2, 2, 1)
        x("key", "ctrl+c", "ctrl+v")
        wait("interrupt and literal Ctrl+V", lambda: path.read_bytes() == b"\x03\x16")

    def test_ctrl_v_keeps_bracketed_paste_and_ctrl_c_interrupts(self):
        path = self.terminal_keys(ctrl_v_paste=True)
        x("key", "ctrl+c")
        wait("interrupt with a selection", lambda: path.read_bytes() == b"\x03")
        put("clipboard", "unsafe\x1b[201~\n")
        x("key", "ctrl+v", "z")
        wait("unsafe paste blocked", lambda: path.read_bytes() == b"\x03z")
        wait("key echoed", lambda: "z" in self.raw())
        put("clipboard", "甲\r\n乙")
        x("key", "ctrl+v")
        expected = "\x03z\x1b[200~甲\n乙\x1b[201~".encode()
        wait("no implicit Enter", lambda: path.read_bytes() == expected)

    def test_multiline_without_enter(self):
        path = Path.home() / "paste"
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            : >paste
            printf '\033[?2004h'
            exec tee paste""",
        )
        wait("bracketed mode", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            put("clipboard", "甲\r\n乙")
            x("key", "ctrl+shift+v")
            paste = "\x1b[200~甲\n乙\x1b[201~".encode()
            wait("bracketed CJK", lambda: path.read_bytes() == paste)
            wait("paste echoed", lambda: "乙" in self.raw())
            x("key", "z")
            wait("typing resumed", lambda: path.read_bytes() == paste + b"z")

            # Keys typed before the service confirms a paste follow it in order.
            path.write_bytes(b"")
            self.daemon.send_signal(signal.SIGSTOP)
            try:
                os.waitid(os.P_PID, self.daemon.pid, os.WSTOPPED)
                x("key", "ctrl+shift+v", "a", "Left", "b")
                x("sleep", 0.3)
            finally:
                self.daemon.send_signal(signal.SIGCONT)
            typed = paste + b"a\x1b[Db"
            wait("keys after the paste", lambda: path.read_bytes().endswith(typed))

    def test_busy_screen_accepts_a_paste(self):
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(json.dumps({"ctrl_v_paste": True}))
        self.addCleanup(config.unlink, missing_ok=True)
        path = Path.home() / "busy"
        # Like an agent at work, the program redraws a line all the time.
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            : >busy
            printf '\033[?2004h'
            (while :; do n=$((n + 1)); printf '\rworking %s' "$n"; sleep 0.002; done) &
            exec cat >busy""",
        )
        wait("busy screen", lambda: "working" in self.raw())
        expected = b""
        with self.window():
            for i in range(10):
                put("clipboard", f"甲{i}\n乙")
                x("key", "ctrl+v", "z")
                expected += f"\x1b[200~甲{i}\n乙\x1b[201~z".encode()
                size = len(expected)
                wait("busy paste", lambda size=size: path.stat().st_size >= size)
                self.assertEqual(path.read_bytes(), expected)


if __name__ == "__main__":
    unittest.main()
