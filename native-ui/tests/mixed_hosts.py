"""Two windows and the command line at once on this computer and two SSH hosts.

All three services have the same session numbers. Every shell writes to a file of
its own, and every line names the shell it is for. With --protocols, programs on
both hosts use the pixel mouse side by side at three scales, and OSC 99.
"""

import os
import re
import subprocess as sp
import sys
from contextlib import closing, contextmanager
from itertools import count
from pathlib import Path
from threading import Event, Thread
from time import sleep

from cli import APP, BASH, DENIED, FAILED, HOME, MISSING, main
from cli_agent import BIN, install, paste, start
from crash import window
from editor import check_kept_draft
from flow import (
    ROOT,
    Connection,
    at_rest,
    capture,
    click,
    hold_reader,
    open_notifications,
    screen,
    take_control,
    terminal_active,
    title,
    wait,
    x,
)
from flow import count as pixels
from PIL import ImageGrab
from sessions import close_window
from workspace import send

from tests.processes import wait_for_service
from tests.ssh_tunnel import isolated_server

OUT = HOME / "out"
STATUS = (130, 842, 860, 864)  # Beside the name of the host.
MARK = (250, 0, 250)


# Notes the window and the local socket of each tunnel.
SSH = """#!/bin/sh
for word; do
    case $word in /*:/*) echo "$PPID ${word%%:*}" >>"$HOME/tunnels" ;; esac
done
exec /usr/bin/ssh -F "$HOME/ssh_config" "$@"
"""


class Host:
    """A service with its own home and socket behind a real SSH server."""

    def __init__(self, name, socket, accept, api):
        self.name, self.socket, self.api = name, socket, api
        self.home = HOME / name
        self.accept, self.links, self.stop = accept, [], Event()
        self.thread = Thread(target=self.listen)

    def listen(self):
        while not self.stop.is_set():
            link = self.accept()
            try:
                self.links.append((link, link.__enter__()))
            except TimeoutError:
                continue

    def cut(self):
        """Lose every connection. The next one works again."""
        lost = [sshd for _, sshd in self.links if sshd.poll() is None]
        for sshd in lost:
            sshd.kill()
        return len(lost)

    def cli(self, *args):
        """The command line as somebody at the host runs it."""
        command = [APP, "--socket", self.socket, *map(str, args)]
        return sp.run(command, check=False, capture_output=True, text=True, timeout=30)

    def controlled(self, session):
        sessions = self.api.call("list")["sessions"]
        return next(s["controlled"] for s in sessions if s["id"] == session)


@contextmanager
def host(name, socket):
    home = HOME / name
    socket = home / socket
    socket.parent.mkdir(parents=True, mode=0o700)
    env = {"HOME": home, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "PS1": "$ "}
    command = [APP, "--socket", socket, "serve"]
    command += ["--engine", os.environ["GLADTERM_ENGINE"]]
    with sp.Popen(command, cwd=home, env=env) as service:
        try:
            wait_for_service(service, socket)
            with (
                closing(Connection(str(socket))) as api,
                isolated_server(socket) as (config, accept),
            ):
                text = config.read_text().replace("Host workstation", f"Host {name}")
                with (HOME / "ssh_config").open("a") as file:
                    file.write(text)
                there = Host(name, socket, accept, api)
                there.thread.start()
                try:
                    yield there
                finally:
                    there.stop.set()
                    there.thread.join()
                    for link, _ in there.links:
                        link.__exit__(None, None, None)
        finally:
            service.terminate()


def shell(api, name):
    """A Bash that knows its own file as $O."""
    number = len(api.call("list")["sessions"]) + 1
    argv = ["/usr/bin/env", f"O={OUT / name}-{number}", *BASH]
    session = api.call("spawn", argv=argv, cwd="/", cols=80, rows=24)["id"]
    assert session == number
    return session


def lines(name):
    path = OUT / name
    return path.read_text().split() if path.exists() else []


def written(name, expected):
    """These lines for this shell and no others are in its file."""
    expected = [f"{name}-{text}" for text in expected]
    try:
        wait(name, lambda: len(lines(name)) >= len(expected), timeout=10)
    finally:
        assert lines(name) == expected, (name, lines(name))


def focus(wid):
    x("windowraise", wid, "windowfocus", "--sync", wid, "sleep", 0.2)


def close(wid):
    """Close a window as its user does. All its tunnels end."""
    pid = x("getwindowpid", wid)
    close_window(wid)
    notes = [line.split() for line in (HOME / "tunnels").read_text().splitlines()]
    sockets = [Path(path) for owner, path in notes if owner == pid]
    assert sockets, notes
    wait("closed tunnels", lambda: not any(s.parent.exists() for s in sockets))


