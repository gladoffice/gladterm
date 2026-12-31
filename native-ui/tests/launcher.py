"""Start ./gladterm with no command in a private desktop and XDG_RUNTIME_DIR."""

import os
import subprocess as sp
from contextlib import chdir, closing
from pathlib import Path

import classic
from board import ROWS
from builtin_views import file_row, file_visible, open_row, text_at
from crash import window
from editor import check_draft
from flow import CLI, Connection, click, count, drag, keep_sessions, screen, wait, x
from sessions import close_window

from tests.processes import wait_for_service
from tests.test_daemon import visible


def exercise():
    home = Path.home()
    socket = home / f"gladterm-{os.getuid()}" / "control"
    config = home / ".config/gladterm"
    keep_sessions(config)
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
            (y for y in range(430, 550) if shot.getpixel((660, y)) == classic.CONTROL),
            None,
        )

    socket.parent.mkdir(mode=0o700)
    with window(cli=cli) as wid:
        title("Connection failed")
        with sp.Popen([*cli, "serve"], cwd=home) as server:
            try:
                wait_for_service(server, socket)
                with closing(Connection(str(socket))) as api:

                    def sessions():
                        return sorted(
                            api.call("list")["sessions"], key=lambda s: s["id"]
                        )

                    def frame():
                        return api.call("poll", id=1, after=0, wait=0)

                    def raw():
                        return visible(frame())

                    click(660, wait("retry list", retry) + 12)
                    title("Sessions")
                    x("key", "End", "Return")
                    title("Sessions")
                    assert not calls.exists() and not sessions()
                    close_window(wid)

                    script = config / "window.lua"
                    script.write_text('gladterm.set_tab_title("Fresh")\n')
                    with window(cli=[CLI[0]]) as wid:
                        title("Session 1 · Fresh")
                        wait("startup", lambda: "ready>" in raw())
                        wait(
                            "first launch uses the full width",
                            lambda: frame()["cols"] == 112,
                        )
                        click(296, 26)  # New pane after the wider renamed tab.
                        wait("left project tree", lambda: file_visible(0))
                        click(89, 68)
                        title("Sessions")
                        wait(
                            "left Sessions row",
                            lambda: count(classic.SELECTED, ROWS) > 2000,
                        )
                        click(650, 310)
                        before = frame()["cols"]
                        drag(223, 300, 172, 300)
                        wait("narrower Sessions pane", lambda: frame()["cols"] > before)
                        columns = frame()["cols"]
                        x("type", "n=11; echo $((n*3))")
                        x("key", "Return")
                        wait("first result", lambda: "\n33\n" in raw())
                        pid = sessions()[0]["pid"]
                        close_window(wid)
                        wait("window closed", lambda: not sessions()[0]["controlled"])

                    script.write_text('gladterm.set_tab_title("Unexpected")\n')
                    with window(cli=[CLI[0]]) as wid:
                        title("Session 1 · Fresh")
                        wait(
                            "restored Sessions row",
                            lambda: count(classic.SELECTED, ROWS) > 2000,
                        )
                        assert frame()["cols"] == columns
                        x("type", "echo $((n*7))")
                        x("key", "Return")
                        wait("resumed Bash", lambda: "\n77\n" in raw())
                        assert len(sessions()) == 1 and sessions()[0]["pid"] == pid
                        assert calls.read_text() == "x"
                        title("Session 1 · Fresh")
                        script.unlink()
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
                        title("Session 1 · Fresh")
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

                    def project_columns():
                        return api.call("poll", id=3, after=0, wait=0)["cols"]

                    def right_tree():
                        y = file_row(0)
                        return project_columns() < 100 and text_at(
                            (629, y - 10, 704, y + 10)
                        )

                    saved = home / ".local/state/gladterm/last-window.json"
                    saved.unlink()
                    with chdir(project), window(cli=[CLI[0]]) as wid:
                        title("Session 3")
                        x("key", "ctrl+shift+b")
                        wait("project tree", lambda: file_visible(0))
                        open_row(142, 0)
                        wait("project file", lambda: text_at((611, 137, 766, 165)))
                        check_draft("fn from_project() {}\n")
                        click(380, 380)
                        x("type", "pwd")
                        x("key", "Return")
                        wait(
                            "same folder in Bash",
                            lambda: (
                                # The narrow pane can wrap a long path.
                                str(project)
                                in visible(
                                    api.call("poll", id=3, after=0, wait=0)
                                ).replace("\n", "")
                            ),
                        )
                        x(
                            "mousemove", 150, 68, "click", 3, "key", "Home", "Return"
                        )  # Stack Files beside Editor in the right dock.
                        wait("tree beside Editor", right_tree)
                        close_window(wid)
                        wait(
                            "released project", lambda: not sessions()[2]["controlled"]
                        )

                    # Reopening should read the file from disk, including edits
                    # made while the window was closed.
                    updated = "fn changed_on_disk() {}\n"
                    (project / "hello.rs").write_text(updated)
                    with window(cli=[CLI[0]]) as wid:
                        title("Session 3")
                        wait(
                            "project shell controlled",
                            lambda: sessions()[2]["controlled"],
                        )
                        wait("right dock restored on Files", right_tree)
                        click(602, 68)  # Editor remains the first tab.
                        wait("source text", lambda: text_at((611, 137, 766, 165)))
                        click(670, 150)
                        check_draft(updated)
            except Exception:
                screen().save("native-ui/target/failed-launcher.png")
                raise
            finally:
                server.terminate()
    print(
        "No-command launch, retry, empty list, Bash resume, new shell and project file passed."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    exercise()
