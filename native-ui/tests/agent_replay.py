"""Compare Chat with what a stock CLI did in the same session.

native-ui/tests/run.sh native-ui/tests/agent_replay.py claude|codex /path/to/program

A server in this test plays the model. The program's own log of the conversation
says which turns, calls and results there were, and its screen says when it asks.
"""

import json
import os
import re
import signal
import subprocess as sp
import sys
from pathlib import Path
from time import monotonic, sleep

import gi
from accessibility import accessibility_bus, descendants
from crash import window
from flow import wait, x
from managed_shell import APP, HOME, local_agent, send
from screen_reader import find, focused, nodes, text

from tests.test_daemon import visible

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

BLUE = "Blue is **calm**.\n\n- 天空"
FORM = "Tool permission requested"
STRAY = "This must stay a draft"
CHECKING = "Checking the foreground application…"
WORKING, ASKS = "working", "approval"


def read(name, file):
    if name == "claude":
        path = str(HOME / "demo" / file)
        return {"id": file, "name": "Read", "input": {"file_path": path}}
    return {"id": file, "cmd": f"cat {file}"}


def create(name, file):
    if name == "claude":
        args = {"file_path": str(HOME / "demo" / file), "content": "x"}
        return {"id": file, "name": "Write", "input": args}
    return {
        "id": file,
        "cmd": f"touch {file}",
        "sandbox_permissions": "require_escalated",
        "justification": f"Create {file}?",
    }


def turns(name):
    """Each prompt, the replies of the model and the statuses that follow."""
    look = [
        ("Looking at both.", read(name, "notes.txt")),
        # Text between them, because Chat puts calls in a row into one group.
        ("Now the other.", read(name, "missing.txt")),
        ("One is missing.", None),
    ]
    allowed = [("", create(name, "allowed.txt")), ("It exists.", None)]
    done = [WORKING, "ready"]
    return [
        # The same words twice are two turns.
        ("Describe a color", [(BLUE, None)], done),
        ("Describe a color", [(BLUE, None)], done),
        ("Look at the notes", look, done),
        ("Create a file", allowed, [WORKING, ASKS, *done]),
        (
            "Create another file",
            [("", create(name, "refused.txt"))],
            [WORKING, ASKS, "interrupted"],
        ),
        ("Is it still there?", [("Yes.", None)], done),
    ]


def planned(name):
    """The turns and calls that the program must log and Chat must show."""
    lines = []
    for prompt, answers, statuses in turns(name):
        lines.append(("You", prompt))
        for said, call in answers:
            if said:
                lines.append(("Claude Code" if name == "claude" else "Codex", said))
            if call:
                failed = call["id"] in ("missing.txt", "refused.txt")
                lines.append((*target(call), "failed" if failed else "done"))
        if statuses[-1] == "interrupted":
            lines.append(("Interrupted",))
    return lines


def target(call):
    if "name" in call:
        return call["name"], Path(call["input"]["file_path"]).name
    # Chat names the file that a command only reads.
    return "Shell command", call["cmd"].removeprefix("cat ")


def happened(name):
    """The turns and calls in the program's own log, in order."""
    folder = ".claude/projects" if name == "claude" else ".codex/sessions"
    (log,) = (HOME / folder).rglob("*.jsonl")
    lines, calls = [], {}

    def call(key, *what):
        calls[key] = len(lines)
        lines.append((*what, "open"))

    def result(key, failed):
        at = calls[key]
        lines[at] = (*lines[at][:-1], "failed" if failed else "done")

    for row in map(json.loads, log.read_text().splitlines()):
        if name == "codex":
            item = row["payload"]
            kind = item.get("type")
            if kind == "item_completed" and "Message" in item["item"]["type"]:
                said = "".join(part["text"] for part in item["item"]["content"])
                user = item["item"]["type"] == "UserMessage"
                lines.append(("You" if user else "Codex", said))
            elif kind == "function_call":
                call(item["call_id"], *target(json.loads(item["arguments"])))
            elif kind == "function_call_output":
                result(item["call_id"], "exited with code 0" not in item["output"])
            elif kind == "turn_aborted":
                lines.append(("Interrupted",))
        elif row["type"] in ("user", "assistant") and not row.get("isMeta"):
            content = row["message"]["content"]
            if isinstance(content, str):
                content = [{"type": "text", "text": content}]
            for part in content:
                if part["type"] == "tool_use":
                    call(part["id"], *target(part))
                elif part["type"] == "tool_result":
                    result(part["tool_use_id"], part.get("is_error"))
                elif part["text"].startswith("[Request interrupted"):
                    lines.append(("Interrupted",))
                else:
                    user = row["type"] == "user"
                    lines.append(("You" if user else "Claude Code", part["text"]))
    return lines


