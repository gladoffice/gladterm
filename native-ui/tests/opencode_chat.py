"""The TUI of OpenCode 2 and Chat. Run with native-ui/tests/run.sh."""

import json
import os
import shutil
import signal
import subprocess as sp
import sys
import threading
from contextlib import closing, contextmanager, suppress
from http.server import ThreadingHTTPServer
from pathlib import Path

from classic import ACCENT
from crash import window
from flow import CLI, ROOT, at_rest, chat_active, screen, terminal_active, wait, x
from workspace import send

from tests import opencode_acp
from tests.opencode_acp import action, copy_last_code, wait_ready
from tests.processes import wait_for_service
from tests.test_daemon import visible
from ui.wire import Connection

ALLOW = (250, 193, 138)
SETTINGS = '{\n  // Mine\n  "plugins": ["-opencode.notifications",],\n}\n'


@contextmanager
def frozen():
    """Let OpenCode take nothing for a while. Others on this computer go on."""
    home = f"HOME={Path.home()}".encode()
    pids = []
    for process in Path("/proc").glob("[0-9]*"):
        with suppress(OSError):
            program = os.readlink(process / "exe").rpartition("/")[2]
            variables = (process / "environ").read_bytes().split(b"\0")
            if "opencode" in program and home in variables:
                pids.append(int(process.name))
    assert pids, "OpenCode is not running"
    try:
        for pid in pids:
            os.kill(pid, signal.SIGSTOP)
        yield
    finally:
        for pid in pids:
            os.kill(pid, signal.SIGCONT)


