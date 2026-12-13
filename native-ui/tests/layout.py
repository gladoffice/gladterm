"""Drive Reader with Bash, real files, git diff and a live terminal repaint."""

import os
import sys
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from editor import clipboard
from flow import ROOT, capture, click, reader, screen, wait, x
from PIL import ImageGrab

from plugins import choose, command, copy_draft, plugin, title
from tests.test_daemon import visible

CODE = "fn retries() -> u8 {\n    2\n}"
HUNK = "@@ -1,3 +1,3 @@\n fn retries() -> u8 {\n-    2\n+    5\n }"
NOTES = "任务清单 · 校验重试策略\nhttps://example.org/build/42  Logs"
HOME = Path.home()


def headers():
    img = screen()
    bar = (28, 42, 60)
    return [
        y + 20
        for y in range(60, 810)
        if img.getpixel((32, y)) == bar and img.getpixel((32, y - 1)) != bar
    ]


def drag(start, end):
    x(
        "mousemove",
        30,
        start,
        "mousedown",
        1,
        "sleep",
        0.12,
        "mousemove",
        882,
        end,
        "sleep",
        0.15,
        "mouseup",
        1,
    )
    x("key", "ctrl+c")
    return clipboard()


def builtin():
    x("key", 72)
    wait("fenced source and hunk", lambda: len(headers()) == 2)
    first, second = headers()
    capture("code")
    click(815, first)
    assert clipboard() == CODE
    click(815, second)
    assert clipboard() == HUNK
    click(41, first)
    wait("code folded", lambda: len(headers()) == 2 and headers()[1] < second - 60)
    assert drag(first - 55, first + 38) == "Retry policy\nEnd of example."
    click(41, first)
    wait("code restored", lambda: headers() == [first, second])
    assert (
        drag(first - 55, first + 116) == "Retry policy\n" + CODE + "\nEnd of example."
    )
    print(
        "Source and Git hunk copied exactly. Cross-card selection follows the visible text."
    )


def redraw(api, signal):
    def change():
        os.write(signal, b"next\n")

    x("key", 72)
    wait("live source", lambda: len(headers()) == 1)
    first = headers()[0]
    click(41, first)

    def folded():
        return screen().getpixel((880, first)) == (28, 42, 60)

    wait("closed code block", folded)
    change()
    wait(
        "live footer",
        lambda: "Done." in visible(api.call("poll", id=1, after=0, wait=0)),
    )
    # The footer is a newly printed heading outside the closed block.
    wait(
        "new heading on screen",
        lambda: any(
            n > 10 and rgb == (242, 246, 255)
            for n, rgb in screen()
            .crop((30, first + 60, 200, first + 170))
            .getcolors(100000)
        ),
    )
    assert folded()
    change()
    wait("updated source opened", lambda: not folded())
    click(875, first)
    assert clipboard() == CODE.replace("2", "7")
    print(
        "Unrelated output kept the block folded. In-place PTY edit revealed the new code."
    )


def launch_changes(api):
    fifo = HOME / "next"
    os.mkfifo(fifo)
    fd = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
    script = r"""cat guide.md
read go < next
printf '# Done.\n'
read go < next
printf '\033[4;1H    7\033[K'
read go < next"""
    api.call("spawn", argv=["sh", "-ec", script], cols=100, rows=40)
    wait(
        "visible source",
        lambda: "End of example." in visible(api.call("poll", id=1, after=0, wait=0)),
    )
    return fd


def custom(wid, diff):
    choose(wid)
    x("key", "Down", "space", "Return")
    wait("Lua command cards", lambda: len(headers()) == 3)
    first, second, third = headers()
    capture("layout")
    click(748, first)
    wait(
        "code action on empty draft",
        lambda: copy_draft() == "Explain how this code works.\n" + CODE,
    )
    x("key", "BackSpace")
    click(41, first)
    wait("notes moved up", lambda: len(headers()) == 3 and headers()[1] < second - 60)
    click(270, headers()[1] + 70)
    assert clipboard() == "https://example.org/build/42"
    click(41, first)
    wait("code reopened", lambda: headers() == [first, second, third])
    click(878, second)
    quoted = "".join(f"> {line}\n" for line in NOTES.splitlines())
    assert copy_draft() == quoted
    x("key", "Right")
    x("type", "Why did the retry count change?")
    expected = quoted + "Why did the retry count change?"

    def wide():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(0, 0, 1350, 866))

    x("windowsize", wid, 1350, 866)
    wait("side editor", lambda: wide().getpixel((1150, 400)) == (16, 21, 30))
    click(678, third)
    expected += "\nReview this diff for regressions and missing tests.\n" + diff
    wait("diff action appended to notes", lambda: copy_draft() == expected)
    x("key", "Right")
    if os.getenv("GLADTERM_CAPTURE"):
        sleep(0.2)
        wide().save(ROOT / "docs/images/native-split.png")
    assert copy_draft() == expected
    x("key", "Right", "alt+2")
    flattened = expected.replace("\n", "  /  ")
    wait("flattened draft", lambda: copy_draft() == flattened)
    x("windowsize", wid, 940, 866)
    wait("bottom editor", lambda: screen().getpixel((815, 661)) == (132, 230, 206))
    assert copy_draft() == flattened
    script = HOME / ".config/gladterm/plugins/commands.lua"
    original = script.read_text()
    script.write_text(original.replace("start = #blocks", "start = 999"))
    x("key", 71)
    wait("invalid range paused typing", lambda: not reader())
    command("never run")
    sleep(0.15)
    script.write_text(original)
    x("key", 72)
    wait("recovered plugin", lambda: len(headers()) == 3)
    assert copy_draft() == flattened
    print(
        "Link after reflow, quoted Chinese notes, side editor, draft action and reload recovery passed."
    )


def exercise(api, wid, built_in):
    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def run(text, result):
        command(text)
        wait(text, lambda: result + "\n$" in visible(frame()))

    run("n=14", "n=14")
    x("key", "ctrl+l")
    wait("clean shell", lambda: visible(frame()).strip() == "$")
    if built_in:
        run("cat guide.md", "End of example.")
    else:
        run("cat before.rs", "\n}")
        run("head notes.md", "  Logs")
    run("git diff --no-index before.rs after.rs", "+    5\n }")
    before = frame()
    if built_in:
        builtin()
    else:
        raw = visible(before)
        diff = raw[raw.index("diff --git") : raw.index("\n$", raw.index("diff --git"))]
        custom(wid, diff)
    assert frame() == before
    x("key", 72)
    wait("original grid", lambda: not reader())
    command("echo $((n*3))")
    wait("same shell", lambda: "\n42\n" in visible(frame()))


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    (HOME / "before.rs").write_text(CODE + "\n")
    (HOME / "after.rs").write_text(CODE.replace("2", "5") + "\n")
    (HOME / "guide.md").write_text(
        "# Retry policy\n```rust\n" + CODE + "\n```\nEnd of example.\n"
    )
    (HOME / "notes.md").write_text(NOTES + "\n")
    with serve() as (_, api):
        fd = None
        if "--redraw" in sys.argv:
            fd = launch_changes(api)
        else:
            shell(api)
            if "--builtin" not in sys.argv:
                plugin("install", ROOT / "plugins/commands.lua")
        with window(1) as wid:
            try:
                title(wid, "Session 1")
                if fd is not None:
                    redraw(api, fd)
                else:
                    exercise(api, wid, "--builtin" in sys.argv)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-layout.png")
                raise
            finally:
                if fd is not None:
                    os.close(fd)
