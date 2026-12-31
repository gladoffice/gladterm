"""Look at the project of an SSH terminal over a real SSH server that only forwards.

The same path exists on both computers with other contents. The host sees its own
in a mount namespace. AT-SPI reads what the pane shows.
"""

import contextlib
import os
import shlex
import signal
import socket
import subprocess as sp
from contextlib import closing
from pathlib import Path
from threading import Thread
from time import sleep

import gi
from accessibility import accessibility_bus
from crash import shell, window
from editor import clipboard
from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    keep_sessions,
    title,
    wait,
    x,
)
from hosts import local_service
from screen_reader import everything, find, focused

from tests.processes import wait_for_service
from tests.ssh_tunnel import isolated_server

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

HOME = Path.home()
SHOP = HOME / "shop"
ROW, BUTTON = Atspi.Role.TREE_ITEM, Atspi.Role.BUTTON
# By name, xdotool adds a modifier.
F5 = "71"
UNKNOWN = b'{"error":"unknown variant `files`, expected one of `spawn`"}\n'


class Front:
    """Stands before the service of the host. `mode` makes it old or slow."""

    def __init__(self, path):
        self.mode, self.files = None, 0
        path.parent.mkdir(mode=0o700)
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(str(path))
        self.listener.listen()
        Thread(target=self.accept, daemon=True).start()

    def accept(self):
        with contextlib.suppress(OSError):
            while True:
                client = self.listener.accept()[0]
                service = socket.socket(socket.AF_UNIX)
                service.connect(SOCKET)
                Thread(target=self.ask, args=(client, service), daemon=True).start()
                Thread(target=self.copy, args=(service, client), daemon=True).start()

    def ask(self, client, service):
        with contextlib.suppress(OSError):
            for line in client.makefile("rb"):
                if line.startswith(b'{"op":"files"'):
                    self.files += 1
                    if self.mode == "old":
                        client.sendall(UNKNOWN)
                        continue
                if line.startswith(b'{"op":"list","path"') and self.mode == "slow":
                    continue
                service.sendall(line)
            service.shutdown(socket.SHUT_RDWR)

    def copy(self, service, client):
        with contextlib.suppress(OSError):
            while data := service.recv(65536):
                client.sendall(data)
            client.shutdown(socket.SHUT_RDWR)


def helpers():
    rows = sp.check_output(["ps", "-Ao", "args="], text=True).splitlines()
    return sum(row.endswith("--internal-files") for row in rows)


def shows(text):
    wait(text, lambda: text in everything())


def row(name):
    return wait(name, lambda: find(ROW, name))


def files(wid):
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    x("type", "files on the host")
    sleep(0.3)
    x("key", "Return")


def show(wid):
    files(wid)
    title(wid, "Session 1 · workstation")


def press(name):
    assert wait(name, lambda: find(BUTTON, name)).do_action(0), name


def look(name, wid):
    """The same pane in light and dark, and in a narrow window."""
    for appearance in ("light", "dark"):
        sp.run([CLI[0], "settings", "set", f"appearance={appearance}"], check=True)
        sleep(0.5)
        capture(f"{name}-{appearance}")
    x("windowsize", wid, 560, 700)
    sleep(0.5)
    capture(f"{name}-narrow")
    x("windowsize", wid, 940, 866)
    sleep(0.5)


