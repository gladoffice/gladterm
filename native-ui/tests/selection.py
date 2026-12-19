"""Drive the grid using the real clipboard, changing PTY output and window geometry."""

import os
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

from crash import serve, window
from flow import screen, wait, x

PROBE = r"""
import os, termios, tty
tty.setraw(0)
os.write(1, b'log\r\n' * 90 + b'\x1b[2J\x1b[H')
os.write(1, ('read 中e\u0301文  https://example.org/a-b?q=1\r\n'
             + 'w' * 97 + 'abcdefghij tail\r\nready\r\n\r\n'
             + ' ' * 94 + 'hello中\r\n'
             + ' ' * 94 + 'hello 中').encode())
while True:
    key = os.read(0, 1)
    if key == b't':
        os.write(1, b'\x1b[5;1Htick')
    elif key == b'r':
        os.write(1, b'\x1b[1;1Hchanged')
    elif key == b'z':
        rows,cols = termios.tcgetwinsize(0)
        os.write(1, f'\x1b[1;1H\x1b[2K{cols}x{rows}  target'.encode())
"""


def copied(expected):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"untouched", check=True)
    x("key", "ctrl+shift+c")

    def read():
        return sp.check_output(
            ["xclip", "-selection", "clipboard", "-o"], timeout=4
        ).decode()

    if expected == "untouched":
        sleep(0.3)
        assert read() == expected
    else:
        wait(f"copied {expected!r}", lambda: read() == expected)


def click(col, row, count, cw=9, ch=19):
    sleep(0.45)  # Keep separate click groups outside X11's multi-click window.
    x(
        "mousemove",
        20 + cw * col + 3,
        64 + ch * row + 4,
        "click",
        "--repeat",
        count,
        "--delay",
        55,
        1,
    )


def exercise(api, sid):
    def frame():
        return api.call("poll", id=sid, after=0, wait=0)

    def shown(text):
        wait(text, lambda: text in "".join(r[1] for l in frame()["lines"] for r in l))
        sleep(0.15)

    shown("ready")
    wait(
        "grid painted",
        lambda: screen().crop((20, 64, 220, 82)).getextrema()[0][1] > 160,
    )

    def drag(start, end):
        sleep(0.45)
        x("mousemove", start, 72, "mousedown", 1, "mousemove", end, 72, "mouseup", 1)

    drag(21, 28)  # Opposite halves of the same 9 px cell.
    copied("r")
    drag(38, 29)
    copied("e")
    drag(65, 82)
    copied("中")
    drag(83, 91)
    copied("e\u0301")
    click(6, 0, 2)
    copied("中e\u0301文")
    # A missing last cell before a wide glyph joins the word in both directions.
    click(95, 5, 2)
    copied("hello中")
    click(1, 6, 2)
    copied("hello中")
    click(1, 8, 2)
    copied("中")
    click(18, 0, 2)
    x("key", "t")
    shown("tick")
    copied("https://example.org/a-b?q=1")
    x("key", "r")
    shown("changed")
    copied("untouched")
    click(1, 2, 3)
    copied("w" * 97 + "abcdefghij tail")
    click(4, 2, 1)
    copied("untouched")
    x("key", "shift+Home")
    wait("oldest scrollback row", lambda: (f := frame())["offset"] == f["history"] > 0)
    x("key", "shift+End")
    wait("live row", lambda: frame()["offset"] == 0)
    x("key", "ctrl+equal")
    wait("larger glyphs", lambda: frame()["cols"] == 90)
    x("key", "z")
    shown("90x38")
    click(9, 0, 2, 10, 20)
    copied("target")
    x("key", "ctrl+minus")
    wait("original size", lambda: frame()["cols"] == 100)
    x("key", "ctrl+minus")
    wait("smaller glyphs", lambda: frame()["cols"] > 100)
    x("key", "ctrl+0")
    wait("reset grid", lambda: frame()["cols"] == 100)
    print("Selected CJK, URL and wrapped line, tracked updates, scrolled and zoomed.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        sys.exit("Run via native-ui/tests/run.sh")
    # The probe places a wide glyph at column 100 and zooms from 9 to 10 px cells.
    config = Path.home() / ".config/gladterm/settings.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text('{"font_size":15}')
    with serve() as (_, api):
        sid = api.call("spawn", argv=[sys.executable, "-c", PROBE], cols=100, rows=40)[
            "id"
        ]
        with window(sid):
            exercise(api, sid)
