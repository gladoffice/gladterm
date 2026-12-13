"""Run Claude Code startup offline and exercise the private viewer link. No login."""

import json
import shutil
import socket
import statistics
import subprocess as sp
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent


class Viewer(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(dir="/tmp")
        self.addCleanup(directory.cleanup)
        self.work = Path(directory.name)
        self.project = self.work / "sample"
        self.project.mkdir()
        (self.work / "home").mkdir()
        self.env = {
            "HOME": str(self.work / "home"),
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
            "GLADTERM_CLAUDE_SOCKET": str(self.work / "viewer.sock"),
        }
        self.server = socket.socket(socket.AF_UNIX)
        self.addCleanup(self.server.close)
        self.server.bind(self.env["GLADTERM_CLAUDE_SOCKET"])
        self.server.listen()
        self.server.settimeout(12)

    def cli(self, *args):
        claude = shutil.which("claude")
        if not claude:
            self.fail("Install a standalone Claude Code CLI and put it on PATH.")
        # Expose only system binaries, machine policy, a new HOME and the fixture directory.
        command = [
            "bwrap", "--unshare-all", "--die-with-parent", "--new-session",
            "--ro-bind", "/usr", "/usr", "--ro-bind-try", "/etc/claude-code", "/etc/claude-code",
            "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
            "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
            "--bind", self.work, self.work, "--ro-bind", claude, "/opt/claude",
            "--chdir", self.project, "--", "/opt/claude", *args,
        ]
        return sp.Popen(command, cwd=self.project, env=self.env, stdin=sp.DEVNULL)

    def test_viewer_cannot_insert_without_a_composer(self):
        plugin = shutil.copytree(HERE / "draft-bridge", self.work / "draft-bridge")
        # Give the viewer time to issue commands before --init-only exits.
        delay = {"type": "command", "command": "/usr/bin/sleep 3"}
        settings = {"hooks": {"SessionStart": [{"hooks": [delay]}]}}
        with self.cli("--init-only", "--plugin-dir", plugin, "--settings", json.dumps(settings)) as cli:
            link, _ = self.server.accept()
            link.settimeout(3)
            with link, link.makefile("r", encoding="utf-8") as lines:
                self.assertEqual(json.loads(lines.readline()), {"event": "ready"})

                def request(op, **fields):
                    start = time.perf_counter_ns()
                    wire = json.dumps({"op": op, **fields}, ensure_ascii=False)
                    link.sendall((wire + "\n").encode())
                    result = json.loads(lines.readline())
                    print(f"{op}: {result['event']}, {(time.perf_counter_ns() - start) / 1e6:.2f} ms")
                    return result

                self.assertEqual(request("read"), {"event": "read", "text": "", "cursor": 0})
                self.assertEqual(request("insert", text="A中😀"), {
                    "event": "insert", "isFilled": False, "refusal": "no_composer",
                })
                self.assertEqual(request("unknown")["event"], "error")
            self.assertEqual(cli.wait(timeout=10), 0)

    def settings(self):
        command = ["/usr/bin/python3", "-I", "-B", HERE / "settings.py"]
        return sp.check_output(command, cwd=self.project, env=self.env)

    def test_viewer_receives_session_start_without_a_mod(self):
        settings = self.work / "settings.json"
        settings.write_bytes(self.settings())
        with self.cli("--init-only", "--settings", settings) as cli:
            self.assertEqual(cli.wait(timeout=12), 0)
        event = self.receive()
        self.assertTrue(event.pop("session_id"))
        self.assertEqual(event, {"event": "ready", "settings": True})

    def receive(self):
        link, _ = self.server.accept()
        link.settimeout(2)
        with link, link.makefile("r", encoding="utf-8") as lines:
            return json.loads(lines.read())

    def test_observer_sends_empty_final_and_omits_tool_data(self):
        # Exercise only our command with local examples. Claude and a model are not involved.
        hooks = json.loads(self.settings())["hooks"]
        times = []

        def observe(name, **fields):
            start = time.perf_counter_ns()
            data = {"hook_event_name": name, "cwd": "/sample", "session_id": "local", **fields}
            command = hooks[name][0]["hooks"][0]["command"]
            result = sp.run(["/bin/bash", "-c", command], cwd=self.project, env=self.env, text=True,
                            input=json.dumps(data), capture_output=True, timeout=3, check=True)
            self.assertEqual(result.stdout, "")
            payload = self.receive()
            self.assertEqual(payload.pop("session_id"), "local")
            times.append((time.perf_counter_ns() - start) / 1e6)
            return payload

        for index, delta in enumerate(["One\n", "二😀\n", ""]):
            batch = {"message_id": "example", "index": index, "delta": delta, "final": not delta}
            self.assertEqual(observe("MessageDisplay", **batch), {"event": "message", **batch})
        for name in ("PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"):
            payload = observe(name, tool_name="Read", tool_input={"file_path": "private"}, tool_response="private")
            self.assertEqual(payload, {"event": "tool", "name": "Read", "phase": name})
        self.assertEqual(observe("Interrupt", reason="stop"), {"event": "interrupt", "reason": "stop"})
        for name in ("Stop", "StopFailure"):
            self.assertEqual(observe(name, last_assistant_message="private"), {"event": "hook", "name": name})
        print(f"observer commands: {len(times)}, median {statistics.median(times):.2f} ms, max {max(times):.2f} ms")


if __name__ == "__main__":
    unittest.main(verbosity=2)