def displayed(line):
    """How Chat writes the Markdown of this test."""
    return tuple(part.replace("**", "").replace("\n\n- ", "\n•  ") for part in line)


def shown():
    """The turns and calls in Chat. The window is high enough for all of them."""
    lines = []
    for node in descendants(find(Atspi.Role.LOG, "Chat")):
        role, name = node.get_role(), node.get_name()
        *parts, badge = name.split(" · ")
        if role == Atspi.Role.HEADING:
            lines.append((name, ""))
        elif role == Atspi.Role.BUTTON and name == "Interrupted":
            lines.append((name,))
        elif role == Atspi.Role.BUTTON and badge.isupper():
            # Any other badge means that Chat does not know the outcome.
            outcome = {"FINISHED": "done", "FAILED": "failed"}.get(badge, badge)
            lines.append((*parts[:2], outcome))
        elif role == Atspi.Role.LABEL:
            *speaker, said = lines.pop() if lines else ("The start is missing", "")
            lines.append((*speaker, f"{said}\n{name}".lstrip("\n")))
    return lines


class Watch:
    """Sample the program and GladTerm together, and keep every contradiction."""

    def __init__(self, api, project, replies):
        self.api, self.project = api, project
        # The model still owes these, so the turn goes on.
        self.replies = replies
        self.started = False
        self.problems = []
        self.chat, self.service = ["ready"], ["ready"]

    def asks(self):
        frame = visible(self.api.call("poll", id=1, after=0, wait=0))
        # The arrow moves to another row before a refusal.
        return bool(re.search(r"^\s*[❯›]?\s*1\. Yes", frame, re.MULTILINE))

    def sample(self):
        """Whether the program asks, and whether Chat can send."""
        before = self.asks()
        try:
            tree = [
                (node.get_role(), node.get_name(), node.get_description())
                for node in nodes()
            ]
        except GLib.Error:
            return before, False  # Chat drew again meanwhile.
        state = self.api.call("overview")["sessions"][0].get("state")
        after = self.asks()
        buttons = [row[1:] for row in tree if row[0] == Atspi.Role.BUTTON]
        if not buttons:
            return before, False
        status = buttons[0][0].lower().replace("needs approval", ASKS)
        for seen, now in ((self.chat, status), (self.service, state)):
            if seen[-1] != now:
                seen.append(now)
        sends = ("Send", "") in buttons
        early = {status, state} - {WORKING, ASKS}
        if self.started and self.replies and early:
            self.problems.append(f"{early} while the program works")
        if before and after and sends:
            self.problems.append("Chat can send while the program asks")
        sending = any(row[1] == "Sending…" for row in tree)
        if not before and not after and ("Confirm", "") in buttons and not sending:
            self.problems.append("Chat offers an answer that nobody asked for")
        return before and after, sends

    def until(self, what, condition, seconds=40):
        end = monotonic() + seconds
        while not condition(*self.sample()):
            if monotonic() > end:
                problems = "\n".join(self.problems)
                # A refused answer names its reason in the window.
                said = [name for node in nodes() if (name := node.get_name())]
                raise TimeoutError(
                    f"{what}: {self.chat}, {self.service}\n{problems}\n{said}"
                )

    def rest(self):
        end = monotonic() + 1
        self.until("rest", lambda *_: monotonic() > end)

    def turn(self, prompt, statuses):
        before = self.chat[-1]
        self.chat, self.service = [before], [before]
        focus("Message")
        x("type", prompt)
        wait("prompt in Chat", lambda: text(composer()) == prompt)
        self.until("Chat can send", lambda _, sends: sends)
        x("key", "Return")
        self.until("start", lambda *_: len(self.chat) > 1 < len(self.service))
        self.started = True
        if ASKS in statuses:
            self.answer(statuses[-1] == "ready")
        self.until("end", lambda *_: self.chat[-1] == self.service[-1] == statuses[-1])
        self.rest()
        self.started = False
        for where, seen in (("Chat", self.chat), ("The service", self.service)):
            # Codex can report work for a moment before a refused turn ends.
            if seen[-3:] == [ASKS, WORKING, "interrupted"]:
                del seen[-2]
            if seen != [before, *statuses]:
                self.problems.append(f"{where} after {prompt!r}: {seen}")

    def answer(self, allow):
        x("type", STRAY)
        self.until("request", lambda asks, _: asks)
        # Neither a key nor a command may answer the request or send the draft.
        x("key", "Return")
        command = [APP, "agent", "message", STRAY, "--session", "1"]
        refused = sp.run(command, capture_output=True, text=True, check=False)
        assert refused.returncode, "A command sent a message into the request"
        assert "approval" in refused.stderr, refused.stderr
        self.until("form", lambda *_: find(Atspi.Role.BUTTON, "Confirm"))
        x("key", "Return")
        self.rest()
        assert self.asks(), "The request was answered without the user"
        assert text(composer()) == STRAY
        file = self.project / ("allowed.txt" if allow else "refused.txt")
        assert not file.exists()
        claude = find(Atspi.Role.RADIO_BUTTON, "Yes")
        request = (
            f"Do you want to create {file.name}?" if claude else f"touch {file.name}"
        )
        form = [n.get_name() for n in nodes(find(Atspi.Role.PANEL, FORM))]
        assert request in form, f"Chat shows another request: {form}"
        if allow:
            once = "Yes" if claude else "Yes, proceed (y)"  # Not for later ones.
            press(Atspi.Role.RADIO_BUTTON, once)
            wait("only this choice", lambda: checked() == [once])
        press(Atspi.Role.BUTTON, "Confirm" if allow else "Cancel")
        self.until("answer", lambda *_: not self.asks())
        # Before anything slow, because the work after it can be short.
        self.until("result", lambda *_: ASKS not in (self.chat[-1], self.service[-1]))
        focus("Message")
        x("key", "ctrl+a", "BackSpace")
        wait("empty composer", lambda: not text(composer()))
        assert not allow or wait("file", file.exists)


