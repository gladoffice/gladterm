"""Install a single-file adapter and drive a real Bash through its PTY."""

import json
import os
import subprocess as sp
import unittest
from pathlib import Path

import flow
from crash import window
from editor import clipboard
from events import copy
from layout import headers

from plugins import command, plugin


def three_rows():
    return flow.count((51, 68, 87), (20, 732, 918, 739)) > 550


class Adapters(flow.Desktop):
    def test_launch_quote_reconnect_reload_and_remove(self):
        name = "status.adapter.lua"
        plugin("install", flow.ROOT / "plugins" / name)
        installed = Path.home() / ".config/gladterm/plugins" / name
        self.addCleanup(installed.unlink, missing_ok=True)
        self.assertIn(name, plugin("list"))
        project = Path.home() / "two words 中文"
        project.mkdir()
        with window(cli=[*flow.CLI, "run", "status", "--cd", project]):
            (entry,) = self.api.call("list")["sessions"]
            self.sid = entry["id"]
            self.addCleanup(self.api.call, "close", id=self.sid)
            flow.wait(
                "interactive Bash",
                lambda: "status$" in self.raw() or self.frame()["exit"],
            )
            self.assertIn("status$", self.raw())
            command("pwd")
            flow.wait("requested directory", lambda: str(project) in self.raw())
            command("sh -c 'exit 7'")
            (log,) = Path.home().glob("events-*/events.jsonl")
            flow.wait("prompt status", lambda: len(log.read_bytes().splitlines()) == 3)
            self.assertEqual(
                [json.loads(r)["status"] for r in log.read_bytes().splitlines()][1:],
                [0, 7],
            )
            self.assertNotIn(b"exit 7", log.read_bytes())
            flow.x("key", "F6")
            flow.wait("both status cards", lambda: len(headers()) == 2)
            self.assertEqual(copy(), "Exit status 7")
            self.assertEqual(copy(1), "Exit status 0")
            flow.x("key", "ctrl+shift+e")
            flow.wait("three-row editor", three_rows)
            flow.click(878, headers()[0])
            flow.x("type", "investigate")
            flow.click(850, 710)
            self.assertEqual(clipboard(), "> Exit status 7\ninvestigate")
            self.assertNotIn("investigate", self.raw())
            flow.x("key", "F6")
            flow.wait("original shell", lambda: not flow.reader())
            command("echo $((6*7))")
            flow.wait("Bash received the input", lambda: "\n42\n" in self.raw())
        flow.wait(
            "detached", lambda: not self.api.call("list")["sessions"][0]["controlled"]
        )
        with self.window():
            flow.x("key", "F6")
            flow.wait("restored three results", lambda: len(headers()) == 3)
            self.assertEqual(copy(1), "Exit status 7")
            # Deliberately break launch. F5 must only evaluate the new Reader.
            installed.write_text(
                installed.read_text()
                .replace(
                    "function launch(ctx)",
                    'function launch(ctx) error("Must not launch")',
                )
                .replace("Exit status ", "Returned ")
            )
            flow.x("key", "F5")
            flow.wait(
                "changed cards", lambda: len(headers()) == 3 and copy(1) == "Returned 7"
            )
            plugin("remove", name)
            flow.x("key", "F5")
            flow.wait("missing reader pauses", lambda: not flow.reader())
            flow.x("type", "ignored")
            flow.click(350, 350)
            command("echo $((7*9))")
            flow.wait("shell still usable", lambda: "\n63\n" in self.raw())
            self.assertNotIn("ignored", self.raw())
        self.doCleanups()
        flow.wait("logs reclaimed", lambda: not log.parent.exists())
        failed = sp.run(
            [*flow.CLI, "run", "status", "--detach"],
            check=False,
            capture_output=True,
            timeout=4,
        )
        self.assertNotEqual(failed.returncode, 0)
        self.assertIn(b"plugin install", failed.stderr)
        self.assertEqual(self.api.call("list")["sessions"], [])

    def test_live_prompt_leaves_the_local_caret_and_layout_alone(self):
        source = Path.home() / "live.adapter.lua"
        source.write_text(
            (flow.ROOT / "plugins/status.adapter.lua")
            .read_text()
            .replace("rows = 3", "rows = event.initial and 3 or 7")
            .replace(
                "readonly = true",
                'readonly = false, actions = {{id="send",label="Send"}}',
            )
        )
        plugin("install", source)
        self.addCleanup(plugin, "remove", source.name)
        trigger = self.output_trigger()
        self.sid = int(sp.check_output([*flow.CLI, "run", "live", "--detach"]))
        self.addCleanup(self.api.call, "close", id=self.sid)
        with self.window():
            flow.wait("shell ready", lambda: "status$" in self.raw())
            command('read -r go < "$HOME/trigger" && (exit 9)')
            flow.wait("Bash waiting for the job", lambda: "exit 9" in self.raw())
            flow.x("key", "F6")
            flow.wait("reader", flow.reader)
            flow.x("key", "ctrl+shift+e")
            flow.wait("first layout", three_rows)
            flow.x("type", "ac")
            flow.x("key", "Left")
            os.write(trigger, b"go\n")
            flow.wait("real prompt completed in the background", headers)
            self.assertTrue(three_rows())
            flow.x("type", "b")
            flow.x("key", "alt+1")
            flow.click(850, 710)
            self.assertEqual(clipboard(), "abc")
            self.assertLess(flow.count((132, 230, 206), (665, 691, 780, 727)), 1300)
            flow.click(815, headers()[0])
            self.assertEqual(clipboard(), "Exit status 9")
            self.assertNotIn("abc", self.raw())


if __name__ == "__main__":
    unittest.main(verbosity=2)