class Writer:
    """A script that writes numbered lines into one terminal until the end."""

    def __init__(self, file, run):
        self.file, self.run = file, run
        self.sent, self.refused, self.error, self.stop = [], [], None, Event()
        self.thread = Thread(target=self.work)
        self.thread.start()

    def work(self):
        try:
            for number in count(1):
                if self.stop.wait(0.1):
                    return
                result = self.run(f"echo {self.file}-{number} >>$O")
                if result.returncode == DENIED and "another device" in result.stderr:
                    self.refused.append(number)
                else:
                    result.check_returncode()
                    self.sent.append(number)
        except (OSError, sp.SubprocessError) as error:
            self.error = error

    def progress(self, what):
        """Wait until two more commands were sent or refused."""
        enough = len(what) + 2
        wait(self.file, lambda: self.error or len(what) >= enough)
        assert self.error is None, (self.file, self.error)

    def finish(self):
        self.stop.set()
        self.thread.join()
        assert self.error is None, (self.file, self.error)
        written(self.file, self.sent)
        return len(self.sent)


class Side:
    """One window with its panes by the name of the host."""

    def __init__(self, cli, wid):
        self.cli, self.wid, self.panes = cli, wid, {}
        self.where = ("--window", x("getwindowpid", wid))

    def attach(self, there, session=1):
        opened = self.cli.json(
            *("host", "open", there.name, "--attach", session, *self.where)
        )
        self.panes[there.name, session] = opened["pane"]

    def show(self, name, expected, session=1):
        focus(self.wid)
        pane = self.panes[name, session]
        self.cli.text("pane", "focus", "--pane", pane, *self.where)
        title(self.wid, expected if name == "here" else f"{expected} · {name}")

    def write(self, name, expected, text, session=1):
        self.show(name, expected, session)
        send(f"echo {name}-{session}-{text} >>$O")


def mixed(cli, east, west):
    # The keyboard uses session 1 of each service and a script session 2. The
    # shell of cli.main is session 1 here.
    send(f"O={OUT / 'here-1'}")
    assert shell(cli.api, "here") == 2
    for there in (east, west):
        assert [shell(there.api, there.name) for _ in range(3)] == [1, 2, 3]
        cli.text("host", "add", there.name, "--socket", there.socket)
    first = Side(cli, cli.wid)
    first.panes["here", 1] = cli.active()
    agent = start(cli, "start", "claude", "--cwd", HOME)
    taken = start(cli, "start", "claude", "--cwd", HOME, "--detached")
    for program in (agent, taken):
        wait("agent reads its input", (program.dir / "received").exists)
    assert agent.session == 3

    script = ("terminal", "send", "--enter", "--session", 2)
    writers = [
        Writer("here-2", lambda text: cli.result(*script, text)),
        Writer("east-2", lambda text: east.cli(*script, text)),
        Writer("west-2", lambda text: west.cli(*script, text)),
    ]
    try:
        with window(cli=[APP, "attach", "--watch", "1"]) as wid:
            title(wid, "Watching 1")
            second = Side(cli, wid)
            # Each window controls one host and watches the other.
            first.attach(east)
            second.attach(west)
            wait("east controlled", lambda: east.controlled(1))
            wait("west controlled", lambda: west.controlled(1))
            first.attach(west)
            second.attach(east)
            first.write("west", "Watching 1", "wrong")
            second.write("east", "Watching 1", "wrong")
            second.write("west", "Session 1", "one")
            first.write("east", "Session 1", "one")
            written("west-1", ["one"])
            written("east-1", ["one"])
            commands(cli, first, agent, taken, east, west)
            for writer, there in zip(writers, (None, east, west), strict=True):
                take_over(cli, first, writer, there)
            promote(first, second, east)
            close(wid)
        reopen(cli, first, east, west)
        reopen_sessions(cli, first, agent)
        restore(cli, first, agent, east, west)
    finally:
        for writer in writers:
            writer.stop.set()
    counts = [writer.finish() for writer in writers]
    assert min(counts) > 9, counts
    assert len(list(OUT.iterdir())) == 8
    written("here-1", ["here", "again", "again"])
    written("east-1", ["one", "two", "three", "four"])
    written("west-1", ["one", "two"])
    written("east-3", ["split", "again"])
    written("west-3", ["split", "again"])
    print(
        f"Two windows, a cut line and scripts with {counts} lines hit only their PTYs"
    )


