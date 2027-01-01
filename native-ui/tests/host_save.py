"""Edit files of an SSH host and save them, over a real SSH server that only forwards.

The connection ends at every moment of a save, and another program changes the
file. The text in the window and the file on the host must survive all of it.
"""

import contextlib
import json
import os
import re
import signal
import socket
import subprocess as sp
import sys
from threading import Event
from time import sleep

from accessibility import accessibility_bus
from crash import window
from editor import clipboard
from flow import CLI, ROOT, capture, title, wait, x
from host_files import (
    BUTTON,
    ENTRY,
    F5,
    GBK,
    HOME,
    HOST,
    ROW,
    SHOP,
    Atspi,
    Front,
    app,
    cli,
    connected,
    git,
    helpers,
    in_text,
    press,
    row,
    show,
    shown,
    shows,
)
from logout import SESSION, UNSAVED, held
from screen_reader import everything, find, focused
from sessions import close_window

ENDED = "The connection ended while saving."
CHANGED = "The file changed on workstation."
FIRST = "Save or discard your edits first."
QUESTION = "Save changes to "
MOVED = "The text has changed since the search. This may be another line."
RESULT = Atspi.Role.LIST_ITEM
TOGGLE = Atspi.Role.TOGGLE_BUTTON


class Saving(Front):
    """Counts what is sent to save a file, and can end the connection meanwhile."""

    def __init__(self, path):
        self.writes, self.target, self.mute = 0, None, None
        self.held = Event()
        super().__init__(path)

    def ask(self, client, service):
        with contextlib.suppress(OSError):
            stream, left, parts = client.makefile("rb"), 0, 0
            for line in stream:
                request = {}
                with contextlib.suppress(ValueError):
                    request = json.loads(line)
                match request.get("op"):
                    case "write":
                        self.writes += 1
                        left, parts = request["size"], 0
                    case "put":
                        line += stream.read(request["bytes"])
                        left -= request["bytes"]
                        parts += 1
                        if not self.put(client, service, line, parts, left == 0):
                            break
                        continue
                    case "read":
                        self.hold("read", client)
                    case "git_change":
                        self.hold("git", client)
                service.sendall(line)
            service.shutdown(socket.SHUT_RDWR)
            client.shutdown(socket.SHUT_RDWR)

    def hold(self, mode, client):
        while self.mode == mode and not self.left(client):
            self.held.set()
            sleep(0.02)

    def put(self, client, service, message, parts, last):
        """Whether the connection goes on."""
        if (self.mode, parts) in (("before", 1), ("during", 2)):
            return False
        if last and self.mode == "lost":
            return False
        if last and self.mode == "stuck":
            # The helper still waits for it, but the window is gone.
            client.shutdown(socket.SHUT_RDWR)
            while self.mode == "stuck":
                sleep(0.02)
            return False
        if last and self.mode == "stored":
            self.mute, before = service, self.target.read_bytes()
            service.sendall(message)
            wait("the save", lambda: self.target.read_bytes() != before)
            return False
        if last:
            self.hold("hold", client)
            if self.left(client):
                return False
        service.sendall(message)
        return True

    def copy(self, service, client):
        with contextlib.suppress(OSError):
            while data := service.recv(65536):
                if self.mode == "old":
                    data = data.replace(b',"saves":true', b"")
                    data = re.sub(rb'^({"size":\d+),"id":\[\d+,\d+\]', rb"\1", data)
                if self.mute is not service:
                    client.sendall(data)
            client.shutdown(socket.SHUT_RDWR)


def choose(name, content):
    row(name).do_action(0)
    wait(f"text of {name}", lambda: shown().startswith(content[:100]))
    wait("no helper", lambda: helpers() == 0)


def edited():
    return find(BUTTON, "Discard") is not None


def write(typed):
    """Type this at the start of the text."""
    if not in_text():
        x("key", "Tab")
        wait("the text has the keyboard", in_text)
    x("key", "ctrl+Home")
    x("type", typed)
    wait("the typed text", lambda: shown().startswith(typed))
    wait("unsaved", lambda: edited() or CHANGED in everything())


def edit(name, content, typed):
    choose(name, content)
    write(typed)


def save(path, expected):
    x("key", "ctrl+s")
    wait("saved", lambda: path.read_bytes() == expected)
    wait("clean", lambda: not edited() and "Saving…" not in everything())
    wait("no helper", lambda: helpers() == 0)


