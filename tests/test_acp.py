"""Drive the managed client with protocol edge cases real agents rarely send."""

import json
import os
import select
import signal
import socket
import subprocess as sp
import sys
import tempfile
import termios
import time
import unittest
from contextlib import closing
from pathlib import Path
from unittest import mock

from tests.processes import PATH, alive
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]

WIRE = """
import json

def send(**msg):
    print(json.dumps(dict(jsonrpc="2.0", **msg)), flush=True)

def read():
    return json.loads(input())
"""

RPC = (
    WIRE
    + """
send(id=read()["id"], result={"protocolVersion":1,"agentCapabilities":{}})
"""
)

# Reverse request IDs may collide with outbound request IDs. Withdraw one
# without ending the turn, then reuse the ID on a different operation.
AGENT = (
    RPC
    + """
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
)

STATUS_AGENT = (
    RPC
    + """
def option(category, value):
    return {"id": category, "type": "select", "category": category,
            "name": "private:label", "currentValue": value,
            "options": [{"value": value, "name": "private:description"}]}

def update(kind, session="active", **fields):
    send(method="session/update", params={"sessionId": session,
         "update": {"sessionUpdate": kind, **fields}})

send(id=read()["id"], result={"sessionId": "active", "configOptions": [
    option("model", "alpha"), option("mode", "plan"), option("thought_level", "low")
]})
turn = read()
assert turn["method"] == "session/prompt"
update("config_option_update", configOptions=[
    option("model", "beta"), option("mode", "plan"), option("thought_level", "high"),
    option("other", "private-arbitrary")
])
update("current_mode_update", currentModeId="edit")
update("usage_update", used=1200, size=8192, cost={"amount": 0.125, "currency": "USD"})
update("plan", entries=[
    {"content": "private:task", "priority": "medium", "status": state}
    for state in ("completed", "completed", "in_progress", "pending")
])
update("usage_update", session="other", used=9999, size=10000)
update("usage_update", _meta={"opencode/child-session":{"id":"child"}}, used=99, size=100)
send(id=turn["id"], result={"stopReason": "end_turn", "usage": {
    "inputTokens": 80, "outputTokens": 13, "totalTokens": 93
}})
second = read()
send(id=second["id"], result={"stopReason": "max_tokens"})
read()
"""
)


ACTIVITY_AGENT = (
    RPC
    + """
def update(event, /, **fields):
    send(method="session/update", params={"sessionId": "active",
         "update": {"sessionUpdate": event, **fields}})

def child(id, parent, depth):
    return {"opencode/child-session": {
        "id": id, "parentID": parent, "depth": depth, "title": "private:title"
    }}

send(id=read()["id"], result={"sessionId": "active"})
turn = read()
first = child("child", "active", 1)
second = child("nested", "child", 2)
update("tool_call", toolCallId="a", title="shell", kind="private:kind",
    rawInput={"command": "make  test", "token": "private:input"})
update("tool_call_update", toolCallId="a", status="in_progress")
update("tool_call_update", toolCallId="a", status="in_progress")
update("tool_call_update", toolCallId="a", title="progress",
    content=[{"type": "content", "content": {"type": "text", "text": "private:output"}}])
update("tool_call", toolCallId="child:b", status="pending", _meta=first)
update("tool_call_update", toolCallId="child:b", status="in_progress", _meta=first)
update("plan", entries=[], _meta=first)
update("usage_update", used=5, size=6, _meta=first)
update("agent_message_chunk", content={"type":"text","text":"private:child"}, _meta=second)
update("agent_message_chunk", content={"type":"text","text":"parent"})
update("tool_call_update", toolCallId="child:b", status="failed", _meta=first)
send(id=turn["id"], result={"stopReason":"cancelled"})
send(id=read()["id"], result={"stopReason":"end_turn"})
read()
"""
)


LIFECYCLE_AGENT = (
    WIRE
    + """
def child(id, status, root="root", parent="root", depth=1):
    send(method="opencode/session/child_update", params={
        "rootSessionId":root, "parentSessionId":parent, "depth":depth,
        "childSessionId":id, "type":"status", "status":status, "title":"private:title"
    })

def tool(id, status, owner="child-b"):
    send(method="opencode/session/child_update", params={
        "rootSessionId":"root", "parentSessionId":"private:a", "depth":2,
        "childSessionId":owner, "type":"update", "update":{
            "sessionUpdate":"tool_call", "toolCallId":id, "status":status,
            "_meta":{"opencode/child-session":{"id":"child-b","parentID":"private:a","depth":2}}
        }
    })

init = read()
extension = {"opencode/child-session-updates":True}
assert init["params"]["clientCapabilities"] == {"_meta":extension}
send(id=init["id"], result={"protocolVersion":1,"agentCapabilities":{"_meta":extension}})
send(id=read()["id"], result={"sessionId":"root"})
first = read()
child("wrong", "running", root="other", parent="other")
child("root", "running")
child("private:a", "created")
child("private:a", "running")
child("private:a", "running")
child("private:a", "created")
child("child-b", "running", parent="private:a", depth=2)
send(id=first["id"], result={"stopReason":"end_turn"})
send(id=55, method="session/request_permission", params={
    "sessionId":"root",
    "toolCall":{"toolCallId":"late","rawInput":{"command":"private:late"},
                "_meta":{"opencode/child-session":{"id":"private:a","parentID":"root","depth":1}}},
    "options":[{"optionId":"yes","kind":"allow_once","name":"Allow once"}]
})
response = read()
assert response["id"] == 55 and response["result"]["outcome"]["outcome"] == "cancelled"
child("private:a", "completed")
second = read()
tool("private:bad-prefix", "in_progress")
tool("child-b:private:wrong-session", "pending", owner="wrong")
tool("child-b:read", "in_progress")
tool("child-b:write", "pending")
child("child-b", "interrupted", parent="private:a", depth=2)
send(id=second["id"], result={"stopReason":"cancelled"})
read()
"""
)


class AgentSession(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {
            "HOME": str(self.home),
            "XDG_RUNTIME_DIR": str(self.home),
            "PATH": PATH,
        }
        self.service = self.home / f"gladterm-{os.getuid()}/control"
        # A failed launch may already have started the detached service.
        self.addCleanup(self.stop)

    def stop(self):
        if self.service.is_socket():
            with closing(Connection(str(self.service))) as api:
                for session in api.call("list")["sessions"]:
                    api.call("close", id=session["id"])
            self.cli("stop")

    def cli(self, *args):
        return sp.check_output(
            [ROOT / "gladterm", *args],
            env=self.env,
            cwd=self.home,
            timeout=15,
            text=True,
        ).strip()

    def launch(self, *args):
        sid = int(self.cli("run", *args))
        self.directory = next(self.service.parent.glob("events-*"))
        self.log = self.directory / "events.jsonl"
        return sid

    def wait(self, name, data=None, timeout=15):
        deadline = time.monotonic() + timeout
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
            sock.settimeout(15)
            sock.connect(str(self.directory / "acp.sock"))
            sock.sendall(json.dumps(dict(op=op, **args)).encode() + b"\n")
            with sock.makefile() as stream:
                return json.loads(stream.readline())


class AcpTests(AgentSession):
    def start_agent(self, script):
        return self.launch("python3", "--acp", "--detach", "--", "-c", script)

    def test_failed_launch_leaves_no_service(self):
        run = self.cli

        def fail(*args):
            run(*args)
            raise sp.TimeoutExpired(args, 6)

        with mock.patch.object(self, "cli", fail), self.assertRaises(sp.TimeoutExpired):
            self.start_agent(RPC + "read()")
        with socket.socket(socket.AF_UNIX) as service:
            service.settimeout(15)
            service.connect(str(self.service))
            self.doCleanups()
            self.assertEqual(service.recv(1), b"")

    def test_killed_helper_takes_its_agent_along(self):
        self.start_agent("""
import os, signal, time
signal.signal(signal.SIGHUP, signal.SIG_IGN)
time.sleep(0.5)
with open("agent.tmp", "w") as file:
    file.write(str(os.getpid()))
os.rename("agent.tmp", "agent")
time.sleep(60)
""")
        file = self.home / "agent"
        deadline = time.monotonic() + 15
        while not file.exists():
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.01)
        agent = int(file.read_text())
        with closing(Connection(str(self.service))) as api:
            (session,) = api.call("list")["sessions"]
        os.kill(session["pid"], signal.SIGKILL)
        deadline = time.monotonic() + 15
        while alive(agent):
            self.assertLess(time.monotonic(), deadline, "the agent outlived its helper")
            time.sleep(0.01)

    def test_agy_list_pages_use_the_project_without_creating_a_pty(self):
        agent = self.home / ".local/bin/agy"
        agent.parent.mkdir(parents=True)
        agent.write_text(
            f"#!{sys.executable}\n"
            + WIRE
            + r"""
import os, sys
assert sys.argv[1:] == ["acp", "--process-per-session"]
assert os.path.basename(os.getcwd()) == "test project"
init = read()
assert init["method"] == "initialize"
caps = {"sessionCapabilities":{"list":{}}}
send(id=init["id"], result={"protocolVersion":1,"agentCapabilities":caps})
first = read()
assert first["method"] == "session/list"
assert first["params"] == {"cwd":os.getcwd()}
send(id=first["id"], result={"sessions":[
    {"sessionId":"one","title":"First\nline","cwd":os.getcwd()},
    {"sessionId":"hidden","title":"private","cwd":"/other"},
], "nextCursor":"opaque token =="})
second = read()
assert second["method"] == "session/list"
assert second["params"] == {"cwd":os.getcwd(),"cursor":"opaque token =="}
send(id=second["id"], result={"sessions":[
    {"sessionId":"two","title":"Second","cwd":os.getcwd(),"updatedAt":"2026-01-02T03:04:05Z"},
]})
"""
        )
        agent.chmod(0o700)
        (self.home / "test project").mkdir()
        rows = self.cli(
            "run", "agy", "--acp", "--list-sessions", "--cd", "test project"
        )
        self.assertEqual(
            rows.splitlines(),
            [
                "SESSION ID\tUPDATED\tTITLE",
                "one\t\tFirst line",
                "two\t2026-01-02T03:04:05Z\tSecond",
            ],
        )

        def search(text):
            return self.cli(
                "run", "agy", "--acp", "--list-sessions", text, "--cd", "test project"
            )

        self.assertEqual(
            search("ecoND").splitlines(), [rows.splitlines()[0], rows.splitlines()[2]]
        )
        self.assertEqual(search("ONE").splitlines(), rows.splitlines()[:2])
        self.assertIn("No matching ACP sessions", search("private"))
        self.assertFalse(self.service.exists())

    def test_list_without_capability_fails_without_sending_a_request(self):
        source = (
            RPC
            + """
import sys, pathlib
pathlib.Path("after").write_text(sys.stdin.read())
"""
        )
        proc = sp.run(
            [
                ROOT / "gladterm",
                "run",
                "python3",
                "--acp",
                "--list-sessions",
                "--",
                "-c",
                source,
            ],
            check=False,
            env=self.env,
            cwd=self.home,
            text=True,
            timeout=15,
            capture_output=True,
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("cannot list", proc.stderr)
        self.assertEqual((self.home / "after").read_text(), "")

    def test_load_replays_only_replies_until_the_first_explicit_prompt(self):
        source = (
            WIRE
            + """
import os
caps = {"loadSession":True,"sessionCapabilities":{"resume":{}}}
send(id=read()["id"], result={"protocolVersion":1,"agentCapabilities":caps})
load = read()
assert load["method"] == "session/load"
assert load["params"] == {"sessionId":"chosen","cwd":os.getcwd(),"mcpServers":[]}
def replay(kind, text, session="chosen", **fields):
    send(method="session/update", params={"sessionId":session, "update":{
        "sessionUpdate":kind,"content":{"type":"text","text":text}, **fields}})
replay("agent_message_chunk", "private:foreign", "other")
replay("agent_thought_chunk", "private:reasoning")
replay("user_message_chunk", "private:question")
replay("agent_message_chunk", "earlier ")
replay("agent_message_chunk", "answer")
replay("agent_message_chunk", "private:child", _meta={"opencode/child-session":{"id":"child"}})
send(id=101, method="session/request_permission", params={"sessionId":"chosen"})
assert read()["error"]["code"] == -32601
send(id=load["id"],result={})
prompt = read()
assert prompt["method"] == "session/prompt"
assert prompt["params"]["sessionId"] == "chosen"
assert prompt["params"]["prompt"][0]["text"] == "next message"
send(id=prompt["id"],result={"stopReason":"end_turn"})
read()
"""
        )
        self.launch(
            "python3", "--acp", "--resume", "chosen", "--detach", "--", "-c", source
        )
        self.wait("ready")
        self.assertEqual(
            [
                row["event"]
                for row in map(json.loads, self.log.read_text().splitlines())
            ],
            ["text", "ready"],
        )
        self.assertEqual(self.wait("text")["text"], "earlier answer")
        self.assertNotIn("private:", self.log.read_text())
        self.assertEqual(
            self.command("prompt", after=0, text="next message"), "Accepted"
        )
        self.wait("finished", "end_turn")

    def test_resume_only_agent_receives_the_chosen_id(self):
        source = (
            WIRE
            + """
send(id=read()["id"],result={"protocolVersion":1,"agentCapabilities":{"sessionCapabilities":{"resume":{}}}})
resume = read()
assert resume["method"] == "session/resume" and resume["params"]["sessionId"] == "existing"
send(id=resume["id"],result={})
prompt = read()
assert prompt["params"]["sessionId"] == "existing"
send(id=prompt["id"],result={"stopReason":"end_turn"})
read()
"""
        )
        self.launch(
            "python3", "--acp", "--resume", "existing", "--detach", "--", "-c", source
        )
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="continue"), "Accepted")
        self.wait("finished", "end_turn")

    def test_resume_does_not_create_new_session_if_unsupported(self):
        self.launch(
            "python3",
            "--acp",
            "--resume",
            "existing",
            "--detach",
            "--",
            "-c",
            RPC + "read()",
        )
        self.assertIn("cannot continue", self.wait("failed"))
        self.assertNotIn('"ready"', self.log.read_text())

    def test_mismatched_load_discards_replay(self):
        source = (
            WIRE
            + """
send(id=read()["id"],result={"protocolVersion":1,"agentCapabilities":{"loadSession":True}})
load = read()
send(method="session/update",params={"sessionId":"old","update":{"sessionUpdate":"agent_message_chunk",
    "content":{"type":"text","text":"private:provisional"}}})
send(id=load["id"],result={"sessionId":"wrong"})
read()
"""
        )
        self.launch(
            "python3", "--acp", "--resume", "old", "--detach", "--", "-c", source
        )
        self.assertIn("different session", self.wait("failed"))
        self.assertNotIn("private:", self.log.read_text())
        self.assertNotIn('"ready"', self.log.read_text())

    def test_check_adapter_negotiates_once_without_starting_a_session(self):
        agent = self.home / "sample cli"
        agent.write_text(
            f"#!{sys.executable}\n"
            "import json,sys,pathlib\n"
            "assert sys.argv[1:] == ['one argument', '$HOME']\n"
            "request=json.loads(input())\n"
            "assert request['method']=='initialize'\n"
            "print(json.dumps(dict(jsonrpc='2.0',id=request['id'],result=dict(protocolVersion=1))),flush=True)\n"
            "pathlib.Path(__file__).with_suffix('.after').write_text(sys.stdin.read())\n"
        )
        agent.chmod(0o700)
        helper = ROOT / "target/release/gladterm-acp"
        p = sp.run(
            [helper, "--check", agent, "one argument", "$HOME"],
            check=False,
            timeout=15,
            capture_output=True,
        )
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual(agent.with_suffix(".after").read_text(), "")
        bad = sp.run(
            [helper, "--check", "/usr/bin/false"],
            check=False,
            timeout=15,
            capture_output=True,
        )
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn(b"ACP disconnected", bad.stderr)

    def test_inline_exit_restores_terminal_and_discards_diagnostic_input(self):
        self.directory = self.home
        self.log = self.home / "events.jsonl"
        self.log.touch(mode=0o600)
        master, slave = os.openpty()
        self.addCleanup(os.close, master)
        self.addCleanup(os.close, slave)
        settings = termios.tcgetattr(slave)
        helper = sp.Popen(
            [
                ROOT / "target/release/gladterm-acp",
                self.home,
                "python3",
                "-c",
                AGENT,
            ],
            env=dict(self.env, GLADTERM_INLINE="1", GLADTERM_EVENT_DIR=self.home),
            stdin=slave,
            stdout=slave,
        )
        try:
            self.wait("ready")
            os.write(master, b"diagnostic keystrokes\n")
            self.assertIn("Rejected", self.command("exit", turn=1))
            self.assertEqual(self.command("exit", turn=0), "Accepted")
            # macOS waits for the terminal to take all output before a reset.
            deadline = time.monotonic() + 15
            while helper.poll() is None:
                self.assertLess(time.monotonic(), deadline)
                if select.select([master], [], [], 0.02)[0]:
                    os.read(master, 65536)
            self.assertEqual(helper.returncode, 0)
            self.assertEqual(termios.tcgetattr(slave), settings)
            os.write(master, b"shell input\n")
            self.assertTrue(select.select([slave], [], [], 1)[0])
            self.assertEqual(os.read(slave, 256), b"shell input\n")
        finally:
            helper.kill()
            helper.wait()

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
            "private:next", json.dumps(self.command("inspect", key=2)["Review"])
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
        log = self.log.read_text()
        self.assertNotIn("private:", log)
        self.assertNotIn("hidden input", log)
        self.assertNotIn(
            "status", [json.loads(line)["event"] for line in log.splitlines()]
        )

    def test_status_only_logs_active_session_metrics_and_identifiers(self):
        self.start_agent(STATUS_AGENT)
        self.wait("ready")
        self.assertEqual(
            self.command("prompt", after=0, text="private:prompt"), "Accepted"
        )
        self.wait("finished", "end_turn")
        log = self.log.read_text()
        self.assertNotIn("private:", log)
        self.assertNotIn("private-arbitrary", log)
        snapshots = [
            {key: value for key, value in row["data"].items() if value is not None}
            for row in map(json.loads, log.splitlines())
            if row["event"] == "status"
        ]
        initial = {"model": "alpha", "mode": "plan", "effort": "low"}
        config = {**initial, "model": "beta", "effort": "high"}
        mode = {**config, "mode": "edit"}
        usage = {**mode, "used": 1200, "size": 8192, "cost": "0.125 USD"}
        plan = {**usage, "plan": [1, 2, 4]}
        end = {**plan, "input": 80, "output": 13, "total": 93}
        self.assertEqual(snapshots, [initial, config, mode, usage, plan, end])
        self.assertEqual(self.command("prompt", after=1, text="next"), "Accepted")
        self.wait("finished", "max_tokens")
        rows = [json.loads(s) for s in self.log.read_text().splitlines()]
        last = [r["data"] for r in rows if r["event"] == "status"][-1]
        self.assertEqual({k: v for k, v in last.items() if v is not None}, plan)

    def test_unsupported_version_explains_how_to_recover(self):
        self.start_agent(
            """import json
print(json.dumps({"jsonrpc":"2.0","id":json.loads(input())["id"],"result":{"protocolVersion":7}}))
"""
        )
        self.assertIn("ACP v1", self.wait("failed"))

    def test_failed_prompt_says_so_and_allows_the_next_one(self):
        self.start_agent(
            RPC
            + """
send(id=read()["id"], result={"sessionId":"active"})
send(id=read()["id"], error={"code":-32000,"message":"No credit"})
send(id=read()["id"], result={"stopReason":"end_turn"})
read()
"""
        )
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.wait("finished", "failed")
        rows = [json.loads(line) for line in self.log.read_text().splitlines()]
        self.assertIn("No credit", rows[-1]["error"])
        self.assertEqual(self.command("prompt", after=1, text="next"), "Accepted")
        self.wait("finished", "end_turn")

    def test_what_the_agent_writes_after_its_turn_stays_and_the_prompt_is_free(self):
        self.start_agent(
            RPC
            + """
def update(name, **fields):
    send(method="session/update", params={"sessionId":"active",
         "update":{"sessionUpdate":name, **fields}})

send(id=read()["id"], result={"sessionId":"active"})
send(id=read()["id"], result={"stopReason":"end_turn"})
update("tool_call", toolCallId="late", kind="execute", status="in_progress",
    rawInput={"command":"make"})
# Half of a pair, as JavaScript cuts it.
update("tool_call_update", toolCallId="late", status="completed", rawOutput="\\ud83d")
send(id=9, method="session/request_permission", params={"sessionId":"active",
    "toolCall":{"toolCallId":"next","rawInput":{"command":"private:next"}},
    "options":[{"optionId":"yes","kind":"allow_once","name":"Allow once"}]})
assert read()["result"]["outcome"]["outcome"] == "cancelled"
update("agent_message_chunk", content={"type":"text","text":"background note"})
send(id=read()["id"], result={"stopReason":"max_tokens"})
read()
"""
        )
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.wait("text", {"id": "", "text": "background note"})
        rows = [json.loads(line) for line in self.log.read_text().splitlines()]
        events = [row["event"] for row in rows]
        self.assertEqual(
            events, ["ready", "submitted", "finished", "tool", "tool", "text"]
        )
        self.assertEqual(rows[3]["data"]["line"], "make")
        self.assertEqual(rows[4]["data"]["status"], "completed")
        self.assertTrue(rows[3]["data"]["started"])
        self.assertNotIn("started", rows[4]["data"])
        self.assertEqual(self.command("prompt", after=1, text="next"), "Accepted")
        self.wait("finished", "max_tokens")

    def test_half_a_character_in_a_request_leaves_only_the_rejection(self):
        self.start_agent(
            RPC
            + """
send(id=read()["id"], result={"sessionId":"active"})
prompt = read()
send(id=9, method="session/request_permission", params={"sessionId":"active",
    "toolCall":{"toolCallId":"a","rawInput":{"command":"echo \\ud83d"}},
    "options":[{"optionId":"yes","kind":"allow_once","name":"Allow once"},
        {"optionId":"no","kind":"reject_once","name":"Reject"}]})
answer = read()
assert answer["id"] == 9 and answer["result"]["outcome"] == {"outcome":"cancelled"}
send(id=prompt["id"], result={"stopReason":"end_turn"})
read()
"""
        )
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.wait("permission", 1)
        review = self.command("inspect", key=1)["Review"]
        self.assertFalse(review["allowed"])
        self.assertIn("Cannot safely display", review["detail"])
        self.assertIn("Rejected", self.command("decide", key=1, allow=True))
        self.assertEqual(self.command("decide", key=1, allow=False), "Accepted")
        self.wait("finished", "end_turn")

    def test_background_children_can_finish_between_or_during_later_turns(self):
        self.start_agent(LIFECYCLE_AGENT)
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.wait("finished", "end_turn")
        first = self.wait("status")
        self.wait("status", {**first, "children": 2, "running_children": 1})
        self.assertEqual(self.command("prompt", after=1, text="next"), "Accepted")
        self.wait("finished", "cancelled")
        log = self.log.read_text()
        self.assertNotIn("private:", log)
        rows = [json.loads(line) for line in log.splitlines()]
        self.assertNotIn("permission", [row["event"] for row in rows])
        states = [row["data"] for row in rows if row["event"] == "status"]
        self.assertEqual(
            [(s["children"], s["running_children"], s["tools"]) for s in states],
            [
                (1, 0, None),
                (1, 1, None),
                (2, 2, None),
                (2, 1, None),
                (1, 1, None),
                (1, 1, [1, 0]),
                (1, 1, [1, 1]),
                (1, 0, None),
            ],
        )

    def test_oversized_tool_identifier_explains_the_protocol_error(self):
        self.start_agent(
            RPC
            + """
send(id=read()["id"], result={"sessionId":"active"})
read()
send(method="session/update", params={"sessionId":"active","update":{
    "sessionUpdate":"tool_call", "toolCallId":"a"*1025, "status":"pending"
}})
read()
"""
        )
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.assertIn("Invalid ACP tool ID", self.wait("failed"))
        self.assertNotIn('"tools"', self.log.read_text())

    def test_child_updates_do_not_change_parent_text_and_tool_counts_end_with_turn(
        self,
    ):
        self.start_agent(ACTIVITY_AGENT)
        self.wait("ready")
        self.assertEqual(self.command("prompt", after=0, text="start"), "Accepted")
        self.wait("finished", "cancelled")
        self.assertEqual(self.command("prompt", after=1, text="next"), "Accepted")
        self.wait("finished", "end_turn")
        log = self.log.read_text()
        self.assertNotIn("private:", log)
        rows = [json.loads(line) for line in log.splitlines()]
        messages = [row["data"]["text"] for row in rows if row["event"] == "text"]
        self.assertEqual(messages, ["parent"])
        lines = [
            row["data"]["line"] for row in rows if "line" in (row.get("data") or {})
        ]
        self.assertEqual(lines, ["make test"])
        self.assertEqual(self.log.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.directory.stat().st_mode & 0o777, 0o700)
        snapshots = [
            {key: value for key, value in row["data"].items() if value is not None}
            for row in rows
            if row["event"] == "status"
        ]
        self.assertEqual(
            snapshots,
            [
                {"tools": [0, 1]},
                {"tools": [1, 0]},
                {"tools": [1, 1], "children": 1},
                {"tools": [2, 0], "children": 1},
                {"tools": [2, 0], "children": 2},
                {"tools": [1, 0], "children": 2},
                {"children": 2},
                {},
            ],
        )
