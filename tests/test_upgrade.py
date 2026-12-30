"""Offline checks for the Linux upgrade exercise."""

import tempfile
import unittest
from pathlib import Path

from tests.upgrade import copy_profile, identities


class Upgrade(unittest.TestCase):
    def test_restore_keeps_both_trees_and_excludes_the_running_service(self):
        with tempfile.TemporaryDirectory() as work:
            home = Path(work)
            backup, restored = home / "previous", home / "restored"
            paths = [
                "config/gladterm/settings.json",
                "config/gladterm/plugins/length.chat.lua",
                "config/gladterm/themes/custom-interface.json",
                "state/gladterm/last-window.json",
                "state/gladterm/conversation-index/test.messages",
            ]
            for name in paths:
                path = home / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(name.encode() + b"\x00\xff")
            (home / "runtime").mkdir()
            (home / "runtime/events.jsonl").touch()
            copy_profile(home, backup)
            for name in paths:
                (home / name).write_bytes(b"edited")
            copy_profile(backup, restored)
            self.assertFalse((restored / "runtime").exists())
            for name in paths:
                self.assertEqual(
                    (restored / name).read_bytes(), name.encode() + b"\x00\xff"
                )

    def test_reused_numbers_do_not_count_as_retained_sessions(self):
        def sample(instance, pid):
            return identities(
                {"instance": instance, "sessions": [{"id": 1, "pid": pid}]}
            )

        self.assertNotEqual(sample("one", 3), sample("two", 3))
        self.assertNotEqual(sample("one", 3), sample("one", 4))
