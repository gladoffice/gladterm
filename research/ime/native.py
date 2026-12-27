"""XTest → Fcitx5/Rime → a real terminal or a local Chat session."""

import argparse
import os
import signal
import subprocess as sp
import sys
from contextlib import ExitStack, chdir, contextmanager, nullcontext
from pathlib import Path
from time import sleep

sys.path.insert(0, str(Path.cwd() / "native-ui/tests"))
import image_edit
from builtin_views import file_row
from crash import serve, window
from editor import check_draft
from flow import (
    CLI,
    TERMINAL_X,
    chat_active,
    child_window,
    click,
    confirm_paste,
    count,
    drag_to_new_window,
    editor_at_right,
    review,
    screen,
    terminal_active,
    terminal_selected,
    title,
    wait,
    x,
)
from harness import plugin, ready
from PIL import Image
from primary import put
from workspace import palette, send

from tests.test_daemon import visible

HOME = Path.home()
SHOTS = Path("native-ui/target").resolve()
INLINE = (HOME / ".config/fcitx5/conf/xim.conf").exists()


def key(*symbols):
    # Use the physical F6 key. Xvfb's US keymap also lists Alt+F6.
    x("key", "--delay", 110, *(72 if s == "F6" else s for s in symbols))
    sleep(0.35)


def activate(name):
    sp.run(["fcitx5-remote", "-s", name], check=True)
    sleep(0.4)
    wait(
        name,
        lambda: sp.check_output(["fcitx5-remote", "-n"], text=True).strip() == name,
    )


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


def terminal(api, case):
    received = HOME / "received"
    api.call(
        "spawn",
        argv=[
            "sh",
            "-ec",
            r"""
        stty raw -echo
        : >received
        printf '\033[?2004hraw> '
        exec tee received
    """,
        ],
        cols=100,
        rows=40,
    )
    with ExitStack() as stack:
        with delayed_xim() if case == "startup" else nullcontext():
            wid = stack.enter_context(window(1))
            wait("terminal", terminal_active)
        if case == "startup":
            # Observe the new context without sending text to the PTY.
            def focused():
                x("key", "Control_L")
                return sp.check_output(["fcitx5-remote"], text=True).strip() == "1"

            wait("XIM connected after early focus", focused)
        key("x", "y")
        wait("raw terminal input", lambda: received.read_bytes() == b"xy")
        activate("rime")
        key(*"nihao")
        assert received.read_bytes() == b"xy"
        key("space")
        expected = "xy你好".encode()
        wait("committed Chinese", lambda: received.read_bytes() == expected)
        wait("visible echo", lambda: "raw> xy你好" in text(api))
        if case == "focus":
            key(*"nihao")
            root = sp.check_output(["xwininfo", "-root"], text=True)
            x("windowfocus", root.split("Window id: ")[1].split()[0])
            sleep(0.5)
            x("windowfocus", wid)
            sleep(0.5)
            assert received.read_bytes() == expected
            # Fcitx5 selects the new input context on its first key event.
            key("Control_L")
            activate("rime")
            key(*"nihao", "space")
            expected += "你好".encode()
        elif case == "windows":
            activate("keyboard-us")
            other = HOME / "other"
            api.call(
                "spawn",
                argv=["sh", "-ec", "stty raw -echo; exec tee other"],
                cols=100,
                rows=40,
            )
            wait("second terminal", other.exists)
            key("ctrl+shift+o")
            title(wid, "Sessions")
            key("End", "Return")
            title(wid, "Session 2")
            drag_to_new_window(260, 26, tabs=2)
            child_window(wid, "Session 2")
            key("Control_L")
            activate("rime")
            key(*"zhongwen", "space")
            wait(
                "Chinese in detached window",
                lambda: other.read_bytes() == "中文".encode(),
            )
            assert received.read_bytes() == expected
            x("windowraise", wid, "windowfocus", wid)
            title(wid, "Session 1")
            key("Control_L")
            activate("rime")
            key(*"nihao", "space")
            expected += "你好".encode()
            wait(
                "Chinese in original window", lambda: received.read_bytes() == expected
            )
            assert other.read_bytes() == "中文".encode()
        elif case == "boundaries":
            put("clipboard", "甲\n乙")
            key(*"nihao", "ctrl+shift+v")
            assert received.read_bytes() == expected
            key("Escape")
            activate("keyboard-us")
            if not review():
                key("ctrl+shift+v")
            wait("review before sending", review)
            assert received.read_bytes() == expected
            confirm_paste()
            expected += "\x1b[200~甲\n乙\x1b[201~".encode()
            wait("one bracketed paste", lambda: received.read_bytes() == expected)
            key("Return")
            assert received.read_bytes() == expected
            key("Escape", "z")
            expected += b"z"
        activate("keyboard-us")
        key("v")
        wait("typing resumed", lambda: received.read_bytes().endswith(b"v"))
        assert received.read_bytes() == expected + b"v", received.read_bytes()


