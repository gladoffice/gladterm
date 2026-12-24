"""Replay a long managed Claude hook log through GPUI with an isolated test PTY."""

import json
import os
import re
import shutil
import subprocess as sp
from contextlib import contextmanager
from pathlib import Path
from time import sleep

import classic
from automation import APP
from codex_chat import copy_last, ready
from crash import serve, window
from editor import check_draft, clipboard
from flow import (
    CLI,
    ROOT,
    capture,
    chat_active,
    click,
    count,
    keep_sessions,
    screen,
    wait,
    x,
)
from history_search import copied_result, said, transcript
from scrollbars import drag
from sessions import close_window
from workspace import title

# Capture all input, including stray approval keys. Echo typed letters so the
# next paste can target the displayed revision. Never interpret a command.
PTY = r"""
import os, signal, tty

def draw(*_):
    line = "─" * os.get_terminal_size(0).columns
    os.write(1, f"\x1b[?2004h\x1b[H\x1b[2J{line}\r\n\x1b[1m❯\x1b[0m\u00a0\r\n{line}\x1b[2;3H".encode())

tty.setraw(0)
signal.signal(signal.SIGWINCH, draw)
with open("received", "wb", buffering=0) as received:
    draw()
    while data := os.read(0, 4096):
        received.write(data)
        if data.isalpha():
            os.write(1, data)
"""


def tool_use(key, name, **fields):
    return {"type": "tool_use", "id": key, "name": name, "input": fields}


def tool_result(key, text, **fields):
    return dict(type="tool_result", tool_use_id=key, content=text, **fields)


def failure_mark():
    """The top of the red warning in front of a run of calls."""
    image = screen()
    for y in range(110, 720):
        for column in range(24, 90):
            red, green, blue = image.getpixel((column, y))[:3]
            if red > 170 and red - green > 50 and blue >= green:
                return y
    return None


@contextmanager
def chat_window():
    with window(cli=[*CLI, "attach", "1"]) as wid:
        try:
            wait("managed Chat on attach", chat_active)
            yield wid
        except Exception:
            screen().save("native-ui/target/failed-long-chat.png")
            raise


