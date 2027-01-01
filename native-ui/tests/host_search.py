"""Look for a text in the files of an SSH host and go to a line there.

The fixture of host_files.py has the same paths on both computers.
"""

import os
import subprocess as sp
from time import sleep

import gi
import host_files
from accessibility import accessibility_bus
from crash import window
from flow import CLI, capture, title, wait, x
from host_files import (
    ENTRY,
    F5,
    HOST,
    ROW,
    document,
    helpers,
    press,
    row,
    show,
    shown,
    shows,
)
from screen_reader import everything, find, focused
from screen_reader import text as read

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

RESULT = Atspi.Role.LIST_ITEM
TOGGLE = Atspi.Role.TOGGLE_BUTTON
STOPPED = "Search stopped early. Matches can be missing."


def field():
    return find(ENTRY, "Search files")


def look_for(text):
    x("key", "ctrl+a")
    x("type", text)
    # Results of a shorter text leave with the next letter.
    wait("the whole text", lambda: read(field()) == text)


def result(name):
    return wait(name, lambda: find(RESULT, name))


def no_helper():
    wait("no helper", lambda: helpers() == 0)


def search(front, wid):
    press("Search files")
    wait("the field", lambda: focused(field()))
    look_for("the text")
    result("src/main.rs:1: the text of the host")
    assert "the text of this computer" not in everything()
    capture("host-search")
    no_helper()
    x("key", "Return")
    wait("the file", lambda: shown() == "the text of the host\n")
    assert focused(field())

    # A file that arrives in parts goes to the line when it is there.
    look_for("line 90000")
    result("long.txt:90000: line 90000")
    x("key", "Return")
    wait("a place far down", lambda: "\nline 90000\n" in shown())
    no_helper()
    sleep(0.5)
    capture("host-search-line")
    # The next one is in the same file.
    look_for("line 7777")
    result("long.txt:77770: line 77770")
    x("key", "Down", "Return")
    wait("another place", lambda: "\nline 77770\n" in shown())
    no_helper()

    look_for("line")
    shows("Showing the first 2000 matches. Refine your search.")
    look_for("nowhere at all")
    shows("No matches")
    look_for("THE TEXT")
    result("src/main.rs:1: the text of the host")
    press("Match case", TOGGLE)
    shows("No matches")
    press("Match case", TOGGLE)
    look_for("text [")
    shows("No matches")
    asked = front.files
    press("Regex", TOGGLE)
    shows("unclosed character class")
    assert front.files == asked
    look_for("text o. the h..t$")
    result("src/main.rs:1: the text of the host")
    press("Regex", TOGGLE)

    # Names of files and folders. A folder opens in the list.
    press("Search filenames only", TOGGLE)
    look_for("main")
    result("src/main.rs")
    look_for("the text")
    shows("No matches")
    look_for("src")
    result("src/")
    capture("host-search-names")
    x("key", "Return")
    row("main.rs")
    assert field() is None

    # The list is older than this folder.
    (HOST / "later").mkdir()
    (HOST / "later/inside").touch()
    press("Search files")
    wait("the field", lambda: focused(field()))
    # The search is as it was before the other list.
    assert read(field()) == "src"
    result("src/")
    look_for("later")
    result("later/")
    x("key", "Return")
    row("inside")

    # F5 also looks again.
    press("Search files")
    wait("the field", lambda: focused(field()))
    press("Search filenames only", TOGGLE)
    look_for("only for a while")
    shows("No matches")
    new = HOST / "new.txt"
    new.write_text("only for a while\n")
    x("key", F5)
    result("new.txt:1: only for a while")
    new.unlink()
    x("key", F5)
    shows("No matches")

    # This one can list files but not search.
    front.mode = "browse"
    look_for("anything")
    shows("GladTerm on workstation is too old to show files.")
    front.mode = None

    # A new query ends the old one, and Escape or hiding the view ends it too.
    front.mode = "search"
    look_for("one")
    wait("a waiting search", lambda: helpers() == 1)
    asked = front.files
    look_for("two")
    wait("the next search", lambda: front.files > asked)
    wait("only one search", lambda: helpers() == 1)
    x("key", "Escape")
    no_helper()
    shows(STOPPED)
    assert focused(field())
    look_for("one")
    wait("a waiting search", lambda: helpers() == 1)
    # Browsing goes on.
    x("key", "ctrl+shift+b")
    wait("hidden", lambda: field() is None)
    no_helper()
    front.mode = None
    # Coming back looks again in the files as they are now.
    new.write_text("one more\n")
    show(wid)
    result("new.txt:1: one more")
    new.unlink()
    press("Search files")
    wait("the field", lambda: focused(field()))
    x("key", "Return")
    x("key", "Escape")
    row("only-here")
    assert field() is None
    # Escape can also have ended a search that had just begun.
    no_helper()
    x("key", "Escape")
    wait("no text", lambda: document() is None)

    # Another folder has other files at the same paths.
    press("Search files")
    wait("the field", lambda: focused(field()))
    look_for("the text")
    result("src/main.rs:1: the text of the host")
    press("Parent folder")
    wait("the folder above", lambda: find(ROW, "app"))
    assert field() is None
    show(wid)
    row("only-here")


def exercise(front, accept, _):
    with window(1, cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        # Room for all rows. Those out of view have no place in AT-SPI.
        x("windowsize", wid, 940, 1060)
        opened = sp.Popen(
            [CLI[0], "host", "open", "workstation", "--attach", "1", "--focus"]
        )
        with accept():
            assert opened.wait(30) == 0
            title(wid, "Session 1 · workstation")
            show(wid)
            row("only-here")
            search(front, wid)
            sleep(0.2)
    assert (HOST / "src/main.rs").read_text() == "the text of the host\n"
    print("Search on an SSH host: results, lines, limits, stop and hide OK")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        host_files.main(exercise)
    finally:
        Atspi.exit()
        bus.down()
