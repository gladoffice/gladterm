"""XTest → Fcitx5/Rime → the real GPUI window → gladtermd → raw PTY."""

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
    received = RECEIVED.read_bytes() if RECEIVED.exists() else b""
    raise TimeoutError(f"Waiting for {what}. PTY received {received!r}")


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
    inline = (Path.home() / ".config/fcitx5/conf/xim.conf").exists()
    print("Geometry", x, y, w, h, flush=True)

    def image():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(x, y, x + w, y + h))

    def reader():
        if gtk:
            return image().getpixel((w // 2, h - 80)) == (32, 43, 61)
        # A patch inside Review paste, clear of the text, corners and hover.
        return image().getpixel((w - 138, h - (199 if case == "split" else 155))) == (
            56,
            189,
            248,
        )

    def click(a, b):
        xdo("mousemove", "--window", win, a, b, "sleep", "0.12", "click", 1)
        sleep(0.45)

    def copy_draft():
        key("ctrl+a", "ctrl+c")
        text = run("xclip", "-selection", "clipboard", "-o")
        key("Right")
        return text

    if case == "chat-send":
        def button_color(rgb):
            area = image().crop((w - 170, h - 100, w - 38, h - 38))
            return sum(n for n, color in area.getcolors(10000) if color == rgb) > 400

        until("Chat ready", lambda: button_color((56, 189, 248)))
        key(*"before", "ctrl+a")
        activate("rime")
        key(*"nihao")
        paused = (66, 52, 41)
        until("Send paused during composition", lambda: button_color(paused))
        # X11 cancels preedit on press. Keep the button down until the
        # restored draft has been painted with Send enabled again.
        send = (w - 88, h - 67)
        xdo("mousemove", "--window", win, *send, "mousedown", 1)
        try:
            until("preedit cancelled", lambda: not button_color(paused))
        finally:
            xdo("mouseup", 1)
        activate("keyboard-us")
        draft = copy_draft()
        assert draft == "before", repr(draft)
        key("ctrl+a", "A", "1")
        activate("rime")
        key(*"nihao", "space")
        activate("keyboard-us")
        assert copy_draft() == "A1你好"
        click(*send)
        frame = client.see(sid, "4 characters")
        text = "\n".join("".join(run[1] for run in row) for row in frame["lines"])
        assert text.count("characters") == 1 and "before" not in text, text
        print("Only the committed mixed-language message reached the Chat program.")
        return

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

    if case == "unavailable":
        activate("keyboard-us")
        key("F6", "Return")
        assert not reader(), "Missing controller allowed an automatic switch"
        expect(direct)
        key("Escape")
        until("manual switch without bus", reader)
        print("Unavailable controller kept manual confirmation.")
        return

    if case == "pane":
        activate("keyboard-us")
        key("ctrl+shift+p")
        until("command palette", lambda: "Command palette" in xdo("getwindowname", win))
        xdo("type", "pane.split_right")
        key("Return")
        until("second pane", lambda: "Session 2" in xdo("getwindowname", win))
        other = Path.home() / "other"
        xdo("type", "--delay", 35, 'stty raw -echo; exec tee "$HOME/other"')
        key("Return")
        until("second raw PTY", other.exists)
        click(w // 4, 140)
        until("first pane", lambda: "Session 1" in xdo("getwindowname", win))
        key("F6")
        key(*"local")
        assert copy_draft() == "local"
        activate("rime")
        key(*"nihao")
        click(3 * w // 4, 140)
        assert "Session 1" in xdo("getwindowname", win)
        key("space")
        activate("keyboard-us")
        assert copy_draft() == "local你好"
        assert other.read_bytes() == b""
        expect(direct)
        click(3 * w // 4, 140)
        until("confirmed second pane", lambda: "Session 2" in xdo("getwindowname", win))
        key("z")
        until("input in new pane", lambda: other.read_bytes() == b"z")
        expect(direct)
        print("Rime stayed in the local draft. Only z reached the second PTY.")
        return

    if case == "inline-switch":
        assert inline
        key("F6")
        until("Reader with active Rime", reader)
        key(*"zhongwen", "space")
        assert copy_draft() == "中文"
        key(*"nihao")
        key("ctrl+shift+t")
        assert reader(), "Tab stole the pending candidate"
        key("space")
        assert copy_draft() == "中文你好"
        key("ctrl+shift+t")
        until("new tab", lambda: "Session 2" in xdo("getwindowname", win))
        key("ctrl+Page_Up")
        until("restored draft with active Rime", reader)
        assert copy_draft() == "中文你好"
        key("F6")
        until("original terminal", lambda: not reader())
        key(*"zhongwen", "space")
        expect(direct + "中文".encode())
        print("Inline Rime switched only between committed words, without Escape.")
        return

    if case == "latin":
        activate("keyboard-us")
        key("F6")
        until("Reader without Escape", reader)
        key(*"local")
        assert copy_draft() == "local"
        key("F6")
        until("Terminal without Escape", lambda: not reader())
        key("z")
        expect(direct + b"z")
        key("ctrl+shift+t")
        until(
            "new tab without Escape", lambda: "Session 2" in xdo("getwindowname", win)
        )
        key("ctrl+Page_Up")
        until("return without Escape", lambda: "Session 1" in xdo("getwindowname", win))
        key("F6")
        until("restored draft", reader)
        assert copy_draft() == "local"
        expect(direct + b"z")
        print("F6, new tab and return with Fcitx5 inactive needed no extra key.")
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
        if inline:
            key("F6")
            assert not reader(), "Reader opened during terminal composition"
            key("space")
            direct += "你好".encode()
            expect(direct)
        else:
            # A hidden candidate means paste requires explicit mouse review.
            click(w - 177, 26)
            key("space", "Return")
            expect(direct)
            activate("keyboard-us")
            key("Escape", "ctrl+shift+v")
            expect(direct)
            click(w - 76, 26)
            key("Return")
            direct += b"\x1b[200~unsafe\x1b[201~"
            expect(direct)
            key("Escape")
        print("Unconfirmed clipboard input never reached the PTY.")

    key("F6")
    if not gtk:
        if case == "refocus":
            key("Return")
            expect(direct)
        if not inline:
            key("Escape")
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
    if case == "form":
        activate("keyboard-us")
        shot = image()
        top = next(y for y in range(60, 340) if shot.getpixel((32, y)) == (28, 42, 60))
        click(w - 202, top + 20)
        until("link form", lambda: image().getpixel((24, h - 330)) == (58, 48, 85))
        activate("rime")
        key(*"zhongwen")
        expect(direct)
        if screenshot:
            image().save(screenshot)
        key("space")
        activate("keyboard-us")
        assert copy_draft() == "中文"
        click(w - 78, h - 58)
        until("draft with link", reader)
        actual = copy_draft()
        assert actual == draft + "\n[中文](<https://example.org/>)", actual
        expect(direct)
        print("Rime committed to link text. Only Add appended the link to the draft.")
        return
    if case == "history":
        activate("keyboard-us")
        # A second, newer entry ensures that only an actual Chinese match
        # restores the first one. Search and recall must stay off the PTY.
        key("ctrl+s", "ctrl+a", "x", "y", "z", "ctrl+s", "ctrl+r")
        until("history search", lambda: not reader())
        activate("rime")
        key(*"nihao")
        expect(direct)
        key("space")
        activate("keyboard-us")
        key("Return")
        until("restored editor", reader)
        assert copy_draft() == draft
        expect(direct)
        print("Rime found the older Chinese draft. Raw PTY input stayed unchanged.")
        return
    if case == "split":
        key(*"nihao")
        xdo("windowsize", win, 1170, h)
        until("side editor", lambda: image().getpixel((795, 400)) == (16, 21, 30))
        key("space")
        activate("keyboard-us")
        assert copy_draft() == draft + "你好"
        activate("rime")
        key(*"zhongwen")
        xdo("windowsize", win, w, h)
        until("bottom editor", reader)
        key("space")
        activate("keyboard-us")
        assert copy_draft() == draft + "你好中文"
        expect(direct)
        print("Both Rime candidates survived editor reflow and stayed out of the PTY.")
        return
    if case == "sessions":
        key(*"nihao")
        key("ctrl+shift+o")
        assert reader(), "Picker took a pending candidate"
        key("space")
        activate("keyboard-us")
        assert copy_draft() == draft + "你好"
        # Inline XIM refuses the shortcut while composing. Hidden XIM defers it.
        key("ctrl+shift+o" if inline else "Escape")
        until("session list", lambda: "Sessions" in xdo("getwindowname", win))
        key("Return")
        until("draft after picker", reader)
        key("ctrl+shift+w")
        until("discard dialog", lambda: "Unsaved drafts" in xdo("getwindowname", win))
        key("ctrl+shift+w", "Return", "Escape")
        until("draft after cancel", reader)
        assert copy_draft() == draft + "你好"
        expect(direct)
        print("Picker and detach confirmation preserved the candidate and the PTY.")
        return
    if case == "tab":
        key(*"nihao")
        key("ctrl+shift+t")
        assert reader(), "New shell opened with a candidate pending"
        key("space")
        expect(direct)
        activate("keyboard-us")
        assert copy_draft() == draft + "你好"
        key("ctrl+shift+t" if inline else "Escape")
        until("new tab", lambda: "Session 2" in xdo("getwindowname", win))
        assert not reader()
        key("ctrl+Page_Up")
        if not inline:
            key("Escape")
        until("previous tab", reader)
        assert copy_draft() == draft + "你好"
        expect(direct)
        print("Candidate stayed in the first draft across a tab switch.")
        return
    if case == "refocus":
        key("F6")
        assert reader(), "Expected an active IME handoff before focus loss"
        root = re.search(r"Window id: (0x[0-9a-f]+)", run("xwininfo", "-root"))[1]
        xdo("windowfocus", root)
        sleep(0.5)
        xdo("windowfocus", win)
        sleep(0.5)
        activate("keyboard-us")
        key("Escape", "x")
        expect(direct)
        assert reader() and copy_draft() == draft + "x"
        print("Focus loss cancelled the switch, draft editing resumed.")
        return
    if case.endswith("handoff"):
        activate("keyboard-us")
        with delayed_xim():
            key("Return")
            expect(direct)
            click(w - (255 if gtk else 275), 26)
            print("Terminal visible while Fcitx5 paused", not reader(), flush=True)
            if "early-" in case:
                key("F6" if gtk else "Escape")
        sleep(0.5)
        expect(direct)
        if "early-" not in case:
            key("F6" if gtk else "Escape")
        until("Terminal", lambda: not reader())
        if gtk:
            print("Grid after F6", run("fcitx5-remote", "-n"), flush=True)
            activate("keyboard-us")
        key("z")
        expect(direct + b"z")
        print("No delayed Enter reached the PTY. Terminal accepts fresh keystrokes.")
        return
    key(*"nihao")
    expect(direct)
    if case in {
        "reset",
        "reset-queued",
        "control-queued",
        "pending",
        "mouse",
        "cancel",
    }:
        if case.endswith("queued"):
            with delayed_xim():
                key("F6", "space")
            sleep(0.5)
        else:
            if case == "mouse":
                click(w - 275, 26)
            else:
                key("F6")
            assert reader(), "Switched before the IME returned Escape"
            key("Escape" if case == "cancel" else "space")
        expect(direct)
        assert reader(), "Lost the draft while choosing a candidate"
        activate("keyboard-us")
        actual = copy_draft()
        expected = (
            draft if case.startswith("reset") or case == "cancel" else draft + "你好"
        )
        assert actual == expected, (actual, expected)
        if case == "pending" and inline:
            # F6 was blocked while a preedit was visible. The next F6
            # after commitment switches directly, so Esc would hit the PTY.
            key("F6")
        else:
            key("Escape")
        until("Terminal", lambda: not reader())
        key("z")
        expect(direct + b"z")
        key("F6", "Escape")
        until("return to editor", reader)
        assert copy_draft() == expected
        print("Draft after view switch", repr(actual), "PTY received only z")
        return
    if case == "failure":
        # A background job creates output while the user is composing.
        (Path.home() / "fail").write_text("now\n")
        until("paused terminal", lambda: not reader())
        key("space", "Return")
        expect(direct)
        click(120, 120)
        activate("keyboard-us")
        key("Escape")
        key("z")
        expect(direct + b"z")
        print("Failed projection paused input until Escape.")
        return
    if screenshot:
        image().save(screenshot)
    if case == "boundaries" and inline:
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
    if not gtk:
        key("Escape")
    click(w - 76, 26)
    paste = b"\x1b[200~" + draft.encode() + b"\x1b[201~"
    expect(direct + paste)
    print("Confirmed once, no Enter", paste.hex())
    activate("keyboard-us")
    key("F6" if gtk else "Escape")
    key("z")
    expect(direct + paste + b"z")


def check(client, path, case, screenshot):
    command = ECHO
    if case == "failure":
        os.mkfifo(Path.home() / "fail")
        command = '(read trigger < "$HOME/fail"; printf FAIL) &\n' + ECHO
    if case == "chat-send":
        run("./gladterm", "plugin", "install", "plugins/length.chat.lua")
        sid = int(run("./gladterm", "--socket", path, "run", "length", "--detach"))
        client.see(sid, "Text>")
    else:
        sid = client.call(op="spawn", cols=100, rows=40, argv=["sh", "-ec", command])["id"]
        client.see(sid, "raw>")
    until("XIM server", lambda: "@server=fcitx" in run("xprop", "-root", "XIM_SERVERS"))
    early = case in {"immediate", "warm-focus"}
    if case != "immediate":
        until("Rime dictionary", DICTIONARY.exists, 60)
    # Xvfb uses PointerRoot. A pointer inside the mapped window focuses it
    # immediately, even before an explicit windowfocus request.
    xdo("mousemove", *(("640", "512") if early else ("0", "0")))
    plugin = "plugins/lens.py" if case.startswith(("gtk", "reset")) else "builtin"
    if case == "split":
        plugin = "plugins/commands.lua"
    if case == "form":
        plugin = Path("native-ui/target/release/examples/rust_lens").resolve()
    if case == "failure":
        plugin = Path.home() / "fail.py"
        plugin.write_text(FAIL_ON_OUTPUT)
    app = ["native-ui/target/release/gladterm-ui"]
    if case == "unavailable":
        app = ["env", f"DBUS_SESSION_BUS_ADDRESS=unix:path={Path.home()}/missing", *app]
    if case.startswith("reset"):
        app = ["native-ui/target/release/gladterm-xim-probe"]
    if case.startswith("gtk"):
        app = ["/usr/bin/python3", "-c", GTK_APP]
        if case.startswith("gtk-xim-"):
            app = ["env", "GTK_IM_MODULE=xim", *app]
        if case.startswith("gtk-sync-"):
            app = ["env", "FCITX_ENABLE_SYNC_MODE=1", *app]
    args = [] if case == "chat-send" else ["--plugin", plugin]
    with sp.Popen([*app, path, str(sid), *args]) as process:
        try:

            def find_window():
                if process.poll() is not None:
                    raise RuntimeError(f"GladTerm exited with {process.returncode}")
                tree = run("xwininfo", "-root", "-tree")
                return re.search(rf'(0x[0-9a-f]+) "GladTerm · Session {sid}"', tree)

            win = until("GladTerm window", find_window, 30)[1]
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
            "chat-send",
            "focus",
            "latin",
            "inline-switch",
            "unavailable",
            "tab",
            "pane",
            "sessions",
            "split",
            "form",
            "history",
            "refocus",
            "immediate",
            "warm-focus",
            "handoff",
            "pending",
            "mouse",
            "cancel",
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
