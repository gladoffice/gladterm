"""Simulate daemon loss inside native-ui/tests/run.sh's private Linux desktop."""

import ctypes
import os
import subprocess as sp
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

from flow import CLI, SOCKET, Connection, capture, click, editable, reader, wait, x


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
            wait("private daemon", Path(SOCKET).is_socket)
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
def window(sid=None, cli=CLI):
    args = [] if sid is None else ["attach", "--ui", "gpui", str(sid)]
    with sp.Popen([*cli, *args]) as app:
        try:
            win = x("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[
                0
            ]
            x("windowmove", win, 0, 0, "windowfocus", win, "mousemove", 1200, 980)
            yield win
        finally:
            app.terminate()


def exercise():
    # Reap only descendants of this test after killing its own daemon.
    if ctypes.CDLL(None).prctl(36, 1, 0, 0, 0):  # PR_SET_CHILD_SUBREAPER
        raise OSError("Linux subreaper required")
    with serve() as (daemon, original):
        sessions = [shell(original) for _ in range(2)]
        sid = sessions[0]["id"]
        with window() as picker, window(sid):
            wait(
                "session list",
                lambda: x("getwindowname", picker) == "GladTerm · Sessions",
            )
            x("key", "F6")
            wait("editable Reader", editable)
            x("type", "draft survives disconnect")
            daemon.kill()
            daemon.wait(timeout=4)
            wait("disconnected view", lambda: not reader())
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

                x("key", "ctrl+shift+t", "F6")
                x("type", "ignored")
                sleep(0.25)
                assert not reader() and "ignored" not in visible()
                assert len(replacement.call("list")["sessions"]) == 1
                capture("disconnected")
                click(740, 25)
                text = sp.check_output(
                    ["xclip", "-selection", "clipboard", "-o"], timeout=3
                )
                assert text == b"draft survives disconnect", text
                # The old list still contains ID 1, now reused by a different service.
                x("windowfocus", picker, "key", "Home", "Return")
                wait(
                    "stale picker refused",
                    lambda: (
                        x("getwindowname", picker) == "GladTerm · Connection failed"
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
                    "2 original shells reaped, draft recovered, only fresh window controls replacement"
                )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh with a private X display")
    exercise()
