"""Switch an existing CLI with no shell integration to Chat and keep its PTY."""

import os
import sys

from automation import APP, panes
from crash import window
from editor import clipboard
from flow import (
    CHAT_X,
    ROOT,
    TERMINAL_X,
    chat_active,
    click,
    screen,
    terminal_active,
    wait,
    x,
)
from managed_shell import local_agent
from workspace import send

from tests.test_daemon import visible


def exercise(api, wid, name, fixture):
    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def foreground():
        return api.call("foreground", id=1).get("target")

    def only_session():
        (session,) = api.call("list")["sessions"]
        return session["id"], session["pid"]

    def code_header():
        image = screen()
        return next(
            (y for y in range(90, 610) if image.getpixel((706, y)) == (32, 44, 60)),
            None,
        )

    gui = int(x("getwindowpid", wid))
    wait(
        "interactive shell",
        lambda: terminal_active() and "bracketed" in frame()["modes"],
    )
    original = only_session()
    send(name)
    job = wait(
        "original TUI",
        lambda: (t := foreground()) and t["program"] == name and t,
        timeout=40,
    )
    wait(
        "CLI prompt",
        lambda: (
            "❯" in visible(frame())
            if name == "claude"
            else "default ·" in visible(frame())
        ),
        timeout=50,
    )
    assert terminal_active() and "inline" not in frame()
    first = "Show a Rust example"
    x("sleep", 0.7, "type", "--delay", 75, first)
    x("sleep", 0.8, "key", "Return")
    wait("first TUI turn", lambda: any(first in p for p in fixture.inputs), timeout=30)
    marker = "two views" if name == "claude" else "separate conversation"
    wait("answer in original terminal", lambda: marker in visible(frame()), timeout=30)
    click(CHAT_X, 26)
    x("mousemove", 500, 300)
    wait("same TUI in Chat", lambda: chat_active() and fixture.ready(), timeout=30)
    assert only_session() == original and foreground() == job and len(panes(gui)) == 1
    if name == "claude":
        top = wait("first answer rendered as Rust in Chat", code_header)
        click(863, top + 15)
        expected = fixture.RESPONSE.split("```rust\n")[1].split("\n```")[0]
        wait("original code copied from Chat", lambda: clipboard() == expected)
    second = "Continue with another example"
    x("type", second)
    wait(
        "unchanged prompt",
        lambda: (
            fixture.ready()
            and api.call("poll", id=1, after=(seq := frame()["seq"]), wait=600)["seq"]
            == seq
        ),
    )
    x("key", "Return")
    wait(
        "send to same CLI", lambda: any(second in p for p in fixture.inputs), timeout=25
    )
    wait("still in Chat", lambda: chat_active() and fixture.ready(), timeout=30)
    click(TERMINAL_X, 26)
    x("mousemove", 500, 300)
    wait(
        "original conversation",
        lambda: terminal_active() and second in visible(frame()),
    )
    assert only_session() == original and foreground() == job and len(panes(gui)) == 1


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    name, binary = sys.argv[1:]
    with (
        local_agent(name, binary) as (api, _, project, fixture),
        window(
            cli=[
                APP,
                "open",
                "--cd",
                project,
                "--",
                "bash",
                "--noprofile",
                "--norc",
                "-i",
            ]
        ) as wid,
    ):
        try:
            exercise(api, wid, name, fixture)
        except Exception:
            screen().save(ROOT / f"native-ui/target/failed-direct-{name}.png")
            raise
    print(name, "kept the same foreground process and session across TUI, Chat, TUI.")
