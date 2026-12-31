"""Send a follow-up through stock Claude while a local reply is still pending."""

import os
import sys
import threading

import classic
from automation import APP, run
from crash import window
from editor import clipboard
from flow import (
    ROOT,
    capture,
    chat_active,
    click,
    paste,
    screen,
    terminal_active,
    wait,
    x,
)
from managed_shell import local_agent
from workspace import send

from tests.test_daemon import visible


def user_cards():
    # Each user prompt has a shaded body directly below its Copy button.
    image = screen()
    shade = classic.MESSAGE
    return [
        y - 18
        for y in range(120, 570)
        if image.getpixel((34, y)) == shade and image.getpixel((34, y - 1)) != shade
    ]


def new_chat(api, fixture, gate, edit):
    """Use New → Claude Code with the stock CLI and a loopback model."""
    fixture.RESPONSE = "Sample response."

    def native_claude():
        # The Claude logo in the native row moves with the installed CLIs.
        image = screen()
        return next(
            (i for i in range(140, 370) if image.getpixel((i, 69)) == (217, 119, 87)),
            None,
        )

    def frame():
        return api.call("poll", id=2, after=0, wait=0)

    def received(text):
        return any(text in p for p in fixture.inputs)

    def queued(text):
        body = visible(frame())
        return text in body and "Queued" in body

    def answered():
        rows = api.call("overview")["sessions"]
        row = next(s for s in rows if s["id"] == 2)
        return row["state"] == "ready" and fixture.ready()

    def copied(expected):
        wait("all three user cards", lambda: len(user_cards()) == 3)
        rows = user_cards()
        image = screen()
        assert len({image.crop((35, y + 22, 370, y + 52)).tobytes() for y in rows}) == 3
        for y, text in zip(rows, expected, strict=True):
            click(859, y)
            wait(f"copied {text!r}", lambda t=text: clipboard() == t)

    wait("default Bash", terminal_active)
    x("mousemove", 224, 26)
    click(wait("Claude in New", native_claude) + 7, 70)
    wait("new Claude Chat", lambda: chat_active() and fixture.ready(), timeout=45)
    x("sleep", 1.3)
    first, second, third = (
        "Choose a color",
        "Describe the sea",
        "Which season is next",
    )
    if not edit:
        gate.set()
        for text in [first, second, third]:
            send(text)
            wait("Claude received the question", lambda t=text: received(t))
            wait("CLI answered and Chat accepts input", answered)
            x("sleep", 0.9)
        copied([first, second, third])
        # Claude draws no cursor in a tab without the keyboard.
        x("key", "ctrl+Page_Up")
        wait("tab of Claude hidden", terminal_active)
        x("sleep", 0.5)
        run("agent", "message", "Name a river", "--session", 2)
        wait("message to the hidden tab", lambda: received("Name a river"))
        # A hidden tab reads no reports. The message is no draft afterward.
        x("key", "ctrl+Page_Down")
        wait("Claude Chat shown again", lambda: chat_active() and answered())
        x("sleep", 0.9)
        paste("Name a lake")
        x("sleep", 0.5, "key", "Return", "sleep", 0.05, "key", "ctrl+Page_Up")
        wait("message before the tab changed", lambda: received("Name a lake"))
        x("sleep", 17, "key", "ctrl+Page_Down")
        wait("Claude Chat after a while", chat_active)
        x("sleep", 1, "type", "new")
        x("sleep", 0.3, "key", "ctrl+a", "ctrl+c")
        wait("empty composer", lambda: clipboard() == "new")
        return

    send(first)
    wait("first question reached Claude", lambda: received(first))
    wait("follow-up available", fixture.ready)
    paste(second)
    x("sleep", 1.3, "key", "Return")
    wait("queued in Claude", lambda: queued(second))
    wait("Chat shows the follow-up", lambda: len(user_cards()) == 2)
    x("key", "F6")
    wait("original terminal", terminal_active)
    x("key", "Up")
    wait(
        "prompt returned for editing",
        lambda: second in visible(frame()) and "Queued" not in visible(frame()),
    )
    x("key", "ctrl+e", "ctrl+u", "sleep", 0.4)
    x("type", "--delay", "22", third)
    wait("replacement draft", lambda: third in visible(frame()))
    x("key", "Return")
    wait("replacement queued", lambda: queued(third))
    x("sleep", 0.5, "key", "F6")
    wait("back in Chat", chat_active)
    expected = [first, f"Not sent   ·   {second}", "Sent from terminal"]
    copied(expected)
    gate.set()
    wait("Claude received only the replacement", lambda: received(third))
    assert not received(second)
    x("sleep", 1, "key", "F5", "sleep", 0.7)
    copied(expected)


def exercise(api, fixture, gate, direct):
    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    wait("default Bash", lambda: terminal_active() and "bracketed" in frame()["modes"])
    send("command claude" if direct else "claude")
    wait("Claude prompt", lambda: "❯" in visible(frame()), timeout=45)
    assert bool(frame().get("inline")) != direct
    x("sleep", 0.6, "key", "F6")
    wait("Chat ready", lambda: chat_active() and fixture.ready(), timeout=30)
    first, second = (
        ("Read fixture file", "继续检查进度")
        if direct
        else ("Start the example", "Also include a test")
    )
    x("sleep", 0.5)
    send(first)
    wait(
        "first message reached Claude", lambda: any(first in p for p in fixture.inputs)
    )
    x("sleep", 1)
    wait("Send stays enabled during generation", fixture.ready)
    # Text copied from Claude's own screen contains no-break spaces.
    paste(second.replace(" ", "\u00a0") + "\n")
    x("sleep", 0.3, "key", "Return")
    wait(
        "Claude queued the follow-up",
        lambda: second in visible(frame()) and "Queued" in visible(frame()),
    )
    wait("Chat accepts input before Claude processes the queue", fixture.ready)
    x("sleep", 0.8)
    capture(f"chat-queued-{'direct' if direct else 'managed'}")
    gate.set()
    wait(
        "Claude processed the follow-up",
        lambda: any(second in p for p in fixture.inputs),
        timeout=30,
    )
    wait(
        "Chat ready after the follow-up",
        lambda: chat_active() and fixture.ready(),
        timeout=30,
    )
    assert len(api.call("list")["sessions"]) == 1
    if direct:
        wait("Chat shows both prompts", lambda: len(user_cards()) >= 2)
        for y, prompt in zip(user_cards(), (first, second), strict=True):
            click(859, y)
            wait("Copy returns the displayed prompt", lambda p=prompt: clipboard() == p)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    gate = threading.Event()
    direct = "--direct" in sys.argv
    new = "--new" in sys.argv or "--withdraw" in sys.argv
    with (
        local_agent("claude", os.environ["GLADTERM_CLAUDE"], hold_reply=gate) as (
            api,
            _,
            project,
            fixture,
        ),
        window(cli=[APP, "open", "--cd", project]),
    ):
        try:
            if direct:
                (project / "approval-fixture.txt").write_text("sandbox")
            if new:
                new_chat(api, fixture, gate, "--withdraw" in sys.argv)
            else:
                exercise(api, fixture, gate, direct)
        except Exception:
            screen().save(ROOT / f"native-ui/target/failed-busy-{direct}.png")
            if not new:
                print(visible(api.call("poll", id=1, after=0, wait=0))[-950:])
            raise
        finally:
            gate.set()
    print("Stock Claude Chat prompt checks passed.")
