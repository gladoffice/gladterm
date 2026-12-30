"""Check sessions to search, follow matches in their terminals and keep Search open."""

import os
from pathlib import Path

import classic
from crash import serve, shell, window
from daily import copied
from editor import clipboard
from flow import (
    MATCH,
    RESULTS,
    SELECTED_MATCH,
    count,
    highlighted,
    matches,
    paste,
    pick,
    screen,
    wait,
    x,
)
from workspace import palette, send, title

from tests.test_daemon import visible

# Rows of the terminal that stay visible above the search window.
GRID = (20, 58, 920, 110)


def all_button():
    """The All button is filled only while every session is checked."""
    return count(classic.ACCENT, (46, 270, 480, 330)) > 6000


def exercise(api):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def showing(sid):
        return x("getwindowname", wid) == f"GladTerm · Session {sid}"

    def search(query):
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        # The window opens with the last search. Its results are not the new ones.
        x("key", "ctrl+a", "BackSpace")
        wait("no results of the last search", lambda: matches() == 0)
        paste(query)

    shell(api)
    with window(1) as wid:
        for sid in (1, 2, 3, 4):
            if sid == 3:
                # The second tab now has 3 on the left and 2 on the right.
                palette(wid, "pane.split_left", "Session 3")
            elif sid > 1:
                x("key", "ctrl+shift+t")
            title(wid, f"Session {sid}")
            # Only the output matches. Leave it well above the live viewport.
            send(f'echo build"scope" {sid}; seq 1 101')
            wait("scrollback", lambda sid=sid: frame(sid)["history"] > 40)

        x("key", "ctrl+Page_Down")
        title(wid, "Session 1")
        search("buildscope")
        wait("only the current session at first", highlighted)
        copied("buildscope 1")
        # Compare identical highlighted words, independent of the installed font.
        single = matches()
        x("key", "alt+a")
        wait("all four sessions", lambda: matches() > 3.5 * single)
        copied("buildscope 1")
        x("key", "Down")
        copied("buildscope 3")
        x("key", "Down")
        copied("buildscope 2")
        x("key", "alt+a")
        wait("nothing checked, nothing found", lambda: matches() == 0)
        x("sleep", 0.3)
        screen().save("native-ui/target/search-none.png")

        # Every check applies at once. All follows the last box in both ways.
        x("key", "alt+Down")
        assert not all_button()
        x("key", "Down", "space", "Down", "space", "Down", "space")
        x("sleep", 0.3)
        assert not all_button()
        # The open list covers some of the results.
        x("key", "Escape")
        wait("three sessions", lambda: 2.5 * single < matches() < 3.5 * single)
        x("key", "alt+Down", "End", "space")
        wait("All after the last box", all_button)
        x("sleep", 0.3)
        screen().save("native-ui/target/search-sessions.png")
        x("key", "space")
        wait("All cleared by one box", lambda: not all_button())
        x("key", "Home", "space")
        wait("All checks everything", all_button)
        x("key", "space")
        wait("All again unchecks everything", lambda: not all_button())
        x("key", "Down", "space", "Down", "Down", "space", "Escape")
        title(wid, "Find")
        wait("sessions 1 and 2", lambda: 1.5 * single < matches() < 2.5 * single)
        x("key", "ctrl+a")
        paste("buildscope 3")
        wait("left pane excluded", lambda: not highlighted())
        x("key", "ctrl+a")
        paste("buildscope 2")
        wait("right pane included", highlighted)
        copied("buildscope 2")
        assert all(frame(i)["offset"] == 0 for i in (1, 2, 3, 4))

        # Enter moves the terminal and leaves the search window in place.
        x("key", "Return")
        wait("terminal in front", lambda: showing(2))
        wait("visible result", lambda: visible(frame(2)).startswith("buildscope 2"))
        assert frame(2)["offset"] > 0
        assert frame(1)["offset"] == frame(3)["offset"] == frame(4)["offset"] == 0
        wait("match in the terminal", lambda: count(SELECTED_MATCH, GRID) > 300)
        title(wid, "Find")
        x("key", "ctrl+a")
        paste("buildscope")
        wait("both sessions again", lambda: matches() > 1.5 * single)
        copied("buildscope 2")
        x("key", 69)  # Physical F3 on Xvfb.
        wait("next result", lambda: showing(1) and frame(1)["offset"] > 0)
        wait("match in session 1", lambda: count(SELECTED_MATCH, GRID) > 300)
        x("key", "shift+69")
        wait("previous result", lambda: showing(2))
        x("sleep", 0.3)
        screen().save("native-ui/target/search-scope.png")
        x("key", "Escape")
        title(wid, "Session 2")
        wait(
            "highlights gone",
            lambda: count(SELECTED_MATCH, GRID) + count(MATCH, GRID) == 0,
        )

        # Title hits and transcript hits share one list. F3 must go to
        # the output, while Enter on the title returns to the active split.
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        send("BuildScope")
        title(wid, "Session 2 · BuildScope")
        search("buildscope")
        x("key", "alt+a")
        wait("lines under both split titles", lambda: matches() > 3.5 * single)
        copied("BuildScope")
        x("key", 69)  # Physical F3 on Xvfb.
        copied("buildscope 2")
        x("key", "Up")
        copied("BuildScope")
        x("key", "Up")
        pick(wid, "Session 2 · BuildScope")
        x("key", "ctrl+shift+r")
        title(wid, "Rename tab")
        x("key", "ctrl+a", "BackSpace", "Return")
        title(wid, "Session 2")

        # A session without a tab can be searched but not moved.
        extra = api.call(
            "spawn",
            argv=["sh", "-c", "echo detachedscope; seq 101; exec cat"],
            cols=100,
            rows=40,
        )["id"]
        wait("detached scrollback", lambda: frame(extra)["history"] > 40)
        search("detachedscope")
        x("key", "alt+a")
        wait("detached result", highlighted)
        copied("detachedscope")
        x("key", "Return")
        title(wid, "Find")
        assert frame(extra)["offset"] == 0
        assert not next(s for s in api.call("list")["sessions"] if s["id"] == extra)[
            "controlled"
        ]
        x("key", "Escape")
        title(wid, "Session 2")

        # The wide glyph cannot fit in the last column. F3 must reach the
        # second occurrence after that soft wrap without duplicating rows.
        width = frame(2)["cols"]
        history = frame(2)["history"]
        # POSIX printf accepts octal bytes for 中 even in a non-UTF-8 shell.
        send(rf"printf 'rep''eat%0*d\344\270\255rep''eat\n' {width - 7} 0; seq 101")
        wait("wrapped line", lambda: frame(2)["history"] > history + 95)
        search("repeat")
        wait("active occurrence", lambda: count(SELECTED_MATCH, RESULTS) > 250)
        copied("repeat" + "0" * (width - 7) + "中repeat")
        x("key", 69, "Return")
        wait(
            "matching continuation row",
            lambda: visible(frame(2)).startswith("中repeat"),
        )
        wait("second match in the terminal", lambda: count(SELECTED_MATCH, GRID) > 300)
        x("key", "Escape")
        title(wid, "Session 2")
        send("echo $((6*7))")
        wait("keyboard back in the terminal", lambda: "\n42\n" in visible(frame(2)))

        # Changing tabs keeps the checks. Ctrl+Shift+F there searches that tab.
        search("buildscope")
        wait("the current session again", highlighted)
        copied("buildscope 2")
        x("windowfocus", "--sync", wid, "key", "ctrl+Page_Up")
        wait("first tab", lambda: showing(1))
        title(wid, "Find")
        copied("buildscope 2")
        x("windowfocus", "--sync", wid, "key", "ctrl+shift+f")
        title(wid, "Find")
        wait("session 2 stays checked", lambda: matches() > 1.5 * single)
        copied("buildscope 1")
        # Ctrl+C takes selected text, until the user moves to a result.
        x("key", "ctrl+a", "ctrl+c")
        wait("copied query", lambda: clipboard() == "buildscope")
        x("key", "Down", "ctrl+c")
        wait("copied line", lambda: clipboard().startswith("buildscope "))
        # The next section searches for the same text, which typing replaces.
        x("key", "ctrl+Tab")
        title(wid, "File")
        x("key", "ctrl+c")
        wait("carried query", lambda: clipboard() == "buildscope")
        x("key", "Escape")
        title(wid, "Session 1")

        # A full history drops rows while its tab is hidden, and the last frame
        # of that tab is old. The jump must still mark the right row.
        hold = Path.home() / "hold"
        x("key", "ctrl+shift+t")
        busy = extra + 1
        title(wid, f"Session {busy}")
        send(
            'seq 5000; while sleep 0.02; do [ -e "$HOME/hold" ] ||'
            ' echo "tick $((n += 1))."; done'
        )
        wait("full history", lambda: "tick 1." in visible(frame(busy)))
        x("key", "ctrl+Page_Up")
        wait("hidden log", lambda: not showing(busy))
        wait("rows dropped out of sight", lambda: "tick 150." in visible(frame(busy)))
        hold.touch()
        x("sleep", 0.3)
        search("tick 37.")
        x("key", "alt+a")
        wait("line of the hidden log", highlighted)
        copied("tick 37.")
        x("key", "Return")
        wait("log in front", lambda: showing(busy))
        wait("match in the log", lambda: count(SELECTED_MATCH, GRID) > 100)
        hold.unlink()
        wait("more output", lambda: frame(busy)["evicted"] > 1150)
        x("sleep", 0.3)
        assert count(SELECTED_MATCH, GRID) > 100
        assert visible(frame(busy)).startswith("tick 37.")