def exercise(front, accept, ssh_pid):
    with window(1, cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        # There is no host to look at.
        files(wid)
        sleep(0.3)
        x("key", "Escape")
        title(wid, "Session 1")
        assert front.files == 0
        opened = sp.Popen(
            [CLI[0], "host", "open", "workstation", "--attach", "1", "--focus"]
        )
        with accept():
            assert opened.wait(30) == 0
            title(wid, "Session 1 · workstation")
            show(wid)
            row("only-here")
            x("key", "ctrl+c")
            wait("path of the project", lambda: clipboard() == str(SHOP))
            # The tab names the host, and the bar names both.
            shows("Files on workstation")
            shows(f"workstation:{SHOP}")
            shows("Read only")
            row("src").do_action(0)
            row("main.rs")
            x("key", "End")
            wait("last row", lambda: focused(find(ROW, "way-out")))
            x("key", "Return")
            shows("Links are not followed here.")
            x("key", "Escape")
            row("main.rs").do_action(0)
            shows("the text of the host")
            assert "the text of this computer" not in everything()
            x("key", "ctrl+c")
            wait("path", lambda: clipboard() == f"{SHOP}/src/main.rs")
            press("Copy")
            wait("text", lambda: clipboard() == "the text of the host\n")
            look("host-files", wid)
            row("photo.png").do_action(0)
            shows("No preview for files on a host yet.")
            shows("4.0 KiB")
            row("pipe").do_action(0)
            shows("Choose a regular file.")
            # Nothing runs on the host while nobody asks.
            wait("no helper", lambda: helpers() == 0)

            front.mode = "slow"
            row("empty").do_action(0)
            wait("a waiting helper", lambda: helpers() == 1)
            x("key", "ctrl+shift+w")
            wait("the view and its helper end", lambda: helpers() == 0)
            assert find(ROW, "src") is None
            front.mode = "old"
            show(wid)
            shows("GladTerm on workstation is too old to show files.")
            front.mode = None
            press("Refresh    F5")
            row("src").do_action(0)
            row("main.rs").do_action(0)
            shows("the text of the host")

            front.mode = "slow"
            row("empty").do_action(0)
            shows("The folder on workstation does not respond.")
            row("main.rs")
            front.mode = None
            press("Parent folder")
            wait("the project in its folder", lambda: focused(find(ROW, "shop")))
            shows(f"workstation:{HOME}")
            show(wid)
            row("src").do_action(0)
            row("main.rs").do_action(0)
            shows("the text of the host")
            os.kill(int(ssh_pid.read_text()), signal.SIGKILL)
        # What was read stays, and nothing dials by itself.
        front.files = 0
        row("empty").do_action(0)
        shows("Disconnected. Restore the connection")
        shows("the text of the host")
        assert front.files == 0
        front.text("the new text")
        # The terminal took the keyboard when it went offline.
        row("main.rs").do_action(0)
        x("key", F5)
        with accept():
            shows("the new text")
            assert "the text of the host" not in everything()
            # The command that leaves the host takes the view along.
            leave = [CLI[0], "host", "disconnect", "workstation"]
            sp.run(leave, check=True, timeout=30)
            wait("view gone", lambda: find(ROW, "src") is None)
            wait("no helper", lambda: helpers() == 0)
    assert (SHOP / "src/main.rs").read_text() == "the text of this computer\n"


def main():
    host = HOME / "host-shop"
    for shop, text in ((SHOP, "this computer"), (host, "the host")):
        (shop / "src").mkdir(parents=True)
        (shop / "src/main.rs").write_text(f"the text of {text}\n")
    (host / "only-here").touch()
    (host / "empty").mkdir()
    (host / "photo.png").write_bytes(b"\x89PNG\r\n\x1a\n" + bytes(4088))
    os.mkfifo(host / "pipe")
    (host / "way-out").symlink_to("/etc/passwd")
    path = HOME / "front/control"
    front = Front(path)
    front.text = lambda text: (host / "src/main.rs").write_text(f"{text}\n")
    config = HOME / ".config/gladterm"
    keep_sessions()
    (config / "hosts.json").write_text(
        f'[{{"target": "workstation", "socket": "{path}"}}]'
    )
    (config / "hosts.json").chmod(0o600)
    # The project of the host lies where this computer has another one.
    command = ["bwrap", "--dev-bind", "/", "/", "--bind", host, SHOP]
    env = {"HOME": str(HOME), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
    with (
        sp.Popen([*command, *CLI, "serve"], env=env, cwd=HOME) as service,
        local_service() as local,
        isolated_server(path) as (ssh_config, accept),
    ):
        try:
            wait_for_service(service, SOCKET)
            shell(local)
            with closing(Connection(SOCKET)) as api:
                api.call("spawn", argv=["/bin/bash"], cwd=str(SHOP), cols=80, rows=24)
            ssh_pid = HOME / "pid"
            ssh = HOME / "ssh"
            ssh.write_text(
                f"#!/bin/sh\necho $$ > {ssh_pid}\n"
                f'exec /usr/bin/ssh -F {shlex.quote(str(ssh_config))} "$@"\n'
            )
            ssh.chmod(0o700)
            os.environ["PATH"] = f"{HOME}:{os.environ['PATH']}"
            exercise(front, accept, ssh_pid)
        except Exception:
            print(everything())
            raise
        finally:
            # bwrap ends with the daemon, but not the other way around.
            sp.run(["pkill", "-P", str(service.pid)], check=False)
            service.wait(10)
    print("Files of an SSH host: tree, text, links, old and slow hosts, reconnect OK")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        main()
    finally:
        Atspi.exit()
        bus.down()