def answer(name):
    """Answer the question about unsaved text."""
    shows(QUESTION)
    press(name)
    wait("no question", lambda: QUESTION not in everything())


def discard(button="Discard"):
    press(button)
    shows("Changes you haven’t saved will be discarded.")
    # Cancel has the keyboard first.
    x("key", "Tab", "Return")
    wait("answered", lambda: "Changes you haven’t saved" not in everything())


def nothing_left():
    """No save leaves a file of its own on the host."""
    assert not [p for p in HOST.iterdir() if p.name.startswith(".gladterm")]


def plain_saves(front, wid):
    """Line endings, encodings and permissions stay."""
    path = HOST / "crlf.txt"
    edit("crlf.txt", "one\r\ntwo\r\n", "first")
    capture("host-save-edited")
    x("key", "Return")
    save(path, b"first\r\none\r\ntwo\r\n")
    assert path.stat().st_mode & 0o777 == 0o640
    # The next save expects what this one has written. Undo goes back over both.
    x("type", "more")
    save(path, b"first\r\nmoreone\r\ntwo\r\n")
    x("key", "ctrl+z")
    wait("undone", lambda: shown().startswith("first\r\none"))
    save(path, b"first\r\none\r\ntwo\r\n")
    # Tab belongs to the text, and F5 leaves it and its undo steps alone.
    x("key", "ctrl+Home", F5)
    wait("read again", lambda: helpers() == 0)
    # Once for Return and once for the word.
    x("key", "ctrl+z", "ctrl+z")
    wait("undone after F5", lambda: shown() == "one\r\ntwo\r\n")
    save(path, b"one\r\ntwo\r\n")
    for name, text, start, encoding in (
        ("bom.txt", "one\n", b"\xef\xbb\xbf", "utf-8"),
        ("utf16.txt", "one\n漢\n", b"\xff\xfe", "utf-16-le"),
        ("gbk.txt", GBK.decode("gbk"), b"", "gbk"),
        ("empty.txt", "", b"", "utf-8"),
    ):
        edit(name, text, "new ")
        save(HOST / name, start + ("new " + text).encode(encoding))
    # An encoding without a character saves nothing.
    edit("gbk.txt", "new ", "x")
    sp.run(["xclip", "-selection", "clipboard"], input="😀".encode(), check=True)
    x("key", "ctrl+v")
    before, writes = (HOST / "gbk.txt").read_bytes(), front.writes
    x("key", "ctrl+s")
    shows("Some characters of this text do not exist in")
    assert (HOST / "gbk.txt").read_bytes() == before and front.writes == writes
    assert "😀" in shown() and edited()
    # Neither does another encoding for an edited text.
    press("Change Encoding")
    press("UTF-16LE", Atspi.Role.TOGGLE_BUTTON)
    shows(FIRST)
    assert "😀" in shown()
    discard()
    wait("the text of the host", lambda: shown().startswith("new ") and not edited())
    # A text that got large comes in many parts.
    edit("big.txt", "line 1\n", "new ")
    save(HOST / "big.txt", b"new " + BIG)
    nothing_left()


def read_only():
    for name in ("locked.txt", "linked.txt", "long.txt"):
        choose(name, "")
        shows("Read only")
        x("key", "Tab")
        wait("the text has the keyboard", in_text)
        before = shown()
        x("type", "abc")
        x("key", "ctrl+s")
        sleep(0.3)
        assert shown() == before and not edited(), name
        x("key", "Escape")


