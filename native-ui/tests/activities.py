"""Drive the host's activity cards over a real Bash with local event files."""

import json
import subprocess
import unittest
from pathlib import Path

import flow
from editor import clipboard
from events import copy, open_draft
from flow import capture, click, screen, wait, x
from layout import drag, headers

from plugins import copy_draft


class Activities(flow.Desktop):
    def setUp(self):
        self.log = Path.home() / self._testMethodName
        self.shell()

    def emit(self, **record):
        with self.log.open("a") as out:
            print(json.dumps(record, ensure_ascii=False), file=out)

    def test_acp_compact_observer_retains_tool_title_and_only_copies_public_detail(
        self,
    ):
        def update(key, kind, **fields):
            self.emit(
                method="session/update",
                params={
                    "sessionId": "s",
                    "update": {"sessionUpdate": kind, "toolCallId": key, **fields},
                },
            )

        update(
            "one", "tool_call", title="Read guide", status="pending", rawInput="private"
        )
        update("two", "tool_call", title="Check notes", status="failed")
        with self.window("--events", self.log, "--observe") as app:
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("windowsize", win, 540, 440)
            x("key", "F6")
            wait("two ACP activities", lambda: len(headers()) == 2)
            before = self.frame()
            update("one", "tool_call_update", status="completed", rawOutput="private")

            def copied_finished():
                click(478, headers()[0])
                return clipboard() == "Read guide   ·   completed"

            wait("title retained on completion", copied_finished)
            old = headers()[1]
            click(434, 72)
            wait("folded at minimum width", lambda: headers()[1] < old - 24)
            x("key", "ctrl+shift+e")
            click(478, headers()[1])
            self.assertEqual(clipboard(), "Check notes   ·   failed")
            self.assertEqual(self.frame(), before)

    def test_claude_hook_keeps_same_name_events_and_permissions_in_terminal(self):
        self.log.touch()

        def hook(phase):
            payload = {
                "session_id": "local",
                "hook_event_name": phase,
                "tool_name": "Read",
                "tool_input": {"file_path": "private"},
            }
            subprocess.run(
                [flow.ROOT / "target/release/gladterm-claude", "--hook", self.log],
                input=json.dumps(payload),
                text=True,
                timeout=5,
                check=True,
            )

        hook("PreToolUse")
        hook("PreToolUse")
        hook("PostToolUse")
        with self.window("--events", self.log):
            before = self.frame()
            x("key", "F6")
            wait("two starts and a separate end", lambda: len(headers()) == 3)
            self.assertEqual(copy(2), "Read   ·   PostToolUse")
            hook("PermissionRequest")
            wait("separate request", lambda: len(headers()) == 4)
            click(835, 72)
            wait(
                "finished event folded",
                lambda: screen().getpixel((880, headers()[2])) == (28, 42, 60),
            )
            self.assertEqual(copy(3), "Read   ·   PermissionRequest")
            self.assertEqual(copy(0), "Read   ·   PreToolUse")
            self.assertNotIn("private", self.log.read_text())
            x("key", "y", "Return")
            self.assertEqual(before, self.frame())

    def test_progress_preserves_selection_and_bulk_fold_reveals_failures(self):
        def tests(progress):
            self.emit(
                task="Integration tests",
                detail="Testing **中文输入** and clipboard selection.",
                status="running",
                progress=progress,
            )

        built = "Compiled **12 crates** with the `release` profile."
        failed = "Expected `42`, received `41` in **scrollback**."
        self.emit(task="Build workspace", detail=built, status="done")
        self.emit(task="Check terminal output", detail=failed, status="failed")
        tests(40)
        self.emit(
            task="Package Linux build",
            detail="Waiting for integration tests.",
            status="pending",
        )

        with self.window("--events", self.log, plugin=flow.ROOT / "plugins/tasks.lua"):
            before = self.frame()
            x("key", "F6")
            wait("four activities", lambda: len(headers()) == 4)
            first, second, running, last = headers()

            def bar(percent):
                image = screen()
                edge = 24 + int(892 * percent / 100)
                return image.getpixel((edge - 4, running + 23)) == (
                    157,
                    207,
                    255,
                ) and image.getpixel((edge + 4, running + 23)) == (48, 69, 92)

            wait("40 percent track", lambda: bar(40))
            self.assertEqual(
                drag(running + 42, running + 42),
                "Testing 中文输入 and clipboard selection.",
            )
            self.assertEqual(copy(0), built)
            tests(65)
            wait("progress-only update", lambda: bar(65))
            x("key", "ctrl+c")
            self.assertEqual(clipboard(), "Testing 中文输入 and clipboard selection.")
            click(42, running)
            wait("manually collapsed", lambda: headers()[3] < last - 24)
            tests(80)
            wait("collapsed track updates", lambda: bar(80))
            self.assertLess(headers()[3], last - 24)
            click(42, running)
            wait("details restored", lambda: headers()[3] == last)
            capture("activities")
            click(835, 72)
            wait(
                "collapse finished, leave failures open",
                lambda: headers()[1] < second - 24,
            )
            self.assertEqual(copy(1), failed)
            self.assertEqual(copy(2), "Testing **中文输入** and clipboard selection.")
            open_draft()
            click(879, headers()[1])
            self.assertEqual(copy_draft(), "> " + failed + "\n")
            click(835, 72)
            wait("expand finished", lambda: headers()[1] == second)
            click(42, first)
            wait("build folded", lambda: headers()[1] < second - 24)
            self.emit(task="Build workspace", detail=built, status="failed")
            wait(
                "same text but different state opens the card",
                lambda: headers()[1] == second,
            )
            self.assertEqual(copy_draft(), "> " + failed + "\n")
            self.assertEqual(before, self.frame())

    def test_codex_two_calls_approval_and_new_turn(self):
        def tool(key, phase, turn="a"):
            self.emit(
                event="item/" + phase,
                threadId="s",
                turnId=turn,
                item="commandExecution",
                itemId=key,
            )

        tool("one", "started")
        tool("two", "started")
        with self.window("--events", self.log):
            before = self.frame()
            x("key", "F6")
            wait("both commands", lambda: len(headers()) == 2)
            self.assertEqual(copy(1), "commandExecution   ·   Started")
            tool("two", "completed")
            finished = "commandExecution   ·   Finished"
            wait("second finished", lambda: copy(1) == finished)
            self.assertEqual(len(headers()), 2)
            self.assertEqual(copy(), "commandExecution   ·   Started")
            self.emit(
                event="item/commandExecution/requestApproval", threadId="s", requestId=3
            )
            wait(
                "approval warning",
                lambda: flow.count((56, 35, 46), (24, 140, 916, 205)) > 2000,
            )
            click(835, 72)
            wait(
                "second folded",
                lambda: screen().getpixel((880, headers()[1])) == (28, 42, 60),
            )
            self.assertEqual(copy(), "commandExecution   ·   Started")
            x("key", "y", "Return")
            self.assertEqual(before, self.frame())
            self.emit(event="serverRequest/resolved", threadId="s", requestId=3)
            tool("one", "completed")
            wait("first finished", lambda: copy() == finished)
            click(835, 72)
            wait(
                "both folded",
                lambda: screen().getpixel((880, headers()[0])) == (28, 42, 60),
            )
            self.emit(event="turn/started", threadId="s", turnId="b")
            tool("one", "completed", "b")
            wait(
                "fresh turn even with same name and phase",
                lambda: (
                    len(headers()) == 1
                    and screen().getpixel((879, headers()[0])) != (28, 42, 60)
                ),
            )
            self.assertEqual(copy(), finished)
            self.assertEqual(before, self.frame())


if __name__ == "__main__":
    unittest.main(verbosity=2)
