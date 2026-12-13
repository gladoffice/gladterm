"""Real, local-only Codex through the GPUI viewer. Run via native-ui/tests/run.sh."""

import argparse
import json
import os
import subprocess as sp
import sys
import unittest
from pathlib import Path
from time import monotonic, sleep

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow
from events import open_draft, review_available
from layout import headers

from plugins import copy_draft

EVENTS = Path.home() / "codex.jsonl"


def records():
    return [json.loads(line) for line in EVENTS.read_bytes().split(b"\n")[:-1]]


def copy_reply():
    y = flow.wait("assistant card", headers)[-1]
    flow.click(878, y)
    return sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=4
    ).decode()


class Codex(flow.Desktop):
    @classmethod
    def setUpClass(cls):
        if os.getenv("GLADTERM_NATIVE_TEST") != "1":
            raise RuntimeError("Run via native-ui/tests/run.sh")
        service = Path.home() / "service"
        socket = service / "control"
        flow.CLI[-1] = str(socket)
        daemon = sp.Popen(
            [
                "taskset",
                "-c",
                args.cpus,
                "/usr/bin/python3",
                "-I",
                "-B",
                str(Path(__file__).with_name("run.py").resolve()),
                "--port",
                args.port,
                "--key-file",
                args.key_file,
                "--events",
                str(EVENTS),
                "--codex",
                args.codex,
                "--node",
                args.node,
                "--include-text",
                "--service-dir",
                str(service),
            ],
            stdin=sp.DEVNULL,
        )
        cls.addClassCleanup(daemon.wait, timeout=5)
        cls.addClassCleanup(daemon.terminate)
        flow.wait("isolated daemon", socket.is_socket)
        cls.api = flow.Connection(str(socket))
        cls.addClassCleanup(cls.api.close)

    def test_local_turn(self):
        self.start("/opt/codex", "--remote", "ws://127.0.0.1:8888")
        try:
            flow.wait("Codex", lambda: "Ask Codex" in self.raw())
            with self.window("--events", str(EVENTS)):
                prompt = "Name three colors in one short sentence. /no_think"
                sp.run(
                    ["xclip", "-selection", "clipboard", "-i"],
                    input=prompt.encode(),
                    check=True,
                )
                flow.x("key", "ctrl+shift+v")
                flow.wait("prompt visible in Codex", lambda: prompt in self.raw())
                sleep(0.8)  # Codex treats an immediate Return as part of a paste.
                flow.x("key", "Return")
                flow.wait("working", lambda: "esc to interrupt" in self.raw().lower())
                flow.x("key", "F6")
                flow.wait("observer", flow.reader)
                start = monotonic()
                while not any(r["event"] == "turn/completed" for r in records()):
                    self.assertLess(monotonic() - start, 600)
                    self.assertTrue(flow.reader())
                    sleep(0.2)
                rows = records()
                done = next(r for r in rows if r["event"] == "turn/completed")
                self.assertEqual(done["status"], "completed")
                message = next(
                    r
                    for r in reversed(rows)
                    if r["event"] == "item/completed" and r["item"] == "agentMessage"
                )
                deltas = [r for r in rows if r["event"] == "item/agentMessage/delta"]
                self.assertTrue(deltas)
                for key in ("threadId", "turnId"):
                    self.assertTrue(done[key])
                    self.assertEqual(done[key], message[key])
                for key in ("threadId", "turnId", "itemId"):
                    self.assertTrue(message[key])
                    self.assertEqual({d[key] for d in deltas}, {message[key]})
                reply = message["text"]
                self.assertTrue(reply)
                # A late subscription may only see the tail of this message.
                self.assertTrue(reply.endswith("".join(d["text"] for d in deltas)))
                flow.wait("TUI response", lambda: reply in self.raw())
                flow.wait(
                    "completed status",
                    lambda: flow.count((25, 56, 49), (10, 90, 930, 210)) > 1500,
                )
                self.assertFalse(flow.editable())
                self.assertEqual(copy_reply(), reply.rstrip("\n"))
                flow.x("key", "F5")
                sleep(0.7)
                self.assertEqual(copy_reply(), reply.rstrip("\n"))
                flow.x("type", "ignored")
                flow.x("key", "F6")
                flow.wait("original Codex", lambda: not flow.reader())
                self.assertNotIn("ignored", self.raw())
                self.assertEqual(
                    self.api.call("foreground", id=self.sid)["target"]["program"],
                    "codex",
                )
                flow.x("key", "F6")
                flow.wait("same assistant reply", headers)
                open_draft()
                flow.wait("idle Codex prompt", review_available)
                flow.click(878, headers()[-1])
                question = "Which color has the highest contrast on white?"
                flow.x("type", "--delay", 20, question)
                draft = (
                    "> " + reply.rstrip("\n").replace("\n", "\n> ") + "\n" + question
                )
                self.assertEqual(copy_draft(), draft)
                flow.x("key", "Right")
                self.assertNotIn(question, self.raw())
                flow.capture("events-draft")
                flow.click(720, 666)
                flow.wait("original prompt for review", flow.review)
                self.assertNotIn(question, self.raw())
                flow.capture("events-review")
                flow.click(865, 25)
                flow.wait(
                    "unsent in original TUI",
                    lambda: all(line in self.raw() for line in draft.splitlines()),
                )
                flow.x("type", "--delay", 20, " Why?")
                flow.wait(
                    "editable original prompt", lambda: question + " Why?" in self.raw()
                )
                self.assertEqual(records(), rows)
                flow.capture("events-unsent")
                print(
                    "Verified",
                    reply,
                    len(deltas),
                    "deltas",
                )
        except Exception:
            print(self.raw())
            if EVENTS.exists():
                print(records()[-6:])
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--cpus", default=",".join(map(str, sorted(os.sched_getaffinity(0))[-2:]))
    )
    for flag in ["--port", "--key-file", "--codex", "--node"]:
        parser.add_argument(flag, required=True)
    args = parser.parse_args()
    unittest.main(argv=[sys.argv[0], "Codex.test_local_turn"], verbosity=2)
