"""Notifications that a program sends with OSC 99, and the replies it gets.

Then what goes to the desktop, and the three options in Settings."""

import json
import os
import shutil
import subprocess as sp

from cli import HOME, USAGE, main
from cli_events import listen
from cli_notification import DESKTOP, SHOWN, WITHDRAWN, desktop, nothing_shown
from flow import (
    ROOT,
    capture,
    hold_reader,
    notifications_closed,
    open_notifications,
    return_to_main,
    settings_window,
    visible_windows,
    wait,
    x,
)

SETTINGS = HOME / ".config/gladterm/settings.json"
PLAYED = HOME / "played"
# Notes the size of what it plays, and refuses what is no WAV file.
PLAYER = f"""#!/bin/bash
wc -c < "$1" >> {PLAYED}
[[ $(head -c 4 "$1") = RIFF ]]
"""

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
    cli.text("cli", "activate-pane", "--pane-id", first)

    def send(*commands):
        text = "".join(f"\x1b]99;{command}\x1b\\" for command in commands)
        with hold_reader(HOME / "commands") as pipe:
            pipe.write(text)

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
    assert cli.active() == first
    capture("program-notification")

    # Opening it selects the pane and tells the program once.
    open_notifications()
    x("sleep", 1)
    assert len(entries()) == 1, "an open list reads nothing"
    x("key", "Return")
    wait("pane of the program", lambda: cli.active() == pane)
    notifications_closed()
    assert entries() == []
    replies("i=1;", "i=1:p=close;")

    # A newer one replaces the older one, and the program can take it back.
    cli.text("cli", "activate-pane", "--pane-id", first)
    send("i=2;10%")
    wait("10%", lambda: texts() == [("10%", None)])
    send("i=2:c=1;20%")
    wait("20%", lambda: texts() == [("20%", None)])

    # Going to the terminal reads it. The window shows it for the rest of its time.
    cli.text("cli", "activate-pane", "--pane-id", pane)
    wait("read in the terminal", lambda: entries() == [])
    assert received.read_bytes() == b"", "still in the window"
    replies("i=2:p=close;")

    # A critical one stays in the list, even if its terminal is in front. The user
    # empties the list.
    send("i=3:c=1:u=2;Bye")
    wait("Bye", lambda: texts() == [("Bye", None)])
    assert SHOWN.get(timeout=10)["title"].endswith(" · Bye")
    x("sleep", 1)
    assert texts() == [("Bye", None)]
    cli.text("notification", "clear")
    replies("i=3:p=close;")

    # Nobody needs a hint about the terminal in front.
    send("i=4:c=1:o=unfocused;Hidden", "i=5:c=1:o=invisible;Hidden")
    replies("i=4:p=close;", "i=5:p=close;")
    assert texts() == []
    cli.text("cli", "activate-pane", "--pane-id", first)
    send("i=6:u=2:o=invisible;Now")
    wait("a tab in the background", lambda: texts() == [("Now", None)])
    assert SHOWN.get(timeout=10)["title"].endswith(" · Now")

    # Going to the terminal does not read a critical one. The program takes it back.
    cli.text("cli", "activate-pane", "--pane-id", pane)
    x("sleep", 1)
    assert texts() == [("Now", None)]
    send("i=6:p=close;")
    wait("nothing new", lambda: texts() == [])
    cli.text("cli", "activate-pane", "--pane-id", first)

    # Nothing pops up for a muted terminal, and nothing is listed.
    cli.text("notification", "mute", "--pane", pane)
    with listen("notification.added", "--text") as events:
        send("i=7;Quiet")
        assert events.next("notification.added")["text"] == "Quiet"
    assert texts() == []
    cli.text("notification", "unmute", "--pane", pane)

    # A card in front of the user is enough for a normal message.
    cli.text("cli", "activate-pane", "--pane-id", pane)
    with listen("notification.added", "--text") as events:
        send("i=8;In front")
        assert events.next("notification.added")["text"] == "In front"
    assert texts() == []

    # The service forgets it with the card, even if the program wants no report.
    def alive():
        send("i=q:p=alive;")
        wait("an answer", lambda: received.read_bytes().endswith(b"\x1b\\"))
        answer = received.read_bytes()
        received.write_bytes(b"")
        head = b"\x1b]99;i=q:p=alive;"
        assert answer.startswith(head) and answer.count(b"\x1b]") == 1, answer
        return answer[len(head) : -2]

    assert alive() == b"8"
    wait("none is alive", lambda: alive() == b"")
    cli.text("cli", "activate-pane", "--pane-id", first)

    cli.text("notification", "clear")
    sessions_on_the_desktop(cli, entries)
    sounds(cli, send, first, pane)
    settings_page(cli)
    another_window(cli, send, replies, tab)


