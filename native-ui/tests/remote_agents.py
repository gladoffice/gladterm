"""Move stock CLI menu focus over SSH without logging in or submitting a choice.

Run with claude or codex and the path of the program. Claude Code calls
api.anthropic.com before it shows this menu, so CI runs only codex.
"""

import os
import sys
from pathlib import Path

from crash import serve, window
from flow import CLI, SOCKET, wait, x

from tests.ssh_tunnel import tunnel
from tests.test_daemon import visible


def exercise(api, remote, executable, marker, first, second):
    job = api.call("spawn", argv=[executable], cols=100, rows=40)
    sid = job["id"]

    def selected(label):
        text = visible(api.call("poll", id=sid, after=0, wait=0))
        return any(marker in line and label in line for line in text.splitlines())

    def controlled():
        (session,) = api.call("list")["sessions"]
        assert session["pid"] == job["pid"] and not session["exit"]
        return session["controlled"]

    api.call("claim", id=sid)
    try:
        wait(first, lambda: selected(first), timeout=30)
    except TimeoutError:
        print(visible(api.call("poll", id=sid, after=0, wait=0)))
        raise
    api.call("watch")
    with window(sid, cli=[CLI[0], "--socket", str(remote)]):
        wait("SSH controller", controlled)
        x("key", "Down")
        wait(second, lambda: selected(second))

    wait("SSH controller released", lambda: not controlled())
    with window(sid):
        wait("local controller", controlled)
        assert selected(second)
        x("key", "Up")
        wait(first, lambda: selected(first))
    wait("local controller released", lambda: not controlled())
    api.call("claim", id=sid)
    api.call("close", id=sid)
    print(f"Same process, SSH down and local up verified for {first}")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    name, binary = sys.argv[1:]
    menu = {
        "claude": ("❯", "Auto (match terminal)", "Dark mode"),
        "codex": (">", "1. Sign in with ChatGPT", "2. Sign in with Device Code"),
    }[name]
    remote = Path.home() / "via-ssh"
    with serve() as (_, api), tunnel(SOCKET, remote):
        exercise(api, remote, str(Path(binary).absolute()), *menu)
