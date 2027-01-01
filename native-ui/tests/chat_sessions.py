"""Use Chat for a long time like a person, in a random but repeatable order.

native-ui/tests/run.sh native-ui/tests/chat_sessions.py claude|codex PROGRAM [SEED] [STEPS] [--direct]
native-ui/tests/run.sh native-ui/tests/chat_sessions.py claude PROGRAM codex PROGRAM [SEED] [STEPS]

Two conversations of the real program, or one of each, run in one window. Servers
in this test play the model. Each message has a word of its own. What the program asks the
model tells how often it got a message.
"""

import json
import os
import random
import re
import signal
import subprocess as sp
import sys
import threading
from contextlib import contextmanager
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
from time import monotonic, sleep

import claude_chat
from accessibility import accessibility_bus, descendants
from agent_replay import composer, create, focus, press
from automation import APP, HOME
from cli import Cli
from crash import window
from editor import set_clipboard
from flow import visible_windows, wait, x
from gi.repository import Atspi, GLib
from managed_shell import local_agent
from PIL import Image
from restart import RESTARTED, next_window
from screen_reader import find, nodes, text
from workspace import send

from tests.test_daemon import visible

ARGS = sys.argv[1:]
PROGRAMS = {
    name: ARGS[ARGS.index(name) + 1] for name in ("claude", "codex") if name in ARGS
}
DIRECT = "--direct" in ARGS
NUMBERS = [int(word) for word in ARGS if word.isdigit()]
SEED = NUMBERS[0] if NUMBERS else 1
STEPS = NUMBERS[1] if len(NUMBERS) > 1 else 30
WORDS = [
    "Describe a color",
    "请继续检查这个文件，然后告诉我结果。",
    "First line\n第二行\n\n- a list\n- 列表",
    '`code`, "quotes", $HOME and a \\ backslash',
    "A very long message. 很长的一段文字。" * 150,
    "\n".join(f"Line {n} of a pasted file" for n in range(80)),
]
SKILL, HELLO = "Greet the user as a friend.", "Hello, friend."
PLAN = "# Paint the wall\n\nOne coat of blue."
MARK = r"m\d+[a-z]+z"
SENT_LATE = ("has received the message", "typing or sending")

requests = []
gate = threading.Event()


def answer(mark):
    return f"Answer {number(mark)}"


def number(mark):
    return re.search(r"\d+", mark)[0]


def script(name, messages):
    """The model does what the last message with a mark asks for."""
    everything = str(messages)
    last = str(messages[-2:])
    if DIRECT:
        # GladTerm only sees the work of this one if it takes a moment.
        sleep(0.7)
    if re.search("detailed summary|CHECKPOINT", str(messages[-1])):
        return "A summary.", None
    if SKILL in last:
        return HELLO, None
    requests.append(everything)
    mark = (re.findall(MARK, everything) or ["m0sayz"])[-1]
    since = everything[everything.rindex(mark) :] if mark in everything else ""
    results = len(re.findall("'(?:tool_result|function_call_output)'", since))
    claude = name == "claude"
    # The mark itself must not be in anything that the model writes.
    call = {"id": f"call-{number(mark)}-{results}"}
    if "tasks" in mark and results < (3 if claude else 2):
        return tasks(claude, results, everything, call)
    if results:
        result = str([m for m in messages if "'tool_result'" in str(m)][-1:])
        if "asks" in mark and not ("蓝色" in result and "Small" in result):
            return f"Not what the user chose: {result}", None
        return answer(mark), None
    if "hold" in mark:
        return held(answer(mark)), None
    if "file" in mark:
        return "", create(name, file_of(mark))
    if "plan" in mark:
        if not claude:
            return f"<proposed_plan>\n{PLAN}\n</proposed_plan>", None
        # Claude Code names the file for the plan and reads it from there.
        path = Path(re.findall(r"/[^\s'\"`\\]+/plans/[\w-]+\.md", everything)[-1])
        if path.resolve().parent != (HOME / ".claude/plans").resolve():
            raise ValueError(f"No plan of this test: {path}")
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(PLAN)
        return "", call | {"name": "ExitPlanMode", "input": {"plan": PLAN}}
    if "helper" in mark:
        task = {
            "description": "Count the files",
            "prompt": "Count the files here.",
            "subagent_type": "general-purpose",
            "run_in_background": False,
        }
        return "", call | {"name": "Agent", "input": task}
    if "asks" in mark:
        questions = [
            {
                "question": f"Which {what}?",
                "header": what,
                "multiSelect": False,
                "options": [
                    {"label": label, "description": "One of two"} for label in labels
                ],
            }
            for what, labels in (("color", ["Red", "蓝色"]), ("size", ["Big", "Small"]))
        ]
        return "", call | {"name": "AskUserQuestion", "input": {"questions": questions}}
    return answer(mark), None


