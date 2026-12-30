"""A copy of a tab opens while an action waits for the input method."""

import fcntl
import json
import os
import signal
import subprocess as sp
from contextlib import contextmanager

from cli import APP, HOME, main
from flow import title, wait, x


@contextmanager
def delay_read(path):
    """Linux breaks the lease as soon as the application tries to open the file."""
    with path.open("r+") as file:
        fcntl.fcntl(file, fcntl.F_SETLEASE, fcntl.F_WRLCK)
        yield lambda: wait(
            f"reader of {path.name}",
            lambda: fcntl.fcntl(file, fcntl.F_GETLEASE) != fcntl.F_WRLCK,
            timeout=5,
        )


def exercise(cli):
    def tabs():
        return [tab["pane"] for tab in cli.json("tab", "list")["tabs"]]

    def duplicate(gesture, *options):
        with delay_read(startup) as started:
            process = sp.Popen(
                [APP, "tab", "duplicate", "--tab", "1", "--json", *options],
                stdout=sp.PIPE,
            )
            started()
            gesture()
            wait(
                "pending input method switch",
                lambda: cli.json("window", "get")["blocked"],
            )
        out, _ = process.communicate(timeout=10)
        assert process.returncode == 0
        return json.loads(out)

    title(cli.wid, "Session 1")
    first = cli.active()
    second = cli.json("tab", "new")["pane"]
    third = cli.json("tab", "new")["pane"]
    assert tabs() == [first, second, third]

    # The pending middle click means the third tab by its position.
    copy = duplicate(lambda: x("mousemove", 415, 28, "click", 2))["pane"]
    assert tabs() == [first, second, third, copy]
    x("key", "Escape")
    title(cli.wid, "Close tab")
    x("key", "Return")
    wait("only the third tab closed", lambda: tabs() == [first, second, copy])

    # A copy with --focus must not take the keyboard from a pending switch.
    new = duplicate(lambda: x("key", "ctrl+alt+2"), "--focus")
    assert not new["active"] and cli.active() == first
    x("key", "Escape")
    wait("switch to the requested tab", lambda: cli.active() == second)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    signal.signal(signal.SIGIO, signal.SIG_IGN)
    startup = HOME / "startup"
    startup.write_text('#!/bin/sh\nexec "$@"\n')
    startup.chmod(0o700)
    os.environ["GLADTERM_STARTUP_EXEC"] = str(startup)
    os.environ["XMODIFIERS"] = "@im=ibus"
    main(exercise, keep=False)
