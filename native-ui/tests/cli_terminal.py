"""gladterm terminal in a real window."""

import json
import signal
import subprocess as sp
import time

from cli import (
    APP,
    BASH,
    DENIED,
    FAILED,
    HOME,
    MISSING,
    TIMEOUT,
    USAGE,
    Agent,
    main,
    rules,
)
from flow import wait

# A shell that marks its prompts and commands, as fish and others do.
MARKS = r"""
PS1='\[\e]133;A\a\]$ \[\e]133;B\a\]'
PS0='\e]133;C\a'
PROMPT_COMMAND='printf "\e]133;D;%s\a" $?'
"""


def new(cli, *argv, **options):
    args = [part for key, value in options.items() for part in (f"--{key}", value)]
    if argv:
        args += ["--", *argv]
    return cli.json("terminal", "new", *args)["session"]


def reads_and_runs(cli):
    rc = HOME / "marks.sh"
    rc.write_text(MARKS)
    shell = new(cli, "/bin/bash", "--noprofile", "--rcfile", rc, "-i", name="marked")
    at = ("--session", shell)
    cli.text("terminal", "wait", "--text", "$ ", *at, "--timeout", 10)

    done = cli.json(
        "terminal", "run", "echo one; echo two; (exit 3)", *at, "--timeout", 10
    )
    assert done["exit_code"] == 3 and done["source"] == "shell", done
    assert done["output"]["text"] == "one\ntwo", done
    assert cli.json("terminal", "read", "--command", *at)["text"] == "one\ntwo"
    info = cli.json("terminal", "get", *at)
    assert info["shell"] == "prompt" and info["last_exit_code"] == 3, info
    assert info["name"] == "marked" and info["cols"] == 80 and not info["controlled"], (
        info
    )

    # Output between two calls is not lost.
    sent = cli.json(
        "terminal", "send", "echo ear''ly; sleep 1; echo la''te", "--enter", *at
    )
    early = cli.json(
        "terminal",
        "wait",
        "--text",
        "early",
        "--after",
        sent["position"],
        *at,
        "--timeout",
        10,
    )
    assert early["line"] == "early", early
    time.sleep(1.5)
    late = cli.json(
        "terminal",
        "wait",
        "--regex",
        "^late$",
        "--after",
        early["position"],
        *at,
        "--timeout",
        10,
    )
    assert late["row"] > early["row"], late
    ended = cli.json("terminal", "wait", "--command", "--after", sent["position"], *at)
    assert ended["exit_code"] == 0, ended
    assert "No command" in cli.fails(FAILED, "terminal", "wait", "--command", *at)
    cli.fails(TIMEOUT, "terminal", "wait", "--text", "never", *at, "--timeout", 0.2)
    assert cli.json("terminal", "wait", "--silence", 0.2, *at)["reason"] == "silence"

    # Never add a command to text that somebody has typed.
    cli.text("terminal", "send", "rm -i ", *at)
    cli.text("terminal", "wait", "--text", "rm -i", *at, "--timeout", 10)
    assert "Unfinished" in cli.fails(FAILED, "terminal", "run", "true", *at)
    cli.text("terminal", "key", "ctrl-u", *at)
    cli.text("terminal", "wait", "--silence", 0.2, *at)

    # Long output continues without a gap and joins wrapped lines.
    long = cli.json(
        "terminal", "run", "seq 3000; printf %0200d 7; echo", *at, "--timeout", 20
    )
    assert long["output"]["earlier"] and long["exit_code"] == 0, long["output"]["first"]
    assert long["output"]["text"].splitlines()[-1] == f"{7:0200d}"
    lines, position = [], 0
    while True:
        part = cli.json("terminal", "read", "--after", position, *at)
        lines += part["text"].splitlines()
        assert part["position"] > position and not part["gap"]
        position = part["position"]
        if not part["more"]:
            break
    start = lines.index("1")
    assert lines[start : start + 3000] == [str(n) for n in range(1, 3001)]
    rows = cli.json("terminal", "read", "--lines", 4, "--wrapped", *at)[
        "text"
    ].splitlines()
    assert [len(row) for row in rows[:3]] == [80, 80, 40], rows
    assert cli.text("terminal", "find", "not-there", *at).strip() == "No matches."
    assert cli.json("terminal", "find", "not-there", *at)["matches"] == []
    found = cli.json("terminal", "find", "299", *at, "--limit", 2)
    assert found["more"] and found["matches"][0]["line"] == "299", found
    top = cli.json("terminal", "find", "^2500$", "--regex", *at)["matches"][0]["row"]
    cli.text("terminal", "scroll", "--row", top, *at)
    assert cli.json("terminal", "get", *at)["scrolled"] > 0
    cli.text("terminal", "scroll", "end", *at)

    cli.text("terminal", "clear", *at)
    assert cli.json("terminal", "read", "--after", 0, *at)["first"] > top
    cli.text("terminal", "resize", 60, 20, *at)
    info = cli.json("terminal", "get", *at)
    assert (info["cols"], info["rows"]) == (60, 20)
    cli.text("terminal", "rename", "", *at)
    assert cli.json("terminal", "get", *at)["name"] is None

    # The program is checked before the text goes out.
    cli.fails(FAILED, "terminal", "send", "x", "--program", "vim", *at)
    cli.text("terminal", "send", "sleep 60", "--enter", "--program", "bash", *at)
    wait("sleep", lambda: cli.json("terminal", "get", *at)["program"] == "sleep")
    assert "sleep" in cli.fails(FAILED, "terminal", "run", "true", *at)
    cli.fails(FAILED, "terminal", "close", *at)
    position = cli.json("terminal", "key", "ctrl-c", *at)["position"]
    ended = cli.json(
        "terminal", "wait", "--command", "--after", position, *at, "--timeout", 10
    )
    assert ended["exit_code"] == 128 + signal.SIGINT, ended
    cli.fails(FAILED, "terminal", "signal", "terminate", *at)
    cli.text("terminal", "close", *at)
    cli.fails(MISSING, "terminal", "read", *at)


