"""Integration with a real plugin interpreter, pipes and GLib loop."""

import os
import tempfile
import time
import unittest
from pathlib import Path

from gi.repository import GLib

from ui.worker import Worker


class PluginTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "extension.py"
        self.errors = []
        self.results = []

    def load(self, source):
        self.path.write_text(source)
        worker = Worker(str(self.path), self.errors.append)
        self.addCleanup(worker.close)
        return worker

    def wait(self, done):
        loop = GLib.MainLoop()
        deadline = time.monotonic() + 3

        def check():
            if done() or time.monotonic() > deadline:
                loop.quit()
                return False
            return True

        GLib.timeout_add(2, check)
        loop.run()
        self.assertTrue(done(), f"GLib stalled. Errors: {self.errors!r}")

    def test_reload_replaces_live_state_and_source(self):
        source = """
import os
count = 0
def handle(event):
    global count
    count += 1
    print(event["text"] * 1000000)
    return {"text": event["text"] + "!", "count": count, "pid": os.getpid()}
"""
        original = self.load(source)
        event = {"text": "汉字"}
        original.request(event, self.results.append)
        self.wait(lambda: self.results)
        original.request(event, self.results.append)
        self.wait(lambda: len(self.results) == 2)
        original.close()
        replacement = self.load(source.replace("!", "?"))
        replacement.request(event, self.results.append)
        self.wait(lambda: len(self.results) == 3)
        self.assertEqual(self.errors, [])
        self.assertEqual([x["text"] for x in self.results], ["汉字!", "汉字!", "汉字?"])
        self.assertEqual([x["count"] for x in self.results], [1, 2, 1])
        self.assertNotEqual(self.results[0]["pid"], self.results[2]["pid"])

    def test_large_frame_does_not_block_loop_or_corrupt_unicode(self):
        worker = self.load("def handle(payload): return payload")
        event = {"text": "測試\n" * 100000}
        worker.request(event, self.results.append)
        self.wait(lambda: self.results)
        self.assertEqual(self.results, [event])

    def test_hang_crash_error_and_bad_messages_do_not_freeze_ui(self):
        cases = [
            ("while True: print('x')", "timed out"),
            ("def handle(x): import os; os._exit(5)", "exited"),
            ("def handle(x): raise ValueError('bad format')", "bad format"),
            ("def handle(x): return 3", "dict"),
            ("def handle(x): return {'s': 'x' * 1100000}", "1 MiB"),
        ]
        for body, error in cases:
            with self.subTest(error=error):
                self.errors.clear()
                worker = self.load(body)
                ticks = []
                GLib.idle_add(ticks.append, 1)
                worker.request({"event": "frame"}, self.results.append)
                pid = worker._proc.pid
                self.wait(lambda: self.errors)
                self.wait(lambda pid=pid: not os.path.exists(f"/proc/{pid}"))
                self.assertEqual(len(self.errors), 1)
                self.assertIn(error, self.errors[0])
                self.assertIn("reload", self.errors[0])
                self.assertEqual(ticks, [1])
                self.assertEqual(self.results, [])

    def test_slow_second_request_times_out_without_blocking_gtk(self):
        instance = self.load("""
import time
def handle(x):
    time.sleep(x["delay"])
    return {"ok": True}
""")
        instance.request({"delay": 0}, self.results.append)
        self.wait(lambda: self.results)
        instance.request({"delay": 2}, self.results.append)
        ticks = []
        GLib.timeout_add(30, lambda: ticks.append(1))
        self.wait(lambda: self.errors)
        self.assertIn("350 ms", self.errors[0])
        self.assertEqual(self.results, [{"ok": True}])
        self.assertEqual(ticks, [1])

    def test_disable_discards_pending_output(self):
        old = self.load("def handle(x): return {'stale': True}")
        old.request({}, self.results.append)
        pid = old._proc.pid
        old.close()
        current = self.load("def handle(x): return {'active': True}")
        current.request({}, self.results.append)
        self.wait(lambda: self.results and not os.path.exists(f"/proc/{pid}"))
        self.assertEqual(self.results, [{"active": True}])
        self.assertEqual(self.errors, [])
