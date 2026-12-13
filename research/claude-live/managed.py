"""Drive ./gladterm claude against an isolated, unmodified Claude Code executable."""

import argparse
import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow
from crash import window
from events import copy, open_draft, review_available
from layout import drag, headers

from plugins import copy_draft

HOME = Path.home()
SERVICE = HOME / "private '会话' $logs"
PROJECT = "/demo project"


class Managed(flow.Desktop):
    @classmethod
    def setUpClass(cls):
        if os.getenv("GLADTERM_NATIVE_TEST") != "1":
            raise RuntimeError("Run via native-ui/tests/run.sh")
        SERVICE.mkdir(mode=0o700)
        flow.CLI[-1] = str(SERVICE / "control")
        binaries = flow.ROOT / "target/release"
        adapter = binaries / "gladterm-claude"
        stock = os.environ["GLADTERM_CLAUDE"]
        env = {
            "HOME": "/home/demo",
            "PATH": "/opt:/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
        }
        # fmt: off
        cmd = [
            "bwrap", "--unshare-all", "--die-with-parent", "--new-session",
            "--ro-bind", "/usr", "/usr", "--ro-bind-try", "/etc/claude-code", "/etc/claude-code",
            "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib",
            "--symlink", "usr/lib64", "/lib64", "--proc", "/proc", "--dev", "/dev",
            "--tmpfs", "/tmp", "--dir", "/home/demo", "--dir", PROJECT, "--chdir", "/",
            "--bind", SERVICE, SERVICE, "--ro-bind", adapter, adapter,
            "--ro-bind", binaries / "gladtermd", "/opt/gladtermd",
        ]
        if args.theme:
            # Only the optional first-run theme picker needs the normal connection check.
            cmd.extend(["--share-net", "--ro-bind", "/etc/resolv.conf", "/etc/resolv.conf",
                        "--ro-bind", "/etc/ssl/certs", "/etc/ssl/certs", "--ro-bind", stock, "/opt/claude"])
        else:
            # Add only the real CLI's one-shot startup flag, without a model or login.
            init = HOME / "init"
            init.write_text('#!/bin/sh\nexec /opt/stock/claude --init-only "$@"\n')
            init.chmod(0o700)
            (HOME / "config").mkdir(mode=0o700)
            cmd.extend(["--bind", HOME / "config", "/home/demo/.claude", "--dir", "/other"])
            cmd.extend(["--ro-bind", stock, "/opt/stock/claude", "--ro-bind", init, "/opt/claude"])
        # fmt: on
        cmd.extend(["/opt/gladtermd", flow.CLI[-1]])
        daemon = sp.Popen(cmd, stdin=sp.DEVNULL, env=env)
        cls.addClassCleanup(daemon.wait, timeout=5)
        cls.addClassCleanup(daemon.terminate)
        flow.wait("isolated daemon", (SERVICE / "control").is_socket)
        cls.api = flow.Connection(flow.CLI[-1])
        cls.addClassCleanup(cls.api.close)

    def test_start_reconnect_and_quote(self):
        with window(cli=[*flow.CLI, "claude", "--cd", PROJECT]):
            (entry,) = self.api.call("list")["sessions"]
            self.sid = entry["id"]
            self.addCleanup(self.api.call, "close", id=self.sid)
            (folder,) = SERVICE.glob("events-*")
            config = folder / "settings.json"
            log = folder / "events.jsonl"
            flow.wait("init-only finished", lambda: self.frame()["exit"])
            self.assertTrue(log.stat().st_size, self.raw())
            (start,) = log.read_text().splitlines()
            ready = json.loads(start)
            self.assertEqual(ready["event"], "ready")
            self.assertTrue(ready["session_id"])
            self.assertEqual(set(ready), {"event", "session_id"})
            self.assertEqual(config.stat().st_mode & 0o777, 0o600)
            flow.x("key", "F6")
            flow.wait(
                "Claude Code started",
                lambda: (
                    flow.reader()
                    and flow.count((25, 56, 49), (20, 110, 920, 161)) > 1600
                ),
            )
            self.assertEqual(drag(90, 135), "Claude Code\nSession started")
            flow.x("key", "F6")
            flow.wait("original PTY", lambda: not flow.reader())

        flow.wait(
            "detached", lambda: not self.api.call("list")["sessions"][0]["controlled"]
        )
        with self.window():
            flow.x("key", "F6")
            flow.wait("restored event binding", flow.reader)
            self.assertEqual(drag(90, 135), "Claude Code\nSession started")
            before = self.frame()
            # No real model connection. Run the generated hook command with
            # sample message batches to exercise the remainder of the pipeline.
            hooks = json.loads(config.read_text())["hooks"]
            command = hooks["MessageDisplay"][0]["hooks"][0]["command"]
            for index, delta in enumerate(["first line\n", "第二行😀", ""]):
                payload = {
                    "hook_event_name": "MessageDisplay",
                    "message_id": "example",
                    "session_id": ready["session_id"],
                    "index": index,
                    "delta": delta,
                    "final": not delta,
                }
                result = sp.run(
                    ["/bin/sh", "-c", command],
                    input=json.dumps(payload),
                    text=True,
                    capture_output=True,
                    check=True,
                    timeout=3,
                )
                self.assertEqual(result.stdout, "")
            flow.wait("sample assistant card", headers)
            self.assertEqual(copy(), "first line\n第二行😀")
            open_draft()
            flow.click(878, headers()[0])
            flow.x("type", "Explain")
            self.assertEqual(copy_draft(), "> first line\n> 第二行😀\nExplain")
            self.assertFalse(review_available())
            self.assertEqual(before, self.frame())
        self.doCleanups()
        flow.wait("settings and log removed", lambda: not folder.exists())

    def test_user_hooks_and_separate_projects(self):
        config = HOME / "config" / "settings.json"
        original = {
            "type": "command",
            "command": 'pwd >> "$HOME/.claude/projects-seen"',
        }
        settings = json.dumps({"hooks": {"SessionStart": [{"hooks": [original]}]}})
        config.write_text(settings)
        self.addCleanup(config.unlink)
        projects = [PROJECT, "/other"]
        sessions = []
        for project in projects:
            sid = int(
                sp.check_output([*flow.CLI, "claude", "--cd", project, "--detach"])
            )
            self.addCleanup(self.api.call, "close", id=sid)
            sessions.append(sid)
        for self.sid in sessions:
            flow.wait("init-only finished", lambda: self.frame()["exit"])
        self.assertEqual(config.read_text(), settings)
        self.assertCountEqual(
            (HOME / "config/projects-seen").read_text().splitlines(), projects
        )
        events = [
            json.loads(p.read_bytes()) for p in SERVICE.glob("events-*/events.jsonl")
        ]
        self.assertEqual([e["event"] for e in events], ["ready", "ready"])
        self.assertNotEqual(events[0]["session_id"], events[1]["session_id"])
        self.doCleanups()
        flow.wait(
            "both separate logs removed", lambda: not list(SERVICE.glob("events-*"))
        )

    def test_theme(self):
        with window(cli=[*flow.CLI, "claude", "--cd", PROJECT]):
            (entry,) = self.api.call("list")["sessions"]
            self.sid = entry["id"]
            self.addCleanup(self.api.call, "close", id=self.sid)
            flow.wait(
                "first run",
                lambda: "Hello, Claude!" in self.raw() or self.frame()["exit"],
            )
            self.assertIn("Auto", self.raw())
            self.assertEqual(
                self.api.call("foreground", id=self.sid)["target"]["program"], "claude"
            )
            flow.x("key", "Down")
            flow.wait(
                "Dark mode",
                lambda: any(
                    "Dark mode" in l and "❯" in l for l in self.raw().splitlines()
                ),
            )
            flow.x("key", "F6")
            flow.wait("events", flow.reader)
            open_draft()
            flow.x("type", "local only")
            self.assertEqual(copy_draft(), "local only")
            self.assertFalse(review_available())
            flow.x("key", "F6")
            flow.wait("original theme picker", lambda: not flow.reader())
            self.assertNotIn("local only", self.raw())
            flow.x("key", "Up")
            flow.wait(
                "Auto",
                lambda: any("Auto" in l and "❯" in l for l in self.raw().splitlines()),
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--theme",
        action="store_true",
        help="Allow the first-run connectivity check without login",
    )
    args, tests = parser.parse_known_args()
    if not tests:
        tests = (
            ["Managed.test_theme"]
            if args.theme
            else [
                "Managed.test_start_reconnect_and_quote",
                "Managed.test_user_hooks_and_separate_projects",
            ]
        )
    unittest.main(argv=[sys.argv[0], *tests], verbosity=2)
