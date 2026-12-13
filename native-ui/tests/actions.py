"""Use Lua and the Rust SDK on one draft, then try the same scripts read-only."""

import os
import shutil
import signal
import sys
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import CLI, ROOT, capture, click, editable, reader, screen, wait, x

from plugins import choose, command, copy_draft, plugin, title
from tests.test_daemon import visible

PURPLE = (48, 43, 73)


def buttons():
    img = screen()
    for y in range(635, 688):
        # A horizontal line just below the top corners, above the glyphs.
        if any(img.getpixel((col, y)) == PURPLE for col in range(105, 245, 4)):
            row = [img.getpixel((col, y + 4)) == PURPLE for col in range(915)]
            return [
                (i + 10, y + 12)
                for i in range(1, len(row))
                if row[i] and not row[i - 1]
            ]
    return []


def action(index, expected):
    click(*buttons()[index])
    wait(expected, lambda: copy_draft() == expected)
    x("key", "Right")


def rust_process(wid, folder):
    tasks = Path("/proc") / x("getwindowpid", wid) / "task"
    [child] = [
        int(pid)
        for children in tasks.glob("*/children")
        for pid in children.read_text().split()
        if (Path("/proc") / pid / "exe").resolve() == folder / "rust_lens"
    ]
    return child


def faults(api, wid, folder):
    def raw():
        return visible(api.call("poll", id=1, after=0, wait=0))

    title(wid, "Session 1")
    command("n=14; echo $((n*3))")
    wait("first result", lambda: "\n42\n" in raw())
    before = raw()
    choose(wid)
    x("key", "End", "space", "Return")
    wait("native editor", editable)
    x("type", "keep me")
    for fault in [signal.SIGKILL, signal.SIGSTOP]:
        child = rust_process(wid, folder)
        os.kill(child, fault)
        x("key", "alt+1")
        wait("return to grid", lambda: not reader())
        wait("plugin reaped", lambda pid=child: not Path(f"/proc/{pid}").exists())
        command("never run")
        sleep(0.1)
        assert raw() == before
        x("key", 72)
        wait("restart after plugin failure", editable)
        assert copy_draft() == "keep me"
    x("key", 72)
    command("echo $((n*5))")
    wait("original Bash after faults", lambda: "\n70\n" in raw())
    print(
        "Rust crash and hung action reaped, draft recovered and original Bash produced 70"
    )


def exercise(api, wid, script):
    def raw():
        return visible(api.call("poll", id=1, after=0, wait=0))

    title(wid, "Session 1")
    command("n=14; cat guide")
    wait("guide", lambda: "XTerm control" in raw())
    before = raw()
    choose(wid)
    x("key", "Down", "space", "Return")
    wait("Lua actions", lambda: editable() and len(buttons()) == 3)
    x("type", "session scheduling")
    action(
        0,
        "Review the following change for correctness and suggest tests. session scheduling",
    )
    capture("actions")
    x("key", "alt+3")
    wait("Lua shortcut removed template", lambda: copy_draft() == "session scheduling")
    x("key", "Right")
    action(1, "Explain how this works and name one failure case. session scheduling")
    action(2, "session scheduling")
    source = script.read_text()
    script.write_text(
        source.replace(
            "Review the following change for correctness and suggest tests. ",
            "请审查以下改动。",
        ).replace('label = "Review"', 'label = "审查"')
    )
    x("key", 71)
    sleep(0.2)
    action(0, "请审查以下改动。session scheduling")
    choose(wid)
    x("key", "End", "space", "Return")
    wait("Rust SDK actions", lambda: editable() and len(buttons()) == 2)
    action(0, "请审查以下改动。SESSION SCHEDULING")
    action(1, "请审查以下改动。session scheduling")
    # Stall this window's private process between the shortcut and its reply.
    # An edit during that time must win over the delayed uppercase conversion.
    child = rust_process(wid, script.parent)
    os.kill(child, signal.SIGSTOP)
    try:
        x("key", "alt+1", "z")
    finally:
        os.kill(child, signal.SIGCONT)
    sleep(0.15)
    assert copy_draft() == "请审查以下改动。session schedulingz"
    x("key", "alt+1")
    wait("Rust shortcut", lambda: copy_draft() == "请审查以下改动。SESSION SCHEDULINGZ")
    assert raw() == before
    x("key", 72)
    command("echo $((n*4))")
    wait("same process", lambda: "\n56\n" in raw())
    print(
        "Lua templates, hot reload with Chinese text, Rust SDK, no PTY writes, same Bash passed"
    )


def readonly(api):
    with window(
        cli=[
            *CLI,
            "attach",
            "--watch",
            "--rich",
            "--plugin",
            ROOT / "plugins/review.lua",
            "1",
        ]
    ) as wid:
        title(wid, "Watching 1")
        wait("read-only Reader", reader)
        sleep(0.25)
        before = api.call("poll", id=1, after=0, wait=0)
        assert not buttons() and not editable()
        x("key", "alt+1")
        x("type", "hidden")
        x("key", "Return")
        sleep(0.15)
        assert api.call("poll", id=1, after=0, wait=0) == before
        print("Shared Reader never exposes draft actions or sends keystrokes")


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    shutil.copy(ROOT / "tests/guide.txt", Path.home() / "guide")
    with serve() as (_, api):
        shell(api)
        if "--readonly" in sys.argv:
            return readonly(api)
        plugin("install", ROOT / "plugins/review.lua")
        plugin(
            "install", "--native", ROOT / "native-ui/target/release/examples/rust_lens"
        )
        script = Path.home() / ".config/gladterm/plugins/review.lua"
        with window(1) as wid:
            try:
                if "--faults" in sys.argv:
                    return faults(api, wid, script.parent)
                exercise(api, wid, script)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-actions.png")
                raise


if __name__ == "__main__":
    main()
