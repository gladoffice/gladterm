"""gladterm pane in a real window."""

import json
import os
import re
import socket
import socketserver
import subprocess as sp
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager, suppress
from pathlib import Path
from shutil import copyfileobj
from threading import Event, Thread
from time import sleep

from cli import APP, BASH, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from cli_events import listen
from flow import tab_menu, wait, x

from tests.test_daemon import visible


def panes(cli, *args):
    return {p["pane"]: p for p in cli.json("pane", "list", *args)["panes"]}


def sessions(cli):
    return {s["id"] for s in cli.api.call("list")["sessions"]}


def size(cli, pane):
    """The size that the program in a pane sees."""
    frame = cli.api.call("poll", id=panes(cli)[pane]["session"], after=0, wait=0)
    return frame["cols"], frame["rows"]


def listing(cli):
    (pane,) = cli.json("pane", "list")["panes"]
    assert cli.json("pane", "list")["window"] == cli.window
    assert pane["session"] == 1 and pane["active"] and pane["kind"] == "terminal"
    head, row = cli.text("pane", "list").splitlines()
    assert head.split() == ["PANE", "TAB", "SESSION", "KIND", "SIZE", "TITLE"]
    assert row.startswith(f"{pane['pane']}*")
    cli.fails(MISSING, "pane", "list", "--window", 1)
    cli.fails(USAGE, "pane", "list", "--unknown")
    assert "pane list" in cli.text("pane", "list", "--help")
    return pane["pane"]


def split(cli, first):
    """A new pane has its exact size and leaves the keyboard alone."""
    name = x("getwindowname", cli.wid)
    folder = Path.home() / "work"
    folder.mkdir()
    script = 'echo "$PWD $COLOR $1" >result; exec sleep 1000'
    new = cli.json(
        *("pane", "split", "right", "--size", 40, "--directory", folder),
        *("--env", "COLOR=dark blue", "--", "/bin/sh", "-c", script, "sh", "--size"),
    )
    assert new["cols"] == 40 and new["tab"] == 1 and new["window"] == cli.window
    wait("exact width", lambda: size(cli, new["pane"])[0] == 40)
    wait("program", (folder / "result").exists)
    wait(
        "variables",
        lambda: (folder / "result").read_text() == f"{folder} dark blue --size\n",
    )
    assert cli.active() == first and x("getwindowname", cli.wid) == name

    before = sessions(cli)
    cli.fails(FAILED, "pane", "split", "right", "--size", 300)
    # A divider never gives less than 5%.
    assert "%" in cli.fails(FAILED, "pane", "split", "right", "--size", "4%")
    cli.fails(MISSING, "pane", "split", "right", "--pane", 99)
    cli.fails(USAGE, "pane", "split", "right", "--size", "+5")
    cli.fails(USAGE, "pane", "split", "right", "--env", "nothing")
    assert sessions(cli) == before, "a refused split started a program"
    return new["pane"]


def resize(cli, first, second):
    for cols in (50, 61, 35):
        placed = cli.json("pane", "resize", "--pane", second, "--cols", cols)
        assert placed["cols"] == cols
        wait(f"{cols} columns", lambda n=cols: size(cli, second)[0] == n)
    assert cli.json("pane", "resize", "--pane", second, "--cols", "+3")["cols"] == 38
    assert cli.json("pane", "resize", "--pane", second, "--cols", "-3")["cols"] == 35
    wide = cli.json("pane", "resize", "--pane", first, "--cols", "70%")["cols"]
    even = cli.json("pane", "resize", "--pane", first, "--cols", "50%")["cols"]
    assert 1.3 < wide / even < 1.5, (wide, even)
    assert "columns" in cli.fails(
        FAILED, "pane", "resize", "--pane", first, "--cols", 999
    )
    assert "height" in cli.fails(
        FAILED, "pane", "resize", "--pane", first, "--rows", 10
    )
    cli.fails(USAGE, "pane", "resize", "--pane", first)
    cli.text("pane", "resize", "--pane", second, "--cols", 30)
    cli.text("pane", "balance")
    sizes = panes(cli)
    wait(
        "balanced",
        lambda: abs(size(cli, first)[0] - size(cli, second)[0]) <= 1,
    )
    assert sizes[first]["active"]


