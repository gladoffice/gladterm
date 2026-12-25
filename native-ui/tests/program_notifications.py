"""Notifications that a program sends with OSC 99, and the replies it gets."""

import os

from cli import HOME, main
from flow import capture, notifications_window, return_to_main, wait, x

# Writes what the test puts into a pipe and keeps everything that it receives.
PROGRAM = """
import os, select, tty
tty.setraw(0)
commands = os.open("commands", os.O_RDWR)
received = open("received", "ab", 0)
while True:
    for fd in select.select([0, commands], [], [])[0]:
        data = os.read(fd, 65536)
        received.write(data) if fd == 0 else os.write(1, data)
"""


def exercise(cli):
    os.mkfifo(HOME / "commands")
    program = HOME / "program.py"
    program.write_text(PROGRAM)
    first = cli.active()
    tab = cli.json("tab", "new", "--", "/usr/bin/python3", program)
    pane, session = tab["pane"], tab["session"]
    received = HOME / "received"
    wait("the program", received.exists)
    cli.text("cli", "activate-pane", "--pane-id", pane)

    def send(*commands):
        text = "".join(f"\x1b]99;{command}\x1b\\" for command in commands)
        (HOME / "commands").write_bytes(text.encode())

    def replies(*texts):
        expected = "".join(f"\x1b]99;{text}\x1b\\" for text in texts).encode()
        try:
            wait("replies", lambda: received.read_bytes() == expected)
        except AssertionError as error:
            raise AssertionError(received.read_bytes()) from error
        received.write_bytes(b"")

    def entries():
        return cli.json("notification", "list")["notifications"]

    def texts():
        return [(entry["title"], entry["text"]) for entry in entries()]

    # Chunks, a question about the terminal, and a program without wishes.
    send("i=q:p=?;", "i=1:d=0:a=report:c=1;Allow ", "i=1:p=body:e=1;Mm9mNDA=")
    replies("i=q:p=?;a=focus,report:c=1:o=always,unfocused,invisible:"
            "p=title,body,close,alive,?:u=0,1,2")  # fmt: skip
    wait("the notification", lambda: texts() == [("Allow", "2of40")])
    (entry,) = entries()
    assert (entry["from"], entry["session"], entry["pane"]) == (
        "terminal",
        session,
        pane,
    )
    assert cli.active() == pane
    capture("program-notification")

    # Opening it selects the pane and tells the program once.
    cli.text("cli", "activate-pane", "--pane-id", first)
    x("key", "ctrl+shift+m")
    child = notifications_window(cli.wid)
    x("sleep", 1)
    assert not entries()[0]["read"], "an open Notifications window reads nothing"
    x("key", "Down", "Return")
    wait("pane of the program", lambda: cli.active() == pane)
    x("windowfocus", "--sync", child, "key", "Escape")
    return_to_main(cli.wid)
    assert entries()[0]["read"]
    replies("i=1;", "i=1:p=close;")

    # A newer one replaces the older one, and the program can take it back.
    send("i=2;10%")
    wait("10%", lambda: texts()[0] == ("10%", None))
    send("i=2;20%")
    wait("20%", lambda: texts()[0] == ("20%", None))
    assert len(texts()) == 2
    send("i=2:p=close;")
    wait("nothing new", lambda: len(texts()) == 1)

    # The user empties the list.
    send("i=3:c=1;Bye")
    wait("Bye", lambda: texts()[0] == ("Bye", None))
    cli.text("notification", "clear")
    replies("i=3:p=close;")

    # Nobody needs a hint about the terminal in front.
    send("i=4:c=1:o=unfocused;Hidden", "i=5:c=1:o=invisible;Hidden")
    replies("i=4:p=close;", "i=5:p=close;")
    assert texts() == []
    cli.text("cli", "activate-pane", "--pane-id", first)
    send("i=6:o=invisible;Now")
    wait("a tab in the background", lambda: texts() == [("Now", None)])

    # Looking at the terminal is enough to read what its program said.
    assert not entries()[0]["read"]
    cli.text("cli", "activate-pane", "--pane-id", pane)
    wait("read in the terminal", lambda: entries()[0]["read"])
    cli.text("cli", "activate-pane", "--pane-id", first)

    # Nothing pops up for a muted terminal.
    cli.text("notification", "mute", "--pane", pane)
    send("i=7;Quiet")
    wait("Quiet", lambda: texts()[0] == ("Quiet", None))
    assert entries()[0]["read"]


if __name__ == "__main__":
    main(exercise)
