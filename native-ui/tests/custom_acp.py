"""Configure an ACP command, negotiate in isolation, then start real Chat from New.
Then add a terminal program with arguments and switch it off."""

import json
import os
import subprocess as sp
from contextlib import closing
from time import sleep

import classic
from automation import APP, BASH, HOME
from crash import window
from editor import check_kept_draft, clipboard, keys
from flow import (
    ROOT,
    Connection,
    click,
    count,
    discard_settings,
    screen,
    terminal_active,
    wait,
    x,
)
from tab_titles import paste
from workspace import send, title

from tests.opencode_acp import ready
from tests.processes import wait_for_service
from tests.test_acp import STATUS_AGENT

config = HOME / ".config/gladterm/acp.json"
programs = HOME / ".config/gladterm/tui.json"
terminal_calls = HOME / "terminal-calls"
marker = HOME / "initialized"
calls = HOME / "calls"
logo = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">\n<rect width="24" height="24" fill="#fe37ab"/>\n</svg>'
pink = (254, 55, 171)


def settings(wid, acp=True):
    wait("terminal", terminal_active)
    keys("ctrl+comma")
    title(wid, "Settings")
    keys("ctrl+5")
    sleep(0.6)
    if acp:
        keys("alt+2")
        sleep(0.3)


def fill(*values):
    for value in values:
        paste(value)
        sleep(0.65)  # Keep the X11 clipboard owner until GPUI handles the paste.
        keys("Tab")


def exercise(api, wid, command):
    title(wid, "Session 1")
    settings(wid)
    paste("unsaved-id")
    sleep(0.65)
    # A general Save on another page must leave the agent draft open.
    keys("ctrl+3", "Tab", "Tab", "space", "ctrl+s")
    sleep(0.4)
    title(wid, "Settings")
    keys("ctrl+5")
    keys("ctrl+n")  # Keep the edited form instead of starting another.
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"empty", check=True)
    keys("ctrl+a")
    keys("ctrl+c")
    wait("unsaved agent kept", lambda: clipboard() == "unsaved-id")
    keys("End")
    click(262, 725)  # Discard. A new empty form takes the text below.
    sleep(0.3)
    fill("test-cli", "Orchid", str(command), "--stdio 'literal value' '$HOME'")
    paste("<svg")
    keys("ctrl+s")
    sleep(0.4)
    assert not config.exists()
    keys("ctrl+a")
    paste(logo)
    wait("live SVG preview", lambda: count(pink, (425, 170, 924, 740)) > 1300)
    screen().save(ROOT / "native-ui/target/custom-acp.png")
    assert not calls.exists()
    keys("ctrl+Return")
    wait("ACP initialized", marker.exists, timeout=25)
    sleep(0.5)
    assert calls.read_text().splitlines() == ["initialize"]
    assert len(api.call("list")["sessions"]) == 1
    keys("ctrl+s")
    wait("saved", config.exists)
    (entry,) = json.loads(config.read_text())
    assert entry["id"] == "test-cli" and entry["args"] == [
        "--stdio",
        "literal value",
        "$HOME",
    ], entry
    assert entry["svg"] == logo

    def arguments():
        text = sp.check_output([APP, "settings", "agents", "--json"], timeout=10)
        agents = json.loads(text)["agents"]
        return next(a["command"][1:] for a in agents if a["id"] == "test-cli")

    # Remove only takes the agent that its question showed.
    click(262, 725)
    sleep(0.4)
    newer = entry | {"args": ["--newer"]}
    config.write_text(json.dumps([newer]))
    wait("newer arguments", lambda: arguments() == newer["args"])
    sleep(0.3)
    click(659, 467)  # Remove in the question, wherever the keyboard is.
    sleep(0.4)
    assert json.loads(config.read_text()) == [newer]
    keys("Escape")
    sleep(0.3)
    config.write_text(json.dumps([entry]))
    wait("arguments from before", lambda: arguments() == entry["args"])
    sleep(0.3)

    # A reload leaves a dirty name field intact. Saving it must not restore old argv.
    keys("ctrl+a")
    paste("Edited name")
    sleep(0.65)
    changed = entry | {"args": ["--changed"]}
    config.write_text(json.dumps([changed]))
    wait("new arguments", lambda: arguments() == changed["args"])
    keys("ctrl+s")
    sleep(0.4)
    assert json.loads(config.read_text()) == [changed]
    check_kept_draft("Edited name")
    paste("Orchid")  # Settings does not close with an edited agent.
    sleep(0.65)
    discard_settings(wid)  # The Terminal page was edited as well.
    config.write_text(json.dumps([entry]))
    wait("original arguments", lambda: arguments() == entry["args"])
    title(wid, "Session 1")
    x("mousemove", 224, 26)
    wait("saved launcher in New", lambda: count(pink, (228, 98, 260, 132)) > 150)
    assert calls.read_text().splitlines() == ["initialize"]
    click(244, 115)
    wait("custom ACP", ready, timeout=30)
    assert calls.read_text().splitlines() == ["initialize", "initialize", "session/new"]
    for rect in [(204, 12, 262, 42), (8, 52, 54, 112)]:
        wait("custom logo", lambda rect=rect: count(pink, rect) > 100)
    send("status please")
    wait("live ACP reply", lambda: count(classic.ACCENT, (776, 814, 940, 834)) >= 15)


