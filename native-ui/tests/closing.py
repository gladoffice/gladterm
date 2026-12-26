"""Close real panes, tabs and windows through their independent session policies."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import keys
from flow import CLI, click, count, return_to_main, screen, title, wait, x
from sessions import close_window
from workspace import palette, send

from tests.test_daemon import visible


def warning_visible():
    pixels = screen().crop((210, 235, 730, 575)).getcolors(180000)
    return sum(n for n, (r, g, b) in pixels if r > 215 and r - b > 65 and g > 155) > 20


def review_ready():
    # Choices replace the foreground check. Input before that is lost.
    return count(classic.ACCENT, (390, 300, 750, 800)) > 2000


def click_end():
    # The button moves with the length of the list of busy sessions.
    def red_button():
        pixels = screen().load()
        for y in range(430, 730, 3):
            for left in range(220, 705, 4):
                if pixels[left, y] == pixels[left + 15, y] == (67, 39, 51):
                    return left + 10, y + 10

    click(*wait("red End button", red_button))


def grouped(api):
    def sessions():
        return {s["id"] for s in api.call("list")["sessions"]}

    def busy(sid):
        send("sleep 120")
        wait(
            "foreground job",
            lambda: api.call("foreground", id=sid)["target"]["program"] == "sleep",
        )

    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        palette(wid, "pane.split_right", "Session 2")
        busy(2)
        keys("ctrl+shift+w")
        title(wid, "Close pane")
        wait("pane warning", warning_visible)
        click_end()
        title(wid, "Session 1")
        assert sessions() == {1}

        for sid in (3, 4, 5):
            keys("ctrl+shift+t")
            title(wid, f"Session {sid}")
            if sid != 4:
                busy(sid)
        wait(
            "idle middle tab",
            lambda: api.call("foreground", id=4, check_idle=True)["idle_shell"],
        )
        x("mousemove", 112, 28, "click", 3, "mousemove", 1200, 980)
        keys("End", "Return")  # Close tabs to the right.
        title(wid, "Close tabs")
        wait("group warning", warning_visible)
        click_end()
        title(wid, "Session 1")
        assert sessions() == {1}

        keys("ctrl+shift+t")
        title(wid, "Session 6")
        busy(6)
        close_window(wid)
        title(wid, "Close window")
        wait("window warning", warning_visible)
        click_end()
        wait("idle and busy sessions ended together", lambda: not sessions())


def hidden_exit(api, automatic):
    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        # Let the hidden tab's last one-second poll expire before the shell exits.
        send("sleep 2; echo $((6*7)); exit")
        keys("ctrl+shift+t")
        title(wid, "Session 2")
        wait("hidden shell exited", lambda: api.call("list")["sessions"][0]["exit"])
        close_window(wid)
        if not automatic:
            title(wid, "Close window")
            click_end()
        wait(
            "live tab ended",
            lambda: all(s["id"] != 2 for s in api.call("list")["sessions"]),
        )
        assert "\n42\n" in visible(api.call("poll", id=1, after=0, wait=0))


def exercise(api):
    config = Path.home() / ".config/gladterm/settings.json"

    def saved():
        return json.loads(config.read_text())

    def sessions():
        return {s["id"]: s["controlled"] for s in api.call("list")["sessions"]}

    def idle(sid):
        return api.call("foreground", id=sid, check_idle=True)["idle_shell"]

    def output(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    shell(api)
    with window(1) as wid:
        title(wid, "Session 1")
        send("n=14")
        palette(wid, "pane.split_right", "Session 2")
        keys("ctrl+shift+w")
        title(wid, "Close pane")
        keys("Escape")
        title(wid, "Session 2")
        keys("ctrl+shift+w")
        title(wid, "Close pane")
        keys("Return")
        title(wid, "Session 1")
        wait("split released", lambda: sessions() == {1: True, 2: False})
        keys("ctrl+shift+t")
        title(wid, "Session 3")
        send("sleep 60 & echo $((7*9))")
        wait("background job", lambda: "\n63\n" in output(3))
        assert not idle(3)
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        wait("job warning in the first prompt", warning_visible)
        keys("Tab", "Tab", "space", "Escape")
        title(wid, "Session 3")
        assert saved().get("close_tab", "ask") == "ask"
        assert sessions()[3]
        keys("ctrl+shift+w")
        title(wid, "Close tab")
        keys("Tab", "Tab", "space", "Tab", "Tab", "Return")
        title(wid, "Session 1")
        assert saved()["close_tab"] == "end"
        assert sessions() == {1: True, 2: False}
        keys("ctrl+shift+t")
        title(wid, "Session 4")
        wait("idle shell", lambda: idle(4))
        keys("ctrl+shift+w")
        title(wid, "Session 1")
        assert sessions() == {1: True, 2: False}
        close_window(wid)
        title(wid, "Close window")
        wait("close choices", review_ready)
        keys("Tab", "Tab", "space", "shift+Tab", "shift+Tab", "Return")
        wait("window released", lambda: sessions() == {1: False, 2: False})
        assert saved()["close_window"] == "keep"
    with window() as wid:
        title(wid, "Session 1")
        send("echo $((n*3))")
        wait("same shell", lambda: "\n42\n" in output(1))
        close_window(wid)
        wait("remembered keep", lambda: not sessions()[1])

    # A detached session and a session controlled elsewhere must survive.
    config.write_text('{"close_window":"end"}')
    with window(1) as owner:
        title(owner, "Session 1")
        with window(cli=[*CLI, "attach", "--watch", "1"]) as observer:
            title(observer, "Watching 1")
            keys("ctrl+shift+t")
            title(observer, "Session 5")
            send("sleep 60")
            wait(
                "foreground job",
                lambda: api.call("foreground", id=5)["target"]["program"] == "sleep",
            )
            close_window(observer)
            title(observer, "End session")
            keys("Return")
            title(observer, "Session 5")
            assert sessions()[5]
            close_window(observer)
            title(observer, "End session")
            keys("Tab", "Return")
            wait(
                "only controlled live session ended",
                lambda: sessions() == {1: True, 2: False},
            )
        x("windowfocus", owner)
        send("echo $((n*5))")
        wait("other window keeps control", lambda: "\n70\n" in output(1))

    with window(2) as wid:
        title(wid, "Session 2")
        keys("ctrl+comma")
        title(wid, "Settings")
        keys("ctrl+3", *(["Tab"] * 14))  # When closing a tab or pane
        keys("Return", "Home", "Down", "Return")
        keys("Tab", "Return", "End", "Return")  # When closing a window
        keys("Tab", "space")  # Confirm before automatically ending sessions
        keys("ctrl+s")
        return_to_main(wid)
        assert saved()["close_tab"] == "keep"
        assert saved()["close_window"] == "end"
        assert not saved()["confirm_running"]
        send("sleep 60")
        wait(
            "running command",
            lambda: api.call("foreground", id=2)["target"]["program"] == "sleep",
        )
        close_window(wid)
        wait("explicit opt-out", lambda: 2 not in sessions())


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    os.environ["SHELL"] = "/bin/bash"
    os.chdir(Path.home())
    with serve() as (_, api):
        grouped(api)
    with serve() as (_, api):
        hidden_exit(api, automatic=False)
    with serve() as (_, api):
        exercise(api)
    # exercise saved automatic window closing without confirmation.
    with serve() as (_, api):
        hidden_exit(api, automatic=True)
    print("Pane and window policy, job protection, cancellation and ownership passed.")