def tasks(claude, results, everything, call):
    """Write a list with one task, begin it, wait and finish it."""
    if not claude:
        status = ["in_progress", "completed"][results]
        plan = [{"step": "Mix the paint", "status": status}]
        text = held("") if results else ""
        return text, call | {"name": "update_plan", "plan": plan}
    if results == 0:
        task = {
            "subject": "Mix the paint",
            "description": "Blue",
            "activeForm": "Mixing",
        }
        return "", call | {"name": "TaskCreate", "input": task}
    task = re.findall(r"Task #(\d+) created", everything)[-1]
    status = ["in_progress", "completed"][results - 1]
    text = held("") if results == 2 else ""
    change = {"taskId": task, "status": status}
    return text, call | {"name": "TaskUpdate", "input": change}


def held(end):
    yield "It takes a while. "
    gate.wait(60)
    yield end


def file_of(mark):
    return f"{answer(mark)}.txt".replace(" ", "-")


def names(role=None):
    try:
        return [n.get_name() for n in nodes() if role in (None, n.get_role())]
    except GLib.Error:
        return []


def in_chat():
    return find(Atspi.Role.ENTRY, "Message")


def sends():
    try:
        buttons = [
            (n.get_name(), n.get_description())
            for n in nodes()
            if n.get_role() == Atspi.Role.BUTTON
        ]
    except GLib.Error:
        return False
    return ("Send", "") in buttons


class Side:
    """One conversation and what the user expects of it."""

    def __init__(self, session, name):
        self.session, self.name = session, name
        self.claude = name == "claude"
        self.folder = HOME / ("demo" if self.claude else "example")
        self.sent = []
        # The first of these began the conversation.
        self.whole = True
        self.gone = []
        # Chat knows the text of its own messages until its window ends.
        self.known = False


