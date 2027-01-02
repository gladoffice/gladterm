"""gladterm agent in a real window. The agent is a local stand-in for Claude Code."""

import json
import os
import shutil
import signal
from contextlib import closing
from pathlib import Path
from threading import Timer
from time import sleep

from claude_chat import SEND_COLORS
from cli import (
    APP,
    BASH,
    DENIED,
    FAILED,
    HOME,
    MISSING,
    TIMEOUT,
    UNKNOWN,
    USAGE,
    Agent,
    main,
    rules,
)
from cli_pane import slow_service
from crash import window
from editor import check_kept_draft
from flow import ROOT, Connection, click, screen, wait, x
from history_search import transcript
from workspace import title

from tests.processes import program
from tests.test_acp import RPC
from tests.test_daemon import visible

BIN = HOME / ".local/bin"
CONTROL = HOME / f"gladterm-{os.getuid()}/control"
OLD, OTHER = (f"0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f0{n}" for n in (1, 2))

# Draws the prompt of Claude Code, keeps every byte it gets and reports its turns
# through the hooks of the launcher. The message decides what a turn does.
CLAUDE = r"""
import json, os, re, signal, subprocess, sys, time, tty, uuid

args = sys.argv[1:]
if "--settings" not in args:
    sys.exit("start me with the launcher")
with open(args[args.index("--settings") + 1]) as file:
    hooks = json.load(file)["hooks"]
resumed = args[args.index("--resume") + 1] if "--resume" in args else None
sid = resumed or str(uuid.uuid4())
here = os.path.join(os.environ["HOME"], "runs", str(os.getpid()))
os.makedirs(here)
start = os.path.join(here, "start")
with open(start, "w") as file:
    json.dump({"args": args, "cwd": os.getcwd(), "id": sid}, file)
os.rename(start, start + ".json")
claude = os.path.join(os.environ["HOME"], ".claude")
folder = re.sub("[^A-Za-z0-9]", "-", os.getcwd())
history = os.path.join(claude, "projects", folder, sid + ".jsonl")
os.makedirs(os.path.dirname(history), exist_ok=True)
# Claude Code lists what each of its processes shows.
with open("/proc/self/stat") as stat:
    started = stat.read().rsplit(")", 1)[1].split()[19]
listed = dict(pid=os.getpid(), procStart=started, sessionId=sid)
listed |= dict(cwd=os.getcwd(), status="idle")
os.makedirs(os.path.join(claude, "sessions"), exist_ok=True)
with open(os.path.join(claude, "sessions", f"{os.getpid()}.json"), "w") as file:
    json.dump(listed, file)


def hook(event, **fields):
    fields |= {"hook_event_name": event, "session_id": sid}
    command = hooks[event][0]["hooks"][0]["command"]
    subprocess.run(command, shell=True, input=json.dumps(fields), text=True, check=True)


def save(role, text):
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    row = {"type": role, "cwd": os.getcwd(), "sessionId": sid, "timestamp": stamp}
    row["message"] = {"role": role, "content": [{"type": "text", "text": text}]}
    with open(history, "a") as file:
        print(json.dumps(row), file=file)


def draw(mark="❯", draft=""):
    line = "─" * os.get_terminal_size(0).columns
    text = f"\x1b[?2004h\x1b[H\x1b[2J{line}\r\n\x1b[1m{mark}\x1b[0m\u00a0{draft}\r\n{line}"
    os.write(1, f"{text}\x1b[2;{3 + len(draft)}H".encode())


def say(text):
    hook("MessageDisplay", message_id=str(uuid.uuid4()), index=0, delta=text, final=True)
    save("assistant", text)


def switch():
    global sid, history
    sid = str(uuid.uuid4())
    history = os.path.join(os.path.dirname(history), sid + ".jsonl")
    with open(os.path.join(claude, "sessions", f"{os.getpid()}.json"), "w") as file:
        json.dump(listed | {"sessionId": sid}, file)
    hook("SessionStart", source="resume")


tty.setraw(0)
hook("SessionStart", source="resume" if resumed else "startup")
draw()
draft, buffer = "", b""
signal.signal(signal.SIGWINCH, lambda *_: draw(draft=draft))
with open(os.path.join(here, "received"), "wb", buffering=0) as received:
    while data := os.read(0, 4096):
        received.write(data)
        buffer += data
        if data == b"\x1b":
            hook("Interrupt")
            draw()
            buffer = b""
        elif data.isalpha():
            draft += data.decode()
            draw(draft=draft)
            buffer = b""
        elif data == b"\x12":
            # The list of /resume. The choice takes a moment.
            draw("?")
            buffer = b""
            time.sleep(2)
            switch()
            draw()
        elif data == b"\x15":
            draft, buffer = "", b""
            draw()
        elif found := re.fullmatch(rb"\x1b\[200~(.*)\x1b\[201~\r", buffer, re.S):
            text, buffer = found[1].decode(), b""
            if text == "silent":
                continue
            if text == "late":
                time.sleep(6)
            hook("UserPromptSubmit")
            save("user", text)
            if text == "ask":
                hook("PermissionRequest", tool_name="Bash")
                draw("?")
            elif text != "long":
                time.sleep(0.5)
                say(f"You said: {text}")
                hook("Stop")
                if text == "leave":
                    switch()
                if text == "move":
                    # Like the worktree tool. The launcher stays in the project.
                    os.chdir(os.path.join(os.environ["HOME"], "worktree"))
                if text == "twice":
                    # The user sends the next message right after this turn.
                    time.sleep(0.15)
                    hook("UserPromptSubmit")
                    save("user", "more")
                    time.sleep(0.5)
                    say("Another answer")
                    hook("Stop")
                draw()
"""

