"""Resize a window that waits for its first terminal, as after a restart of the computer."""

import json
import os
import socket
from contextlib import suppress
from pathlib import Path
from threading import Thread
from time import sleep

from crash import serve, window
from flow import SOCKET, keep_sessions, title, wait, x
from sessions import close_window

SAVED = Path.home() / ".local/state/gladterm/last-window.json"
SETTINGS = Path.home() / ".config/gladterm/settings.json"
waiting = []


def forward(source, target, slow):
    with suppress(OSError):
        while data := source.recv(65536):
            if slow and slow in data:
                waiting.append(True)
                sleep(3)
            target.sendall(data)
    with suppress(OSError):
        target.shutdown(socket.SHUT_WR)


def slow_service(slow=b'"spawn"'):
    """Stand before the service and let such a request take three seconds."""
    real = SOCKET + ".real"
    os.rename(SOCKET, real)
    door = socket.socket(socket.AF_UNIX)
    door.bind(SOCKET)
    os.chmod(SOCKET, 0o600)
    door.listen(16)

    def run():
        while True:
            client = door.accept()[0]
            server = socket.socket(socket.AF_UNIX)
            server.connect(real)
            for pair in (client, server, slow), (server, client, None):
                Thread(target=forward, args=pair, daemon=True).start()

    Thread(target=run, daemon=True).start()


def docked():
    return json.loads(SAVED.read_text())["docks"]["slots"][0]["items"]


def opens_without_fonts():
    """The window does not wait for a folder with fonts that never answers."""
    programs = Path.home() / "slow"
    programs.mkdir()
    asked, release = programs / "asked", programs / "release"
    query = programs / "fc-match"
    query.write_text(
        f"#!/bin/sh\ntouch {asked}\nuntil [ -e {release} ]; do sleep 0.1; done\n"
    )
    query.chmod(0o755)
    path = os.environ["PATH"]
    os.environ["PATH"] = f"{programs}:{path}"
    try:
        with window() as wid:
            wait("the question about the font", asked.exists)
            title(wid, "Session 1")
            release.touch()
            sleep(0.5)
            title(wid, "Session 1")
            close_window(wid)
    finally:
        release.touch()
        os.environ["PATH"] = path


def opens_slowly(session="1"):
    waiting.clear()
    with window() as wid:
        wait("the first terminal is on its way", lambda: waiting)
        # The window has read the layout. It must write a new one.
        SAVED.unlink(missing_ok=True)
        for size in (900, 640), (1200, 800):
            x("windowsize", wid, *size)
            sleep(0.4)
        title(wid, f"Session {session}")
        close_window(wid)
        wait("saved again", lambda: SAVED.is_file() and docked())


def main():
    keep_sessions()
    with serve():
        opens_without_fonts()
        SAVED.unlink(missing_ok=True)
    with serve():
        with window() as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+b")
            sleep(1)
            close_window(wid)
            wait("saved", SAVED.is_file)
        assert docked()
    with serve():
        slow_service()
        opens_slowly()
        # The sidebar of a window without a saved layout waits the same way.
        SAVED.unlink()
        options = json.loads(SETTINGS.read_text())
        SETTINGS.write_text(json.dumps(options | {"default_sidebar": True}))
        opens_slowly("2")
    print("A window with docks waited for its first terminal")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    main()
