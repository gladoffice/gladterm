"""gladterm notification in a real window."""

import json
import os
import re
import subprocess as sp
import sys
from contextlib import contextmanager
from pathlib import Path
from queue import Empty, Queue
from threading import Thread

from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import (
    ROOT,
    capture,
    clear_all,
    click_notification,
    notifications_closed,
    notifications_panel,
    open_notifications,
    visible_windows,
    wait,
    x,
)
from tools import BUS

DESKTOP = HOME / "desktop"
SHOWN = Queue()
WITHDRAWN = set()


@contextmanager
def desktop():
    """Notifications of a desktop on a private bus. SHOWN gets each of them,
    WITHDRAWN the number of each that GladTerm takes back."""
    DESKTOP.mkdir()
    config = DESKTOP / "bus.conf"
    config.write_text(BUS.format(DESKTOP))
    with sp.Popen(
        ["dbus-daemon", "--nofork", "--print-address", f"--config-file={config}"],
        stdout=sp.PIPE,
        text=True,
    ) as bus:
        try:
            os.environ["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
            with sp.Popen(
                [
                    sys.executable,
                    ROOT / "native-ui/tests/fake_notifications.py",
                    DESKTOP,
                ],
                stdout=sp.PIPE,
                text=True,
            ) as service:
                try:
                    assert service.stdout.readline() == "ready\n"

                    def read():
                        for line in service.stdout:
                            event = json.loads(line)
                            if "withdrawn" in event:
                                WITHDRAWN.add(event["withdrawn"])
                            else:
                                SHOWN.put(event)

                    Thread(target=read, daemon=True).start()
                    yield
                finally:
                    service.terminate()
        finally:
            bus.terminate()


def nothing_shown():
    try:
        raise AssertionError(SHOWN.get(timeout=1))
    except Empty:
        pass


def withdrawals(cli, first, second):
    """What the user has seen or removed leaves the desktop too."""

    def show(title):
        args = ("--pane", first, "--urgency", "critical")
        entry = cli.json("notification", "show", title, *args)["id"]
        return entry, SHOWN.get(timeout=10)["id"]

    def gone(shown):
        wait("withdrawn", lambda: shown in WITHDRAWN)

    assert cli.active() == second
    read, on_desktop = show("Read")
    kept, also_on_desktop = show("Kept")
    cli.text("notification", "mark-read", read)
    gone(on_desktop)
    assert also_on_desktop not in WITHDRAWN
    cli.text("notification", "clear", kept)
    gone(also_on_desktop)

    # The terminal shows nothing of this message, so the list keeps it.
    kept, on_desktop = show("Look")
    cli.text("cli", "activate-pane", "--pane-id", first)
    gone(on_desktop)
    entries = cli.json("notification", "list")["notifications"]
    assert kept in [entry["id"] for entry in entries]
    cli.text("cli", "activate-pane", "--pane-id", second)
    cli.text("notification", "clear")


def permission(cli, agent):
    """The question of a window in the background, until it has an answer."""
    other = x("getwindowfocus")
    assert other != cli.wid
    rules(layout="ask")
    ask = ("pane", "list", "--window", cli.window, "--json")
    # A click shows the window that asks and answers nothing.
    (DESKTOP / "click").touch()
    with raises(cli.wid):
        base = agent.start(*ask)
    SHOWN.get(timeout=10)
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid, "sleep", 1)
    assert not Path(f"{base}.code").exists()
    x("key", "ctrl+alt+g", "Return")
    assert agent.finish(base)[0] == DENIED
    x("windowfocus", "--sync", other, "sleep", 0.5)

    base = agent.start(*ask)
    shown = SHOWN.get(timeout=10)
    assert shown["title"] == "An agent asks for permission"
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid, "sleep", 1)
    assert shown["id"] not in WITHDRAWN
    x("key", "ctrl+alt+g", "Return")
    assert agent.finish(base)[0] == DENIED
    wait("withdrawn", lambda: shown["id"] in WITHDRAWN)


@contextmanager
def raises(wid):
    """Xvfb has no window manager. Look for the request to activate the window."""
    log = HOME / "requests"
    with (
        log.open("w") as out,
        sp.Popen(
            ["stdbuf", "-oL", "xev", "-root", "-event", "substructure"], stdout=out
        ) as requests,
    ):
        try:
            x("sleep", 0.5)
            yield
            wanted = rf"ClientMessage .* window {int(wid):#x},\n.*_NET_ACTIVE_WINDOW"
            wait("window activated", lambda: re.search(wanted, log.read_text()))
        finally:
            requests.terminate()


