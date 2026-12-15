"""Drive the managed client with protocol edge cases real agents rarely send."""

import json
import os
import socket
import subprocess as sp
import tempfile
import time
import unittest
from pathlib import Path

from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]

# Reverse request IDs may collide with outbound request IDs. Withdraw one
# without ending the turn, then reuse the ID on a different operation.
AGENT = """
import json

def send(**msg):
    print(json.dumps(dict(jsonrpc="2.0", **msg)), flush=True)

def read():
    return json.loads(input())

def ask(rpc, session, command):
    send(id=rpc, method="session/request_permission", params={
        "sessionId": session,
        "toolCall":{"toolCallId": command, "rawInput":{"command":command}},
        "options":[
            {"optionId":"forever","kind":"allow_always","name":"Always allow"},
            {"optionId":"yes","kind":"allow_once","name":"Allow once"},
        ]})

def cancelled(rpc):
    response = read()
    assert response["id"] == rpc and response["result"]["outcome"]["outcome"] == "cancelled"

send(id=read()["id"], result={"protocolVersion":1,"agentCapabilities":{}})
send(id=read()["id"], result={"sessionId":"active"})
first = read()
assert first["method"] == "session/prompt"
ask(0,"other","outside")
cancelled(0)
ask(first["id"], "active","private:old")
ask("second","active","private:next")
send(method="$/cancel_request", params={"requestId":first["id"]})
cancelled(first["id"])
ask(first["id"],"active","private:reused")
response = read()
assert response["id"] == "second" and response["result"]["outcome"] == {"outcome":"selected","optionId":"yes"}
assert read()["method"] == "session/cancel"
cancelled(first["id"])
send(id=first["id"],result={"stopReason":"cancelled"})
second = read()
assert second["params"]["prompt"][0]["text"] == "next message"
send(id=second["id"],result={"stopReason":"end_turn"})
read()
"""


class AcpTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {
            "HOME": str(self.home),
            "XDG_RUNTIME_DIR": str(self.home),
            "PATH": "/usr/bin:/bin",
        }
        self.service = self.home / f"gladterm-{os.getuid()}/control"

    def cli(self, *args):
        return sp.check_output(
            [ROOT / "gladterm", *args],
            env=self.env,
            cwd=self.home,
            timeout=6,
            text=True,
        ).strip()

    def start_agent(self, script):
        sid = int(self.cli("run", "python3", "--acp", "--detach", "--", "-c", script))
        self.addCleanup(self.cli, "stop")
        self.addCleanup(self.cli, "close", str(sid))
        self.directory = next(self.service.parent.glob("events-*"))
        self.log = self.directory / "events.jsonl"
        return sid

    def wait(self, name, data=None):
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            for line in self.log.read_text().splitlines(keepends=True):
                if line.endswith("\n"):
                    row = json.loads(line)
                    if row["event"] == name and (data is None or row["data"] == data):
                        return row.get("data")
            time.sleep(0.02)
        self.fail(f"Missing {name} in {self.log.read_text()}")

    def command(self, op, **args):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(4)
            sock.connect(str(self.directory / "acp.sock"))
            sock.sendall(json.dumps(dict(op=op, **args)).encode() + b"\n")
            with sock.makefile() as stream:
                return json.loads(stream.readline())

    def test_only_current_request_can_be_approved_and_stop_releases_the_next_turn(self):
        sid = self.start_agent(AGENT)
        self.wait("ready")
        controller = Connection(str(self.service))
        try:
            controller.call("claim", id=sid)
            # Diagnostic terminal keystrokes cannot suspend or feed ACP.
            controller.call("input", id=sid, data=list(b"\x13\x03\x1a"))
        finally:
            controller.close()
        self.assertEqual(
            self.command("prompt", after=0, text="hidden input"), "Accepted"
        )
        self.wait("permission", 3)
        self.assertIn("Rejected", self.command("decide", key=1, allow=True))
        self.assertIn("Rejected", self.command("decide", key=3, allow=True))
        self.assertIn("Rejected", self.command("prompt", after=1, text="busy"))
        self.assertIn(
            "private:next", self.command("inspect", key=2)["Review"]["detail"]
        )
        self.assertEqual(self.command("decide", key=2, allow=True), "Accepted")
        self.assertIn("Rejected", self.command("decide", key=2, allow=True))
        self.assertEqual(self.command("cancel", turn=1), "Accepted")
        self.wait("finished", "cancelled")
        self.assertIn("Rejected", self.command("prompt", after=0, text="stale"))
        self.assertEqual(
            self.command("prompt", after=1, text="next message"), "Accepted"
        )
        self.wait("finished", "end_turn")
        self.assertNotIn("private:", self.log.read_text())
        self.assertNotIn("hidden input", self.log.read_text())

    def test_unsupported_version_explains_how_to_recover(self):
        self.start_agent(
            """import json
print(json.dumps({"jsonrpc":"2.0","id":json.loads(input())["id"],"result":{"protocolVersion":7}}))
"""
        )
        self.assertIn("ACP v1", self.wait("failed"))
