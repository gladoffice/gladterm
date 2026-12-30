"""Drag entries of Files to another X11 program, a real GTK drop target."""

import json
import subprocess as sp
import unittest
from pathlib import Path
from time import sleep
from urllib.parse import unquote

from builtin_views import ProjectDesktop, file_row, file_visible
from editor import keys
from file_moves import confirm_move, move_dialog
from flow import click, wait, x

# The upper half takes copies and moves, the lower half only moves.
COPIES = (1300, 350)
MOVES = (1300, 450)
TARGET = """
import json
import sys
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk

def log(event, context, text=""):
    with open(sys.argv[1], "a") as out:
        print(json.dumps([event, int(context.get_actions()), text]), file=out)

def received(_, context, x, y, data, info, time):
    log("drop", context, data.get_data().decode())

column = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, homogeneous=True)
targets = [Gtk.TargetEntry.new("text/uri-list", 0, 0)]
copy, move = Gdk.DragAction.COPY, Gdk.DragAction.MOVE
for name, actions in (("copies", copy | move), ("moves", move)):
    box = Gtk.EventBox()
    box.drag_dest_set(Gtk.DestDefaults.ALL, targets, actions)
    # GTK otherwise refuses an action without a signal.
    box.drag_dest_set_track_motion(True)
    box.connect("drag-motion", lambda _, context, *rest, name=name: log(name, context))
    box.connect("drag-leave", lambda _, context, time: log("leave", context))
    box.connect("drag-data-received", received)
    column.add(box)
window = Gtk.Window(title="Drag target")
window.set_default_size(200, 200)
window.move(1200, 300)
window.add(column)
window.show_all()
Gtk.main()
"""


def move(*points):
    for point in points:
        x("mousemove", *point, "sleep", 0.06)


class FileDragOut(ProjectDesktop):
    def setUp(self):
        super().setUp()
        self.log = Path.home() / "drag-target"
        self.addCleanup(self.log.unlink, missing_ok=True)
        command = ["/usr/bin/python3", "-c", TARGET, str(self.log)]
        target = self.enterContext(sp.Popen(command))
        self.addCleanup(target.terminate)
        x("search", "--sync", "--onlyvisible", "--name", "Drag target")

    def events(self, name):
        lines = self.log.read_text().splitlines() if self.log.exists() else []
        found = [json.loads(line) for line in lines]
        # GTK numbers the copy action 2. Nothing else is ever offered.
        self.assertTrue(all(actions == 2 for _, actions, _ in found), found)
        return [text for event, _, text in found if event == name]

    def take(self, row):
        """Drag an entry to the right edge of the window."""
        self.log.unlink(missing_ok=True)
        y = file_row(row)
        x("mousemove", 92, y, "mousedown", 1, "sleep", 0.1)
        move((130, y), (400, 340), (900, 350))

    def carry(self, row, at, name):
        self.take(row)
        move((960, 350), (1150, 350), at)
        wait("target below the pointer", lambda: self.events(name))
        sleep(0.2)

    def dropped(self):
        (uris,) = wait("dropped files", lambda: self.events("drop"))
        self.assertTrue(uris.endswith("\r\n"))
        prefix = "file://"
        lines = uris.splitlines()
        self.assertTrue(all(line.startswith(prefix) for line in lines), lines)
        return [Path(unquote(line.removeprefix(prefix))) for line in lines]

    def test_other_programs_get_copies_and_files_keep_their_place(self):
        odd = Path('src/odd 100% #1 中文 "it\'s".txt')
        odd.write_text("odd\n")
        vault = Path("vault")
        vault.mkdir()
        source, binary, odd = (
            path.resolve() for path in (self.source, Path("src/z.bin"), odd)
        )
        with self.project_window():
            wait("vault at end", lambda: file_visible(4))
            keys("Down", "shift+Down")
            sleep(0.3)
            self.carry(1, COPIES, "copies")
            x("mouseup", 1)
            self.assertEqual(self.dropped(), [source, odd])

            # A folder, which is not part of the selection.
            self.carry(0, COPIES, "copies")
            x("mouseup", 1)
            self.assertEqual(self.dropped(), [source.parent])

            # Escape ends the drag. The later release drops nothing.
            self.carry(3, COPIES, "copies")
            keys("Escape")
            wait("canceled drag", lambda: self.events("leave"))
            x("mouseup", 1)
            sleep(0.5)
            self.assertEqual(self.events("drop"), [])

            # A target that can only move files gets none.
            self.carry(3, MOVES, "moves")
            x("mouseup", 1)
            wait("refused drag", lambda: self.events("leave"))
            sleep(0.5)
            self.assertEqual(self.events("drop"), [])
            self.assertTrue(source.exists() and odd.exists() and binary.exists())

            # A file that is gone when the drag leaves the window is left out.
            self.take(1)
            odd.unlink()
            move((960, 350), (1150, 350), COPIES)
            wait("target below the pointer", lambda: self.events("copies"))
            x("mouseup", 1)
            self.assertEqual(self.dropped(), [source])
            wait("odd name gone", lambda: not file_visible(4))

            # A drag that comes back is a move inside Files again, with its question.
            self.carry(2, COPIES, "copies")
            y = file_row(3)
            move((1150, 350), (960, 350), (900, 350), (400, y), (130, y), (92, y))
            wait("target left", lambda: self.events("leave"))
            sleep(0.3)
            x("mouseup", 1)
            wait("question before the move", move_dialog)
            self.assertTrue(binary.exists())
            confirm_move()
            moved = vault.resolve() / binary.name
            wait("moved file", moved.exists)
            self.assertFalse(binary.exists())
            self.assertEqual(self.events("drop"), [])
            click(370, 340)


if __name__ == "__main__":
    unittest.main(verbosity=2)