class Person:
    def __init__(self, api, cli):
        self.api, self.cli = api, cli
        self.random = random.Random(SEED)
        self.count = 0
        self.sides = []
        self.side = None

    # What there is to see.

    def frame(self):
        return visible(self.api.call("poll", id=self.side.session, after=0, wait=0))

    def state(self):
        rows = self.api.call("overview")["sessions"]
        return next(r.get("state") for r in rows if r["id"] == self.side.session)

    def pane(self):
        panes = self.cli.json("pane", "list", "--window", self.cli.window)["panes"]
        return next(p["pane"] for p in panes if p.get("session") == self.side.session)

    def received(self, mark):
        return any(mark in request for request in requests)

    # What the user does.

    def message(self, kind):
        self.count += 1
        mark = f"m{self.count}{kind}z"
        return mark, f"{mark} {self.random.choice(WORDS)}"

    def write(self, words):
        focus("Message")
        x("key", "ctrl+a", "BackSpace")
        wait("empty draft", lambda: not text(composer()))
        set_clipboard(words)
        x("key", "ctrl+v")
        self.draft(words)

    def draft(self, words):
        wait(f"draft {words[:40]!r}", lambda: text(composer()) == words)

    def submit(self, kind, hurry=False):
        """Send, and perhaps look elsewhere before the program reports it."""
        mark, words = self.message(kind)
        self.write(words)
        while True:
            wait("Chat can send", sends)
            x("key", "Return")
            if hurry:
                self.look_away()
            wait("the draft at rest", lambda: self.settled(words), timeout=25)
            if not text(composer()):
                break
            # F6 can come before the first byte. Then nothing may arrive.
            sleep(2)
            assert hurry and not self.received(mark), f"{mark} is sent and a draft"
            hurry = False
        self.side.sent.append(mark)
        self.side.known = True
        return mark

    def settled(self, words):
        draft = text(composer())
        assert draft in ("", words), f"another draft: {draft[:80]!r}"
        return not draft or sends()

    def leave(self):
        """To Terminal. A command of the program goes there by itself."""
        if in_chat():
            x("key", "F6")
        wait("Terminal", lambda: not in_chat())

    def back(self):
        x("key", "F6")
        wait("Chat", in_chat)

    def command(self, words):
        self.write(words)
        wait("Chat can send", sends)
        # Escape closes the list of commands.
        x("key", "Escape", "Return")
        wait("Terminal", lambda: not in_chat())

    def look_away(self):
        self.random.choice([self.terminal, self.tab, self.resize, self.move])()

    def terminal(self):
        self.leave()
        sleep(self.random.random())
        self.back()

    def show(self, side):
        self.side = side
        self.cli.text("pane", "focus", "--pane", self.pane())
        wait("Chat of the tab", in_chat)

    def tab(self):
        """Hide the tab for a moment."""
        side = self.side
        self.show(next(s for s in self.sides if s != side))
        sleep(self.random.random())
        self.show(side)

    def resize(self):
        width, height = self.random.choice([(1000, 1000), (1300, 1500), (1600, 2000)])
        x("windowsize", self.cli.wid, width, height)
        sleep(0.3)

    def moves(self, *args):
        """Move the pane as soon as the window lets it go."""
        end = monotonic() + 25
        while (done := self.cli.result("pane", "move", *args, "--json")).returncode:
            assert any(why in done.stderr for why in SENT_LATE), done
            assert monotonic() < end, done
            sleep(0.1)
        return json.loads(done.stdout)

    def move(self):
        """To a window of its own and back."""
        main = self.cli.wid
        moved = self.moves("--pane", self.pane(), "--new-window", "--focus")
        pid = self.cli.window
        other = wait(
            "the new window",
            lambda: next((w for w in visible_windows(main, pid) if w != main), None),
        )
        x("windowfocus", "--sync", other)
        sleep(0.5)
        self.moves(
            *("--window", moved["window"], "--pane", moved["pane"]),
            *("--to-window", self.cli.window, "--new-tab", "--focus"),
        )
        wait("one window", lambda: visible_windows(main, pid) == [main])
        x("windowfocus", "--sync", main)
        wait("Chat in the first window", in_chat)

    # The steps.

    def say(self):
        self.submit("say", hurry=self.random.random() < 0.6)

    def keep_draft(self):
        _, words = self.message("draft")
        self.write(words)
        for _ in range(2):
            self.look_away()
            self.draft(words)
        x("key", "F5")
        self.draft(words)
        focus("Message")
        x("key", "ctrl+a", "BackSpace")

    def queue(self):
        """Send while the program works. Perhaps change that message there."""
        gate.clear()
        first = self.submit("hold")
        wait("the model works", lambda: self.received(first))
        more = self.random.randint(1, 2)
        for _ in range(more):
            mark = self.submit("say", hurry=self.random.random() < 0.4)
        # Claude Code gives all of them back at once.
        if more == 1 and self.random.random() < 0.7:
            self.edit_queued(mark)
        gate.set()

    def edit_queued(self, mark):
        self.leave()
        if not self.side.claude and "edit last queued" not in self.frame():
            return self.back()
        x("key", "Up" if self.side.claude else "shift+Left")
        prompt = rf"[❯›]\s*({mark}|\[Pasted)"
        wait("the message in the prompt", lambda: re.search(prompt, self.frame()))
        sleep(0.5)
        # Both programs drop a whole draft on Ctrl+C and go on working.
        x("key", "ctrl+c")
        sleep(0.5)
        new, _ = self.message("say")
        x("type", new)
        wait("another message", lambda: new in self.frame())
        x("key", "Return")
        sleep(0.7)
        self.back()
        self.side.sent[self.side.sent.index(mark)] = new
        self.side.gone.append(mark)
        self.side.known = False

    def interrupt(self):
        gate.clear()
        first = self.submit("hold")
        wait("the model works", lambda: self.received(first))
        wait("its first words", lambda: "It takes a while" in self.frame())
        focus("Message")
        x("key", "Escape", "Escape")
        wait("interrupted", lambda: self.state() not in ("working", "running"))
        gate.set()
        self.submit("say")

    def approve(self):
        mark = self.submit("file")
        wait("the request", lambda: find(Atspi.Role.BUTTON, "Confirm"), timeout=40)
        file = self.side.folder / file_of(mark)
        if self.random.random() < 0.5:
            self.look_away()
            wait("the same request", lambda: find(Atspi.Role.BUTTON, "Confirm"))
        assert not file.exists()
        once = "Yes" if self.side.claude else "Yes, proceed (y)"
        press(Atspi.Role.RADIO_BUTTON, once)
        press(Atspi.Role.BUTTON, "Confirm")
        wait("the file", file.exists)

    def ask(self):
        self.submit("asks")
        wait("the questions", lambda: find(Atspi.Role.RADIO_BUTTON, "Red"), timeout=40)
        if self.random.random() < 0.5:
            self.look_away()
        for label in ("蓝色", "Small"):
            press(Atspi.Role.RADIO_BUTTON, label)
            press(Atspi.Role.BUTTON, "Next")
        press(Atspi.Role.BUTTON, "Submit")

    def helper(self):
        """A subagent works for the conversation."""
        self.submit("helper")

    def tasks(self):
        """The list of tasks stays above the message box until all are done."""
        gate.clear()
        self.submit("tasks")
        wait("the task", lambda: "Tasks  0/1" in names())
        if self.random.random() < 0.5:
            self.look_away()
            wait("the same task", lambda: "Tasks  0/1" in names())
        gate.set()
        wait("no task left", lambda: "Tasks  0/1" not in names())

    def plan(self):
        """Approve a plan of Claude Code. Go on planning with Codex, then stop."""
        self.plan_mode(True)
        self.submit("plan")
        choice = (
            "Yes, manually approve edits"
            if self.side.claude
            else "No, stay in Plan mode"
        )
        wait("the plan", lambda: find(Atspi.Role.RADIO_BUTTON, choice), timeout=40)
        wait("its text", lambda: "One coat of blue." in names())
        if self.random.random() < 0.5:
            self.look_away()
        press(Atspi.Role.RADIO_BUTTON, choice)
        press(Atspi.Role.BUTTON, "Confirm")
        wait("the end of the form", lambda: not find(Atspi.Role.RADIO_BUTTON, choice))
        self.plan_mode(False)
        self.submit("say")

    def plan_mode(self, wanted):
        def planning():
            rows = [row for row in self.frame().splitlines() if row.strip()]
            return "plan mode" in " ".join(rows[-3:]).lower()

        wait("the program at rest", lambda: self.state() != "working")
        self.leave()
        for _ in range(5):
            if planning() == wanted:
                return self.back()
            x("key", "shift+Tab")
            sleep(0.7)
        raise AssertionError(f"plan mode is not {wanted}")

    def skill(self):
        """The text of a skill goes to the model, and its reply to Chat."""
        before = self.rows().count(HELLO)
        if self.side.claude:
            self.command("/greet")
            wait("the skill", lambda: HELLO in self.frame())
            self.back()
        else:
            self.write("$greet")
            wait("Chat can send", sends)
            x("key", "Escape", "Return")
            wait("the skill on its way", lambda: not text(composer()))
        wait("its reply", lambda: self.rows().count(HELLO) > before)
        self.submit("say")

    def compact(self):
        """A summary replaces the messages for the model."""
        if len(self.side.sent) < 3:
            return self.submit("say")
        self.command("/compact")
        wait("the summary", lambda: "ompacted" in self.frame(), timeout=60)
        self.back()
        self.side.sent, self.side.whole = [], False
        return self.submit("say")

    def clear(self):
        """The next message is the first of a new conversation."""
        self.command("/clear" if self.side.claude else "/new")
        sleep(1)
        self.back()
        self.side.sent, self.side.whole = [], True
        self.submit("say")

    def resume(self):
        """Open another conversation and return to this one."""
        sent, whole = self.side.sent, self.side.whole
        self.clear()
        if not whole or not sent:
            return
        self.check()
        self.command("/resume")
        wait("the list", lambda: "Resume" in self.frame())
        # The search finds the first message of the conversation.
        x("type", sent[0])
        sleep(1)
        assert sent[0] in self.frame(), self.frame()
        x("key", "Return")
        wait("the old reply", lambda: answer(sent[-1]) in self.frame())
        sleep(1)
        self.back()
        self.side.sent, self.side.known = sent, False
        self.check()
        self.submit("say")

    def picture(self):
        """Chat takes no picture and keeps the draft."""
        _, words = self.message("draft")
        self.write(words)
        file = HOME / "picture.png"
        Image.new("RGB", (40, 30), "red").save(file)
        clipboard = ["xclip", "-selection", "clipboard", "-t", "image/png", "-i"]
        sp.run([*clipboard, file], check=True)
        x("key", "ctrl+v")
        sleep(1)
        self.draft(words)
        x("key", "ctrl+a", "BackSpace")

    def restart(self):
        restarted = self.cli.json("restart", "window", "--window", self.cli.window)
        assert restarted == RESTARTED
        next_window(self.cli)
        x("windowsize", self.cli.wid, 1600, 2000)
        for side in self.sides:
            side.known = False
            self.side = side
            self.cli.text("pane", "focus", "--pane", self.pane())
            sleep(1)
            if not in_chat():
                # Only an agent that GladTerm started returns in Chat by itself.
                x("key", "F6")
                wait("Chat after the restart", in_chat)

    def other(self):
        self.show(next(s for s in self.sides if s != self.side))

    # What must be true after each of them.

    def check(self):
        side = self.side
        wait("the end of the work", lambda: self.state() not in ("working", "approval"))
        wait("Chat can send again", sends)
        assert not text(composer()), text(composer())[:80]
        if not side.sent:
            return
        last = side.sent[-1]
        said = answer(last)
        wait(f"{said} in Terminal", lambda: said in self.frame())
        wait(f"{said} in Chat", lambda: self.rows().count(said) == 1)
        # The last request has the whole conversation.
        request = next(r for r in reversed(requests) if last in r)
        counts = {mark: request.count(mark) for mark in side.sent}
        assert set(counts.values()) == {1}, f"delivered: {counts}"
        assert not any(self.received(mark) for mark in side.gone), "sent after an edit"
        marks = [m for row in self.rows() for m in re.findall(MARK, row)]
        assert len(marks) == len(set(marks)), f"shown twice: {marks}"
        assert last in marks or not side.known, f"{last} is not shown"
        stale = [r for r in self.rows() if any(mark in r for mark in side.gone)]
        assert all(row.startswith("Not sent") for row in stale), stale

    def rows(self):
        log = find(Atspi.Role.LOG, "Chat")
        try:
            return [
                node.get_name()
                for node in descendants(log)
                if node.get_role() == Atspi.Role.LABEL
            ]
        except (GLib.Error, AttributeError):
            return []

    def start(self, session, name):
        self.side = Side(session, name)
        self.sides.append(self.side)
        send(f"cd {self.side.folder}")
        send(f"command {name}" if DIRECT else name)
        arrow = "❯" if self.side.claude else "›"
        wait("the program", lambda: arrow in self.frame(), timeout=45)
        x("sleep", 2, "key", "F6")
        wait("Chat", lambda: in_chat() and sends(), timeout=60)


