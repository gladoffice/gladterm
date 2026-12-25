"""gladterm screenshot in a real window."""

import os
import subprocess as sp
import sys

from cli import BASH, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import ROOT, focused, notifications_window, return_to_main, wait, x
from PIL import Image
from tools import BUS

SHOTS = HOME / "Pictures/GladTerm"
BLUE = (12, 58, 183)


def portal(folder):
    """A desktop portal on a private bus. Returns its processes."""
    folder.mkdir()
    config = folder / "bus.conf"
    config.write_text(BUS.format(folder))
    bus = sp.Popen(
        ["dbus-daemon", "--nofork", "--print-address", f"--config-file={config}"],
        stdout=sp.PIPE,
        text=True,
    )
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
    Image.effect_noise((60, 40), 80).convert("RGB").save(folder / "Shot 1.png")
    (folder / "answer").write_text("ok")
    service = sp.Popen(
        [sys.executable, ROOT / "native-ui/tests/fake_portal.py", folder]
    )
    query = "org.freedesktop.DBus.NameHasOwner"
    wait(
        "fake portal",
        lambda: (
            "true"
            in sp.check_output(
                [
                    *("dbus-send", "--session", "--print-reply"),
                    *("--dest=org.freedesktop.DBus", "/", query),
                    "string:org.freedesktop.portal.Desktop",
                ],
                text=True,
            )
        ),
    )
    return service, bus


def shows(shot, color):
    """Whether the saved picture has this color and the reported size."""
    with Image.open(shot["path"]) as picture:
        assert picture.format == "PNG"
        assert picture.size == (shot["width"], shot["height"]), shot
        return any(rgb == color for _, rgb in picture.getcolors(1 << 24))


def run(command):
    x("type", command)
    x("key", "Return")


def pictures(cli):
    pane = cli.active()
    red, green, blue = BLUE
    paint = f"printf '\\033[48;2;{red};{green};{blue}m%40s\\033[m\\n' ' '\n"
    (HOME / "paint").write_text(paint)
    run("sh paint")
    wait("blue", lambda: shows(cli.json("screenshot", "window"), BLUE))
    for shot in SHOTS.iterdir():
        shot.unlink()

    window = cli.json("screenshot", "window")
    assert window["path"].startswith(f"{SHOTS}/") and not window["copied"]
    assert window["scale"] >= 1
    terminal = cli.json("screenshot", "pane")
    assert shows(terminal, BLUE) and terminal["width"] <= window["width"]
    tab = cli.json("screenshot", "tab")
    assert shows(tab, BLUE) and tab["height"] < window["height"]

    # Never replace a file unless asked to.
    name = HOME / "shot.png"
    assert cli.json("screenshot", "pane", name)["path"] == str(name)
    before = name.read_bytes()
    assert "--replace" in cli.fails(FAILED, "screenshot", "window", name)
    assert name.read_bytes() == before
    cli.json("screenshot", "window", name, "--replace")
    assert name.read_bytes() != before
    cli.fails(USAGE, "screenshot", "pane", HOME / "shot.jpg")
    cli.fails(MISSING, "screenshot", "pane", HOME / "no/shot.png")
    cli.fails(MISSING, "screenshot", "pane", "--pane", 999)

    # The whole history is taller than the screen.
    run("seq 200; echo done-$((40+2))")
    # Output that arrives during the picture would refuse it, the prompt too.
    wait(
        "the prompt after the output",
        lambda: (
            cli.text("cli", "get-text", "--pane-id", pane)
            .partition("done-42")[2]
            .strip()
        ),
    )
    whole = cli.json("screenshot", "pane", "--all")
    assert whole["scale"] == terminal["scale"] == window["scale"]
    assert whole["height"] > 3 * terminal["height"] and shows(whole, BLUE)

    # A color of the window is a color of its picture.
    window = cli.json("screenshot", "window")
    with Image.open(window["path"]) as picture:
        point = picture.width // 2, picture.height // 2
        expected = "#{:02x}{:02x}{:02x}".format(*picture.getpixel(point))
    assert cli.json("screenshot", "color", *point)["color"] == expected
    cli.fails(USAGE, "screenshot", "color", window["width"], 0)
    cli.fails(MISSING, "screenshot", "window", "--of", "search")

    # Notifications are a window of their own.
    cli.fails(MISSING, "screenshot", "window", "--of", "notifications")
    cli.text("notification", "open")
    notifications_window(cli.wid)
    listed = cli.json("screenshot", "window", "--of", "notifications")
    assert (listed["width"], listed["height"]) != (window["width"], window["height"])
    x("key", "Escape")
    return_to_main(cli.wid)


def background(cli):
    """A tab behind another one: only its terminal works without showing it."""
    pane, before = cli.active(), focused()
    cli.text("cli", "--window", cli.window, "spawn", "--", *BASH)
    other = wait(
        "new tab", lambda: next((p for p in [cli.active()] if p != pane), None)
    )
    assert cli.json("screenshot", "pane", "--pane", pane)["width"]
    assert "--focus" in cli.fails(FAILED, "screenshot", "tab", "--pane", pane)
    assert cli.active() == other and focused() == before
    cli.json("screenshot", "tab", "--pane", pane, "--focus")
    assert cli.active() == pane


def desktop(cli, folder):
    """The dialogs of the desktop. Only --copy touches the private clipboard."""
    shot = cli.json("screenshot", "screen", HOME / "screen.png")
    assert (shot["width"], shot["height"], shot["scale"]) == (60, 40, None)
    assert cli.json("screenshot", "pick") == {"color": "#3366cc", "copied": False}
    (folder / "answer").write_text("cancel")
    for command in ("screen", "pick"):
        assert "canceled" in cli.fails(FAILED, "screenshot", command)
    cli.fails(MISSING, "screenshot", "scroll", "--stop")


def exercise(cli):
    pictures(cli)
    background(cli)
    desktop(cli, HOME / "portal")
    rules(read="deny")
    agent = Agent(cli.api)
    before = set(SHOTS.iterdir())
    for command in (
        ("window",),
        ("tab", "--pane", str(cli.active())),
        ("pane", "--pane", str(cli.active())),
        ("color", "1", "1"),
        ("screen",),
        ("pane", HOME / "agent.png", "--replace", "--pane", str(cli.active())),
    ):
        code, *_ = agent.run("screenshot", *command, "--window", cli.window)
        assert code == DENIED, command
    assert set(SHOTS.iterdir()) == before

    # Reading is not enough to choose where the desktop writes.
    rules(read="allow", input="deny")
    window = ("--window", cli.window)
    code, *_ = agent.run("screenshot", "window", HOME / "agent.png", *window)
    assert code == DENIED and not (HOME / "agent.png").exists()
    code, _, error = agent.run("screenshot", "window", *window)
    assert code == 0, error


if __name__ == "__main__":
    programs = portal(HOME / "portal")
    try:
        main(exercise)
    finally:
        for program in programs:
            program.terminate()
            program.wait(timeout=5)
