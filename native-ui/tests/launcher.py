"""Start ./gladterm with no command in a private desktop and XDG_RUNTIME_DIR."""

import os
import subprocess as sp
from contextlib import closing
from pathlib import Path

from crash import window
from flow import CLI, Connection, click, screen, wait, x
from sessions import close_window

from tests.test_daemon import visible


def exercise():
    home = Path.home()
    socket = home / f"gladterm-{os.getuid()}" / "control"
    config = home / ".config/gladterm"
    config.mkdir(parents=True)
    (config / "startup.lua").write_text("""
local f = assert(io.open(os.getenv("HOME") .. "/calls", "a"))
f:write("x")
f:close()
env.PS1 = "ready> "
argv = {"/bin/bash", "--noprofile", "--norc", "-i"}
""")
    calls = home / "calls"
    cli = [CLI[0], "--socket", str(socket)]

    def title(label):
        wait(label, lambda: x("getwindowname", wid) == f"GladTerm · {label}")

    def retry():
        shot = screen()
        return next(
            (y for y in range(430, 550) if shot.getpixel((660, y)) == (36, 54, 75)),
            None,
        )

    socket.parent.mkdir(mode=0o700)
    with window(cli=cli) as wid:
        title("Connection failed")
        with sp.Popen([*cli, "serve"], cwd=home) as server:
            try:
                wait("private service", socket.is_socket)
                with closing(Connection(str(socket))) as api:

                    def sessions():
                        return api.call("list")["sessions"]

                    def raw():
                        return visible(api.call("poll", id=1, after=0, wait=0))

                    click(660, wait("retry list", retry) + 12)
                    title("Sessions")
                    x("key", "End", "Return")
                    title("Sessions")
                    assert not calls.exists() and not sessions()
                    x("key", "ctrl+shift+t")
                    title("Session 1")
                    wait("startup", lambda: "ready>" in raw())
                    x("type", "n=11; echo $((n*3))")
                    x("key", "Return")
                    wait("first result", lambda: "\n33\n" in raw())
                    pid = sessions()[0]["pid"]
                    close_window(wid)
                    wait("window closed", lambda: not sessions()[0]["controlled"])

                    with window(cli=[CLI[0]]) as wid:
                        title("Sessions")
                        assert not sessions()[0]["controlled"]
                        x("key", "Return")
                        title("Session 1")
                        x("type", "echo $((n*7))")
                        x("key", "Return")
                        wait("resumed Bash", lambda: "\n77\n" in raw())
                        assert len(sessions()) == 1 and sessions()[0]["pid"] == pid
                        assert calls.read_text() == "x"
                        x("key", "ctrl+shift+o")
                        title("Sessions")
                        x("key", "ctrl+shift+t")
                        title("Session 2")
                        wait("second startup", lambda: calls.read_text() == "xx")
                        assert len(sessions()) == 2
            except Exception:
                screen().save("native-ui/target/failed-launcher.png")
                raise
            finally:
                server.terminate()
    print(
        "No-command launch, retry, empty list, Bash resume and explicit new shell passed."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    exercise()