def exercise(api, wid):
    person = Person(api, Cli(api, wid))
    first = person.cli.window
    x("windowsize", wid, 1600, 2000)
    wait("shell", lambda: find(Atspi.Role.TERMINAL))
    person.start(1, next(iter(PROGRAMS)))
    # The keyboard is in the first tab until the second one is there.
    tab = person.cli.json("tab", "new", "--focus")
    wait("second shell", lambda: not in_chat())
    sleep(1)
    person.start(tab["session"], [*PROGRAMS][-1])
    steps = {
        person.say: 6,
        person.queue: 4,
        person.other: 3,
        person.keep_draft: 2,
        person.interrupt: 2,
        person.approve: 2,
        person.plan: 2,
        person.tasks: 2,
        person.skill: 1,
        person.compact: 1,
        person.clear: 1,
        person.resume: 1,
        person.picture: 1,
        person.restart: 1,
    }
    try:
        for count in range(1, STEPS + 1):
            claude = {person.ask: 2, person.helper: 2} if person.side.claude else {}
            choice = steps | claude
            (step,) = person.random.choices(list(choice), choice.values())
            side = f"{person.side.name} {person.side.session}"
            print(f"{count}. {step.__name__} in {side}", flush=True)
            began = monotonic()
            step()
            person.check()
            print(f"   {monotonic() - began:.1f} s", flush=True)
    except Exception:
        print("\n".join(filter(None, names()))[-3000:])
        print(person.frame()[-2000:])
        raise
    finally:
        gate.set()
        if person.cli.window != first:
            os.kill(person.cli.window, signal.SIGTERM)
    print(f"{[*PROGRAMS]}: {person.count} messages in {STEPS} steps, seed {SEED}")


