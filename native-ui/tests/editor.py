"""Run native-ui/tests/run.sh native-ui/tests/editor.py on an isolated X display."""

import os
import subprocess as sp
import sys
from contextlib import closing
from pathlib import Path
from time import monotonic, sleep

from PIL import ImageGrab

from ui.wire import Connection


def xdo(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True, timeout=15).strip()


def wait_for(what, condition):
    limit = monotonic() + 10
    while not (value := condition()):
        if monotonic() > limit:
            raise TimeoutError(what)
        sleep(0.08)
    return value


def keys(*names):
    xdo("key", "--delay", 80, *names)


def clipboard():
    # The X11 owner may still be updating its targets after the key event.
    def read():
        result = sp.run(
            ["xclip", "-selection", "clipboard", "-o"],
            check=False,
            capture_output=True,
            timeout=4,
        )
        return result if result.returncode == 0 else None

    return wait_for("X11 clipboard", read).stdout.decode()


def check_draft(expected):
    keys("ctrl+a", "ctrl+c")
    wait_for(f"copied draft {expected!r}", lambda: clipboard() == expected)


def exercise(pid):
    win = xdo("search", "--sync", "--onlyvisible", "--pid", pid).splitlines()[0]
    xdo("windowmove", win, 0, 0, "windowfocus", win)
    size = dict(
        line.split("=")
        for line in xdo("getwindowgeometry", "--shell", win).splitlines()
    )
    w, h = int(size["WIDTH"]), int(size["HEIGHT"])

    def screen():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(0, 0, w, h))

    def reader():
        r, g, b = screen().getpixel((w - 138, h - 155))
        return (r, g, b) == (56, 189, 248)

    wait_for("Reader with local draft", reader)
    keys("k", "e", "e", "p")
    check_draft("keep")
    # Leave the draft selected. A new document selection must supersede it.
    # From the title to the right margin after the first URL and its suffix.
    xdo(
        "mousemove",
        30,
        90,
        "mousedown",
        1,
        "sleep",
        0.2,
        "mousemove",
        w - 35,
        177,
        "sleep",
        0.2,
        # Crossing the editor on release must not select text in the draft.
        "mousemove",
        30,
        h - 112,
        "sleep",
        0.2,
        "mouseup",
        1,
    )
    keys("ctrl+c")
    lines = Path("tests/guide.txt").read_text().splitlines()[:3]
    selected = "\n".join(line.lstrip("# ") for line in lines)
    actual = clipboard()
    assert actual == selected, (actual, selected)

    xdo("mousemove", w - 339, h - 155, "click", 1)
    sleep(0.3)
    quoted = "".join(f"> {line}\n" for line in selected.splitlines())
    check_draft("keep" + quoted)
    print("Selected and quoted three paragraphs across a Copy button")

    # Overwrite the selected draft via the real clipboard, edit both clusters,
    # then insert a newline and transform the result via the Lens subprocess.
    payload = "/upper café 中文\ne\u0301👩‍💻"
    sp.run(
        ["xclip", "-selection", "clipboard", "-i"], input=payload.encode(), check=True
    )
    keys("ctrl+v", "BackSpace", "BackSpace", "x", "Return", "y")
    edited = "/upper café 中文\nx\ny"
    check_draft(edited)
    xdo("mousemove", w - 207, h - 155, "click", 1)
    sleep(0.6)
    check_draft("CAFÉ 中文\nX\nY")
    print(
        "Edited multi-line Unicode draft, deleted two graphemes and transformed locally"
    )

    # Multi-line paste must leave the local editor active and editable.
    xdo("mousemove", w - 86, h - 155, "click", 1, "mousemove", 0, 0)
    sleep(0.3)
    assert reader(), "Review accepted a multi-line draft"
    keys("Right", "z")
    check_draft("CAFÉ 中文\nX\nYz")
    print("Refused multi-line paste without losing the draft")


def run(binary="native-ui/target/release/gladterm-ui"):
    path = str(Path.home() / "editor.sock")
    with sp.Popen(
        ["target/release/gladtermd", "--engine", os.environ["GLADTERM_ENGINE"], path]
    ) as daemon:
        try:
            wait_for("gladtermd socket", Path(path).is_socket)
            with closing(Connection(path)) as api:
                sid = api.call(
                    "spawn",
                    argv=[
                        "sh",
                        "-ec",
                        "cat tests/guide.txt; exec bash --norc --noprofile -i",
                    ],
                    cols=100,
                    rows=40,
                )["id"]

                def frame():
                    return api.call("poll", id=sid, after=0, wait=0)

                wait_for(
                    "interactive Bash prompt", lambda: "bracketed" in frame()["modes"]
                )
                baseline = frame()
                args = [binary, path, str(sid), "--rich"]
                with sp.Popen(args) as app:
                    try:
                        exercise(app.pid)
                        assert frame() == baseline, (
                            "Local editing changed the Bash screen"
                        )
                    finally:
                        app.terminate()
                api.call("close", id=sid)
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh in an isolated desktop")
    run(*sys.argv[1:])