class Provider(opencode_acp.Provider):
    """Only the model is local test data. The TUI and its service run unmodified."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()
        last = body["messages"][-1]
        text = last["content"]
        if isinstance(text, list):
            text = "".join(part.get("text", "") for part in text)
        tools = [
            str(m["content"]) for m in body["messages"][-2:] if m["role"] == "tool"
        ]
        reason = "stop"
        if not body.get("tools"):
            self.chunk({"content": "Colors"})  # OpenCode names the session.
        elif last["role"] == "tool":
            self.server.results.append("\n".join(tools))
            self.chunk({"content": f"```text\nresult {len(self.server.results)}\n```"})
        else:
            self.server.prompts.append(text)
            if text == "slow":
                self.chunk({"content": "Wait"})
                self.server.go.wait(30)
            sizes = [{"label": name, "description": ""} for name in ("Small", "Large")]
            size = {"question": "Which size?", "header": "Size", "options": sizes}
            calls = {
                "approve": ("shell", {"command": "printf authorized > approve.txt"}),
                "ask": (
                    "question",
                    {
                        "questions": [
                            {
                                "question": "Which color?",
                                "header": "Color",
                                "options": [
                                    {"label": "Red", "description": "Warm"},
                                    {"label": "Blue", "description": "Cold"},
                                ],
                            }
                        ]
                    },
                ),
            }
            color = calls["ask"][1]["questions"][0]
            calls["ask two"] = ("question", {"questions": [color, size]})
            calls["ask both"] = (*calls["ask"], "question", {"questions": [size]})
            if text in calls:
                both = calls[text]
                for index, name in enumerate(both[::2]):
                    arguments = json.dumps(both[2 * index + 1])
                    call = {
                        "index": index,
                        "id": f"call_{text.replace(' ', '_')}_{index}",
                        "type": "function",
                        "function": {"name": name, "arguments": arguments},
                    }
                    self.chunk({"tool_calls": [call]})
                reason = "tool_calls"
            elif text == "link":
                self.chunk({"content": "See [inner](inner.rs) here."})
            else:
                n = len(self.server.prompts)
                self.chunk({"content": f"```text\nreply {n}\n```"})
        self.chunk({}, reason)
        self.wfile.write(b"data: [DONE]\n\n")


def exercise(api, sid, project, provider, log):
    def raw():
        return visible(api.call("poll", id=sid, after=0, wait=0))

    def rows(*names):
        lines = log().read_text().splitlines()
        return [row for row in map(json.loads, lines) if row["event"] in names]

    def session():
        return rows("view", "submitted")[-1]["data"]["session"]

    def recorded(text):
        # Chat can find a first message in the new conversation already.
        messages = [row["data"] for row in rows("said", "submitted")]
        return text in [m if isinstance(m, str) else m["text"] for m in messages]

    def state():
        sessions = api.call("overview")["sessions"]
        return next(s for s in sessions if s["id"] == sid)["state"]

    def ask(text, answer):
        done = len(rows("finished"))
        # Keys right after an answer were meant for it. They go nowhere.
        x("mousemove", 400, 720, "click", 1, "sleep", 0.3)
        x("type", text)
        x("key", "Return")
        wait("approval", lambda: state() == "approval")
        answer()
        wait("next answer", lambda: len(rows("finished")) == done + 1)
        wait("answered", lambda: state() == "ready")
        wait_ready()

    # OpenCode takes no message before it knows its model.
    wait(
        "home screen",
        lambda: "Ask anything" in raw() and "OfflineDemo" in raw(),
        timeout=60,
    )
    if terminal_active():
        x("key", "F6")
    wait_ready()

    # The first message starts the conversation that the TUI then shows.
    # Its list for the last word does not take the Enter.
    x("type", "Two")
    x("key", "shift+Return")
    x("type", "colors @nowhere")
    x("key", "Return")
    wait("first message", lambda: provider.prompts == ["Two\ncolors @nowhere "])
    wait("recorded", lambda: recorded("Two\ncolors @nowhere "))
    wait("the same conversation in Terminal", lambda: "reply 1" in raw())
    wait_ready()
    copy_last_code("reply 1")
    assert state() == "ready"
    first = session()

    # A message during a turn waits in the queue of OpenCode.
    x("type", "slow")
    x("key", "Return")
    wait("second turn", lambda: provider.prompts[-1] == "slow")
    x("type", "next")
    x("key", "Return")
    wait("queued", lambda: rows("queue") and rows("queue")[-1]["data"] == ["next"])
    assert state() == "working" and provider.prompts[-1] == "slow"
    provider.go.set()
    wait("sent from the queue", lambda: provider.prompts[-1] == "next")
    wait("ready", lambda: state() == "ready")
    wait_ready()

    # The TUI keeps another agent to itself until its own next message. Chat
    # does not send with the old one, and keeps the draft.
    def switch(name):
        x("key", "F6")
        wait("Terminal", terminal_active)
        x("key", "shift+Tab")
        wait(name, lambda: f"{name} · OfflineDemo" in raw().splitlines()[-4])
        x("key", "F6")
        wait("Chat", chat_active)
        # An Enter right after the switch can come before the composer.
        wait_ready()
        at_rest()

    switch("Plan")
    sent = len(provider.prompts)
    x("type", "with the right agent")
    x("key", "Return", "sleep", 2)
    screen().save(ROOT / "native-ui/target/chat-opencode-agent.png")
    assert len(provider.prompts) == sent, "sent with another agent"
    switch("Build")
    x("key", "Return")
    wait("sent after all", lambda: provider.prompts[-1] == "with the right agent")
    wait("ready", lambda: state() == "ready")
    wait_ready()

    # Escape twice stops the turn. What waits stays in the queue, and the next
    # message takes it along.
    provider.go.clear()
    x("type", "slow")
    x("key", "Return")
    wait("turn to stop", lambda: provider.prompts[-1] == "slow")
    x("type", "kept")
    x("key", "Return")
    wait("waiting", lambda: rows("queue")[-1]["data"] == ["kept"])
    x("key", "Escape")
    x("sleep", 1.5)
    assert state() == "working", "one Escape stopped the turn"
    x("key", "Escape", "sleep", 0.2, "key", "Escape")
    wait("stopped", lambda: rows("finished")[-1]["data"] == "cancelled")
    wait("still waiting", lambda: rows("finished", "queue")[-1]["data"] == ["kept"])
    provider.go.set()
    wait_ready()
    x("type", "after")
    x("key", "Return")
    wait("both answered", lambda: provider.prompts[-1] in ("kept", "after"))
    wait("empty queue", lambda: rows("queue")[-1]["data"] == [])
    wait("ready again", lambda: state() == "ready")
    assert recorded("kept") and recorded("after")
    wait_ready()

    def allow():
        # Keys that were on their way do not decide. A click counts.
        for _ in range(3):
            x("key", "ctrl+alt+g", "Right", "Return")
        button = wait("permission", lambda: action(ALLOW, 490, 750))
        x("sleep", 1)
        assert not (project / "approve.txt").exists()
        x("mousemove", *button, "click", 1)

    ask("approve", allow)
    assert (project / "approve.txt").read_text() == "authorized"

    def choose():
        # The keys must not arrive before the question does.
        wait("question", lambda: action(ACCENT, 490, 690))
        x("key", "Tab", "sleep", 0.8, "key", "2", "Return")

    ask("ask", choose)
    assert "Blue" in provider.results[-1] and "Red" not in provider.results[-1]

    def choose_pages():
        # While the answers are on their way no choice and no page changes.
        wait("question", lambda: action(ACCENT, 490, 690))
        x("key", "Tab", "sleep", 0.8, "key", "2", "Return")
        x("sleep", 0.5, "key", "2", "Return", "sleep", 0.5)
        with frozen():
            x("key", "Return", "sleep", 0.5)
            at_rest()
            sent = screen().tobytes()
            x("key", "Left", "1", "Return", "sleep", 0.5)
            at_rest()
            assert screen().tobytes() == sent, "changed during the delivery"
            screen().save(ROOT / "native-ui/target/chat-opencode-sending.png")

    ask("ask two", choose_pages)
    names = ("Red", "Blue", "Small", "Large")
    found = [name for name in names if name in provider.results[-1]]
    assert found == ["Blue", "Large"], provider.results[-1]

    def choose_both():
        # Another question waits behind the first and keeps the keyboard. Keys
        # on their way do not answer it.
        wait("first question", lambda: action(ACCENT, 490, 690))
        x("key", "Tab", "sleep", 0.8, "key", "2")
        at_rest()
        first = screen().tobytes()
        x("key", "Return")
        wait("second question", lambda: screen().tobytes() != first)
        at_rest()
        wait("its form", lambda: action(ACCENT, 490, 690))
        x("sleep", 0.8, "key", "2", "Return")

    ask("ask both", choose_both)
    found = [name for name in names if name in provider.results[-1]]
    assert found == ["Blue", "Large"], provider.results[-1]

    # Chat follows /new. The next message belongs to the new conversation.
    x("key", "F6")
    wait("Terminal", terminal_active)
    x("type", "/new")
    wait("command", lambda: "/new" in raw())
    x("key", "Return")
    wait("new view", lambda: session() is None)
    wait("empty prompt", lambda: "Ask anything" in raw())
    x("key", "F6")
    wait("Chat", chat_active)
    wait_ready()
    x("type", "again")
    x("key", "Return")
    wait("message in the new conversation", lambda: provider.prompts[-1] == "again")
    wait("recorded", lambda: recorded("again"))
    assert session() not in (None, first)
    wait("reply in Terminal", lambda: f"reply {len(provider.prompts)}" in raw())
    copy_last_code(f"reply {len(provider.prompts)}")
    screen().save(ROOT / "native-ui/target/chat-opencode-tui.png")

    def documents():
        command = [CLI[0], "editor", "list"]
        return sp.run(command, capture_output=True, text=True, check=False).stdout

    # A conversation can move on, but its program stays where it started. A link
    # opens from the folder where the conversation was at that time.
    def link():
        done = len(rows("finished"))
        x("type", "link")
        x("key", "Return")
        wait("link", lambda: len(rows("finished")) == done + 1)
        wait_ready()

    link()
    x("key", "F6")
    wait("Terminal", terminal_active)
    x("type", "/cd src")
    wait("folder", lambda: "/cd src" in raw())
    x("sleep", 1, "key", "Return", "sleep", 1, "key", "Return")
    # Chat loads the conversation again. It sends nothing for the old view.
    folder = str(project / "src")
    wait("moved", lambda: rows("view")[-1]["data"].get("directory") == folder)
    wait("loaded", lambda: rows("view", "ready")[-1]["event"] == "ready")
    x("key", "F6")
    wait("Chat", chat_active)
    wait_ready()
    link()
    at_rest()
    screen().save(ROOT / "native-ui/target/chat-opencode-moved.png")
    for place, name in [((139, 436), "inner.rs"), ((815, 647), "src/inner.rs")]:
        x("mousemove", *place, "click", 1)
        wait(name, lambda name=name: f"example/{name}" in documents())
        at_rest()
        screen().save(ROOT / "native-ui/target/chat-opencode-link.png")


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if not shutil.which("opencode"):
        raise RuntimeError("Install OpenCode 2 and add opencode to PATH.")
    home = Path.home()
    project = home / "example"
    (project / "src").mkdir(parents=True)
    for name in ("inner.rs", "src/inner.rs"):
        (project / name).write_text("fn inner() {}\n")
    control = home / f"gladterm-{os.getuid()}/control"
    os.environ.update(
        SHELL="/bin/bash",
        FIXTURE_KEY="loopback-only",
        OPENCODE_DISABLE_MODELS_FETCH="true",
        OPENCODE_DISABLE_AUTOUPDATE="true",
    )

    def log():
        return next(control.parent.glob("events-*/events.jsonl"))

    inline = "--inline" in sys.argv
    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as provider:
        provider.prompts, provider.results = [], []
        provider.go = threading.Event()
        opencode_acp.configure(home, provider.server_port)
        settings = home / ".config/opencode/cli.json"
        settings.write_text(SETTINGS)
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        with sp.Popen([CLI[0], "serve"], cwd=home) as daemon:
            try:
                wait_for_service(daemon, control)
                command = ["open", "--cd", project]
                if not inline:
                    command = ["run", "opencode", "--native", "--cd", project]
                with (
                    closing(Connection(str(control))) as api,
                    window(cli=[CLI[0], *command]),
                ):
                    try:
                        if inline:
                            wait("shell", terminal_active)
                            send("opencode")
                        exercise(api, 1, project, provider, log)
                    except Exception:
                        screen().save(ROOT / "native-ui/target/opencode-chat-failed.png")
                        raise
                # The plugin is loaded for one process and installed nowhere.
                assert settings.read_text() == SETTINGS
            finally:
                daemon.terminate()
                sp.run(["opencode", "service", "stop"], check=False)
                provider.shutdown()
    print("OpenCode TUI and Chat: conversation, queue, Stop, approval, question, /new.")


if __name__ == "__main__":
    main()
