"""Work with a nested Files, Editor and Sessions dock across tabs and launches."""

import os
from contextlib import chdir
from pathlib import Path

import classic
from builtin_views import file_row, src_folder, text_at
from crash import serve, window
from editor import check_draft, check_kept_draft, keys
from flow import (
    capture,
    click,
    count,
    dividers,
    drag,
    keep_sessions,
    move_divider,
    terminal_active,
    wait,
    x,
)
from sessions import close_window
from workspace import send, title

from tests.test_daemon import visible


def editor_beside_files(left):
    # Check the highlighted first line below the icon. A button of Files alone can
    # light up this part of the header before the divider moves.
    return (
        src_folder()
        and text_at((left + 7, 59, left + 35, 78))
        and count(classic.CURRENT_LINE, (left + 44, 145, left + 126, 166)) > 800
    )


def exercise(api):
    source = Path("src/main.rs")
    source.parent.mkdir()
    source.write_text('fn main() { println!("Ready"); }\n')
    readme = Path("README.md")
    readme.write_text("# Project\n")
    api.call(
        "spawn",
        argv=["/bin/bash", "--noprofile", "--norc", "-i"],
        cwd=str(Path.cwd()),
        cols=100,
        rows=40,
    )
    with window(1) as wid:
        title(wid, "Session 1")
        wait("first shell ready", terminal_active)
        send("n=14")
        click(260, 26)
        wait("Files selected in the left dock", src_folder)
        # The width must come back at the end, not the default.
        move_divider(220, 250)
        wait("wider dock", lambda: dividers() == [250])
        click(58, file_row(1))
        keys("Return")
        wait("Editor beside Files", lambda: dividers() == [250, 716])
        check_draft(readme.read_text())
        x("type", "edited")
        move_divider(716, 560)
        wait("narrower dock", lambda: dividers() == [195, 560])
        move_divider(195, 280)
        wait("wider Files", lambda: editor_beside_files(283))
        keys("ctrl+s")
        wait("Editor saved", lambda: readme.read_text() == "edited")
        drag(89, 68, 123, 784)  # Sessions below Files, alongside Editor.
        title(wid, "Sessions")
        # The window title can change before the new split has hit targets.
        wait(
            "Sessions controls below Files",
            lambda: count(classic.CONTROL, (0, 478, 208, 650)) > 2400,
        )
        x("mousemove", 280, 340)
        wait(
            "vertical divider highlighted",
            lambda: count(classic.ACCENT, (276, 300, 284, 380)) > 240,
        )
        x("mousedown", 1, "mousemove", 213, 322)
        try:
            wait("Editor widening during drag", lambda: editor_beside_files(216))
        finally:
            x("mouseup", 1, "mousemove", 1200, 980)
        wait("Editor widened", lambda: editor_beside_files(216))
        click(763, 432)
        keys("ctrl+shift+t")
        title(wid, "Session 2")
        wait(
            "fixed Files and Editor on second tab",
            lambda: editor_beside_files(216),
        )
        capture("nested-dock")

        x("windowsize", wid, 555, 400)
        wait(
            "session rows in the short dock",
            lambda: count(classic.SELECTED, (8, 306, 156, 396)) > 1300,
        )
        capture("short-sessions")
        click(146, 288)
        wait(
            "session controls expanded in place of rows",
            lambda: count(classic.CONTROL, (8, 306, 156, 396)) > 1500,
        )
        capture("short-session-controls")
        # Enter must not switch to a hidden row. Escape returns to the list.
        keys("Return", "Escape")
        title(wid, "Sessions")
        wait(
            "session rows return",
            lambda: count(classic.SELECTED, (8, 306, 156, 396)) > 1300,
        )
        # Escape must leave keyboard focus inside Sessions.
        keys("ctrl+f")
        x("type", "missing")
        wait(
            "search filters out both sessions",
            lambda: count(classic.SELECTED, (8, 306, 156, 396)) == 0,
        )
        keys("ctrl+a", "BackSpace", "Escape")
        wait(
            "clearing search shows the same sessions",
            lambda: count(classic.SELECTED, (8, 306, 156, 396)) > 1300,
        )
        click(57, 330)
        title(wid, "Session 1")
        send("echo $((n*9))")
        wait(
            "original shell selected from the short dock",
            lambda: "\n126\n" in visible(api.call("poll", id=1, after=0, wait=0)),
        )

        x("windowsize", wid, 1260, 850)
        wait(
            "dock expanded again",
            lambda: count(classic.CONTROL, (0, 478, 208, 650)) > 2400,
        )
        close_window(wid)
        wait(
            "both shells detached",
            lambda: not any(row["controlled"] for row in api.call("list")["sessions"]),
        )

    with window() as wid:
        title(wid, "Session 1")
        wait(
            "restored nested dock and divider",
            lambda: (
                editor_beside_files(216)
                and count(classic.CONTROL, (0, 478, 208, 650)) > 2400
            ),
        )
        click(335, 155)
        check_draft("edited")
        drag(21, 471, 95, 254)
        wait(
            "Sessions stacked over Files",
            lambda: not src_folder() and text_at((44, 59, 66, 78)),
        )
        click(28, 68)
        wait("Files comes back to the front", src_folder)
        click(38, file_row(0))
        wait("file inside src", lambda: text_at((64, 212, 105, 229)))
        click(76, file_row(1))
        keys("Return")
        check_draft(source.read_text())
        click(544, 68)  # Close Editor.
        wait(
            "Files has the width from before Editor and the restart",
            lambda: (
                dividers() == [250]
                and count(classic.SELECTED, (172, 191, 228, 207)) > 400
            ),
        )
        # An Editor from the right dock, dropped at the right edge of Files.
        click(76, file_row(1))
        keys("Return")
        wait("Editor as wide as the last one", lambda: dividers() == [250, 600])
        x("mousemove", 319, 68, "click", 3, "key", "Home", "Return")
        wait("Editor in the right dock", lambda: dividers() == [250, 794])
        drag(815, 68, 240, 390)
        wait("Editor beside Files", lambda: dividers() == [277, 560])
        check_kept_draft(source.read_text())
        click(544, 68)  # Close Editor.
        wait("Files has its width again", lambda: dividers() == [250])
        assert len(api.call("list")["sessions"]) == 2


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    project = Path.home() / "project"
    project.mkdir()
    with serve() as (_, api), chdir(project):
        exercise(api)
