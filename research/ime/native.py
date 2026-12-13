"""XTest → Fcitx5/Rime → the real GPUI window → loomd → raw PTY."""

import argparse
import os
import re
import signal
import subprocess as sp
from contextlib import contextmanager
from pathlib import Path
from time import monotonic, sleep

from PIL import ImageGrab

from research.ime.check import isolated_daemon

# tee records input *before* terminal interpretation. Also verify the displayed
# PTY echo, since the wire and the visible text can disagree.
ECHO = r"""
stty raw -echo
: >"$HOME/received"
printf '\033[?2004h# Input path\r\nRime + GPUI   https://example.org/   raw PTY\r\nraw> '
exec tee "$HOME/received"
"""
RECEIVED = Path.home() / "received"
DICTIONARY = Path.home() / ".local/share/fcitx5/rime/user.yaml"
FAIL_ON_OUTPUT = """
def handle(event):
    if "FAIL" in "".join(event["lines"]):
        raise RuntimeError("projection stopped")
    return {"blocks": [{"text": "Draft", "style": "title", "links": []}], "readonly": False}
"""
GTK_APP = """
import sys
from gi.repository import GLib
from ui.app import Gdk, Window, run

def report_key(window, event):
    if event.type == Gdk.EventType.KEY_PRESS and event.keyval in (Gdk.KEY_F6, Gdk.KEY_Return):
        print("GTK", Gdk.keyval_name(event.keyval), event.time, "paused", window.handoff,
              "since", window.last_handoff, flush=True)

def report_context():
    window, = [w for w in Window.list_toplevels() if isinstance(w, Window)]
    print("GTK input method", window.grid.im.get_context_id(), flush=True)
    window.connect("event", report_key)
    window.notice.connect("notify::label", lambda label, _: print(label.get_label(), flush=True))

GLib.idle_add(report_context)
run(sys.argv[1], int(sys.argv[2]), sys.argv[4], False)
"""


def run(*cmd):
    return sp.check_output(cmd, text=True, timeout=5).strip()


def xdo(*args):
    return run("xdotool", *map(str, args))


def until(what, check, timeout=5):
    deadline = monotonic() + timeout
    while monotonic() < deadline:
        if result := check():
            return result
        sleep(0.06)
    raise TimeoutError(f"Waiting for {what}. PTY received {RECEIVED.read_bytes()!r}")


def key(*symbols):
    # On Xvfb's US keymap xdotool resolves "F6" to Alt+F6. Use its physical
    # keycode, verified against xmodmap and xev, to send an unmodified F6.
    xdo("key", "--delay", 110, *(72 if s == "F6" else s for s in symbols))
    sleep(0.35)


def activate(name):
    run("fcitx5-remote", "-s", name)
    sleep(0.45)
    if run("fcitx5-remote", "-n") != name:
        key("ctrl+space")
    until(name, lambda: run("fcitx5-remote", "-n") == name)


def expect(data):
    until(f"{data!r}", lambda: len(RECEIVED.read_bytes()) >= len(data))
    actual = RECEIVED.read_bytes()
    assert actual == data, (actual, data)


@contextmanager
def delayed_xim():
    # Only the Fcitx5 child of this test's private isolated.sh shell.
    # Pin its process identity so even PID recycling cannot target another IME.
    shell = os.getppid()
    siblings = Path(f"/proc/{shell}/task/{shell}/children").read_text().split()
    (pid,) = [int(p) for p in siblings if int(p) != os.getpid()]
    fd = os.pidfd_open(pid)
    try:
        if Path(f"/proc/{pid}/comm").read_text().strip() != "fcitx5":
            raise RuntimeError("Run via research/ime/native.sh")
        signal.pidfd_send_signal(fd, signal.SIGSTOP)
        try:
            yield
        finally:
            signal.pidfd_send_signal(fd, signal.SIGCONT)
    finally:
        os.close(fd)