def focus(cli, first, second):
    assert cli.json("pane", "focus", "right", "--pane", first)["pane"] == second
    assert cli.active() == second
    cli.fails(MISSING, "pane", "focus", "right", "--pane", second)
    assert cli.json("pane", "focus", "next", "--pane", second)["pane"] == first
    cli.text("pane", "focus", "--pane", second)
    cli.text("pane", "focus", "--pane", first)
    assert cli.active() == first

    cli.fails(USAGE, "pane", "zoom", "--pane", second)
    cli.text("pane", "zoom", "--pane", first)
    assert panes(cli)[first]["zoomed"] and not panes(cli)[second]["visible"]
    # A change behind the zoomed pane does not end the zoom.
    third = cli.json("pane", "split", "down", "--pane", second)["pane"]
    assert panes(cli)[first]["zoomed"]
    cli.text("pane", "zoom", "--off", "--pane", first)
    assert all(p["visible"] for p in panes(cli).values())
    cli.text("pane", "close", "--keep", "--pane", third)
    assert third not in panes(cli)


def arrange(cli, first, second):
    cli.text("pane", "swap", "--pane", first, "--with", second)
    assert cli.active() == first
    assert cli.json("pane", "focus", "left", "--pane", first)["pane"] == second
    cli.text("pane", "focus", "--pane", first)
    cli.text("pane", "rotate")
    assert cli.json("pane", "focus", "right", "--pane", first)["pane"] == second
    cli.text("pane", "focus", "--pane", first)

    placed = cli.json("pane", "move", "--pane", second, "--new-tab")
    assert placed["tab"] == 2 and cli.active() == first
    # Typed text must not reach another pane, unless the keyboard moves along.
    third = cli.json("pane", "split", "right", "--pane", first)["pane"]
    for args in (
        ("move", "--pane", first, "--new-tab"),
        ("move", "--pane", first, "--beside", second),
        ("move", "--pane", first, "--new-window"),
        ("swap", "--pane", first, "--with", second),
        ("swap", "--pane", second, "--with", first),
    ):
        assert "--focus" in cli.fails(USAGE, "pane", *args)
        assert cli.active() == first and panes(cli)[first]["tab"] == 1
    cli.text("pane", "move", "--pane", first, "--beside", third)
    assert cli.active() == first, "a move within the tab changed the selected pane"
    cli.text("pane", "move", "--pane", first, "--new-tab", "--focus")
    assert cli.active() == first
    # Alone in its tab, the pane keeps the keyboard.
    cli.text("pane", "move", "--pane", first, "--beside", third)
    assert cli.active() == first and panes(cli)[first]["tab"] == 1
    cli.text("pane", "close", "--keep", "--pane", third)
    # Hidden tabs have exact sizes too.
    hidden = cli.json("pane", "split", "down", "--pane", second, "--size", 9)
    assert hidden["tab"] == 2 and hidden["rows"] == 9
    wait("hidden size", lambda: size(cli, hidden["pane"])[1] == 9)
    cli.text("pane", "close", "--keep", "--pane", hidden["pane"])

    cli.text("pane", "move", "--pane", second, "--stack", first)
    assert panes(cli)[second]["stack"] == [first]
    assert cli.active() == first and not panes(cli)[second]["visible"]
    # A pane behind another one has the same divider.
    third = cli.json("pane", "split", "right", "--pane", first)["pane"]
    cli.text("pane", "balance", "--nearest", "--pane", second)
    cli.text("pane", "close", "--keep", "--pane", third)
    cli.fails(USAGE, "pane", "move", "--pane", second, "--beside", second)
    cli.fails(USAGE, "pane", "move", "--pane", second)
    cli.fails(MISSING, "pane", "move", "--pane", second, "--beside", 99)
    cli.fails(MISSING, "pane", "move", "--pane", second, "--to-tab", 9)
    assert panes(cli)[second]["stack"] == [first], "a refused move changed something"
    placed = cli.json(
        *("pane", "move", "--pane", second, "--beside", first),
        *("--side", "left", "--size", 45),
    )
    assert placed["cols"] == 45 and cli.active() == first