def notifications_of_another_window(cli, sender, pane):
    """Each main window has a list of its own and opens no other window for it."""
    added = cli.json("notification", "show", "First window", "--urgency", "low")["id"]
    opened = cli.json("window", "new", "--window", cli.window)
    second = opened["window"]
    child = wait(
        "second window",
        lambda: next((v for v in visible_windows(cli.wid) if v != cli.wid), None),
    )

    def listed(window):
        found = cli.json("notification", "list", "--window", window)["notifications"]
        return [entry["id"] for entry in found]

    assert added in listed(cli.window) and added not in listed(second)

    # The pane of a muted sender is in the first window only.
    quiet = Agent(cli.api, "gemini")
    pane = cli.json("tab", "new", "--attach", quiet.session, "--window", cli.window)[
        "pane"
    ]
    here = ("--pane", pane, "--window", cli.window)
    cli.text("notification", "mute", *here)
    show = ("notification", "show", "Quiet", "--window", second, "--json")
    code, out, error = quiet.run(*show)
    assert code == 0, error
    out = json.loads(out)
    assert not out["window"] and out["id"] not in listed(second)
    cli.text("notification", "unmute", *here)

    x("windowfocus", "--sync", child)
    with raises(cli.wid):
        cli.text("notification", "open", "--window", cli.window, "--focus")
    assert len(visible_windows(cli.wid)) == 2
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid)
    wait("list of the first window", notifications_panel)
    x("key", "Escape")
    notifications_closed()
    cli.text("notification", "clear", "--window", cli.window)
    x("windowfocus", "--sync", child)


