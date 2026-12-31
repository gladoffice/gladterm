"""Many turns with the real Claude Code or Codex, a transcript that arrives in
pieces and an approval that waits while the window restarts.

native-ui/tests/run.sh native-ui/tests/long_agents.py claude PROGRAM [TURNS] [--direct]
"""

import json
import os
import re
import signal
import sys
from time import monotonic, sleep
from uuid import uuid4

import classic
from accessibility import Atspi, accessibility_bus
from automation import APP, HOME
from cli import Cli
from codex_chat import copy_last
from crash import window
from editor import clipboard, keys
from flow import (
    CHAT_X,
    ROOT,
    capture,
    chat_active,
    chat_in_rows,
    click,
    count,
    drag,
    keep_sessions,
    screen,
    terminal_active,
    terminal_selected,
    wait,
    x,
)
from history_search import copied_result
from managed_shell import local_agent
from plugin_packages import busy, press, texts
from restart import RESTARTED, next_window
from workspace import send, title

from bench.daemon import memory
from tests.test_daemon import visible

NAME, PROGRAM, *REST = sys.argv[1:] or [None, None]
# Without the launcher of GladTerm, so Chat reads the transcript of Claude Code.
DIRECT = "--direct" in REST
# Every third one runs a command with a long output, also the last one.
TURNS = next((int(n) for n in REST if n.isdigit()), 30) // 3 * 3
# Claude Code cuts an output of more than 30,000 characters.
LINES = 1200
WRITE = "Write the file now"
STREAM = "Tell it slowly"


def slowly():
    """A reply of 300 parts that takes three seconds."""
    for part in range(300):
        sleep(0.01)
        yield "\n\n" * bool(part) + f"Part {part} " if part % 30 == 0 else "字"


def script(messages):
    """The text and the call with which the model continues the conversation."""
    # A note of Claude Code can follow the message of the user.
    last = str(messages[-2:])
    call = {"id": f"call_{len(messages)}"}
    if DIRECT:
        # GladTerm only sees the work of this one if it takes a moment.
        sleep(0.7)
    if "tool_result" in last or "function_call_output" in last:
        # Only the whole output has this line.
        counted = re.search(rf"Output (\d+) line {LINES}\b", last)
        return f"Counted in turn {counted[1]}." if counted else "No output.", None
    if WRITE in last:
        if NAME == "claude":
            args = {"file_path": str(HOME / "demo/new.txt"), "content": "new"}
            return "", call | {"name": "Write", "input": args}
        return "", call | {
            "cmd": "echo new >> new.txt",
            "sandbox_permissions": "require_escalated",
            "justification": "Write the file?",
        }
    if STREAM in last:
        return slowly(), None
    turn = re.search(r"Turn (\d+)", last)
    if not turn:
        return "Nothing to do.", None
    number = int(turn[1])
    if number % 3 == 0:
        command = f"seq -f 'Output {number} line %g' 1 {LINES}"
        if NAME == "claude":
            args = {"command": command, "description": f"Count {number}"}
            return "", call | {"name": "Bash", "input": args}
        return "", call | {"cmd": command}
    lines = "\n".join(f"{n}. Line {n} of reply {number}" for n in range(1, 25))
    code = f"```rust\nfn reply_{number}() {{}}\n```"
    return f"## Reply {number}\n\n{lines}\n\n{code}", None


