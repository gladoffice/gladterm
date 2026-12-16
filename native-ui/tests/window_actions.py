"""Use catalog actions on real Bash panes through the command palette and CLI."""

import os

from automation import APP, panes, run
from crash import shell, window
from editor import clipboard
from flow import wait, x
from hosts import local_service
from quick_select import highlighted
from workspace import send, title


def exercise(api, wid):
    pid = int(x("getwindowpid", wid))

    def cli(*args, reject=False):
        return run("cli", "--window", pid, *args, reject=reject)

    def palette(action, expected):
        x("key", "ctrl+shift+x")
        title(wid, "Command palette")
        send(action)
        title(wid, expected)

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    title(wid, "Session 1")
    send("seq 1 100 && echo https://example.org/help")
    wait("scrollback", lambda: frame()["history"] > 45)
    cli("perform", "scroll.line_up")
    wait("one row back", lambda: frame()["offset"] == 1)
    cli("perform", "scroll.line_down")
    wait("one row forward", lambda: frame()["offset"] == 0)
    assert "desktop" in cli("perform", "terminal.clear_scrollback", reject=True)
    assert frame()["history"] > 45
    palette("terminal.quick_select", "Find")

    wait("URLs highlighted", highlighted)
    x("key", "Return")
    wait("only the URL copied", lambda: clipboard() == "https://example.org/help")
    x("key", "Escape")
    title(wid, "Session 1")

    palette("pane.split_left", "Session 2")
    first = panes(pid)[0]["pane"]
    assert int(cli("get-pane-direction", "right")) == first
    above = int(cli("perform", "pane.split_up"))
    title(wid, "Session 3")
    assert int(cli("get-pane-direction", "down")) == panes(pid)[1]["pane"]
    cli("perform", "pane.previous")
    title(wid, "Session 1")
    cli("perform", "pane.next")
    title(wid, "Session 3")
    assert next(p["pane"] for p in panes(pid) if p["active"]) == above
    cli("spawn")
    title(wid, "Session 4")
    cli("activate-tab", "--tab-index", 1)
    title(wid, "Session 3")
    for action in ("tab.close", "tab.close_right", "tab.close_others"):
        assert "desktop" in cli("perform", action, reject=True)
    assert len(panes(pid)) == 4
    palette("tab.close_right", "Session 3")
    wait("detached right tab", lambda: len(panes(pid)) == 3)
    cli("spawn")
    title(wid, "Session 5")
    palette("tab.close_others", "Session 5")
    wait("detached all split panes", lambda: len(panes(pid)) == 1)
    cli("spawn")
    title(wid, "Session 6")
    palette("tab.close", "Session 5")
    assert [p["session"] for p in panes(pid)] == [5]
    assert len(api.call("list")["sessions"]) == 6


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    with local_service() as api, window(shell(api)["id"], cli=[APP]) as wid:
        exercise(api, wid)
    print(
        "Line scroll, Quick Select, split direction, cycling and safe tab closure passed."
    )
