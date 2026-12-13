"""Follow append-only event files in an isolated GPUI window with a real shell."""

import json
import os
import unittest
from pathlib import Path
from time import sleep

import flow
from editor import clipboard
from flow import ROOT, click, reader, wait, x
from layout import headers

from plugins import choose, command, title


def copy(index=0):
    click(879, headers()[index])
    return clipboard()


class Events(flow.Desktop):
    def setUp(self):
        self.path = Path.home() / self._testMethodName
        self.path.touch()
        self.shell()

    def emit(self, **fields):
        with self.path.open("a") as out:
            print(json.dumps(fields, ensure_ascii=False), file=out)

    def test_partial_batch_reload_and_tab_isolation(self):
        self.emit(event="ready", session_id="demo")
        with self.window("--events", str(self.path)) as app:
            before = self.frame()
            x("key", 72)
            wait(
                "session start",
                lambda: (
                    reader() and flow.count((25, 56, 49), (24, 94, 920, 180)) > 1700
                ),
            )
            self.emit(
                event="message",
                session_id="demo",
                message_id="1",
                index=0,
                delta="First line\n",
                final=False,
            )
            wait("new message without a terminal redraw", headers)
            assert copy() == "First line"
            pending = (
                json.dumps(
                    {
                        "event": "message",
                        "session_id": "demo",
                        "message_id": "1",
                        "index": 1,
                        "delta": "中文",
                        "final": True,
                    },
                    ensure_ascii=False,
                )
                + "\n"
            ).encode()
            split = pending.index("文".encode()) + 1
            with self.path.open("ab", buffering=0) as out:
                out.write(pending[:split])
                sleep(0.16)
                assert copy() == "First line"
                out.write(pending[split:])
            wait("complete UTF-8 batch", lambda: copy() == "First line\n中文")
            x("key", 71)
            sleep(0.25)
            wait(
                "one replayed message",
                lambda: len(headers()) == 1 and copy() == "First line\n中文",
            )
            command("never run")
            assert self.frame() == before
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("key", "ctrl+shift+t")
            title(win, f"Session {self.sid + 1}")

            def subscribed():
                return any(
                    p.resolve() == self.path
                    for p in (Path("/proc") / str(app.pid) / "fd").iterdir()
                )

            wait("file released", lambda: not subscribed())
            command("exec /bin/bash --noprofile --norc -i")
            wait(
                "Bash in new tab",
                lambda: (
                    "bracketed"
                    in self.api.call("poll", id=self.sid + 1, after=0, wait=0)["modes"]
                ),
            )
            x("key", 72)
            wait("new tab has the normal shell editor", flow.editable)
            self.emit(
                event="message",
                session_id="demo",
                message_id="2",
                index=0,
                delta="Only on tab one",
                final=True,
            )
            assert not headers()
            x("key", "ctrl+Page_Up")
            title(win, f"Session {self.sid}")
            wait("updates while asleep", lambda: len(headers()) == 2)
            assert copy(1) == "Only on tab one"
            choose(win)
            x("key", "Home", "space", "Return")
            wait("switched back to screen Lens", flow.editable)
            assert not subscribed()
            choose(win)
            x("key", "Down", "space", "Return")
            wait("same binding in plugin picker", lambda: len(headers()) == 2)
            assert copy(1) == "Only on tab one"
            x("key", 72)
            wait("grid", lambda: not reader())
            command("echo $((7*9))")
            wait("Bash received new input", lambda: "\n63\n" in self.raw())

    def test_lua_log_updates_and_replacement_pauses_input(self):
        self.emit(task="Build", status="running", detail="Compiling")
        script = Path.home() / "tasks.lua"
        script.write_text(
            (ROOT / "plugins/tasks.lua")
            .read_text()
            .replace("readonly=true", "readonly=false")
        )
        with self.window("--events", str(self.path), plugin=script):
            before = self.frame()
            x("key", 72)
            wait("custom adapter", headers)
            assert copy() == "Compiling"
            self.emit(task="Build", status="done", detail="测试通过")
            wait("updated card", lambda: len(headers()) == 1 and copy() == "测试通过")
            assert not flow.editable()
            command("no input")
            assert self.frame() == before
            other = self.path.with_suffix(".other")
            other.write_text('{"task":"private","detail":"not this session"}\n')
            other.replace(self.path)
            wait("replaced source pauses", lambda: not reader())
            command("never run")
            sleep(0.15)
            assert self.frame() == before

    def test_permissions_use_events_not_assistant_text(self):
        def event(name, **fields):
            self.emit(event=name, threadId="session", **fields)

        event("turn/started", turnId="one")
        event(
            "item/agentMessage/delta",
            turnId="one",
            itemId="a",
            item="agentMessage",
            text="<request_permissions>",
        )
        with self.window("--events", str(self.path)):
            before = self.frame()
            x("key", 72)
            wait("text only", headers)

            def warning():
                return flow.count((56, 35, 46), (24, 94, 920, 180)) > 1500

            assert copy() == "<request_permissions>" and not warning()
            event("item/commandExecution/requestApproval", requestId=3)
            wait("actual approval notification", warning)
            x("key", "y", "Return")
            assert self.frame() == before
            event("serverRequest/resolved", requestId=3)
            event(
                "item/completed",
                turnId="one",
                itemId="a",
                item="agentMessage",
                text="Done.",
            )
            wait("replacement", lambda: not warning() and copy() == "Done.")
            self.path.write_text("")
            wait("truncated file pauses", lambda: not reader())
            command("blocked")
            sleep(0.12)
            assert self.frame() == before


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main(verbosity=2)
