"""Test the actual shell hook, forwarding socket and display plugin, without a model."""

import json
import os
import subprocess as sp
import tempfile
import unittest
from pathlib import Path
from time import monotonic, sleep
from unittest.mock import patch

from plugins.claude import handle

HERE = Path(__file__).parent


class Display(unittest.TestCase):
    def test_completed_lines_and_gap(self):
        with tempfile.TemporaryDirectory() as tmp:
            server = sp.Popen(["/usr/bin/python3", "-I", "-B", HERE / "listen.py", tmp])
            try:
                self.exercise(Path(tmp))
            finally:
                server.terminate()
                server.wait(timeout=3)

    def exercise(self, tmp):
        settings = sp.check_output(
            ["/usr/bin/python3", "-I", "-B", HERE / "settings.py"]
        )
        hooks = json.loads(settings)["hooks"]
        sock = tmp / "viewer.sock"
        events = tmp / "events"
        end = monotonic() + 5
        while not sock.is_socket():
            self.assertLess(monotonic(), end)
            sleep(0.02)

        def hook(name, **fields):
            command = hooks[name][0]["hooks"][0]["command"]
            n = events.stat().st_size
            sp.run(
                ["/bin/bash", "-c", command],
                check=True,
                timeout=3,
                env={"GLADTERM_CLAUDE_SOCKET": str(sock)},
                text=True,
                input=json.dumps({"hook_event_name": name, **fields}),
            )
            end = monotonic() + 2
            while events.stat().st_size == n:
                self.assertLess(monotonic(), end)
                sleep(0.01)

        def show():
            with patch.dict(os.environ, GLADTERM_AGENT_EVENTS=str(events)):
                return handle({"kind": "screen", "lines": []})

        hook("SessionStart")
        hook("MessageDisplay", message_id="a", index=0, delta="中\n文\n", final=False)
        hook("MessageDisplay", message_id="a", index=1, delta="", final=True)
        hook("PermissionRequest", tool_name="Read")
        result = show()
        self.assertTrue(result["readonly"])
        self.assertEqual(
            [b["text"] for b in result["blocks"]][2:],
            [
                "Session started",
                "ASSISTANT",
                "中",
                "文",
                "Read   ·   PermissionRequest",
            ],
        )
        hook("MessageDisplay", message_id="a", index=2, delta="bad", final=True)
        with self.assertRaisesRegex(ValueError, "Terminal"):
            show()
