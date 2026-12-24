"""gladterm restart: continue in a new process and replace the service."""

import os
import signal
from contextlib import suppress
from pathlib import Path

from cli import DENIED, FAILED, USAGE, Agent, main, rules
from flow import ROOT, Connection, wait, x

CONTROL = Path.home() / f"gladterm-{os.getuid()}/control"
RESTARTED = {"state": "restarted"}


def running(pid):
    try:
        stat = Path(f"/proc/{pid}/stat").read_text()
    except FileNotFoundError:
        return False
    return stat.rsplit(")", 1)[1].split()[0] != "Z"


def next_window(cli):
    """Follow to the process that takes over. Its main window has its number."""
    old = cli.window
    wait("end of the old process", lambda: not running(old), timeout=40)
    found = x("search", "--sync", "--onlyvisible", "--name", "GladTerm").splitlines()
    cli.wid = found[0]
    cli.window = int(x("getwindowpid", cli.wid))
    assert cli.window != old
    x("windowmove", cli.wid, 0, 0, "windowfocus", "--sync", cli.wid)
    wait("listener", lambda: cli.window in windows(cli))
    return "--window", cli.window


def windows(cli):
    return [w["window"] for w in cli.json("window", "list")["windows"]]


def shown(cli):
    """The sessions in all windows."""
    lists = [cli.json("pane", "list", "--window", w)["panes"] for w in windows(cli)]
    return [p["session"] for panes in lists for p in panes if p["kind"] == "terminal"]


def sessions(cli):
    return [s["id"] for s in cli.api.call("list")["sessions"]]


def output(cli, session):
    return cli.text("terminal", "read", "--history", "--session", session)


def type_line(cli, text, expected):
    cli.text("terminal", "send", text, "--enter", "--session", 1)
    wait(expected, lambda: expected in output(cli, 1))


def refuse(cli):
    """Each case leaves the window and every session as they are."""
    here = ("--window", cli.window)
    file = Path.home() / "note.txt"
    file.write_text("one")
    cli.json("file", "open", file, "--keep")
    cli.json("editor", "replace", "one", "two", "--file", file)
    for what in "window", "service":
        assert "edits" in cli.fails(FAILED, "restart", what, *here)
    assert cli.json("editor", "show", file)["unsaved"]
    cli.json("editor", "revert", file, "--discard")

    program = ROOT / "native-ui/target/release/gladterm-ui"
    hidden = program.with_suffix(".hidden")
    program.rename(hidden)
    try:
        assert "did not start" in cli.fails(FAILED, "restart", "window", *here)
    finally:
        hidden.rename(program)
    assert running(cli.window) and shown(cli) == [1]


def exercise(cli):
    type_line(cli, "echo kept-$((40 + 2))", "kept-42")
    cli.text("dock", "show", "files")
    refuse(cli)
    here = ("--window", cli.window)
    rules(manage="deny")
    agent = Agent(cli.api)
    assert agent.run("restart", "window", *here)[0] == DENIED

    # Both windows of the process continue, and so do their sessions.
    cli.json("window", "new", *here)
    wait("two windows", lambda: len(windows(cli)) == 2)
    wait("terminal of the second window", lambda: len(shown(cli)) == 2)
    before, tabs = sessions(cli), sorted(shown(cli))
    assert cli.json("restart", "window", *here) == RESTARTED
    here = next_window(cli)
    wait("both windows again", lambda: sorted(shown(cli)) == tabs, timeout=30)
    assert len(windows(cli)) == 2 and sessions(cli) == before
    views = cli.json("dock", "list", *here)["views"]
    assert any(v["name"].startswith("files:") for v in views), views
    assert "kept-42" in output(cli, 1)
    type_line(cli, "echo again-$((40 + 3))", "again-43")

    # An agent can only show the question. Cancel is selected.
    instance = cli.api.call("list")["instance"]
    code, said, error = agent.run("restart", "service", *here)
    assert code == 0 and "confirms" in said, (said, error)
    x("windowfocus", "--sync", cli.wid)
    x("key", "Return")
    # Asking again fails while the first question is open.
    ask = ("restart", "service", *here)
    wait("answer", lambda: cli.result(*ask).returncode == 0)
    assert cli.api.call("list")["instance"] == instance
    assert sessions(cli) == before

    # Now confirm it. New shells take the places of the old ones.
    x("windowfocus", "--sync", cli.wid)
    x("key", "Tab", "Return")
    here = next_window(cli)
    wait("terminals again", lambda: len(shown(cli)) == len(tabs), timeout=30)
    cli.api = Connection(str(CONTROL))
    second = cli.api.call("list")["instance"]
    assert second != instance and len(sessions(cli)) == len(tabs)
    assert not any("kept-42" in output(cli, s) for s in sessions(cli))

    # Without a window a person sees the list and confirms with --yes.
    os.kill(cli.window, signal.SIGTERM)
    wait("no window", lambda: not windows(cli))
    refused = cli.fails(USAGE, "restart", "service")
    assert "--yes" in refused and "Session 1 " in refused, refused
    assert cli.api.call("list")["instance"] == second
    assert cli.json("restart", "service", "--yes") == RESTARTED
    cli.api = Connection(str(CONTROL))
    assert cli.api.call("list")["instance"] != second and not sessions(cli)


def run(cli):
    try:
        exercise(cli)
    finally:
        # A restart leaves processes that no other part of the test knows.
        with suppress(ProcessLookupError):
            os.kill(cli.window, signal.SIGTERM)
        with suppress(OSError):
            cli.api = Connection(str(CONTROL))
            for session in sessions(cli):
                cli.api.call("close", id=session)
            cli.result("stop")


if __name__ == "__main__":
    main(run)
