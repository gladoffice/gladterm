"""Simulate daemon loss inside native-ui/tests/run.sh's private Linux desktop."""

import ctypes
import os
import signal
import subprocess as sp
import sys
from contextlib import closing, contextmanager, suppress
from pathlib import Path
from time import sleep

from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    keep_sessions,
    pick,
    screen,
    terminal_active,
    title,
    wait,
    x,
)

from tests.processes import wait_for_service
from tests.test_daemon import visible as screen_text


@contextmanager
def serve():
    with sp.Popen(
        [*CLI, "serve", "--engine", os.environ["GLADTERM_ENGINE"]],
        env={
            "HOME": str(Path.home()),
            "PS1": "$ ",
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
        },
        cwd=Path.home(),
    ) as child:
        try:
            wait_for_service(child, SOCKET)
            with closing(Connection(SOCKET)) as api:
                yield child, api
        finally:
            if child.poll() is None:
                child.terminate()


def shell(api):
    session = api.call(
        "spawn", argv=["/bin/bash", "--noprofile", "--norc", "-i"], cols=100, rows=40
    )
    wait(
        "interactive Bash",
        lambda: (
            "bracketed" in api.call("poll", id=session["id"], after=0, wait=0)["modes"]
        ),
    )
    return session


@contextmanager
def window(sid=None, cli=CLI, *, picture=True):
    """`picture=False` keeps a secret on the screen out of the files of a failure."""
    args = [] if sid is None else ["attach", "--ui", "gpui", str(sid)]
    with sp.Popen([*cli, *args]) as app:
        try:
            win = x("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[
                0
            ]
            x("windowmove", win, 0, 0, "windowfocus", win, "mousemove", 1200, 980)
            yield win
        except Exception:
            # Keep what the user would have seen when the test failed.
            if picture:
                with suppress(OSError, sp.SubprocessError):
                    name = f"failed-{Path(sys.argv[0]).stem}.png"
                    screen().save(f"native-ui/target/{name}")
            raise
        finally:
            app.terminate()
            x("mouseup", 1)  # A failed drag can still hold it.


@contextmanager
def detached_window(sid):
    with window(cli=[*CLI, "attach", "--watch", str(sid)]) as wid:
        title(wid, f"Watching {sid}")
        x("key", "ctrl+shift+w")
        wait("blank workspace", lambda: x("getwindowname", wid) == "GladTerm")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        yield wid


def attach_second(wid):
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "End", "Return")
    title(wid, "Session 2")


def stalled_input():
    """Detach with pending input, then let a second connection time out."""
    with serve() as (daemon, api):
        shell(api)
        second = shell(api)

        def session_two():
            return next(s for s in api.call("list")["sessions"] if s["id"] == 2)

        def raw(sid):
            return screen_text(api.call("poll", id=sid, after=0, wait=0))

        def run(sid, command, expected):
            x("type", command)
            x("key", "Return")
            wait(command, lambda: f"\n{expected}\n" in raw(sid))

        with window(1) as wid:
            run(1, "n=11; echo $((n*2))", 22)
            for timeout in (False, True):
                attach_second(wid)
                if timeout:
                    run(2, "echo $((n*4))", 32)
                else:
                    run(2, "n=8; echo $((n*3))", 24)
                # The hidden tab must be asleep before we stop the private server.
                sleep(1.25)
                assert terminal_active()
                daemon.send_signal(signal.SIGSTOP)
                try:
                    os.waitid(os.P_PID, daemon.pid, os.WSTOPPED)
                    # The space may already be in the socket. Subsequent keys
                    # must be discarded on detach or timeout, never replayed.
                    x("key", "space")
                    x("type", "echo $((7*9))")
                    x("key", "Return")
                    if timeout:
                        wait(
                            "Disconnected replaces Terminal",
                            lambda: not terminal_active(),
                        )
                    x("key", "ctrl+shift+w")
                    title(wid, "Session 1")
                finally:
                    daemon.send_signal(signal.SIGCONT)
                wait("released stalled tab", lambda: not session_two()["controlled"])
                k = 7 if timeout else 5
                run(1, f"echo $((n*{k}))", 11 * k)
                for sid in (1, 2):
                    assert "7*9" not in raw(sid) and "\n63\n" not in raw(sid)
                assert f"n*{k}" not in raw(2)
            attach_second(wid)
            x("key", "ctrl+u")
            run(2, "echo $((n*9))", 72)
            assert session_two()["pid"] == second["pid"]
            print("Detached and timed out pending input, resumed both Bash sessions")


def exercise():
    # Reap only descendants of this test after killing its own daemon.
    if ctypes.CDLL(None).prctl(36, 1, 0, 0, 0):  # PR_SET_CHILD_SUBREAPER
        raise OSError("Linux subreaper required")
    with serve() as (daemon, original):
        sessions = [shell(original) for _ in range(2)]
        sid = sessions[0]["id"]
        with detached_window(sid) as picker, window(sid) as tab:
            attach_second(tab)
            x("key", "ctrl+Tab")
            title(tab, "Session 1")
            daemon.kill()
            daemon.wait(timeout=4)
            wait("disconnected view", lambda: not terminal_active())
            x("key", "ctrl+Tab")
            title(tab, "Session 2")
            x("key", "ctrl+shift+Tab")
            title(tab, "Session 1")
            x("key", "ctrl+alt+p")
            title(tab, "Find")
            x("key", "alt+a", "2")
            pick(tab, "Session 2")
            x("key", "ctrl+shift+p")
            title(tab, "Command palette")
            x("type", "tab.last")
            x("key", "Return")
            title(tab, "Session 1")
            for session in sessions:
                wait(
                    "hangup of Bash",
                    lambda pid=session["pid"]: os.waitpid(pid, os.WNOHANG)[0],
                )
            assert Path(SOCKET).is_socket()
            # This socket belongs to the test process we have reaped.
            Path(SOCKET).unlink()
            with serve() as (_, replacement):
                assert shell(replacement)["id"] == sid

                def visible():
                    frame = replacement.call("poll", id=sid, after=0, wait=0)
                    return "\n".join(
                        "".join(run[1] for run in row) for row in frame["lines"]
                    )

                x("key", "F5")
                title(tab, f"Session {sid}")
                x("key", "ctrl+shift+t", "F6")
                x("type", "ignored")
                sleep(0.25)
                assert not terminal_active() and "ignored" not in visible()
                assert not replacement.call("list")["sessions"][0]["controlled"]
                assert len(replacement.call("list")["sessions"]) == 1
                capture("disconnected")
                # The old list still contains ID 1, now reused by a different service.
                x("windowfocus", picker, "key", "Home", "Return")
                wait(
                    "stale picker refused",
                    lambda: (
                        x("getwindowname", picker)
                        == f"GladTerm · Cannot open Session {sid}"
                    ),
                )
                x("type", "wrong session")
                assert not replacement.call("list")["sessions"][0]["controlled"]
                assert "wrong session" not in visible()
                with window(sid):
                    x("type", "echo $((7*8))")
                    x("key", "Return")
                    wait("working new shell", lambda: "\n56\n" in visible())
                print(
                    "2 original shells reaped, only fresh window controls replacement"
                )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh with a private X display")
    keep_sessions()
    stalled_input()
    exercise()
