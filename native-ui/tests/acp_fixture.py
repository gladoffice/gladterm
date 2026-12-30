"""Run local ACP programs from the default Bash in a private desktop."""

import os
import signal
import subprocess as sp
from contextlib import closing, contextmanager
from pathlib import Path

import classic
from crash import window
from flow import CLI, Connection, count, screen, terminal_active, wait

from tests.test_acp import STATUS_AGENT


@contextmanager
def desktop(name, start=None):
    """Without `start` the window is temporary and shows the home folder."""
    home = Path.home()
    start = ["open", "--cd", home] if start is None else start
    control = home / f"gladterm-{os.getuid()}/control"
    for program, args in [
        ("kimi", ["acp"]),
        ("qwen", ["--acp", "--experimental-skills"]),
    ]:
        path = home / program
        path.write_text(
            f"#!/usr/bin/python3 -u\nimport sys\nassert sys.argv[1:] == {args!r}\n"
            + STATUS_AGENT
        )
        path.chmod(0o700)
    env = dict(
        os.environ,
        GLADTERM_TEST_CLI=str(CLI[0]),
        PATH=f"{home}:/usr/bin:/bin",
        SHELL="/bin/bash",
    )

    def start(api):
        if action == "open":
            return [CLI[0], "open", "--cd", home]
        argv = ["/bin/bash", "--noprofile", "--norc"]
        shell = api.call("spawn", argv=argv, cwd=str(home), cols=80, rows=24)
        return [CLI[0], "attach", str(shell["id"])]

    with sp.Popen([CLI[0], "serve"], cwd=home, env=env) as daemon:
        try:
            wait("service", control.is_socket)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[CLI[0], *start]) as wid,
            ):
                try:
                    yield daemon, api, wid
                except Exception:
                    screen().save(f"native-ui/target/failed-{name}.png")
                    raise
        finally:
            daemon.terminate()


def chat():
    # The composer keeps its place when Sessions narrows the pane.
    return count(classic.ACCENT, (700, 700, 930, 855)) > 440


def frame(api):
    return api.call("poll", id=1, after=0, wait=0)


def at_prompt(api):
    """Bash is in front, with or without a window attached."""
    current = frame(api)
    return "inline" not in current and "bracketed" in current["modes"]


def typing(api):
    return terminal_active() and at_prompt(api)


def kill(group):
    os.killpg(group, signal.SIGKILL)