def fonts(cli, second):
    normal = cli.json("pane", "font", "--pane", second)["size"]
    assert cli.json("pane", "font", "--pane", second, "--size", "+2")["size"] == (
        normal + 2
    )
    assert cli.json("pane", "font", "--pane", second, "--size", 20)["size"] == 20
    cli.fails(USAGE, "pane", "font", "--pane", second, "--size", 90)
    assert cli.json("pane", "font", "--pane", second, "--reset")["size"] == normal


def parallel(cli, first):
    """Commands that open panes at the same time wait for each other."""
    old = set(panes(cli))
    commands = [
        ("pane", "split", side, "--pane", first, "--", "/bin/sleep", "1000")
        for side in ("down", "right", "down")
    ]
    with ThreadPoolExecutor() as pool:
        new = [p["pane"] for p in pool.map(lambda args: cli.json(*args), commands)]
    assert len(set(new)) == 3 and set(panes(cli)) == old | set(new)
    assert cli.active() == first

    for pane in new:
        cli.text("pane", "close", "--keep", "--pane", pane)

    # A caller that leaves at any moment never blocks the next command.
    with sp.Popen([APP, "pane", "split", "down", "--pane", str(first)]) as caller:
        caller.kill()
    cli.text("pane", "balance")
    for pane in set(panes(cli)) - old:
        cli.text("pane", "close", "--keep", "--pane", pane)


def close(cli, first):
    """Nothing is lost without the option for it."""
    busy = cli.json("pane", "split", "down", "--", "/bin/sleep", "1000")
    pane, session = busy["pane"], busy["session"]
    error = cli.fails(FAILED, "pane", "close", "--end", "--pane", pane)
    assert "sleep" in error and "--force" in error
    assert pane in panes(cli) and session in sessions(cli)
    cli.fails(USAGE, "pane", "close", "--keep", "--end", "--pane", pane)
    cli.text("pane", "close", "--keep", "--pane", pane)
    assert pane not in panes(cli) and session in sessions(cli)

    again = cli.json("pane", "attach", session, "--side", "down", "--size", "30%")
    assert again["session"] == session and cli.active() == first
    assert "already" in cli.fails(FAILED, "pane", "attach", session)
    cli.fails(MISSING, "pane", "attach", 999)
    cli.text("pane", "close", "--end", "--force", "--pane", again["pane"])
    assert again["pane"] not in panes(cli) and session not in sessions(cli)

    idle = cli.json("pane", "split", "down", "--", *BASH)
    prompt = lambda: (
        "bracketed"
        in cli.api.call("poll", id=idle["session"], after=0, wait=0)["modes"]
    )
    wait("idle shell", prompt)
    cli.text("pane", "close", "--end", "--pane", idle["pane"])
    assert idle["session"] not in sessions(cli)
    cli.fails(MISSING, "pane", "close", "--keep", "--pane", idle["pane"])
    assert cli.active() == first


def tools(cli, first):
    name = x("getwindowname", cli.wid)
    files = cli.json("pane", "split", "down", "--tool", "files", "--pane", first)
    assert files["session"] is None
    assert panes(cli)[files["pane"]]["kind"] == "files"
    cli.fails(FAILED, "pane", "font", "--pane", files["pane"])
    cli.fails(USAGE, "pane", "split", "down", "--tool", "files", "--", "make")
    # In a tab without terminals only tools have a header. The first and last
    # size that fit count it, and a size that does not fit adds nothing.
    cli.json("pane", "move", "--pane", files["pane"], "--new-tab")
    editor = ("pane", "split", "down", "--tool", "editor", "--pane", files["pane"])
    before = set(panes(cli))
    limits = re.findall(r"\d+", cli.fails(FAILED, *editor, "--size", 300))
    assert len(limits) == 2, limits
    for lines in map(int, limits):
        made = cli.json(*editor, "--size", lines)
        assert made["rows"] == lines, made
        cli.text("pane", "close", "--pane", made["pane"])
        assert set(panes(cli)) == before
    cli.text("pane", "close", "--pane", files["pane"])
    assert files["pane"] not in panes(cli)
    assert cli.active() == first and x("getwindowname", cli.wid) == name


