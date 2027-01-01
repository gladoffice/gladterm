"""gladterm restart: continue in a new process and replace the service."""

import os
import signal
from contextlib import suppress
from pathlib import Path
from shutil import copy, copytree
from subprocess import PIPE, CalledProcessError, Popen
from time import sleep

from cli import BASH, DENIED, FAILED, USAGE, Agent, main, rules
from flow import CLI, ROOT, Connection, settings_window, wait, x
from sessions import close_window

# The window runs from this copy. Other tests use the programs of the checkout.
COPY = Path.home() / "checkout"
CONTROL = Path.home() / f"gladterm-{os.getuid()}/control"
RESTARTED = {"state": "restarted"}


def install():
    desktop = "native-ui/target/release/gladterm-ui"
    services = (p.relative_to(ROOT) for p in ROOT.glob("target/release/gladterm*"))
    for file in ("gladterm", "native-ui/Cargo.toml", desktop, *services):
        (COPY / file).parent.mkdir(parents=True, exist_ok=True)
        copy(ROOT / file, COPY / file)
    copytree(ROOT / "shell", COPY / "shell")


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

    def search():
        # The old window can go away while xdotool looks through all of them.
        with suppress(CalledProcessError):
            return x("search", "--onlyvisible", "--name", "GladTerm").splitlines()

    cli.wid = wait("new window", search)[0]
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

    program = COPY / "native-ui/target/release/gladterm-ui"
    hidden = program.with_suffix(".hidden")
    program.rename(hidden)
    try:
        assert "did not start" in cli.fails(FAILED, "restart", "window", *here)
    finally:
        hidden.rename(program)
    # This one says that it is ready and ends. By then no window takes input.
    program.rename(hidden)
    program.write_text("#!/bin/sh\necho ready\n")
    program.chmod(0o755)
    try:
        cli.fails(FAILED, "restart", "window", *here)
    finally:
        hidden.replace(program)
    assert running(cli.window) and shown(cli) == [1]
    x("windowfocus", "--sync", cli.wid)
    x("type", "echo back-$((60 + 1))")
    x("key", "Return")
    wait("input again", lambda: "back-61" in output(cli, 1))


def lost_layout(cli):
    """The next process cannot read the layout. Its window still closes."""
    layout = Path.home() / "lost.json"
    cli.text("layout", "save", "--file", layout, "--window", cli.window)
    start = ("--internal-restart", CONTROL, "--project", Path.home())
    with Popen([CLI[0], *start, "--restart", layout], stdin=PIPE, stdout=PIPE) as other:
        assert other.stdout.readline() == b"ready\n"
        layout.unlink()
        other.stdin.write(b"go\n")
        other.stdin.close()

        def own():
            with suppress(CalledProcessError):
                return x("search", "--onlyvisible", "--pid", other.pid).splitlines()

        wid = wait("window without a layout", own)[0]
        wait("restart failed", lambda: x("getwindowname", wid) == "GladTerm")
        close_window(wid)
        wait("closed", lambda: other.poll() is not None)
    x("windowfocus", "--sync", cli.wid)