def cuts(front, ssh_pid):
    """The connection ends before, during and after the last part."""
    path = HOST / "cut.txt"
    front.target = path
    old = path.read_bytes()
    git(HOST, "add", "cut.txt")
    edit("cut.txt", "line 1\n", "a")
    for mode in ("before", "during"):
        front.mode = mode
        writes = front.writes
        x("key", "ctrl+s")
        shows("Cannot save workstation:")
        assert path.read_bytes() == old and edited(), mode
        assert shown().startswith("aline 1\n")
        sleep(1)
        assert front.writes == writes + 1, "sent again"
    nothing_left()
    front.mode = None
    save(path, b"a" + old)
    old = path.read_bytes()

    # The last part is lost on its way.
    front.mode = "lost"
    write("b")
    x("key", "ctrl+s")
    shows(ENDED)
    capture("host-save-unknown")
    writes = front.writes
    sleep(1)
    assert front.writes == writes and path.read_bytes() == old
    assert shown().startswith("baline 1\n") and edited()
    # Save looks first, and sends only after another press.
    front.mode = None
    x("key", "ctrl+s")
    shows("Your text was not saved. Save it again.")
    assert front.writes == writes and path.read_bytes() == old
    save(path, b"b" + old)
    old = path.read_bytes()

    # While the host could still save it, nobody says that it is not saved.
    front.mode = "stuck"
    write("s")
    x("key", "ctrl+s")
    shows(ENDED)
    assert find(BUTTON, "Save") is None
    writes = front.writes
    for key in (F5, "ctrl+s"):
        x("key", key)
        shows("This file is still being saved. Try again in a moment.")
        shows(ENDED)
        assert front.writes == writes and path.read_bytes() == old
    # So does a patch of this file, if the user gives up the text.
    press("Changes", TOGGLE)
    wait("the file", lambda: find(RESULT, "A cut.txt")).do_action(0)
    answer("Don’t save")
    shows("This file is still being saved. Try again in a moment.")
    shows(ENDED)
    assert edited() and path.read_bytes() == old
    press("Files", TOGGLE)
    wait("the tree", lambda: find(ROW, "cut.txt"))
    # Discard waits for it too. The old text would look like the end of the save.
    discard()
    shows("This file is still being saved. Try again in a moment.")
    shows(ENDED)
    assert edited() and path.read_bytes() == old
    front.mode = None
    wait("the helper ended", lambda: helpers() == 0)
    x("key", F5)
    shows("Your text was not saved. Save it again.")
    save(path, b"s" + old)
    old = path.read_bytes()

    # Only the answer is lost.
    for more in ("", "d"):
        front.mode = "stored"
        write("c")
        x("key", "ctrl+s")
        shows(ENDED)
        assert path.read_bytes() == b"c" + old
        writes, front.mode = front.writes, None
        if more:
            write(more)
        x("key", F5)
        wait("known", lambda: ENDED not in everything())
        wait("no helper", lambda: helpers() == 0)
        assert front.writes == writes and path.read_bytes() == b"c" + old
        assert edited() == bool(more)
        assert shown().startswith(more + "c" + old[:5].decode())
        if more:
            save(path, b"dc" + old)
        old = path.read_bytes()

    # Another program was faster than the question.
    front.mode = "stored"
    write("e")
    x("key", "ctrl+s")
    shows(ENDED)
    front.mode = None
    path.write_bytes(b"the text of another program\n")
    x("key", F5)
    shows(CHANGED)
    assert shown().startswith("edccs")
    discard("Reload")
    wait("their text", lambda: shown() == "the text of another program\n")

    # All of SSH ends while the last part waits, and the user connects again.
    front.mode = "hold"
    front.held.clear()
    write("f")
    x("key", "ctrl+s")
    assert front.held.wait(10)
    shows("Saving…")
    writes = front.writes
    os.kill(int(ssh_pid.read_text()), signal.SIGKILL)
    shows(ENDED)
    front.mode = None
    sleep(1)
    assert front.writes == writes
    assert path.read_bytes() == b"the text of another program\n"


def old_host(front):
    """A host that can only show files says so."""
    front.mode = "old"
    choose("other.txt", "")
    shows("GladTerm on workstation is too old for this.")
    shows("Read only")
    # An empty file has nothing else to show.
    (HOST / "empty.txt").write_bytes(b"")
    row("empty.txt").do_action(0)
    shows("This file is empty.")
    shows("GladTerm on workstation is too old for this.")
    front.mode = None
    choose("crlf.txt", "one")
    wait("no notice", lambda: "is too old" not in everything())


def lost_encoding(front):
    """The saved bytes count, also if nothing shows their encoding any more."""
    front.target = HOST / "wide.txt"
    choose("wide.txt", "AB")
    x("key", "Tab")
    wait("the text has the keyboard", in_text)
    x("key", "ctrl+End", "BackSpace")
    wait("unsaved", edited)
    front.mode = "stored"
    x("key", "ctrl+s")
    shows(ENDED)
    front.mode = None
    x("key", F5)
    wait("known", lambda: ENDED not in everything() and not edited())
    assert CHANGED not in everything()
    assert front.target.read_bytes() == b"A\0"