def whole_tab(cli, first, second):
    """A pane at an edge of the tab, beside all others."""
    wide = panes(cli)
    new = cli.json(
        *("pane", "split", "down", "--whole-tab", "--size", 8, "--pane", second),
        *("--", "/bin/sleep", "1000"),
    )
    assert new["rows"] == 8 and new["tab"] == 1
    assert new["cols"] > wide[first]["cols"] + wide[second]["cols"], (new, wide)
    wait("exact height", lambda: size(cli, new["pane"])[1] == 8)
    for pane in (first, second):
        down = cli.json("pane", "focus", "down", "--pane", pane)
        assert down["pane"] == new["pane"]
    cli.text("pane", "focus", "--pane", first)
    left = cli.json("pane", "split", "left", "--whole-tab", "--tool", "files")
    assert left["rows"] > new["rows"] + wide[first]["rows"] / 2, (left, new)
    for side in ("left", "up", "down"):
        cli.fails(MISSING, "pane", "focus", side, "--pane", left["pane"])
    cli.text("pane", "focus", "--pane", first)
    cli.fails(FAILED, "pane", "split", "up", "--whole-tab", "--size", 300)
    narrow = panes(cli)
    assert "other panes" in cli.fails(FAILED, "pane", "split", "left", "--whole-tab")
    assert panes(cli) == narrow
    cli.text("pane", "close", "--pane", left["pane"])
    cli.text("pane", "close", "--end", "--force", "--pane", new["pane"])
    assert cli.active() == first


def agents(cli, first):
    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    before = sessions(cli)
    # No window shows this agent. It uses the only one, but never the active pane
    # without naming it.
    old = set(panes(cli))
    for args in (
        ("pane", "split", "down"),
        ("pane", "close", "--keep"),
        ("pane", "balance"),
        ("tab", "close", "--keep"),
        ("notification", "mute"),
    ):
        code, _, err = agent.run(*args)
        assert code == USAGE and "--pane" in err, (args, code, err)
    assert set(panes(cli)) == old and sessions(cli) == before
    code, out, err = agent.run("pane", "list", "--json")
    assert code == 0 and json.loads(out)["window"] == cli.window, err
    for args in (
        ("--", "/bin/sleep", "1000"),
        ("--env", "PROMPT_COMMAND=date"),
        ("--agent", "claude"),
    ):
        code, _, _ = agent.run("pane", "split", "down", "--pane", first, *args)
        assert code == DENIED, args
    assert sessions(cli) == before
    code, out, err = agent.run("pane", "split", "down", "--pane", first, "--json")
    assert code == 0, err
    pane = json.loads(out)["pane"]
    code, _, _ = agent.run("pane", "close", "--end", "--force", "--pane", pane)
    assert code == DENIED and pane in panes(cli)
    code, _, err = agent.run("pane", "close", "--keep", "--pane", pane)
    assert code == 0, err
    assert cli.active() == first

    # Losing or saving the user's edits needs more than the layout permission.
    file = Path.home() / "edited.txt"
    file.write_text("one\n")
    pane = cli.json("pane", "split", "down", "--pane", first, "--tool", "editor")[
        "pane"
    ]
    cli.json("file", "open", file, "--keep")
    assert cli.json("editor", "replace", "one", "two", "--file", file)["matches"] == 1
    assert "--save" in cli.fails(FAILED, "pane", "close", "--pane", pane)
    for option in ("--discard", "--save"):
        code, _, _ = agent.run("pane", "close", option, "--pane", pane)
        assert code == DENIED and pane in panes(cli), option
    assert file.read_text() == "one\n"
    cli.text("pane", "close", "--save", "--pane", pane)
    assert file.read_text() == "two\n" and pane not in panes(cli)

    pane = cli.json("pane", "split", "down", "--pane", first, "--tool", "editor")[
        "pane"
    ]
    cli.json("file", "open", file, "--keep")
    cli.json("editor", "replace", "two", "three", "--file", file)
    cli.text("pane", "close", "--discard", "--pane", pane)
    assert file.read_text() == "two\n" and pane not in panes(cli)
    assert cli.active() == first