def text(api):
    return visible(api.call("poll", id=1, after=0, wait=0)).strip()


def draft(expected):
    put("clipboard", "not copied")
    check_draft(expected)
    key("Right")


def chat(api, wid, case):
    wait("local Chat", ready)
    original = text(api)
    assert original.endswith("Text>"), original
    key("a", "b")
    activate("keyboard-us")
    if case in {"pane", "split"}:
        palette(wid, "split right", "Session 2")
        other = HOME / "other"
        send('stty raw -echo; exec tee "$HOME/other"')
        wait("second terminal", other.exists)
        click(238, 140)
        title(wid, "Session 1")
        wait("Chat beside a terminal", chat_active)
    activate("rime")
    key(*"nihao", "space")
    draft("ab你好")
    assert text(api) == original

    if case == "history":
        activate("keyboard-us")
        key("ctrl+s", "ctrl+a", "x", "y", "z", "ctrl+s", "ctrl+r")
        activate("rime")
        key(*"nihao", "space")
        activate("keyboard-us")
        key("Return")
        draft("ab你好")
    elif case == "chat-send":
        key("ctrl+a", *"nihao")

        def paused():
            return count((66, 52, 41), (720, 736, 934, 842)) > 400

        wait("paused Send button", paused)
        x("mousemove", 870, 799, "mousedown", 1)
        try:
            wait("composition cancelled before release", lambda: not paused())
        finally:
            x("mouseup", 1)
        activate("keyboard-us")
        draft("ab你好")
        assert text(api) == original
        key("Return")
        wait("one submitted message", lambda: text(api).count("4 characters") == 1)
        assert text(api).count("characters") == 1
        return
    elif case in {"pane", "split"}:
        key(*"nihao")
        if case == "pane":
            click(715, 143)
            assert "Session 1" in x("getwindowname", wid)
        else:
            width = api.call("poll", id=2, after=0, wait=0)["cols"]
            x("windowsize", wid, 1170, 866)
            wait(
                "split resized",
                lambda: api.call("poll", id=2, after=0, wait=0)["cols"] > width,
            )
        key("space")
        activate("keyboard-us")
        draft("ab你好你好")
        assert other.read_bytes() == b""
        click(752, 143)
        title(wid, "Session 2")
        key("z")
        wait("only fresh input in second pane", lambda: other.read_bytes() == b"z")
    elif case in {"tab", "inline-switch", "sessions"}:
        shortcut = "ctrl+shift+o" if case == "sessions" else "ctrl+shift+t"
        key(*"nihao", shortcut)
        assert "Session 1" in x("getwindowname", wid)
        key("space")
        draft("ab你好你好")
        if case != "inline-switch":
            activate("keyboard-us")
        key(shortcut if INLINE else "Escape")
        if case == "sessions":
            title(wid, "Sessions")
            key("Escape")
        else:
            title(wid, "Session 2")
            key("ctrl+Page_Up")
        title(wid, "Session 1")
        wait("initial Chat", chat_active)
        draft("ab你好你好")
        if case == "sessions":
            key("ctrl+shift+w")
            title(wid, "Unsaved drafts")
            key("Escape")
            title(wid, "Session 1")
            draft("ab你好你好")
        elif case == "inline-switch":
            key("F6")
            wait("original terminal", terminal_selected)
            key(*"zhongwen", "space")
            wait(
                "confirmed input reached the terminal",
                lambda: "Text> 中文" in text(api),
            )
            return
    else:
        key(*"nihao")
        if case == "control-queued":
            with delayed_xim():
                key("F6", "space")
            sleep(0.5)
        else:
            if case == "mouse":
                click(TERMINAL_X, 26)
            else:
                key("F6")
            assert chat_active()
            key("Escape" if case == "cancel" else "space")
        activate("keyboard-us")
        draft("ab你好" if case == "cancel" else "ab你好你好")
        assert text(api) == original
        key("F6" if INLINE and case == "pending" else "Escape")
        wait("return to the terminal", terminal_selected)
        key("z")
        wait(
            "only fresh input reached the prompt", lambda: text(api).endswith("Text> z")
        )
        return
    assert text(api) == original