def connect_again(front):
    """The user finds out what became of the last save."""
    writes = front.writes
    shows("Your text was not saved. Save it again.")
    assert front.writes == writes and shown().startswith("fthe text")
    save(HOST / "cut.txt", b"fthe text of another program\n")
    nothing_left()


def conflicts(front, wid):
    path = HOST / "other.txt"
    theirs = b"the text of another program\n"
    for when in ("before", "during"):
        path.write_text("other\n")
        choose("crlf.txt", "one\r\n")
        edit("other.txt", "other\n", "my ")
        front.mode = "hold" if when == "during" else None
        front.held.clear()
        if when == "before":
            path.write_bytes(theirs)
        x("key", "ctrl+s")
        if when == "during":
            assert front.held.wait(10)
            path.write_bytes(theirs)
            # Typing goes on during a save.
            x("type", "own ")
            front.mode = None
        shows(CHANGED)
        mine = "my other\n" if when == "before" else "my own other\n"
        assert path.read_bytes() == theirs and shown() == mine
        capture("host-save-conflict")
        press("Copy")
        wait("copy", lambda mine=mine: clipboard() == mine)
        # Neither F5 nor Save gets over it.
        for key in (F5, "ctrl+s"):
            x("key", key)
            sleep(0.5)
            shows(CHANGED)
            assert path.read_bytes() == theirs and shown() == mine
        discard("Reload")
        wait("their text", lambda: shown() == theirs.decode())
        assert not edited()
    # Another file is a conflict even if it has the same contents.
    write("my ")
    (HOST / "new").write_bytes(theirs)
    (HOST / "new").rename(path)
    x("key", F5)
    shows(CHANGED)
    assert shown() == "my " + theirs.decode() and path.read_bytes() == theirs
    discard("Reload")
    wait("their text", lambda: shown() == theirs.decode() and not edited())
    write("my ")
    save(path, b"my " + theirs)
    # A file that is gone does not come back.
    write("more ")
    path.unlink()
    x("key", "ctrl+s")
    shows("Cannot save workstation:")
    assert not path.exists() and shown().startswith("more my ")
    path.write_bytes(b"other\n")
    x("key", F5)
    shows(CHANGED)
    discard("Reload")
    wait("their text", lambda: shown() == "other\n")
    nothing_left()


def refused(reason, *args):
    done = sp.run(
        [CLI[0], *args], check=False, timeout=30, capture_output=True, text=True
    )
    assert done.returncode and reason in done.stderr, done


