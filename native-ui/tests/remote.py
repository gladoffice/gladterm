"""One real GPUI controller across an isolated OpenSSH stream-local tunnel."""

import os
import subprocess as sp
from contextlib import ExitStack
from pathlib import Path

from crash import serve, shell, title, window
from editor import check_draft, clipboard
from flow import CLI, SOCKET, click, editable, reader, terminal_active, wait, x

from tests.ssh_tunnel import tunnel
from tests.test_daemon import visible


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

            def frame():
                return host.call("poll", id=sid, after=0, wait=0)

            def screen():
                return visible(frame())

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
                x("type", "seq 1000 1199; n=6; echo $((n*7))")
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
                x("key", "F6")
                wait("back to Bash", terminal_active)
                x("key", "shift+Page_Up")
                wait("scrolled Bash", lambda: frame()["offset"] > 0)
                before = screen()
                assert "\n42\n" not in before
                ssh.kill()
                wait("released on transport loss", lambda: not session()["controlled"])
                wait("frozen", lambda: not terminal_active())
                x("type", "do not replay")
                x("key", "Return")
                check_draft("copy from disconnected tab", lambda: click(650, 25))
                # A second controller moves the shared viewport while offline.
                host.call("claim", id=sid)
                assert screen() == before
                host.call("scroll", id=sid, delta=7)
                handoff = frame()
                assert handoff["offset"] > 7 and visible(handoff) != before
                host.call("watch")
                ssh.wait(timeout=5)
                local.unlink(missing_ok=True)
                with tunnel(SOCKET, local):
                    x("key", "F5")
                    wait("claim on original tab", lambda: session()["controlled"])
                    wait(
                        "same window",
                        lambda: x("getwindowname", win) == f"GladTerm · Session {sid}",
                    )
                    assert frame()["offset"] == handoff["offset"]
                    assert screen() == visible(handoff)
                    x("type", "still paused")
                    x("key", "Return")
                    click(140, 145)
                    x("key", "shift+Page_Down", "shift+Page_Down")
                    wait("live output", lambda: "\n42\n" in screen())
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

        print(
            "SSH handoff retained the Bash PID, variable, local draft and shared scroll position without replay."
        )


def restart():
    local = Path.home() / "controller"
    remote_cli = [CLI[0], "--socket", str(local)]
    with ExitStack() as original:
        _, host = original.enter_context(serve())
        sid = shell(host)["id"]
        original.enter_context(tunnel(SOCKET, local))
        with window(sid, remote_cli) as old:
            wait("first controller", terminal_active)
            x("key", "F6")
            wait("first draft", editable)
            x("type", "belongs to the old shell")
            check_draft("belongs to the old shell")
            original.close()
            wait("old window disconnected", lambda: not reader())

            with serve() as (_, new), tunnel(SOCKET, local):
                assert shell(new)["id"] == sid
                x("key", "F5")
                title(old, f"Session {sid}")
                sp.run(
                    ["xclip", "-selection", "clipboard", "-i"], input=b"old", check=True
                )
                x("type", "wrong session")
                x("key", "Return")
                click(650, 25)
                wait(
                    "recover old draft",
                    lambda: clipboard() == "belongs to the old shell",
                )
                assert not new.call("list")["sessions"][0]["controlled"]

                def output():
                    return visible(new.call("poll", id=sid, after=0, wait=0))

                with window(sid, remote_cli):
                    wait("fresh controller", terminal_active)
                    x("type", "echo $((7*8))")
                    x("key", "Return")
                    wait("fresh Bash", lambda: "\n56\n" in output())
                    assert "wrong session" not in output()
                    assert "belongs to the old shell" not in output()
    print("A reused SSH session ID required a fresh window and retained the old draft.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh with a private X display")
    exercise()
    restart()
