"""Manage real SSH forwards and two independent PTY 1s in one GPUI window."""

import json
import os
import shlex
import signal
import subprocess as sp
import sys
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

import classic
from crash import serve, shell, window
from editor import check_draft
from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    click,
    count,
    keep_sessions,
    screen,
    take_control,
    wait,
    x,
)
from flow import title as window_title
from sessions import close_window

from tests.processes import wait_for_service
from tests.ssh_tunnel import isolated_server
from tests.test_daemon import visible


@contextmanager
def local_service():
    path = Path.home() / f"gladterm-{os.getuid()}/control"
    with sp.Popen([CLI[0], "serve"]) as child:
        try:
            wait_for_service(child, path)
            with closing(Connection(str(path))) as local:
                yield local
        finally:
            child.terminate()


def exercise(local, remote, accept, unknown=None):
    assert shell(local)["id"] == 1
    pid = shell(remote)["pid"]
    remote.call("claim", id=1)

    def raw(api, sid=1):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    def title(label):
        return window_title(wid, label)

    def command(text):
        x("type", text)
        x("key", "Return")

    def profile():
        path = Path.home() / ".config/gladterm/hosts.json"
        assert path.stat().st_mode & 0o077 == 0
        return json.loads(path.read_text())

    def forward():
        ssh = int((Path.home() / "pid").read_text())
        args = Path(f"/proc/{ssh}/cmdline").read_bytes().split(b"\0")
        assert args[0] == b"/usr/bin/ssh"
        path = Path(args[args.index(b"-L") + 1].decode().split(":")[0])
        assert path.is_socket() and path.parent.stat().st_mode & 0o077 == 0
        return ssh, path

    with window(1, cli=[CLI[0]]) as wid:
        title("Session 1")
        command("n=14; echo $((n*3))")
        wait("local result", lambda: "\n42\n" in raw(local))
        x("key", "ctrl+shift+h")
        title("Hosts")
        x("type", "workstation")
        x("key", "Tab")
        x("type", SOCKET)
        capture("hosts-add")
        x("key", "Return")
        with accept():
            if unknown is not None:
                # The same SSH server but with its key removed from the
                # fixture's private known_hosts. Never change host trust.
                title("Hosts")
                wait(
                    "visible connection error",
                    lambda: any(
                        n > 10 and r - b > 80
                        for n, (r, _, b) in screen()
                        .crop((200, 520, 730, 780))
                        .getcolors(100000)
                    ),
                )
                assert not unknown.read_bytes()
                x("key", "Escape")
                title("Session 1")
                command("echo $((n*5))")
                wait("local shell retained", lambda: "\n70\n" in raw(local))
                assert "70" not in raw(remote)
                print("Unknown SSH key refused, local Bash retained, trust unchanged")
                return
            title("Sessions")
            assert profile() == [{"target": "workstation", "socket": SOCKET}]
            ssh, path = forward()
            x("key", "Return")
            title("Watching 1 · workstation")
            command("never run")
            assert "never run" not in raw(remote)
            remote.call("watch")
            take_control()
            title("Session 1 · workstation")
            command("n=6; echo $((n*9))")
            wait("remote result", lambda: "\n54\n" in raw(remote))
            assert "54" not in raw(local)
            capture("hosts-tabs")
            x("key", "ctrl+shift+t")
            title("Session 2 · workstation")
            command("echo $((7*9))")
            wait("new SSH shell", lambda: "\n63\n" in raw(remote, 2))
            assert len(local.call("list")["sessions"]) == 1
            assert forward()[0] == ssh
            x("key", "ctrl+shift+w")
            title("Session 1 · workstation")
            os.kill(ssh, signal.SIGKILL)
            wait(
                "SSH release",
                lambda: (
                    not any(s["controlled"] for s in remote.call("list")["sessions"])
                ),
            )

        sleep(0.3)
        command("never replay")
        # The system cleans /tmp while a tab is offline for days.
        path.unlink(missing_ok=True)
        path.parent.rmdir()
        x("key", "F5")
        with accept():
            wait(
                "SSH reclaimed",
                lambda: any(
                    s["controlled"] and s["pid"] == pid
                    for s in remote.call("list")["sessions"]
                ),
            )
            title("Session 1 · workstation")
            assert forward()[1] == path
            click(780, 145)  # Resume inside the grid, beyond the Sessions dock.
            command("echo $((n*8))")
            wait("same remote Bash", lambda: "\n48\n" in raw(remote))
            # The remote Sessions pane also owns the tunnel until dismissed.
            click(363, 70)
            assert "never replay" not in raw(remote)
            x("key", "ctrl+Page_Down")
            title("Session 1")
            # A local control tool cannot send the next keystroke to an SSH tab.
            window_pid = x("getwindowpid", wid)
            attempt = sp.run(
                [CLI[0], "cli", "--window", window_pid, "perform", "tab.next"],
                capture_output=True,
                check=False,
                timeout=10,
                text=True,
            )
            assert attempt.returncode and "local-only" in attempt.stderr, attempt
            title("Session 1")
            command("echo $((n*4))")
            wait("same local Bash", lambda: "\n56\n" in raw(local))
            x("key", "ctrl+shift+t")
            title("Session 2")
            x("key", "ctrl+Page_Up")
            title("Session 1 · workstation")
            # Close a local tab before the remote one.
            x("key", "ctrl+Page_Down")
            title("Session 2")
            x("key", "ctrl+shift+w")
            title("Session 1 · workstation")
            x("key", "ctrl+shift+w")
            title("Session 1")
            wait("last tab closes tunnel", lambda: not path.parent.exists())
        # A command skips the remote tab and never connects.
        reopen = [CLI[0], "tab", "reopen", "--focus"]
        sp.run(reopen, check=True, timeout=30)
        title("Session 2")
        denied = sp.run(reopen, capture_output=True, check=False, timeout=30, text=True)
        assert denied.returncode == 5 and "another host" in denied.stderr, denied
        assert not path.parent.exists()
        # The shortcut connects again, and its tunnel ends with the tab as well.
        x("key", "ctrl+alt+shift+t")
        with accept():
            title("Session 1 · workstation")
            path = forward()[1]
            command("echo $((n*7))")
            wait("reopened remote Bash", lambda: "\n42\n" in raw(remote))
            x("key", "ctrl+shift+w")
            title("Session 2")
            wait("tunnel of the reopened tab ends", lambda: not path.parent.exists())
        x("key", "ctrl+shift+h")
        title("Hosts")
        sleep(0.5)  # The saved hosts follow when they are read.
        x("type", "unfinished-host")
        click(873, 321)  # Connect to the saved host while editing another.

        # Subpixel antialiasing can leave no pixels at the exact text color.
        def warning_visible():
            colors = screen().crop((225, 530, 880, 647)).getcolors(100000)
            return (
                sum(
                    n
                    for n, (r, g, b) in colors
                    if r > 200 and 155 < g < 225 and b < 175
                )
                > 100
            )

        wait("warning before discarding the new host", warning_visible)
        check_draft("unfinished-host")
        x("key", "BackSpace", "Escape")  # check_draft selected the text.
        title("Session 2")
        x("key", "ctrl+shift+h")
        title("Hosts")
        sleep(0.2)
        capture("hosts")
        click(873, 321)
        with accept():
            title("Sessions")
            # A local tab is still current. Only the remote list changes.
            x("key", "ctrl+f")
            x("type", "remoteonly")
            bounds = (0, 200, 380, 600)
            wait("no remote match", lambda: count(classic.SELECTED, bounds) < 2000)
            with closing(Connection(SOCKET)) as client:
                new = client.call(
                    "spawn",
                    workspace="remoteonly",
                    argv=["/bin/bash", "--noprofile", "--norc", "-i"],
                    cols=100,
                    rows=40,
                )["id"]
            wait(
                "new SSH session appears",
                lambda: count(classic.SELECTED, bounds) > 2000,
            )
            # The host refuses a stale row. The connection is fine, so Hosts stays closed.
            # Stop the window, or it could refresh the row first.
            app = int(x("getwindowpid", wid))
            os.kill(app, signal.SIGSTOP)
            try:
                remote.call("claim", id=new)
                x("key", "Return")
            finally:
                os.kill(app, signal.SIGCONT)
            title(f"Cannot open Session {new}")
            x("key", "Escape")
            title("Sessions")
            remote.call("watch")
            x("key", "ctrl+a", "BackSpace", "Escape", "Home", "Return")
            title("Session 1 · workstation")
            _, next_path = forward()
            x("key", "ctrl+shift+h")
            title("Hosts")
            sleep(0.5)
            click(740, 321)
            wait("profile forgotten", lambda: not profile())
            x("key", "Escape")
            title("Session 1 · workstation")
            command("echo $((n*12))")
            wait("open tab remains", lambda: "\n72\n" in raw(remote))
            close_window(wid)
            wait("window closes tunnel", lambda: not next_path.parent.exists())
    saved = Path.home() / ".local/state/gladterm/last-window.json"
    layout = json.loads(saved.read_text())
    assert layout["instance"] == local.call("list")["instance"]
    assert [t["id"] for t in layout["tabs"]] == [1, 2]
    assert "workstation" not in saved.read_text()
    wait(
        "local sessions released",
        lambda: not any(s["controlled"] for s in local.call("list")["sessions"]),
    )
    local.call("claim", id=1, instance=layout["instance"])
    with window(cli=[CLI[0]]) as wid:
        title("Watching 1")
        local.call("watch")
        # Both services have a session 1.
        handle = x("getwindowpid", wid)
        reply = sp.run(
            [*CLI, "terminal", "send", "wrong", "--window", handle],
            check=False,
            timeout=10,
            text=True,
            capture_output=True,
        )
        assert reply.returncode == 3, reply
        assert "another GladTerm service" in reply.stderr, reply
        take_control()
        title("Session 1")
        command("echo $((n*11))")
        wait("restored local shell", lambda: "\n154\n" in raw(local))
        assert "wrong" not in raw(local) + raw(remote)
        x("key", "ctrl+Page_Down")
        title("Session 2")
        assert not any(s["controlled"] for s in remote.call("list")["sessions"])
    print(
        "SSH profile, same-number PTYs, watch, takeover, F5, teardown and local restore OK"
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    with (
        serve() as (_, remote),
        local_service() as local,
        isolated_server(SOCKET) as (
            config,
            accept,
        ),
    ):
        unknown = None
        if "--unknown-host" in sys.argv:
            unknown = config.parent / "known"
            unknown.write_bytes(b"")
        # The real ssh reads only this fixture's credentials and trust store.
        ssh = Path.home() / "ssh"
        ssh.write_text(
            '#!/bin/sh\necho $$ > "$HOME/pid"\n'
            f'exec /usr/bin/ssh -F {shlex.quote(str(config))} "$@"\n'
        )
        ssh.chmod(0o700)
        os.environ["PATH"] = f"{Path.home()}:{os.environ['PATH']}"
        try:
            exercise(local, remote, accept, unknown)
        except Exception:
            screen().save("native-ui/target/failed-hosts.png")
            raise
