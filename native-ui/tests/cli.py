"""Shared setup for the tests of `gladterm GROUP COMMAND`, one file per group."""

import json
import os
import subprocess as sp
from contextlib import closing
from pathlib import Path
from shlex import quote

from crash import window
from flow import ROOT, Connection, hold_reader, keep_sessions, wait, x

from tests.processes import wait_for_service

APP = ROOT / "gladterm"
HOME = Path.home()
BASH = ["/bin/bash", "--noprofile", "--norc", "-i"]

FAILED, TIMEOUT, MISSING, UNKNOWN, DENIED, USAGE = range(1, 7)

# Named like an agent, so that the service treats its commands as an agent's.
AGENT = """
while read -r line < "$1/commands"; do
    eval "$line"
done
"""


def rules(**levels):
    """Set the rules for agents, such as rules(read="allow", input="deny").

    Without this an agent has to wait for a person, except for layout.
    """
    path = HOME / ".config/gladterm/settings.json"
    settings = json.loads(path.read_text())
    settings |= {f"agent_{level}": rule for level, rule in levels.items()}
    new = path.with_suffix(".new")
    new.write_text(json.dumps(settings))
    new.replace(path)


class Agent:
    """A stand-in for Claude Code in its own session. It runs our commands."""

    def __init__(self, api, name="claude"):
        self.dir = HOME / f"agent-{name}"
        self.dir.mkdir()
        os.mkfifo(self.dir / "commands")
        script = self.dir / name
        script.write_text(AGENT)
        self.calls = 0
        self.session = api.call(
            "spawn",
            argv=["/bin/bash", str(script), str(self.dir)],
            cwd=str(HOME),
            cols=80,
            rows=24,
        )["id"]

    def start(self, *args, app=(APP,)):
        """Run gladterm in the agent. The result of `finish` belongs to it."""
        self.calls += 1
        base = self.dir / str(self.calls)
        line = " ".join(quote(str(arg)) for arg in (*app, *args))
        # Rename the status last. It then says that everything is written.
        line += f" >{base}.out 2>{base}.err; echo $? >{base}.tmp; mv {base}.tmp {base}.code\n"
        with hold_reader(self.dir / "commands") as commands:
            commands.write(line)
        return base

    def finish(self, base, timeout=30):
        code = Path(f"{base}.code")
        wait("command of the agent", code.exists, timeout=timeout)
        text = Path(f"{base}.out").read_text(), Path(f"{base}.err").read_text()
        return int(code.read_text()), *text

    def run(self, *args):
        return self.finish(self.start(*args))


def json_args(args):
    """Everything after -- belongs to the program."""
    at = args.index("--") if "--" in args else len(args)
    return (*args[:at], "--json", *args[at:])


class Cli:
    """The command line as the user runs it, next to one window."""

    def __init__(self, api, wid):
        self.api = api
        self.wid = wid
        self.window = int(x("getwindowpid", wid))

    def result(self, *args):
        return sp.run(
            [APP, *map(str, args)],
            check=False,
            capture_output=True,
            text=True,
            timeout=30,
        )

    def text(self, *args):
        p = self.result(*args)
        assert p.returncode == 0, (args, p.returncode, p.stderr)
        return p.stdout

    def json(self, *args):
        return json.loads(self.text(*json_args(args)))

    def fails(self, code, *args):
        """Expect an exit code. Returns the message."""
        p = self.result(*json_args(args))
        assert p.returncode == code, (args, p.returncode, p.stdout, p.stderr)
        error = json.loads(p.stderr)
        assert error["error"], args
        return error["error"]

    def active(self):
        return next(
            p["pane"] for p in self.json("pane", "list")["panes"] if p["active"]
        )


def main(exercise, keep=True, start=(APP,)):
    """`keep=False` leaves the default question before a tab closes."""
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if keep:
        keep_sessions()
    control = HOME / f"gladterm-{os.getuid()}/control"
    env = os.environ | {
        "SHELL": "/bin/bash",
        "PATH": f"{ROOT}:/usr/bin:/bin",
        "PS1": "$ ",
    }
    with sp.Popen(
        [APP, "serve", "--engine", env["GLADTERM_ENGINE"]], cwd=HOME, env=env
    ) as daemon:
        try:
            wait_for_service(daemon, control)
            with closing(Connection(str(control))) as api:
                shell = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
                with window(shell["id"], cli=start) as wid:
                    exercise(Cli(api, wid))
        finally:
            daemon.terminate()
