"""Control a paired computer while its connection stalls or ends.

Run with native-ui/tests/run.sh. The host is `gladterm share` on the loopback
address, so this needs no network."""

import os
import signal
import subprocess as sp
from contextlib import contextmanager
from itertools import groupby
from pathlib import Path
from time import sleep

import classic
from crash import shell, window
from editor import clipboard, set_clipboard
from flow import CLI, capture, click, count, double_click, screen, wait, x
from hosts import local_service

from pair import ACTION_ROW, open_hosts
from tests.test_daemon import visible

FIELD, SEND, ENTER = (500, 508), (269, 549), (350, 549)
EDIT = (790, 330)


@contextmanager
def control(api):
    """Join a new share from the open page and control its session 2."""
    command = [CLI[0], "share", "--pipe", "--lan", "127.0.0.1", "--control"]
    with sp.Popen(command, stdin=sp.PIPE, stdout=sp.PIPE, text=True) as share:
        try:
            set_clipboard(share.stdout.readline().strip())
            click(298, ACTION_ROW)
            assert share.stdout.readline() == "connected\n"
            sleep(1)
            click(888, 306)
            sleep(1)
            click(478, ACTION_ROW)
            wait("control", lambda: controlled(api))
            sleep(0.5)
            yield share
        finally:
            share.kill()


def controlled(api):
    return api.call("list")["sessions"][1]["controlled"]


def unsent():
    """The buttons Copy and Discard of the first line that was not sent."""
    image = screen()
    for y in range(ACTION_ROW + 20, 600):
        # Above its label a button is one bar of a single color.
        row = [
            image.getpixel((left, y)) == classic.CONTROL for left in range(image.width)
        ]
        bars, start = [], 0
        for same, run in groupby(row):
            width = len(list(run))
            if same and width > 25:
                bars.append((start + width // 2, y + 10, width))
            start += width
        if len(bars) == 2 and all(width < 120 for *_, width in bars):
            return [bar[:2] for bar in bars]


def exercise(api):
    def text():
        return visible(api.call("poll", id=2, after=0, wait=0))

    def draft():
        set_clipboard("-")
        x("key", "ctrl+a", "ctrl+c", "End", "sleep", 0.3)
        return clipboard()

    # The form of a saved host is open behind Join with code.
    hosts = Path.home() / ".config/gladterm/hosts.json"
    hosts.write_text('[{"target": "lab", "socket": "/run/lab"}]')
    settings = open_hosts(host, 1)
    sleep(0.5)
    click(*EDIT)
    click(462, ACTION_ROW)
    with control(api) as share:
        # The answer to a text confirms nothing that was typed after it.
        click(*FIELD)
        x("type", "abc")
        share.send_signal(signal.SIGSTOP)
        click(*SEND)
        click(*FIELD)
        x("type", "d")
        share.send_signal(signal.SIGCONT)
        wait("sent text", lambda: "$ abc" in text())
        sleep(1)
        click(*SEND)
        wait("the rest", lambda: "$ abcd" in text())
        sleep(1)

        # Without an answer the text stays, and what follows it stays apart.
        click(*FIELD)
        x("type", "one")
        share.send_signal(signal.SIGSTOP)
        click(*SEND)
        click(*FIELD)
        x("type", " two")
        share.kill()
        wait("released", lambda: not controlled(api))
        # Another desktop removes the host. Its form is not on screen, so it must
        # not keep the user here once the lines below are settled.
        hosts.write_text("[]")
        x("windowfocus", "--sync", host, "sleep", 0.3)
        x("windowfocus", "--sync", settings, "sleep", 0.5)
        lines = []
        for _ in range(2):
            copy, discard = wait("a line that was not sent", unsent)
            set_clipboard("-")
            click(*copy)
            lines.append(wait("copied line", lambda: clipboard().strip("-")))
            double_click(*discard)  # The next line comes under the pointer.
        assert lines == ["one", " two"], lines
        assert not unsent()
        x("key", "Escape")
        wait(
            "the hosts again",
            lambda: count(classic.CONTROL, (228, 216, 510, 241)) > 4500,
        )
        click(462, ACTION_ROW)

    # The next connection never finds them in its field, as it can be another
    # computer. Another page of Settings ends it.
    with control(api):
        click(*FIELD)
        assert draft() == "-"

        # Enter answers only the screen that the user saw at the press.
        def send(line):
            click(*FIELD)
            x("type", line)
            sleep(0.6)
            click(*SEND)
            wait(line, lambda: line in text())
            sleep(1.2)

        send("; sleep 9; echo; echo changed")
        click(*ENTER)
        sleep(1.2)
        send("echo no$((1+1))")
        x("mousemove", *ENTER, "mousedown", 1)
        assert "\nchanged" not in text()
        wait("changed screen", lambda: "\nchanged" in text())
        x("sleep", 1.5, "mouseup", 1, "sleep", 1)
        assert "no2" not in text()
        # The reason takes a line above the screen.
        capture("pair-refused")
        click(ENTER[0], ENTER[1] + 30)
        wait("a press on the new screen", lambda: "no2" in text())
        x("key", "ctrl+1")
        wait("another page releases control", lambda: not controlled(api))
    print("Drafts survive a stalled and a lost connection to a paired computer.")


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with local_service() as service:
        shell(service)
        shell(service)
        with window(1, cli=[CLI[0]]) as host:
            exercise(service)
