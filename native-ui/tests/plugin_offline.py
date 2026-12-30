"""Run broken launchers and Chat adapters without a display, socket or daemon."""

import json
import subprocess as sp
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ADAPTER = ROOT / "target/release/gladterm-adapter"
UI = ROOT / "native-ui/target/release/gladterm-ui"
CHAT = """
chat = {title = 'Sample', program = 'sample'}
function launch() error('Replay launched the program') end
"""


class PluginFailures(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        home = self.home = Path(folder.name)
        self.env = {
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(home),
            "GLADTERM_EVENT_DIR": str(home),
            "PATH": "/usr/bin:/bin",
        }
        self.script = home / "gladterm/plugins/sample.chat.lua"
        self.script.parent.mkdir(parents=True)
        self.log = home / "events.jsonl"
        self.log.write_text('{"session":"one","type":"idle"}\n')

    def check_error(self, command, name, remedy=""):
        result = sp.run(
            command,
            check=False,
            env=self.env,
            cwd=self.home,
            capture_output=True,
            timeout=15,
        )
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, b"")
        self.assertLess(len(result.stderr), 4096)
        self.assertNotIn(b"\x1b", result.stderr)
        self.assertIn(name.encode(), result.stderr)
        self.assertIn(remedy.encode(), result.stderr)

    def replay(self):
        return [UI, "--plugins", "replay", "sample", self.log]

    def test_bad_launch_exits_with_a_short_named_error(self):
        for body in (
            "error('failure')",
            "while true do end",
            "return false",
            r"error('\27[31m' .. ('x'):rep(500000))",
        ):
            with self.subTest(body=body):
                self.script.write_text(f"function launch() {body} end")
                self.check_error(
                    [ADAPTER, self.home, self.script], self.script.name, "gladterm open"
                )

    def test_replay_names_the_failed_adapter_or_hook_and_recovers(self):
        for body in (
            "error('failure')",
            "while true do end",
            "return 3",
            "return {type='message',text=('x'):rep(300000)}",
            "return {text=('x'):rep(16000000)}",
            "error(('x'):rep(500000))",
        ):
            with self.subTest(body=body):
                self.script.write_text(CHAT + f"function handle(row) {body} end")
                self.check_error(self.replay(), self.script.name)
        self.script.write_text(CHAT + "function handle(row) return row end")
        self.log.write_text(
            '{"session":"one","type":"message","id":"a","text":"ready"}\n'
        )
        hook = self.home / "gladterm/chat-hooks/display.lua"
        hook.parent.mkdir()
        hook.write_text("function handle(e) return {text=('x'):rep(500000)} end")
        self.check_error(self.replay(), hook.name, "64 KiB")
        hook.unlink()
        doc = json.loads(sp.check_output(self.replay(), env=self.env, timeout=15))
        self.assertEqual(doc["blocks"][0]["text"], "ready")


if __name__ == "__main__":
    unittest.main()
