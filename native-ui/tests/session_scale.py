"""Filter and manage one workspace in a real window backed by 100 private PTYs."""

import os

from crash import serve, window
from flow import paste, screen, wait, x
from workspace import send, title

from bench.daemon import memory
from tests.test_daemon import visible


def exercise(daemon, api):
    pids = {}
    for i in range(100):
        job = api.call(
            "spawn",
            argv=["/bin/cat"],
            workspace=f"项目{i // 10:02d}",
            cols=100,
            rows=40,
        )
        pids[job["id"]] = job["pid"]

    def check(controlled, removed=()):
        rows = api.call("list")["sessions"]
        assert {s["id"]: s["pid"] for s in rows} == {
            sid: pid for sid, pid in pids.items() if sid not in removed
        }
        assert all(s["exit"] is None for s in rows)
        assert {s["id"] for s in rows if s["controlled"]} == controlled
        print(
            f"{len(rows)} sessions, {len(controlled)} tabs, "
            f"desktop PSS {memory(gui)['Pss']} KiB, daemon PSS {memory(daemon.pid)['Pss']} KiB",
            flush=True,
        )

    def echo(sid, text):
        send(text)

        def received():
            lines = visible(api.call("poll", id=sid, after=0, wait=0)).splitlines()
            return lines.count(text) == 2  # Terminal echo and cat output.

        wait(f"cat replied in session {sid}", received)

    def search(project):
        x("key", "ctrl+f")
        paste(project)
        x("key", "Escape")

    def browse():
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        search("项目07")

        def ten_rows():
            image = screen()
            # Wait for the tenth row and empty space below it before marking.
            return (
                len(image.crop((48, 667, 260, 710)).getcolors(10000)) > 20
                and len(image.crop((48, 720, 260, 759)).getcolors(10000)) == 1
            )

        wait("ten matching sessions", ten_rows)

    selected = set(range(71, 81))
    with window(1) as wid:
        gui = x("getwindowpid", wid)
        title(wid, "Session 1")
        echo(1, "before")
        browse()
        x("key", "ctrl+a")
        search("项目08")
        # With every mark hidden, Escape must close Sessions in one step.
        x("key", "alt+a", "alt+Delete", "Escape")
        title(wid, "Session 1")
        check({1})

        browse()
        x("key", "ctrl+a", "alt+a")
        title(wid, "Attach available")
        x("key", "Return", "Escape")
        title(wid, "Sessions")
        check({1})
        x("key", "alt+a")
        title(wid, "Attach available")
        x("key", "y")
        title(wid, "Session 71")
        echo(71, "attached")
        check({1} | selected)

        browse()
        x("key", "alt+Delete")
        title(wid, "End filtered")
        x("key", "y")
        title(wid, "Sessions")
        x("key", "Escape")
        title(wid, "Session 1")
        echo(1, "after")
        check({1}, removed=selected)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    with serve() as (daemon, api):
        try:
            exercise(daemon, api)
        except Exception:
            screen().save("native-ui/target/failed-session-scale.png")
            raise