def other_places(front):
    """A match and a path in the terminal also lead away from an edited text."""
    path = HOST / "other.txt"
    mine = "my other\n"
    edit("other.txt", "other\n", "my ")
    asked = QUESTION + "other.txt?"
    press("Search files")
    wait("the field", lambda: focused(find(ENTRY, "Search files")))
    x("type", "locked")
    wait("a match", lambda: find(RESULT, "locked.txt:1: locked"))
    x("key", "Return")
    shows(asked)
    answer("Cancel")
    sleep(0.3)
    assert shown() == mine and edited()
    # A match in the same file only moves the caret, without asking the host.
    press("Search files")
    x("key", "ctrl+a")
    x("type", "other")
    wait("its own match", lambda: find(RESULT, "other.txt:1: other"))
    wait("no helper", lambda: helpers() == 0)
    files = front.files
    x("key", "Return")
    sleep(0.5)
    assert front.files == files
    wait("no helper", lambda: helpers() == 0)
    assert shown() == mine and edited() and asked not in everything()
    wait("the field again", lambda: focused(find(ENTRY, "Search files")))
    x("key", "Escape")
    wait("the tree", lambda: find(ROW, "other.txt"))

    # So do a patch and a new file in the lists of Git.
    changed = HOST / "changed.txt"
    changed.write_text("before\n")
    git(HOST, "init", "-qb", "main")
    git(HOST, "add", "changed.txt")
    git(HOST, "commit", "-qm", "first")
    changed.write_text("after\n")
    press("Changes", TOGGLE)
    for name in ("M changed.txt", "? locked.txt"):
        wait(name, lambda name=name: find(RESULT, name)).do_action(0)
        shows(asked)
        answer("Cancel")
        sleep(0.3)
        assert shown() == mine and edited(), name
    press("Files", TOGGLE)
    wait("the tree again", lambda: find(ROW, "other.txt"))
    # A patch that arrives after the first edit is not shown.
    discard()
    wait("the old text", lambda: shown() == "other\n" and not edited())
    press("Changes", TOGGLE)
    front.mode = "git"
    front.held.clear()
    wait("a patch", lambda: find(RESULT, "M changed.txt")).do_action(0)
    assert front.held.wait(10)
    write("my ")
    front.mode = None
    shows(FIRST)
    assert shown() == mine and edited()
    # After F5 the new status asks for a patch, but not in the place of edits.
    discard()
    wait("the old text", lambda: shown() == "other\n" and not edited())
    wait("a new file", lambda: find(RESULT, "? other.txt")).do_action(0)
    wait("no helper", lambda: helpers() == 0)
    write("my ")
    git(HOST, "add", "other.txt")
    x("key", F5)
    wait("its new status", lambda: find(RESULT, "A other.txt"))
    wait("no helper", lambda: helpers() == 0)
    sleep(0.5)
    assert shown() == mine and edited()
    assert FIRST not in everything() and CHANGED not in everything()
    # Without edits it does.
    discard()
    wait("the old text", lambda: shown() == "other\n" and not edited())
    x("key", F5)
    wait("its patch", lambda: "+other\n" in shown())
    git(HOST, "rm", "-q", "--cached", "other.txt")
    x("key", F5)
    wait("a text again", lambda: shown() == "other\n")
    write("my ")
    press("Files", TOGGLE)
    wait("the tree once more", lambda: find(ROW, "other.txt"))

    # A click in the terminal says why nothing else opens.
    x("mousemove", 600, 500, "click", 1)
    x("type", "clear; echo ./locked.txt:1; echo ../away/there.txt:1")
    x("key", "Return")
    away = HOST.parent / "away"
    away.mkdir()
    (away / "there.txt").write_text("there\n")
    sleep(1)
    for line in range(2):
        x("keydown", "Control_L", "mousemove", 290, 73 + 18 * line)
        sleep(0.2)
        x("click", 1, "keyup", "Control_L")
        shows(FIRST)
        wait("no helper", lambda: helpers() == 0)
        assert shown() == mine and edited() and find(ROW, "other.txt")
        x("key", F5)
        wait("no message", lambda: FIRST not in everything())
        wait("no helper", lambda: helpers() == 0)
        assert shown() == mine and edited()
    capture("host-save-places")
    assert path.read_bytes() == b"other\n"
    discard()
    wait("the old text", lambda: shown() == "other\n" and not edited())


def into_text():
    """From the field over the results into the text, as Tab goes."""
    for _ in range(2):
        if not in_text():
            x("key", "Tab")
            sleep(0.3)
    assert in_text()


def own_matches(front):
    """A match moves with its line, also during a save, and F5 keeps the text."""
    path = HOST / "changed.txt"
    press("Changes", TOGGLE)
    wait("a patch", lambda: find(RESULT, "M changed.txt")).do_action(0)
    wait("its lines", lambda: "+after\n" in shown())
    press("Search files")
    wait("the field", lambda: focused(find(ENTRY, "Search files")))
    x("key", "ctrl+a")
    x("type", "after")
    match = "changed.txt:1: after"
    wait("a match", lambda: find(RESULT, match)).do_action(0)
    wait("the text", lambda: shown() == "after\n")
    # Changes still has this file selected, but did not open the text.
    wait("no helper", lambda: helpers() == 0)
    x("key", F5)
    sleep(1)
    wait("no helper", lambda: helpers() == 0)
    assert shown() == "after\n"

    into_text()
    write("one")
    x("key", "Return")
    x("type", "two")
    x("key", "Return")
    wait("three lines", lambda: shown() == "one\ntwo\nafter\n")
    front.mode = "hold"
    front.held.clear()
    x("key", "ctrl+Home", "ctrl+s")
    assert front.held.wait(10)
    wait("a match", lambda: find(RESULT, match)).do_action(0)
    into_text()
    x("type", "here ")
    wait("typed there", lambda: shown() == "one\ntwo\nhere after\n")
    front.mode = None
    wait("saved", lambda: path.read_bytes() == b"one\ntwo\nafter\n")
    wait("no helper", lambda: helpers() == 0)
    assert MOVED not in everything()
    # Without its text, the number of the line has to do.
    x("key", "ctrl+a")
    x("type", "all new")
    wait("a match", lambda: find(RESULT, match)).do_action(0)
    shows(MOVED)
    capture("host-save-moved")
    assert shown() == "all new" and edited()
    # That is so after a save too.
    into_text()
    x("key", "ctrl+s")
    wait("saved", lambda: path.read_bytes() == b"all new" and not edited())
    wait("no helper", lambda: helpers() == 0)
    assert MOVED not in everything()
    wait("a match", lambda: find(RESULT, match)).do_action(0)
    shows(MOVED)
    press("Files", TOGGLE)
    wait("the tree", lambda: find(ROW, "other.txt"))


