"""Send a follow-up through stock Claude while a local reply is still pending."""

import os
import sys
import threading

from automation import APP
from crash import window
from editor import clipboard
from flow import ROOT, chat_active, click, paste, screen, terminal_active, wait, x
from managed_shell import local_agent
from workspace import send

from tests.test_daemon import visible


def user_cards():
    # Each user prompt has a shaded body directly below its Copy button.
    image = screen()
    shade = (36, 36, 36)
    return [
        y - 18
        for y in range(165, 570)
        if image.getpixel((34, y)) == shade and image.getpixel((34, y - 1)) != shade
    ]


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
    paste(second)
    x("sleep", 0.3, "key", "Return")
    wait(
        "Claude queued the follow-up",
        lambda: second in visible(frame()) and "Queued" in visible(frame()),
    )
    wait("Chat accepts input before Claude processes the queue", fixture.ready)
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
            click(821, y)
            wait("Copy returns the displayed prompt", lambda p=prompt: clipboard() == p)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    gate = threading.Event()
    direct = "--direct" in sys.argv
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
            exercise(api, fixture, gate, direct)
        except Exception:
            screen().save(ROOT / f"native-ui/target/failed-busy-{direct}.png")
            print(visible(api.call("poll", id=1, after=0, wait=0))[-950:])
            raise
        finally:
            gate.set()
    print("Stock Claude processed two prompts in the same session.")
