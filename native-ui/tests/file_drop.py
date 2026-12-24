"""Drop files from another X11 program with a real GTK drag source."""

import subprocess as sp
from time import sleep

from builtin_views import file_row
from cli import HOME, main
from flow import ROOT, count, drag, screen, wait, x

ACCENT = (102, 204, 255)
WORK = HOME.resolve() / "work"
URIS = HOME / "uris"
SOURCE = """
import sys
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk

def data(_, context, selection, info, time):
    selection.set(selection.get_target(), 8, open(sys.argv[1], "rb").read())

box = Gtk.EventBox()
targets = [Gtk.TargetEntry.new(t, 0, 0) for t in ("text/plain", "text/uri-list")]
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, targets, Gdk.DragAction.COPY)
box.connect("drag-data-get", data)
window = Gtk.Window(title="Drag source")
window.set_default_size(200, 200)
window.move(1200, 300)
window.add(box)
window.show_all()
Gtk.main()
"""
# Reports every pointer motion until the file `plain` exists.
PROGRAM = r"""
stty raw -echo
printf '\033[?1003h\033[?1006hready'
(
    while [ ! -e plain ]; do sleep 0.1; done
    printf '\033[?1003l\033[?1006l'
) &
exec cat >> received
"""


def carry(uris, at, *, back=False, name=None):
    """Drag to a place and release there, or outside the window again."""
    URIS.write_bytes("".join(f"{uri}\r\n" for uri in uris).encode())
    x("mousemove", 1300, 400, "mousedown", 1, "sleep", 0.1)
    for left in (1290, 1270, 1240, 1000):
        x("mousemove", left, 420, "sleep", 0.05)
    left, top = at
    for step in (30, 10, 5, 0):
        x("mousemove", left + step, top + step, "sleep", 0.12)
    if name:
        wait(name, lambda: count(ACCENT, (0, 0, 940, 866)) > 1000)
        sleep(0.3)
        screen().save(ROOT / f"native-ui/target/{name}.png")
    if back:
        x("mousemove", 1000, 500, "sleep", 0.2, "mousemove", 1300, 400, "sleep", 0.2)
    x("mouseup", 1)
    # GTK shows a canceled drag flying back before it starts another one.
    sleep(1.2 if back else 0.3)


def exercise(cli):
    (WORK / "folder").mkdir(parents=True)
    first, second, third = (WORK / n for n in ("a b.txt", "c.txt", "d.md"))
    # A name like a remote path stays a local file.
    remote = WORK / "user@host.example:etc"
    inside = WORK / "folder/inside.txt"
    for path in (first, second, third, remote, inside):
        path.write_text(f"text of {path.name}\n")
    many = [WORK / f"many-{i:02}.txt" for i in range(23)]
    for path in many:
        path.write_text("x\n")

    terminal = cli.json(
        "tab", "new", "--directory", HOME, "--focus", "--", "sh", "-c", PROGRAM
    )
    received = HOME / "received"
    wait("program", received.exists)
    sleep(0.5)

    def documents():
        return cli.json("editor", "list")["documents"]

    def opened(*paths):
        found = [d["path"] for d in documents()]
        return all(str(path) in found for path in paths)

    def unsaved(path):
        return any(d["path"] == str(path) and d["unsaved"] for d in documents())

    def current():
        return next((d["path"] for d in documents() if d["current"]), None)

    x("mousemove", 1300, 400)
    sleep(0.3)
    received.write_bytes(b"")
    x("key", "Escape")  # The last input before the drag comes from the keyboard.
    wait("key in the terminal", lambda: received.read_bytes() == b"\x1b")
    before = received.read_bytes()

    # Over a program that asks for every motion, and out again.
    carry([first.as_uri()], (300, 400), back=True, name="drop-terminal")
    assert received.read_bytes() == before, received.read_bytes()
    assert documents() == []
    # Neither text nor a file of another computer is a drop.
    for uri in ("plain text", "file://host.example/etc/hostname"):
        carry([uri], (300, 400), back=True)
    assert received.read_bytes() == before, received.read_bytes()
    (HOME / "plain").touch()
    sleep(0.4)

    # A file on a terminal. The keyboard goes to its document.
    carry([first.as_uri()], (300, 400))
    wait("file from the terminal", lambda: current() == str(first))
    x("key", "ctrl+End")
    x("type", "unsaved")
    wait("unsaved text", lambda: unsaved(first))

    # On that Editor, and the open file again on the terminal.
    # The way there crosses its text and must not select any of it.
    carry([second.as_uri()], (650, 150), name="drop-editor")
    wait("file on the Editor", lambda: current() == str(second))
    assert unsaved(first)
    selected = [d["selected"] for d in documents() if d["path"] == str(first)]
    assert selected == [0], selected
    cli.json("editor", "show", second, "--focus")
    carry([first.as_uri()], (200, 400))
    wait("open document in front", lambda: current() == str(first))
    assert unsaved(first)
    assert first.read_text() == "text of a b.txt\n"

    # Two files, one of them with a name like a remote path.
    carry([third.as_uri(), remote.as_uri()], (200, 400))
    wait("two files", lambda: opened(first, second, third, remote))

    # A folder with a file. Files shows the folder, Editor the file.
    carry([(WORK / "folder").as_uri(), second.as_uri()], (200, 400))
    wait("folder and file", lambda: current() == str(second))

    def folders():
        return [v["folder"] for v in cli.json("file", "views")["views"]]

    wait("folder in Files", lambda: folders() == [str(WORK / "folder")])
    sleep(0.5)

    # An entry of Files on the Editor opens there and does not move.
    drag(142, file_row(0), 750, 500)
    wait("entry on the Editor", lambda: current() == str(inside))
    assert inside.exists()

    carry([(WORK / "folder").as_uri()], (400, 400), back=True, name="drop-folder")
    # More than 4 KiB of names, and more files than open at once.
    carry([path.as_uri() + "?" + "x" * 200 for path in many], (400, 400))
    wait("the first files", lambda: opened(*many[:20]))
    assert not opened(many[20])
    screen().save(ROOT / "native-ui/target/drop-many.png")

    assert received.read_bytes() == before, received.read_bytes()
    assert {p.name for p in WORK.iterdir()} == {
        "folder",
        *(p.name for p in (first, second, third, remote, *many)),
    }
    cli.json("editor", "revert", first, "--discard")
    cli.api.call("close", id=terminal["session"])


def checked(cli):
    try:
        exercise(cli)
    except Exception:
        screen().save(ROOT / "native-ui/target/failed-file-drop.png")
        raise


if __name__ == "__main__":
    with sp.Popen(["/usr/bin/python3", "-c", SOURCE, str(URIS)]) as source:
        try:
            x("search", "--sync", "--onlyvisible", "--name", "Drag source")
            main(checked)
        finally:
            source.terminate()
    print("Files and folders opened from a real drag. The terminal received nothing.")
