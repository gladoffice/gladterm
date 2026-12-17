"""Use a Bash alias in the default shell to open Chat in place."""

import os
import shutil
import subprocess as sp
from contextlib import closing

from automation import APP, HOME, panes
from crash import window
from flow import Connection, click, count, reader, screen, terminal_active, wait, x
from workspace import send, title

from tests.test_daemon import visible


def exercise(api, wid, project):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def shell(command, expected):
        send(command)
        wait(command, lambda: f"\n{expected}\n" in visible(frame(1)))

    pid = int(x("getwindowpid", wid))
    title(wid, "Session 1")
    wait("interactive Bash", lambda: "bracketed" in frame(1)["modes"])
    shell(f"n=14; cd '{project.name}' && cat marker", "selected project")
    send("cc")
    wait(
        "managed Claude in project",
        lambda: "Managed: selected project" in visible(frame(1)),
    )
    assert [(p["session"], p["tab"], p["active"]) for p in panes(pid)] == [
        (1, 1, True),
    ]
    (agent,) = api.call("overview")["sessions"]
    assert agent["agent"] == "claude" and agent["directory"] == str(project)

    # The fixture has no Claude prompt. Open Chat by hand and return to its PTY.
    wait("Claude terminal", terminal_active)
    x("key", "F6")
    wait("Chat view", reader)
    x("key", "F6")
    wait("original Claude terminal", terminal_active)
    x("type", "agent-only")
    wait("Claude receives input", lambda: "agent-only" in visible(frame(1)))

    x("key", "Return")
    wait(
        "Bash resumed",
        lambda: "inline" not in frame(1) and "bracketed" in frame(1)["modes"],
    )
    shell("echo $((n*3))", "42")
    (shell_row,) = api.call("overview")["sessions"]
    assert shell_row["directory"] == str(HOME)
    shell("command claude", "Direct: 0")
    shell("claude --model 'two words'", "Direct: 2 <--model> <two words>")
    assert len(api.call("list")["sessions"]) == 1

    # A custom executable and flags bypass the shortcut. Reader can offer
    # a new Chat without replacing the foreground program in the shell.
    send("plaincc")
    wait("foreground app", lambda: "Ready!" in visible(frame(1)))
    send("line-one")
    wait("numbered output", lambda: "1 line-one" in visible(frame(1)))
    x("key", "F6")
    wait("new Chat offer", lambda: count((56, 189, 248), (700, 55, 922, 140)) > 1300)
    click(808, 78)
    title(wid, "Session 2")
    wait("fresh managed Chat", lambda: "Managed: launch directory" in visible(frame(2)))
    x("key", "ctrl+alt+1")
    title(wid, "Session 1")
    wait("original Reader", reader)
    x("key", "F6")
    wait("original program", terminal_active)
    send("line-two")
    wait("same process", lambda: "2 line-two" in visible(frame(1)))


def main():
    (HOME / ".bashrc").write_text(
        "PS1='test$ '\nalias cc=claude\nalias plaincc='$HOME/plain/claude --norc $HOME/number'\n"
    )
    (HOME / "number").write_text(
        'echo Ready!\nwhile read -r line; do echo "$((++i)) $line"; done\n'
    )
    (HOME / "plain").mkdir()
    shutil.copy("/bin/bash", HOME / "plain/claude")
    (HOME / "marker").write_text("launch directory\n")
    project = HOME / "project with spaces"
    project.mkdir()
    (project / "marker").write_text("selected project\n")
    program = HOME / "claude"
    program.write_text(
        r"""#!/bin/sh
if [ "$1" = --settings ]; then
    [ -s "$2" ] || exit 1
    printf 'Managed: '
    cat marker
    read -r line
else
    printf 'Direct: %s' "$#"
    for arg in "$@"; do printf ' <%s>' "$arg"; done
    printf '\n'
fi
"""
    )
    program.chmod(0o700)
    os.environ["PATH"] = f"{HOME}:{os.environ['PATH']}"
    env = dict(os.environ, PATH=f"{HOME}:/usr/bin:/bin", SHELL="/bin/bash")
    socket = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME, env=env) as daemon:
        try:
            wait("private service", socket.is_socket)
            with (
                closing(Connection(str(socket))) as api,
                window(cli=[APP, "open", "--cd", HOME]) as wid,
            ):
                try:
                    exercise(api, wid, project)
                except Exception:
                    screen().save("native-ui/target/failed-chat-shortcuts.png")
                    raise
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    main()
