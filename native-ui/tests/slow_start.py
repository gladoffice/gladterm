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
from workspace import send

from tests.dead_mount import dead_mount
from tests.test_daemon import visible

SAVED = Path.home() / ".local/state/gladterm/last-window.json"
SETTINGS = Path.home() / ".config/gladterm/settings.json"
REAL, LINK, GONE = (Path.home() / name for name in ("real", "link", "gone"))
EDITOR = 900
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


def save_root(root):
    """Let the next window start in this folder, as if it was saved there."""
    layout = json.loads(SAVED.read_text())
    layout["docks"]["root"] = str(root)
    panes = layout["docks"]["panes"]
    if root == LINK:
        # An Editor at the right shows a file directly in the project.
        editor = {"Tool": ["Editor", EDITOR]}
        layout["docks"]["slots"][1].update(items=[editor], selected=editor)
        panes[:] = [pane for pane in panes if pane[0] != EDITOR]
        panes.append([EDITOR, {"file": str(root / "notes.txt"), "editor": None}])
    for _, pane in panes:
        pane["root"] = str(root)
    SAVED.write_text(json.dumps(layout))


def hide_git():
    """Put Git behind Files in the left dock."""
    layout = json.loads(SAVED.read_text())
    left, _, bottom = layout["docks"]["slots"]
    left["items"] += bottom["items"]
    bottom.update(items=[], selected=None)
    SAVED.write_text(json.dumps(layout))


def opens_without_its_project(api):
    """A network folder that does not answer keeps no terminal from working."""
    with dead_mount(Path.home() / "share") as share:
        save_root(Path(share.path) / "project")
        share.dead = True
        with window() as wid:
            try:
                wait("a question to the folder", share.waiting.is_set)
                title(wid, "Session 1")
                send("echo $((8*9))")
                wait(
                    "the terminal",
                    lambda: (
                        "\n72\n" in visible(api.call("poll", id=1, after=0, wait=0))
                    ),
                )
            finally:
                share.revive()


def check_roots(expected):
    docks = json.loads(SAVED.read_text())["docks"]
    roots = [docks["root"], *(pane["root"] for _, pane in docks["panes"])]
    assert set(roots) == {str(expected)}, roots
    # Git is there too, hidden behind Files.
    left = docks["slots"][0]
    kinds = {
        item["Tool"][0]: item["Tool"][1] for item in left["items"] if "Tool" in item
    }
    panes = dict(docks["panes"])
    assert {kinds["Files"], kinds["Git"]} <= panes.keys(), docks
    assert left["selected"] == {"Tool": ["Files", kinds["Files"]]}, left
    if expected == REAL:
        assert panes[EDITOR]["file"] == str(REAL / "notes.txt"), panes


def opens_moved_projects():
    """A missing folder stays. One that is a link now becomes the real one."""
    for saved, expected in (GONE, GONE), (LINK, REAL):
        save_root(saved)
        with window() as wid:
            title(wid, "Session 1")
            sleep(1)
            SAVED.unlink()
            close_window(wid)
            wait("saved again", SAVED.is_file)
        check_roots(expected)


def main():
    keep_sessions()
    REAL.mkdir()
    (REAL / "notes.txt").write_text("notes\n")
    LINK.symlink_to(REAL)
    with serve():
        opens_without_fonts()
        SAVED.unlink(missing_ok=True)
    with serve() as (_, api):
        with window() as wid:
            title(wid, "Session 1")
            close_window(wid)
            wait("saved", SAVED.is_file)
        with window() as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+g")
            sleep(1)
            x("key", "ctrl+shift+b")
            sleep(1)
            close_window(wid)
            wait("saved", docked)
        assert docked()
        # Without a dock nothing asks the folder.
        opens_without_its_project(api)
        hide_git()
        opens_moved_projects()
    with serve():
        slow_service()
        # The docks appear only after the first terminal of the new service.
        save_root(LINK)
        opens_slowly()
        check_roots(REAL)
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
