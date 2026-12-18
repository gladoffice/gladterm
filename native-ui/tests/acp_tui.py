"""Start an unmodified CLI, open a separate ACP Chat and resume the same CLI."""

import os
import shutil
import subprocess as sp
from contextlib import closing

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
from tests.test_acp import STATUS_AGENT
from tests.test_daemon import visible


def exercise(api, wid):
    def output():
        return visible(api.call("poll", id=1, after=0, wait=0))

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
        send(name)
        wait("original TUI", lambda name=name: f"original {name}" in output())
        send("first")
        wait("original input", lambda name=name: f"{name} 1 FIRST" in output())
        wait(
            "new Chat action",
            lambda: count((238, 238, 238), (CHAT_X - 15, 10, CHAT_X + 15, 42)) > 8,
        )
        assert terminal_active() and len(api.call("list")["sessions"]) == sid - 1
        click(CHAT_X, 26)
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
        x("key", "ctrl+alt+1")
        title(wid, "Session 1")
        wait("original terminal", terminal_active)
        send("second")
        wait("original process", lambda name=name: f"{name} 2 SECOND" in output())
        send("quit")
        wait(
            "shell",
            lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"],
        )
        wait(
            "Chat action gone",
            lambda: count((238, 238, 238), (CHAT_X - 15, 10, CHAT_X + 15, 42)) <= 8,
        )

    # Native installers symlink the command to a versioned ELF file.
    executable = HOME / "grok-1.0.112-linux-x86_64"
    shutil.copy("/bin/bash", executable)
    (HOME / "grok").symlink_to(executable)
    send("grok")
    wait(
        "versioned native launcher",
        lambda: count((238, 238, 238), (CHAT_X - 15, 10, CHAT_X + 15, 42)) > 8,
    )
    x("key", "ctrl+d")
    wait(
        "versioned launcher exited",
        lambda: count((238, 238, 238), (CHAT_X - 15, 10, CHAT_X + 15, 42)) <= 8,
    )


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
            wait("private service", control.is_socket)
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
