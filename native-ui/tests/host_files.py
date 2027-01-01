"""Look at the project of an SSH terminal over a real SSH server that only forwards.

The same path exists on both computers with other contents and another repository. The host sees its own
in a mount namespace. AT-SPI reads what the pane shows.
"""

import contextlib
import json
import os
import shlex
import signal
import socket
import subprocess as sp
from contextlib import closing
from pathlib import Path
from threading import Thread
from time import sleep

import gi
from accessibility import accessibility_bus
from crash import shell, window
from editor import clipboard, set_clipboard
from flow import (
    CLI,
    SOCKET,
    Connection,
    capture,
    keep_sessions,
    screen,
    title,
    wait,
    x,
)
from hosts import local_service
from PIL import Image
from screen_reader import everything, find, focused, text

from tests.processes import wait_for_service
from tests.ssh_tunnel import isolated_server

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

HOME = Path.home()
SHOP = HOME / "shop/app"
HOST = HOME / "host-shop/app"
ENTRY = Atspi.Role.ENTRY
ROW, BUTTON = Atspi.Role.TREE_ITEM, Atspi.Role.BUTTON
ITEM, TOGGLE = Atspi.Role.LIST_ITEM, Atspi.Role.TOGGLE_BUTTON
# Two parts of a transfer.
PARTS = "".join(f"part {i}\n" for i in range(4000))
# About 1.3 MiB.
LINES = 120_000
PINK, GREEN = (255, 0, 200), (0, 200, 90)
DRAWING = f"""<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100">
<rect width="100" height="100" fill="#00c85a"/>
<image x="100" width="100" height="100" href="{SHOP}/secret.png"/>
</svg>
"""
BLOCKS = """<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100">
<text y="70" font-family="DejaVu Sans" font-size="50" fill="#00c85a">████████</text>
</svg>
"""
GBK = ("中文编码的文本\n" * 20).encode("gbk")
OTHER = ("文本的编码\n" * 20).encode("gbk")
# By name, xdotool adds a modifier.
F5 = "71"
UNKNOWN = b'{"error":"unknown variant `files`, expected one of `spawn`"}\n'


class Front:
    """Stands before the service of the host. `mode` makes it old or slow."""

    def __init__(self, path):
        self.mode, self.files = None, 0
        path.parent.mkdir(mode=0o700)
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(str(path))
        self.listener.listen()
        Thread(target=self.accept, daemon=True).start()

    def accept(self):
        with contextlib.suppress(OSError):
            while True:
                client = self.listener.accept()[0]
                service = socket.socket(socket.AF_UNIX)
                service.connect(SOCKET)
                Thread(target=self.ask, args=(client, service), daemon=True).start()
                Thread(target=self.copy, args=(service, client), daemon=True).start()

    def ask(self, client, service):
        with contextlib.suppress(OSError):
            for line in self.requests(client):
                if line.startswith(b'{"op":"files"'):
                    self.files += 1
                    if self.mode == "old":
                        client.sendall(UNKNOWN)
                        continue
                if self.mode == "browse" and line.startswith(b'{"op":"search"'):
                    client.sendall(UNKNOWN.replace(b"files", b"search"))
                    continue
                held = {
                    "slow": b'{"op":"list","path"',
                    "first": b'{"op":"read","path"',
                    "start": b'"most":4194304}',
                    "search": b'{"op":"search"',
                }
                if held.get(self.mode, b"no") in line:
                    while self.mode and not self.left(client):
                        sleep(0.02)
                service.sendall(line)
            service.shutdown(socket.SHUT_RDWR)

    def requests(self, client):
        """Whole lines, and at once the spaces that a window sends between them."""
        line = b""
        while byte := client.recv(1):
            line += byte
            if byte == b"\n" or not line.strip():
                yield line
                line = b""

    def left(self, client):
        with contextlib.suppress(BlockingIOError):
            return not client.recv(1, socket.MSG_PEEK | socket.MSG_DONTWAIT)

    def copy(self, service, client):
        with contextlib.suppress(OSError):
            while data := service.recv(65536):
                if self.mode == "trickle" and data.startswith(b'{"bytes":'):
                    # The helper has sent all of this part and waits for the next
                    # request. The first pause is inside the line before the part.
                    while b"\n" not in data:
                        data += service.recv(65536)
                    head = data.index(b"\n") + 1
                    rest = head + json.loads(data[:head])["bytes"] - len(data)
                    data += service.recv(rest, socket.MSG_WAITALL) if rest else b""
                    self.mode = None
                    for end in [9, *[3000] * 9]:
                        client.sendall(data[:end])
                        data = data[end:]
                        sleep(7)
                client.sendall(data)
            client.shutdown(socket.SHUT_RDWR)


