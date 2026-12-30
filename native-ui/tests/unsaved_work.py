"""Nothing unsaved goes without an answer, also if it changes behind a question."""

import os
from pathlib import Path

from cli import FAILED, HOME, main
from editor import check_kept_draft, keys
from flow import settings_window, title, wait, x
from sessions import close_window

WORK = HOME.resolve() / "work"
GATE = HOME / "gate"

# A host that does not answer until the test lets the connection fail.
SSH = f"""#!/bin/sh
while [ ! -e '{GATE}' ]; do sleep 0.1; done
exit 255
"""


def edit(cli, file, window):
    """Change a file in the Editor of a window, but not on the disk."""
    here = ("--window", window)
    cli.json("file", "open", file, "--keep", *here)
    cli.json("editor", "show", file, "--focus", *here)
    cli.text("pane", "focus", "--pane", 1, *here)
    cli.json("editor", "replace", "old", "new", "--file", file, *here)


def exercise(cli):
    WORK.mkdir()
    another_document(cli)
    shared_document(cli)
    host_form(cli)
    last_window(cli)


def another_document(cli):
    """A command shows another file while the question about one is open."""
    here = ("--window", cli.window)
    a, b = WORK / "a.txt", WORK / "b.txt"
    for file in (a, b):
        file.write_text("old\n")
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")
    for file in (a, b):
        edit(cli, file, cli.window)
    cli.json("editor", "show", a, "--focus", *here)
    keys("ctrl+shift+w")
    title(cli.wid, "Unsaved changes")
    cli.json("editor", "show", b, *here)
    keys("Return")
    wait("the file in the question saved", lambda: a.read_text() == "new\n")
    x("sleep", 0.3)
    # Now it asks about the other one.
    title(cli.wid, "Unsaved changes")
    assert b.read_text() == "old\n"
    keys("Escape")
    assert cli.json("editor", "show", b, *here)["unsaved"]
    cli.text("tab", "close", "--discard", "--pane", editor["pane"], *here)


def shared_document(cli):
    """The other window with the file closes behind the question of this one."""
    file = WORK / "shared.txt"
    file.write_text("old\n")
    other = cli.json("window", "new", "--window", cli.window)["window"]
    edit(cli, file, cli.window)
    cli.json("file", "open", file, "--keep", "--window", other)
    cli.json("editor", "show", file, "--focus", "--window", other)
    wait(
        "edits in both windows",
        lambda: cli.json("editor", "show", file, "--window", other)["unsaved"],
    )
    x("windowfocus", "--sync", cli.wid)
    close_window(cli.wid)
    title(cli.wid, "Close window")
    cli.text("window", "close", "--keep", "--window", other)
    keys("Return")  # Keep running
    title(cli.wid, "Unsaved changes")
    keys("Escape")
    here = ("--window", cli.window)
    assert cli.json("editor", "show", file, *here)["unsaved"]
    cli.json("editor", "revert", file, "--discard", *here)


def host_form(cli):
    """A failed connection and a restart leave a host that is being entered."""
    here = ("--window", cli.window)

    def hosts():
        cli.text("settings", "open", "hosts", *here)
        return settings_window(cli.wid, "GladTerm · Hosts")

    hosts()
    x("type", "slow")
    x("key", "Return", "Return")
    wait("connection", lambda: cli.json("window", "get", *here)["blocked"])
    other = cli.json("window", "new", *here)["window"]
    cli.text("settings", "open", "hosts", "--window", other)
    settings_window(cli.wid, "GladTerm · Hosts")
    x("type", "unfinished")
    GATE.touch()
    wait("failure", lambda: not cli.json("window", "get", *here)["blocked"])
    x("sleep", 0.5)
    settings_window(cli.wid, "GladTerm · Hosts")
    check_kept_draft("unfinished")
    assert "edits" in cli.fails(FAILED, "restart", "window", *here)
    x("key", "Escape")
    cli.text("window", "close", "--keep", "--window", other)


def last_window(cli):
    """The window takes no more text once the command that closes it answered."""
    file = WORK / "late.txt"
    file.write_text("old\n")
    here = ("--window", cli.window)
    cli.json("file", "open", file, "--keep", *here)
    cli.json("editor", "show", file, "--focus", *here)
    cli.text("window", "close", "--keep", *here)
    late = cli.result("editor", "insert", "late", "--file", file, *here)
    assert late.returncode, late.stdout


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    programs = Path.home() / "bin"
    programs.mkdir()
    (programs / "ssh").write_text(SSH)
    (programs / "ssh").chmod(0o700)
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise, keep=False)
