"""Use the plus button to open a shell tab and a managed Claude Code pane."""

import os
import subprocess as sp
from contextlib import closing

import classic
from automation import APP, BASH, HOME
from crash import window
from editor import clipboard
from flow import (
    Connection,
    child_window,
    click,
    colored_mark,
    count,
    dividers,
    drag,
    drag_to_new_window,
    keep_sessions,
    screen,
    wait,
    x,
)
from workspace import send, title

from tests.processes import wait_for_service
from tests.test_daemon import visible


def launcher_visible():
    return count(classic.ACCENT, (116, 105, 332, 310)) > 80


def hover_plus(button_x=224):
    wait(
        "plus painted",
        lambda: (
            screen().crop((button_x - 8, 18, button_x + 8, 34)).getextrema()[1][1] > 110
        ),
    )
    x("mousemove", button_x, 26)
    wait("launcher destinations", launcher_visible)


def hover_panes():
    x("mousemove", 260, 26)
    wait("Left dock selected", lambda: count(classic.ACCENT, (160, 101, 200, 145)) > 65)


def stack_editor_on_files():
    """Open an Editor, which stands beside Files, and drop it on Files as a tab."""
    before = dividers()
    hover_panes()
    click(300, 73)
    # The menu that closes can still cover a line.
    lines = wait(
        "Editor beside Files", lambda: len(d := dividers()) > len(before) and d
    )
    drag(lines[0] + 28, 68, lines[0] // 2, 450)
    wait("Editor on Files", lambda: dividers() == before)


def exercise(api, wid):
    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    title(wid, "Session 1")
    wait("shell", lambda: "bracketed" in frame(1)["modes"])

    def icons(*centers):
        image = screen()
        return all(
            any(hi > 120 for _, hi in image.crop((x - 11, 59, x + 11, 84)).getextrema())
            for x in centers
        )

    hover_plus()
    wait("Terminal and Claude only", lambda: icons(222, 266))
    assert not icons(178) and not icons(310)
    x("mousemove", 550, 350, "key", "Escape")
    wait("launcher dismissed", lambda: not launcher_visible())
    added = ("codex", "agy", "opencode")
    for name in added:
        (HOME / name).symlink_to("/bin/false")
    hover_plus()
    wait("newly installed agents", lambda: icons(156, 200, 244, 288, 332))
    # Clawd has a filled orange body. Codex has a blue square with a gradient.
    wait("Claude Code mascot", lambda: count((217, 119, 87), (189, 59, 211, 84)) > 75)

    def codex_logo():
        pixels = screen().crop((233, 59, 255, 84)).getcolors(1024)
        return sum(n for n, (r, g, b) in pixels if b > 220 and b - r > 60) > 125

    wait("Codex logo", codex_logo)
    wait("Antigravity before OpenCode", lambda: colored_mark((277, 59, 299, 84)))
    screen().save("native-ui/target/launch-menu.png")
    x("mousemove", 332, 73)
    # The command follows the name and extends past the edge of the popup.
    wait(
        "OpenCode command in the tooltip",
        lambda: screen().crop((420, 82, 500, 101)).getextrema()[0][1] > 170,
    )
    x("mousemove", 224, 26)
    for name in added:
        (HOME / name).unlink()
    # Crossing the bottom edge slowly must not run a close timer.
    x("mousemove", 224, 43, "sleep", 0.32, "mousemove", 144, 122, "sleep", 0.35)
    assert launcher_visible(), "moving slowly from + to New tab dismissed the menu"
    x("key", "Escape")
    wait("launcher dismissed", lambda: not launcher_visible())
    assert len(api.call("list")["sessions"]) == 1

    # Files follows the active shell, and stays with it beside other tools.
    (HOME / "first").mkdir()
    (HOME / "second").mkdir()
    send("cd first")
    click(260, 26)

    def at(folder):
        x("key", "ctrl+l", "ctrl+a", "ctrl+c")
        return clipboard() == str(HOME / folder)

    wait("Files starts at the active shell", lambda: at("first"))
    click(620, 340)
    send("cd ../second")
    click(153, 143)
    wait("Files follows cd", lambda: at("second"))
    x("mousemove", 55, 68, "click", 2)  # Close Git first.
    click(204, 68)
    title(wid, "Sessions")
    x("key", "Escape")
    title(wid, "Session 1")
    hover_panes()
    wait(
        "four tools centered over the dock and split rows",
        lambda: icons(220, 260, 300, 340),
    )
    # Stay inside the popup. The terminal's text is visible left of x=150.
    assert not icons(180) and not icons(380)
    screen().save("native-ui/target/launch-panes.png")
    click(220, 73)  # The list icon opens Sessions without starting a shell.
    title(wid, "Sessions")
    assert len(api.call("list")["sessions"]) == 1
    x("key", "Escape")
    title(wid, "Session 1")

    click(224, 26)
    title(wid, "Session 2")
    send("echo cwd=${PWD##*/}")
    wait("New follows the latest cd", lambda: "\ncwd=second\n" in visible(frame(2)))
    assert frame(2)["cols"] == frame(1)["cols"] == 112
    x("key", "ctrl+shift+w")
    title(wid, "Session 1")

    hover_plus()
    # Move directly onto a destination and stay past the close delay.
    x("mousemove", 184, 122, "sleep", 0.3)
    assert launcher_visible(), "launcher closed while hovering over Split left"
    x("click", 1)
    click(266, 73)  # Claude Code is now the only installed agent.
    title(wid, "Session 3")
    wait("managed launch", lambda: "Managed Claude Code" in visible(frame(3)))
    wait("two panes", lambda: frame(1)["cols"] == frame(3)["cols"] == 53)
    hover_plus(260)  # The managed tab has a wider title.
    click(740, 200)  # The first click outside must focus the other pane.
    title(wid, "Session 1")
    send("echo $((8*9))")
    wait("original shell on the right", lambda: "\n72\n" in visible(frame(1)))
    assert "72" not in visible(frame(3))

    # Without another shell here, Files stays with the last one even after the
    # tab containing that shell moves to a separate window.
    click(260, 26)
    wait("Files follows the original shell", lambda: at("second"))
    click(775, 355)
    title(wid, "Session 1")
    drag_to_new_window(106, 26)
    child_window(wid, "Session 1")
    send("cd ../first")
    x("windowraise", wid, "windowfocus", wid)
    click(153, 143)
    wait("Files follows the moved shell", lambda: at("first"))


def main():
    # Exercise the real launcher without loading a personal account.
    program = HOME / "claude"
    program.write_text(
        '#!/bin/sh\n[ "$1" = --settings ] && [ -f "$2" ] || exit 1\n'
        'echo "Managed Claude Code"\nread -r line\n'
    )
    program.chmod(0o700)
    # Only the desktop can see Claude. Launch the same executable through the daemon.
    os.environ["PATH"] = f"{HOME}:{APP.parent}/target/x11/usr/bin:/usr/bin:/bin"
    env = dict(os.environ, SHELL="/bin/bash", PATH="/usr/bin:/bin")
    socket = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME, env=env) as daemon:
        try:
            wait_for_service(daemon, socket)
            with (
                closing(Connection(str(socket))) as api,
                window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid,
            ):
                try:
                    exercise(api, wid)
                except Exception:
                    screen().save("native-ui/target/failed-launch-menu.png")
                    raise
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    keep_sessions()
    main()
