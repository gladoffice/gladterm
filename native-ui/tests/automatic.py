"""Install a local Lua adapter, switch to plain Lens and re-evaluate on F5."""

import shutil
import unittest
from pathlib import Path

import flow
from actions import buttons
from flow import ROOT, click, editable, reader, wait, x

from plugins import choose, command, copy_draft, plugin


class Automatic(flow.Desktop):
    def test_auto_override_reload_and_remove(self):
        self.shell()
        script = Path.home() / "bash.auto.lua"
        shutil.copy(ROOT / "plugins/review.lua", script)
        plugin("install", script)
        installed = Path.home() / ".config/gladterm/plugins" / script.name
        self.addCleanup(installed.unlink, missing_ok=True)
        with self.window() as app:
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            command("echo 'OpenAI Codex (v0.177.4)'")
            # The command echo already contains the program name. Compare
            # frames only after Bash has produced its output and next prompt.
            wait(
                "Bash returned after printing the program name",
                lambda: self.raw().rstrip().endswith("OpenAI Codex (v0.177.4)\n$"),
            )
            original = self.frame()
            x("key", "F6")
            wait("matched Bash plugin", lambda: len(buttons()) == 3)
            x("type", "shutdown order")
            x("key", "alt+2")
            expected = (
                "Explain how this works and name one failure case. shutdown order"
            )
            wait("Lua transformed the draft", lambda: copy_draft() == expected)
            self.assertEqual(self.frame(), original)

            choose(win)
            flow.capture("prompt-plugins")
            x("key", "Home", "space", "Return")
            wait("manual Rust Lens", lambda: editable() and not buttons())
            self.assertEqual(copy_draft(), expected)
            choose(win)
            x("key", "Home", "Down", "space", "Return")
            wait("automatic again", lambda: len(buttons()) == 3)
            plugin("remove", script.name)
            x("key", "F5")
            wait("uninstalled adapter released", lambda: editable() and not buttons())
            self.assertEqual(copy_draft(), expected)
            x("key", "F6")
            wait("same terminal", lambda: not reader())
            command("echo $((7*9))")
            wait("normal input", lambda: "\n63\n" in self.raw())

    def test_explicit_and_observe_bypass_a_broken_adapter(self):
        self.shell()
        script = Path.home() / "bash.auto.lua"
        script.write_text('error("Fix the Bash adapter")')
        plugin("install", script)
        self.addCleanup(plugin, "remove", script.name)
        with self.window(plugin=ROOT / "plugins/lens.lua"):
            x("key", "F6")
            wait("manual plugin", editable)
            x("type", "/upper plain")
            click(733, 711)
            wait("manual transform", lambda: copy_draft() == "PLAIN")
        with self.window("--observe"):
            x("key", "F6")
            wait(
                "observed screen",
                lambda: flow.count((33, 55, 83), (15, 70, 920, 300)) > 350,
            )
            self.assertFalse(editable())
            before = self.frame()
            x("type", "should stay local")
            x("key", "F6")
            wait("returned to terminal", lambda: not reader())
            self.assertEqual(self.frame(), before)


if __name__ == "__main__":
    unittest.main(verbosity=2)
