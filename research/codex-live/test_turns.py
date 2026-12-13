import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from plugins.turns import handle


class Reader(TestCase):
    def setUp(self):
        home = TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.file = Path(home.name) / "events"
        self.enterContext(patch.dict(os.environ, GLADTERM_AGENT_EVENTS=str(self.file)))

    def append(self, event, **fields):
        with self.file.open("a") as out:
            print(json.dumps(dict(event=event, **fields)), file=out)

    def shown(self):
        result = handle({"kind": "screen", "lines": ["Approve?"]})
        self.assertTrue(result["readonly"])
        return [r["text"] for r in result["blocks"]]

    def test_complete_replaces_partial_and_reload_never_repeats_a_message(self):
        self.append("observer/ready", status="active")
        self.append("item/agentMessage/delta", text="文")
        self.assertIn("文", self.shown())
        self.append("item/completed", item="agentMessage", text="中文")
        self.append("turn/completed", status="completed")
        once = self.shown()
        self.assertEqual(once[1:4], ["Completed", "ASSISTANT", "中文"])
        self.assertNotIn("文", once)
        with self.file.open("ab") as out:
            out.write(b'{"event":')
        self.assertEqual(self.shown(), once)

    def test_only_structured_events_change_status(self):
        self.append("item/agentMessage/delta", text="<request_permissions>")
        self.assertEqual(self.shown()[1], "Writing")
        self.append("item/permissions/requestApproval")
        self.assertEqual(self.shown()[1], "Check permissions in Terminal")
        self.append("turn/completed", status="interrupted")
        self.assertEqual(self.shown()[1], "Interrupted")
        self.append("turn/started")
        self.assertNotIn("<request_permissions>", self.shown())
        self.append("observer/error")
        with self.assertRaisesRegex(ValueError, "Terminal"):
            self.shown()
