"""End a split or background Chat tab without disrupting another shell."""

import os
from pathlib import Path

from crash import serve, shell, window
from flow import (
    CLI,
    ROOT,
    click,
    count,
    keep_sessions,
    screen,
    tab_menu,
    take_control,
    wait,
    x,
)
from harness import plugin, ready
from sessions import close_window
from workspace import palette, send, title

from tests.test_daemon import visible


def end_tab(wid, left, *up):
    tab_menu(left)
    x("key", "End", "Up", *up, "Return")
    title(wid, "End session")


def exercise(api, wid):
    def pids():
        return {s["id"]: s["pid"] for s in api.call("list")["sessions"]}

    def output(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    title(wid, "Session 1")
    send("n=14; echo $((n*3))")
    wait("first shell ready", lambda: "\n42\n" in output(1))
    x("key", "ctrl+shift+t")
    title(wid, "Session 2")
    palette(wid, "pane.split_right", "Session 3")
    before = pids()
    assert set(before) == {1, 2, 3}
    # A click just before the new pane is drawn leaves it the keyboard.
    click(700, 400)
    send("echo $((6*8))")
    wait("keys after an early click", lambda: "\n48\n" in output(3))

    end_tab(wid, 260)
    # Enter presses Cancel, which has the keyboard first.
    for cancel, factor in (("Return", 9), ("Escape", 8)):
        x("key", cancel)
        title(wid, "Session 3")
        assert pids() == before
        send(f"echo $((7*{factor}))")
        wait(
            "canceled split still interactive",
            lambda n=7 * factor: f"\n{n}\n" in output(3),
        )
        end_tab(wid, 260)

    x("key", "y")
    title(wid, "Session 1")
    wait("only original shell remains", lambda: pids() == {1: before[1]})
    wait(
        "both split processes exited",
        lambda: all(not Path(f"/proc/{before[sid]}").exists() for sid in (2, 3)),
    )
    send("echo $((n*4))")
    wait("original shell kept its variable", lambda: "\n56\n" in output(1))


def retained_draft():
    plugin("install", ROOT / "plugins/length.chat.lua")
    with serve() as (_, api), window(cli=[*CLI, "run", "length"]) as wid:
        wait("Chat ready", ready)
        x("type", "unsent draft")
        x("key", "ctrl+shift+w")
        title(wid, "Unsaved drafts")
        x("key", "k")
        wait("blank workspace", lambda: x("getwindowname", wid) == "GladTerm")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "w")
        title(wid, "Watching 1")
        take_control()
        title(wid, "Session 1")
        x("key", "ctrl+shift+t")
        title(wid, "Session 2")
        # A surviving tab avoids refreshing Sessions, which also prunes drafts.
        end_tab(wid, 110, "Up")  # Past "Close tabs to the right"
        wait(
            "draft loss warning",
            lambda: count((255, 214, 154), (205, 385, 725, 525)) > 10,
        )
        x("key", "y")
        title(wid, "Session 2")
        assert [s["id"] for s in api.call("list")["sessions"]] == [2]
        close_window(wid)
        wait(
            "window closes without a stale draft warning",
            lambda: not api.call("list")["sessions"][0]["controlled"],
        )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save("native-ui/target/failed-end-tab.png")
                raise
    retained_draft()
