"""Run local ACP programs from the default Bash in a private desktop."""

import os
import signal
import subprocess as sp
from contextlib import closing, contextmanager
from pathlib import Path

import classic
from crash import window
from flow import CLI, Connection, chat_active, count, screen, terminal_active, wait

from tests.test_acp import STATUS_AGENT


@contextmanager
def desktop(name):
    home = Path.home()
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
    with sp.Popen([CLI[0], "serve"], cwd=home, env=env) as daemon:
        try:
            wait("service", control.is_socket)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[CLI[0], "open", "--cd", home]) as wid,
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
    return chat_active() and count(classic.ACCENT, (700, 700, 930, 855)) > 440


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