class Agent:
    """A session that reports the events of Claude Code."""

    def __init__(self, cli):
        known = set(HOME.rglob("events-*/events.jsonl"))
        self.id = cli.api.call(
            "spawn",
            argv=["/bin/bash", "--norc", "-i"],
            events="claude",
            cwd=str(HOME),
            cols=80,
            rows=24,
        )["id"]
        (self.log,) = set(HOME.rglob("events-*/events.jsonl")) - known

    def report(self, *events):
        with self.log.open("a") as out:
            out.writelines(json.dumps(event) + "\n" for event in events)

    def ask(self):
        question = {"event": "tool", "phase": "PermissionRequest", "name": "Read"}
        self.report({"event": "submitted"}, question)

    def finish(self):
        self.report({"event": "submitted"}, {"event": "hook", "name": "Stop"})


def leave():
    """Another program has the keyboard. Xvfb has no window for that."""
    root = sp.check_output(["xwininfo", "-root"], text=True)
    x("windowfocus", root.split("Window id: ")[1].split()[0], "sleep", 0.5)


def sessions_on_the_desktop(cli, entries):
    def gone(shown):
        wait("withdrawn", lambda: shown["id"] in WITHDRAWN)

    def listed(session):
        return any(entry["session"] == session for entry in entries())

    # While the user looks at GladTerm, the list is enough.
    agent = Agent(cli)
    agent.ask()
    wait("the question", lambda: listed(agent.id))
    nothing_shown()

    leave()
    agent.finish()
    done = SHOWN.get(timeout=20)
    assert done["title"] == f"Claude Code · {agent.id}"
    assert done["body"] == "Completed · ~" and not done["transient"], done

    # The next one takes the place of the last, and reading it removes it.
    agent.ask()
    asks = SHOWN.get(timeout=20)
    assert asks["body"] == "Approval requested · ~", asks
    gone(done)
    assert asks["id"] not in WITHDRAWN
    cli.text("notification", "mark-read")
    gone(asks)

    # Closing a shell is no news, unless something went wrong.
    for command, failed in ("exit", False), ("exit 3", True):
        shell = cli.api.call(
            "spawn", argv=["/bin/bash", "--norc", "-i"], cwd=str(HOME), cols=80, rows=24
        )["id"]
        x("sleep", 6)
        cli.api.call("input", id=shell, data=list(f"{command}\r".encode()))
        if failed:
            ended = SHOWN.get(timeout=20)
            assert ended["title"].endswith(f" · {shell}"), ended
            assert ended["body"].startswith("Exited"), ended
        else:
            wait("the end of the shell", lambda shell=shell: listed(shell))
            nothing_shown()

    # Many at once become one, which leaves when the user comes back.
    agents = [Agent(cli) for _ in range(4)]
    for other in agents:
        other.ask()
    many = SHOWN.get(timeout=20)
    assert many["title"] == "4 new notifications", many
    nothing_shown()
    x("windowfocus", "--sync", cli.wid)
    gone(many)
    cli.text("notification", "clear")

    # Off means no popup anywhere. The list still gets everything.
    cli.text("settings", "set", "popup_notifications=false")
    leave()
    agent.finish()
    wait("the list", lambda: listed(agent.id))
    send = ("notification", "show", "Hidden", "--urgency", "critical")
    added = cli.json(*send)
    assert not added["window"] and not added["system"]
    assert entries()[0]["title"] == "Hidden"
    nothing_shown()
    cli.text("notification", "clear")

    # Without the badge nothing stays in the list of the desktop.
    cli.text("settings", "set", "popup_notifications=true", "notification_badge=false")
    agent.ask()
    assert SHOWN.get(timeout=20)["transient"]
    cli.text("settings", "reset", "notification_badge")
    cli.text("notification", "clear")

    # A click goes to the terminal, as in the list.
    (DESKTOP / "click").touch()
    agent.finish()
    assert SHOWN.get(timeout=20)["body"] == "Completed · ~"

    def session():
        panes = cli.json("pane", "list")["panes"]
        return next(pane["session"] for pane in panes if pane["active"])

    wait("the terminal of the notification", lambda: session() == agent.id)
    x("windowfocus", "--sync", cli.wid)
    cli.text("notification", "clear")


def played():
    return PLAYED.read_text().split() if PLAYED.exists() else []


def size(name):
    return str((ROOT / f"assets/sounds/{name}.wav").stat().st_size)


