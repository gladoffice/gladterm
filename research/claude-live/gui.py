"""Real, offline SessionStart → local file → read-only GPUI. No model or login."""

import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow
from layout import drag

HERE = Path(__file__).resolve().parent


class Claude(flow.Desktop):
    def test_isolated_session_start(self):
        directory = Path.home() / "hooks"
        directory.mkdir(mode=0o700)
        events = directory / "events"
        sock = directory / "viewer.sock"
        server = sp.Popen(
            ["/usr/bin/python3", "-I", "-B", HERE / "listen.py", directory]
        )
        self.addCleanup(server.wait, timeout=4)
        self.addCleanup(server.terminate)
        flow.wait("one-way hook listener", sock.is_socket)
        settings = directory / "settings.json"
        settings.write_bytes(
            sp.check_output(["/usr/bin/python3", "-I", "-B", HERE / "settings.py"])
        )
        # No personal state or network. Keep the PTY open after --init-only so
        # F6 can return to a shell even though the original CLI has finished.
        self.start(
            "sh",
            "-ec",
            '"$@"; echo "Initialized"; exec bash --noprofile --norc -i',
            "test",
            "bwrap",
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--ro-bind",
            "/usr",
            "/usr",
            "--ro-bind-try",
            "/etc/claude-code",
            "/etc/claude-code",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--dir",
            str(Path.home()),
            "--dir",
            "/sample",
            "--ro-bind",
            str(directory),
            str(directory),
            "--ro-bind",
            os.environ["GLADTERM_CLAUDE"],
            "/opt/claude",
            "--setenv",
            "GLADTERM_CLAUDE_SOCKET",
            str(sock),
            "--chdir",
            "/sample",
            "--",
            "/opt/claude",
            "--init-only",
            "--settings",
            str(settings),
        )
        with self.window("--events", str(events)):
            flow.wait("real startup hook", lambda: events.stat().st_size > 0)
            event = json.loads(events.read_text().splitlines()[0])
            self.assertEqual(event["event"], "ready")
            self.assertTrue(event["session_id"])
            flow.wait(
                "shell after init-only",
                lambda: (
                    "Initialized" in self.raw() and "bracketed" in self.frame()["modes"]
                ),
            )
            before = self.frame()
            flow.x("key", 72)
            flow.wait(
                "received startup",
                lambda: (
                    flow.reader()
                    and flow.count((17, 53, 81), (20, 110, 920, 161)) > 1600
                ),
            )
            flow.capture("events-claude")
            self.assertEqual(drag(90, 135), "Claude Code\nSession started")
            flow.x("type", "ignored")
            self.assertEqual(before, self.frame())
            flow.x("key", 72)
            flow.wait("back in PTY", lambda: not flow.reader())
            flow.x("type", "echo $((7*9))")
            flow.x("key", "Return")
            flow.wait("resumed Bash", lambda: "\n63\n" in self.raw())


if __name__ == "__main__":
    unittest.main(verbosity=2)