def helpers():
    rows = sp.check_output(["ps", "-Ao", "args="], text=True).splitlines()
    # Tests in other folders can run at the same time.
    ours = [row for row in rows if row.startswith(f"{CLI[0].parent}/")]
    return sum("/gladterm --internal-files " in row for row in ours)


def shows(text):
    wait(text, lambda: text in everything())


def row(name):
    return wait(name, lambda: find(ROW, name))


def app(name, text):
    """A project on the host or here."""
    folder = HOST.parent / name
    (folder / "src").mkdir(parents=True)
    (folder / "empty").mkdir()
    (folder / "src/main.rs").write_text(f"{text}\n")
    return folder


def git(folder, *args):
    settings = {"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null"}
    who = ["-c", "user.name=A", "-c", "user.email=a@example.org"]
    env = {**os.environ, **settings}
    sp.run(["git", *who, *args], cwd=folder, env=env, check=True, timeout=30)


def repository(folder, text):
    """A commit and a change after it."""
    (folder / "story.txt").write_text("the old story\n")
    (folder / "gone.txt").write_text("a lost page\n")
    git(folder, "init", "-qb", "main")
    git(folder, "add", "story.txt", "gone.txt", "src")
    git(folder, "commit", "-qm", f"first of {text}")
    (folder / "story.txt").write_text(f"the story of {text}\n")
    (folder / "gone.txt").unlink()


def cli(*args):
    return json.loads(sp.check_output([CLI[0], *args, "--json"], text=True, timeout=30))


def views(number):
    rows = cli("dock", "list", "--window", str(number))["views"]
    return [row["name"] for row in rows if row["name"].startswith("host")]


def files(wid):
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    x("type", "files on the host")
    sleep(0.3)
    x("key", "Return")


def show(wid):
    files(wid)
    title(wid, "Session 1 · workstation")


def document():
    return find(ENTRY, "Editor")


def shown():
    """The text around the caret."""
    node = document()
    return text(node) if node else ""


def in_text():
    return focused(document())


def copied(*keys):
    """What the keys copy."""
    set_clipboard("nothing yet")
    x("key", *keys)
    wait("copy", lambda: clipboard() != "nothing yet")
    return clipboard()


