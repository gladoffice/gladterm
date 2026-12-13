"""Private Xvfb benchmark for two release builds of the GPUI Reader.

Run native-ui/tests/run.sh bench/reader.py BIN1 BIN2 BIN2 BIN1 from the repo.
"""

import ctypes as c
import os
import subprocess as sp
import sys
from contextlib import closing
from pathlib import Path
from statistics import median
from time import monotonic as now
from time import sleep

import gi
import numpy as np
from daemon import Client, memory, report
from gui import cpu, paint_control, process

gi.require_version("Gdk", "3.0")
from gi.repository import Gdk


# 64 visible links in a 200-row file. Wide headings reflow at the test width.
def paragraph(i):
    style = ("+ ", "# ", "## ", "- ", "", "$ ")[i % 6]
    line = f"{i:03d} 终端布局"
    if i % 3 == 0 and i < 192:
        line += f" https://example.org/{i:03d}  移动文本"
    if i % 6 == 1:
        line += " A variable-height heading with English, 中文、数字 123 及更多文本"
    return style + line


LINES = [paragraph(i) for i in range(200)]
PRODUCER = r"""
stty raw -echo
printf '\033[?2004h'
exec cat "$HOME/rows" "$HOME/paint-input"
"""


def wait_for(check, reason):
    deadline = now() + 8
    while not check():
        if now() > deadline:
            raise TimeoutError(reason)
        sleep(0.001)


def x(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True, timeout=15).strip()


def pixels(x, y, w, h):
    root = Gdk.get_default_root_window()
    pixbuf = Gdk.pixbuf_get_from_window(root, x, y, w, h)
    rgb = np.frombuffer(pixbuf.get_pixels(), np.uint8)
    return rgb.reshape(h, -1)[:, : w * 3].reshape(h, w, 3)


def measure(name, stage, pid, action):
    for i in range(6):
        action(i)
    sleep(0.2)
    start_cpu = cpu(pid)
    times = []
    for i in range(60):
        start = now()
        action(i)
        times.append((now() - start) * 1000)
    report(
        name + "/" + stage,
        events=len(times),
        gui_cpu_ms=round((cpu(pid) - start_cpu) * 1000 / len(times), 2),
        gui_pss_kib=memory(pid)["Pss"],
        p50_ms=round(median(times), 2),
        p95_ms=round(sorted(times)[56], 2),
    )


def check_selection(wid):
    # The first paragraph scrolls completely outside the mounted list.
    x(
        "mousemove",
        30,
        82,
        "mousedown",
        1,
        "sleep",
        0.1,
        "click",
        "--repeat",
        24,
        "--delay",
        75,
        5,
        "sleep",
        0.2,
        "mousemove",
        897,
        610,
        "sleep",
        0.15,
        "mouseup",
        1,
    )
    x("key", "ctrl+c")
    text = sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=3
    ).decode()
    expected = "\n".join(line.lstrip("# ") for line in LINES)
    assert expected.startswith(text) and text.count("\n") > 20, text
    # Change width while scrolled, forcing remeasurement of wrapped rows.
    x("windowsize", wid, 740, 866)
    sleep(0.4)
    image = pixels(30, 90, 620, 510)
    button = np.max(np.abs(image.astype(int) - [33, 55, 83]), axis=2) <= 2
    # Pick a horizontal run in the blank strip at the top of a Copy button.
    y, x0 = np.argwhere(
        np.lib.stride_tricks.sliding_window_view(button, (1, 32)).all(axis=(2, 3))
    )[0]
    x("mousemove", int(30 + x0 + 16), int(90 + y + 3), "click", 1)
    sleep(0.2)
    url = sp.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=3
    ).decode()
    assert (
        url.startswith("https://example.org/")
        and url in text
        and url != "https://example.org/000"
    ), url
    print(
        "Selected",
        text.count("\n") + 1,
        "paragraphs, copied",
        url,
        "after resize",
        flush=True,
    )


def exercise(gui, bin_path, send):
    wid = x("search", "--sync", "--onlyvisible", "--pid", gui).splitlines()[0]
    x("windowmove", wid, 0, 0, "windowfocus", wid, "mousemove", 660, 300)
    name = Path(bin_path).name

    def mark():
        return pixels(30, 81, 1, 1)[0, 0].astype(int)

    wait_for(lambda: np.max(np.abs(mark() - [21, 54, 48])) <= 2, "first green row")
    sleep(0.6)

    def repaint(i):
        sign = "-" if i % 2 == 0 else "+"
        send(f"\x1b[H{sign}".encode())
        expected = [56, 35, 46] if sign == "-" else [21, 54, 48]
        wait_for(lambda: np.max(np.abs(mark() - expected)) <= 2, "PTY repaint")

    measure(name, "update", gui, repaint)

    lib = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    lib.XOpenDisplay.restype = c.c_void_p
    display = c.c_void_p(lib.XOpenDisplay(None))

    def wheel(i):
        old = pixels(30, 85, 200, 90)
        button = 5 if i % 10 < 5 else 4
        xt.XTestFakeButtonEvent(display, button, 1, 0)
        xt.XTestFakeButtonEvent(display, button, 0, 0)
        lib.XFlush(display)
        wait_for(
            lambda: not np.array_equal(old, pixels(30, 85, 200, 90)), "wheel repaint"
        )

    try:
        # Keep the timed alternating sequence away from scroll boundaries.
        x("click", "--repeat", 10, "--delay", 80, 5)
        sleep(0.2)
        measure(name, "wheel", gui, wheel)
    finally:
        lib.XCloseDisplay(display)
    x("click", "--repeat", 27, "--delay", 45, 4)
    sleep(0.35)
    check_selection(wid)


def run():
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit(
            "Use native-ui/tests/run.sh bench/reader.py for a private X display and home."
        )
    report("env", load=os.getloadavg(), cols=100, rows=200)
    path = Path.home() / "reader.sock"
    (Path.home() / "rows").write_bytes("\r\n".join(LINES).encode())
    with process("target/release/gladtermd", "--engine", os.environ["GLADTERM_ENGINE"], path):
        wait_for(path.is_socket, "daemon socket")
        with closing(Client(path)) as api, paint_control(Path.home()) as send:
            sid = api.call(
                op="spawn", argv=["sh", "-ec", PRODUCER], cols=100, rows=200
            )["id"]
            frame = api.see(sid, "199 终端布局")
            assert ["".join(run[1] for run in row) for row in frame["lines"]] == LINES
            for binary in sys.argv[1:] or ["native-ui/target/release/gladterm-ui"]:
                with process(binary, path, str(sid), "--rich") as gui:
                    exercise(gui, binary, send)
            api.call(op="close", id=sid)


if __name__ == "__main__":
    run()
