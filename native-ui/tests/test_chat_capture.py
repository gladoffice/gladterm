"""Offline checks for the two capture formats. No installed CLI or display."""

import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from chat_capture import journal, strip

HERE = Path(__file__).parent


class ChatCapture(unittest.TestCase):
    def test_recorded_screens_and_rejections_round_trip(self):
        for name in ("claude", "codex"):
            for path in (HERE / "chat_samples").glob(f"{name}-*.json"):
                sample = json.loads(path.read_text())
                with self.subTest(version=sample["version"]), TemporaryDirectory() as tmp:
                    for phase in ("empty", "draft", "home", "approval"):
                        frame = sample[phase]
                        self.assertEqual(strip(frame, name, phase), frame)
                    log = Path(tmp) / "events.jsonl"
                    rows = sample["events"]
                    log.write_text("".join(json.dumps(row) + "\n" for row in rows))
                    self.assertEqual(journal(log), rows)

    def test_live_tool_results_keep_their_ids_without_private_commands(self):
        for name in ("claude", "codex"):
            path = HERE / "chat_replay" / f"{name}-journal.json"
            cases = json.loads(path.read_text())
            rows = [
                row
                for steps in cases.values()
                for batch in steps
                for row in batch
                if row.get("name") == "Bash" and row.get("id")
                or row.get("item") == "commandExecution" and row.get("failed")
            ]
            with self.subTest(name=name), TemporaryDirectory() as tmp:
                log = Path(tmp) / "events.jsonl"
                data = "".join(json.dumps(row) + "\n" for row in rows)
                log.write_text(data + '{"line":"')
                events = journal(log)
                self.assertEqual(len(events), len(rows))
                if name == "claude":
                    self.assertEqual(events[0]["id"], events[1]["id"])
                    self.assertNotEqual(events[0]["id"], rows[0]["id"])
                else:
                    self.assertTrue(events[0]["failed"])
                    self.assertNotIn("line", events[0])
