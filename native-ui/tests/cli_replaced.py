"""A window stays open while another service takes over its socket."""

import os
import subprocess as sp
from contextlib import closing, contextmanager

from cli import APP, BASH, HOME, MISSING, Agent, Cli, rules
from crash import window
from flow import Connection, keep_sessions, wait, x

from tests.processes import wait_for_service

CONTROL = HOME / f"gladterm-{os.getuid()}/control"


@contextmanager
def serve():
    command = [APP, "serve", "--engine", os.environ["GLADTERM_ENGINE"]]
    with sp.Popen(command, cwd=HOME, env=os.environ | {"SHELL": "/bin/bash"}) as child:
        try:
            wait_for_service(child, CONTROL)
            with closing(Connection(str(CONTROL))) as api:
                yield child, api
        finally:
            child.terminate()


def exercise():
    with serve() as (service, api):
        old = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
        with window(old, cli=(APP,)) as wid:
            cli = Cli(api, wid)
            pane = cli.active()
            x("type", "echo from the old service")
            x("key", "Return")
            wait("text", lambda: "from the old" in cli.text("cli", "get-text"))
            tool = cli.json("tab", "new", "--tool", "files")["pane"]
            service.terminate()
            service.wait(timeout=10)
            wait("socket is gone", lambda: not CONTROL.exists())
            with serve() as (_, api):
                replaced(cli, api, pane, tool, old)


def replaced(cli, api, pane, tool, old):
    rules(read="allow")
    agent = Agent(api)
    assert agent.session == old, "the numbers do not repeat"
    # The window still shows the text. The new service knows nothing about it.
    for command in (
        ("cli", "--window", cli.window, "get-text", "--pane-id", pane),
        ("terminal", "selection", "--window", cli.window, "--pane", pane),
    ):
        code, out, err = agent.run(*command)
        assert code == 0, (command, code, err)
        if "get-text" in command:
            assert "from the old service" in out
    # The same number is another terminal, so it is not shown here already.
    cli.text("pane", "focus", "--pane", tool)
    placed = cli.json("tab", "new", "--watch", "--attach", agent.session)
    assert placed["session"] == agent.session and placed["pane"] != pane
    cli.fails(1, "tab", "new", "--watch", "--attach", agent.session)
    cli.fails(MISSING, "tab", "new", "--attach", 99)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    exercise()
