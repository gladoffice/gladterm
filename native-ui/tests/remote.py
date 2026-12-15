"""One real GPUI controller across an isolated OpenSSH stream-local tunnel."""

import os
import subprocess as sp
from pathlib import Path

from crash import serve, window
from editor import clipboard
from flow import CLI, SOCKET, click, editable, reader, wait, x

from tests.ssh_tunnel import tunnel


def exercise():
    local = Path.home() / "controller"
    remote_cli = [CLI[0], "--socket", str(local)]
    with serve() as (_, host):
        with tunnel(SOCKET, local) as ssh:
            sid = int(
                sp.check_output(
                    [
                        *remote_cli,
                        "open",
                        "--detach",
                        "--",
                        "bash",
                        "--noprofile",
                        "--norc",
                        "-i",
                    ],
                    timeout=8,
                )
            )

            def session():
                return next(s for s in host.call("list")["sessions"] if s["id"] == sid)

            def screen():
                f = host.call("poll", id=sid, after=0, wait=0)
                return "\n".join("".join(run[1] for run in row) for row in f["lines"])

            pid = session()["pid"]
            with window(sid, remote_cli) as win:
                wait("exclusive controller", lambda: session()["controlled"])
                # No keystroke has been sent yet. Other clients can read but
                # even local windows cannot resize or take the keyboard.
                for ui in ("gpui", "gtk"):
                    blocked = sp.run(
                        [*CLI, "attach", "--ui", ui, str(sid)],
                        timeout=6,
                        check=False,
                        capture_output=True,
                    )
                    assert (
                        blocked.returncode and b"already controlled" in blocked.stderr
                    ), blocked
                x("type", "n=6; echo $((n*7))")
                x("key", "Return")
                wait("remote result", lambda: "\n42\n" in screen())
                x("key", "F6")
                wait("draft", editable)

                def check_draft(stage, copy):
                    sp.run(
                        ["xclip", "-selection", "clipboard", "-i"],
                        input=b"old",
                        check=True,
                    )
                    copy()
                    wait(stage, lambda: clipboard() == "controller only")

                x("type", "controller only")
                check_draft(
                    "editing before outage", lambda: x("key", "ctrl+a", "ctrl+c")
                )
                x("key", "Right")
                ssh.kill()
                wait("released on transport loss", lambda: not session()["controlled"])
                wait("frozen", lambda: not reader())
                x("type", "do not replay")
                x("key", "Return")
                check_draft("copy from disconnected tab", lambda: click(650, 25))
                ssh.wait(timeout=5)
                local.unlink(missing_ok=True)
                with tunnel(SOCKET, local):
                    x("key", "F5")
                    wait("claim on original tab", lambda: session()["controlled"])
                    wait(
                        "same window",
                        lambda: x("getwindowname", win) == f"GladTerm · Session {sid}",
                    )
                    x("type", "still paused")
                    x("key", "Return")
                    click(140, 145)
                    x("type", "echo $((n*9))")
                    x("key", "Return")
                    wait("resumed Bash", lambda: "\n54\n" in screen())
                    assert session()["pid"] == pid
                    assert (
                        "still paused" not in screen()
                        and "do not replay" not in screen()
                    )
                    x("key", "F6")
                    wait("resumed Reader", editable)
                    check_draft(
                        "local draft retained", lambda: x("key", "ctrl+a", "ctrl+c")
                    )
                wait("released again", lambda: not session()["controlled"])
        with tunnel(SOCKET, local), window(sid, remote_cli):
            wait("control regained", lambda: session()["controlled"])
            assert session()["pid"] == pid
            x("type", "echo $((n*8))")
            x("key", "Return")
            wait("retained shell state", lambda: "\n48\n" in screen())
            assert "do not replay" not in screen() and "controller only" not in screen()
        wait("released on detach", lambda: not session()["controlled"])
        host.call("close", id=sid)
        print(
            "SSH disconnection retained the same Bash PID and variable, draft local, no replay."
        )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh with a private X display")
    exercise()
