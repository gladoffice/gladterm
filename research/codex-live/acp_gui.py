"""Replay a real ACP capture over a separate, idle shell. No running ACP agent."""

import json
import sys
import unittest
from pathlib import Path

from gui import copy_reply, flow


class AcpReplay(flow.Desktop):
    def test_agent_text_stream(self):
        chunks = [
            json.loads(line)["params"]["update"]["content"]["text"]
            for line in capture.read_bytes().splitlines()
        ]
        expected = "".join(chunks).rstrip("\n")
        self.assertTrue(expected)
        self.shell()
        with self.window("--events", str(capture)):
            original = self.frame()
            flow.x("key", "F6")
            self.assertEqual(copy_reply(), expected)
            self.assertFalse(flow.editable())
            flow.capture("events-acp")
            flow.x("type", "ignored")
            flow.x("key", "F6")
            flow.wait("back to idle shell", lambda: not flow.reader())
            self.assertEqual(self.frame(), original)
            print("Copied", len(chunks), "ACP text chunks in order.")


if __name__ == "__main__":
    capture = Path(sys.argv.pop(1))
    unittest.main(verbosity=2)
