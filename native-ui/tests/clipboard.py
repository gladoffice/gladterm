"""Exchange text and pictures with other X11 programs through a private clipboard."""

import io
import signal
import subprocess as sp
from contextlib import contextmanager
from time import monotonic, sleep

from cli import HOME, main
from editor import clipboard, keys, set_clipboard
from flow import wait
from PIL import Image

TEXT = HOME / "text.txt"
UTF8 = ("text/plain;charset=utf-8",)
# Offers cells as a spreadsheet does, with the picture first.
CELLS = """
import sys
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk

def get(_, selection, info, time):
    data = open(sys.argv[1], "rb").read() if info else b"one\\ttwo"
    selection.set(selection.get_target(), 8, data)

board = Gdk.SELECTION_CLIPBOARD
window = Gtk.Invisible()
window.connect("selection-get", get)
for number, name in ((1, "image/png"), (0, "UTF8_STRING")):
    Gtk.selection_add_target(window, board, Gdk.Atom.intern(name, False), number)
assert Gtk.selection_owner_set(window, board, Gdk.CURRENT_TIME)
print("ready", flush=True)
Gtk.main()
"""


def taken(target):
    command = ["xclip", "-selection", "clipboard", "-o", "-t", target]
    return sp.run(command, capture_output=True, check=False, timeout=15).stdout


@contextmanager
def program(*command, **options):
    with sp.Popen(command, stdin=sp.PIPE, stdout=sp.PIPE, **options) as running:
        try:
            yield running
        finally:
            running.kill()


def pictures(cli):
    """A copied picture reaches other programs, and nobody gets an empty text."""
    cli.json("screenshot", "window", HOME / "window.png", "--copy")
    picture = wait("copied picture", lambda: taken("image/png"))
    assert Image.open(io.BytesIO(picture)).size[0] > 500
    names = taken("TARGETS").decode().split()
    assert "image/png" in names and "UTF8_STRING" not in names, names


def text_names():
    """Every name of UTF-8 that the clipboard lists returns the text."""
    set_clipboard("unchanged")
    keys("ctrl+a", "ctrl+c")
    wait("copied text", lambda: clipboard() == "声音 one\n")
    names = taken("TARGETS").decode().split()
    names = [n for n in names if n.lower() in ("utf8_string", *UTF8)]
    assert len(names) == 3, names
    for name in names:
        assert taken(name).decode() == "声音 one\n", name


def cells():
    """Text wins over the picture of the same cells."""
    with program("/usr/bin/python3", "-c", CELLS, str(HOME / "window.png")) as source:
        assert source.stdout.readline() == b"ready\n"
        keys("ctrl+a", "ctrl+v", "ctrl+s")
        wait("pasted cells", lambda: TEXT.read_text() == "one\ttwo")


def frozen():
    """A program that no longer answers holds the window for one time limit."""
    with program("xclip", "-selection", "clipboard", "-i", "-quiet") as owner:
        owner.stdin.write(b"never")
        owner.stdin.close()
        wait("owner of the clipboard", lambda: taken("UTF8_STRING") == b"never")
        owner.send_signal(signal.SIGSTOP)
        start = monotonic()
        keys("ctrl+End", "ctrl+v", "z", "ctrl+s")
        wait("typing after the paste", lambda: TEXT.read_text().endswith("z"))
        assert monotonic() - start < 9, monotonic() - start


def exercise(cli):
    pictures(cli)
    TEXT.write_text("声音 one\n")
    cli.json("file", "open", TEXT, "--focus")
    sleep(0.5)
    text_names()
    cells()
    frozen()


if __name__ == "__main__":
    main(exercise)
    print("Pictures and text reached other programs, and a frozen one held up little.")
