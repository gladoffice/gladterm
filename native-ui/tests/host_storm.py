"""Lose several hosts at once and in the middle of a reconnect.

Every service has a session 1. No key may reach another one than the tab shows,
and nobody gets control without asking. A small program stands in for ssh.
"""

import json
import os
import signal
import subprocess as sp
from contextlib import closing, contextmanager
from pathlib import Path
from threading import Thread
from time import sleep

from cli import APP, BASH, FAILED, HOME, main
from cli_host import state
from crash import window
from flow import (
    Connection,
    click,
    count,
    keep_sessions,
    screen,
    visible_windows,
    wait,
    x,
)
from sessions import close_window

from tests.processes import wait_for_service
from tests.test_daemon import visible

# Forwards the socket like ssh -L. TARGET.hold delays every claim on that host.
SSH = """#!/usr/bin/python3 -I
import os, socket, sys, threading, time
target = os.environ["HOME"] + "/" + sys.argv[-1]
local, remote = sys.argv[sys.argv.index("-L") + 1].split(":")
def copy(source, dest, asks):
    try:
        while data := source.recv(65536):
            while asks and b'"op":"claim"' in data and os.path.exists(target + ".hold"):
                open(target + ".waiting", "w").close()
                time.sleep(0.02)
            dest.sendall(data)
        dest.shutdown(socket.SHUT_WR)
    except OSError:
        pass
listener = socket.socket(socket.AF_UNIX)
with open(target + ".pid", "w") as file:
    file.write(str(os.getpid()))
listener.bind(local + "~")
listener.listen()
os.rename(local + "~", local)  # A window takes the file as ready.
while True:
    client = listener.accept()[0]
    server = socket.socket(socket.AF_UNIX)
    server.connect(remote)
    for ends in ((client, server, True), (server, client, False)):
        threading.Thread(target=copy, args=ends, daemon=True).start()
"""


class Host:
    def __init__(self, name):
        self.name = name
        self.directory = HOME / f"host-{name}"
        self.directory.mkdir(mode=0o700)
        self.socket = self.directory / "control"
        self.start()

    def start(self):
        self.service = sp.Popen([APP, "--socket", self.socket, "serve"], cwd=HOME)
        wait_for_service(self.service, self.socket)
        self.api = Connection(str(self.socket))
        # As wide as the window, so that no answer wraps.
        self.api.call("spawn", argv=BASH, cwd=str(HOME), cols=100, rows=30)
        wait("shell", lambda: "$" in self.text())

    def stop(self):
        self.api.close()
        self.service.terminate()
        self.service.wait(5)

    def text(self):
        return visible(self.api.call("poll", id=1, after=0, wait=0))

    def controlled(self):
        return self.api.call("list")["sessions"][0]["controlled"]

    def file(self, kind):
        return HOME / f"{self.name}.{kind}"

    def lose(self):
        """Cut the line, as a sleeping laptop or a dead network does."""
        os.kill(int(self.file("pid").read_text()), signal.SIGKILL)

    def hold(self):
        self.file("waiting").unlink(missing_ok=True)
        self.file("hold").touch()

    def release(self):
        self.file("hold").unlink()


def exercise(cli):
    alpha, beta = Host("alpha"), Host("beta")
    try:
        for host in (alpha, beta):
            cli.text("host", "add", host.name, "--socket", host.socket)
        overlap(cli, alpha, beta)
        storm(cli, alpha, beta)
        observer(cli, beta)
    except Exception:
        screen().save("native-ui/target/failed-host-storm.png")
        raise
    finally:
        for host in (alpha, beta):
            host.stop()


def shown(cli, text):
    wait(f"title with {text}", lambda: text in x("getwindowname", cli.wid))


def run(command):
    click(400, 500)  # A new connection waits for a click before it takes keys.
    x("type", command)
    x("key", "Return")


def local_text(cli):
    return visible(cli.api.call("poll", id=1, after=0, wait=0))


def open_tab(cli, host, *more):
    return cli.json("host", "open", host.name, "--attach", 1, "--focus", *more)


def select(cli, tab, text):
    cli.text("tab", "focus", "--tab", tab)
    shown(cli, text)
    sleep(0.3)  # The title changes before the next frame.


def overlap(cli, alpha, beta):
    """A tab of another host opens before a reconnect has its answer."""
    open_tab(cli, alpha)
    shown(cli, "alpha")
    wait("control of alpha", alpha.controlled)
    alpha.lose()
    wait("alpha released", lambda: not alpha.controlled())
    sleep(0.3)

    alpha.hold()
    beta.hold()
    opened = []
    command = Thread(target=lambda: opened.append(open_tab(cli, beta)))
    command.start()
    wait("claim of beta on its way", beta.file("waiting").exists)
    x("key", "F5")
    wait("claim of alpha on its way", alpha.file("waiting").exists)
    beta.release()
    command.join(20)
    assert opened, "No answer to host open"
    # Nor can a command take the tab away or select another one now.
    cli.fails(FAILED, "tab", "close", "--keep", "--tab", 2)
    alpha.release()
    wait("control of alpha", alpha.controlled)
    sleep(0.5)
    assert beta.controlled(), "The tab of beta lost its connection"
    shown(cli, "alpha")
    select(cli, 3, "beta")
    run("echo only-$((6*7))")
    wait("answer of beta", lambda: "only-42" in beta.text())
    assert "only-" not in alpha.text() + local_text(cli)
    select(cli, 2, "alpha")
    run("echo first-$((6*7))")
    wait("answer of alpha", lambda: "first-42" in alpha.text())
    assert "first-" not in beta.text() + local_text(cli)


