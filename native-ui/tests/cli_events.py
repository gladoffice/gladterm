"""gladterm events in a real window: tabs, sessions, commands and slow readers."""

import json
import subprocess as sp
from contextlib import contextmanager, suppress
from queue import Empty, Queue
from threading import Thread

from cli import APP, BASH, DENIED, HOME, TIMEOUT, USAGE, Agent, main, rules
from flow import wait, x


class Events:
    """The lines of one listener."""

    def __init__(self, process):
        self.process = process
        self.lines = Queue()
        Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.put(json.loads(line))

    def next(self, name=None):
        """The next event, or the next one with this name."""
        while True:
            event = self.lines.get(timeout=12)
            if name in (None, event["name"]):
                return event


@contextmanager
def listen(*args):
    with sp.Popen([APP, "events", *map(str, args)], stdout=sp.PIPE, text=True) as p:
        try:
            events = Events(p)
            assert events.next()["name"] == "events.started"
            yield events
        finally:
            p.terminate()


def exercise(cli):
    api = cli.api
    first = cli.active()

    # A tab from the keyboard, not from a command.
    with listen() as events:
        x("key", "ctrl+shift+t")
        opened = events.next("tab.opened")
        assert opened["window"] == cli.window and opened["tab"] == 2
        pane = events.next("pane.opened")
        assert pane["pane"] == opened["pane"] and pane["kind"] == "terminal"
        assert events.next("tab.focused")["pane"] == pane["pane"]
        assert events.next("pane.focused")["pane"] == pane["pane"]
        cli.text("cli", "activate-pane", "--pane-id", first)
        assert events.next("pane.focused")["pane"] == first
        cli.text("cli", "set-tab-title", "Build")
        assert events.next("tab.title")["title"] == "Build"

    # A session that no window shows, with the marks of a shell integration.
    session = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    text = (
        r"printf '\e]133;C\a\e]133;D;3\a\e]777;notify;build;secret\a\e]7;file:///tmp\a'"
    )

    def run():
        api.call("input", id=session, data=list(f"{text}\r".encode()))

    names = ("command", "session.notification", "session.directory")
    with listen(*names, "--session", session) as events:
        run()
        assert events.next()["name"] == "command.started"
        finished = events.next()
        assert (finished["name"], finished["exit_code"]) == ("command.finished", 3)
        assert "pane" not in finished
        notice = events.next()
        assert notice["name"] == "session.notification" and "text" not in notice
        assert events.next()["directory"] == "/tmp"
    with listen("session.notification", "--text") as events:
        run()
        assert events.next()["text"] == "build · secret"
    with listen("session.closed") as events:
        api.call("close", id=session)
        assert events.next()["session"] == session

    # One event, and none in time.
    with sp.Popen([APP, "events", "tab.title", "--once"], stdout=sp.PIPE) as p:

        def renamed():
            cli.text("cli", "set-tab-title", f"Build {renamed.count}")
            renamed.count += 1
            return p.poll() is not None

        renamed.count = 0
        wait("the first event", renamed)
        (line,) = p.stdout.read().splitlines()
        assert json.loads(line)["name"] == "tab.title" and p.returncode == 0
    cli.fails(TIMEOUT, "events", "tab.closed", "--once", "--timeout", 0.3)
    cli.text("events", "tab.closed", "--timeout", 0.3)
    cli.fails(USAGE, "events", "tabs")

    # Another window of this process, only with --all-windows.
    with (
        listen("window", "tab") as own,
        listen("window", "tab", "--all-windows") as all,
    ):
        made = cli.json("window", "new", "--window", cli.window)
        opened = all.next("window.opened")
        assert opened["window"] == made["window"] != cli.window
        hint = ("--window", made["window"])
        cli.text("tab", "rename", "Second", *hint)
        while all.next("tab.title")["title"] != "Second":
            pass
        cli.text("window", "close", "--end", *hint)
        assert all.next("window.closed")["window"] == made["window"]
        cli.text("tab", "rename", "First", "--window", cli.window)
        while (event := own.next())["name"] != "tab.title":
            assert event["window"] == cli.window
        assert (event["window"], event["title"]) == (cli.window, "First")

    # An agent may listen, but not read the text of other terminals.
    agent = Agent(api)
    code, out, _ = agent.run("events", "tab.closed", "--timeout", 0.3)
    assert code == 0 and "events.started" in out
    rules(read="deny")
    code, out, _ = agent.run("events", "--text", "--timeout", 0.3)
    assert code == DENIED and not out

    # A reader that stops keeps its connection and learns what it missed.
    flood = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    with sp.Popen([APP, "events", "command"], stdout=sp.PIPE, text=True) as p:
        try:
            assert "events.started" in p.stdout.readline()
            loop = (
                r"for i in {1..20000}; do printf '\e]133;C\a\e]133;D;0\a'; done; exit"
            )
            api.call("input", id=flood, data=list(f"{loop}\r".encode()))

            def ended():
                sessions = api.call("list")["sessions"]
                return next(s for s in sessions if s["id"] == flood)["exit"]

            wait("end of the flood", ended, timeout=60)
            assert cli.active() == first, "the window still answers"
            events = Events(p)
            assert events.next("events.dropped")["count"] > 0
            session = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)[
                "id"
            ]

            def heard():
                # The rest of the flood can still push this one out. Then repeat it.
                run()
                with suppress(Empty):
                    while events.lines.get(timeout=2).get("session") != session:
                        pass
                    return True

            wait("an event after the loss", heard)
        finally:
            p.terminate()


if __name__ == "__main__":
    main(exercise)