def try_to_edit(name):
    """Every way to change a text must leave it alone."""
    row(name).do_action(0)
    whole = (HOST / name).read_text()
    wait("small text", lambda: shown() == whole)
    shows("Read only")
    x("key", "Tab", "ctrl+Home", "Down", "shift+End")
    wait("the text has the keyboard", in_text)

    def selection():
        part = Atspi.Text.get_selection(document(), 0)
        return part.start_offset, part.end_offset

    second = whole.splitlines()[1]
    start = whole.index(second)
    wait("a selected line", lambda: selection() == (start, start + len(second)))
    area = document().get_component_iface().get_extents(Atspi.CoordType.SCREEN)
    left, top = area.x + 80, area.y + 20

    def same(way):
        sleep(0.15)
        assert shown() == whole, way

    ways = {
        "typing": ["type", "abc"],
        "an accent": ["key", "dead_acute", "e"],
        "Return": ["key", "Return"],
        "BackSpace": ["key", "BackSpace"],
        "Delete": ["key", "Delete"],
        "a word": ["key", "ctrl+BackSpace", "ctrl+Delete"],
        "undo": ["key", "ctrl+z"],
        "redo": ["key", "ctrl+shift+z", "ctrl+y"],
        "comment": ["key", "ctrl+slash"],
        "indent": ["key", "ctrl+bracketright", "ctrl+bracketleft"],
        "paste": ["key", "ctrl+v"],
    }
    set_clipboard("from the clipboard\n")
    for way, keys in ways.items():
        x(*keys)
        same(way)
        assert selection() == (start, start + len(second)), way
    # These only move the caret.
    x("key", "alt+Up", "alt+Down", "alt+shift+Down")
    same("moved lines")
    # Cut only copies.
    x("key", "ctrl+Home", "Down", "shift+End")
    assert copied("ctrl+x") == second
    same("cut")
    # Several cursors.
    x("keydown", "alt", "mousemove", left, top, "click", 1, "keyup", "alt")
    x("type", "abc")
    x("key", "BackSpace", "ctrl+v", "ctrl+slash", "ctrl+z")
    same("several cursors")
    x("key", "Escape")
    # The menu has only what works here.
    x("mousemove", left, top, "click", 3)
    wait("menu", lambda: "Select all" in everything())
    assert "Paste" not in everything() and "Cut" not in everything()
    x("key", "Escape")
    wait("no menu", lambda: "Select all" not in everything())
    assert copied("ctrl+a", "ctrl+c") == whole
    assert (HOST / name).read_text() == whole


def item(name):
    return wait(name, lambda: find(ITEM, name))


def changes(wid):
    """Git on the host, whose repository has traps in its settings."""
    state = HOST / ".git"
    index = (state / "index").read_bytes()
    press("Changes", TOGGLE)
    item("M story.txt").do_action(0)
    wait("the patch", lambda: "+the story of the host\n" in shown())
    assert "-the old story\n" in shown()
    assert "this computer" not in everything()
    look("host-files-changes", wid)
    item("D gone.txt").do_action(0)
    wait("a deleted file", lambda: "-a lost page\n" in shown())
    # There is nothing to compare a new file with.
    item("? small.py").do_action(0)
    wait("a new file", lambda: shown().startswith("def one"))
    (HOST / "story.txt").write_text("another end\n")
    item("M story.txt").do_action(0)
    wait("the patch", lambda: "+another end\n" in shown())
    (HOST / "story.txt").write_text("the last end\n")
    (HOST / "came-now").touch()
    x("key", F5)
    wait("a new patch", lambda: "+the last end\n" in shown())
    item("? came-now")
    (HOST / "came-now").unlink()
    # After a refresh, the new status says what there is to show.
    item("? small.py").do_action(0)
    wait("a new file", lambda: shown().startswith("def one"))
    git(HOST, "-c", "core.fsmonitor=", "add", "small.py")
    x("key", F5)
    wait("its patch", lambda: "+def one" in shown())
    git(HOST, "-c", "core.fsmonitor=", "reset", "-q", "small.py")
    x("key", F5)
    wait("its text", lambda: shown().startswith("def one"))
    index = (state / "index").read_bytes()
    press("History", TOGGLE)
    item("first of the host").do_action(0)
    wait("the commit", lambda: "+the old story\n" in shown())
    assert shown().startswith("Commit: ") and "first of the host" in shown()
    assert find(ITEM, "first of this computer") is None
    look("host-files-history", wid)
    x("key", "ctrl+c")
    wait("its ID", lambda: f"Commit: {clipboard()}\n" in shown())
    x("key", "Escape")
    wait("closed", lambda: document() is None)
    item("first of the host")
    # A search stands in the place of the list until another one is chosen.
    press("Search files")
    wait("the field", lambda: find(ENTRY, "Search files"))
    assert find(ITEM, "first of the host") is None
    press("History", TOGGLE)
    item("first of the host")
    press("Files", TOGGLE)
    row("only-here")
    assert (state / "index").read_bytes() == index
    assert not (HOME / "ran").exists(), "a program of the repository"
    wait("no helper", lambda: helpers() == 0)


def count(color):
    colors = screen().convert("RGB").getcolors(1 << 24)
    return sum(n for n, found in colors if found == color)