def later_sessions(api):
    """Ctrl+Shift+F in the last session that is not checked checks All."""

    def output(sid):
        title(wid, f"Session {sid}")
        send(f'echo build"scope" {sid}')
        wait(
            "output",
            lambda: (
                f"\nbuildscope {sid}\n"
                in visible(api.call("poll", id=sid, after=0, wait=0))
            ),
        )

    shell(api)
    with window(1) as wid:
        output(1)
        x("key", "ctrl+shift+t")
        output(2)
        x("key", "ctrl+shift+f")
        title(wid, "Find")
        paste("buildscope")
        wait("the current session", highlighted)
        single = matches()
        x("windowfocus", "--sync", wid, "key", "ctrl+Page_Up")
        wait("first tab", lambda: x("getwindowname", wid) == "GladTerm · Session 1")
        x("windowfocus", "--sync", wid, "key", "ctrl+shift+f")
        title(wid, "Find")
        wait("both sessions", lambda: matches() > 1.5 * single)
        x("windowfocus", "--sync", wid, "key", "ctrl+shift+t")
        wait("third tab", lambda: x("getwindowname", wid) == "GladTerm · Session 3")
        send('echo build"scope" 3')
        title(wid, "Find")
        x("sleep", 0.5, "key", 71)  # Physical F5 on Xvfb.
        wait("the new session too", lambda: matches() > 2.5 * single)

        # The second tab moves to the end during a click on it. The third session
        # takes its place in the list and stays checked.
        x("windowfocus", "--sync", wid, "key", "ctrl+Page_Up")
        title(wid, "Find")
        x("key", "alt+Down")
        wait("all three", all_button)
        x("mousemove", 200, 355, "sleep", 0.2, "mousedown", 1)
        x("windowfocus", "--sync", wid, "key", "ctrl+shift+Page_Down")
        x("sleep", 1, "mouseup", 1, "sleep", 1)
        screen().save("native-ui/target/search-moved.png")
        assert all_button()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-search-scope.png")
            raise
    with serve() as (_, api):
        later_sessions(api)