def commands(cli, first, agent, taken, east, west):
    """The same session numbers exist on every host."""
    pane = ("--pane", first.panes["east", 1], *first.where)
    assert "No terminal there" in cli.fails(MISSING, "terminal", "send", *pane, "wrong")
    for command in ("message", "draft"):
        refused = cli.fails(DENIED, "agent", command, *pane, "wrong")
        assert "runs on another host" in refused, refused
    # The window here controls session 1 of east, not the command line there.
    wrong = ("terminal", "send", "--enter", "--session", 1, "echo wrong >>$O")
    for there in (east, west):
        refused = there.cli(*wrong)
        assert refused.returncode == DENIED, refused
        assert "another device" in refused.stderr, refused
    # A terminal of east is in front, but the number means the agent here.
    cli.text(*agent.on("message", "hello", "--wait", "--timeout", 20), *first.where)
    assert agent.received() == paste("hello")
    cli.text(*agent.on("view", "chat"), *first.where)
    cli.text(*agent.on("draft", "for you"), *first.where)
    assert agent.received() == paste("hello")

    # Somebody else controls this one.
    cli.api.call("claim", id=taken.session)
    refused = cli.fails(FAILED, *taken.on("message", "wrong"), *first.where)
    assert "Nothing was sent" in refused, refused
    cli.fails(DENIED, "terminal", "send", "wrong", "--session", taken.session)
    assert taken.received() == b""
    cli.api.call("close", id=taken.session)
    cli.api.call("watch")


def take_over(cli, first, writer, there):
    """Another device controls the terminal of a script for a while."""
    if there:
        first.attach(there, 2)
    else:
        cli.api.call("claim", id=2)
    writer.progress(writer.refused)
    written(writer.file, writer.sent)
    if there:
        pane = first.panes.pop((there.name, 2))
        cli.text("pane", "close", "--keep", "--pane", pane, *first.where)
    else:
        cli.api.call("watch")
    writer.progress(writer.sent)


def promote(first, second, east):
    """The line to east breaks. The observer returns first and takes control."""
    assert east.cut() == 2
    wait("east released", lambda: not east.controlled(1))
    first.show("east", "Session 1")
    send("echo lost >>$O")
    second.show("east", "Watching 1")
    send("echo lost >>$O")
    # The other host goes on.
    second.write("west", "Session 1", "two")
    written("west-1", ["one", "two"])

    second.show("east", "Watching 1")
    x("key", "F5")
    # Without a connection, Reconnect is there in another color.
    # Most pixels of the thin letters are blended, so few have the exact color.
    wait("Take control", lambda: pixels((255, 214, 154), (690, 16, 800, 37)))
    assert not east.controlled(1), "an observer took control by itself"
    take_control()
    title(second.wid, "Session 1 · east")
    wait("east controlled", lambda: east.controlled(1))
    # The former controller connects, but cannot have the terminal.
    first.show("east", "Session 1")
    at_rest()
    links, before = len(east.links), screen().crop(STATUS).tobytes()
    x("key", "F5")
    wait("another connection", lambda: len(east.links) == links + 1)
    wait("a reason", lambda: screen().crop(STATUS).tobytes() != before)
    at_rest()
    assert not terminal_active(), "two controllers"
    send("echo wrong >>$O")
    second.write("east", "Session 1", "two")
    written("east-1", ["one", "two"])

    # Once the other window leaves, the same pane works again.
    pane = ("--pane", second.panes["east", 1], *second.where)
    second.cli.text("pane", "close", "--keep", *pane)
    wait("east released", lambda: not east.controlled(1))
    first.show("east", "Session 1")
    x("key", "F5")
    wait("east controlled", lambda: east.controlled(1))
    wait("a live terminal", terminal_active)
    click(780, 145)  # Typing goes on after a look at the screen.
    first.write("east", "Session 1", "three")
    written("east-1", ["one", "two", "three"])


def reopen(cli, first, east, west):
    """A tab with a terminal of each host comes back as it was."""
    home = first.panes["here", 1]
    for there, side in ((east, "right"), (west, "down")):
        first.attach(there, 3)
        move = ("--pane", first.panes[there.name, 3], "--beside", home, "--side", side)
        cli.text("pane", "move", *move)

    def tab():
        panes = cli.json("pane", "list")["panes"]
        number = next(p["tab"] for p in panes if p["active"])
        return [p for p in panes if p["tab"] == number]

    def write(here, there):
        first.write("here", "Session 1", here)
        first.write("east", "Session 3", there, 3)
        first.write("west", "Session 3", there, 3)

    write("here", "split")
    before = tab()
    assert len(before) == 3, before
    cli.text("tab", "close", "--keep")
    wait("released", lambda: not (east.controlled(3) or west.controlled(3)))
    focus(first.wid)
    x("key", "ctrl+alt+shift+t")
    wait("three terminals", lambda: len(tab()) == 3)
    wait("control of both", lambda: east.controlled(3) and west.controlled(3))
    same = ("host", "instance", "session", "watching", "cols", "rows", "active")
    after = tab()
    assert [[p[key] for key in same] for p in after] == [
        [p[key] for key in same] for p in before
    ], (before, after)
    for pane in after:
        first.panes[pane["host"] or "here", pane["session"]] = pane["pane"]
    write("again", "again")