def terminal_program(wid, program):
    """An own entry for Claude Code gets its arguments and those of Chat."""

    def saved():
        return json.loads(programs.read_text()) if programs.exists() else None

    keys("ctrl+shift+t")  # Settings needs a terminal to return to.
    settings(wid, acp=False)
    fill("claude-opus", "Claude Opus", str(program))
    paste("--settings=mine.json")
    keys("ctrl+s")
    sleep(0.6)
    assert not programs.exists()  # Chat needs this option itself.
    keys("ctrl+a")
    paste("--model opus")
    sleep(0.65)
    keys("ctrl+s")
    entry = {
        "id": "claude-opus",
        "name": "Claude Opus",
        "program": str(program),
        "args": ["--model", "opus"],
    }
    wait("saved program", lambda: saved() == [entry])
    screen().save(ROOT / "native-ui/target/custom-tui.png")
    # From the name back to the switch of its row.
    keys("shift+Tab")
    keys("space")
    wait("off", lambda: saved() == [entry | {"off": True}])
    assert not terminal_calls.exists()
    keys("Escape")
    # Its name still starts it. The fake program never becomes ready.
    start = ["agent", "start", "claude-opus", "--timeout", "3"]
    sp.run([APP, *start], check=False, capture_output=True, timeout=30)
    wait("started by name", terminal_calls.exists)
    args = json.loads(terminal_calls.read_text())
    assert args[0] == "--settings" and args[2:] == ["--model", "opus"], args


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    program = HOME / "my cli"
    program.write_text(
        "#!/usr/bin/python3\nimport sys, pathlib\n"
        "assert sys.argv[1:]==['--stdio','literal value','$HOME']\n"
        + STATUS_AGENT.replace(
            "return json.loads(input())",
            """frame = json.loads(input())
    with (pathlib.Path.home() / "calls").open("a") as log:
        print(frame["method"], file=log)
    (pathlib.Path.home() / "initialized").touch()
    return frame""",
        )
    )
    program.chmod(0o700)
    claude = HOME / "tools/claude"
    claude.parent.mkdir()
    claude.write_text(
        "#!/usr/bin/python3\nimport json, pathlib, sys\n"
        "out = pathlib.Path.home() / 'terminal-calls'\n"
        "part = out.with_suffix('.part')\n"
        "part.write_text(json.dumps(sys.argv[1:]))\n"
        "part.rename(out)\n"
        "input()\n"
    )
    claude.chmod(0o700)
    os.environ["PATH"] = f"{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid,
            ):
                try:
                    exercise(api, wid, program)
                    terminal_program(wid, claude)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-custom.png")
                    raise
        finally:
            daemon.terminate()