# Works on its first message until somebody stops it.
WORKER = """
from pathlib import Path

send(id=read()["id"], result={"sessionId": "active"})
turn = read()
assert read()["method"] == "session/cancel"
(Path.home() / "stopped").touch()
send(id=turn["id"], result={"stopReason": "cancelled"})
read()
"""


def install():
    BIN.mkdir(parents=True, exist_ok=True)
    # The foreground check uses the name of the executable, not of the script.
    real = HOME / "real"
    real.mkdir()
    python = shutil.copy(Path("/usr/bin/python3").resolve(), real / "claude")
    script = real / "agent.py"
    script.write_text(CLAUDE)
    start = BIN / "claude"
    start.write_text(f'#!/bin/sh\nexec "{python}" -I "{script}" "$@"\n')
    start.chmod(0o755)
    worker = BIN / "kimi"
    worker.write_text("#!/usr/bin/python3 -u\n" + RPC + WORKER)
    worker.chmod(0o755)
    (BIN / "opencode").symlink_to(worker)


def save_old(project):
    def row(role, minute, text):
        return {
            "type": role,
            "cwd": str(project),
            "sessionId": OLD,
            "timestamp": f"2026-01-03T11:{minute:02}:00Z",
            "message": {"role": role, "content": [{"type": "text", "text": text}]},
        }

    transcript(
        HOME / f".claude/projects/demo/{OLD}.jsonl",
        row("user", 1, "Which color is the sea?"),
        row("assistant", 2, "Usually blue."),
        row("user", 3, "And at night?"),
        row("assistant", 4, "Almost black."),
    )


def saved(cli, project):
    found = cli.json("agent", "conversations", "--directory", project)
    assert [c["conversation"] for c in found["conversations"]] == [OLD], found
    assert found["conversations"][0]["agent"] == "claude"
    assert not found["more"]
    none = cli.json("agent", "conversations", "--agent", "codex")
    assert none["conversations"] == []

    chat = cli.json("agent", "show", OLD)
    assert (chat["total"], len(chat["messages"]), chat["next"]) == (4, 4, None)
    assert chat["messages"][0] == {
        "number": 1,
        "speaker": "user",
        "time": "2026-01-03T11:01:00Z",
        "text": "Which color is the sea?",
    }
    assert cli.text("agent", "show", OLD, "--message", 2).strip() == "Usually blue."
    part = cli.json("agent", "show", OLD, "--from", 2, "--to", 3)["messages"]
    assert [m["number"] for m in part] == [2, 3]
    part = cli.json("agent", "show", OLD, "--find", "night")["messages"]
    assert [m["number"] for m in part] == [3]
    cli.fails(MISSING, "agent", "show", OTHER)
    cli.fails(USAGE, "agent", "show", OLD, "--message", 1, "--last", 1)


