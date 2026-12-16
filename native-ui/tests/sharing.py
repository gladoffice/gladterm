"""Move one real Bash between a local window and an OpenSSH observer."""

import os
import subprocess as sp
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import CLI, SOCKET, capture, screen, take_control, wait, x

from tests.ssh_tunnel import tunnel
from tests.test_daemon import visible


def exercise(api):
    local = Path.home() / "via-ssh"
    program = shell(api)

    def state():
        (session,) = api.call("list")["sessions"]
        assert session["pid"] == program["pid"]
        return session["controlled"]

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def title(wid, expected):
        wait(expected, lambda: x("getwindowname", wid) == f"GladTerm · {expected}")

    def focus(wid):
        x("windowraise", wid, "windowfocus", wid)
        sleep(0.15)

    def send(command):
        x("type", command)
        x("key", "Return")

    def copy_result():
        x("mousemove", 30, 90, "click", "--repeat", 2, 1, "key", "ctrl+shift+c")
        sleep(0.15)
        return sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4)

    with tunnel(SOCKET, local), window(1) as owner:
        send("n=14; echo $((n*3))")
        wait("owner result", lambda: "\n42\n" in visible(frame()))
        with window(
            cli=[CLI[0], "--socket", str(local), "attach", "--watch", "1"]
        ) as viewer:
            title(viewer, "Watching 1")
            wait(
                "remote output",
                lambda: screen().crop((20, 84, 38, 103)).getextrema()[0][1] > 170,
            )
            capture("watch")
            assert copy_result() == b"42"
            before = frame()
            send("echo should-never-run")
            x("key", "ctrl+shift+v", "shift+Home", "Return")
            x("windowsize", viewer, 830, 620)
            x("mousemove", 220, 202, "click", "4")
            sleep(0.2)
            assert frame() == before and state()
            x("windowsize", viewer, 940, 866)
            sleep(0.25)
            take_control()
            title(viewer, "Connection failed")
            x("key", "Escape")
            title(viewer, "Watching 1")
            focus(owner)
            x("key", "ctrl+shift+o")
            title(owner, "Sessions")
            sleep(0.2)
            capture("release")
            x("key", "a")
            title(owner, "Watching 1")
            wait("controller released", lambda: not state())
            released = frame()
            send("echo wrong-owner")
            focus(viewer)
            send("echo wrong-viewer")
            sleep(0.2)
            assert not state() and frame() == released
            take_control()
            title(viewer, "Session 1")
            send("echo $((n*4))")
            wait("SSH controller", lambda: "\n56\n" in visible(frame()))
            assert state()
            focus(owner)
            x("key", "ctrl+shift+o")
            title(owner, "Sessions")
            x("key", "Escape")
            title(owner, "Watching 1")
            wait(
                "local observer updated",
                lambda: screen().crop((20, 122, 38, 141)).getextrema()[0][1] > 170,
            )
            x("mousemove", 30, 129, "click", "--repeat", 2, 1, "key", "ctrl+shift+c")
            sleep(0.15)
            assert (
                sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4)
                == b"56"
            )
        wait("SSH window closed", lambda: not state())
        focus(owner)
        take_control()
        title(owner, "Session 1")
        send("echo $((n*5))")
        wait("returned to local", lambda: "\n70\n" in visible(frame()))
        assert "wrong-" not in visible(frame()) and "never-run" not in visible(frame())
        print(
            "Local → SSH → local, same Bash, read-only copy and explicit control verified"
        )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-sharing.png")
            raise
