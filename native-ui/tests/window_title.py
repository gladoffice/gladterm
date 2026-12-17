"""Set and reset the X11 title of one running GladTerm window from CLI and Lua."""

import json
import os

from automation import APP, HOME, mcp, run
from crash import shell, window
from flow import wait, x
from hosts import local_service
from workspace import title


def exercise(wid, other):
    pid = int(x("getwindowpid", wid))

    def cli(*args, reject=False):
        return run("cli", "--window", pid, *args, reject=reject)

    def custom(name):
        wait(name, lambda: x("getwindowname", wid) == name)

    title(wid, "Session 1")
    title(other, "Session 2")
    run("cli", "set-window-title", "Ambiguous", reject=True)
    cli("set-tab-title", "Build")
    cli("set-window-title", "  项目A  ")
    custom("项目A")
    title(other, "Session 2")
    windows = json.loads(run("cli", "list-windows", "--json"))
    assert {w["window"]: w["title"] for w in windows} == {
        pid: "项目A",
        int(x("getwindowpid", other)): None,
    }
    assert "项目A" in run("cli", "list-windows")
    _, (listing,) = mcp(pid, ("gladterm_list_windows", {}))
    public = listing["result"]["structuredContent"]["windows"]
    assert all("title" not in w for w in public)

    for bad in ("A\nB", "x" * 81, "A\u202eB"):
        assert "80" in cli("set-window-title", bad, reject=True)
    custom("项目A")
    x("windowfocus", wid, "key", "ctrl+shift+p")
    title(wid, "Command palette")
    assert "dialog" in cli("set-window-title", "Busy", reject=True)
    x("key", "Escape")
    custom("项目A")
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "End", "w")
    custom("项目A · Watching")
    cli("activate-tab", "--tab-index", 1)
    custom("项目A")

    script = HOME / "title.lua"
    script.write_text(
        """
        assert(gladterm.list().title == "项目A")
        gladterm.set_window_title("Nightly tests")
        gladterm.set_tab_title("Logs")
        """
    )
    run("lua", "--window", pid, script)
    custom("Nightly tests")
    cli("set-window-title", "")
    title(wid, "Session 1 · Logs")
    assert json.loads(cli("list", "--json"))["title"] is None
    title(other, "Session 2")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh")
    with local_service() as api:
        first, second = shell(api), shell(api)
        with (
            window(first["id"], cli=[APP]) as wid,
            window(second["id"], cli=[APP]) as other,
        ):
            exercise(wid, other)
    print("Window titles, tab switching, watch status and automatic reset passed")