def geometry(window):
    geom = xdo("getwindowgeometry", "--shell", window)
    fields = dict(line.split("=") for line in geom.splitlines())
    return tuple(int(fields[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))


def exercise(client, sid, win, case, screenshot):
    x, y, w, h = geometry(win)
    gtk = case.startswith("gtk")
    print("Geometry", x, y, w, h, flush=True)

    def image():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(x, y, x + w, y + h))

    def reader():
        if gtk:
            return image().getpixel((w // 2, h - 80)) == (32, 43, 61)
        # A patch inside Review paste, clear of the text, corners and hover.
        return image().getpixel((w - 138, h - 155)) == (132, 230, 206)

    def click(a, b):
        xdo("mousemove", "--window", win, a, b, "sleep", "0.12", "click", 1)
        sleep(0.45)

    def copy_draft():
        key("ctrl+a", "ctrl+c")
        text = run("xclip", "-selection", "clipboard", "-o")
        key("Right")
        return text

    key("x", "y")
    expect(b"xy")
    activate("rime")
    key(*"nihao")
    expect(b"xy")
    key("space")
    direct = "xy你好".encode()
    expect(direct)
    frame = client.see(sid, "raw> xy你好")
    assert frame["cursor"] == [11, 2], frame["cursor"]
    print("Direct commit", direct.hex(), "cursor", frame["cursor"], flush=True)
    if case in {"immediate", "warm-focus"}:
        return

    if case == "focus":
        root = re.search(r"Window id: (0x[0-9a-f]+)", run("xwininfo", "-root"))[1]
        key(*"nihao")
        xdo("windowfocus", root)
        sleep(0.5)
        xdo("windowfocus", win)
        sleep(0.5)
        expect(direct)
        activate("rime")
        key(*"nihao", "space")
        expect(direct + "你好".encode())
        print("No composition leaked across refocus. Next commit reached the PTY.")
        return

    if case == "boundaries":
        key("n", "i", "Escape")
        expect(direct)
        sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unsafe", check=True)
        key(*"nihao")
        key("ctrl+shift+v")
        expect(direct)
        key("F6")
        assert not reader(), "Reader opened during terminal composition"
        key("space")
        direct += "你好".encode()
        expect(direct)
        print("Esc, clipboard and F6 preserved the terminal commit boundary.")

    key("F6")
    until("Reader draft", reader)
    if gtk:
        click(100, h - 80)
    activate("keyboard-us")
    key("a", "b")
    activate("rime")
    key(*"nihao", "space")
    expect(direct)
    draft = copy_draft()
    assert draft == "ab你好", draft
    print("Local draft", repr(draft), flush=True)
    if case.endswith("handoff"):
        activate("keyboard-us")
        with delayed_xim():
            key("Return")
            expect(direct)
            click(w - (255 if gtk else 275), 26)
            print("Terminal visible while Fcitx5 paused", not reader(), flush=True)
            if "early-" in case:
                key("F6")
        sleep(0.5)
        until("Terminal", lambda: not reader())
        expect(direct)
        if "early-" not in case:
            key("F6")
        if gtk:
            print("Grid after F6", run("fcitx5-remote", "-n"), flush=True)
            activate("keyboard-us")
        key("z")
        expect(direct + b"z")
        print("No delayed Enter reached the PTY. Terminal accepts fresh keystrokes.")
        return
    key(*"nihao")
    expect(direct)
    if case in {"reset", "reset-queued", "control-queued"}:
        if case == "reset":
            key("F6")
            until("Terminal", lambda: not reader())
            key("space")
        else:
            with delayed_xim():
                key("F6", "space")
            until("Terminal", lambda: not reader())
            sleep(.5)
        print("PTY after switching and space", RECEIVED.read_bytes(), flush=True)
        expect(direct + b" ")
        activate("keyboard-us")
        key("F6")
        until("return to editor", reader)
        assert copy_draft() == draft
        print("No candidate in PTY. Existing draft intact, unconfirmed nihao gone.")
        return
    if case == "pending":
        key("F6")
        print("Still in Reader after F6", reader(), flush=True)
        key("space")
        expect(direct)
        return
    if case == "failure":
        # Another view creates output that makes this projection fail.
        client.call(op="input", id=sid, data=list(b"FAIL"))
        until("paused terminal", lambda: not reader())
        key("space", "Return")
        expect(direct + b"FAIL")
        click(120, 120)
        activate("keyboard-us")
        key("F6")
        key("z")
        expect(direct + b"FAILz")
        print("Failed projection paused input until F6.")
        return
    if screenshot:
        image().save(screenshot)
    if case == "boundaries":
        key("F6")
        assert reader(), "Terminal opened during draft composition"
        key("Escape")
        assert copy_draft() == draft
        key("ctrl+a")
        key(*"nihao")
        # A mouse press may reset XIM before the button callback. The selected
        # draft must survive and no spelling may leak into the confirmed paste.
    else:
        key("Escape")
    click(w - 86, h - 155)
    expect(direct)
    click(w - 76, 26)
    paste = b"\x1b[200~" + draft.encode() + b"\x1b[201~"
    expect(direct + paste)
    print("Confirmed once, no Enter", paste.hex())
    activate("keyboard-us")
    key("F6")
    key("z")
    expect(direct + paste + b"z")


def check(client, path, case, screenshot):
    sid = client.call(op="spawn", cols=100, rows=40, argv=["sh", "-ec", ECHO])["id"]
    client.see(sid, "raw>")
    until("XIM server", lambda: "@server=fcitx" in run("xprop", "-root", "XIM_SERVERS"))
    early = case in {"immediate", "warm-focus"}
    if case != "immediate":
        until("Rime dictionary", DICTIONARY.exists, 60)
    # Xvfb uses PointerRoot. A pointer inside the mapped window focuses it
    # immediately, even before an explicit windowfocus request.
    xdo("mousemove", *(("640", "512") if early else ("0", "0")))
    plugin = Path("plugins/lens.py")
    if case == "failure":
        plugin = Path.home() / "fail.py"
        plugin.write_text(FAIL_ON_OUTPUT)
    app = ["native-ui/target/release/loom-ui"]
    if case.startswith("reset"):
        app = ["native-ui/target/release/loom-xim-probe"]
    if case.startswith("gtk"):
        app = ["/usr/bin/python3", "-c", GTK_APP]
        if case.startswith("gtk-xim-"):
            app = ["env", "GTK_IM_MODULE=xim", *app]
        if case.startswith("gtk-sync-"):
            app = ["env", "FCITX_ENABLE_SYNC_MODE=1", *app]
    with sp.Popen([*app, path, str(sid), "--plugin", plugin]) as process:
        try:

            def find_window():
                if process.poll() is not None:
                    raise RuntimeError(f"Loom exited with {process.returncode}")
                tree = run("xwininfo", "-root", "-tree")
                return re.search(rf'(0x[0-9a-f]+) "Loom · Session {sid}"', tree)

            win = until("Loom window", find_window, 30)[1]
            if not early:
                # The X11 client can get focus before the XIM connection is
                # ready. Separate that experiment from the composition tests.
                sleep(2 if case.startswith("gtk") else 6)
            xdo("windowfocus", win)
            until("Rime dictionary", DICTIONARY.exists, 60)
            sleep(0.65)
            exercise(client, sid, win, case, screenshot)
        finally:
            process.terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "case",
        choices=[
            "flow",
            "boundaries",
            "focus",
            "immediate",
            "warm-focus",
            "handoff",
            "pending",
            "control-queued",
            "reset",
            "reset-queued",
            "early-handoff",
            "gtk-handoff",
            "gtk-early-handoff",
            "gtk-sync-early-handoff",
            "gtk-xim-handoff",
            "gtk-xim-early-handoff",
            "failure",
        ],
    )
    parser.add_argument("--screenshot")
    args = parser.parse_args()
    with isolated_daemon() as (client, path):
        check(client, path, args.case, args.screenshot)
