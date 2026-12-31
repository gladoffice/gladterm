"""Keep a local Chat draft through detach, without sharing it with another window."""

import os
import subprocess as sp

import classic
from acp_fixture import at_prompt, chat, desktop, frame, kill, typing
from closing import click_end
from crash import serve, window
from editor import check_draft, check_kept_draft, keys
from flow import (
    CLI,
    ROOT,
    capture,
    chat_active,
    click,
    paste,
    screen,
    terminal_active,
    terminal_selected,
    wait,
    x,
)
from harness import plugin, ready
from sessions import close_window
from workspace import palette, send, title

from tests.test_daemon import visible


def keep_button():
    image = screen()
    return next(
        (
            (left + 8, y + 8)
            for y in range(410, 580, 3)
            for left in range(220, 720, 4)
            if image.getpixel((left, y)) == classic.ACCENT
            and image.getpixel((left + 12, y)) == classic.ACCENT
        ),
        None,
    )


def show_detached_sessions(wid):
    wait(
        "last tab closed",
        lambda: x("getwindowname", wid) in ("GladTerm", "GladTerm · Sessions"),
    )
    if x("getwindowname", wid) == "GladTerm":
        keys("ctrl+shift+o")
    title(wid, "Sessions")


def exercise(api, wid):
    def detached():
        return not api.call("list")["sessions"][0]["controlled"]

    def detach(pointer=False):
        keys("ctrl+shift+w")
        title(wid, "Unsaved drafts")
        if pointer:
            target = wait("Keep draft & detach", keep_button)
            capture("keep-draft")
            click(*target)
        else:
            keys("k")
        show_detached_sessions(wid)
        wait("Chat detached", detached)

    def resumed():
        title(wid, "Session 1")
        wait("Chat ready", ready)

    def change_access():
        keys("ctrl+shift+o")
        title(wid, "Sessions")
        keys("a")

    resumed()
    pid = x("getwindowpid", wid)
    text = "unsent 中文🙂\nnext line"
    paste(text)
    detach(pointer=True)

    # The window still owns a draft when there are no attached tabs.
    close_window(wid)
    title(wid, "Unsaved drafts")
    keys("Escape")
    title(wid, "Sessions")

    with window(1) as other:
        title(other, "Session 1")
        wait("independent Chat", ready)
        x("type", "other")
        check_draft("other")
    wait("second controller released", detached)
    x("windowfocus", wid)
    keys("w")
    title(wid, "Watching 1")
    # Watch must have no hidden draft, so detach needs no confirmation.
    keys("ctrl+shift+w")
    show_detached_sessions(wid)
    keys("alt+Delete", "alt+a")
    resumed()
    check_draft(text)

    keys("Right", "x")
    detach()
    keys("Return")
    resumed()
    check_draft(text + "x")

    # A watcher learns about the local adapter only after a successful claim.
    keys("Right", "y")
    detach()
    keys("w")
    title(wid, "Watching 1")
    wait("watching terminal", terminal_active)
    assert not ready()
    change_access()
    title(wid, "Session 1")
    wait(
        "local adapter offered after claim",
        lambda: terminal_selected() or chat_active(),
    )
    if terminal_selected():
        keys("F6")
    resumed()
    check_draft(text + "xy")

    # Releasing an open Chat hides the editor and keeps its draft local.
    keys("Right", "z")
    change_access()
    title(wid, "Watching 1")
    wait("Chat is read-only", lambda: chat_active() and not ready() and detached())
    x("type", "ignored")
    keys("Return")
    change_access()
    resumed()
    check_draft(text + "xyz")
    raw = visible(api.call("poll", id=1, after=0, wait=0))
    assert "characters" not in raw and "unsent" not in raw and "other" not in raw

    # Explicitly ending the session also retires its detached draft.
    detach()
    keys("Delete")
    title(wid, "End session")
    keys("y")
    title(wid, "Sessions")
    assert not api.call("list")["sessions"]
    close_window(wid)
    wait(
        "window closed with no stale draft warning",
        lambda: (
            sp.run(
                ["xdotool", "search", "--onlyvisible", "--pid", pid],
                capture_output=True,
                check=False,
                timeout=5,
            ).returncode
            == 1
        ),
    )


def detach_and_exit(api, wid):
    """Keep the draft, then end its agent but not the shell."""
    group = api.call("foreground", id=1)["target"]["group"]
    keys("ctrl+shift+w")
    title(wid, "Unsaved drafts")
    keys("k")
    show_detached_sessions(wid)
    kill(group)
    wait("agent gone", lambda: at_prompt(api))


def reattach(api, wid):
    keys("Return")
    title(wid, "Session 1")
    wait("shell without an agent", lambda: typing(api))


def other_agent(api, wid):
    """A shell can run no agent, or a different one, when its tab comes back."""
    text = "written for kimi"

    def footer():
        # The notice beside Sessions, without the cell count on the right.
        return screen().crop((390, 838, 760, 866)).tobytes()

    wait("interactive shell", lambda: typing(api))
    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("first Chat", chat)
    x("type", text)
    check_draft(text)
    detach_and_exit(api, wid)

    # The draft waits for the agent it was written for.
    reattach(api, wid)
    assert text not in visible(frame(api))
    # Only this window has it, so ending the shell must not lose it silently.
    refused = sp.run(
        [CLI[0], "tab", "close", "--tab", "1", "--end"],
        capture_output=True,
        check=False,
        timeout=30,
        text=True,
    )
    assert refused.returncode == 1 and "draft" in refused.stderr, refused
    send('stty sane; "$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("the same agent", chat)
    check_kept_draft(text)
    x("sleep", 0.5)
    hint = footer()
    detach_and_exit(api, wid)

    # Another agent gets the text too, with a notice that names its origin.
    reattach(api, wid)
    assert text not in visible(frame(api))
    send(
        'stty sane; "$GLADTERM_TEST_CLI" inline qwen --acp -- --acp --experimental-skills'
    )
    wait("a different agent", chat)
    x("sleep", 0.5)
    assert footer() != hint, "The draft moved to another agent without a notice"
    check_kept_draft(text)
    assert text not in visible(frame(api))


def beside_finished(api, wid):
    """The question about a kept draft ends no more than the user chose before."""
    wait("interactive shell", lambda: typing(api))
    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("Chat", chat)
    x("type", "unsent")
    check_draft("unsent")
    detach_and_exit(api, wid)
    reattach(api, wid)
    palette(wid, "pane.split_right", "Session 2")
    send("exit")
    wait("finished shell", lambda: api.call("list")["sessions"][1]["exit"])
    palette(wid, "tab.close", "Close tab")
    click_end()
    title(wid, "End session")
    capture("end-with-kept-draft")
    keys("y")
    # The finished session only left the window and keeps its history.
    wait("tab closed", lambda: [s["id"] for s in api.call("list")["sessions"]] == [2])


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    plugin("install", ROOT / "plugins/length.chat.lua")
    with serve() as (_, api), window(cli=[*CLI, "run", "length"]) as wid:
        exercise(api, wid)
    with desktop("kept-drafts") as (_, api, wid):
        other_agent(api, wid)
    with desktop("kept-draft-beside-finished") as (_, api, wid):
        beside_finished(api, wid)
    print(
        "Chat draft survived detach and control changes, then retired on session end."
    )
