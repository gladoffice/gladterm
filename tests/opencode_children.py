"""Run python3 -m unittest tests.opencode_children with OpenCode 2 on PATH."""

import json
import os
import threading
from http.server import ThreadingHTTPServer

from tests.opencode_acp import Provider, configure
from tests.test_acp import AgentSession


class Delegation(Provider):
    """Only the model is simulated. OpenCode starts the child and requests permission."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()
        names = {tool["function"]["name"] for tool in body.get("tools", [])}
        parent = "subagent" in names
        reason = "stop"
        if not names:
            self.chunk({"content": "Delegation test"})
        elif body["messages"][-1]["role"] == "tool":
            self.chunk({"content": "parent reply" if parent else "child reply"})
        else:
            if parent:
                tool = "subagent"
                args = {
                    "agent": "explore",
                    "description": "Check the example",
                    "prompt": "Run the sample",
                }
            else:
                tool = "shell"
                args = {"command": "printf child > accepted.txt"}
            self.chunk(
                {
                    "tool_calls": [
                        {
                            "index": 0,
                            "id": f"call_{tool}",
                            "type": "function",
                            "function": {"name": tool, "arguments": json.dumps(args)},
                        }
                    ]
                }
            )
            reason = "tool_calls"
        self.chunk({}, reason)
        self.wfile.write(b"data: [DONE]\n\n")


class OpenCodeChildren(AgentSession):
    def test_child_permission_stays_visible_and_reply_stays_separate(self):
        project = self.home / "example"
        project.mkdir()
        result = project / "accepted.txt"
        self.env.update(
            PATH=os.environ["PATH"],
            FIXTURE_KEY="loopback-only",
            OPENCODE_DISABLE_MODELS_FETCH="true",
            OPENCODE_DISABLE_AUTOUPDATE="true",
        )
        with ThreadingHTTPServer(("127.0.0.1", 0), Delegation) as provider:
            configure(self.home, provider.server_port)
            threading.Thread(target=provider.serve_forever, daemon=True).start()
            try:
                self.launch("opencode", "--acp", "--detach", "--cd", project)
                self.wait("ready", timeout=45)
                self.assertEqual(
                    self.command("prompt", after=0, text="run"), "Accepted"
                )
                key = self.wait("permission", timeout=30)
                request = self.command("inspect", key=key)["Review"]
                self.assertTrue(request["allowed"])
                self.assertIn("OpenCode child session", request["detail"])
                self.assertIn("printf child > accepted.txt", json.dumps(request))
                self.assertFalse(result.exists())
                self.assertEqual(
                    self.command("decide", key=key, allow=True), "Accepted"
                )
                self.wait("finished", "end_turn", timeout=30)
            finally:
                provider.shutdown()
        self.assertEqual(result.read_text(), "child")
        log = self.log.read_text()
        self.assertNotIn("child reply", log)
        self.assertNotIn("printf child", log)
        rows = [json.loads(line) for line in log.splitlines()]
        messages = [row["data"]["text"] for row in rows if row["event"] == "text"]
        self.assertEqual("".join(messages), "parent reply")
        states = [row["data"] for row in rows if row["event"] == "status"]
        self.assertTrue(
            any(s["tools"] == [2, 0] and s["running_children"] == 1 for s in states)
        )
        self.assertEqual(states[-1]["children"], 1)
        self.assertEqual(states[-1]["running_children"], 0)
        self.assertIsNone(states[-1]["tools"])
