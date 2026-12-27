"""Change the startup policy and reset a real window without ending PTYs."""

import json
import os
from pathlib import Path

import classic
from crash import serve, window
from editor import keys
from flow import (
    CLI,
    click,
    count,
    keep_sessions,
    return_to_main,
    settings_window,
    title,
    wait,
    x,
)
from sessions import close_window
from workspace import palette, send

from tests.test_daemon import visible


def settings(wid):
    keys("ctrl+comma")
    settings_window(wid, "GladTerm · Settings")
    keys("ctrl+3")


def exercise(api):
    state = Path.home() / ".local/state/gladterm/last-window.json"

    def all_sessions():
        return api.call("list")["sessions"]

    def attached():
        return {s["id"] for s in all_sessions() if s["controlled"]}

    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def close(wid):
        close_window(wid)
        wait("all panes detached", lambda: not attached())

    with window() as wid:
        title(wid, "Session 1")
        wait("default single terminal", lambda: frame(1)["cols"] == 112)
        palette(wid, "pane.split_right", "Session 2")
        keys("ctrl+shift+t")
        title(wid, "Session 3")
        click(413, 26)
        wait("Files opens on the left", lambda: frame(3)["cols"] < 100)
        click(89, 68)
        title(wid, "Sessions")
        click(602, 407)
        title(wid, "Session 3")
        wait("dock narrows terminal", lambda: frame(3)["cols"] < 80)
        send("n=14")
        settings(wid)
        keys(*(["Tab"] * 13), "Return")  # Reset layout
        keys("Escape")
        assert attached() == {1, 2, 3}
        keys("ctrl+3", *(["Tab"] * 13), "Return")
        keys("Tab", "Return")
        wait(
            "reset keeps the active terminal",
            lambda: attached() == {3} and frame(3)["cols"] == 112,
        )
        assert len(all_sessions()) == 3
        keys("Escape")
        return_to_main(wid)
        send("echo $((n*3))")
        wait("same shell after reset", lambda: "\n42\n" in visible(frame(3)))
        keys("ctrl+shift+t")
        title(wid, "Session 4")
        with window(cli=[*CLI, "open"]) as other:
            title(other, "Session 5")
            close_window(wid)
            wait("main window saved", lambda: attached() == {5} and state.exists())
            saved = state.read_bytes()
            close(other)
            assert state.read_bytes() == saved

    with window() as wid:
        title(wid, "Session 4")
        assert attached() == {3, 4}
        settings(wid)
        # Restore previous layout, then Show Sessions and Files by default.
        keys(*(["Tab"] * 8), "space", *(["Tab"] * 4), "space")
        keys("ctrl+s")
        return_to_main(wid)
        x("windowsize", wid, 1140, 800)
        wait("larger window", lambda: frame(4)["cols"] > 120)
        close(wid)
        assert set(json.loads(state.read_bytes())) == {"window"}

    with window() as wid:
        title(wid, "Session 6")
        assert "1140x800" in x("getwindowgeometry", wid)
        wait(
            "optional sidebar",
            lambda: (
                frame(6)["cols"] < 115 and count(classic.PANEL, (0, 53, 375, 85)) > 1000
            ),
        )
        x("windowsize", wid, 940, 866)
        wait("resized", lambda: frame(6)["cols"] < 90)
        settings(wid)
        keys(*(["Tab"] * 11), "space")  # Remember window size and position
        keys("ctrl+s")
        return_to_main(wid)
        close(wid)
        assert not state.exists()

    with window() as wid:
        title(wid, "Session 7")
        settings(wid)
        keys(*(["Tab"] * 8), "space")
        keys("ctrl+s")
        return_to_main(wid)
        x("windowsize", wid, 1130, 801)
        wait("resized with sidebar", lambda: frame(7)["cols"] > 80)
        close(wid)
        assert "window" not in json.loads(state.read_bytes())

    with window() as wid:
        title(wid, "Session 7")
        assert "940x866" in x("getwindowgeometry", wid)
        assert attached() == {7}
        previous = state.read_bytes()
        with window(cli=[*CLI, "open"]) as other:
            title(other, "Session 8")
            close_window(other)
            wait("only the main window remains", lambda: attached() == {7})
            assert state.read_bytes() == previous
        close(wid)

    # Nobody sees an error on standard error after a start from a menu.
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text("{")
    with window() as wid:
        wait("a window despite broken settings", lambda: attached() == {7})
        before = frame(7)["cols"]
        assert config.read_text() == "{"
        config.write_text('{"close_window": "keep", "font_size": 22}')
        wait("the corrected settings", lambda: frame(7)["cols"] < before)
        close(wid)
    config.write_text('{"close_window": "keep", "font_size": 0}')
    with window() as wid:
        wait("a window despite an impossible size", lambda: attached() == {7})
        close(wid)
    config.write_text('{"close_window": "keep", "font_size": 22, "future": 1}')
    with window() as wid:
        wait("a window with newer settings", lambda: attached() == {7})
        close(wid)

    print(
        "Layout reset, temporary window isolation and all four startup policies passed."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    os.environ["SHELL"] = "/bin/bash"
    os.chdir(Path.home())
    with serve() as (_, api):
        exercise(api)
