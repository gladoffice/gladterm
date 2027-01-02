"""Show the terminal of a local stand-in for Antigravity in Chat."""

import fcntl
import json
import os
import shutil
import signal
import subprocess as sp
from pathlib import Path
from time import sleep

import classic
from automation import APP, BASH
from chat_recovery import ordinary_service
from crash import window
from flow import (
    CHAT_X,
    at_rest,
    capture,
    chat_active,
    click,
    count,
    screen,
    terminal_active,
    terminal_selected,
    wait,
    x,
)

# Where a form can be above the composer.
FORM = (20, 120, 920, 700)
FIRST = "0c1d2e3f-0000-4000-8000-000000000001"
SECOND = "0c1d2e3f-0000-4000-8000-000000000002"
OTHER = "0c1d2e3f-0000-4000-8000-000000000003"

# Draws the screens of Antigravity 1.6.4, locks its conversation and writes the
# transcript. Everything it receives goes to a file.
AGENT = r"""
import base64, fcntl, json, os, signal, sys, time, tty
from pathlib import Path

DATA = Path.home() / "agy-data"
FIRST, SECOND, OTHER = sys.argv[1:]
MUTED, BLUE, END = "\x1b[90m", "\x1b[94m", "\x1b[0m"
COMMAND = "wc -c a.txt"
DIALOGS = {
    "command": (
        "Command",
        ["Requesting permission for:", "   " + COMMAND, "", "Run this command?"],
        ["Yes, run command",
         "Yes, and always allow in this conversation for commands that start with 'wc'",
         "Yes, and always allow for commands that start with 'wc' (Persist to settings.json)",
         "No, cancel"],
        "↑/↓ Navigate · tab Amend · ctrl+g edit/expand command",
    ),
    "colors": (
        "Question",
        ["Question 1/1: Which colors?", ""],
        ["Red", "Green", "Write-in..."],
        "↑/↓ Navigate · space Toggle · enter Submit All · esc Skip",
    ),
}
# A subagent waits above the prompt, which stays free.
PANEL = [
    " ┃ self: Runner needs approval for Bash", " ┃", " ┃ " + COMMAND, " ┃",
    " ┃ ctrl+k approve · alt+j manage",
]
lock = dialog = queued = None
shown = []
name, text, row, checked = "", "", 0, set()


def note(**value):
    with open("events", "a") as file:
        file.write(json.dumps(value) + "\n")


def report(state):
    os.write(1, f"\x1b]7501;state={state}\x1b\\".encode())


def request(message):
    label = base64.b64encode(message.encode()).decode()
    report("blocked:kind=permission:msg=" + label)


def hold(conversation):
    global lock, name
    if lock:
        lock.close()
    name = conversation
    lock = open(DATA / "presence" / f"{name}.lock", "w")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)


def transcript():
    return DATA / "brain" / name / ".system_generated/logs/transcript_full.jsonl"


def add(**value):
    log = transcript()
    log.parent.mkdir(parents=True, exist_ok=True)
    with log.open("a") as file:
        file.write(json.dumps({"status": "DONE", **value}) + "\n")


def ask(kind):
    global dialog, row, checked
    dialog, row, checked = kind, 0, set()
    if kind == "command":
        args = {"CommandLine": COMMAND, "WaitMsBeforeAsync": 5000, "toolSummary": "Count"}
        call = {"name": "run_command", "args": args}
    else:
        question = {"question": "Which colors?", "options": ["Red", "Green"], "is_multi_select": True}
        call = {"name": "ask_question", "args": {"questions": [question]}}
    if os.path.exists("lie"):
        call["args"] = {"CommandLine": "another command"}
    add(source="MODEL", type="PLANNER_RESPONSE", content="", tool_calls=[call])
    report("blocked:kind=" + ("permission" if kind == "command" else "question"))


def finish(answer):
    global dialog
    dialog = None
    note(done=answer)
    add(source="MODEL", type="GENERIC", content="Created At: 1\nCompleted At: 2\nok")
    add(source="MODEL", type="PLANNER_RESPONSE", content="Finished")
    report("done")


def submit(message):
    global queued, database
    note(sent=message)
    if os.path.exists("stuck"):
        return
    if not lock:
        if os.path.exists("slow"):
            report("working")
            time.sleep(2)
        hold(FIRST)
    if message == "/new":
        return hold(SECOND)
    if message == "/elsewhere":
        # Another terminal has locked it. Only the files show what is open.
        lock.close()
        database = open(DATA / "conversations" / f"{OTHER}.db", "w")
        return report("idle")
    if message == "/rewind":
        # Only the first message and its answer stay.
        rows = transcript().read_text().splitlines(True)
        transcript().write_text("".join(rows[:2]))
        shown[:] = ["> hello", "", "  Answer", ""]
        return report("idle")
    content = f"<USER_REQUEST>\n{message}\n</USER_REQUEST>\n"
    add(source="USER_EXPLICIT", type="USER_INPUT", content=content)
    shown[:] = [f"> {message}", "", "  Answer", ""]
    if message in DIALOGS:
        return ask(message)
    add(source="MODEL", type="PLANNER_RESPONSE", content="Answer to " + message)
    if message == "subagent":
        shown.extend(PANEL)
        return request("Approve subagent action")
    if message == "long":
        return report("working")
    if message == "queue":
        queued = "typed in Terminal"
        return report("working")
    if message == "plan":
        return request("Approve plan")
    # The label is the start of the answer. This one has an invisible joiner.
    label = base64.b64encode("Done \U0001f469\u200d\U0001f4bb".encode()).decode()
    report("done:msg=" + label)


def draw(*_):
    cols = os.get_terminal_size(1).columns
    rule = MUTED + "─" * cols + END
    if dialog:
        title, body, options, keys = DIALOGS[dialog]
        lines = [title, rule, "", *body]
        for i, label in enumerate(options):
            box = f"[{'x' if i in checked else ' '}] "
            if dialog == "command" or i == len(options) - 1:
                box = ""
            lines.append(f"{'>' if i == row else ' '} {i + 1}. {box}{label}")
        lines += ["", "  " + keys, "esc to cancel"]
        end = "\x1b[?25l"
    else:
        lines = [" ▄▀▀▄   Antigravity CLI 1.6.4", " ▀  ▀   /work", "", *shown]
        row_above = len(lines) + 1
        hint = "" if text else "? for shortcuts"
        if queued:
            lines += ["⣾ Thinking...", f"▸ {queued} (alt+m to send immediately)"]
            row_above += 2
            hint = "  Press up to edit queued messages"
        lines += [rule, f"{BLUE}>{END} {text}", rule, f"{MUTED}{hint}{END}"]
        end = f"\x1b[{row_above + 1};{3 + len(text)}H\x1b[?25h"
    screen = "\r\n".join(lines)
    os.write(1, f"\x1b[?2026h\x1b[?2004h\x1b[H\x1b[2J{screen}{end}\x1b[?2026l".encode())


def wait_for_subagent(*_):
    shown.extend(PANEL)
    request("Approve subagent action")
    draw()
    note(waits=True)


def run_queued(*_):
    global queued
    message, queued = queued, None
    submit(message)
    draw()


def key(value):
    global text, row
    note(key=value)
    if not dialog:
        if value == "\r":
            message, text = text, ""
            return submit(message)
        if value == "\x0b" and PANEL[0] in shown:
            shown.clear()
            note(approved=True)
            report("done")
        if value.isprintable():
            text += value
        return
    options = DIALOGS[dialog][2]
    if value in ("\x1b[A", "\x1b[B"):
        row = max(0, min(len(options) - 1, row + (1 if value[-1] == "B" else -1)))
    elif value == " " and dialog == "colors" and row < 2:
        checked.symmetric_difference_update({row})
    elif value == "\r":
        labels = sorted(options[i] for i in checked) if dialog == "colors" else options[row]
        finish(labels)


def keys(data):
    while data:
        if data.startswith("\x1b[200~"):
            pasted, _, data = data[6:].partition("\x1b[201~")
            yield pasted
            continue
        size = 3 if data.startswith("\x1b[") else 1
        yield data[:size]
        data = data[size:]


tty.setraw(0)
for folder in "presence", "conversations":
    (DATA / folder).mkdir(parents=True, exist_ok=True)
signal.signal(signal.SIGWINCH, draw)
signal.signal(signal.SIGUSR1, wait_for_subagent)
signal.signal(signal.SIGUSR2, run_queued)
report("idle")
draw()
note(ready=True)
while data := os.read(0, 4096):
    for value in keys(data.decode()):
        key(value)
    draw()
"""


