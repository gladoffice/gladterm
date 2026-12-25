"""Reach menus, the paste review, Sessions and dialogs without the mouse."""

import os
import subprocess as sp
from time import sleep

from cli import APP, HOME, main
from editor import clipboard
from file_browser import choose
from flow import review, screen, wait, x
from workspace import send, title

from tests.test_daemon import visible


def exercise(api, wid):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    def text(sid):
        return visible(frame(sid))

    def sessions():
        return {s["id"] for s in api.call("list")["sessions"]}

    def answers(sid, n):
        """The terminal has the keyboard."""
        send(f"echo $(({n}*2))")
        wait(f"typing in {sid}", lambda: f"\n{n * 2}\n" in text(sid))

    def keys(*names):
        # Moving needs the menu on the screen.
        sleep(0.4)
        for name in names:
            x("key", name)
            sleep(0.15)

    title(wid, "Session 1")
    wait("shell", lambda: "bracketed" in frame(1)["modes"])

    # Tab belongs to the program.
    send('read -rsN1 a; read -rsN3 b; printf \'%q %q\\n\' "$a" "$b"')
    sleep(0.3)
    x("key", "Tab", "shift+Tab")
    wait("Tab and Shift+Tab", lambda: "$'\\t' $'\\E[Z'" in text(1))

    # Escape and the shortcut close the menu of +. Typing continues below.
    x("key", "ctrl+alt+shift+n")
    keys("Down", "Tab")
    screen().save("native-ui/target/keyboard-launcher.png")
    # Split left is named below the icons.
    center = (
        int(x("getwindowgeometry", "--shell", wid).split("WIDTH=")[1].split()[0]) // 2
    )
    name = screen().crop((center - 20, 148, center + 60, 165))
    assert len(name.getcolors(2000)) > 5, "the selected icon has no name"
    keys("Escape")
    answers(1, 101)
    x("key", "ctrl+alt+shift+n")
    keys("ctrl+alt+shift+n")
    answers(1, 102)
    x("key", "ctrl+alt+shift+n")
    keys("Return")
    title(wid, "Session 2")
    answers(2, 103)

    # Select Split left in the lower row and Terminal in the upper one.
    x("key", "ctrl+alt+shift+n")
    keys("Down", "Right", "Return", "Up", "Return")
    title(wid, "Session 3")
    wait("two panes", lambda: frame(2)["cols"] == frame(3)["cols"] < 60)
    answers(3, 104)
    # A shell with GladTerm's own support changes folders without a review.
    send("exec env -u GLADTERM_FOLDER_WIDGET bash --noprofile --norc")
    answers(3, 105)

    # New pane: the second tool is Files, for the left dock.
    width = frame(3)["cols"]
    x("key", "ctrl+alt+shift+p")
    keys("Right")
    screen().save("native-ui/target/keyboard-panes.png")
    keys("Return")
    wait("Files in the dock", lambda: frame(3)["cols"] < width)

    def in_files():
        sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
        x("key", "ctrl+l", "ctrl+a", "ctrl+c", "Escape")
        return clipboard() == str(HOME)

    wait("keyboard in Files", in_files)
    # A menu and a dialog return to the dock, not to the terminal.
    x("key", "ctrl+shift+j")
    keys("Down", "Escape")
    wait("Files after the Tools menu", in_files)
    x("mousemove", 106, 26, "click", 3)
    keys("Down", "Return")
    title(wid, "Rename tab")
    x("key", "Escape")
    wait("Files after a dialog", in_files)

    # The Menu key opens the context menu of the selected entry.
    row = sorted(p.name for p in HOME.iterdir() if p.is_dir()).index("aaa")
    choose(row, "name", folder=True)
    wait("name copied", lambda: clipboard() == "aaa")
    keys("Menu", *["Down"] * 5, "Return")
    wait("path copied", lambda: clipboard() == str(HOME / "aaa"))

    # The review of a paste starts on Cancel.
    choose(row, "cd", folder=True)
    wait("review", review)
    screen().save("native-ui/target/keyboard-review.png")
    keys("Return")
    wait("canceled", lambda: not review())
    assert "cd --" not in text(3)
    choose(row, "cd", folder=True)
    wait("second review", review)
    keys("Tab", "Return")
    wait("pasted", lambda: not review() and "cd --" in text(3))
    sleep(0.6)
    x("key", "Return")
    send("echo in=${PWD##*/}")
    wait("the shell moved", lambda: "\nin=aaa\n" in text(3))

    # Ending a session asks with Cancel first. Tab reaches the other button.
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    before = sessions()
    x("key", "Home", "Delete")
    title(wid, "End session")
    sleep(0.4)
    screen().save("native-ui/target/keyboard-dialog.png")
    keys("Return")
    title(wid, "Sessions")
    assert sessions() == before
    x("key", "Delete")
    title(wid, "End session")
    keys("Right", "Left", "Tab", "space")
    wait("ended", lambda: len(sessions()) == len(before) - 1)


def run(cli):
    try:
        exercise(cli.api, cli.wid)
    except Exception:
        screen().save("native-ui/target/failed-keyboard.png")
        raise


if __name__ == "__main__":
    (HOME / "aaa").mkdir()
    # Never start an agent that is installed on this computer.
    os.environ["PATH"] = f"{HOME}:{APP.parent}/target/x11/usr/bin:/usr/bin:/bin"
    main(run)
    print("Menus, paste review and dialogs work from the keyboard.")
