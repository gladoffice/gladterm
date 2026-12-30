"""Delay real session starts and settings reads on the private X11 desktop."""

import fcntl
import json
import os
import signal
import subprocess as sp
from contextlib import contextmanager

from cli import APP, HOME, main
from flow import title, wait, window_name, x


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
            wait("pending input method switch", lambda: cli.json("window", "get")["blocked"])
        out, _ = process.communicate(timeout=10)
        assert process.returncode == 0
        return json.loads(out)

    title(cli.wid, "Session 1")
    first = cli.active()
    second = cli.json("tab", "new")["pane"]
    third = cli.json("tab", "new")["pane"]
    assert tabs() == [first, second, third]

    # The pending middle click must follow the third tab past the new copy.
    result = duplicate(lambda: x("mousemove", 415, 28, "click", 2))
    copy, copy_session = result["pane"], result["session"]
    assert tabs() == [first, copy, second, third]
    x("key", "Escape")
    title(cli.wid, "Close tab")
    x("key", "Return")
    wait("only the third tab detached", lambda: tabs() == [first, copy, second])

    # The new tab must not take the keyboard from a pending input-method switch.
    new = duplicate(lambda: x("key", "ctrl+alt+2"), "--focus")
    assert not new["active"] and cli.active() == first
    x("key", "Escape")
    wait("switch to the requested pane", lambda: cli.active() == copy)

    # Keep running and remember. The window must redraw before storage responds.
    x("key", "ctrl+shift+w", "Escape")
    title(cli.wid, "Close tab")
    x("key", "Tab", "Tab", "space", "Left", "Left")
    settings = HOME / ".config/gladterm/settings.json"
    with delay_read(settings) as reading:
        x("key", "Return")
        reading()
        wait(
            "window redraws while saving",
            lambda: window_name(cli.wid) == "GladTerm · Closing",
            timeout=3,
        )
        assert any(
            s["id"] == copy_session and s["controlled"]
            for s in cli.api.call("list")["sessions"]
        )
    wait("detach after save", lambda: copy not in tabs())
    assert json.loads(settings.read_text())["close_tab"] == "keep"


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