class Running:
    """One running stand-in, found by the program of its session."""

    def __init__(self, cli, started):
        self.cli = cli
        self.session = started["session"]
        self.pane = started["pane"]
        self.dir = wait("start of the agent", self.find)
        self.args = json.loads((self.dir / "start.json").read_text())

    def find(self):
        if self.session is None:  # A tab can come back before its agent starts.
            panes = self.cli.json("pane", "list")["panes"]
            self.session = next(p["session"] for p in panes if p["pane"] == self.pane)
        sessions = self.cli.api.call("list")["sessions"]
        pids = (s["pid"] for s in sessions if s["id"] == self.session and not s["exit"])
        pid = next(pids, None)
        run = HOME / f"runs/{pid and program(pid)}"
        return run if (run / "start.json").exists() else None

    def received(self):
        return (self.dir / "received").read_bytes()

    def screen(self):
        return visible(self.cli.api.call("poll", id=self.session, after=0, wait=0))

    def key(self, data):
        """Type like another client. It gives up control at once."""
        with closing(Connection(str(CONTROL))) as other:

            def claim():
                # The service can still be closing the connection from before.
                try:
                    return other.call("claim", id=self.session)
                except ValueError as error:
                    assert "already controlled" in str(error), error
                    return None

            wait("control of the agent", claim)
            other.call("input", id=self.session, data=list(data.encode()))

    def on(self, *args):
        return "agent", args[0], "--session", self.session, *args[1:]


RUNNING = []


def start(cli, *args):
    agent = Running(cli, cli.json("agent", *args))
    RUNNING.append(agent)
    return agent


def entry(cli, session):
    agents = cli.json("agent", "list")["agents"]
    return next((a for a in agents if a["session"] == session), None)


def paste(text):
    return f"\x1b[200~{text}\x1b[201~\r".encode()


def talk(cli, project):
    active = cli.active()
    for args in (("message", "hello"), ("read",), ("interrupt",), ("wait",)):
        unknown = cli.fails(MISSING, "agent", args[0], "--session", 99, *args[1:])
        assert "terminal list" in unknown, unknown
    cli.fails(MISSING, "agent", "start", "no-such-agent")
    cli.fails(MISSING, "agent", "start", "claude", "--cwd", HOME / "missing")
    cli.fails(USAGE, "agent", "start", "claude", "--detached", "--focus")
    assert cli.json("agent", "list")["agents"] == []

    agent = start(
        cli, "start", "claude", "--cwd", project, "--model", "opus", "--message", "one"
    )
    assert agent.args["cwd"] == str(project)
    assert agent.args["args"][-2:] == ["--model", "opus"]
    assert cli.active() == active, "the focus moved"
    assert agent.received() == paste("one")
    cli.text(*agent.on("wait", "--timeout", 20))
    assert cli.text(*agent.on("read")).strip() == "You said: one"

    row = entry(cli, agent.session)
    assert row["conversation"] == agent.args["id"], row
    assert (row["agent"], row["pane"]) == ("claude", agent.pane)
    assert (row["state"], row["source"], row["certain"]) == ("ready", "events", True)
    assert row["directory"] == str(project)

    sent = cli.json(*agent.on("message", "two\nlines", "--wait", "--timeout", 20))
    assert (sent["delivery"], sent["reply"]) == ("confirmed", "You said: two\nlines")
    assert agent.received() == paste("one") + paste("two\nlines")
    chat = cli.json(*agent.on("read", "--all"))
    assert [m["speaker"] for m in chat["messages"]] == ["user", "assistant"] * 2
    assert chat["messages"][2]["text"] == "two\nlines"
    last = cli.json(*agent.on("read", "--last", 1))["messages"]
    assert [m["number"] for m in last] == [4]

    assert cli.active() == active, "the focus moved"


