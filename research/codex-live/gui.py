"""Real, local-only Codex through the GPUI viewer. Run via native-ui/tests/run.sh."""

import argparse
import json
import os
import shutil
import subprocess as sp
import sys
import unittest
from pathlib import Path
from time import monotonic, sleep

sys.path.insert(0, str(Path("native-ui/tests").resolve()))
import flow

EVENTS = Path.home() / "codex.jsonl"
ROOT = Path.cwd()


def records():
    return [json.loads(line) for line in EVENTS.read_bytes().split(b"\n")[:-1]]


def select():
    flow.x(
        "mousemove",
        30,
        90,
        "mousedown",
        1,
        "sleep",
        0.2,
        "mousemove",
        891,
        203,
        "sleep",
        0.2,
        "mouseup",
        1,
        "key",
        "ctrl+c",
    )
    return sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=4
    ).decode()


class Codex(flow.Flow):
    def test_local_turn(self):
        os.environ["GLADTERM_AGENT_EVENTS"] = str(EVENTS)
        self.start(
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
        )
        shutil.copy(ROOT / "plugins/turns.py", flow.PLUGIN)
        try:
            flow.wait("Codex", lambda: "Ask Codex" in self.raw())
            with self.window("--observe"):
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
                    self.assertLess(monotonic() - start, 180)
                    self.assertTrue(flow.reader())
                    sleep(0.2)
                reply = next(
                    r["text"]
                    for r in reversed(records())
                    if r["event"] == "item/completed" and r["item"] == "agentMessage"
                )
                self.assertTrue(reply)
                self.assertEqual(
                    next(
                        r["status"] for r in records() if r["event"] == "turn/completed"
                    ),
                    "completed",
                )
                flow.wait("TUI response", lambda: reply in self.raw())
                flow.wait(
                    "completed status",
                    lambda: flow.count((25, 56, 49), (10, 90, 930, 210)) > 1500,
                )
                self.assertFalse(flow.editable())
                flow.capture("codex-reader")
                self.assertEqual(
                    select().splitlines(), ["Codex", "Completed", "ASSISTANT", reply]
                )
                flow.x("key", "F5")
                sleep(0.7)
                self.assertEqual(
                    select().splitlines(), ["Codex", "Completed", "ASSISTANT", reply]
                )
                flow.x("type", "ignored")
                flow.x("key", "F6")
                flow.wait("original Codex", lambda: not flow.reader())
                self.assertNotIn("ignored", self.raw())
                flow.capture("codex-grid")
                flow.x("type", "new draft")
                flow.wait("TUI input works again", lambda: "new draft" in self.raw())
                print(
                    "Verified",
                    reply,
                    sum(r["event"].endswith("/delta") for r in records()),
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
