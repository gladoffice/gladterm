"""Test shell routing and offline marks with local ACP fixtures, not vendor services."""

import os
import subprocess as sp
from contextlib import closing
from pathlib import Path

from crash import window
from editor import clipboard
from flow import CLI, ROOT, Connection, click, count, screen, terminal_active, wait, x
from workspace import send, title

from tests.opencode_acp import ready
from tests.test_acp import STATUS_AGENT
from tests.test_daemon import visible


def exercise(api, wid):
    def shell():
        frame = api.call("poll", id=1, after=0, wait=0)
        return (
            terminal_active()
            and "inline" not in frame
            and "bracketed" in frame["modes"]
        )

    wait("interactive shell", shell)
    for program in ("kimi", "qwen"):
        send(program)
        wait(f"{program} ACP fixture ready", ready)
        (session,) = api.call("list", agents=True)["sessions"]
        assert session["agent"] == program
        for rect in [(56, 14, 96, 42), (10, 59, 49, 92)]:
            wait("agent icon", lambda r=rect: count((245, 247, 250), r) > 24)
            assert count((0, 0, 0), rect) > 5
        send("status please")
        wait(
            "reported usage", lambda: count((56, 189, 248), (776, 814, 940, 834)) >= 15
        )
        wait("turn finished", ready)
        click(585, 74)
        wait("return to same shell", shell)
    send("echo $((23*17))")
    wait(
        "shell output",
        lambda: "\n391\n" in visible(api.call("poll", id=1, after=0, wait=0)),
    )
    # A delayed launch must not redirect keystrokes from Sessions to Chat.
    send('until test -f "$HOME/start"; do sleep 0.05; done; kimi')
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "ctrl+f")
    x("type", "before")
    (Path.home() / "start").touch()
    wait("inline Chat behind Sessions", ready)
    x("type", "after")
    x("key", "ctrl+a", "ctrl+c")
    wait("Sessions search retained focus", lambda: clipboard() == "beforeafter")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    home = Path.home()
    control = home / f"gladterm-{os.getuid()}/control"
    for name, args in [("kimi", ["acp"]), ("qwen", ["--acp", "--experimental-skills"])]:
        path = home / name
        path.write_text(
            f"#!/usr/bin/python3 -u\nimport sys\nassert sys.argv[1:] == {args!r}\n"
            + STATUS_AGENT
        )
        path.chmod(0o700)
    env = dict(os.environ, PATH=f"{home}:/usr/bin:/bin", SHELL="/bin/bash")
    with sp.Popen([CLI[0], "serve"], cwd=home, env=env) as daemon:
        try:
            wait("service", control.is_socket)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[CLI[0], "open", "--cd", home]) as wid,
            ):
                try:
                    exercise(api, wid)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-acp-shortcuts.png")
                    raise
        finally:
            daemon.terminate()
    print("Two local ACP fixtures launched from bare names and returned to Bash.")
