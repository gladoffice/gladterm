"""Commands reach an Editor while a mouse button is held in it."""

import json
import subprocess as sp
from time import sleep

import gi
from accessibility import accessibility_bus, descendants
from bars import named
from cli import APP, FAILED, HOME, TIMEOUT, main
from flow import count, drag, wait, x
from image_edit import BASE, RED, bounds
from PIL import Image

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

WORK = HOME / "work"
# All of the window below its tabs.
PANES = (0, 90, 1000, 880)


def center(node):
    try:
        box = Atspi.Component.get_extents(node, Atspi.CoordType.SCREEN)
    except GLib.Error:
        return None  # The window drew a new one meanwhile. Look again.
    return box.x + box.width // 2, box.y + box.height // 2


def save_button():
    names = dict(named((Atspi.Role.BUTTON,)))
    return "Save" in names and center(names["Save"])


def close_button(file):
    for name, tab in named((Atspi.Role.PAGE_TAB,)):
        if name == file.name:
            for node in descendants(tab):
                if node.get_name() == "Close":
                    return center(node)
    return None


def texts(cli):
    """A press ends with the document that it began with."""
    a, b, c = files = [WORK / f"{name}.txt" for name in "abc"]
    for file in files:
        file.write_text("old\n")
        cli.json("file", "open", file, "--keep")
        cli.json("editor", "insert", "new ", "--line", 1, "--file", file)

    def opened():
        return [d["path"] for d in cli.json("editor", "list")["documents"]]

    cli.json("editor", "show", a)
    save = wait("Save", save_button)
    x("mousemove", *save, "mousedown", 1, "sleep", 0.2)
    cli.json("editor", "show", b)
    x("sleep", 0.5, "mouseup", 1, "sleep", 0.5)
    assert [file.read_text() for file in files] == ["old\n"] * 3
    x("mousemove", *wait("Save of b", save_button), "click", 1)
    wait("only b saved", lambda: b.read_text() == "new old\n")
    assert a.read_text() == c.read_text() == "old\n"

    for file in files:
        cli.json("editor", "save", file)
    cli.json("editor", "show", c)
    assert opened() == list(map(str, files))
    x("mousemove", *wait("Close of b", lambda: close_button(b)))
    x("mousedown", 1, "sleep", 0.2)
    cli.text("editor", "close", a)
    x("sleep", 0.5, "mouseup", 1, "sleep", 0.5)
    assert opened() == [str(b), str(c)], opened()
    x("mousemove", *wait("Close of b", lambda: close_button(b)), "click", 1)
    wait("only b closed", lambda: opened() == [str(c)])


def pictures(cli):
    """No command drops a stroke that is still held."""
    file, other = WORK / "a.png", WORK / "c.txt"
    Image.new("RGB", (240, 160), BASE).save(file)

    def leave():
        """Commands do not show another document under the keyboard."""
        cli.text("pane", "focus", "--pane", cli.active())

    leave()
    first = str(cli.json("file", "open", file, "--keep")["view"])
    wait("picture", lambda: bounds(PANES))

    def edit():
        leave()
        document = cli.json("editor", "picture", file, "--view", first)
        assert document["shows"] == "picture", document

        def tools():
            """The red of the colors. A stroke in the picture is red too."""
            box = bounds(PANES)
            return box and count(RED, (*PANES[:3], box[1])) > 40

        wait("tools", tools)
        x0, y0, x1, _ = wait("picture below the tools", lambda: bounds(PANES))
        scale = (x1 - x0) / 240
        return lambda left, top: (round(x0 + left * scale), round(y0 + top * scale))

    def hold(top):
        x("mousemove", *spot(30, top), "mousedown", 1)
        for left in (80, 130):
            x("mousemove", *spot(left, top), "sleep", 0.2)

    def stroke(top):
        image = Image.open(file).convert("RGB")
        return image.getpixel((80, top)) != BASE

    # The first stroke, before anything else changed the picture.
    spot = edit()
    hold(40)
    cli.json("editor", "save", file, "--view", first)
    x("mouseup", 1)
    assert stroke(40)

    # Another Editor does not know about the stroke.
    spot = edit()
    drag(*spot(30, 80), *spot(130, 80))
    name = cli.json("dock", "new", "editor", "--to", "left")["name"]
    second = name.rsplit(":", 1)[-1]
    cli.json("file", "open", file, "--keep", "--view", second)
    shows = lambda: cli.json("editor", "show", file, "--view", second)["shows"]
    wait("the drawing in both", lambda: shows() == "picture")
    cli.json("dock", "show", f"editor:{first}")
    wait("the first Editor", lambda: count(RED, PANES) > 40)
    x("sleep", 0.5)
    before = file.read_bytes()
    hold(120)
    message = cli.fails(FAILED, "editor", "save", file, "--view", second)
    assert "Another Editor" in message, message
    assert file.read_bytes() == before
    x("mouseup", 1, "sleep", 0.3)
    cli.json("editor", "save", file, "--view", second)
    assert stroke(80) and stroke(120)
    cli.text("dock", "hide", name)
    leave()

    # A picture that has to leave before its editor is ready is no success.
    large = WORK / "large.png"
    Image.effect_noise((4000, 4000), 90).convert("RGB").quantize(64).save(large)
    cli.json("file", "open", large, "--keep")
    for delay in (0.05, 0.15, 0.3):
        cli.json("editor", "show", large)
        command = [APP, "editor", "picture", large, "--json"]
        pipes = {"stdout": sp.PIPE, "stderr": sp.PIPE, "text": True}
        with sp.Popen(command, **pipes) as late:
            sleep(delay)
            cli.json("editor", "show", other)
            out, error = late.communicate(timeout=30)
        if late.returncode == 0:
            assert json.loads(out)["shows"] == "picture", out
            break
        # A slow computer can still load it when the command stops waiting.
        assert late.returncode in (FAILED, TIMEOUT), (late.returncode, error)


def exercise(cli):
    WORK.mkdir()
    texts(cli)
    pictures(cli)


if __name__ == "__main__":
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
    print("Presses stay with their document, and no command drops a stroke.")