def exercise(cli):
    def entries():
        return cli.json("notification", "list")["notifications"]

    first = cli.active()
    x("key", "ctrl+shift+t")
    wait("second tab", lambda: cli.active() != first)
    second = cli.active()

    # The user sends one for the first pane. It takes neither focus nor tab.
    added = cli.json("notification", "show", "Tests failed", "2 of 40", "--pane", first)
    assert added["window"] and not added["system"]
    assert cli.active() == second
    (entry,) = entries()
    assert entry["id"] == added["id"] and "read" not in entry
    assert (entry["title"], entry["text"]) == ("Tests failed", "2 of 40")
    assert entry["from"] is None and entry["pane"] == first
    head, row = cli.text("notification", "list").splitlines()
    assert head.split()[0] == "ID" and row.split()[0] == str(entry["id"])

    changed = cli.json("notification", "mark-read", entry["id"])
    assert changed == {"notifications": [entry["id"]]} and entries() == []
    cli.text("notification", "show", "Of the user", "--pane", first)
    extra = cli.json("notification", "show", "Extra", "--pane", first)["id"]
    # One that has left the list does not stop the others.
    changed = cli.json("notification", "clear", entry["id"], extra)
    assert changed == {"notifications": [extra]}
    (entry,) = entries()
    cli.fails(MISSING, "notification", "mark-read", 999999)
    cli.fails(MISSING, "notification", "show", "Lost", "--pane", 999)
    cli.fails(USAGE, "notification", "show", "two\nlines")
    cli.fails(USAGE, "notification", "show", "x" * 81)
    cli.fails(USAGE, "notification", "show", "x", "--urgency", "extreme")

    # An agent cannot hide who it is, or remove what others sent.
    agent = Agent(cli.api)
    rules(manage="deny")
    code, out, error = agent.run("notification", "show", "Allow this?", "--pane", first)
    assert code == 0, error
    own = int(out)
    sent = next(entry for entry in entries() if entry["id"] == own)
    assert sent["from"] == "claude"
    assert agent.run("notification", "clear", entry["id"])[0] == DENIED
    assert agent.run("notification", "mute", "--pane", first)[0] == DENIED
    assert agent.run("notification", "clear", own)[0] == 0
    assert [e["id"] for e in entries()] == [entry["id"]]
    codes = [agent.run("notification", "show", f"Step {i}")[0] for i in range(12)]
    assert codes[-1] == FAILED and codes.count(0) == 9, codes

    cli.text("notification", "clear")
    assert entries() == []

    # Nothing of a muted agent pops up, and the list stays empty.
    codex = Agent(cli.api, "codex")
    tab = cli.json("tab", "new", "--attach", codex.session)
    cli.text("notification", "mute", "--pane", tab["pane"])
    assert cli.json("notification", "list")["muted"] == [codex.session]
    send = ("notification", "show", "Quiet", "--urgency", "critical", "--json")
    code, out, error = codex.run(*send)
    assert code == 0, error
    quiet = json.loads(out)
    assert not quiet["window"] and not quiet["system"]
    assert entries() == []
    cli.text("notification", "unmute", "--pane", tab["pane"])
    assert cli.json("notification", "list")["muted"] == []
    nothing_shown()

    # The desktop names the sender and gets no markup. A click selects the pane.
    code, out, error = codex.run(
        *("notification", "show", "Done", "<b>1 & 2</b>", "--pane", first),
        *("--urgency", "critical", "--json"),
    )
    assert code == 0 and json.loads(out)["system"], error
    capture("notification")
    shown = SHOWN.get(timeout=10)
    assert shown["title"].startswith("Codex") and shown["title"].endswith(" · Done")
    assert shown["body"] == "&lt;b&gt;1 &amp; 2&lt;/b&gt;"
    assert cli.active() == second
    (DESKTOP / "click").touch()
    cli.text("notification", "show", "Go", "--pane", first, "--urgency", "critical")
    wait("pane of the clicked notification", lambda: cli.active() == first)
    assert SHOWN.get(timeout=10)["title"].endswith(" · Go")
    cli.text("cli", "activate-pane", "--pane-id", second)
    cli.text("notification", "clear")
    withdrawals(cli, first, second)

    # A question of an agent arrives while the list is closed.
    asking = cli.api.call(
        "spawn",
        argv=["/bin/bash", "--norc", "-i"],
        events="claude",
        cwd=str(HOME),
        cols=80,
        rows=24,
    )["id"]
    log = next(HOME.rglob("events-*/events.jsonl"))
    question = {"event": "tool", "phase": "PermissionRequest"}
    with log.open("a") as out:
        for event in ({"event": "submitted"}, question | {"name": "AskUserQuestion"}):
            print(json.dumps(event), file=out)

    def asked():
        return any(
            (entry["session"], entry["status"]) == (asking, "approval")
            for entry in entries()
        )

    wait("notification while the list is closed", asked)

    # Without --focus it does not take the keyboard from a menu.
    x("key", "ctrl+alt+shift+n", "sleep", 0.5)
    cli.fails(FAILED, "notification", "open")
    assert notifications_panel() is None
    x("key", "Escape")

    # Without --focus the keyboard stays in the terminal, whose next key closes the
    # list.
    cli.text("notification", "show", "Look here", "--pane", first, "--urgency", "low")
    cli.text("notification", "open")
    wait("list without the keyboard", notifications_panel)
    x("type", "echo typed-$((6*7))")
    notifications_closed()
    x("key", "Return")
    typed = ("terminal", "read", "--pane", second)
    wait("typing reaches the terminal", lambda: "typed-42" in cli.text(*typed))

    # A click selects the pane and removes the row. The other one stays.
    cli.text("notification", "open", "--focus")
    panel = wait("list", notifications_panel)
    x("sleep", 1)
    look, waiting = entries()
    assert (look["title"], waiting["session"]) == ("Look here", asking), "still there"
    assert cli.active() == second and visible_windows(cli.wid) == [cli.wid]
    capture("notifications-message")
    click_notification(panel)
    wait("pane of the message", lambda: cli.active() == first)
    notifications_closed()
    assert [entry["id"] for entry in entries()] == [waiting["id"]]

    # Clear all empties the list and leaves the keyboard in it.
    cli.text("cli", "activate-pane", "--pane-id", second)
    # The user has nearly used up the ten notifications of this minute.
    for name in ("One", "Two", "Three"):
        assert codex.run("notification", "show", name, "--urgency", "low")[0] == 0
    clear_all(open_notifications())
    wait("empty list", lambda: entries() == [])
    x("type", "leaked")
    x("sleep", 0.5)
    for pane in (first, second):
        assert "leaked" not in cli.text("terminal", "read", "--pane", pane)
    x("key", "Escape")
    notifications_closed()

    # The keyboard opens the second row.
    for pane in (first, second):
        go = ("notification", "show", "Go", "--pane", pane, "--urgency", "low")
        assert codex.run(*go)[0] == 0
    open_notifications()
    x("key", "Down", "Return")
    wait("pane of the second row", lambda: cli.active() == first)
    assert [entry["pane"] for entry in entries()] == [second]
    notifications_of_another_window(cli, codex, tab["pane"])
    permission(cli, agent)


if __name__ == "__main__":
    with desktop():
        main(exercise)
