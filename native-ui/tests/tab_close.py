"""Detach real PTYs from a split, a tab or a group of tabs in GPUI."""

import os
import subprocess as sp
from pathlib import Path

import classic
from crash import serve, window
from editor import clipboard
from flow import click, count, keep_sessions, screen, wait, x
from sessions import close_window
from workspace import palette, send, title, welcome

from tests.test_daemon import visible


def exercise(api, wid):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def attached(*ids):
        def owners():
            return {s["id"] for s in api.call("list")["sessions"] if s["controlled"]}

        wait(f"attached sessions {ids}", lambda: owners() == set(ids))

    def open_session(sid):
        x("key", "ctrl+shift+t")
        title(wid, f"Session {sid}")

    def sessions_beside_blank_workspace():
        image = screen()
        return (
            image.crop((410, 95, 900, 815)).getcolors(1) is not None
            and image.crop((15, 95, 350, 815)).getcolors(1) is None
        )

    def empty_workspace():
        welcome(wid)
        attached()

    def tab_menu(left, *keys):
        x("mousemove", left, 28, "click", 3, "mousemove", 1200, 980)
        if keys:
            x("key", *keys, "Return")

    def confirm_tabs():
        def confirm_y():
            image = screen()
            return next(
                (
                    y
                    for y in range(430, 560)
                    if image.getpixel((720, y)) == classic.ACCENT
                ),
                None,
            )

        title(wid, "Close tabs")
        click(720, wait("confirm close tabs", confirm_y) + 10)

    title(wid, "Session 1")

    # Partial coverage along the small smile should survive scaling to 24 px.
    def smooth_smile():
        pixels = screen().crop((21, 24, 35, 36)).getcolors()
        return sum(n for n, (r, g, b) in pixels if 50 < r < 215 and r > g and r > b) > 5

    wait("antialiased toolbar smile", smooth_smile)
    palette(wid, "pane.split_right", "Session 2")
    events = Path.home() / "focus"
    wait("focus left the first pane", lambda: events.read_bytes().endswith(b"\x1b[O"))
    # The title and the focus change before the pane headers are painted.
    wait("painted headers", lambda: count(classic.PANEL, (200, 56, 400, 82)) > 4000)
    before = events.read_bytes()
    click(131, 68)  # Close the inactive pane from its header.
    attached(2)
    title(wid, "Session 2")
    wait("remaining pane fills the tab", lambda: frame(2)["cols"] == 112)
    assert events.read_bytes() == before

    palette(wid, "pane.split_right", "Session 3")
    open_session(4)
    x("mousemove", 110, 30, "click", 2)
    attached(4)
    title(wid, "Session 4")
    send("echo $((7*9))")
    wait("input stays in the foreground", lambda: "\n63\n" in visible(frame(4)))

    send("exec /bin/bash --noprofile --norc -i")
    wait("Bash bracketed paste", lambda: "bracketed" in frame(4)["modes"])
    palette(wid, "pane.split_right", "Session 5")
    open_session(6)
    title(wid, "Session 6")
    attached(4, 5, 6)
    tab_menu(112, "End", "Up", "Up", "Up")  # Close tab at the pointer
    attached(6)

    palette(wid, "pane.split_right", "Session 7")
    open_session(8)
    open_session(9)
    tab_menu(112, "End")  # Close tabs to the right
    title(wid, "Close tabs")
    x("key", "Escape")
    title(wid, "Session 9")
    attached(6, 7, 8, 9)
    tab_menu(112, "End")
    confirm_tabs()
    title(wid, "Session 7")
    attached(6, 7)
    x("key", "ctrl+shift+z")
    wait("zoomed right pane", lambda: frame(7)["cols"] == 112)
    x("key", "ctrl+shift+w")
    title(wid, "Session 6")
    attached(6)
    wait("zoom cleared after detach", lambda: frame(6)["cols"] == 112)

    open_session(10)
    open_session(11)
    tab_menu(260, "End", "Up")  # Close other tabs on both sides of the middle tab
    confirm_tabs()
    title(wid, "Session 10")
    attached(10)
    send("echo $((7*8))")
    wait("focus follows the retained tab", lambda: "\n56\n" in visible(frame(10)))

    x("key", "ctrl+shift+w")
    empty_workspace()
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    wait(
        "Sessions on the left beside a blank workspace",
        sessions_beside_blank_workspace,
    )
    attached()
    before = {s["pid"] for s in api.call("list")["sessions"]}
    x("key", "Escape")
    empty_workspace()
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    click(28, 26)
    title(wid, "Settings")
    x("key", "Escape")
    title(wid, "Sessions")
    x("key", "Escape")
    empty_workspace()
    assert {s["pid"] for s in api.call("list")["sessions"]} == before
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    send("tab.new")
    title(wid, "Session 12")
    attached(12)
    send("exec /bin/bash --noprofile --norc -i")
    wait("fresh Bash prompt", lambda: "bracketed" in frame(12)["modes"])
    send("n=13; echo $((n*2))")
    wait("new shell takes input", lambda: "\n26\n" in visible(frame(12)))
    x("mousemove", 110, 30, "click", 2)
    empty_workspace()
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    attached()
    x("key", "End", "Return")
    title(wid, "Session 12")
    attached(12)
    send("echo $((n*3))")
    wait("reattached original Bash", lambda: "\n39\n" in visible(frame(12)))

    x("key", "ctrl+shift+w")
    title(wid, "Sessions")
    x("key", "Escape")
    empty_workspace()

    click(390, 469)  # New terminal
    title(wid, "Session 13")
    attached(13)
    send("echo $((4*11))")
    wait("new terminal accepts input", lambda: "\n44\n" in visible(frame(13)))
    x("key", "ctrl+shift+w")
    empty_workspace()
    click(545, 469)  # Show sidebar
    wait("sidebar hides the welcome screen", sessions_beside_blank_workspace)
    wait("Files selected first", lambda: screen().getpixel((24, 85))[2] > 220)
    x("key", "ctrl+l", "ctrl+c")
    wait("fixed root without a terminal", lambda: clipboard() == "/")
    x("mousemove", 187, 68, "click", 2)
    wait("Inbox removed", lambda: screen().crop((172, 57, 205, 80)).getcolors(1))
    click(145, 68)
    wait("Git in the third tab", lambda: screen().getpixel((145, 85)) == classic.ACCENT)
    click(362, 68)
    wait("Git removed", lambda: screen().crop((131, 57, 160, 80)).getcolors(1))
    click(24, 68)
    wait("Files selected again", lambda: screen().getpixel((24, 85)) == classic.ACCENT)
    click(362, 68)
    x("mousemove", 650, 700)
    wait(
        "Files tab removed from the sidebar",
        lambda: screen().crop((82, 56, 128, 86)).getcolors(1),
    )
    wait(
        "one pinned tool still hides the welcome screen",
        sessions_beside_blank_workspace,
    )
    click(362, 68)
    empty_workspace()

    pid = x("getwindowpid", wid)
    close_window(wid)
    wait(
        "explicit window close exits the empty window",
        lambda: (
            sp.run(
                ["xdotool", "search", "--onlyvisible", "--pid", pid],
                check=False,
                timeout=5,
                capture_output=True,
            ).returncode
            == 1
        ),
    )
    sessions = api.call("list")["sessions"]
    assert len(sessions) == 13 and all(s["exit"] is None for s in sessions)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    keep_sessions()
    with serve() as (_, api):
        api.call(
            "spawn",
            argv=[
                "/bin/sh",
                "-ec",
                r"stty raw -echo; : >focus; printf '\033[?1004h'; exec tee focus >/dev/null",
            ],
            cols=100,
            rows=40,
        )
        wait(
            "focus reports enabled",
            lambda: "focus" in api.call("poll", id=1, after=0, wait=0)["modes"],
        )
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save("native-ui/target/failed-tab-close.png")
                raise
        print(
            "Pane, tab and batch closes preserved 13 sessions. Welcome actions, "
            "reattach, pane detach and window close passed."
        )
