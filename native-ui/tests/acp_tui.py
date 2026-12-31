"""Start an unmodified CLI, open a separate ACP conversation and resume the CLI."""

import os
import shutil
import subprocess as sp
from contextlib import closing
from time import sleep

import classic
from automation import APP, HOME
from crash import window
from flow import (
    CHAT_X,
    ROOT,
    Connection,
    click,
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


def exercise(api, wid):
    def output():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def switch():
        """Chat and Terminal in the title bar."""
        return count(classic.TEXT, (CHAT_X - 15, 10, CHAT_X + 15, 42)) > 8

    def footer():
        return screen().crop((390, 838, 760, 866)).tobytes()

    def palette(action):
        x("key", "ctrl+shift+p")
        title(wid, "Command palette")
        x("type", action)
        x("key", "Return")

    title(wid, "Session 1")
    wait(
        "default Bash",
        lambda: (
            terminal_active()
            and "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"]
        ),
    )
    send("cd project")
    for sid, name in enumerate(
        ("opencode", "codebuddy", "qodercli", "qwen", "agy", "dsh", "freehand"), 2
    ):
        # `command` skips the shortcut of OpenCode, whose TUI has a Chat of its own.
        send(f"command {name}" if name == "opencode" else name)
        wait("original TUI", lambda name=name: f"original {name}" in output())
        send("first")
        wait("original input", lambda name=name: f"{name} 1 FIRST" in output())
        sleep(1.5)  # The window looks for the foreground program.
        assert not switch()
        before = footer()
        x("key", "F6")
        wait("where to find ACP", lambda before=before: footer() != before)
        # The program never saw F6.
        send("second")
        wait("untouched input", lambda name=name: f"{name} 2 SECOND" in output())
        assert terminal_active() and len(api.call("list")["sessions"]) == sid - 1
        palette("chat.acp")
        title(wid, f"Session {sid}")
        wait(f"{name} ACP Chat", ready)
        row = next(
            s for s in api.call("list", agents=True)["sessions"] if s["id"] == sid
        )
        assert row["agent"] == name
        assert (HOME / f"{name}.cwd").read_text() == str(HOME / "project")
        send("status please")
        wait(
            "agent reported usage",
            lambda: count(classic.ACCENT, (776, 814, 940, 834)) >= 15,
        )
        assert not switch()
        if sid == 2:
            palette("chat.log")
            title(wid, f"Session {sid}")
            wait("connection log", lambda: not ready())
            click(780, 26)  # Return to Chat
            wait("Chat again", ready)
            x("key", "F6")
            wait("log with F6", lambda: not ready())
            x("key", "F6")
            wait("Chat with F6", ready)
        x("key", "ctrl+alt+1")
        title(wid, "Session 1")
        wait("original terminal", terminal_active)
        send("third")
        wait("original process", lambda name=name: f"{name} 3 THIRD" in output())
        send("quit")
        wait(
            "shell",
            lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"],
        )

    # Native installers symlink the command to a versioned ELF file.
    executable = HOME / "grok-1.0.112-linux-x86_64"
    shutil.copy("/bin/bash", executable)
    (HOME / "grok").symlink_to(executable)
    send("grok")
    sleep(1.5)
    before = footer()
    x("key", "F6")
    wait("versioned native launcher", lambda: footer() != before)
    x("key", "ctrl+d")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    (HOME / "project").mkdir()
    for name in ("codebuddy", "qwen", "qodercli", "opencode", "agy", "dsh", "freehand"):
        program = HOME / name
        flags = {
            "opencode": ["acp"],
            "freehand": ["acp"],
            "dsh": ["--profile", "acp"],
            "agy": ["acp", "--process-per-session"],
            "qwen": ["--acp", "--experimental-skills"],
        }.get(name, ["--acp"])
        program.write_text(
            "#!/usr/bin/env python3\nimport sys, pathlib\n"
            f"name = {name!r}\n"
            "if len(sys.argv) == 1:\n"
            "    print('original', name)\n"
            "    for i, line in enumerate(sys.stdin, 1):\n"
            "        if line.strip() == 'quit': sys.exit(0)\n"
            "        print(name, i, line.strip().upper())\n"
            f"assert sys.argv[1:] == {flags!r}\n"
            "(pathlib.Path.home() / (name + '.cwd')).write_text(str(pathlib.Path.cwd()))\n"
            + STATUS_AGENT
        )
        program.chmod(0o700)
    os.environ.update(
        PATH=f"{HOME}:{ROOT}/target/x11/usr/bin:/usr/bin:/bin", SHELL="/bin/bash"
    )
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[APP, "open", "--cd", HOME]) as wid,
            ):
                try:
                    exercise(api, wid)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-acp-tui.png")
                    raise
        finally:
            daemon.terminate()