def reopen_sessions(cli, first, agent):
    """Sessions comes back with this computer, although east is in front."""
    east = first.panes["east", 1]
    cli.text("terminal", "rename", "--pane", agent.pane, "only-here")

    def panes():
        return {p for tab in cli.json("tab", "list")["tabs"] for p in tab["panes"]}

    before = panes()
    for command in (("tab", "new"), ("pane", "split", "right", "--pane", east)):
        first.show("here", "Session 1")
        view = cli.json(*command, "--tool", "sessions", "--focus")["pane"]
        title(first.wid, "Sessions")
        sleep(1)
        first.show("east", "Session 1")
        cli.text("pane", "close", "--pane", view)
        x("sleep", 0.5, "key", "ctrl+alt+shift+t")
        title(first.wid, "Sessions")
        sleep(1)
        capture("sessions-reopened")
        # The list of another host has nothing of this name.
        x("key", "ctrl+f")
        x("type", "only-here")
        x("sleep", 0.3, "key", "Return")
        title(first.wid, "Session 3")
        (view,) = panes() - before
        cli.text("pane", "close", "--pane", view)


def restore(cli, first, agent, east, west):
    """A window that opens again has the terminals here and dials no host."""
    # The draft of the command still waits for the user, who removes it.
    cli.text("pane", "focus", "--pane", agent.pane)
    check_kept_draft("for you")
    x("key", "ctrl+a", "BackSpace")
    assert agent.received() == paste("hello")

    saved = cli.json("layout", "save", "mixed")
    assert (saved["panes"], saved["omitted"]) == (2, 4), saved
    first.show("east", "Session 3", 3)
    close(first.wid)
    wait("east released", lambda: not (east.controlled(1) or east.controlled(3)))
    wait("west released", lambda: not (west.controlled(1) or west.controlled(3)))
    links = len(east.links) + len(west.links)
    with window(cli=[APP]) as wid:
        new = Side(cli, wid)
        panes = cli.json("pane", "list")["panes"]
        assert [p["session"] for p in panes] == [1, 3], panes
        new.panes["here", 1] = panes[0]["pane"]
        new.write("here", "Session 1", "again")
        assert len(east.links) + len(west.links) == links, "the window dialed"
        new.attach(east)
        new.write("east", "Session 1", "four")
        written("east-1", ["one", "two", "three", "four"])
        close(wid)


# Reports the mouse in pixels, marks the cell in row 21 and column 41, writes what
# the test puts into a pipe and keeps everything that it receives.
PROGRAM = """
import os, select, tty
tty.setraw(0)
os.mkfifo("commands")
commands = os.open("commands", os.O_RDWR)
os.write(1, b"\\33[?1000h\\33[?1016h\\33[21;41H\\33[48;2;250;0;250m \\33[m\\33[H")
received = open("received", "ab", 0)
while True:
    for fd in select.select([0, commands], [], [])[0]:
        data = os.read(fd, 65536)
        received.write(data) if fd == 0 else os.write(1, data)
"""


class Remote:
    """That program on a host."""

    def __init__(self, there):
        self.there = there
        argv = ["/usr/bin/python3", "-c", PROGRAM]
        home = str(there.home)
        there.api.call("spawn", argv=argv, cwd=home, cols=80, rows=24)
        self.file, self.seen = there.home / "received", 0
        wait("the program", self.file.exists)

    def notify(self, *commands):
        text = "".join(f"\x1b]99;{command}\x1b\\" for command in commands)
        with hold_reader(self.there.home / "commands") as pipe:
            pipe.write(text)

    def new(self):
        return self.file.read_bytes()[self.seen :]

    def take(self, enough):
        """What the program received since the last time, once this is true for it."""
        wait(self.there.name, lambda: enough(self.new()), timeout=10)
        data = self.new()
        self.seen += len(data)
        return data