def exercise(api, wid, project, fixture):
    cli = Cli(api, wid)

    def used(label):
        sleep(2)
        now = memory(cli.window)
        idle = busy(cli.window)
        print(f"{label}: PSS {now['Pss'] // 1024} MiB, idle {idle:.1f} %", flush=True)

    wait("shell", terminal_active)
    send(f"command {NAME}" if DIRECT else NAME)
    arrow = "❯" if NAME == "claude" else "›"
    wait(
        "the program",
        lambda: arrow in visible(api.call("poll", id=1, after=0, wait=0)),
        timeout=45,
    )
    sleep(2)
    click(CHAT_X, 26)
    x("mousemove", 500, 300)
    wait("Chat", lambda: chat_active() and fixture.ready(), timeout=60)
    used("empty")
    began = monotonic()
    for turn in range(1, TURNS + 1):
        text = f"Turn {turn} of a long conversation"
        reply = cli.json("agent", "message", text, "--wait", "--session", 1)
        assert reply["state"] in ("ready", "completed"), (turn, reply)
        said = f"Counted in turn {turn}." if turn % 3 == 0 else script([text])[0]
        assert reply["reply"] == said, (turn, reply)
    LAST = said
    print(f"{TURNS} turns in {monotonic() - began:.0f} s")
    print("Logs:", sum(p.stat().st_size for p in HOME.rglob("*.jsonl")) >> 10, "KiB")
    used("after all turns")
    wait("the last reply", lambda: texts(LAST))
    wait("its copy", lambda: copy_last(bottom=674) == LAST)

    # Earlier turns load on the way up. Chat shows 2,000 lines and then offers
    # the search for the rest.
    click(700, 200)
    began, homes = monotonic(), 0
    top = r"Turn 1 of a long conversation|Find earlier messages"
    while not (first := texts(top)):
        keys("Home")
        homes += 1
        sleep(0.3)
        assert homes < 30, "The start did not appear"
    print(f"{first[0]!r} after {homes} times Home and {monotonic() - began:.0f} s")
    assert TURNS < 100 or first == ["Find earlier messages"]
    capture(f"long-{NAME}-first")
    drag(40, 300, 500, 420)
    keys("ctrl+c")
    wait("copied lines", lambda: "of reply" in clipboard())
    used("at the start")
    click(700, 200)
    keys("End")
    wait("the last reply again", lambda: texts(LAST))
    wait("its copy", lambda: copy_last(bottom=674) == LAST)
    used("back at the end")

    # Search in the whole conversation.
    began = monotonic()
    x("key", "ctrl+shift+f")
    title(wid, "AI conversations")
    x("type", "fn reply_2()")
    copied_result("fn reply_2() {}")
    print(f"Found after {monotonic() - began:.1f} s")
    x("key", "Escape")
    title(wid, "Session 1")
    wait("ready", fixture.ready)

    # Parts of a reply appear while it grows, each of them once.
    x("type", STREAM)
    x("key", "Return")
    seen = wait("its start", lambda: texts(r"Part \d+ 字*"))
    print("While it streams:", len(seen), f"{busy(cli.window, 1):.0f} %")
    # A transcript has only whole messages.
    assert DIRECT or len(seen) < 10
    whole = "".join(slowly())
    wait("ready", fixture.ready)
    wait("its end", lambda: texts("Part 270 字{29}"))
    wait("the whole reply", lambda: copy_last(bottom=674) == whole)

    # The rest of a line comes later. Nothing of it shows before. A test beside
    # the window cuts the log of Codex, which only its launcher can write.
    if NAME == "claude":
        pattern = "gladterm-*/events-*/events.jsonl"
        if DIRECT:
            pattern = ".claude/projects/*/*.jsonl"
        (log,) = HOME.glob(pattern)
        rows = [json.loads(line) for line in log.read_text().splitlines()]
        kind = "type" if DIRECT else "event"
        row = next(r for r in reversed(rows) if r[kind] in ("assistant", "message"))
        said = "In pieces: 你好"
        if DIRECT:
            row |= {"parentUuid": row["uuid"], "uuid": str(uuid4())}
            content = [{"type": "text", "text": said}]
            row["message"] |= {"id": "msg_pieces", "content": content}
        else:
            row |= {
                "message_id": str(uuid4()),
                "index": 0,
                "final": True,
                "delta": said,
            }
        line = (json.dumps(row, ensure_ascii=False) + "\n").encode()
        cut = line.index("你".encode()) + 1
        for piece in (line[:5], line[5:cut], line[cut:-1]):
            with log.open("ab") as file:
                file.write(piece)
            sleep(1)
            assert not texts("In pieces.*")
        with log.open("ab") as file:
            file.write(line[-1:])
        wait("the whole line", lambda: texts(said))
        assert len(texts("In pieces.*")) == 1

    # An approval waits while the window restarts.
    file = project / "new.txt"
    x("type", WRITE)
    x("key", "Return")

    def state():
        return api.call("overview")["sessions"][0].get("state")

    def form():
        return count(classic.PERMISSION, (20, 120, 920, 700)) > 10000

    wait("the form", lambda: state() == "approval" and form())
    capture(f"long-{NAME}-approval")
    began = monotonic()
    assert cli.json("restart", "window", "--window", cli.window) == RESTARTED
    next_window(cli)
    try:
        if DIRECT:
            # Only an agent that GladTerm started returns in Chat by itself.
            wait("its own dialog", terminal_active)
            assert state() == "approval" and not file.exists()
            sleep(2)
            wait("Chat offered for it", terminal_selected)
            click(CHAT_X, 26)
            wait("Chat", chat_active)
        wait("the form again", form)
        print(f"The form is back after {monotonic() - began:.1f} s")
        capture(f"long-{NAME}-restarted")
        x("key", "Return")
        sleep(1)
        assert state() == "approval" and not file.exists()
        yes = wait("Yes", lambda: texts("Yes.*"))[0]
        press(yes, Atspi.Role.RADIO_BUTTON)
        assert not file.exists()
        press("Confirm", Atspi.Role.BUTTON)
        wait("the file", file.exists)
        wait("ready", lambda: state() != "approval" and fixture.ready())
        assert file.read_text().strip() == "new"
        wait("its reply", lambda: texts(r"No output\.") == ["No output."])
        used("after the restart")
    except Exception:
        screen().save(ROOT / "native-ui/target/failed-long_agents.png")
        raise
    finally:
        os.kill(cli.window, signal.SIGTERM)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    chat_in_rows()
    bus = accessibility_bus()
    try:
        with (
            local_agent(NAME, PROGRAM, approval=True, script=script) as (
                api,
                _,
                project,
                fixture,
            ),
            window(cli=[APP, "open", "--cd", project]) as wid,
        ):
            settings = HOME / ".claude/settings.json"
            if NAME == "claude":
                settings.write_text(
                    '{"permissions":{"ask":["Write"],"allow":["Bash"]}}'
                )
            exercise(api, wid, project, fixture)
    finally:
        bus.down()