def leave(front, wid):
    """Each way to leave an edited text asks, and Cancel keeps it."""
    path = HOST / "other.txt"
    mine = "my other\n"
    wait("nothing holds back a logout", lambda: held() == [])
    edit("other.txt", "other\n", "my ")
    wait("the text holds back a logout", lambda: held() == UNSAVED)
    ways = {
        "another file": lambda: row("crlf.txt").do_action(0),
        "the folder above": lambda: press("Parent folder"),
        "Close": lambda: press("Close"),
        "Escape": lambda: x("key", "Escape"),
        "the view": lambda: x("key", "ctrl+shift+w"),
        "the window": lambda: close_window(int(wid)),
    }
    for way, go in ways.items():
        go()
        wait(way, lambda: QUESTION + "other.txt?" in everything())
        capture("host-save-question")
        answer("Cancel")
        sleep(0.3)
        assert shown() == mine and edited(), way
        assert path.read_bytes() == b"other\n", way
    # Commands refuse.
    [here] = [w["window"] for w in cli("window", "list")["windows"]]
    at = ("--window", str(here))
    refused("unsaved changes", "host", "disconnect", "workstation", *at)
    refused("unsaved changes", "window", "close", "--keep", *at)
    refused(FIRST, "layout", "reset", "--yes", *at)
    assert shown() == mine and edited()
    # A hidden view keeps it, and looks at the file when it is back.
    x("key", "ctrl+shift+b")
    wait("hidden", lambda: find(ROW, "other.txt") is None)
    show(wid)
    wait("the text is back", lambda: shown() == mine and edited())
    wait("no helper", lambda: helpers() == 0)
    assert shown() == mine and CHANGED not in everything()
    x("key", "ctrl+shift+b")
    wait("hidden", lambda: find(ROW, "other.txt") is None)
    path.write_bytes(b"theirs\n")
    show(wid)
    shows(CHANGED)
    assert shown() == mine
    discard("Reload")
    wait("their text", lambda: shown() == "theirs\n")
    path.write_bytes(b"other\n")
    x("key", F5)
    wait("the old text", lambda: shown() == "other\n")

    # A save ends also while the view is hidden.
    front.mode = "hold"
    front.held.clear()
    write("my ")
    x("key", "ctrl+s")
    assert front.held.wait(10)
    x("key", "ctrl+shift+b")
    wait("hidden", lambda: find(ROW, "other.txt") is None)
    front.mode = None
    wait("saved", lambda: path.read_text() == mine)
    show(wid)
    wait("clean", lambda: shown() == mine and not edited())
    wait("no helper", lambda: helpers() == 0)

    # An older text that arrives late does not take the place of an edit.
    for name in ("other.txt", "crlf.txt"):
        front.mode = "read"
        front.held.clear()
        if name == "other.txt":
            x("key", F5)
        else:
            row(name).do_action(0)
        assert front.held.wait(10)
        write("late ")
        front.mode = None
        wait("no helper", lambda: helpers() == 0)
        sleep(0.3)
        assert shown() == "late " + mine and edited(), name
        assert (FIRST in everything()) == (name == "crlf.txt")
        discard()
        wait("the text of the host", lambda: shown() == mine and not edited())

    # A text that the user gave up stays until the other one is here.
    write("gone ")
    front.mode = "read"
    front.held.clear()
    row("crlf.txt").do_action(0)
    answer("Don’t save")
    assert front.held.wait(10)
    assert shown() == "gone " + mine
    front.mode = None
    wait("the other file", lambda: shown() == "one\r\ntwo\r\n")
    assert path.read_text() == mine
    # Save goes on once it is saved.
    edit("other.txt", mine, "kept ")
    row("crlf.txt").do_action(0)
    shows(QUESTION)
    # The pane has a button with this name too. This one has the keyboard.
    x("key", "Return")
    wait("the other file", lambda: shown() == "one\r\ntwo\r\n")
    assert path.read_text() == "kept " + mine
    # It does not if the file changed.
    edit("other.txt", "kept ", "x")
    path.write_bytes(b"other\n")
    row("crlf.txt").do_action(0)
    shows(QUESTION)
    x("key", "Return")
    shows(CHANGED)
    answer("Cancel")
    assert shown().startswith("xkept") and path.read_bytes() == b"other\n"
    press("Parent folder")
    answer("Don’t save")
    shows(f"workstation:{SHOP.parent}")
    assert path.read_bytes() == b"other\n"
    show(wid)
    nothing_left()


