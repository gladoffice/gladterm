"""Offline stock Codex TUI in a real shell. The test only edits an unsent prompt."""

import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path
from time import sleep

from inside import CONFIG

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow
from editor import clipboard
from events import draft_open, open_draft, review_available
from forms import open_form, paste, submit
from layout import headers

from plugins import command, copy_draft


def composer():
    return flow.count((56, 189, 248), (792, 645, 918, 683)) > 1500


class Draft(flow.Desktop):
    @classmethod
    def setUpClass(cls):
        if os.getenv("GLADTERM_NATIVE_TEST") != "1":
            raise RuntimeError("Run via native-ui/tests/run.sh")
        # The daemon and shell share a private PID and network namespace.
        # The outer GPUI process can only reach the daemon via its test socket.
        home = Path.home()
        (home / ".codex").mkdir()
        (home / ".codex/config.toml").write_text(
            CONFIG.replace('env_key = "GLADTERM_LOCAL_KEY"', "")
        )
        (home / "instructions").write_text("You are a helpful assistant.")
        # fmt: off
        argv=[
            "bwrap","--unshare-all","--die-with-parent","--new-session",
            "--ro-bind","/usr","/usr","--symlink","usr/bin","/bin",
            "--symlink","usr/lib","/lib","--symlink","usr/lib64","/lib64",
            "--proc","/proc","--dev","/dev","--tmpfs","/tmp",
            "--bind",home,"/home/test","--ro-bind",home/"instructions","/instructions",
            "--dir","/example","--chdir","/example","--ro-bind",codex,"/opt/codex",
            "--ro-bind",flow.ROOT/"target/release/gladtermd","/opt/gladtermd",
            "/opt/gladtermd","--engine",os.environ["GLADTERM_ENGINE"],"/home/test/control",
        ]
        # fmt: on
        env = {
            "HOME": "/home/test",
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "PS1": "$ ",
        }
        daemon = sp.Popen(argv, env=env)
        cls.addClassCleanup(daemon.wait, timeout=5)
        cls.addClassCleanup(daemon.terminate)
        flow.wait("isolated daemon", Path(flow.SOCKET).is_socket)
        cls.api = flow.Connection(flow.SOCKET)
        cls.addClassCleanup(cls.api.close)

    def test_follow_up_only_reaches_stock_codex_after_explicit_review(self):
        # Local records exercise the tool UI without invoking a model.
        path = Path.home() / "tool-events"
        with path.open("w") as out:
            for entry in [
                {
                    "event": "item/completed",
                    "item": "commandExecution",
                    "itemId": "tool",
                    "command": "private",
                    "aggregatedOutput": "secret",
                },
                {"event": "turn/completed", "status": "completed"},
            ]:
                print(
                    json.dumps(dict(threadId="demo", turnId="one", **entry)), file=out
                )
        self.start("/opt/codex", "--no-daemon")
        flow.wait("empty Codex", lambda: "Ask Codex to do anything" in self.raw())
        with self.window("--events", path):
            flow.x("key", "F6")
            flow.wait("one completed tool", headers)
            open_draft()
            open_form()
            flow.click(145, 604)
            paste("请列出验证方法。")
            submit()
            flow.wait("local question ready", review_available)
            prompt = (
                "> Shell command\n> commandExecution   ·   Finished\n"
                "What risks or unexpected effects should I check?\n请列出验证方法。"
            )
            self.assertEqual(copy_draft(), prompt)
            self.assertIn("Ask Codex to do anything", self.raw())
            flow.click(718, 663)
            flow.wait("explicit review", flow.review)
            self.assertNotIn("What risks", self.raw())
            flow.confirm_paste()
            flow.wait(
                "pasted into original TUI", lambda: "请列出验证方法。" in self.raw()
            )
            flow.x("type", " more")
            flow.wait(
                "unsent and editable", lambda: "请列出验证方法。 more" in self.raw()
            )

    def test_event_review_withdrawn_for_approval_and_nonempty_prompt(self):
        # Exercise negative states with a real idle Codex prompt and a local
        # test file. No model or real permission request is involved.
        path = Path.home() / "events"

        def emit(name, **fields):
            with path.open("a") as out:
                print(json.dumps(dict(event=name, threadId="demo", **fields)), file=out)

        emit("turn/completed", turnId="one", status="completed")
        self.start("/opt/codex", "--no-daemon")
        flow.wait("empty Codex", lambda: "Ask Codex to do anything" in self.raw())
        with self.window("--events", str(path)):
            flow.x("key", "F6")
            flow.wait(
                "completed", lambda: flow.count((17, 53, 81), (10, 90, 930, 210)) > 1500
            )
            open_draft()
            flow.wait("review offered", review_available)
            flow.x("type", "private")
            emit("item/permissions/requestApproval", requestId=7)
            flow.wait("permission blocks review", lambda: not review_available())
            flow.x("key", "Return", "y")
            flow.click(850, 666)
            self.assertEqual(clipboard(), "private\ny")
            self.assertIn("Ask Codex to do anything", self.raw())
            emit("serverRequest/resolved", requestId=7)
            emit("turn/started", turnId="two")
            emit("turn/completed", turnId="two", status="completed")
            flow.wait("new turn ready", review_available)
            flow.x("key", "F6")
            flow.wait("terminal", lambda: not flow.reader())
            flow.x("type", "original")
            flow.wait("original typed", lambda: "original" in self.raw())
            flow.x("key", "F6")
            flow.wait(
                "reloaded completed turn plus local draft",
                lambda: (
                    draft_open() and flow.count((17, 53, 81), (10, 90, 930, 210)) > 1500
                ),
            )
            self.assertFalse(review_available())
            flow.x("type", "et")
            flow.click(850, 666)
            self.assertEqual(clipboard(), "private\nyet")
            self.assertIn("original", self.raw())
            self.assertNotIn("private", self.raw())

    def test_approval_after_opening_review_blocks_paste_even_without_redraw(self):
        path = Path.home() / "review-events"
        path.write_text(
            '{"event":"turn/completed","threadId":"demo","turnId":"one","status":"completed"}\n'
        )
        self.start("/opt/codex", "--no-daemon")
        flow.wait("idle Codex", lambda: "Ask Codex to do anything" in self.raw())
        with self.window("--events", path):
            flow.x("key", "F6")
            flow.wait("event reader", flow.reader)
            open_draft()
            flow.wait("review offered", review_available)
            flow.x("type", "private draft")
            flow.click(718, 663)
            flow.wait("review", flow.review)
            before = self.frame()
            # Simulate the event channel leading the PTY. The original CLI
            # stays on its empty prompt throughout. Never submit to a model.
            with path.open("a") as out:
                out.write(
                    '{"event":"item/permissions/requestApproval","threadId":"demo","requestId":7}\n'
                )
            self.assertEqual(self.frame(), before)
            flow.confirm_paste()
            flow.wait("review closed", lambda: not flow.review())
            flow.x("key", "F6")
            flow.wait(
                "approval visible", lambda: draft_open() and not review_available()
            )
            self.assertEqual(copy_draft(), "private draft")
            self.assertIn("Ask Codex to do anything", self.raw())
            self.assertNotIn("private draft", self.raw())

    def test_review_multiline_and_protect_nonempty_prompt(self):
        self.start("/bin/bash", "--noprofile", "--norc", "-i")
        flow.wait("ready shell", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            command("/opt/codex --no-daemon")
            flow.wait("Codex", lambda: "Ask Codex to do anything" in self.raw())
            self.assertEqual(
                self.api.call("foreground", id=self.sid)["target"]["program"], "codex"
            )
            flow.x("key", "F6")
            flow.wait("Codex draft", composer)
            prompt = "Explain the current module.\n请用中文回答。"
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input=prompt.encode(),
                check=True,
            )
            flow.x("key", "ctrl+v")
            flow.wait("two-line local draft", lambda: copy_draft() == prompt)
            flow.x("key", "Right")
            self.assertNotIn("Explain the current", self.raw())

            # Startup animation and model warnings legitimately cancel a paste review.
            def idle():
                seq = self.frame()["seq"]
                sleep(0.65)
                return self.frame()["seq"] == seq

            flow.wait("idle TUI after startup redraws", idle)
            flow.capture("prompt-codex")
            flow.click(851, 666)
            flow.wait("review on original screen", flow.review)
            self.assertIn("Ask Codex", self.raw())
            flow.capture("prompt-review")
            flow.confirm_paste()
            flow.wait(
                "unsent in original TUI",
                lambda: all(line in self.raw() for line in prompt.splitlines()),
            )
            flow.x("type", " more")
            flow.wait(
                "editable original prompt", lambda: "中文回答。 more" in self.raw()
            )
            flow.capture("prompt-grid")
            flow.x("key", "F6")
            flow.wait("back to local draft", composer)
            flow.x("key", "ctrl+a")
            flow.x("type", "alternative")
            flow.click(851, 666)
            flow.wait("copy only", lambda: clipboard() == "alternative")
            self.assertTrue(flow.reader())
            self.assertNotIn("alternative", self.raw())
            flow.x("key", "F6")
            flow.wait(
                "original draft still intact",
                lambda: not flow.reader() and "中文回答。 more" in self.raw(),
            )


if __name__ == "__main__":
    codex = sys.argv.pop(1)
    unittest.main(verbosity=2)
