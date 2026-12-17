"""Start ./gladterm with no command in a private desktop and XDG_RUNTIME_DIR."""

import os
import subprocess as sp
from contextlib import closing
from pathlib import Path

from builtin_views import file_row, file_visible, text_at
from crash import window
from editor import check_draft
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
            (y for y in range(430, 550) if shot.getpixel((660, y)) == (34, 49, 70)),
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
                        x("type", "n=9; echo $((n*3))")
                        x("key", "Return")
                        wait(
                            "second Bash ready for detach",
                            lambda: (
                                "\n27\n"
                                in visible(api.call("poll", id=2, after=0, wait=0))
                            ),
                        )
                        x("key", "ctrl+shift+w")
                        title("Session 1")
                        wait(
                            "second tab released",
                            lambda: sum(s["controlled"] for s in sessions()) == 1,
                        )
                        x("type", "echo $((n*8))")
                        x("key", "Return")
                        wait("original shell after detach", lambda: "\n88\n" in raw())
                        with window(sid=2, cli=cli) as other:
                            wait(
                                "second shell reattached",
                                lambda: (
                                    x("getwindowname", other) == "GladTerm · Session 2"
                                ),
                            )
                            x("type", "echo $((n*8))")
                            x("key", "Return")
                            wait(
                                "detached shell preserved",
                                lambda: (
                                    "\n72\n"
                                    in visible(api.call("poll", id=2, after=0, wait=0))
                                ),
                            )
                        wait(
                            "killed GUI released its tab",
                            lambda: sum(s["controlled"] for s in sessions()) == 1,
                        )
                        assert len(sessions()) == 2 and calls.read_text() == "xx"
                    project = home / "本地项目"
                    project.mkdir()
                    (project / "hello.rs").write_text("fn from_project() {}\n")
                    with window(cli=[CLI[0], "open", "--cd", project]) as wid:
                        title("Session 3")
                        x("key", "ctrl+shift+b")
                        wait("project tree", lambda: file_visible(0))
                        click(142, file_row(0))
                        wait("project file", lambda: text_at((611, 126, 780, 152)))
                        check_draft("fn from_project() {}\n")
                        click(380, 380)
                        x("type", "pwd")
                        x("key", "Return")
                        wait(
                            "same folder in Bash",
                            lambda: (
                                str(project)
                                in visible(api.call("poll", id=3, after=0, wait=0))
                            ),
                        )
            except Exception:
                screen().save("native-ui/target/failed-launcher.png")
                raise
            finally:
                server.terminate()
    print(
        "No-command launch, retry, empty list, Bash resume, new shell and --cd file passed."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    exercise()
