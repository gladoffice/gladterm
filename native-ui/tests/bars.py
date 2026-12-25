"""Reach the buttons of the window with the keyboard. AT-SPI names the focused one."""

import os
from time import sleep

import classic
from accessibility import accessibility_bus, descendants
from cli import APP, HOME, main
from flow import screen, wait, x
from workspace import send, title

from tests.test_daemon import visible

import gi  # isort: skip

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

STOPS = Atspi.Role.BUTTON, Atspi.Role.TOGGLE_BUTTON, Atspi.Role.PAGE_TAB
SHORTCUT = "ctrl+alt+j"


def focused():
    """The name of the button or tab with the keyboard, or None."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        for node in descendants(Atspi.get_desktop(0)):
            states = node.get_state_set()
            if states.contains(Atspi.StateType.FOCUSED) and node.get_role() in STOPS:
                return node.get_name()
    except GLib.Error as error:
        # A button can vanish while the tree is read.
        if error.domain != "atspi_error":
            raise
    return None


def on(name):
    wait(f"ring on {name}", lambda: focused() == name)


def walk(name, key="Tab", limit=60):
    """Move with this key until the button has the keyboard."""
    seen = []
    for _ in range(limit):
        now = wait("a button with the keyboard", focused)
        if now == name:
            return
        seen.append(now)
        x("key", key)
        # Two neighbors can have the same name, such as Close tab.
        sleep(0.25)
    raise AssertionError(f"{name} is not among {seen}")


def ring_on_logo():
    # The ring lies inside the left edge of the button.
    return screen().getpixel((11, 26)) == classic.TEXT


def exercise(api, wid):
    def text(sid):
        return visible(api.call("poll", id=sid, after=0, wait=0))

    def sessions():
        return {s["id"] for s in api.call("list")["sessions"]}

    def answers(sid, n):
        """The terminal has the keyboard."""
        wait("no button has the keyboard", lambda: focused() is None)
        send(f"echo $(({n}*2))")
        wait(f"typing in {sid}", lambda: f"\n{n * 2}\n" in text(sid))

    title(wid, "Session 1")
    wait("Bash", lambda: "$ " in text(1))
    answers(1, 101)

    top_bar(wid, answers, sessions, text)


def top_bar(wid, answers, sessions, text):
    # The logo is first and has the ring. Nothing typed there reaches the shell.
    assert not ring_on_logo()
    x("key", SHORTCUT)
    on("GladTerm settings")
    wait("visible ring", ring_on_logo)
    x("type", "leaked")
    x("key", "Right")
    wait("the ring moved", lambda: not ring_on_logo())
    x("key", "Left")
    wait("the ring returned", ring_on_logo)
    x("key", "Tab")
    wait("next stop", lambda: focused() not in (None, "GladTerm settings"))
    x("key", "shift+Tab")
    on("GladTerm settings")
    x("key", "Escape")
    wait("no ring", lambda: not ring_on_logo())
    answers(1, 102)
    assert "leaked" not in text(1)

    # Press the logo. Settings returns the keyboard to the terminal.
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "Return")
    title(wid, "Settings")
    x("key", "Escape")
    title(wid, "Session 1")
    answers(1, 103)

    # A held Enter presses once.
    x("key", SHORTCUT)
    walk("New tab")
    x("keydown", "Return", "sleep", 1.5, "keyup", "Return")
    title(wid, "Session 2")
    answers(2, 104)
    assert len(sessions()) == 2

    # Choose the first tab in the bar.
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "Right", "Return")
    title(wid, "Session 1")
    answers(1, 105)

    # A menu that opens from the bar gives the keyboard back to the terminal.
    x("key", SHORTCUT)
    walk("Tools")
    x("key", "Return")
    wait("the menu has the keyboard", lambda: focused() != "Tools")
    sleep(0.4)
    x("key", "Escape")
    answers(1, 106)

    # Shortcuts of the window work from there.
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "ctrl+Tab")
    title(wid, "Session 2")
    answers(2, 107)


def run(cli):
    try:
        exercise(cli.api, cli.wid)
    except Exception:
        screen().save("native-ui/target/failed-bars.png")
        raise


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    # Never start an agent that is installed on this computer.
    os.environ["PATH"] = f"{HOME}:{APP.parent}/target/x11/usr/bin:/usr/bin:/bin"
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(run)
    finally:
        Atspi.exit()
        bus.down()
    print("The keyboard reaches the buttons and returns to its terminal.")
