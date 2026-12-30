"""A screen reader hears how far one step of the player of a Live Photo goes."""

import shutil

import gi
from accessibility import accessibility_bus, descendants
from cli import HOME, main
from flow import ROOT, wait
from PIL import Image

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def slider():
    while GLib.MainContext.default().iteration(False):
        pass
    # A repaint can remove a node while this reads it.
    try:
        for node in descendants(Atspi.get_desktop(0)):
            if (node.get_role(), node.get_name()) == (Atspi.Role.SLIDER, "Position"):
                return node
    except GLib.Error:
        pass
    return None


def exercise(cli):
    photo = HOME / "IMG_1.JPG"
    Image.new("RGB", (600, 600), "green").save(photo)
    shutil.copy(ROOT / "native-ui/tests/data/live.mov", photo.with_suffix(".MOV"))
    cli.json("file", "open", photo, "--focus")
    wait("the video", lambda: cli.json("editor", "show").get("sound"))
    cli.json("editor", "play", "--at", 1)
    cli.json("editor", "pause")
    found = wait("the slider", slider)
    step = Atspi.Value.get_minimum_increment(found)
    assert step == 0.5, step


if __name__ == "__main__":
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
    print("The slider of a Live Photo announces its own step.")