def works_without_marks(cli):
    shell = new(cli, *BASH)
    at = ("--session", shell)
    cli.text("terminal", "wait", "--text", "$ ", *at, "--timeout", 10)
    done = cli.json(
        "terminal", "run", "sleep 0.3; echo out; false", *at, "--timeout", 10
    )
    assert done["exit_code"] is None and done["source"] == "process", done
    assert done["output"]["text"] == "out", done
    assert "unknown" in cli.text("terminal", "run", "true", *at, "--timeout", 10)
    cli.fails(FAILED, "terminal", "read", "--command", *at)
    done = cli.json("terminal", "run", "exit 4", *at, "--timeout", 10)
    assert done["exit_code"] == 4 and done["source"] == "session", done
    cli.fails(MISSING, "terminal", "send", "x", *at)
    cli.text("terminal", "close", *at)

    # A new session always knows the exit code.
    script = "printf '\\e[31mred\\e[0m\\n'; exit 7"
    args = (
        "terminal",
        "new",
        "--wait",
        "--timeout",
        10,
        "--",
        "/bin/bash",
        "-c",
        script,
    )
    done = cli.json(*args)
    assert done["finished"]["exit_code"] == 7, done
    ansi = cli.json("terminal", "read", "--ansi", "--session", done["session"])["text"]
    assert ansi == "\x1b[0;31mred\x1b[0m", ansi
    cli.text("terminal", "close", "--session", done["session"])
    cli.fails(
        TIMEOUT, "terminal", "new", "--wait", "--timeout", 0.3, "--", "/bin/sleep", 60
    )
    (sleeper,) = (
        t["session"]
        for t in cli.json("terminal", "list")["terminals"]
        if t["program"] == "sleep"
    )
    with sp.Popen(
        [APP, "terminal", "wait", "--end", "--session", str(sleeper), "--json"],
        stdout=sp.PIPE,
        text=True,
    ) as waiting:
        cli.text("terminal", "signal", "kill", "--session", sleeper)
        out, _ = waiting.communicate(timeout=10)
    assert json.loads(out)["reason"] == "end" and waiting.returncode == 0
    cli.text("terminal", "close", "--session", sleeper)