def leave_last(wid):
    """The window goes with what the user gave up."""
    at = ("--window", str(cli("window", "list")["windows"][0]["window"]))
    edit("other.txt", "other\n", "y")
    # The view outlives the last terminal of its host.
    sp.run([CLI[0], "tab", "close", "--keep", *at], check=True, timeout=30)
    refused(FIRST, "restart", "window", *at)
    assert shown() == "yother\n" and edited()
    close_window(int(wid))
    answer("Don’t save")
    name = ["xdotool", "getwindowname", wid]
    gone = lambda: sp.run(name, check=False, capture_output=True).returncode != 0
    wait("the window is gone", gone)


BIG = "".join(f"line {i}\n" for i in range(1, 12_001)).encode()


@contextlib.contextmanager
def session_manager():
    """That of GNOME, on the private bus of this test."""
    fake = [sys.executable, ROOT / "native-ui/tests/fake_session.py", SESSION]
    with sp.Popen(fake) as service:
        try:
            wait("session manager", (SESSION / "held").exists)
            yield
        finally:
            service.terminate()


def main():
    (SHOP / "src").mkdir(parents=True)
    host = app("app", "the text of the host")
    (host / "crlf.txt").write_bytes(b"one\r\ntwo\r\n")
    (host / "crlf.txt").chmod(0o640)
    (host / "bom.txt").write_bytes(b"\xef\xbb\xbfone\n")
    (host / "utf16.txt").write_bytes("\ufeffone\n漢\n".encode("utf-16-le"))
    (host / "gbk.txt").write_bytes(GBK)
    (host / "empty.txt").touch()
    (host / "wide.txt").write_bytes(b"A\0B\0")
    (host / "big.txt").write_bytes(BIG)
    (host / "cut.txt").write_bytes(BIG)
    (host / "other.txt").write_text("other\n")
    (host / "locked.txt").write_text("locked\n")
    (host / "locked.txt").chmod(0o444)
    (host / "linked.txt").write_text("linked\n")
    os.link(host / "linked.txt", host.parent / "link")
    (host / "long.txt").write_bytes(b"0123456789abcde\n" * (1 << 18) + b"end\n")
    front = Saving(HOME / "front/control")
    SESSION.mkdir()
    with (
        session_manager(),
        connected(HOME / "front/control") as (accept, ssh_pid),
        window(1, cli=[CLI[0]]) as wid,
    ):
        title(wid, "Session 1")
        opened = sp.Popen(
            [CLI[0], "host", "open", "workstation", "--attach", "1", "--focus"]
        )
        with accept():
            assert opened.wait(30) == 0
            title(wid, "Session 1 · workstation")
            show(wid)
            plain_saves(front, wid)
            read_only()
            old_host(front)
            lost_encoding(front)
            conflicts(front, wid)
            other_places(front)
            own_matches(front)
            leave(front, wid)
            cuts(front, ssh_pid)
        # The terminal took the keyboard when it went offline.
        press("Refresh    F5")
        with accept():
            connect_again(front)
            leave_last(wid)
    assert not list(SHOP.glob("*.txt")), "a file of this computer"
    print("Save files of an SSH host: cuts, conflicts and unsaved text OK")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        main()
    finally:
        Atspi.exit()
        bus.down()
