"""Real, local-only Codex through the GPUI viewer. Run via native-ui/tests/run.sh."""

import argparse
import json
import subprocess as sp
import sys
import unittest
from pathlib import Path
from time import monotonic, sleep

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow
from events import open_draft, review_available
from layout import headers
from managed import SERVICE, sandbox
from run import bridge

from plugins import copy_draft


def records():
    (log,) = SERVICE.glob("events-*/events.jsonl")
    return [json.loads(line) for line in log.read_bytes().split(b"\n")[:-1]]


def copy_reply():
    y = flow.wait("assistant card", headers)[-1]
    flow.click(878, y)
    return sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=4
    ).decode()


class Codex(flow.Desktop):
    @classmethod
    def setUpClass(cls):
        model = cls.enterClassContext(bridge(Path.home(), args.port))
        cls.api = cls.enterClassContext(sandbox(args.codex, model, args.key_file))

    def test_local_turn(self):
        self.sid = int(
            sp.check_output([*flow.CLI, "codex", "--cd", "/example", "--detach"])
        )
        self.addCleanup(self.api.call, "close", id=self.sid)
        try:
            flow.wait("Codex", lambda: "Ask Codex" in self.raw())
            # Explicit events keep this manual Reader experiment separate from Chat.
            (log,) = SERVICE.glob("events-*/events.jsonl")
            with self.window("--events", log):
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
                    self.assertNotIn("observer/error", [r["event"] for r in records()])
                    self.assertLess(monotonic() - start, 600)
                    self.assertTrue(flow.reader())
                    sleep(0.2)
                rows = records()
                done = next(r for r in rows if r["event"] == "turn/completed")
                self.assertEqual(done["status"], "completed")
                self.assertNotIn(prompt, json.dumps(rows))
                self.assertEqual(
                    len({r["threadId"] for r in rows if "threadId" in r}), 1
                )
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
                    lambda: flow.count((17, 53, 81), (10, 90, 930, 210)) > 1500,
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
                flow.confirm_paste()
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
            flow.wait(
                "detached",
                lambda: not self.api.call("list")["sessions"][0]["controlled"],
            )
            with self.window("--events", log):
                flow.wait(
                    "unsent text restored", lambda: question + " Why?" in self.raw()
                )
                flow.x("key", "F6")
                flow.wait("restored live reply", headers)
                self.assertEqual(copy_reply(), reply.rstrip("\n"))
                self.assertEqual(records(), rows)
                print(
                    "Verified",
                    reply,
                    len(deltas),
                    "deltas",
                )
        except Exception:
            print(self.raw())
            print(records()[-6:])
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--key-file", required=True)
    parser.add_argument("--codex", required=True)
    args = parser.parse_args()
    unittest.main(argv=[sys.argv[0], "Codex.test_local_turn"], verbosity=2)