def default_shell_marks(cli):
    # GladTerm marks the commands of a shell that it starts itself.
    tab = cli.json("tab", "new")
    at = ("--session", tab["session"])
    wait("prompt", lambda: cli.json("terminal", "get", *at)["shell"] == "prompt")
    done = cli.json("terminal", "run", "echo mine; (exit 5)", *at, "--timeout", 10)
    assert (done["exit_code"], done["source"]) == (5, "shell"), done
    assert done["output"]["text"] == "mine", done
    cli.text("terminal", "close", "--force", *at)


def exercise(cli):
    (shell,) = cli.json("terminal", "list")["terminals"]
    assert shell["session"] == 1 and shell["agent"] is None and shell["controlled"]
    focus = cli.active()

    reads_and_runs(cli)
    works_without_marks(cli)
    default_shell_marks(cli)
    wait("first pane", lambda: cli.active() == focus)

    # The window keeps control, and both can write.
    cli.text("terminal", "run", "echo from outside", "--session", 1, "--timeout", 10)
    assert "from outside" in cli.text("terminal", "read")
    cli.fails(FAILED, "terminal", "resize", 60, 20, "--session", 1)
    assert cli.json("terminal", "get", "--session", 1)["controlled"]
    size = cli.json("terminal", "font", "increase")["size"]
    assert cli.json("terminal", "font", "decrease")["size"] == size - 1
    cli.text("terminal", "font", "reset")
    assert cli.json("terminal", "selection")["text"] is None
    cli.fails(FAILED, "terminal", "copy")

    # Another client has control. This one is not a window.
    taken = new(cli, *BASH)
    cli.api.call("claim", id=taken)
    assert "--shared" in cli.fails(DENIED, "terminal", "send", "x", "--session", taken)
    cli.fails(DENIED, "terminal", "close", "--session", taken)
    cli.text("terminal", "send", "x", "--shared", "--session", taken)
    cli.api.call("close", id=taken)

    # Wrong targets and arguments.
    cli.fails(MISSING, "terminal", "send", "x", "--session", 99)
    cli.fails(USAGE, "terminal", "key", "hyper-x", "--session", 1)
    cli.fails(USAGE, "terminal", "wait", "--session", 1)
    cli.fails(FAILED, "terminal", "send", "a\x1b[201~b", "--session", 1)

    # An agent may look at the list and at itself. The rest needs permission.
    agent = Agent(cli.api)
    code, out, err = agent.run("terminal", "list", "--json")
    assert code == 0, err
    names = {t["session"]: t["agent"] for t in json.loads(out)["terminals"]}
    assert names == {1: None, agent.session: "claude"}
    assert agent.run("terminal", "read")[0] == 0
    # cli_permission.py answers the question. Here the rules decide.
    rules(read="deny", input="deny", manage="deny")
    for command in (
        ("read", "--session", 1),
        ("send", "x", "--session", 1),
        ("run", "true", "--session", 1),
        ("close", "--force", "--session", 1),
        ("new", "--", "/bin/true"),
    ):
        assert agent.run("terminal", *command)[0] == DENIED, command
    rules(read="allow", input="allow")
    code, out, err = agent.run(
        "terminal", "run", "echo by agent", "--session", 1, "--timeout", 10
    )
    assert code == 0 and "by agent" in out, (out, err)
    assert agent.run("terminal", "clear", "--session", 1)[0] == DENIED
    assert len(cli.json("terminal", "list")["terminals"]) == 2

    # Nobody else answers the question of an agent, not even the user's shell.
    asking = "\x1b]7501;id=a:state=blocked:kind=permission\x1b\\"
    script = HOME / "asks.sh"
    script.write_text(f"printf '%s' '{asking}'\nexec cat\n")
    blocked = new(cli, "/bin/bash", script)
    wait(
        "question",
        lambda: any(
            t["session"] == blocked and t["state"] == "approval"
            for t in cli.json("terminal", "list")["terminals"]
        ),
    )
    for command in (("send", "y"), ("key", "enter"), ("run", "true")):
        assert "approval" in cli.fails(
            DENIED, "terminal", *command, "--session", blocked
        )
        code, _, err = agent.run("terminal", *command, "--session", blocked)
        assert code == DENIED and "approval" in err, err
    cli.text("terminal", "close", "--force", "--session", blocked)
    assert cli.active() == focus


if __name__ == "__main__":
    main(exercise)
