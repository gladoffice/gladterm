"""Start installed agents through the real GPUI New menu.

A click opens the original program of an agent with screen rules. Its context
menu has Chat over ACP. Agents with ACP alone open Chat at once.
"""

import os
import subprocess as sp
import sys
from contextlib import closing
from time import sleep

import classic
from automation import APP, BASH, HOME
from crash import window
from editor import clipboard
from flow import (
    ROOT,
    Connection,
    click,
    colored_mark,
    count,
    screen,
    terminal_active,
    wait,
    x,
)
from workspace import send, title

from tests.opencode_acp import ready
from tests.processes import wait_for_service
from tests.test_acp import STATUS_AGENT
from tests.test_daemon import visible

if "--kimi" in sys.argv:
    commands = {"kimi": ["acp"]}
elif "--freehand" in sys.argv or "--copilot" in sys.argv:
    commands = {"freehand": ["acp"], "copilot": ["--acp"]}
elif "--agy" in sys.argv or "--dsh" in sys.argv:
    commands = {"agy": ["acp", "--process-per-session"], "dsh": ["--profile", "acp"]}
else:
    commands = {"codebuddy": ["--acp"], "qwen": ["--acp", "--experimental-skills"]}

# Antigravity shares the first row with Terminal. Each row centers independently.
if "agy" in commands:
    centers = {"agy": (266, 71), "dsh": (244, 115)}
elif "kimi" in commands:
    centers = {"kimi": (244, 115)}
else:
    centers = dict(zip(commands, [(224, 115), (264, 115)], strict=True))

# These have a terminal program too.
RULES = {"kimi", "copilot", "agy", "qwen"}


def choose_chat(name):
    """Pick the second row of the context menu with the keyboard."""
    left, top = centers[name]
    x("mousemove", left, top, "click", 3, "sleep", 0.3)
    x("key", "Down", "Down", "Return")


def terminal(api, wid):
    """Start the program itself, end it and find it in the command palette."""

    def sessions():
        return api.call("list", agents=True)["sessions"]

    def output(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    title(wid, "Session 1")
    wait("terminal", terminal_active)
    x("mousemove", 224, 26)
    left, top = centers["qwen"]
    wait("Qwen", lambda: colored_mark((left - 9, top - 9, left + 9, top + 9)))
    click(left, top)
    title(wid, "Session 2")
    # Nothing but the program ever wrote to this terminal.
    wait("original program", lambda: output(2).strip() == "original qwen")
    wait("recognized", lambda: sessions()[-1].get("agent") == "qwen")
    assert len(sessions()) == 2 and terminal_active()
    wait("logo in the tab", lambda: colored_mark((217, 18, 241, 42)))
    screen().save(ROOT / "native-ui/target/launch-terminal.png")
    send("quit")
    wait("ended", lambda: api.call("list")["sessions"][-1]["exit"] == "exit status: 0")
    title(wid, "Session 2")  # The pane stays, as for Claude Code and Codex.

    def palette(text):
        x("key", "ctrl+shift+p")
        title(wid, "Command palette")
        x("type", text)
        sleep(0.8)  # Installed agents are looked up in the background.
        x("key", "Return")

    palette("qwen tui")
    title(wid, "Session 3")
    wait("started by keyboard", lambda: "original qwen" in output(3))
    palette("duplicate tab")
    title(wid, "Session 4")
    wait("copy starts the same agent", lambda: "original qwen" in output(4))
    palette("qwen acp")
    title(wid, "Session 5")
    wait("Chat by keyboard", ready)


def exercise(api, wid):
    title(wid, "Session 1")
    wait("terminal", terminal_active)
    if "--agy" in sys.argv:
        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "ctrl+5")
        x("sleep", 0.6, "key", "alt+2")
        wait("Antigravity in ACP settings", lambda: colored_mark((226, 100, 262, 760)))
        # The switch of the row is between the list and the first field.
        x("key", "shift+Tab", "shift+Tab", "Return", "sleep", 0.3)
        x("key", "ctrl+a", "ctrl+c")
        wait("preset name", lambda: clipboard() == "Antigravity")
        x("key", "Tab", "ctrl+a", "ctrl+c")
        wait("official CLI", lambda: clipboard() == "agy")
        # Only installed agents come before the closed group of the others.
        x("key", "shift+Tab", "shift+Tab", "shift+Tab", "Down", "Return", "sleep", 0.3)
        x("key", "ctrl+a", "ctrl+c")
        wait("next installed agent", lambda: clipboard() == "DeepSeek Harness")
        x("key", "Escape")
        title(wid, "Session 1")
    x("mousemove", 224, 26)
    for left, top in centers.values():
        wait(
            "installed ACP icon",
            lambda x=left, y=top: colored_mark((x - 9, y - 9, x + 9, y + 9)),
        )
    screen().save(ROOT / "native-ui/target/launch-acp.png")
    assert not (HOME / "invoked").exists()
    name = next(
        (name for name in commands if "--" + name in sys.argv), next(iter(commands))
    )
    if name in RULES:
        choose_chat(name)
    else:
        click(*centers[name])
    wait(f"{name} ACP session", ready)
    session = next(s for s in api.call("list", agents=True)["sessions"] if s["id"] == 2)
    assert session["agent"] == name, session
    if name in ("freehand", "copilot"):
        for rect in [(200, 14, 273, 42), (10, 59, 49, 92)]:
            wait(f"{name} logo in the tab and Chat", lambda r=rect: colored_mark(r))
    send("status please")
    wait(
        "agent reported usage",
        lambda: count(classic.ACCENT, (776, 814, 940, 834)) >= 15,
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    # The desktop and daemon both lack the interactive shell's NVM path.
    nvm = HOME / ".nvm"
    node = nvm / "versions/node/v24.21.0/bin"
    node.mkdir(parents=True)
    (nvm / "alias").mkdir()
    (nvm / "alias/default").write_text("24\n")
    (node / "node").symlink_to("/usr/bin/python3")
    local = HOME / ".local/bin"
    local.mkdir(parents=True, exist_ok=True)
    for name, flags in commands.items():
        npm = name in ("codebuddy", "dsh") or "--terminal" in sys.argv
        directory = {
            "kimi": HOME / ".kimi-code/bin",
            "agy": local,
            "qwen": node if npm else HOME,
        }.get(name, node)
        directory.mkdir(parents=True, exist_ok=True)
        program = directory / name
        interpreter = "/usr/bin/env node" if npm else "/usr/bin/python3"
        program.write_text(
            f"#!{interpreter}\nimport sys, pathlib\n"
            "pathlib.Path.home().joinpath('invoked').touch()\n"
            "if not sys.argv[1:]:\n"
            f"    print('original {name}', flush=True)\n"
            "    while input() != 'quit': pass\n"
            "    sys.exit()\n"
            f"assert sys.argv[1:] == {flags!r}\n" + STATUS_AGENT
        )
        program.chmod(0o700)
    if "copilot" in commands:
        # A VS Code launcher can precede the real npm installation on PATH.
        shim = HOME / "copilot-shim/copilot"
        shim.parent.mkdir()
        shim.write_text("#!/bin/sh\nexit 1\n")
        shim.chmod(0o700)
        (HOME / "copilot").symlink_to(shim)
    if "agy" in commands:
        (local / "antigravity").symlink_to(local / "agy")
    os.environ["PATH"] = f"{HOME}:{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid,
            ):
                try:
                    if "--terminal" in sys.argv:
                        terminal(api, wid)
                    else:
                        exercise(api, wid)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-launch-acp.png")
                    raise
        finally:
            daemon.terminate()