def send_button():
    image = screen()
    # Above the status bar. The border of the active pane has the same color.
    for y in range(image.height - 30, 400, -1):
        row = [n for n in range(image.width) if image.getpixel((n, y)) in SEND_COLORS]
        if len(row) > 40:
            return row[len(row) // 2], y - 10
    return None


def views(cli, project):
    """Chat and the original program change places. A draft waits for the user."""
    active = cli.active()
    assert cli.text("agent", "view").strip() == "terminal"
    cli.fails(MISSING, "agent", "view", "chat", "--session", 1)
    cli.fails(MISSING, "agent", "draft", "x", "--session", 1)
    cli.fails(MISSING, "agent", "view", "--session", 99)

    def view(agent, *args):
        shown = cli.json(*agent.on("view", *args))
        assert (shown["pane"], shown["pending"]) == (agent.pane, False), shown
        return shown["view"]

    hidden = start(cli, "start", "claude", "--cwd", project)
    split = start(cli, "start", "claude", "--cwd", project, "--split", "right")
    # A tab names its only terminal, even with a tool selected.
    tool = cli.json(
        "pane", "split", "down", "--tool", "files", "--pane", hidden.pane, "--focus"
    )
    assert cli.active() == tool["pane"]
    assert cli.json("agent", "view", "--tab", tool["tab"])["pane"] == hidden.pane
    cli.text("pane", "focus", "--pane", split.pane)
    cli.text("pane", "close", "--pane", tool["pane"])
    tab = cli.json("window", "get")["tab"]
    wait("ready to receive", (split.dir / "received").exists)
    error = cli.fails(USAGE, "agent", "message", "wrong", "--tab", tab)
    assert "--pane" in error and split.received() == b""
    cli.text("pane", "focus", "--pane", active)
    for agent in (hidden, split):
        wait("agent reads its input", (agent.dir / "received").exists)
        assert view(agent, "terminal") == view(agent) == "terminal"
        assert "agent view chat" in cli.fails(FAILED, *agent.on("draft", "x"))
        assert view(agent, "chat") == view(agent) == "chat"
        assert not cli.json(*agent.on("draft", "first"))["replaced"]
        assert "--replace" in cli.fails(DENIED, *agent.on("draft", "x"))
        assert "draft" in cli.fails(DENIED, *agent.on("message", "x"))
        assert cli.json(*agent.on("draft", "two\nlines", "--replace"))["replaced"]
        assert view(agent, "terminal") == "terminal"
        assert view(agent, "chat") == "chat"
        assert "--replace" in cli.fails(DENIED, *agent.on("draft", "x"))
        assert agent.received() == b"", "a command wrote to the agent"
        assert cli.active() == active, "the focus moved"

    # The user types in the Editor beside the selected agent.
    cli.text("pane", "focus", "--pane", split.pane)
    assert "--focus" in cli.fails(USAGE, *split.on("view", "terminal"))
    cli.json("editor", "show", "--focus")
    for name in ("terminal", "chat"):
        assert view(split, name) == name
        x("type", "a")
    typed = lambda: cli.json("editor", "show", "--untitled")["column"] == 3
    wait("keyboard in the Editor", typed)
    cli.json("editor", "save-as", project / "typed.txt")
    assert (project / "typed.txt").read_text() == "aa"

    # Only the user sends the draft.
    for agent in (split, hidden):
        assert view(agent, "chat", "--focus") == "chat"
        assert cli.active() == agent.pane
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("two\nlines")
        # The user is about to press Enter.
        cli.fails(DENIED, *agent.on("draft", "other", "--replace"))
        check_kept_draft("two\nlines")
        assert agent.received() == b""
        x("key", "Right", "Return")
        wait("sent draft", lambda a=agent: a.received() == paste("two\nlines"))
        cli.text(*agent.on("wait", "--timeout", 20))
        # Tab must not complete a prefix of the message just sent.
        x("key", "t", "w", "o", "Tab")
        check_kept_draft("two")
        x("key", "BackSpace")
        # Not even an empty message takes a draft while Enter would send it.
        sent = agent.received()
        x("sleep", 0.5)
        assert "keyboard" in cli.fails(DENIED, *agent.on("draft", "unseen"))
        x("key", "Return", "sleep", 1)
        assert agent.received() == sent, "Enter sent a draft that nobody has seen"
        # A draft that nobody has read never gets the keyboard.
        x("key", "ctrl+shift+e")
        sleep(0.5)
        cli.json(*agent.on("draft", "word " * 2000))
        assert cli.json(*agent.on("draft", "x", "--replace"))["replaced"]
        sleep(0.5)
        x("key", "Return")
        sleep(1)
        assert agent.received() == sent, "Enter sent the new draft"
        # Send was pressed for the text before.
        left, top = wait("Send button", send_button)
        click(left, 250)
        x("mousemove", left, top, "mousedown", 1, "sleep", 0.3)
        cli.json(*agent.on("draft", "other", "--replace"))
        sleep(0.5)
        x("mouseup", 1)
        sleep(1)
        assert agent.received() == sent, "Send sent a draft that nobody has seen"
        click(left, top)
        wait("sent", lambda a=agent, s=sent: a.received() == s + paste("other"))
        cli.text(*agent.on("wait", "--timeout", 20))
        cli.text("pane", "close", "--end", "--force", "--discard", "--pane", agent.pane)
    cli.text("pane", "focus", "--pane", active)


def disabled(cli, project):
    """Without Chat mode each agent stays in its terminal, and its draft waits."""
    active = cli.active()
    agent = start(cli, "start", "claude", "--cwd", project)
    wait("agent reads its input", (agent.dir / "received").exists)

    def view(*args):
        return cli.json(*agent.on("view", *args))["view"]

    assert view("chat") == "chat"
    cli.json(*agent.on("draft", "keep this"))
    cli.text("pane", "focus", "--pane", agent.pane)
    cli.text("settings", "set", "chat_disabled=true")
    wait("back in the terminal", lambda: view() == "terminal")
    assert "chat_disabled" in cli.fails(DENIED, *agent.on("view", "chat"))
    x("key", "F6", "sleep", 1)
    screen().save(ROOT / "native-ui/target/chat-disabled.png")
    assert view() == "terminal"
    assert agent.received() == b"", "F6 reached the agent"
    before = len(cli.json("tab", "list")["tabs"])
    refused = cli.result("cli", "chat", "claude")
    assert refused.returncode and "chat_disabled" in refused.stderr, refused
    assert len(cli.json("tab", "list")["tabs"]) == before
    # This one has no terminal that could show it instead.
    opened = cli.result("cli", "chat", "opencode")
    assert opened.returncode == 0, opened
    pane = opened.stdout.strip()
    assert cli.json("agent", "view", "--pane", pane)["view"] == "chat"
    cli.text("pane", "close", "--end", "--force", "--discard", "--pane", pane)
    # Messages still go to the agent.
    second = start(cli, "start", "claude", "--cwd", project, "--focus")
    cli.text(*second.on("message", "one"))
    cli.text(*second.on("wait", "--timeout", 20))
    assert second.received() == paste("one")
    assert "chat_disabled" in cli.fails(DENIED, *second.on("draft", "x"))
    x("sleep", 1)
    assert cli.text(*second.on("view")).strip() == "terminal"
    cli.text("settings", "set", "chat_disabled=false")
    cli.text("pane", "focus", "--pane", agent.pane)
    x("key", "F6")
    wait("F6 opens Chat again", lambda: view() == "chat")
    x("key", "ctrl+r", "ctrl+s")
    check_kept_draft("keep this")
    for pane in (agent.pane, second.pane):
        cli.text("pane", "close", "--end", "--force", "--discard", "--pane", pane)
    cli.text("pane", "focus", "--pane", active)


def copy(cli):
    """A copied tab starts the same agent with a conversation of its own."""
    first = RUNNING[0]
    place = cli.json("tab", "duplicate", "--pane", first.pane)
    agent = Running(cli, place)
    RUNNING.append(agent)
    assert agent.session != first.session and agent.args["id"] != first.args["id"]
    assert agent.args["cwd"] == first.args["cwd"]
    assert "--resume" not in agent.args["args"]
    assert "opus" not in agent.args["args"]
    wait("agent reads its input", (agent.dir / "received").exists)
    assert agent.received() == b""
    cli.text("tab", "close", "--end", "--pane", agent.pane)


def reopen(cli, project):
    """A closed tab continues what its agent showed last, or nothing."""

    def quit_agent(agent):
        def ended():
            sessions = cli.api.call("list")["sessions"]
            return any(s["id"] == agent.session and s["exit"] for s in sessions)

        os.kill(int(agent.dir.name), signal.SIGTERM)
        wait("agent ended", ended)

    # The window has not saved the conversation yet when the tab closes.
    agent = start(cli, "start", "claude", "--cwd", project, "--message", "first")
    cli.text(*agent.on("wait", "--timeout", 20))
    cli.text("tab", "close", "--end", "--pane", agent.pane)
    cli.text("tab", "reopen", "--focus")
    again = Running(cli, {"session": None, "pane": cli.active()})
    RUNNING.append(again)
    assert again.args["args"][-2:] == ["--resume", agent.args["id"]]

    # A pane that still waits to continue obeys the setting of today, too.
    cli.text("tab", "close", "--end", "--pane", again.pane)
    before = len(list(HOME.glob("runs/*")))
    waiting = cli.json("tab", "reopen")["pane"]
    cli.text("settings", "set", "resume_agents=false")
    # Showing it does not start it either.
    cli.text("pane", "focus", "--pane", waiting)
    x("sleep", 2)
    assert len(list(HOME.glob("runs/*"))) == before, "an agent started"
    assert cli.active() == waiting
    cli.text("tab", "close", "--pane", waiting)
    shell = cli.json("tab", "reopen", "--focus")
    assert shell["session"], shell
    x("sleep", 2)
    assert len(list(HOME.glob("runs/*"))) == before, "an agent came back"
    cli.text("settings", "set", "resume_agents=true")
    cli.text("tab", "close", "--end", "--pane", shell["pane"])
    again = start(cli, "resume", agent.args["id"], "--focus")

    # Saving a layout looks for conversations, so the window knows this one.
    cli.text("layout", "save", "agents")
    quit_agent(again)
    cli.text("tab", "close", "--pane", again.pane, "--keep")
    before = len(list(HOME.glob("runs/*")))
    count = len(cli.json("tab", "list")["tabs"])
    cli.text("tab", "reopen", "--focus")
    wait("tab without the agent", lambda: len(cli.json("tab", "list")["tabs"]) > count)
    x("sleep", 2)
    assert len(list(HOME.glob("runs/*"))) == before, "a finished agent came back"
    cli.text("tab", "close", "--keep", "--pane", cli.active())

    # Attached again and finished there, the older entry must not continue it.
    agent = start(cli, "start", "claude", "--cwd", project, "--message", "second")
    cli.text(*agent.on("wait", "--timeout", 20))
    cli.text("layout", "save", "agents-again")
    cli.text("tab", "close", "--keep", "--pane", agent.pane)
    place = cli.json("tab", "new", "--attach", agent.session)
    cli.text("pane", "split", "right", "--pane", place["pane"])
    cli.text("pane", "close", "--end", "--force", "--pane", place["pane"])
    before = len(list(HOME.glob("runs/*")))
    cli.result("tab", "reopen", "--focus")
    x("sleep", 2)
    assert len(list(HOME.glob("runs/*"))) == before, "an old entry came back"

    # Without its conversation a tab opens a shell where the agent was last.
    tree = HOME / "worktree"
    tree.mkdir()
    cli.text("settings", "set", "resume_agents=false")
    agent = start(cli, "start", "claude", "--cwd", project, "--message", "move")
    cli.text(*agent.on("wait", "--timeout", 20))
    cli.text("tab", "close", "--end", "--pane", agent.pane)
    shell = cli.json("tab", "reopen", "--focus")
    rows = cli.api.call("list", folders=True)["sessions"]
    [folder] = (r["current_directory"] for r in rows if r["id"] == shell["session"])
    assert folder == str(tree), folder
    cli.text("tab", "close", "--end", "--pane", shell["pane"])
    cli.text("settings", "set", "resume_agents=true")


def close_while_starting(cli, project):
    """A window that closes ends the agent that it was still starting."""

    def ids():
        return [s["id"] for s in cli.api.call("list")["sessions"]]

    other = "--window", cli.json("window", "new", "--window", cli.window)["window"]
    agent = start(
        cli, "start", "claude", "--cwd", project, "--message", "third", *other
    )
    cli.text(*agent.on("wait", "--timeout", 20))
    cli.text("tab", "close", "--end", "--pane", agent.pane, *other)
    before = ids()
    with slow_service() as relay:
        relay.hold = "spawn"
        cli.text("tab", "reopen", "--focus", *other)
        assert relay.asked.wait(10), "the agent did not start"
        cli.text("window", "close", "--keep", *other)
        relay.go.set()
        sleep(1)
        wait("agent ended with its window", lambda: ids() == before)
    # The service did start it.
    new = cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    assert new > max(before) + 1 and new > agent.session + 1, (new, before)


def reopen_denied(cli, project):
    """The permission counts what the agent showed last, although the request came
    before anybody knew that."""
    rules(input="deny")
    caller = Agent(cli.api)
    agent = start(cli, "start", "claude", "--cwd", project, "--message", "fourth")
    cli.text(*agent.on("wait", "--timeout", 20))
    args = agent.args["args"]
    note = Path(args[args.index("--settings") + 1]).parent / "conversation.json"
    shown = note.read_text()
    note.unlink()
    os.mkfifo(note)
    before = len(list(HOME.glob("runs/*")))
    cli.text("tab", "close", "--keep", "--pane", agent.pane)

    def reader():
        try:
            return os.open(note, os.O_WRONLY | os.O_NONBLOCK)
        except OSError:
            return None  # Nobody reads yet.

    writer = wait("a reader of the note", reader)
    request = caller.start("tab", "reopen", "--window", cli.window)
    os.kill(int(agent.dir.name), signal.SIGTERM)
    sleep(0.7)
    os.write(writer, shown.encode())
    os.close(writer)
    code, _, error = caller.finish(request)
    assert code == DENIED, (code, error)
    sleep(1)
    assert len(list(HOME.glob("runs/*"))) == before, "a refused agent started"


def refuse(cli):
    """A refused message types nothing."""
    # No window controls this one, so the test can type into it.
    agent = start(cli, "start", "claude", "--detached", "--message", "quiet")
    assert agent.pane is None
    assert entry(cli, agent.session)["pane"] is None
    cli.text(*agent.on("wait", "--timeout", 20))
    cli.fails(DENIED, "agent", "message", "--session", 1, "hello")

    before = agent.received()
    cli.fails(DENIED, *agent.on("interrupt"))
    agent.key("draft")
    wait("draft on the screen", lambda: "draft" in agent.screen())
    assert "draft" in cli.fails(DENIED, *agent.on("message", "hello"))
    agent.key("\x15")
    wait("empty prompt", lambda: "draft" not in agent.screen())
    before += b"draft\x15"
    assert agent.received() == before

    # A message for one conversation must not reach the next one, although its
    # prompt is just as empty. A new message can.
    agent.key("\x12")
    wait("list of conversations", lambda: "?" in agent.screen())
    refused = cli.fails(DENIED, *agent.on("message", "hello"))
    assert "Conversation changed" in refused, refused
    before += b"\x12"
    assert agent.received() == before
    sent = cli.json(*agent.on("message", "again", "--wait", "--timeout", 20))
    assert sent["reply"] == "You said: again", sent
    # The answer to the next message is not the one to this.
    sent = cli.json(*agent.on("message", "twice", "--wait", "--timeout", 20))
    assert sent["reply"] == "You said: twice", sent
    cli.text(*agent.on("wait", "--timeout", 20))
    # The turn ends together with its conversation, so its reply is gone.
    left = cli.fails(UNKNOWN, *agent.on("message", "leave", "--wait", "--timeout", 20))
    assert "another conversation" in left, left
    before += paste("again") + paste("twice") + paste("leave")
    assert agent.received() == before

    # The end of the time limit does not take back the message.
    cli.fails(TIMEOUT, *agent.on("message", "long", "--wait", "--timeout", 1))
    before += paste("long")
    assert agent.received() == before
    assert entry(cli, agent.session)["state"] == "working"
    cli.fails(TIMEOUT, *agent.on("wait", "--timeout", 1))
    cli.fails(DENIED, *agent.on("message", "hello", "--wait"))
    # After /resume the program can show a background session, whose turn this
    # is not. A broken file says nothing, and must not stay in the way.
    listed = HOME / f".claude/sessions/{agent.dir.name}.json"
    whole = listed.read_text()
    listed.write_text(json.dumps(json.loads(whole) | {"parkedJobId": "0a1b2c3d"}))
    for args in (("interrupt",), ("message", "hello")):
        refused = cli.fails(DENIED, *agent.on(*args))
        assert "Conversation changed" in refused, refused
    assert agent.received() == before
    listed.write_text(whole[:-1])
    state = cli.json(*agent.on("interrupt"))
    before += b"\x1b"
    assert state["state"] == "interrupted", state
    assert agent.received() == before

    # This message is sent as well.
    cli.fails(DENIED, *agent.on("message", "ask", "--wait", "--timeout", 20))
    listed.write_text(whole)
    before += paste("ask")
    state = cli.json(*agent.on("wait", "--until", "approval", "--timeout", 20))
    assert state["state"] == "approval"
    assert "approval" in cli.fails(DENIED, *agent.on("message", "yes"))
    assert "approval" in cli.fails(DENIED, *agent.on("interrupt"))
    assert agent.received() == before, "an approval was answered"

    # Nothing reports the end of a turn whose program was killed.
    agent = start(cli, "start", "claude", "--detached", "--message", "quiet")
    cli.text(*agent.on("wait", "--timeout", 20))
    Timer(3, os.kill, (int(agent.dir.name), signal.SIGKILL)).start()
    ended = cli.fails(MISSING, *agent.on("message", "long", "--wait", "--timeout", 20))
    assert "the agent ended" in ended, ended


def older_text(cli, project):
    """The older command for text has the same guard, also for the user."""
    agent = start(cli, "start", "claude", "--cwd", project, "--focus")
    cli.text(*agent.on("view", "terminal", "--focus"))
    cli.text("pane", "focus", "--pane", agent.pane)
    send = "cli", "--window", cli.window, "send-text", "--pane-id", agent.pane, "1"
    cli.text(*agent.on("message", "ask"))
    cli.text(*agent.on("wait", "--until", "approval", "--timeout", 20))
    before, shown = agent.received(), agent.screen()
    refused = cli.result(*send)
    assert refused.returncode == FAILED, refused
    assert "waits for the user's approval" in refused.stderr, refused
    sleep(1)
    assert (agent.received(), agent.screen()) == (before, shown)

    # The user ends the dialog. The same command works again.
    x("key", "Escape")
    wait("no approval", lambda: entry(cli, agent.session)["state"] == "interrupted")
    cli.text(*send)
    typed = before + b"\x1b" + paste("1").removesuffix(b"\r")
    wait("text in the agent", lambda: agent.received() == typed)


def watch(cli):
    """A window that only watches an agent cannot stop it."""
    session = cli.json("agent", "start", "kimi", "--detached")["session"]
    cli.text("agent", "message", "--session", session, "work")
    stop = "agent", "interrupt", "--session", session
    with window(cli=[APP, "attach", "--watch", str(session)]) as wid:
        title(wid, f"Watching {session}")
        refused = cli.fails(DENIED, *stop, "--window", x("getwindowpid", wid))
        assert "only watches" in refused, refused
    # No window manager gives the keyboard back.
    x("windowfocus", "--sync", cli.wid)
    assert not (HOME / "stopped").exists(), "the turn was stopped"
    state = cli.json(*stop)
    assert state["state"] == "interrupted", state
    assert (HOME / "stopped").exists()


def resume(cli, project):
    active = cli.active()
    cli.fails(MISSING, "agent", "resume", OTHER)
    # An agent in the same folder that is not in the list could show anything.
    before = len(list(HOME.glob("runs/*")))
    listed = HOME / f".claude/sessions/{RUNNING[0].dir.name}.json"
    kept = listed.rename(HOME / "kept.json")
    assert "--closed-elsewhere" in cli.fails(UNKNOWN, "agent", "resume", OLD)
    kept.rename(listed)
    assert len(list(HOME.glob("runs/*"))) == before
    agent = start(cli, "resume", OLD)
    assert agent.args["args"][-2:] == ["--resume", OLD]
    assert agent.args["cwd"] == str(project)
    assert cli.active() == active, "the focus moved"
    # Another pane has it open now.
    before = len(list(HOME.glob("runs/*")))
    cli.fails(DENIED, "agent", "resume", OLD)
    cli.fails(DENIED, "agent", "resume", OLD, "--closed-elsewhere")
    assert len(list(HOME.glob("runs/*"))) == before
    # After a switch only old arguments still name it.
    left = cli.fails(UNKNOWN, *agent.on("message", "leave", "--wait", "--timeout", 20))
    assert "another conversation" in left, left
    cli.text(*agent.on("message", "here", "--wait", "--timeout", 20))
    # Saving a layout looks for conversations, so the window knows this one.
    cli.text("layout", "save", "switched")
    again = start(cli, "resume", OLD)
    assert again.args["args"][-2:] == ["--resume", OLD]

    front = start(cli, "start", "claude", "--split", "right", "--focus")
    assert cli.active() == front.pane


def exercise(cli):
    """Test each command, a wrong target, refusals and the focus."""
    project = HOME / "project"
    project.mkdir()
    save_old(project)
    names = [a["name"] for a in cli.json("agent", "installed")["agents"]]
    assert "claude" in names, names
    saved(cli, project)
    talk(cli, project)
    refuse(cli)
    watch(cli)
    views(cli, project)
    disabled(cli, project)
    resume(cli, project)
    copy(cli)
    reopen(cli, project)
    close_while_starting(cli, project)
    reopen_denied(cli, project)
    older_text(cli, project)


if __name__ == "__main__":
    # Never reach an agent that is installed on this computer.
    os.environ["PATH"] = f"{BIN}:{os.environ['PATH']}"
    install()
    main(exercise)
