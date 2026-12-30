"""Public CLI output with no desktop, daemon, terminal or inherited profile."""

import json
import os
import subprocess as sp
import tempfile
import unittest
from pathlib import Path

APP = Path(__file__).resolve().parents[1] / "target/release/gladterm"


class OfflineCliTests(unittest.TestCase):
    def setUp(self):
        self.home = self.enterContext(tempfile.TemporaryDirectory())
        self.env = {"HOME": self.home, "XDG_RUNTIME_DIR": self.home, "LANG": "C.UTF-8"}

    def cli(self, *args, stdout=sp.PIPE, stderr=sp.PIPE, code=0):
        p = sp.run(
            [APP, *args],
            check=False,
            env=self.env,
            cwd=self.home,
            timeout=10,
            stdin=sp.DEVNULL,
            stdout=stdout,
            stderr=stderr,
            text=True,
        )
        self.assertEqual(p.returncode, code, (args, p.stderr))
        if not code:
            self.assertEqual(p.stderr, "", args)
        return p

    def error(self, code, name, *args):
        p = self.cli(*args, code=code)
        self.assertEqual(p.stdout, "", args)
        error = json.loads(p.stderr)
        self.assertEqual(set(error), {"code", "error"})
        self.assertEqual(error["code"], name, args)
        return error["error"]

    def test_usage_before_discovery(self):
        for args, hint in [
            (("window", "no-such-command"), "window --help"),
            (("terminal", "resize", "65536", "24"), "COLS"),
            (("terminal", "read", "--lines", "-1"), "--lines"),
            (("events", "--timeout", "NaN"), "--timeout"),
            (("dock", "resize", "left", "--by", "1e90"), "--by"),
            (("file", "open", ""), "PATH"),
            (("file", "open"), "PATH"),
            (("agent", "wait", "--timeout"), "--timeout"),
            (("agent", "wait", "--until", "never"), "--until"),
            (("window", "get", "--window", "1", "--window", "2"), "--window"),
            (("window", "get", "--help=false"), "--help"),
            (("pane", "list", "--json"), "--json"),
            (("file", "extract", "中文 file.zip", "--password-stdin"), "password"),
        ]:
            with self.subTest(args=args):
                at = 1 if args[0] == "events" else 2
                self.assertIn(
                    hint, self.error(6, "usage", *args[:at], "--json", *args[at:])
                )

    def test_output_without_a_window_or_service(self):
        for words, fields in [
            (("window", "list"), {"windows"}),
            (("guide", "commands"), {"text", "topic"}),
            (("skill",), {"text", "path"}),
            (("settings", "schema"), {"schema"}),
            (("shortcut", "schema"), {"schema"}),
        ]:
            with self.subTest(words=words):
                reply = json.loads(self.cli(*words, "--json").stdout)
                self.assertEqual(set(reply), fields)
        self.assertIn(
            "gladterm open", self.error(3, "missing", "window", "get", "--json")
        )
        self.assertIn(
            "--session", self.error(3, "missing", "terminal", "get", "--json")
        )
        self.assertIn(
            "--session",
            self.error(6, "usage", "terminal", "get", "--current", "--json"),
        )
        self.assertIn("service", self.error(1, "failed", "status", "--json"))
        self.assertEqual(self.cli("wait", "bad", code=1).stdout, "")
        self.assertEqual(self.cli("cli", "list", "--json", code=1).stdout, "")

    def test_names_and_program_arguments_do_not_select_json(self):
        for args in [
            ("window", "rename", "--", "--json"),
            ("window", "rename", "--", "-计划 甲"),
            ("window", "new", "--title", "--json"),
            ("window", "new", "--", "test", "--json"),
        ]:
            p = self.cli(*args, code=3)
            self.assertTrue(p.stderr.startswith("No GladTerm window"), p.stderr)

    def test_help_before_connecting(self):
        for name in [
            "serve",
            "mobile",
            "stop",
            "list",
            "close",
            "explain",
            "wait",
            "open",
            "attach",
            "run",
            "codex",
            "claude",
            "inline",
            "commands",
            "cli",
            "actions",
            "lua",
            "mcp",
        ]:
            with self.subTest(name=name):
                self.assertIn(name, self.cli(name, "--help").stdout)

    def test_bad_launch_arguments_do_not_need_a_service(self):
        for args, hint in [
            (("open", "--"), "program"),
            (("open", "--cd"), "--cd"),
            (("open", "--unknown"), "--unknown"),
            (("run", "--native"), "NAME"),
            (("run", "agent", "--resume"), "--resume"),
            (("attach",), "session"),
            (("close", "bad"), "list"),
            (("explain", "bad", "--screen"), "list"),
            (("--socket", "", "list"), "--socket"),
        ]:
            with self.subTest(args=args):
                p = self.cli(*args, code=6)
                self.assertEqual(p.stdout, "")
                self.assertIn(hint, p.stderr)
        self.assertIn("list", self.cli("--socket", "absent", "list", "--help").stdout)

    def test_a_pager_can_leave_before_the_first_write(self):
        read, write = os.pipe()
        os.close(read)
        with os.fdopen(write, "wb") as pipe:
            self.cli("window", "bad", stderr=pipe, code=6)
            for line in (
                "--version",
                "--help",
                "commands --markdown",
                "actions --json",
                "guide commands",
                "cli list-windows",
                "complete term",
                "mcp --help",
            ):
                with self.subTest(line=line):
                    self.cli(*line.split(), stdout=pipe)
