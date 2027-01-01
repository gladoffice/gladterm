"""Drop files from another X11 program with a real GTK drag source."""

import subprocess as sp
from time import sleep

import classic
from builtin_views import file_row
from cli import HOME, main
from flow import ROOT, count, drag, screen, wait, x

ACCENT = classic.ACCENT
WORK = HOME.resolve() / "work"
URIS = HOME / "uris"
SOURCE = """
import sys
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk

def data(_, context, selection, info, time):
    uris = open(sys.argv[1], "rb").read()
    if not uris:
        return  # GTK refuses the request.
    if selection.get_target().name() == "text/plain":
        uris = uris.replace(b"file://", b"")
    selection.set(selection.get_target(), 8, uris)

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


def carry(uris, at, *, back=False, name=None, clear=None):
    """Drag to a place and release there, or outside the window again.

    With `clear`, this part of the window has no highlight before the release.
    """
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
        if clear:
            assert count(ACCENT, clear) < 50, name
    if back:
        x("mousemove", 1000, 500, "sleep", 0.2, "mousemove", 1300, 400, "sleep", 0.2)
    x("mouseup", 1)
    # GTK shows a canceled drag flying back before it starts another one.
    sleep(1.2 if back else 0.3)


def exercise(cli):
    (WORK / "folder").mkdir(parents=True)
    (WORK / "other").mkdir()
    (WORK / "other/link").symlink_to(WORK / "folder")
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

    def shown(path):
        """The visible Editor with this file in front."""
        return next(
            (
                d["view"]
                for d in documents()
                if d["current"] and d["visible"] and d["path"] == str(path)
            ),
            None,
        )

    def held(view):
        return [d["path"] for d in documents() if d["view"] == view]

    def views(kind, *args):
        found = cli.json("dock", "list", *args)["views"]
        return {v["view"]: v for v in found if v["name"].startswith(f"{kind}:")}

    def tabs():
        return cli.json("tab", "list")["tabs"]

    def active():
        return next(tab for tab in tabs() if tab["active"])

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
    (HOME / "plain").touch()
    sleep(0.4)
    # Neither text nor a file of another computer is a drop.
    places = tabs()
    for uri in ("plain text", "file://host.example/etc/hostname"):
        carry([uri], (300, 400))
        sleep(0.9)  # GTK shows the refused drag flying back.
    assert received.read_bytes() == before, received.read_bytes()
    assert documents() == [] and not views("files") and tabs() == places

    # The left edge of a terminal. The keyboard goes to the document.
    carry([first.as_uri()], (60, 420), name="drop-edge", clear=(480, 300, 930, 850))
    left = wait("file beside the terminal", lambda: shown(first))
    (editor,) = views("editor").values()
    assert editor["place"] == "tab" and editor["stack"] == [f"editor:{left}"], editor
    assert len(active()["panes"]) == 2, active()
    pane = next(p for p in active()["panes"] if p != editor["pane"])
    x("key", "ctrl+End")
    x("type", "unsaved")
    wait("unsaved text", lambda: unsaved(first))

    # A drag that refuses to tell its files does not bring back the last ones.
    carry([], (706, 470))
    sleep(0.5)
    assert held(left) == [str(first)] and len(views("editor")) == 1

    # The center of that Editor. The way there crosses its text and must not
    # select any of it.
    carry([second.as_uri()], (233, 480), name="drop-editor", clear=(480, 300, 930, 850))
    wait("file on the Editor", lambda: shown(second) == left)
    assert held(left) == [str(first), str(second)] and unsaved(first)
    selected = [d["selected"] for d in documents() if d["path"] == str(first)]
    assert selected == [0], selected

    # The center of the terminal stacks a second Editor, which shares the edits.
    carry([first.as_uri()], (706, 470), name="drop-center", clear=(5, 300, 460, 850))
    stacked = wait("file over the terminal", lambda: shown(first))
    assert stacked != left
    stack = views("editor")[stacked]["stack"]
    assert stack == [str(pane), f"editor:{stacked}"], stack
    wait(
        "shared edits",
        lambda: (
            [d["unsaved"] for d in documents() if d["path"] == str(first)]
            == [True, True]
        ),
    )
    assert first.read_text() == "text of a b.txt\n"

    # New tab, with two files. One has a name like a remote path.
    assert [tab["active"] for tab in tabs()] == [False, True]
    carry([third.as_uri(), remote.as_uri()], (399, 26), name="drop-new-tab")
    view = wait("new tab", lambda: shown(remote))
    assert held(view) == [str(third), str(remote)]
    assert [tab["active"] for tab in tabs()] == [False, False, True]

    # New window, with a file and a folder.
    carry(
        [(WORK / "other").as_uri(), second.as_uri()], (641, 26), name="drop-new-window"
    )

    def another():
        found = [w["window"] for w in cli.json("window", "list")["windows"]]
        return next((number for number in found if number != cli.window), None)

    window = ("--window", wait("new window", another))
    wait("Editor in the new window", lambda: views("editor", *window))
    wait(
        "folder in the new window",
        lambda: (
            [v["path"] for v in views("files", *window).values()]
            == [str(WORK / "other")]
        ),
    )
    (editor,) = views("editor", *window).values()
    assert editor["path"] == str(second) and editor["place"] == "tab", editor
    cli.text("window", "close", *window)
    wait("closed window", lambda: another() is None)
    assert len(tabs()) == 3 and not views("files")

    # Between the first two tabs.
    carry([second.as_uri()], (205, 28))
    wait("tab between the others", lambda: len(tabs()) == 4 and shown(second))
    assert active()["tab"] == 2, tabs()

    # The right edge of an Editor, with a folder.
    carry(
        [(WORK / "folder").as_uri()],
        (880, 480),
        name="drop-folder",
        clear=(5, 300, 460, 850),
    )

    def folders():
        return [v["folder"] for v in cli.json("file", "views")["views"]]

    wait("folder in Files", lambda: folders() == [str(WORK / "folder")])
    (files,) = views("files").values()
    assert files["place"] == "tab" and files["stack"] == [files["name"]], files
    assert files["tab"] == 2 and len(active()["panes"]) == 2
    sleep(0.5)

    # An entry of Files on the Editor opens there and does not move.
    drag(615, file_row(0), 233, 480)
    wait("entry on the Editor", lambda: shown(inside))
    assert inside.exists()

    # A folder with a file. The open Files shows the folder, Editor the file.
    carry([(WORK / "other").as_uri(), second.as_uri()], (233, 480))
    wait("folder and file", lambda: folders() == [str(WORK / "other")])
    assert shown(second) and len(active()["panes"]) == 2

    # A file below a link to a folder opens as the file in the folder itself.
    linked = WORK / "other/link/inside.txt"
    carry([linked.as_uri()], (233, 480))
    wait("file below the link", lambda: shown(inside))
    assert not opened(linked)

    # A link to a folder, dragged out of Files, opens as this folder.
    drag(615, file_row(0), 233, 480)
    wait(
        "folder behind the link",
        lambda: sorted(folders()) == [str(WORK / "folder"), str(WORK / "other")],
    )

    # More than 4 KiB of names, and more files than open at once.
    carry([path.as_uri() + "?" + "x" * 200 for path in many], (233, 480))
    wait("the first files", lambda: opened(*many[:20]))
    assert not opened(many[20])
    screen().save(ROOT / "native-ui/target/drop-many.png")

    # The notice about the limit lies over the right pane and takes no drop away.
    carry([third.as_uri()], (800, 84), name="drop-notice", clear=(5, 300, 460, 850))
    view = wait("file dropped on the notice", lambda: shown(third))
    assert views("editor")[view]["stack"] == [files["name"], f"editor:{view}"]

    assert received.read_bytes() == before, received.read_bytes()
    assert {p.name for p in WORK.iterdir()} == {
        "folder",
        "other",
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
    print("Files and folders opened where a real drag ended. The terminal got nothing.")
