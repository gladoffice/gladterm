"""Install and replace a real Lua Reader without touching the shell or its draft."""

import subprocess as sp
import unittest
from pathlib import Path

from flow import ROOT, Desktop, click, count, editable, screen, terminal_active, wait, x

from plugins import choose, copy_draft, title


def inspect(path):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=bytes(path), check=True)
    x("key", "p")
    wait("review new source", lambda: count((18, 46, 48), (60, 120, 880, 656)) > 3000)


def picker():
    return count((28, 62, 84), (210, 208, 725, 590)) > 2000


class LocalPlugin(Desktop):
    def test_install_and_enable_rules(self):
        self.shell()
        file = ROOT / "plugins/guide.json"
        installed = Path.home() / ".config/gladterm/plugins/guide.json"
        self.addCleanup(installed.unlink, missing_ok=True)
        with self.window() as app:
            choose(x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0])
            inspect(file)
            x("key", "y")
            wait("catalog refreshed", lambda: installed.exists() and picker())
            self.assertEqual(installed.read_bytes(), file.read_bytes())
            x("key", "space", "Return")
            wait(
                "rule styles a real XTerm reference in the shell",
                lambda: count((17, 53, 81), (10, 100, 930, 650)) > 1500,
            )
            self.assertIn("XTerm control", self.raw())

    def test_install_update_and_resume_draft(self):
        self.shell()
        file = Path.home() / "sample.lua"
        old = (ROOT / "plugins/lens.lua").read_text()
        new = old.replace("text:sub(8):upper()", '"new: " .. text:sub(8):upper()')
        file.write_text(old)
        installed = Path.home() / ".config/gladterm/plugins/sample.lua"
        self.addCleanup(installed.unlink, missing_ok=True)
        with self.window() as app:
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            before = self.raw()
            choose(win)
            wait("catalog", picker)
            screen().save(ROOT / "native-ui/target/plugin-install.png")
            inspect(file)
            self.assertFalse(installed.exists())
            x("key", "y")
            wait("installed", lambda: installed.exists() and picker())
            self.assertEqual(installed.read_text(), old)
            # Refreshed catalog highlights the installed row. Select it explicitly.
            x("key", "space", "Return")
            wait("Reader editor", editable)
            x("type", "/upper before")
            click(733, 711)
            wait(
                "original plugin transformed the draft",
                lambda: copy_draft() == "BEFORE",
            )
            choose(win)
            file.write_text(new)
            inspect(file)
            wait(
                "old line visible",
                lambda: count((56, 33, 43), (60, 120, 880, 656)) > 3000,
            )
            screen().save(ROOT / "native-ui/target/plugin-update.png")
            x("key", "BackSpace")
            wait("cancel leaves plugin intact", picker)
            self.assertEqual(installed.read_text(), old)

            inspect(file)
            # Another window edits the installed copy during review.
            local = old.replace("text:sub(8):upper()", "text:sub(8):lower()")
            installed.write_text(local)
            x("key", "y")
            wait("return after concurrent edit", picker)
            self.assertEqual(installed.read_text(), local)
            inspect(file)
            # Confirm the exact code that was displayed, even if the source changes.
            file.write_text('error("changed during review")')
            image = screen()
            y = next(
                y
                for y in range(830, 400, -1)
                if image.getpixel((814, y)) == (56, 189, 248)
            )
            click(814, y - 10)
            wait(
                "updated local copy", lambda: installed.read_text() == new and picker()
            )
            self.assertEqual(installed.stat().st_mode & 0o077, 0)
            x("key", "Escape")
            title(win, f"Session {self.sid}")
            wait("updated Reader paused", terminal_active)
            self.assertFalse(
                editable(), "closing Plugins must not activate changed code"
            )
            x("key", "F6")
            wait("explicitly reopen Reader", editable)
            wait("draft restored after update", lambda: copy_draft() == "BEFORE")
            x("type", "/upper after")
            click(733, 711)
            wait("updated Lua applied", lambda: copy_draft() == "new: AFTER")
            self.assertEqual(self.raw(), before)


if __name__ == "__main__":
    unittest.main(verbosity=2)