def pictures(wid):
    row("photo.png").do_action(0)
    shows("900 × 700")
    wait("the picture", lambda: count(PINK) > 5000)
    look("host-files-picture", wid)
    before = count(PINK)
    press("Zoom in")
    wait("a larger picture", lambda: count(PINK) > before)
    row("cut.png").do_action(0)
    shows("Cannot decode this image.")
    row("huge.png").do_action(0)
    shows("Image too large.")
    assert count(PINK) == 0
    row("drawing.svg").do_action(0)
    wait("the drawing", lambda: count(GREEN) > 1000)
    assert count(PINK) == 0, "a file of this computer"
    press("Text", Atspi.Role.TOGGLE_BUTTON)
    wait("its source", lambda: shown() == DRAWING)
    press("Image", Atspi.Role.TOGGLE_BUTTON)
    wait("the drawing again", lambda: count(GREEN) > 1000)
    assert document() is None
    x("key", "Escape")
    wait("closed", lambda: count(GREEN) == 0)


def drawing_follows_its_source(front):
    """A drawing has the encoding of its text, also if that changes meanwhile."""
    drawing = HOST / "drawing.svg"
    drawing.write_text(BLOCKS)
    row("drawing.svg").do_action(0)
    wait("eight blocks", lambda: count(GREEN) > 3000)
    blocks = count(GREEN)
    press("Text", Atspi.Role.TOGGLE_BUTTON)
    wait("its source", lambda: shown() == BLOCKS)
    front.mode = "first"
    x("key", F5)
    wait("a waiting helper", lambda: helpers() == 1)
    press("Change Encoding")
    press("GBK", Atspi.Role.TOGGLE_BUTTON)
    wrong = BLOCKS.encode().decode("gbk")
    wait("the chosen encoding", lambda: shown() == wrong)
    front.mode = None
    wait("no helper", lambda: helpers() == 0)
    assert shown() == wrong
    press("Image", Atspi.Role.TOGGLE_BUTTON)
    wait("other characters", lambda: 0 < count(GREEN) < blocks / 2)
    press("Text", Atspi.Role.TOGGLE_BUTTON)
    press("Change Encoding")
    press("UTF-8", Atspi.Role.TOGGLE_BUTTON)
    press("Image", Atspi.Role.TOGGLE_BUTTON)
    wait("eight blocks again", lambda: count(GREEN) == blocks)
    # A picture without a text takes its place.
    press("Text", Atspi.Role.TOGGLE_BUTTON)
    wait("its source again", lambda: shown() == BLOCKS)
    drawing.write_bytes((HOST / "photo.png").read_bytes())
    x("key", F5)
    wait("the picture", lambda: count(PINK) > 5000)
    x("key", "Escape")
    wait("closed again", lambda: count(PINK) == 0)
    # It can also take that place after the first look at a long drawing.
    drawing.write_text(BLOCKS + " " * (300 << 10))
    front.mode = "start"
    row("drawing.svg").do_action(0)
    sleep(1)
    small = Image.new("RGB", (400, 400), PINK)
    small.save(drawing, "PNG")
    front.mode = None
    wait("the small picture", lambda: count(PINK) > 5000)
    x("key", "Escape")
    wait("closed once more", lambda: count(PINK) == 0)


def press(name, role=BUTTON):
    assert wait(name, lambda: find(role, name)).do_action(0), name


def look(name, wid):
    """The same pane in light and dark, and in a narrow window."""
    for appearance in ("light", "dark"):
        sp.run([CLI[0], "settings", "set", f"appearance={appearance}"], check=True)
        sleep(0.5)
        capture(f"{name}-{appearance}")
    x("windowsize", wid, 560, 700)
    sleep(0.5)
    capture(f"{name}-narrow")
    x("windowsize", wid, 940, 1060)
    sleep(0.5)