def dialog(cli, first, second):
    """A question of the interface keeps its tabs. Splits without focus go on."""
    x("windowfocus", "--sync", cli.wid)
    x("key", "ctrl+shift+r")
    name = "GladTerm · Rename tab"
    wait("dialog", lambda: x("getwindowname", cli.wid) == name)
    cli.fails(FAILED, "pane", "move", "--pane", second, "--new-tab")
    pane = cli.json("pane", "split", "down", "--pane", first)["pane"]
    assert x("getwindowname", cli.wid) == name
    x("key", "Escape")
    wait("dialog closed", lambda: x("getwindowname", cli.wid) != name)
    cli.text("pane", "close", "--keep", "--pane", pane)


class SlowEnd(socketserver.StreamRequestHandler):
    """Hold one real request until the window has changed."""

    def handle(self):
        with socket.socket(socket.AF_UNIX) as upstream:
            upstream.connect(self.server.service)

            def answer():
                with suppress(OSError), upstream.makefile("rb", buffering=0) as replies:
                    copyfileobj(replies, self.wfile)
                    self.connection.shutdown(socket.SHUT_RDWR)

            Thread(target=answer, daemon=True).start()
            with suppress(OSError):
                for request in self.rfile:
                    asks = json.loads(request)
                    # Only a window may ask about the commands from before the
                    # catalog, and the service sees the relay instead of it.
                    if asks.get("call", {}).get("command", "").startswith("cli "):
                        caller = {"session": None, "agent": None}
                        verdict = {"caller": caller, "decision": "allow"}
                        self.wfile.write(json.dumps(verdict).encode() + b"\n")
                        return
                    if (
                        asks["op"] == self.server.hold
                        and not self.server.asked.is_set()
                    ):
                        self.server.asked.set()
                        # The window gives up after four seconds.
                        self.server.go.wait(3.5)
                    upstream.sendall(request)
                upstream.shutdown(socket.SHUT_RDWR)


@contextmanager
def slow_service():
    """Open connections stay with the service. New ones go through the relay."""
    path = HOME / f"gladterm-{os.getuid()}/control"
    service = path.with_name("service")
    path.rename(service)
    try:
        with socketserver.ThreadingUnixStreamServer(str(path), SlowEnd) as relay:
            relay.daemon_threads = True
            relay.service = str(service)
            relay.hold = None
            relay.asked, relay.go = Event(), Event()
            thread = Thread(target=relay.serve_forever)
            thread.start()
            try:
                yield relay
            finally:
                relay.shutdown()
                thread.join()
    finally:
        service.rename(path)


def crowded(cli, first):
    """A pane that moves makes room for itself. Nobody hears of a refused move."""
    base = cli.json("tab", "new")["pane"]
    second = cli.json("pane", "split", "right", "--pane", base)["pane"]
    third = cli.json("pane", "split", "right", "--pane", second)["pane"]
    assert "too small" in cli.fails(FAILED, "pane", "split", "right", "--pane", second)
    cli.json("pane", "move", "--pane", third, "--beside", second, "--side", "left")
    assert cli.json("pane", "focus", "left", "--pane", second)["pane"] == third
    cli.text("pane", "focus", "--pane", first)
    tab = cli.json("pane", "move", "--pane", third, "--new-tab")["tab"]
    with listen() as events:
        cli.fails(
            FAILED,
            *("pane", "move", "--pane", third, "--beside", base),
            *("--side", "down", "--size", 300),
        )
        cli.text("tab", "rename", "crowded", "--pane", base)
        names = [events.next()["name"]]
        while names[-1] != "tab.title":
            names.append(events.next()["name"])
    assert not {"pane.moved", "tab.closed", "tab.opened"} & set(names), names
    assert panes(cli)[third]["tab"] == tab
    for pane in (base, second, third):
        cli.text("pane", "close", "--keep", "--pane", pane)


