"""Reach the buttons of the window and its panes with the keyboard. AT-SPI names the focused one."""

import os
import subprocess as sp
from time import sleep

import classic
from accessibility import accessibility_bus, descendants
from cli import APP, HOME, main
from editor import clipboard
from flow import notifications_window, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible

import gi  # isort: skip

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

STOPS = Atspi.Role.BUTTON, Atspi.Role.TOGGLE_BUTTON, Atspi.Role.PAGE_TAB
SHORTCUT = "ctrl+alt+j"
WHO = {
    f"GIT_{role}_{key}": value
    for role in ("AUTHOR", "COMMITTER")
    for key, value in (("NAME", "Demo"), ("EMAIL", "demo@example.org"))
}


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


def hold(key):
    x("keydown", key, "sleep", 1.5, "keyup", key)


def button(name, roles=STOPS):
    """Whether a button with this name is in the window."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        nodes = descendants(Atspi.get_desktop(0))
        return any(n.get_name() == name and n.get_role() in roles for n in nodes)
    except GLib.Error as error:
        if error.domain != "atspi_error":
            raise
        return False


def to_pane():
    """Go to the top and on to the pane that has the keyboard."""
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", SHORTCUT)
    wait("a button of the pane", lambda: focused() not in (None, "GladTerm settings"))


def in_files():
    """Whether the keys go to Files, whose Ctrl+L selects the address."""
    sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
    x("key", "ctrl+l", "ctrl+a", "ctrl+c", "Escape")
    return clipboard().startswith("/")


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
    wait("Bash", lambda: "$" in text(1))
    answers(1, 101)

    top_bar(wid, answers, sessions, text)
    files(answers)
    git(answers, text)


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

    # A held Escape leaves once. Its repeats do not reach the program.
    send("cat -v")
    hold("Escape")
    wait("Escape repeats in the terminal", lambda: text(1).count("^[") > 2)
    x("key", "Return")
    send("before")
    wait("cat printed it", lambda: text(1).count("\nbefore") == 2)
    escapes = text(1).count("^[")
    x("key", SHORTCUT)
    on("GladTerm settings")
    hold("Escape")
    wait("no button has the keyboard", lambda: focused() is None)
    send("after")
    wait("typing in cat", lambda: text(1).count("after") == 2)
    assert text(1).count("^[") == escapes, "a held Escape reached the terminal"
    # The same goes for one that leaves the list.
    x("key", "ctrl+shift+m")
    notifications_window(wid)
    hold("Escape")
    title(wid, "Session 1")
    send("last")
    wait("typing after Notifications", lambda: text(1).count("last") == 2)
    assert text(1).count("^[") == escapes, "Escape from Notifications was repeated"
    x("key", "ctrl+c")
    answers(1, 111)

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
    hold("Return")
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


def files(answers):
    # This terminal has no buttons of its own, so the top is next.
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "Right")
    wait("next stop", lambda: focused() not in (None, "GladTerm settings"))
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "Escape")
    answers(2, 108)

    x("key", "ctrl+shift+b")
    wait("keyboard in Files", in_files)
    to_pane()
    x("key", SHORTCUT)
    on("GladTerm settings")
    x("key", "Escape")
    wait("Files after Escape", in_files)

    # The view menu takes the arrow keys and returns to Files.
    to_pane()
    walk("Change the view")
    x("key", "Return")
    wait("menu", lambda: focused() is None)
    sleep(0.4)
    x("key", "Escape")
    wait("Files after its menu", in_files)

    # So does the menu of folders, which leaves the keyboard in the path.
    to_pane()
    walk("Fixed folder. Choose the project for Files and Git    Ctrl+L")
    x("key", "Return")
    wait("the path has the keyboard", lambda: focused() is None)
    sleep(0.4)
    x("key", "Down", "Escape")
    wait("Files after the menu of folders", in_files)

    # A button that stays keeps the ring.
    to_pane()
    walk("Refresh")
    x("key", "space")
    sleep(0.5)
    on("Refresh")

    # Close the pane that had the keyboard.
    walk("Close view")
    x("key", "Return")
    wait("Files closed", lambda: not button("Change the view"))
    answers(2, 109)


def git(answers, text):
    # Git does not follow the terminals of a private socket.
    x("key", "ctrl+shift+g", "ctrl+l")
    x("type", str(HOME))
    x("key", "Return", "ctrl+shift+g")
    wait("Git", lambda: button("Source Control"))
    # The keys select a commit only once the history is there.
    wait("history", lambda: button("One", (Atspi.Role.LIST_ITEM,)))
    # A button that changes its name keeps the ring.
    x("key", "Down", "Return")
    wait("patch", lambda: button("Side-by-side diff"))
    to_pane()
    walk("Side-by-side diff")
    x("key", "Return")
    on("Unified diff")
    x("key", "Return")
    on("Side-by-side diff")
    x("key", "Escape")
    wait("no button has the keyboard", lambda: focused() is None)
    x("key", "alt+Left")
    wait("list of commits", lambda: not button("Side-by-side diff"))
    to_pane()
    walk("Source Control")
    x("key", "Return")
    wait("Source Control", lambda: button("Branches"))
    walk("Branches")
    # This button gives way to Back. The ring moves to another one, which a
    # second press that comes at once does not press.
    x("key", "Return", "sleep", 0.15, "key", "Return")
    wait("branches", lambda: button("Back"))
    sleep(0.6)
    assert focused(), "the second press took the keyboard from the bar"
    x("type", "lost")
    walk("Back")
    x("key", "Return")
    wait("Source Control again", lambda: button("Branches"))
    wait("a ring", focused)
    walk("Close view")
    x("key", "Return")
    wait("Git closed", lambda: not button("Source Control"))
    answers(2, 110)
    assert "lost" not in text(2)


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
    (HOME / "file.txt").write_text("text\n")
    for command in (
        ["init", "-qb", "main"],
        ["add", "file.txt"],
        ["commit", "-qm", "One"],
    ):
        sp.run(["git", "-C", HOME, *command], check=True, env=os.environ | WHO)
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(run)
    finally:
        Atspi.exit()
        bus.down()
    print("The keyboard reaches the buttons and returns to its terminal.")
