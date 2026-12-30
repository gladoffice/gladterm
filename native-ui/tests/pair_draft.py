"""Control a paired computer while its connection stalls or ends.

Run with native-ui/tests/run.sh. The host is `gladterm share` on the loopback
address, so this needs no network."""

import os
import signal
import subprocess as sp
from contextlib import contextmanager
from time import sleep

from crash import shell, window
from editor import clipboard, set_clipboard
from flow import CLI, click, wait, x
from hosts import local_service

from pair import ACTION_ROW, open_hosts
from tests.test_daemon import visible

FIELD, SEND = (500, 508), (269, 549)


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


def exercise(api):
    def text():
        return visible(api.call("poll", id=2, after=0, wait=0))

    def draft():
        set_clipboard("-")
        x("key", "ctrl+a", "ctrl+c", "End", "sleep", 0.3)
        return clipboard()

    open_hosts(host, 1)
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

        # Without an answer the text stays, and what follows it too.
        click(*FIELD)
        x("type", "one")
        share.send_signal(signal.SIGSTOP)
        click(*SEND)
        click(*FIELD)
        x("type", " two")
        share.kill()
        wait("released", lambda: not controlled(api))
        sleep(1)
        assert draft() == "one two"

    # The next connection finds the draft. Another page of Settings ends it.
    with control(api):
        click(*FIELD)
        assert draft() == "one two"
        assert "one" not in text()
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