@contextmanager
def agents():
    """The service with the programs, each with a model of its own."""
    *more, name = PROGRAMS
    with ThreadingHTTPServer(("127.0.0.1", 0), claude_chat.Provider) as server:
        if more:
            server.script = partial(script, "claude")
            port = server.server_port
            env, _ = claude_chat.environment(HOME, port, PROGRAMS["claude"])
            # The service hands these to both programs.
            os.environ |= {
                k: v for k, v in env.items() if k[:3] in ("ANT", "CLA", "DIS")
            }
            threading.Thread(target=server.serve_forever, daemon=True).start()
        model = partial(script, name)
        with local_agent(name, PROGRAMS[name], approval=True, script=model) as agent:
            claude = HOME / ".claude"
            claude.mkdir(exist_ok=True)
            (claude / "settings.json").write_text('{"permissions":{"ask":["Write"]}}')
            for folder in (claude, HOME / ".codex"):
                skill = folder / "skills/greet/SKILL.md"
                skill.parent.mkdir(parents=True)
                skill.write_text(
                    f"---\nname: greet\ndescription: Say hello\n---\n\n{SKILL}\n"
                )
            try:
                yield agent[0]
            finally:
                if more:
                    server.shutdown()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    settings = HOME / ".config/gladterm/settings.json"
    settings.parent.mkdir(parents=True)
    small = {"ui_size": 10, "chat_size": 10}
    keep = {"close_tab": "keep", "close_window": "keep"}
    settings.write_text(json.dumps(small | keep))
    bus = accessibility_bus()
    Atspi.init()
    try:
        with agents() as api, window(cli=[APP, "open", "--cd", HOME]) as wid:
            exercise(api, wid)
    finally:
        Atspi.exit()
        bus.down()
