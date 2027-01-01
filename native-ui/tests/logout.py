"""Unsaved work holds back a logout in GNOME, and nothing else does."""

import json
import os
import subprocess as sp
import sys
from contextlib import contextmanager

from cli import HOME, main
from flow import ROOT, return_to_main, settings_window, wait, x
from tools import BUS
from unsaved_work import edit

SESSION = HOME / "session"
UNSAVED = [["gladterm", "Unsaved changes", 1]]


@contextmanager
def session():
    """The session manager of GNOME on a private bus."""
    SESSION.mkdir()
    config = SESSION / "bus.conf"
    config.write_text(BUS.format(SESSION))
    with sp.Popen(
        ["dbus-daemon", "--nofork", "--print-address", f"--config-file={config}"],
        stdout=sp.PIPE,
        text=True,
    ) as bus:
        try:
            os.environ["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
            fake = ROOT / "native-ui/tests/fake_session.py"
            with sp.Popen([sys.executable, fake, SESSION]) as service:
                try:
                    wait("session manager", (SESSION / "held").exists)
                    yield
                finally:
                    service.terminate()
        finally:
            bus.terminate()


def held():
    return json.loads((SESSION / "held").read_text())


def exercise(cli):
    here = ("--window", cli.window)
    file = HOME / "notes.txt"
    file.write_text("old\n")
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")
    cli.json("file", "open", file, "--keep", *here)
    x("sleep", 2)
    assert held() == [], "Nothing is unsaved"
    edit(cli, file, cli.window)
    wait("an edited file", lambda: held() == UNSAVED)
    cli.json("editor", "save", file, *here)
    wait("the saved file", lambda: held() == [])

    # Another window has the same document and then closes.
    other = cli.json("window", "new", *here)["window"]
    cli.json("file", "open", file, "--keep", "--window", other)
    cli.json("editor", "replace", "new", "newer", "--file", file, "--window", other)
    wait("a file in two windows", lambda: held() == UNSAVED)
    cli.text("window", "close", "--keep", "--window", other)
    x("sleep", 2)
    assert held() == UNSAVED
    cli.text("tab", "close", "--discard", "--pane", editor["pane"], *here)
    wait("the discarded file", lambda: held() == [])

    cli.text("settings", "open", "hosts", *here)
    settings_window(cli.wid, "GladTerm · Hosts")
    x("type", "unfinished")
    wait("an edit in Settings", lambda: held() == UNSAVED)
    x("key", "ctrl+a", "BackSpace")
    wait("no edit in Settings", lambda: held() == [])
    x("key", "Escape")
    return_to_main(cli.wid)


if __name__ == "__main__":
    with session():
        main(exercise)