def waiting(cli, first):
    """What opens while a session ends follows its tab. Its keys reach no program."""
    rename = "GladTerm · Rename tab"

    def close_during(pane, open_it):
        relay.hold = "close"
        relay.asked.clear()
        relay.go.clear()
        x("windowfocus", "--sync", cli.wid)
        command = [APP, "pane", "close", "--end", "--force", "--pane", str(pane)]
        with sp.Popen(command, stderr=sp.PIPE, text=True) as closing:
            try:
                assert relay.asked.wait(10)
                open_it()
                # The menu or dialog is really there, and the pane too.
                cli.fails(FAILED, "tab", "focus", "--pane", first)
                assert pane in panes(cli)
            finally:
                relay.go.set()
            _, error = closing.communicate(timeout=30)
        assert closing.returncode == 0, error
        assert pane not in panes(cli)

    def watch_twice():
        session = cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)[
            "id"
        ]
        relay.hold = "watch"
        relay.asked.clear()
        relay.go.clear()
        with ThreadPoolExecutor() as pool:
            pending = pool.submit(
                cli.result, "pane", "attach", session, "--watch", "--pane", first
            )
            try:
                assert relay.asked.wait(10)
                tab = cli.json("tab", "new", "--attach", session, "--watch")
            finally:
                relay.go.set()
            result = pending.result()
        assert result.returncode == FAILED and "already" in result.stderr, result
        shown = [p for p, info in panes(cli).items() if info["session"] == session]
        assert shown == [tab["pane"]]
        cli.text("tab", "close", "--keep", "--pane", tab["pane"])

    def paste_into_shell():
        def column():
            return cli.json("editor", "show", "--untitled")["column"]

        tab = cli.json("tab", "new", "--focus", "--", *BASH)
        full = size(cli, tab["pane"])[0]
        cli.json("dock", "new", "editor", "--to", "right")
        width = cli.json("window", "get")["width"]
        wait("room for the dock", lambda: size(cli, tab["pane"])[0] < full)

        # Bash draws its prompt again for the new width, and a paste needs a
        # screen that stays as it was.
        def quiet():
            seen = cli.api.call("poll", id=tab["session"], after=0, wait=0)
            sleep(0.7)
            later = cli.api.call("poll", id=tab["session"], after=0, wait=0)
            return later["lines"] == seen["lines"] and "$" in visible(later)

        wait("quiet prompt", quiet)
        relay.hold = "input"
        relay.asked.clear()
        relay.go.clear()
        with ThreadPoolExecutor() as pool:
            pending = pool.submit(
                cli.text, "cli", "send-text", "--pane-id", tab["pane"], "reviewed"
            )
            try:
                assert relay.asked.wait(10)
                x("mousemove", width - 120, 210, "click", 1, "type", "a")
                wait("dock input", lambda: column() == 2)
            finally:
                relay.go.set()
            pending.result()
        x("type", "b")
        wait("dock kept the keyboard", lambda: column() == 3)
        wait("paste accepted", lambda: "reviewed" in cli.text("cli", "get-text"))
        cli.text("editor", "save-as", HOME / "dock.txt")
        assert (HOME / "dock.txt").read_text() == "ab"
        cli.text("pane", "focus", "--pane", first)
        cli.text("dock", "hide", "right")
        cli.text("tab", "close", "--keep", "--pane", tab["pane"])

    def launch_behind_menu():
        """The user works on while the program of a command starts."""
        relay.hold = "spawn"
        relay.asked.clear()
        relay.go.clear()
        with ThreadPoolExecutor() as pool:
            pending = pool.submit(cli.json, "tab", "new", "--focus", "--", *BASH)
            try:
                assert relay.asked.wait(10)
                tab_menu(112)
            finally:
                relay.go.set()
            made = pending.result()
        assert not made["active"] and cli.active() == first
        x("key", "Home", "Return")
        wait("the menu still works", renaming)
        x("key", "Escape")
        wait("dialog closed", lambda: not renaming())
        cli.text("tab", "close", "--keep", "--pane", made["pane"])

    def renaming():
        return x("getwindowname", cli.wid) == rename

    def rename_tab():
        x("key", "ctrl+shift+r")
        wait("dialog", renaming)
        x("type", "--delay", 20, "typed")

    def output():
        return visible(cli.api.call("poll", id=session, after=0, wait=0)).strip()

    def follows(pane):
        """The dialog for the first pane's tab outlives another pane."""
        close_during(pane, rename_tab)
        assert renaming()
        x("type", "--delay", 20, " later")
        x("key", "Return")
        wait("name", lambda: tab_of(first)["name"] == "typed later")
        assert not renaming() and "typed" not in output() and "later" not in output()
        cli.text("tab", "rename", "--reset", "--pane", first)

    def tab_of(pane):
        return next(t for t in cli.json("tab", "list")["tabs"] if pane in t["panes"])

    def parked(before):
        """No program gets these keys. A shortcut of the window still works."""
        x("type", "--delay", 20, " later")
        x("key", "Return", "sleep", 0.5)
        assert output() == before and not renaming()
        assert tab_of(first)["name"] is None and cli.active() == first
        x("key", "ctrl+shift+r")
        wait("shortcut", renaming)
        x("key", "Escape")
        wait("dialog closed", lambda: not renaming())
        x("type", "k")
        wait("keyboard in the terminal", lambda: output() != before)
        x("key", "BackSpace")
        wait("prompt as before", lambda: output() == before)

    session = panes(cli)[first]["session"]
    with slow_service() as relay:
        watch_twice()
        paste_into_shell()
        launch_behind_menu()
        # Another tab before this one, and a pane of the same tab.
        made = cli.json("tab", "new", "--position", 1, "--", *BASH)
        assert made["tab"] == 1
        follows(made["pane"])
        follows(cli.json("pane", "split", "down", "--pane", first)["pane"])

        # The menu still means the first pane's tab.
        made = cli.json("tab", "new", "--", *BASH)
        close_during(made["pane"], lambda: tab_menu(112))
        x("key", "Home", "Return")
        wait("name from the menu", renaming)
        x("key", "Escape")
        wait("dialog closed", lambda: not renaming())

        # The tab of the dialog or the menu itself.
        before = output()
        made = cli.json("tab", "new", "--focus", "--", *BASH)
        close_during(made["pane"], rename_tab)
        parked(before)
        made = cli.json("tab", "new", "--position", 1, "--", *BASH)
        close_during(made["pane"], lambda: tab_menu(112))
        parked(before)