def exercise(front, accept, ssh_pid):
    with window(1, cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        # Room for all rows. Those out of view have no place in AT-SPI.
        x("windowsize", wid, 940, 1060)
        # There is no host to look at.
        files(wid)
        sleep(0.3)
        x("key", "Escape")
        title(wid, "Session 1")
        assert front.files == 0
        opened = sp.Popen(
            [CLI[0], "host", "open", "workstation", "--attach", "1", "--focus"]
        )
        with accept():
            assert opened.wait(30) == 0
            title(wid, "Session 1 · workstation")
            show(wid)
            row("only-here")
            x("key", "ctrl+c")
            wait("path of the project", lambda: clipboard() == str(SHOP))
            # The tab names the host, and the bar names both.
            shows("Files on workstation")
            shows(f"workstation:{SHOP}")
            row("src").do_action(0)
            row("main.rs")
            x("key", "End")
            wait("last row", lambda: focused(find(ROW, "way-out")))
            x("key", "Return")
            shows("Links are not followed here.")
            x("key", "Escape")
            row("main.rs").do_action(0)
            shows("the text of the host")
            assert "the text of this computer" not in everything()
            x("key", "ctrl+c")
            wait("path", lambda: clipboard() == f"{SHOP}/src/main.rs")
            press("Copy")
            wait("text", lambda: clipboard() == "the text of the host\n")
            look("host-files", wid)
            row("data.bin").do_action(0)
            shows("No preview for files on a host yet.")
            shows("4.0 KiB")
            row("pipe").do_action(0)
            shows("Choose a regular file.")
            # A file that cannot be read leaves the last one on screen.
            assert "No preview for files on a host yet." in everything()
            try_to_edit("small.py")
            x("key", "Escape")
            changes(wid)

            # The start comes first, and Escape stops the rest.
            front.mode = "start"
            row("long.txt").do_action(0)
            shows("Partial preview")
            wait("the start", lambda: "\nline 40\n" in shown())
            x("key", "Escape")
            wait("stopped", lambda: helpers() == 0)
            x("key", "Tab", "ctrl+f")
            x("type", "line 90000")
            x("key", "Return")
            shows("Not in the part that is shown.")
            x("key", "Escape", "Escape")
            front.mode = None
            row("long.txt").do_action(0)
            wait("all of it", lambda: "Partial preview" not in everything())
            wait("no helper", lambda: helpers() == 0)
            x("key", "Tab", "ctrl+f")
            wait("the Find bar", lambda: focused(find(ENTRY, "Find")))
            x("type", "line 90000")
            x("key", "Return")
            wait("a place far down", lambda: "\nline 90000\n" in shown())
            capture("host-files-text")
            x("key", "Escape")
            wait("the text again", in_text)
            assert copied("ctrl+c") == "line 90000"
            assert copied("ctrl+End", "shift+Up", "ctrl+c") == f"line {LINES}\n"
            x("key", "Prior")
            wait("a page up", lambda: copied("ctrl+c") != "\n")
            # The same file again leaves the place alone.
            place = Atspi.Text.get_caret_offset(document())
            x("key", F5)
            sleep(0.5)
            wait("read again", lambda: helpers() == 0)
            assert Atspi.Text.get_caret_offset(document()) == place and in_text()
            x("key", "Escape")
            wait("the tree", lambda: focused(find(ROW, "long.txt")))

            # A choice stays when the rest of the text arrives.
            front.mode = "start"
            row("long-gbk.txt").do_action(0)
            wait("the start in GBK", lambda: "中文编码" in shown())
            press("Change Encoding")
            press("Big5", Atspi.Role.TOGGLE_BUTTON)
            wrong = GBK.decode("big5")[:10]
            wait("the chosen encoding", lambda: shown().startswith(wrong))
            assert "Partial preview" in everything()
            front.mode = None
            wait("all of it", lambda: "Partial preview" not in everything())
            wait("no helper", lambda: helpers() == 0)
            assert shown().startswith(wrong), "the choice is lost"

            # A choice is for the file on screen and not for the one that loads.
            row("gbk.txt").do_action(0)
            wait("GBK", lambda: shown() == GBK.decode("gbk"))
            front.mode = "first"
            row("other-gbk.txt").do_action(0)
            wait("a waiting helper", lambda: helpers() == 1)
            press("Change Encoding")
            press("Big5", Atspi.Role.TOGGLE_BUTTON)
            wait("the chosen encoding", lambda: shown() == GBK.decode("big5"))
            front.mode = None
            wait("the other file", lambda: shown() not in ("", GBK.decode("big5")))
            wait("no helper", lambda: helpers() == 0)
            assert shown() == OTHER.decode("gbk"), "the choice of another file"

            # It also counts if nothing else can read all of the text.
            front.mode = "start"
            row("utf16.txt").do_action(0)
            wait("the start as ASCII", lambda: shown().startswith('"o"o'))
            press("Change Encoding")
            press("UTF-16LE", Atspi.Role.TOGGLE_BUTTON)
            wait("the chosen encoding", lambda: shown().startswith("漢漢"))
            assert "Partial preview" in everything()
            front.mode = None
            wait("all of it", lambda: "Partial preview" not in everything())
            wait("no helper", lambda: helpers() == 0)
            assert shown().startswith("漢漢"), "the text is gone"

            # A part can take longer than the helper waits for a silent window.
            (HOST / "other-gbk.txt").write_text(PARTS)
            front.mode = "trickle"
            row("other-gbk.txt").do_action(0)
            slow = lambda: shown().startswith("part 0\n")
            wait("the slow text", slow, timeout=100)
            assert front.mode is None, "nothing was slow"
            press("Copy")
            wait("both parts", lambda: clipboard() == PARTS)
            wait("no helper", lambda: helpers() == 0)

            # The list of encodings takes its keys before the tree and the text.
            row("gbk.txt").do_action(0)
            wait("GBK", lambda: shown() == GBK.decode("gbk"))
            choices = lambda: find(Atspi.Role.TOGGLE_BUTTON, "Big5")
            press("Change Encoding")
            wait("the list", choices)
            x("key", "Down", "Up", "Escape")
            wait("no list", lambda: not choices())
            assert shown() == GBK.decode("gbk"), "Escape closed the file"
            press("Change Encoding")
            wait("the list", choices)
            # GB18030 comes after GBK, and Big5 after it.
            # The repeats of Return are not for the text, which can be edited.
            x("key", "Down", "Down", "keydown", "Return", "sleep", 1, "keyup", "Return")
            wait("the chosen encoding", lambda: shown() == GBK.decode("big5"))
            assert not choices() and in_text()

            # Another encoding needs nothing from the host.
            x("key", F5)
            wait("the detected encoding", lambda: "中文编码" in shown())
            wait("no helper", lambda: helpers() == 0)
            asked = front.files
            press("Change Encoding")
            press("UTF-16BE", Atspi.Role.TOGGLE_BUTTON)
            wrong = GBK.decode("utf-16-be")
            wait("wrong text", lambda: shown() == wrong)
            press("Change Encoding")
            press("UTF-8", Atspi.Role.TOGGLE_BUTTON)
            shows("Cannot decode as UTF-8.")
            assert shown() == wrong
            assert front.files == asked
            x("key", F5)
            wait("GBK again", lambda: "中文编码" in shown())

            pictures(wid)
            drawing_follows_its_source(front)
            # Nothing runs on the host while nobody asks.
            wait("no helper", lambda: helpers() == 0)

            # A folder that closes during a refresh stays closed.
            front.mode = "slow"
            x("key", F5)
            wait("a waiting helper", lambda: helpers() == 1)
            row("src").do_action(0)
            wait("closed", lambda: find(ROW, "main.rs") is None)
            front.mode = None
            wait("refreshed", lambda: helpers() == 0)
            sleep(0.5)
            assert find(ROW, "main.rs") is None
            # Escape stops a load, and so does hiding the view.
            front.mode = "slow"
            row("empty").do_action(0)
            wait("a waiting helper", lambda: helpers() == 1)
            x("key", "Escape")
            wait("stopped", lambda: helpers() == 0)
            row("empty").do_action(0)
            wait("a waiting helper", lambda: helpers() == 1)
            x("key", "ctrl+shift+b")
            wait("hidden", lambda: find(ROW, "only-here") is None)
            wait("nothing loads while hidden", lambda: helpers() == 0)
            front.mode = None
            (HOST / "came-later").touch()
            show(wid)
            row("came-later")

            front.mode = "slow"
            row("src").do_action(0)
            wait("a waiting helper", lambda: helpers() == 1)
            x("key", "ctrl+shift+w")
            wait("the view and its helper end", lambda: helpers() == 0)
            assert find(ROW, "only-here") is None
            # Close the local Files that was behind it.
            x("key", "ctrl+shift+b", "ctrl+shift+w")
            title(wid, "Session 1 · workstation")
            front.mode = "old"
            show(wid)
            shows("GladTerm on workstation is too old for this.")
            front.mode = None
            press("Refresh    F5")
            row("src").do_action(0)
            row("main.rs").do_action(0)
            shows("the text of the host")

            front.mode = "slow"
            row("empty").do_action(0)
            shows("The folder on workstation does not respond.")
            row("main.rs")
            front.mode = None
            press("Parent folder")
            wait("the project in its folder", lambda: focused(find(ROW, "app")))
            shows(f"workstation:{SHOP.parent}")
            show(wid)
            row("src").do_action(0)
            row("main.rs").do_action(0)
            shows("the text of the host")
            # Another project takes the place of this one.
            x("key", "ctrl+shift+b")
            wait("hidden", lambda: find(ROW, "only-here") is None)
            HOST.rename(HOST.parent / "old")
            app("app", "the text of another project")
            # Only the user can accept it, not the return of the view.
            x("key", "ctrl+shift+w")
            row("only-here")
            shows(f"The folder {SHOP} no longer exists.")
            shows("the text of the host")
            row("main.rs").do_action(0)
            shows(f"The folder {SHOP} no longer exists.")
            assert "the text of another project" not in everything()
            press("Refresh    F5")
            wait("the other project", lambda: find(ROW, "only-here") is None)
            row("src").do_action(0)
            row("main.rs").do_action(0)
            shows("the text of another project")
            press("Changes", TOGGLE)
            shows("This folder is not in a Git repository.")
            press("Files", TOGGLE)
            front.text("the text of the host")
            row("main.rs").do_action(0)
            shows("the text of the host")
            os.kill(int(ssh_pid.read_text()), signal.SIGKILL)
        # What was read stays, and nothing dials by itself.
        front.files = 0
        row("empty").do_action(0)
        shows("Disconnected. Restore the connection")
        shows("the text of the host")
        assert front.files == 0
        # The terminal took the keyboard when it went offline.
        row("main.rs").do_action(0)
        sleep(1)
        shows("the text of the host")
        assert front.files == 0
        front.text("the new text")
        x("key", F5)
        with accept():
            shows("the new text")
            assert "the text of the host" not in everything()
            # A window has one view of a host, also after a move.
            [here] = [w["window"] for w in cli("window", "list")["windows"]]
            [first] = views(here)
            cli("dock", "move", first, "window", "--focus")
            [there] = [
                w["window"]
                for w in cli("window", "list")["windows"]
                if w["window"] != here
            ]
            assert views(there) == [first] and not views(here)
            x("windowfocus", "--sync", wid)
            # The terminal has its own F5 and uses the same tunnel.
            wait("offline terminal", lambda: find(BUTTON, "Reconnect"))
            x("key", F5)
            wait("terminal is back", lambda: not find(BUTTON, "Reconnect"))
            show(wid)
            [second] = wait("a view here again", lambda: views(here))
            move = ["dock", "move", second, "right", "--to-window", str(there)]
            move += ["--window", str(here), "--focus"]
            refused = sp.run(
                [CLI[0], *move], check=False, timeout=30, capture_output=True, text=True
            )
            assert "already open there" in refused.stderr, refused
            assert views(there) == [first] and views(here) == [second], refused
            # The command that leaves the host takes the view along.
            for number, terminals in ((there, 0), (here, 1)):
                leave = ["host", "disconnect", "workstation", "--window", str(number)]
                assert cli(*leave)["detached"] == terminals
            wait("views gone", lambda: find(ROW, "src") is None)
            wait("no helper", lambda: helpers() == 0)
    assert (SHOP / "src/main.rs").read_text() == "the text of this computer\n"
    print("Files of an SSH host: tree, text, links, Git, old and slow hosts, reconnect OK")


def main(run=exercise):
    (SHOP / "src").mkdir(parents=True)
    (SHOP / "src/main.rs").write_text("the text of this computer\n")
    host = app("app", "the text of the host")
    long = "".join(f"line {i}\n" for i in range(1, LINES + 1))
    (host / "long.txt").write_text(long)
    (host / "small.py").write_text("def one():\n    return 'one two'\n\n\none()\n")
    (host / "small.py").chmod(0o444)
    (host / "gbk.txt").write_bytes(GBK)
    (host / "other-gbk.txt").write_bytes(OTHER)
    (host / "long-gbk.txt").write_bytes(GBK * 2000)
    # Its first 256 KiB look like ASCII, and the zero at the end like no text.
    (host / "utf16.txt").write_bytes(("漢" * (128 << 10) + "A").encode("utf-16-le"))
    (host / "only-here").touch()
    (host / "data.bin").write_bytes(b"\x7fELF" + bytes(4092))
    # Noise does not shrink, so this one comes in many parts.
    noise = Image.frombytes("RGB", (900, 700), os.urandom(900 * 700 * 3))
    noise.paste((255, 0, 200), (150, 100, 750, 600))
    noise.save(host / "photo.png")
    whole = (host / "photo.png").read_bytes()
    assert len(whole) > 700_000
    (host / "cut.png").write_bytes(whole[:300_000])
    with (host / "huge.png").open("wb") as huge:
        huge.write(whole)
        huge.truncate(9 << 20)
    (host / "drawing.svg").write_text(DRAWING)
    # The drawing names a file of this computer. It must not appear.
    (SHOP / "secret.png").write_bytes(whole)
    os.mkfifo(host / "pipe")
    (host / "way-out").symlink_to("/etc/passwd")
    repository(host, "the host")
    repository(SHOP, "this computer")
    trap = HOME / "trap"
    trap.write_text(f"#!/bin/sh\ntouch {HOME}/ran\n")
    trap.chmod(0o700)
    for name in ("core.fsmonitor", "diff.external", "core.pager"):
        git(host, "config", name, trap)
    front = Front(HOME / "front/control")
    front.text = lambda text: (host / "src/main.rs").write_text(f"{text}\n")
    with connected(HOME / "front/control") as (accept, ssh_pid):
        run(front, accept, ssh_pid)


@contextlib.contextmanager
def connected(path):
    """A host with one terminal, whose service is behind this socket."""
    config = HOME / ".config/gladterm"
    keep_sessions()
    (config / "hosts.json").write_text(
        f'[{{"target": "workstation", "socket": "{path}"}}]'
    )
    (config / "hosts.json").chmod(0o600)
    # The project of the host lies where this computer has another one.
    command = ["bwrap", "--dev-bind", "/", "/", "--bind", HOST.parent, SHOP.parent]
    env = {"HOME": str(HOME), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
    with (
        sp.Popen([*command, *CLI, "serve"], env=env, cwd=HOME) as service,
        local_service() as local,
        isolated_server(path) as (ssh_config, accept),
    ):
        try:
            wait_for_service(service, SOCKET)
            shell(local)
            with closing(Connection(SOCKET)) as api:
                api.call("spawn", argv=["/bin/bash"], cwd=str(SHOP), cols=80, rows=24)
            ssh_pid = HOME / "pid"
            ssh = HOME / "ssh"
            ssh.write_text(
                f"#!/bin/sh\necho $$ > {ssh_pid}\n"
                f'exec /usr/bin/ssh -F {shlex.quote(str(ssh_config))} "$@"\n'
            )
            ssh.chmod(0o700)
            os.environ["PATH"] = f"{HOME}:{os.environ['PATH']}"
            yield accept, ssh_pid
        except Exception:
            print(everything())
            raise
        finally:
            # bwrap ends with the daemon, but not the other way around.
            sp.run(["pkill", "-P", str(service.pid)], check=False)
            service.wait(10)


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
