"""Paste a long text over SSH with an upload of 0.08 Mbit/s."""

import os
import random
import re
import shlex
import socket
import subprocess as sp
from contextlib import contextmanager
from pathlib import Path
from threading import Thread
from time import sleep

from cli import APP, HOME, main
from crash import serve
from flow import SOCKET, set_clipboard, wait, x

from tests.ssh_tunnel import isolated_server
from tests.test_daemon import visible

UPLOAD = 10_000  # Bytes per second.
SIZE = 120_000
PROBE = f"stty raw -echo; printf ready; head -c {SIZE} > new; mv new got; exec cat"


@contextmanager
def slow_line(config):
    """Move the SSH port of the fixture behind a relay with this upload."""
    text = config.read_text()
    # The forwards of the user that fail are the subject of hosts.py.
    config.write_text(re.sub(r"  (Local|Remote)Forward .*\n", "", text))
    port = re.search(r"Port (\d+)", text)[1]
    with socket.create_server(("127.0.0.1", 0)) as listener:
        for file in (config, config.parent / "known"):
            new = str(listener.getsockname()[1])
            file.write_text(file.read_text().replace(port, new))

        def copy(source, target, rate):
            try:
                while data := source.recv(2048):
                    sleep(len(data) / rate if rate else 0)
                    target.sendall(data)
                target.shutdown(socket.SHUT_WR)
            except OSError:
                pass  # The other direction closed it.

        def relay():
            with (
                listener.accept()[0] as client,
                socket.create_connection(("127.0.0.1", int(port))) as server,
            ):
                down = Thread(target=copy, args=(server, client, None))
                down.start()
                copy(client, server, UPLOAD)
                down.join()

        Thread(target=relay, daemon=True).start()
        yield


def exercise(cli):
    words = random.Random(1)
    words = ["".join(words.choices("abcdefghijklmnop", k=6)) for _ in range(SIZE)]
    text = " ".join(words)[:SIZE]
    with (
        serve() as (_, remote),
        isolated_server(SOCKET) as (config, accept),
        slow_line(config),
    ):
        ssh = HOME / "bin/ssh"
        ssh.write_text(
            f'#!/bin/sh\nexec /usr/bin/ssh -F {shlex.quote(str(config))} "$@"\n'
        )
        ssh.chmod(0o700)
        argv = ["/bin/bash", "-c", PROBE]
        shell = remote.call("spawn", argv=argv, cwd=str(HOME), cols=80, rows=24)["id"]

        def screen():
            return visible(remote.call("poll", id=shell, after=0, wait=0))

        wait("program", lambda: "ready" in screen())
        cli.text("host", "add", "workstation", "--socket", SOCKET)
        attach = ("host", "open", "workstation", "--attach", str(shell), "--focus")
        with sp.Popen([APP, *attach]) as opening, accept():
            assert opening.wait(30) == 0
            wait("remote tab", lambda: "workstation" in x("getwindowname", cli.wid))
            set_clipboard(text)
            x("key", "ctrl+shift+v")
            got = HOME / "got"
            wait("whole paste", got.exists, timeout=60)
            assert got.read_text() == text
            sleep(5)  # Longer than any limit of the connection.
            hosts = cli.json("host", "list")["hosts"]
            assert [h["state"] for h in hosts] == ["connected"], hosts
            x("type", "still-here")
            wait("typing works", lambda: "still-here" in screen())
            cli.text("host", "disconnect", "workstation")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    programs = Path.home() / "bin"
    programs.mkdir()
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise)