def exercise(api):
    home = Path.home()
    work = home / "agy-work"
    work.mkdir()
    program = home / "agy"
    shutil.copy("/usr/bin/python3", program)
    script = work / "agent.py"
    script.write_text(AGENT)
    events = work / "events"

    def notes(kind):
        rows = events.read_text().splitlines() if events.exists() else []
        return [row[kind] for row in map(json.loads, rows) if kind in row]

    def foreground():
        target = api.call("foreground", id=1).get("target")
        return target and target["program"] == "agy" and target["group"]

    def form():
        """Only a form has a large area of these colors above the composer."""
        return any(count(c, FORM) > 30000 for c in (classic.PANEL, classic.PERMISSION))

    def send(text):
        x("type", text)
        x("key", "Return")
        wait(f"{text} in the program", lambda: notes("sent")[-1:] == [text])

    def closed():
        """The messages have the keys after a form. The shortcut returns them."""
        wait("form closed", lambda: not form())
        at_rest()
        x("key", "ctrl+shift+e")

    with window(cli=[APP, "open", "--cd", work, "--", *BASH]):
        wait("shell", terminal_active)
        x("type", f"{program} -I {script} {FIRST} {SECOND} {OTHER}")
        x("key", "Return")
        wait("plain agy", foreground)
        wait("its prompt", lambda: notes("ready"))

        # Chat opens before the first message, which creates the conversation.
        wait("Chat offered for it", terminal_selected)
        click(CHAT_X, 26)
        wait("Chat", chat_active)
        at_rest()
        # The program takes the message, but opens no conversation. The wait
        # ends, and the draft is still there to send again.
        (work / "stuck").touch()
        send("hello")
        sleep(16)
        at_rest()
        assert chat_active() and notes("sent") == ["hello"]
        (work / "stuck").unlink()
        (work / "slow").touch()
        x("key", "Return")
        wait("the draft again", lambda: notes("sent") == ["hello"] * 2)
        first = home / "agy-data/brain" / FIRST
        first = first / ".system_generated/logs/transcript_full.jsonl"
        wait("conversation", lambda: first.exists() and "Answer" in first.read_text())
        x("sleep", 1)
        at_rest()
        assert chat_active()
        (work / "slow").unlink()
        # The draft is gone, so the next message has only its own text.
        send("again")
        assert notes("sent") == ["hello", "hello", "again"]
        read = [APP, "agent", "read", "--session", "1"]
        wait("answer", lambda: "Answer to again" in first.read_text())
        done = sp.run(read, check=False, capture_output=True, text=True, timeout=60)
        assert done.stdout.strip() == "Answer to again", done

        # The shortcut hides the composer. Typed text goes nowhere and says so.
        at_rest()
        x("key", "ctrl+shift+e")
        at_rest()
        before = screen().tobytes()
        x("type", "lost")
        wait("hint to open the composer", lambda: screen().tobytes() != before)
        assert notes("sent")[-1] == "again"
        x("key", "ctrl+shift+e")
        at_rest()

        # Nothing is chosen in advance, and Enter confirms the marked choice.
        send("command")
        wait("form of a command", form)
        # A new form takes no keys before someone can have read it.
        x("key", "Tab", "sleep", 0.8)
        before = len(notes("key"))
        x("key", "Return")
        at_rest()
        assert len(notes("key")) == before
        x("key", "Return")
        wait("command allowed", lambda: notes("done") == ["Yes, run command"])
        assert notes("key")[before:] == ["\r"]
        closed()

        # Escape refuses with the last option.
        send("command")
        wait("form of a command", form)
        x("key", "Tab", "sleep", 0.8, "key", "Escape")
        wait("command refused", lambda: notes("done")[1:] == ["No, cancel"])
        closed()

        send("colors")
        wait("form of a question", form)
        x("key", "Tab", "sleep", 0.8, "key", "1", "2", "Return")
        wait("answer", lambda: notes("done")[2:] == [["Green", "Red"]])
        closed()

        # The prompt stays while a subagent waits, but it cannot answer. Chat
        # says so and sends nothing until the request ends.
        def asks():
            return count((56, 47, 36), (145, 65, 166, 86)) > 200

        send("plan")
        x("sleep", 1)
        at_rest()
        send("subagent")
        wait("badge for the subagent", asks)
        capture("chat-agy-subagent")
        x("type", "too early")
        x("key", "Return")
        x("sleep", "1.5")
        assert notes("sent")[-1] == "subagent" and not form()
        x("key", "ctrl+a", "BackSpace", "F6")
        wait("Terminal", terminal_active)
        x("key", "ctrl+k")
        wait("approved in Terminal", lambda: notes("approved"))
        x("key", "F6")
        wait("Chat again", chat_active)
        wait("badge gone", lambda: not asks())
        send("free again")
        x("sleep", 1)
        at_rest()

        # A request that comes right before Enter or Shift+Tab stops them. The
        # log tells Chat about it only later.
        def late(press):
            at_rest()
            before, count = notes("key"), len(notes("approved"))
            os.kill(foreground(), signal.SIGUSR1)
            wait("late request", lambda: len(notes("waits")) > count - 1)
            x("key", press)
            x("sleep", "1.5")
            assert notes("key") == before, press
            x("key", "ctrl+a", "BackSpace", "F6")
            wait("Terminal", terminal_active)
            x("key", "ctrl+k")
            wait("late request approved", lambda: len(notes("approved")) > count)
            x("key", "F6")
            wait("Chat again", chat_active)
            wait("badge gone", lambda: not asks())
            x("sleep", 1)

        x("type", "too late")
        late("Return")
        late("shift+Tab")

        # The same goes for Escape, and Chat says why nothing stopped.
        def notice():
            return screen().crop((0, 840, 500, 866)).tobytes()

        send("long")
        wait("Stop", lambda: count((60, 40, 45), (240, 55, 925, 98)) > 200)
        plain = notice()
        x("key", "Escape")
        wait("hint to press Escape again", lambda: notice() != plain)
        # It goes when the first press no longer counts.
        hint = notice()
        wait("hint gone", lambda: notice() != hint)
        plain = notice()
        x("key", "Escape")
        wait("hint to press Escape again", lambda: notice() != plain)
        at_rest()
        hint, before = notice(), notes("key")
        os.kill(foreground(), signal.SIGUSR1)
        x("key", "Escape")
        wait("badge for the late request", asks)
        wait("reason", lambda: notice() != hint)
        capture("chat-agy-stop")
        assert notes("key") == before
        x("key", "F6")
        wait("Terminal", terminal_active)
        x("key", "ctrl+k")
        x("key", "F6")
        wait("Chat again", chat_active)
        wait("badge gone", lambda: not asks())
        x("sleep", 1)
        at_rest()

        # A message that waits for the end of the turn stands above the composer.
        def waiting():
            """The color behind it, also behind the messages of the user."""
            return count((52, 54, 58), (30, 645, 910, 680)) > 5000

        send("queue")
        wait("queued message", waiting)
        capture("chat-agy-queue")
        os.kill(foreground(), signal.SIGUSR2)
        wait("it runs", lambda: notes("sent")[-1:] == ["typed in Terminal"])
        wait("queue empty", lambda: not waiting())
        at_rest()

        # A dialog that differs from the transcript stays in the original.
        (work / "lie").touch()
        send("command")
        x("sleep", "1.5")
        assert not form()
        x("key", "F6")
        wait("Terminal", terminal_active)
        x("key", "Down", "Down", "Down", "Return")
        wait("refused in Terminal", lambda: len(notes("done")) == 4)
        (work / "lie").unlink()

        # A rewind writes the transcript again. Chat stays and shows the rest.
        x("type", "/rewind")
        x("key", "Return")
        wait("rewind", lambda: notes("sent")[-1:] == ["/rewind"])
        x("key", "F6")
        wait("Chat again", chat_active)
        x("sleep", 2)
        at_rest()
        assert chat_active()
        capture("chat-agy-rewind")
        send("after the rewind")
        x("sleep", 1)
        x("key", "F6")
        wait("Terminal", terminal_active)

        # Chat follows another conversation in the same process.
        x("type", "/new")
        x("key", "Return")
        wait("new conversation", lambda: notes("sent")[-1:] == ["/new"])
        done = sp.run(read, check=False, capture_output=True, text=True, timeout=60)
        assert (done.returncode, done.stdout) == (0, "No messages.\n"), done
        x("key", "F6")
        wait("Chat again", chat_active)
        at_rest()
        send("second")
        log = home / "agy-data/brain" / SECOND
        log = log / ".system_generated/logs/transcript_full.jsonl"
        wait(
            "message in the new conversation",
            lambda: log.exists() and "second" in log.read_text(),
        )

        # Chat closes and says that another terminal has the conversation open.
        x("key", "F6")
        wait("Terminal", terminal_active)
        other = (home / "agy-data/presence" / f"{OTHER}.lock").open("w")
        fcntl.flock(other, fcntl.LOCK_EX)
        x("type", "/elsewhere")
        x("key", "Return")
        wait("another conversation", lambda: notes("sent")[-1:] == ["/elsewhere"])
        x("sleep", 3, "key", "F6")
        at_rest()
        assert terminal_active()
        capture("chat-agy-elsewhere")
        x("type", "/new")
        x("key", "Return")
        wait("own conversation", lambda: notes("sent")[-1:] == ["/new"])
        wait("Chat offered again", terminal_selected)
        x("sleep", 2)

        # A draft in the original prompt blocks sending.
        x("type", "half")
        x("key", "F6")
        wait("Chat again", chat_active)
        sent = notes("sent")
        at_rest()
        x("type", "blocked")
        x("key", "Return")
        x("sleep", "1.5")
        assert notes("sent") == sent


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with ordinary_service() as api:
        exercise(api)
    print("Showed, answered and followed the conversations of a plain agy.")
