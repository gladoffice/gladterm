"""One real GPUI window, independent PTYs, startup scripts and local drafts."""

import os
import subprocess as sp
import sys
from contextlib import closing
from pathlib import Path
from time import sleep

from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    click,
    discard_draft,
    editable,
    reader,
    screen,
    wait,
    x,
)

from tests.test_daemon import visible

HOME = Path.home()


def exercise(api, app):
    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def raw(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    def title(sid):
        return x("getwindowname", wid) == f"GladTerm · Session {sid}"

    def selected(sid):
        wait(f"active tab {sid}", lambda: title(sid))
        wait(f"prompt {sid}", lambda: "ready>" in raw(sid))
        sleep(0.15)

    def verify(sid, n):
        x("type", f"echo $(({n}*7))")
        x("key", "Return")
        wait("input reached selected Bash", lambda: f"\n{n * 7}\n" in raw(sid))
        assert all(f"\n{n * 7}\n" not in raw(i) for i in sessions() if i != sid)

    def resources(count):
        fields = {}
        for file in ("status", "smaps_rollup"):
            for line in Path(f"/proc/{app.pid}/{file}").read_text().splitlines():
                if line.startswith(("Threads:", "Pss:")):
                    key, n, *_ = line.split()
                    fields[key] = int(n)
        tasks = Path(f"/proc/{app.pid}/task")
        fields["FD"] = len(list(Path(f"/proc/{app.pid}/fd").iterdir()))
        owned = [
            p for t in tasks.iterdir() for p in (t / "children").read_text().split()
        ]
        assert not owned, f"Unexpected helpers {owned}"
        print(count, "tabs", fields, flush=True)

    def copied():
        x("key", "ctrl+a", "ctrl+c")
        sleep(0.1)
        return sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4)

    wid = x("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[0]
    x("windowmove", wid, 0, 0, "windowfocus", wid, "mousemove", 1200, 980)
    selected(1)
    verify(1, 6)
    resources(1)
    if "--scale" in sys.argv:
        for i in range(2, 51):
            x("key", "ctrl+shift+t")
            selected(i)
            if i in (10, 30, 50):
                resources(i)
        verify(50, 14)
        assert all(s["controlled"] for s in sessions().values())
        x("key", "ctrl+shift+o")
        wait("session list", lambda: x("getwindowname", wid) == "GladTerm · Sessions")

        def highlight(start, end):
            img = screen()
            return next(
                (
                    y
                    for y in range(start, end)
                    if img.getpixel((410, y)) == (41, 61, 84)
                ),
                None,
            )

        wait("last row scrolled into view", lambda: highlight(680, 800))
        x("key", "Home")
        top = wait("first row scrolled into view", lambda: highlight(70, 160))
        click(410, top + 16)
        selected(1)
        x("key", "ctrl+Page_Up")
        selected(50)
        x("key", "ctrl+Page_Down")
        selected(1)
        verify(1, 15)
        for i in range(2, 51):
            x("key", "ctrl+shift+w")
            selected(i)
        wait(
            "49 released controllers",
            lambda: sum(s["controlled"] for s in sessions().values()) == 1,
        )
        assert (HOME / "started").read_text() == "x" * 50
        sleep(1.1)
        resources(1)
        verify(50, 16)
        return
    x("type", "cat guide")
    x("key", "Return")
    wait("guide", lambda: "Terminal protocols" in raw(1))
    x("key", "F6")
    wait("first editor", editable)
    x("type", "only in first tab")
    assert copied() == b"only in first tab"
    x("key", "ctrl+shift+t")
    selected(2)
    assert not reader()
    verify(2, 8)
    x("key", "F6")
    wait("second editor", editable)
    x("type", "draft two")
    assert copied() == b"draft two"
    x("key", "ctrl+Page_Up")
    selected(1)
    wait("Reader restored", editable)
    assert copied() == b"only in first tab"
    x("key", "ctrl+Page_Down")
    selected(2)
    wait("second draft restored", editable)
    assert copied() == b"draft two"

    def discarding():
        return x("getwindowname", wid) == "GladTerm · Unsaved drafts"

    x("key", "ctrl+shift+w")
    wait("draft confirmation", discarding)
    x("key", "ctrl+shift+w", "Return")
    assert discarding() and sessions()[2]["controlled"]
    x("key", "Escape")
    selected(2)
    wait("canceled detach", editable)
    assert copied() == b"draft two"
    x("key", "ctrl+shift+w")
    wait("explicit detach", discarding)
    discard_draft()
    selected(1)
    wait("release 2", lambda: not sessions()[2]["controlled"])
    assert "draft two" not in raw(2)
    x("key", "F6")
    wait("first grid", lambda: not reader())
    # Copy draft is visible here, so the new-tab button sits 108 px further left.
    click(448, 26)
    selected(3)
    verify(3, 9)
    x("key", "ctrl+shift+t")
    selected(4)
    x("key", "ctrl+shift+t")
    selected(5)
    verify(5, 11)
    assert len(x("search", "--onlyvisible", "--pid", app.pid).splitlines()) == 1
    resources(4)
    click(49, 26)
    selected(1)
    x("key", "F6")
    wait("first editor after click", editable)
    assert copied() == b"only in first tab"
    capture("tabs")
    x("key", "F6")
    wait("first terminal", lambda: not reader())
    x("key", "ctrl+Page_Up")
    selected(5)
    for remaining in (4, 3, 1):
        x("key", "ctrl+shift+w")
        selected(remaining)
    wait(
        "detached tabs", lambda: sum(s["controlled"] for s in sessions().values()) == 1
    )
    assert all(s["exit"] is None for s in sessions().values())
    assert (HOME / "started").read_text() == "x" * 5
    verify(1, 13)
    sleep(1.1)
    resources(1)
    print("5 fresh PTYs, 5 startup calls, 2 isolated drafts, 4 tabs detached.")


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    config = HOME / ".config/gladterm"
    config.mkdir(parents=True)
    (HOME / "guide").write_bytes(Path("tests/guide.txt").read_bytes())
    (config / "startup.lua").write_text("""
local f = assert(io.open(os.getenv("HOME") .. "/started", "a"))
f:write("x")
f:close()
env.PS1 = "ready> "
argv = {"/bin/bash", "--noprofile", "--norc", "-i"}
""")
    with sp.Popen(
        [*CLI, "serve", "--engine", os.environ["GLADTERM_ENGINE"]], cwd=HOME
    ) as server:
        try:
            wait("private daemon", Path(SOCKET).is_socket)
            with closing(Connection(SOCKET)) as api, sp.Popen([*CLI, "open"]) as app:
                try:
                    exercise(api, app)
                except Exception:
                    screen().save("native-ui/target/failed-tabs.png")
                    raise
                finally:
                    app.terminate()
        finally:
            server.terminate()


if __name__ == "__main__":
    main()
