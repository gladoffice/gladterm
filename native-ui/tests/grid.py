"""Run via native-ui/tests/run.sh native-ui/tests/grid.py on a private X display."""

import os
import signal
import subprocess as sp
import sys
import time
from pathlib import Path

import gi
from flow import terminal_active

gi.require_version("Gdk", "3.0")
from gi.repository import Gdk

from ui.wire import Connection

# This PTY program enables actual terminal modes, then displays the bytes the OS
# delivered, including paste brackets, cursor keys and SGR button releases.
PROBE = r"""
import os, termios, tty
tty.setraw(0)
os.write(1, b"history\r\n" * 45 + b"\x1b[2J\x1b[H")
os.write(1, ("go中e\u0301 \x1b[48;2;26;137;91m   \x1b[m"
             "\x1b[?1h\x1b[?1000h\x1b[?1006h\x1b[?2004h").encode())
data = b""
while not data.endswith(b"z"):
    data += os.read(0, 4096)
rows, cols = termios.tcgetwinsize(0)
os.write(1, f"\x1b[?1000l\r\n{cols}x{rows}\r\n{data.hex()}".encode())
"""


def until(check):
    end = time.monotonic() + 8
    while not check():
        if time.monotonic() > end:
            raise TimeoutError(check.__name__)
        time.sleep(0.03)


def x(*args):
    return sp.check_output(["xdotool", *args], text=True, timeout=15).strip()


def clipboard():
    # xclip fails while the selection has no owner. Callers poll for the text.
    command = ["xclip", "-selection", "clipboard", "-o"]
    return sp.run(command, stdout=sp.PIPE, timeout=4, check=False).stdout


def exercise(conn, sid, gui, daemon):
    wid = x("search", "--sync", "--onlyvisible", "--pid", str(gui.pid))
    x("windowmove", wid, "0", "0", "windowfocus", wid)
    root = Gdk.get_default_root_window()

    def aligned():
        if gui.poll() is not None:
            raise RuntimeError(f"gladterm-ui exited with {gui.returncode}")
        # A true-colour run begins at column six after wide and combining cells.
        pixels = Gdk.pixbuf_get_from_window(root, 20 + 5 * 10, 70, 5 * 10, 1)
        stride = pixels.get_n_channels()
        data = pixels.get_pixels()
        green = [abs(data[i * stride + 1] - 137) <= 2 for i in range(50)]
        return green == [False] * 10 + [True] * 30 + [False] * 10

    def frame():
        return conn.call("poll", id=sid, after=0, wait=0)

    until(aligned)
    until(terminal_active)
    # Shift temporarily overrides application mouse reporting for selection.
    x(
        "keydown",
        "Shift_L",
        "mousemove",
        "52",
        "70",
        "mousedown",
        "1",
        "mousemove",
        "70",
        "70",
        "mouseup",
        "1",
        "keyup",
        "Shift_L",
    )
    x("key", "ctrl+shift+c")
    copied = "中e\u0301".encode()
    until(lambda: clipboard() == copied)
    # Shift-right-click keeps the selection and explicitly bypasses SGR mouse.
    sp.run(["xclip", "-selection", "clipboard"], input=b"old", check=True)
    x("keydown", "Shift_L", "click", "3", "keyup", "Shift_L")
    x("sleep", "0.2", "mousemove", "95", "91", "click", "1")
    until(lambda: clipboard() == copied)
    # Hold the reply while the next keys arrive. Enter must wait until this test
    # daemon accepts the guarded paste and disappear if it refuses. F6 changes
    # the view and never follows a paste.
    for stale in (False, True):
        daemon.send_signal(signal.SIGSTOP)
        try:
            if stale:
                # The ordered scroll will invalidate the visible sequence
                # before the daemon considers the queued paste.
                x("key", "shift+Page_Up")
            if stale:
                x("key", "ctrl+shift+v")
            else:
                x("keydown", "Shift_L", "click", "3", "keyup", "Shift_L")
                x("sleep", "0.2", "mousemove", "129", "144", "click", "1")
            until(lambda: not terminal_active())
            x("key", "Return", "F6")
        finally:
            daemon.send_signal(signal.SIGCONT)
        until(terminal_active)
    until(lambda: frame()["offset"] > 0)
    x("key", "Return")  # Rejection keeps terminal input paused until a click.
    x("mousemove", "400", "104", "click", "1", "key", "shift+Page_Down")
    until(aligned)
    sp.run(["xclip", "-selection", "clipboard"], input=b"X\x1b[201~", check=True)
    x("key", "ctrl+shift+v")
    x("key", "a", "Up", "ctrl+Right", "Return", "ctrl+c", "BackSpace", "alt+x")
    x("mousemove", "33", "91", "click", "1", "click", "3", "click", "5")
    x("windowsize", wid, "850", "790")

    until(lambda: (f := frame())["cols"] == 81 and f["rows"] == 34)
    x("key", "z")
    until(lambda: frame()["exit"] is not None)
    lines = ["".join(run[1] for run in row) for row in frame()["lines"]]
    assert lines[1] == "81x34", lines[:3]
    received = bytes.fromhex("".join(lines[2:]))
    expected = (
        b"\x1b[200~" + copied + b"\x1b[201~\ra\x1bOA\x1b[1;5C\r\x03\x7f\x1bx"
        b"\x1b[<0;2;2M\x1b[<0;2;2m\x1b[<2;2;2M\x1b[<2;2;2m\x1b[<65;2;2Mz"
    )
    assert received == expected, (received, expected)
    # Copy what the user sees, not just what the control connection returned.
    time.sleep(0.3)
    x(
        "mousemove",
        "24",
        "89",
        "mousedown",
        "1",
        "mousemove",
        "70",
        "89",
        "mouseup",
        "1",
        "key",
        "ctrl+shift+c",
    )
    until(lambda: clipboard() == b"81x34")
    print("GPUI grid: glyph positions, clipboard, keyboard, mouse and resize passed")


def main():
    # This pixel probe measures 10 × 20 px cells, including the resize.
    config = Path.home() / ".config/gladterm/settings.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text('{"font_size":16}')
    sock = Path.home() / "grid.sock"
    engine = os.environ["GLADTERM_ENGINE"]
    with sp.Popen(["target/release/gladtermd", "--engine", engine, sock]) as daemon:
        try:
            until(sock.exists)
            conn = Connection(str(sock))
            sid = conn.call(
                "spawn", argv=[sys.executable, "-c", PROBE], cols=100, rows=40
            )["id"]
            with sp.Popen(
                ["native-ui/target/release/gladterm-ui", sock, str(sid)]
            ) as gui:
                try:
                    exercise(conn, sid, gui, daemon)
                finally:
                    gui.terminate()
                    conn.close()
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh in an isolated desktop")
    main()
