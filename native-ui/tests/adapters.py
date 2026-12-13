"""Install a single-file adapter and drive a real Bash through its PTY."""

import json
import os
import subprocess as sp
import unittest
from pathlib import Path

import flow
from actions import buttons
from crash import window
from editor import clipboard
from events import copy
from forms import form, open_form, paste, submit
from layout import headers

from plugins import command, copy_draft, plugin


def three_rows():
    return flow.count((51, 68, 87), (20, 732, 918, 739)) > 550


def can_review():
    return flow.count((132, 230, 206), (665, 691, 780, 727)) > 1300


def open_editor():
    flow.x("key", "F6")
    flow.wait("event reader", flow.reader)
    flow.x("key", "ctrl+shift+e")
    flow.wait("shell draft", three_rows)


class Adapters(flow.Desktop):
    def status_session(self):
        name = "status.adapter.lua"
        plugin("install", flow.ROOT / "plugins" / name)
        self.addCleanup(plugin, "remove", name)
        self.sid = int(sp.check_output([*flow.CLI, "run", "status", "--detach"]))
        self.addCleanup(self.api.call, "close", id=self.sid)
        flow.wait("interactive Bash", lambda: "bracketed" in self.frame()["modes"])
        return Path.home() / ".config/gladterm/plugins" / name

    def test_follow_up_uses_installed_questions_and_real_bash_result(self):
        installed = self.status_session()
        with self.window():
            command("true")
            command("(exit 7)")
            flow.wait("two results", lambda: self.raw().count("status$") == 3)
            before = self.frame()
            open_editor()
            flow.wait("recent prompts", lambda: len(headers()) == 2)
            flow.x("type", "Build report")
            open_form()
            flow.click(158, 603)
            paste("请说明还需要哪些信息。")
            flow.capture("follow-up")
            submit()
            flow.wait("question added", three_rows)
            first = (
                "Build report\n> Prompt 2\n> Exit status 7\n"
                "Which details would help diagnose this result?\n请说明还需要哪些信息。"
            )
            self.assertEqual(copy_draft(), first)
            installed.write_text(
                installed.read_text().replace(
                    "What does this exit status tell us?", "如何解释这个退出码？"
                )
            )
            flow.x("key", "F5")
            flow.wait("reloaded", lambda: len(headers()) == 2 and three_rows())
            open_form(1)
            flow.click(133, 643)
            submit()
            flow.wait("draft without details", lambda: not form())
            self.assertEqual(copy_draft(), first + "\n> Prompt 1\n如何解释这个退出码？")
            flow.click(720, 710)
            self.assertFalse(
                flow.review(), "Multi-line text cannot be pasted into Bash"
            )
            self.assertEqual(self.frame(), before)

    def test_slash_picker_expands_a_line_without_taking_over_enter(self):
        self.status_session()
        with self.window():
            command("true")
            command("false")
            open_editor()
            flow.wait("empty Bash prompt", can_review)
            before = self.raw()
            flow.x("type", "/")
            flow.wait(
                "command choices",
                lambda: flow.count((34, 70, 80), (25, 490, 915, 735)) > 5000,
            )
            flow.capture("slash-commands")
            flow.x("key", "Down", "Tab")
            self.assertEqual(copy_draft(), "ls -la")
            flow.x("type", "/he")
            flow.x("key", "Tab")
            flow.x("type", "pwd")
            self.assertEqual(copy_draft(), "help pwd")
            flow.x("type", "/status")
            flow.x("key", "Return")
            flow.x("type", "/br")
            flow.x("key", "Tab")
            self.assertEqual(copy_draft(), "/status\ngit branch --show-current")
            flow.x("type", "/files")
            flow.x("key", "Escape", "Tab")
            self.assertEqual(copy_draft(), "/files")
            self.assertEqual(self.raw(), before)

    def test_command_picker_keeps_the_caret_visible_in_a_compact_window(self):
        self.status_session()
        with self.window() as app:
            open_editor()
            wid = flow.x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            flow.x("windowsize", wid, 540, 360)
            flow.x("type", "/")
            flow.wait(
                "commands at minimum size",
                lambda: flow.count((34, 70, 80), (20, 72, 515, 325)) > 2500,
            )
            # Text cursor and the input border must still be above the footer.
            self.assertGreater(flow.count((132, 230, 206), (38, 231, 66, 316)), 20)
            self.assertGreater(flow.count((51, 68, 87), (20, 310, 518, 326)), 350)
            flow.x("key", "Up", "Tab")
            self.assertEqual(copy_draft(), "git status --short")
            self.assertNotIn("git status", self.raw())
            flow.x("type", "/")
            flow.wait(
                "first command",
                lambda: flow.count((34, 70, 80), (26, 194, 515, 220)) > 2500,
            )
            flow.x(
                "mousemove",
                150,
                210,
                "click",
                "--repeat",
                2,
                "5",
                "mousemove",
                700,
                500,
            )
            flow.x("key", "Tab")
            self.assertEqual(copy_draft(), "help ")

    def test_confirmed_paste_is_recalled_but_cancelled_review_is_not(self):
        self.status_session()
        with self.window():
            open_editor()
            flow.wait("Bash prompt", can_review)
            flow.x("type", "cancelled")
            flow.click(720, 710)
            flow.wait("first review", flow.review)
            flow.x("key", "Escape")
            flow.wait("back to Bash", lambda: not flow.review())
            flow.x("key", "F6")
            flow.wait("reopened", can_review)
            flow.x("key", "ctrl+a", "alt+1")
            flow.click(720, 710)
            flow.wait("second review", flow.review)
            flow.click(860, 25)
            flow.wait("accepted paste", lambda: "status$ pwd" in self.raw())
            flow.x("key", "F6")
            flow.wait("shell draft", three_rows)
            flow.x("key", "ctrl+a")
            flow.x("type", "scratch")
            flow.x("key", "ctrl+r", "Down", "Return")
            self.assertEqual(copy_draft(), "pwd")
            self.assertIn("status$ pwd", self.raw())

    def test_select_text_apply_template_and_paste_without_enter(self):
        self.status_session()
        with self.window():
            command("true")
            command("sh -c 'exit 7'")
            (log,) = Path.home().glob("events-*/events.jsonl")
            flow.wait("two results", lambda: len(log.read_bytes().splitlines()) == 3)
            open_editor()
            flow.wait("empty Bash prompt", can_review)
            flow.click(*buttons()[0])
            self.assertEqual(copy_draft(), "pwd")
            flow.x("key", "alt+2")
            self.assertEqual(copy_draft(), "help pwd")
            flow.x("key", "Right")
            flow.capture("adapter-input")
            flow.click(720, 710)
            flow.wait("review on the original screen", flow.review)
            self.assertNotIn("help pwd", self.raw())
            flow.click(864, 25)
            flow.wait("paste into Bash", lambda: "status$ help pwd" in self.raw())
            self.assertEqual(self.frame()["cursor"][0], len("status$ help pwd"))
            self.assertEqual(len(log.read_bytes().splitlines()), 3)
            flow.x("key", "Return")
            flow.wait("manual Enter ran help", lambda: "pwd: pwd" in self.raw())
            flow.x("type", "pending")
            flow.x("key", "ctrl+a")
            flow.wait(
                "cursor before pending input", lambda: self.frame()["cursor"][0] == 8
            )
            flow.x("key", "F6")
            flow.wait("retained draft", three_rows)
            self.assertFalse(can_review())
            flow.click(850, 710)
            self.assertEqual(clipboard(), "help pwd")
            self.assertIn("status$ pending", self.raw())

    def test_reload_templates_and_cancel_review_on_background_output(self):
        installed = self.status_session()
        trigger = self.output_trigger()
        with self.window():
            command('(read go < "$HOME/trigger"; echo changed) &')
            flow.wait("new prompt", lambda: self.raw().count("status$") == 2)
            open_editor()
            flow.wait("review available", can_review)
            flow.x("key", "alt+1")
            self.assertEqual(copy_draft(), "pwd")
            installed.write_text(
                installed.read_text().replace('text = "pwd"', 'text = "whoami"')
            )
            flow.x("key", "F5")
            flow.wait(
                "templates reloaded", lambda: len(buttons()) == 3 and can_review()
            )
            flow.x("key", "ctrl+a", "alt+1")
            self.assertEqual(copy_draft(), "whoami")
            flow.click(720, 710)
            flow.wait("review", flow.review)
            os.write(trigger, b"go\n")
            flow.wait("invalidated by background output", lambda: not flow.review())
            changed = self.raw()
            self.assertIn("status$ changed\n", changed)
            flow.x("key", "Return")
            flow.x("key", "F6")
            flow.wait("draft recovered", three_rows)
            flow.click(850, 710)
            self.assertEqual(clipboard(), "whoami")
            self.assertEqual(self.raw(), changed)
            self.assertNotIn("whoami", self.raw())

    def test_manual_log_cannot_bind_templates_or_request_paste(self):
        installed = self.status_session()
        (log,) = Path.home().glob("events-*/events.jsonl")
        with self.window("--events", log, plugin=installed):
            command("false")
            flow.wait("exit recorded", lambda: self.raw().count("status$") == 2)
            open_editor()
            flow.x("type", "local")
            flow.x("key", "alt+1")
            flow.click(850, 710)
            self.assertEqual(clipboard(), "local")
            self.assertFalse(can_review())
            self.assertNotIn("local", self.raw())
            open_form()
            submit()
            flow.wait("built-in question only", three_rows)
            self.assertEqual(
                copy_draft(),
                "local\n> Prompt 1\n> Exit status 1\nWhat does this activity mean?",
            )
            self.assertFalse(can_review())

    def test_readonly_result_keeps_unicode_templates_local(self):
        installed = self.status_session()
        installed.write_text(
            installed.read_text()
            .replace("readonly = false", "readonly = true")
            .replace('text = "pwd"', 'text = "说明【${selection}】"')
        )
        with self.window():
            before = self.raw()
            open_editor()
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input="中文👩‍💻".encode(),
                check=True,
            )
            flow.x("key", "ctrl+v", "ctrl+a", "alt+1")
            flow.click(850, 710)
            flow.wait(
                "wrapped Unicode selection", lambda: clipboard() == "说明【中文👩‍💻】"
            )
            self.assertFalse(can_review())
            self.assertEqual(self.raw(), before)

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
                "readonly = false",
                'readonly = false, actions = {{id="send",label="Send"}}',
            )
            + "\ninput = nil\n"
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