def checked():
    state = Atspi.StateType.CHECKED
    choices = [n for n in nodes() if n.get_role() == Atspi.Role.RADIO_BUTTON]
    return [n.get_name() for n in choices if n.get_state_set().contains(state)]


def composer():
    return wait("composer", lambda: find(Atspi.Role.ENTRY, "Message"))


def focus(name):
    node = wait(name, lambda: find(Atspi.Role.ENTRY, name))
    node.grab_focus()
    wait(f"focus on {name}", lambda: focused(node))


def press(role, name):
    assert wait(name, lambda: find(role, name)).do_action(0)


def main(name, binary):
    replies, requests = [], []

    def script(messages):
        requests.append(str(messages))
        sleep(3)  # A sample took up to 1.2 seconds on a busy computer.
        return replies.pop(0) if replies else ("An unexpected request.", None)

    # Small text keeps more of the conversation in view.
    settings = HOME / ".config/gladterm/settings.json"
    settings.parent.mkdir(parents=True)
    settings.write_text(json.dumps({"ui_size": 10, "chat_size": 10}))
    with (
        local_agent(name, binary, approval=True, script=script) as (
            api,
            daemon,
            project,
            _,
        ),
        window(cli=[APP, "open", "--cd", project]) as wid,
    ):
        version = sp.check_output([binary, "--version"], text=True)
        version = re.search(r"\d+\.\d+\.\d+", version)[0]
        (project / "notes.txt").write_text("alpha\n")
        # Higher than the screen, so that Chat keeps every row.
        x("windowsize", wid, 1600, 2000)
        wait("shell", lambda: find(Atspi.Role.TERMINAL))
        send(name)
        watch = Watch(api, project, replies)

        def started():
            frame = api.call("poll", id=1, after=0, wait=0)
            return frame.get("inline") and "bracketed" in frame["modes"]

        wait("program", started, timeout=45)
        x("sleep", 1, "key", "F6")
        watch.until("Chat", lambda _, sends: sends)
        for prompt, answers, statuses in turns(name):
            replies[:] = answers
            watch.turn(prompt, statuses)
        problems, plan = watch.problems, planned(name)
        for label in ("Chat", "Chat after F5"):
            watch.rest()
            asked = sum(len(answers) for _, answers, _ in turns(name))
            settled = watch.chat[-1], watch.service[-1], len(requests)
            if settled != ("ready", "ready", asked):
                problems.append(f"{label}: ends with {settled}, {asked} requests due")
            for what, lines in (("The log", happened(name)), (label, shown())):
                wanted = plan if what == "The log" else [displayed(n) for n in plan]
                if lines != wanted:
                    problems.append(f"{what}: {lines}\ninstead of {wanted}")
            if label == "Chat":
                # Chat starts empty and waits for the service, which shows that
                # it reads the conversation again.
                os.kill(daemon, signal.SIGSTOP)
                try:
                    x("key", "F5")
                    wait("new Chat", lambda: find(Atspi.Role.LABEL, CHECKING))
                finally:
                    os.kill(daemon, signal.SIGCONT)
                watch.until("Chat after F5", lambda _, sends: sends)
        if (project / "refused.txt").exists() or STRAY in str(requests):
            problems.append("Something was approved or sent without the user")
        if problems:
            raise AssertionError("\n".join([f"{name} {version}", *problems]))
    print(f"{name} {version}: {len(plan)} messages and calls and all statuses match")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(*sys.argv[1:])
    finally:
        Atspi.exit()
        bus.down()