def exercise(cli):
    type_line(cli, "echo kept-$((40 + 2))", "kept-42")
    cli.text("dock", "show", "files")
    refuse(cli)
    lost_layout(cli)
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

    # A request takes no focus, so the shell gets what the user types.
    instance = cli.api.call("list")["instance"]
    ask = ("restart", "service", *here)
    code, said, error = agent.run(*ask)
    assert code == 0 and "confirms" in said, (said, error)
    sleep(0.6)
    x("windowfocus", "--sync", cli.wid)
    x("type", "echo typed-$((50 + 1))")
    x("key", "Tab", "Return")
    wait("text in the shell", lambda: "typed-51" in output(cli, 1))
    cli.fails(FAILED, *ask)
    cli.fails(FAILED, "restart", "window", *here)

    def unchanged():
        same = cli.api.call("list")["instance"] == instance
        return same and sessions(cli) == before and running(cli.window)

    assert unchanged()
    answer(cli, "Return")
    wait("canceled", lambda: cli.result(*ask).returncode == 0)
    assert unchanged()
    # A program that starts now was not in the list, so the card returns.
    cli.text("terminal", "send", "sleep 600", "--enter", "--session", 1)
    sleep(0.6)
    answer(cli, "Right", "sleep", 1, "key", "Return")
    sleep(2)
    assert unchanged()
    answer(cli, "Return")

    direct(cli, agent, instance)
    assert unchanged()
    about(cli)
    wait("canceled in the dialog", lambda: cli.result(*ask).returncode == 0)
    assert unchanged()

    # Now confirm it. New shells take the places of the old ones.
    sleep(0.6)
    answer(cli, "Right", "sleep", 1, "key", "Return")
    panes = ("pane", "list", *next_window(cli))
    # The window can be there before the new service listens.
    wait("service", lambda: cli.result(*panes).returncode == 0, timeout=30)
    wait("terminals again", lambda: len(shown(cli)) == len(tabs), timeout=30)
    cli.api = Connection(str(CONTROL))
    second = cli.api.call("list")["instance"]
    assert second != instance and len(sessions(cli)) == len(tabs)
    assert not any("kept-42" in output(cli, s) for s in sessions(cli))
    state = Path.home() / ".local/state/gladterm"
    assert not list(state.glob("restart-*.json"))

    # Without a window a person confirms exactly the sessions of a list.
    os.kill(cli.window, signal.SIGTERM)
    # A closing window can cut the reply of the first looks.
    wait(
        "no window",
        lambda: '"windows":[]' in cli.result("window", "list", "--json").stdout,
    )
    refused = cli.fails(USAGE, "restart", "service")
    assert "Session 1 " in refused, refused
    value = refused.split("--yes ")[1]
    spawned = cli.api.call("spawn", argv=BASH, cwd=str(Path.home()), cols=80, rows=24)
    late = cli.fails(FAILED, "restart", "service", "--yes", value)
    assert f"Session {spawned['id']} started" in late, late
    # A program that started after the list needs another look.
    value = cli.fails(USAGE, "restart", "service").split("--yes ")[1]
    cli.api.call("input", id=spawned["id"], data=list(b"sleep 1000\r"))
    wait("sleep", lambda: "sleep runs" in cli.fails(USAGE, "restart", "service"))
    late = cli.fails(FAILED, "restart", "service", "--yes", value)
    assert f"in session {spawned['id']} now" in late, late
    cli.fails(USAGE, "restart", "service", "--yes", "other:1")
    assert cli.api.call("list")["instance"] == second
    value = cli.fails(USAGE, "restart", "service").split("--yes ")[1]
    assert cli.json("restart", "service", "--yes", value) == RESTARTED
    cli.api = Connection(str(CONTROL))
    assert cli.api.call("list")["instance"] != second and not sessions(cli)


def answer(cli, *press):
    """Move the keyboard to the card and answer it."""
    x("windowfocus", "--sync", cli.wid)
    x("key", "ctrl+alt+g", *press)


def direct(cli, agent, instance):
    """The step behind the window ends only what it was told."""
    everything = sessions(cli)
    command = ["--internal-restart-service", str(CONTROL)]
    for args, reason in [
        ((instance, *everything[:-1]), f"Session {everything[-1]} started"),
        (("other", *everything), "was replaced"),
    ]:
        result = cli.result(*command, *args)
        assert result.returncode and reason in result.stderr, result.stderr
    code, _, error = agent.run(*command, instance, *everything)
    assert code and "Only the user" in error, error
    # Neither does the step of the Windows installer.
    code, _, error = agent.run("--internal-end-sessions", f"{ROOT}/target/release/.")
    assert code and "Only the user" in error, error
    assert sessions(cli) == everything


def about(cli):
    """The button opens a dialog with Cancel selected."""
    layout = Path.home() / "layout.json"
    cli.text("layout", "save", "--file", layout, "--window", cli.window)
    cli.text("settings", "open", "about", "--window", cli.window)
    settings_window(cli.wid, "GladTerm · Settings")
    x("key", "Tab", "Tab", "Tab", "Tab", "Return")

    def dialog():
        # Nothing can change the layout while the main window shows a dialog.
        window = ("--here", "--dry-run", "--window", cli.window)
        return cli.result("layout", "restore", "--file", layout, *window).returncode

    wait("dialog", dialog)
    sleep(0.5)
    x("windowfocus", "--sync", cli.wid)
    x("key", "Return")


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
    install()
    main(run, start=(COPY / "gladterm",))