def sounds(cli, send, first, pane):
    assert set(played()) == {size("marimba")}, "the sound is on by default"
    cli.text("settings", "set", "notification_sound=off")
    PLAYED.unlink()
    send("i=9;Silent")
    x("sleep", 1.5)
    assert played() == []
    cli.fails(USAGE, "settings", "set", "notification_sound=bell.wav")
    # Popups and sound do not depend on each other.
    cli.text("settings", "set", "notification_sound=chime", "popup_notifications=false")
    assert played() == [], "changing the setting elsewhere plays nothing"
    cli.text("cli", "activate-pane", "--pane-id", first)

    # One sound for those that arrive together.
    send("i=10;One", "i=11;Two", "i=12;Three")
    wait("the sound", lambda: played() == [size("chime")])
    x("sleep", 1.5)
    assert played() == [size("chime")]

    # None for a muted session or for the terminal in front.
    cli.text("notification", "mute", "--pane", pane)
    send("i=13;Muted")
    x("sleep", 1.5)
    cli.text("notification", "unmute", "--pane", pane)
    cli.text("cli", "activate-pane", "--pane-id", pane)
    # Without pop-ups only the list can show the last one.
    send("i=14;Seen")
    x("sleep", 1.5)
    listed = cli.json("notification", "list")["notifications"]
    assert listed[0]["title"] == "Seen"
    assert played() == [size("chime")]
    cli.text("cli", "activate-pane", "--pane-id", first)

    # A file of the user, and an agent whose terminal is not in view.
    own = HOME / "own sound"
    shutil.copyfile(ROOT / "native-ui/tests/sound.mp3", own)
    cli.text("settings", "set", f"notification_sound={own}")
    decoded = str(44 + 2 * 17640)  # 0.4 seconds, 16 bits, one channel.
    # Saving makes the copy that notifications play, so the file may go.
    state = HOME / ".local/state/gladterm"
    copies = lambda: list(state.glob("notification-sounds-*/*.wav"))
    wait("the copy", lambda: len(copies()) == 1, timeout=20)
    own.unlink()
    Agent(cli).ask()
    wait("the own sound", lambda: played() == [size("chime"), decoded], timeout=20)
    x("sleep", 1.5)
    Agent(cli).ask()
    heard = [size("chime"), decoded, decoded]
    wait("the same sound", lambda: played() == heard, timeout=20)
    # Some players would take any file for raw sound.
    own.write_bytes(bytes(4096))
    x("sleep", 1.5)
    Agent(cli).ask()
    x("sleep", 6)
    assert played() == heard
    cli.text("settings", "reset", "notification_sound", "popup_notifications")
    wait("no copy", lambda: not copies())
    PLAYED.unlink()


def settings_page(cli):
    """Choosing a sound plays it, and so does the button beside it."""
    # The former name of the page Tools & Notifications.
    cli.text("settings", "open", "notifications", "--focus")
    child = settings_window(cli.wid)
    x("key", "Tab", "Tab", "Tab", "Return", "sleep", 0.3, "key", "Down", "Return")
    # Chime comes after Marimba, the default.
    wait("the chosen sound", lambda: played() == [size("chime")])
    x("key", "Tab", "Return")
    wait("the button", lambda: played() == [size("chime")] * 2)
    capture("notification-settings")
    x("windowfocus", "--sync", child, "key", "ctrl+s")
    return_to_main(cli.wid)
    assert json.loads(SETTINGS.read_text())["notification_sound"] == "chime"


def another_window(cli, send, replies, tab):
    """Messages go along when their tab moves, and still lead to it."""
    pane, session = tab["pane"], tab["session"]

    def titles(window):
        entries = cli.json("notification", "list", "--window", window)["notifications"]
        return [(entry["title"], entry["pane"]) for entry in entries]

    def active():
        shown = cli.json("pane", "list", "--window", other)["panes"]
        return next(entry["pane"] for entry in shown if entry["active"])

    cli.text("notification", "clear")
    cli.text("notification", "show", "Stays")
    cli.text("notification", "show", "Of a script", "--pane", pane)
    # A critical one stays in the list until the user opens it.
    send("i=20:a=report:c=1:u=2;Of a program")
    wait("the message", lambda: ("Of a program", pane) in titles(cli.window))

    # The other window already watches the same terminal.
    other = cli.json("window", "new", "--window", cli.window)["window"]
    attach = ("tab", "new", "--window", other, "--attach", session)
    watcher = cli.json(*attach, "--watch")["pane"]
    move = ("pane", "move", "--window", cli.window, "--pane", pane)
    moved = cli.json(*move, "--to-window", other)["pane"]
    assert moved != watcher
    assert [title for title, _ in titles(cli.window)] == ["Stays"]
    assert titles(other) == [("Of a program", moved), ("Of a script", moved)]
    cli.text("pane", "focus", "--window", other, "--pane", watcher)
    wait("the watcher", lambda: active() == watcher)
    child = next(w for w in visible_windows(cli.wid) if w != cli.wid)
    x("windowfocus", "--sync", child, "sleep", 0.5)
    x("key", "ctrl+shift+m", "sleep", 0.5, "key", "Return")
    wait("only the other one", lambda: titles(other) == [("Of a script", moved)])
    wait("the terminal of the message", lambda: active() == moved)
    replies("i=20;", "i=20:p=close;")


if __name__ == "__main__":
    player = HOME / "bin/pw-play"
    player.parent.mkdir()
    player.write_text(PLAYER)
    player.chmod(0o755)
    os.environ["PATH"] = f"{player.parent}:{os.environ['PATH']}"
    with desktop():
        main(exercise)