@contextmanager
def capture_failure(case):
    try:
        yield
    except Exception:
        screen().save(SHOTS / f"failed-rime-{case}.png")
        raise


def picture(api):
    folder = HOME / "pictures"
    folder.mkdir()
    file = folder / "a.png"
    Image.new("RGB", (240, 160), image_edit.BASE).save(file)
    original = file.read_bytes()
    api.call("spawn", argv=["cat"], cwd=str(folder), cols=100, rows=40)

    ink = image_edit.inked
    # Files shows the folder that the window starts in.
    with chdir(folder), window(1) as wid, capture_failure("picture"):
        wait("terminal", terminal_active)
        key("ctrl+shift+b")
        sleep(1)
        click(142, file_row(0))
        editor_at_right()
        wait("picture", image_edit.bounds)
        click(*image_edit.PENCIL)
        wait("tools", lambda: count(image_edit.RED, (586, 170, 612, 200)) > 40)
        click(*image_edit.TEXT)
        left, top = 640, 420
        click(left, top)
        wait("caret", ink)
        caret = ink()
        activate("rime")
        key(*"nihao")
        screen().save(SHOTS / "native-rime-picture.png")
        # The candidates are below the caret, not over the text.
        popup = x("search", "--onlyvisible", "--class", "fcitx").splitlines()[-1]
        place = dict(
            line.split("=") for line in x("getwindowgeometry", "--shell", popup).split()
        )
        assert left - 10 <= int(place["X"]) <= left + 90, place
        assert top + 15 <= int(place["Y"]) <= top + 60, place
        if INLINE:
            assert ink() > caret + 20
        key("Escape")
        wait("composition removed", lambda: ink() == caret)
        key(*"nihao", "space")
        wait("committed Chinese", lambda: ink() > caret + 40)
        draft("你好")
        # Compose over a selection in the middle and cancel.
        key("Home", "shift+Right", *"zhong", "Escape")
        draft("你好")
        key("Home", *"zhongwen", "space")
        draft("中文你好")
        activate("keyboard-us")
        key("Escape", "ctrl+s")
        wait("saved", lambda: file.read_bytes() != original)
        title(wid, "Session 1")


def main():
    if not (HOME / "bus.conf").is_file():
        raise SystemExit("Run via research/ime/native.sh")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "case",
        choices=[
            "flow",
            "startup",
            "focus",
            "windows",
            "boundaries",
            "tab",
            "pane",
            "sessions",
            "split",
            "inline-switch",
            "history",
            "chat-send",
            "control-queued",
            "mouse",
            "pending",
            "cancel",
            "picture",
        ],
    )
    case = parser.parse_args().case
    wait(
        "Rime dictionary",
        (HOME / ".local/share/fcitx5/rime/user.yaml").exists,
        timeout=90,
    )
    with serve() as (_, api):
        if case in {"flow", "startup", "focus", "windows", "boundaries"}:
            terminal(api, case)
        elif case == "picture":
            picture(api)
        else:
            plugin("install", Path("plugins/length.chat.lua").resolve())
            app = window(cli=[*CLI, "run", "length"])
            with app as wid, capture_failure(case):
                chat(api, wid, case)
    print(case, "passed")


if __name__ == "__main__":
    main()