def marks():
    """Left, top, right and bottom of the marked cells, from left to right."""
    image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).convert("RGB")
    pixels = image.load()
    marked = [
        (left, top)
        for left in range(image.width)
        for top in range(image.height)
        if pixels[left, top] == MARK
    ]
    found = []
    for left, top in marked:
        if not found or left > found[-1][2]:
            found.append([left, top, left + 1, top + 1])
        else:
            found[-1][2] = left + 1
            found[-1][3] = max(found[-1][3], top + 1)
    return found


def protocols(cli, east, west):
    """Each program hears only of its own mouse and notifications."""
    programs = [Remote(there) for there in (east, west)]
    for there in (east, west):
        cli.text("host", "add", there.name, "--socket", there.socket)
    for scale in ("1.5", "1.25", "1"):
        os.environ["GPUI_X11_SCALE_FACTOR"] = scale
        with window(cli=[APP, "attach", "--watch", "1"]) as wid:
            side = Side(cli, wid)
            for there in (east, west):
                side.attach(there)
                wait("control", lambda there=there: there.controlled(1))
            side.show("east", "Session 1")
            beside = ("--beside", side.panes["east", 1], *side.where)
            cli.text("pane", "move", "--pane", side.panes["west", 1], *beside)
            pixel_mouse(programs, float(scale))
            if os.getenv("GLADTERM_CAPTURE"):
                ImageGrab.grab().save(ROOT / f"native-ui/target/mixed-{scale}.png")
            if scale == "1":  # The helpers for the list know this size.
                notices(cli, side, programs)
            close(wid)
        for there in (east, west):
            wait("released", lambda there=there: not there.controlled(1))
    print("Pixel mouse at three scales and OSC 99 over SSH reached their own programs")


def pixel_mouse(programs, scale):
    wait("both marks", lambda: len(marks()) == 2)
    sleep(0.5)
    for program, (left, top, right, bottom) in zip(programs, marks(), strict=True):
        width, height = right - left, bottom - top
        assert abs(width - 8.4 * scale) < 1.6, (width, scale)
        for right_of, below in ((0.1, 0.1), (0.5, 0.5), (0.9, 0.9)):
            at = left + int(width * right_of), top + int(height * below)
            x("mousemove", *at, "sleep", 0.1, "click", 1)
            press = re.fullmatch(
                rb"\x1b\[<0;(\d+);(\d+)M\x1b\[<0;\1;\2m",
                program.take(lambda data: data.endswith(b"m")),
            )
            # Cells of 9 by 19 pixels, counted from 1. One of them can be lost to
            # rounding, and one because a drawn cell covers whole screen pixels.
            column = 40 * 9 + (at[0] - left) / width * 9 + 1
            row = 20 * 19 + (at[1] - top) / height * 19 + 1
            assert abs(int(press[1]) - column) <= 2, (press[0], column, scale)
            assert abs(int(press[2]) - row) <= 2, (press[0], row, scale)
    assert not any(program.new() for program in programs)


def notices(cli, side, programs):
    def listed():
        entries = cli.json("notification", "list", *side.where)["notifications"]
        return {entry["title"]: entry["pane"] for entry in entries}

    cli.text("tab", "new", "--focus", *side.where)
    for program in programs:
        program.notify("i=q:p=?;", f"i=1:a=report:c=1;From {program.there.name}")
        answer = program.take(lambda data: data.endswith(b"\\"))
        assert answer.startswith(b"\x1b]99;i=q:p=?;a=focus,report:c=1:"), answer
        assert answer.count(b"\x1b]99;") == 1, answer
    expected = {
        f"{name} · 1 · From {name}": pane for (name, _), pane in side.panes.items()
    }
    wait("both notifications", lambda: listed() == expected)
    # Both use the same name. Opening the one of west shows the tab with both
    # panes. That reads the other one, but its program learns of no click.
    open_notifications()
    x("key", "Return")
    heard = [
        program.take(lambda data: data.endswith(b"i=1:p=close;\x1b\\"))
        for program in programs
    ]
    closed = b"\x1b]99;i=1:p=close;\x1b\\"
    assert heard == [closed, b"\x1b]99;i=1;\x1b\\" + closed], heard
    title(side.wid, "Session 1 · west")
    assert listed() == {}
    sleep(0.5)
    assert not any(program.new() for program in programs)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    OUT.mkdir()
    # Never reach an agent that is installed on this computer.
    install()
    ssh = BIN / "ssh"
    ssh.write_text(SSH)
    ssh.chmod(0o700)
    os.environ["PATH"] = f"{BIN}:{os.environ['PATH']}"
    exercise = protocols if "--protocols" in sys.argv else mixed
    with (
        host("east", f"gladterm-{os.getuid()}/control") as east,
        host("west", "own/place.sock") as west,
    ):
        main(lambda cli: exercise(cli, east, west))
