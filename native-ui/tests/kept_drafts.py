"""Keep a local Chat draft through detach, without sharing it with another window."""

import os
import subprocess as sp

from crash import serve, window
from editor import check_draft, keys
from flow import CLI, ROOT, capture, click, screen, wait, x
from forms import paste
from harness import plugin, ready
from sessions import close_window
from workspace import title

from tests.test_daemon import visible


def keep_button():
    image = screen()
    return next(
        (
            (left + 8, y + 8)
            for y in range(410, 580, 3)
            for left in range(220, 720, 4)
            if image.getpixel((left, y)) == (56, 189, 248)
            and image.getpixel((left + 12, y)) == (56, 189, 248)
        ),
        None,
    )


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
        title(wid, "Sessions")
        wait("Chat detached", detached)

    def resumed():
        title(wid, "Session 1")
        wait("Chat ready", ready)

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
    title(wid, "Sessions")
    keys("alt+Delete", "alt+a")
    resumed()
    check_draft(text)

    keys("Right", "x")
    detach()
    keys("Return")
    resumed()
    check_draft(text + "x")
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


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    plugin("install", ROOT / "plugins/length.chat.lua")
    with serve() as (_, api), window(cli=[*CLI, "run", "length"]) as wid:
        exercise(api, wid)
    print(
        "Chat draft restored twice in the original window and retired on session end."
    )
