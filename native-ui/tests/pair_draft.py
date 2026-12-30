"""Control a paired computer while its connection stalls or ends.

Run with native-ui/tests/run.sh. The host is `gladterm share` on the loopback
address, so this needs no network."""

import os
import signal
import subprocess as sp
from contextlib import contextmanager
from time import sleep

import classic
from crash import shell, window
from editor import clipboard, set_clipboard
from flow import CLI, click, count, wait, x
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

    def kept():
        """The line that Settings keeps, by its buttons Copy and Discard."""

        def row():
            for top in range(250, 420):
                if count(classic.CONTROL, (770, top, 920, top + 20)) > 1200:
                    return top + 12

        top = wait("line that was not sent", row)
        set_clipboard("-")
        click(805, top)
        wait("copied line", lambda: clipboard() != "-")
        click(880, top)
        wait("discarded line", lambda: not row())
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
        assert kept() == "one two"

    # Another page of Settings hides the terminal, so it ends the connection.
    with control(api):
        assert "one" not in text()
        click(*FIELD)
        x("type", "three")
        x("key", "ctrl+1")
        wait("another page releases control", lambda: not controlled(api))
        click(100, 424)
        assert kept() == "three"
    print("Drafts survive a stalled and a lost connection to a paired computer.")


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with local_service() as service:
        shell(service)
        shell(service)
        with window(1, cli=[CLI[0]]) as host:
            exercise(service)