def storm(cli, alpha, beta):
    """All lines drop. Then one service is new and one session has a new owner."""
    alpha.lose()
    beta.lose()
    wait("both released", lambda: not alpha.controlled() and not beta.controlled())
    alpha.stop()
    alpha.start()
    beta.api.call("claim", id=1)
    sleep(0.3)
    x("type", "never-sent")
    for tab, name in ((2, "alpha"), (3, "beta")):
        select(cli, tab, name)
        x("key", "F5")
        sleep(1)
        shown(cli, name)
        run("echo never-sent")
    assert not alpha.controlled(), "Took a session of the new service"
    beta.api.call("watch")
    assert not beta.controlled(), "Took a session from its new owner"

    # The session on this computer never noticed.
    select(cli, 1, "Session 1")
    run("echo local-$((6*7))")
    wait("answer of this computer", lambda: "local-42" in local_text(cli))

    select(cli, 3, "beta")
    x("key", "F5")
    wait("control after the other owner left", beta.controlled)
    sleep(0.3)
    run("echo again-$((6*7))")
    wait("answer of beta", lambda: "again-42" in beta.text())
    for text in (alpha.text(), beta.text(), local_text(cli)):
        assert "never-sent" not in text, text
    cli.text("tab", "close", "--keep", "--tab", 3)
    cli.text("tab", "close", "--keep", "--tab", 2)
    wait("beta released", lambda: not beta.controlled())


def observer(cli, beta):
    """A tab that only watches does not take over when the owner disappears."""
    open_tab(cli, beta, "--watch")
    shown(cli, "Watching 1")
    owner = Connection(str(beta.socket))
    owner.call("claim", id=1)
    beta.lose()
    wait("lost", lambda: state(cli, "beta") == "lost")
    owner.close()
    wait("no owner", lambda: not beta.controlled())
    x("key", "F5")
    wait("connected", lambda: state(cli, "beta") == "connected")
    shown(cli, "Watching 1")
    # New output arrives, so what follows is not the silence of a lost connection.
    beta.api.call("claim", id=1)
    bar = rb"printf '\e[48;2;255;0;255m%60s\e[0m\n'" + b"\r"
    beta.api.call("input", id=1, data=list(bar))
    wait("new output", lambda: count((255, 0, 255), (0, 60, 940, 840)) > 2000)
    beta.api.call("watch")
    wait("released", lambda: not beta.controlled())
    run("echo watched")
    sleep(0.3)
    assert not beta.controlled() and "watched" not in beta.text()


@contextmanager
def service():
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait_for_service(daemon, control)
            with closing(Connection(str(control))) as api:
                yield daemon, api
        finally:
            if daemon.poll() is None:
                daemon.kill()
                daemon.wait()
            control.unlink(missing_ok=True)


def replaced():
    """A saved tab of an ended service must not take a session of the next one."""
    saved = HOME / ".local/state/gladterm/last-window.json"
    saved.unlink(missing_ok=True)

    def spawn(api):
        return api.call("spawn", argv=BASH, cwd=str(HOME), cols=100, rows=30)["id"]

    def controlled(api):
        return [s["id"] for s in api.call("list")["sessions"] if s["controlled"]]

    def command(*args):
        output = sp.check_output([APP, *map(str, args), "--json"], text=True)
        return json.loads(output)

    with service() as (first, api):
        assert spawn(api) == 1
        with window(cli=[APP, "attach", "1"]) as wid:
            wait("control", lambda: controlled(api) == [1])
            pid = x("getwindowpid", wid)
            wait(
                "command line",
                lambda: sp.run([APP, "window", "list"], check=False).returncode == 0,
            )
            old = command("window", "list")["windows"][0]["window"]
            new = command("window", "new")["window"]
            wait("two windows", lambda: controlled(api) == [1, 2])
            first.kill()
            first.wait()
            (HOME / f"gladterm-{os.getuid()}/control").unlink()
            with service() as (_, api):
                # Something else runs in the first session. The new window goes
                # on with this service, then the offline tab joins it.
                assert spawn(api) == 1
                sleep(0.5)
                command("tab", "new", "--tool", "files", "--focus", "--window", new)
                command("tab", "close", "--keep", "--tab", 1, "--window", new)
                other = next(w for w in visible_windows(wid) if w != wid)
                x("windowraise", other, "windowfocus", "--sync", other)
                x("key", "ctrl+shift+t")
                wait("tab on the new service", lambda: controlled(api) == [2])
                command("tab", "move", "--to-window", new, "--window", old)
                wait(
                    "one window",
                    lambda: len(command("window", "list")["windows"]) == 1,
                )
                wid = x("search", "--onlyvisible", "--pid", pid).splitlines()[0]
                close_window(wid)
                wait("saved layout", saved.is_file)
                wait("released", lambda: not controlled(api))
                tabs = [tab["id"] for tab in json.loads(saved.read_text())["tabs"]]
                assert 2 in tabs and 1 not in tabs, tabs
                with window(cli=[APP]):
                    wait("restored tab", lambda: 2 in controlled(api))
                    sleep(0.5)
                    assert controlled(api) == [2]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    programs = Path.home() / "bin"
    programs.mkdir()
    (programs / "ssh").write_text(SSH)
    (programs / "ssh").chmod(0o700)
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    os.environ["SHELL"] = "/bin/bash"
    keep_sessions()
    main(exercise)
    replaced()
    print(
        "Lost hosts, a new owner and a new service never got a key or a claim by mistake."
    )
