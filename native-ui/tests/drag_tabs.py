"""Reorder named split tabs with the pointer in a real GPUI window."""

import os

import classic
from crash import serve, shell, window
from flow import count, screen, wait, x
from workspace import palette, send, title

from tests.test_daemon import visible


def exercise(api, wid):
    def key(shortcut, expected):
        x("key", shortcut)
        title(wid, expected)

    def verify_focus(sid, n):
        expected = f"\n{n * 7}\n"
        send(f"echo $(({n}*7))")
        wait(
            f"input stayed with shell {sid}",
            lambda: expected in visible(api.call("poll", id=sid, after=0, wait=0)),
        )

    def drag(start, end, line, cancel=False):
        def marker():
            return count(classic.ACCENT, (line - 3, 12, line + 6, 39)) > 40

        x("mousemove", start, 28, "mousedown", 1, "mousemove", end, 28)
        wait("insertion line", marker)
        if cancel:
            x("key", "Escape")
            wait("drag canceled", lambda: not marker())
        x("mouseup", 1, "mousemove", 1200, 980)
        wait("drag complete", lambda: not marker())

    title(wid, "Session 1")
    x("windowsize", wid, 1280, 866)
    palette(wid, "pane.split_right", "Session 2")
    key("ctrl+shift+r", "Rename tab")
    send("Build")
    title(wid, "Session 2 · Build")
    key("ctrl+shift+t", "Session 3")
    key("ctrl+shift+t", "Session 4")
    wait(
        "three tabs painted", lambda: screen().getpixel((460, 45)) == classic.BACKGROUND
    )

    # Moving Build past both neighbours must keep their relative order.
    drag(110, 510, 543)
    title(wid, "Session 4")
    verify_focus(4, 9)
    key("ctrl+Page_Down", "Session 2 · Build")
    verify_focus(2, 8)
    drag(415, 86, 54, cancel=True)
    key("ctrl+alt+1", "Session 3")
    key("ctrl+alt+3", "Session 2 · Build")

    drag(415, 86, 54)
    verify_focus(2, 11)
    key("ctrl+shift+space", "Session 1 · Build")
    key("ctrl+alt+2", "Session 3")
    key("ctrl+alt+1", "Session 1 · Build")

    # Hold the last tab at the left edge until the first label scrolls back.
    x("windowsize", wid, 940, 866)
    for sid in range(5, 9):
        key("ctrl+shift+t", f"Session {sid}")
    key("ctrl+alt+1", "Session 1 · Build")
    key("ctrl+alt+2", "Session 3")
    wait(
        "second tab active", lambda: screen().getpixel((200, 45)) == classic.BACKGROUND
    )

    # Build is the only split. Compare the strokes of its icon, which stay
    # visible under the floating preview shadow while the strip scrolls.
    def split_at_start(right=87):
        icon = screen().crop((63, 26, right, 36))
        return sum(n for n, rgb in icon.getcolors() if min(rgb) > 85) > 49

    # Without room for its label, a tab centers the icon.
    wait("Build at the start", lambda: split_at_start(111))
    x("windowsize", wid, 540, 866)
    wait("compact icon strip", lambda: "540x866" in x("getwindowgeometry", wid))
    key("ctrl+alt+7", "Session 8")
    wait("last tab active", lambda: screen().getpixel((201, 45)) == classic.BACKGROUND)
    # The active tab is wide enough for its title and ×. Drag it by the title.
    x("mousemove", 160, 28, "mousedown", 1, "mousemove", 60, 28)
    wait("scrolled to Build", split_at_start)

    def at_rest():
        before = screen().crop((0, 0, 540, 52)).tobytes()
        x("sleep", 0.4)
        return screen().crop((0, 0, 540, 52)).tobytes() == before

    wait("tab strip at rest", at_rest)
    x("mouseup", 1, "mousemove", 1200, 980)
    key("ctrl+alt+2", "Session 1 · Build")
    key("ctrl+alt+1", "Session 8")
    verify_focus(8, 12)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save("native-ui/target/failed-drag-tabs.png")
                raise
        print("Reordered active and background tabs, canceled a drag and scrolled.")