def windows(cli, first, second):
    session = panes(cli)[second]["session"]
    moved = cli.json("pane", "move", "--pane", second, "--new-window")
    other = moved["window"]
    assert other != cli.window and moved["session"] == session
    assert second not in panes(cli, "--window", cli.window)
    assert [p["session"] for p in panes(cli, "--window", other).values()] == [session]
    cli.fails(
        MISSING,
        *("pane", "move", "--window", cli.window, "--pane", first),
        *("--to-window", other, "--beside", 99),
    )
    cli.fails(MISSING, "pane", "move", "--window", other, "--to-window", 1)
    assert first in panes(cli, "--window", cli.window)
    # The size counts lines of its own text, not of the usual one.
    pane = ("--window", other, "--pane", moved["pane"])
    cli.json("pane", "font", *pane, "--size", 32)
    below = ("pane", "move", *pane, "--to-window", cli.window, "--beside", first)
    below += ("--side", "down", "--size")
    limits = re.findall(r"\d+", cli.fails(FAILED, *below, 300))
    assert len(limits) == 2, limits
    assert len(panes(cli, "--window", other)) == 1, "a refused pane moved"
    back = cli.json(*below, limits[1])
    assert back["window"] == cli.window and back["rows"] == int(limits[1])
    assert back["session"] == session
    wait("empty window closed", lambda: cli.result("pane", "list").returncode == 0)
    assert cli.active() == first


def exercise(cli):
    first = listing(cli)
    second = split(cli, first)
    resize(cli, first, second)
    focus(cli, first, second)
    arrange(cli, first, second)
    fonts(cli, second)
    parallel(cli, first)
    close(cli, first)
    tools(cli, first)
    crowded(cli, first)
    whole_tab(cli, first, second)
    agents(cli, first)
    dialog(cli, first, second)
    waiting(cli, first)
    windows(cli, first, second)


if __name__ == "__main__":
    main(exercise)
