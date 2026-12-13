"""Rime via XTest → GTK → gladtermd and a raw PTY, or a local composer."""

import argparse
import subprocess as sp
import time
from contextlib import closing, contextmanager
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GLib, Gtk

from bench.daemon import Client
from ui.grid import Grid


def pump(seconds):
    end = time.monotonic() + seconds
    ctx = GLib.MainContext.default()
    while time.monotonic() < end:
        while ctx.pending():
            ctx.iteration(False)
        time.sleep(0.005)


def command(*args):
    return sp.check_output(args, text=True).strip()


def key(*keys):
    command("xdotool", "key", "--delay", "45", *keys)
    pump(0.35)


def activate(widget):
    widget.grab_focus()
    pump(0.4)
    assert widget.has_focus()
    command("fcitx5-remote", "-s", "rime")
    # The name "rime" alone is visible before a new profile's dictionary is ready.
    profile = Path.home() / ".local/share/fcitx5/rime/user.yaml"
    deadline = time.monotonic() + 60
    while not profile.exists():
        if time.monotonic() > deadline:
            raise TimeoutError("Check that rime-data-luna-pinyin is installed.")
        pump(0.1)
    pump(0.5)
    assert command("fcitx5-remote", "-n") == "rime"


def check(client, screenshot):
    sid = client.call(
        op="spawn",
        cols=60,
        rows=6,
        argv=[
            "/bin/sh",
            "-ec",
            "stty raw -echo; printf 'raw> '; exec /bin/cat",
        ],
    )["id"]
    sent = bytearray()

    def send(data):
        sent.extend(data)
        client.call(op="input", id=sid, data=list(data))

    grid = Grid(send, lambda delta: None)
    composer = Gtk.TextView()
    composer.set_size_request(540, 80)
    draft = composer.get_buffer()
    preedit = []
    composer.connect("preedit-changed", lambda _, text: preedit.append(text))
    window = Gtk.Window(title="Rime · GTK3")
    layout = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, border_width=12)
    for label, widget in (
        ("Grid   /   gladtermd · cat", grid),
        ("Gtk.TextView   /   local draft", composer),
    ):
        layout.add(Gtk.Label(label=label, xalign=0))
        layout.add(widget)
    window.add(layout)
    window.show_all()
    grid.update_frame(client.see(sid, "raw>"))
    window.resize(1, 1)
    pump(0.2)
    command(
        "xdotool",
        "windowfocus",
        command("xdotool", "search", "--name", "^Rime · GTK3$"),
    )
    activate(grid)
    key(*"nihao")
    print("Grid preedit", repr(grid.preedit))
    assert grid.preedit and not sent
    key("space")
    grid.update_frame(client.see(sid, "你好"))
    print("Grid PTY", sent.hex(), sent.decode(), "cursor", grid.cursor)
    assert sent == "你好".encode() and not grid.preedit and grid.cursor == [9, 0]
    sent.clear()
    key("n", "i")
    assert grid.preedit
    key("Escape")
    assert not grid.preedit and not sent

    key(*"nihao")
    assert grid.preedit
    if screenshot:
        root = Gdk.get_default_root_window()
        image = Gdk.pixbuf_get_from_window(root, 0, 0, *window.get_size())
        image.savev(screenshot, "png", [], [])
    activate(composer)
    print("Grid focus loss, input bytes", bytes(sent))
    assert not grid.preedit and not sent

    key(*"nihao")
    print("TextView preedit", repr(preedit[-1]))
    assert preedit[-1] and not draft.get_char_count()
    key("space")
    text = draft.get_text(*draft.get_bounds(), False)
    print("TextView local buffer", repr(text))
    assert text == "你好" and not preedit[-1] and not sent

    key(*"nihao")
    assert preedit[-1]
    grid.grab_focus()
    pump(0.4)
    print(
        "TextView focus loss, local buffer",
        repr(draft.get_text(*draft.get_bounds(), False)),
    )
    assert not sent
    window.destroy()
    client.call(op="close", id=sid)


@contextmanager
def isolated_daemon():
    if not (Path.home() / "bus.conf").exists():
        raise SystemExit("Run under research/ime/isolated.sh")
    socket = Path.home() / "gladterm.sock"
    with sp.Popen(["target/release/gladtermd", socket]) as daemon:
        try:
            deadline = time.monotonic() + 5
            while not socket.exists():
                if daemon.poll() is not None or time.monotonic() > deadline:
                    raise RuntimeError("gladtermd did not start")
                time.sleep(0.02)
            with closing(Client(socket)) as client:
                yield client, socket
        finally:
            daemon.terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--screenshot")
    args = parser.parse_args()
    with isolated_daemon() as (client, socket):
        check(client, args.screenshot)