def exercise(api):
    home = Path.home()
    # The user searched the conversation in Chat last.
    memory = home / ".local/state/gladterm/search.json"
    memory.parent.mkdir(parents=True, exist_ok=True)
    memory.write_text('{"conversations": {"current": true}}')
    # The Linux foreground check uses the executable name, not argv[0].
    program = shutil.copy("/usr/bin/python3", home / "claude")
    session = api.call(
        "spawn",
        argv=[str(program), "-I", "-c", PTY],
        cwd=str(home),
        cols=100,
        rows=40,
        events="claude",
    )
    assert session["id"] == 1

    def original():
        return next(s for s in api.call("list")["sessions"] if s["id"] == session["id"])

    received = home / "received"
    log = next(home.glob("events-*/events.jsonl"))

    def hook(event, **fields):
        sp.run(
            [ROOT / "target/release/gladterm-claude", "--hook", log],
            input=json.dumps(
                dict(session_id="test", hook_event_name=event, **fields)
            ).encode(),
            check=True,
            timeout=5,
        )

    def message(key, text):
        hook("MessageDisplay", message_id=key, index=0, delta=text, final=True)

    hook("SessionStart")
    line = "context " * 15 + "record.\n"
    for i in range(63):
        hook("UserPromptSubmit")
        message(str(i), line * 256)
        hook("Stop")
    hook("UserPromptSubmit")
    # Force the old permission and its resolution into different read batches.
    message("filtered", "redacted source")
    hook("PermissionRequest", tool_name="Read")
    message("progress", line * 640)
    hook("PostToolUse", tool_name="Read")
    message("latest", "Answer 0")
    hook("Stop")
    assert log.stat().st_size > 2 * 1024 * 1024

    hooks = home / ".config/gladterm/chat-hooks"
    hooks.mkdir(parents=True)
    (hooks / "10-replay.lua").write_text("""
function handle(e)
    if e.kind == "before_message_display" and e.text == "redacted source" then
        return {text = "archived reply 1234"}
    end
    if e.kind == "before_message_display" and e.text:sub(1, 7) == "Answer " then
        return {text = (e.initial and "Replay " or "Live ") .. e.text}
    end
    return {}
end
""")
    expected = b""

    def answer(label):
        wait("Chat ready", ready)
        wait(label, lambda: copy_last(bottom=674) == label)
        assert received.read_bytes() == expected

    def both_badges(color):
        # The same frame must show matching activity dots on the row and Chat.
        image = screen()
        return all(
            any(
                n > 10 and rgb == color for n, rgb in image.crop(rect).getcolors(100000)
            )
            for rect in [(0, 237, 375, 285), (390, 52, 870, 100)]
        )

    def submit(text, number, *, collapse=False):
        nonlocal expected
        x("key", "End", "Return")
        expected += f"\x1b[200~{text}\x1b[201~\r".encode()
        wait(
            "one bracketed paste and Return", lambda: received.read_bytes() == expected
        )
        if collapse:
            x("key", "ctrl+shift+e")
            wait(
                "composer collapsed before confirmation",
                lambda: count(classic.COMPOSER, (160, 720, 780, 840)) < 500,
            )
            x("key", "ctrl+shift+o")
            title(wid, "Sessions")
            wait("both ready before submission", lambda: both_badges((147, 212, 255)))
        hook("UserPromptSubmit")
        if collapse:
            wait("both working during submission", lambda: both_badges((109, 211, 255)))
        message(f"new-{number}", f"Answer {number}")
        hook("Stop")
        if collapse:
            wait("both ready after completion", lambda: both_badges((147, 212, 255)))
            x("key", "Escape")
            title(wid, "Session 1")
            x("key", "ctrl+shift+e")
        answer(f"Live Answer {number}")

    with chat_window() as wid:
        answer("Replay Answer 0")
        drag(936, 686, 94)
        wait("earlier chat rows", lambda: screen().getpixel((936, 686))[1] <= 55)
        drag(936, 111, 698)
        wait("back to last reply", lambda: screen().getpixel((936, 686))[1] > 55)
        answer("Replay Answer 0")
        x("type", "Compact now")
        submit("Compact now", 1, collapse=True)
        with log.open() as stream:
            checkpoint = json.loads(stream.readline())
        assert checkpoint["event"] == "checkpoint" and 0 < checkpoint["prompts"] < 64
        assert log.stat().st_size < 1024 * 1024

        draft = "Keep this draft"
        x("type", draft)
        check_draft(draft)
        x("key", "71")  # Physical F5 on the Xvfb keymap.
        answer("Replay Answer 1")
        check_draft(draft)
        x("key", "ctrl+shift+t")
        title(wid, "Session 2")
        x("key", "ctrl+Page_Up")
        title(wid, "Session 1")
        answer("Replay Answer 1")
        check_draft(draft)
        # Another tab does not move a reader or drop the selection.
        drag(936, 686, 300)
        x("mousemove", 200, 300, "sleep", 0.3, "mousedown", 1, "sleep", 0.2)
        x("mousemove", 500, 420, "sleep", 0.3, "mouseup", 1)
        sleep(1)

        def rows():
            return screen().crop((60, 180, 860, 560)).tobytes()

        reading = rows()
        x("key", "ctrl+Page_Down")
        title(wid, "Session 2")
        x("key", "ctrl+Page_Up")
        title(wid, "Session 1")
        wait("same rows and selection after a tab change", lambda: rows() == reading)
        drag(936, 300, 698)
        answer("Replay Answer 1")
        check_draft(draft)
        # This answer is outside the visible 200 blocks. No transcript is saved
        # yet, so search reads what Chat holds after its display hook.
        # Type immediately so the search text cannot reach the Chat draft.
        x("key", "ctrl+shift+f")
        x("type", "archived reply")
        title(wid, "AI conversations")
        copied_result("archived reply 1234")
        capture("current-conversation")
        x("key", "Return")
        copied_result(said("Claude Code", "archived reply 1234"))
        x("key", "Escape", "ctrl+a")
        x("type", "compact now")
        copied_result("Compact now")
        assert received.read_bytes() == expected
        x("key", "Escape")
        title(wid, "Session 1")
        wait("draft restored", ready)
        check_draft(draft)
        x("key", "ctrl+shift+p")
        title(wid, "Command palette")
        x("type", "Find in conversation")
        x("key", "Return")
        title(wid, "AI conversations")
        x("type", "Replay Answer 1")
        copied_result("Replay Answer 1")

        # The saved transcript of this session has the text before the hook.
        saved = home / ".claude/projects/demo/test.jsonl"
        reply = "First line\nredacted source\nLast line"
        transcript(
            saved,
            {
                "type": "assistant",
                "timestamp": "2026-01-03T11:00:00Z",
                "message": {"content": [{"type": "text", "text": reply}]},
            },
        )
        transcript(
            saved.with_name("newer.jsonl"),
            {"type": "user", "message": {"content": "redacted source elsewhere"}},
        )
        x("key", "71", "ctrl+a")
        x("type", "redacted source")
        copied_result("redacted source")
        x("key", "Return")
        copied_result(said("Claude Code", reply, "2026-01-03T11:00:00Z"))
        capture("saved-conversation")
        x("key", "Escape", "alt+a")
        copied_result("redacted source elsewhere")
        x("key", "alt+Down")
        sleep(0.5)
        capture("conversation-places")
        x("key", "Home", "Return")
        copied_result("redacted source")
        # Asking again reads the conversation again and keeps the query.
        with saved.open("a") as file:
            row = {
                "type": "assistant",
                "timestamp": "2026-01-03T11:05:00Z",
                "message": {"content": [{"type": "text", "text": "redacted source 2"}]},
            }
            file.write(json.dumps(row) + "\n")
        x("key", "ctrl+shift+f")
        copied_result("redacted source 2")
        # A conversation from the command line stays open, although the search
        # last showed the one in Chat.
        x("key", "Escape")
        title(wid, "Session 1")
        found = ("search", "window", "--conversation", "newer", "--focus")
        sp.run([APP, *found], check=True, timeout=20)
        title(wid, "AI conversations")
        sleep(1)
        copied_result(said("User", "redacted source elsewhere"))
        x("key", "Escape")
        x("key", "Escape")
        title(wid, "Session 1")
        wait("draft restored from palette", ready)
        check_draft(draft)
        submit(draft, 2)
        close_window(wid)
        wait(
            "window released PTY",
            lambda: not original()["controlled"],
        )

    with chat_window():
        answer("Replay Answer 2")
        assert original()["pid"] == session["pid"]
        x("type", "Still here")
        # Sending from far above shows the message and its reply.
        drag(936, 686, 94)
        wait("scrolled up", lambda: screen().getpixel((936, 686))[1] <= 55)
        submit("Still here", 3)

        # Claude submits the result of a background task by itself. The next
        # message must still be confirmed as its own.
        task = (
            "<task-notification><summary>Build finished</summary></task-notification>"
        )
        hook("UserPromptSubmit", prompt=task)
        message("noted", "Answer 4")
        hook("Stop")
        answer("Live Answer 4")
        capture("background-task")
        x("type", "After the task")
        submit("After the task", 5)

        # Two calls form one folded line. What they do comes from Claude's own
        # transcript and never reaches the event file.
        pid = session["pid"]
        claude = home / ".claude"
        project = claude / "projects" / re.sub("[^A-Za-z0-9]", "-", str(home))
        (claude / "sessions").mkdir(parents=True)
        project.mkdir(parents=True)
        start = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()[19]
        (claude / "sessions" / f"{pid}.json").write_text(
            json.dumps(
                {
                    "pid": pid,
                    "procStart": start,
                    "sessionId": "f00",
                    "cwd": str(home),
                    "status": "busy",
                }
            )
        )
        rows = [
            ("assistant", tool_use("a", "Bash", description="Run the checks")),
            ("user", tool_result("a", "Exit code 1", is_error=True)),
            ("assistant", tool_use("b", "Read", file_path=f"{home}/notes.md")),
            ("user", tool_result("b", "text")),
        ]
        with (project / "f00.jsonl").open("w") as out:
            for kind, block in rows:
                row = {"type": kind, "cwd": str(home), "message": {"content": [block]}}
                print(json.dumps(row), file=out)
        hook("UserPromptSubmit")
        hook("PreToolUse", tool_name="Bash", tool_use_id="a")
        hook("PostToolUseFailure", tool_name="Bash", tool_use_id="a")
        hook("PreToolUse", tool_name="Read", tool_use_id="b")
        hook("PostToolUse", tool_name="Read", tool_use_id="b")
        hook("Stop")
        wait("ready after the calls", ready)
        sleep(1)
        assert "Run the checks" not in log.read_text()
        folded = wait("one line for both calls", failure_mark)
        click(200, folded + 6)
        opened = wait(
            "list of calls",
            lambda: (y := failure_mark()) and y < folded - 20 and y,
        )
        click(875, opened + 6)
        expected_calls = "Bash · Run the checks · Failed · Exit code 1\nRead · notes.md"
        wait("both calls copied", lambda: clipboard() == expected_calls)
    print(
        "64 historical turns, compaction, F5, tab switch, fresh attach, four sends "
        "and a run of tool calls."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        exercise(api)
