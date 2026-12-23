"""Install a local Lua view while Bash runs. Exercise its native buttons in Xvfb."""

import os
import shutil
import subprocess as sp
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard
from flow import ROOT, capture, click, return_to_main, screen, wait, x
from palette import selected_row
from workspace import title

from tests.test_daemon import visible

COPY = classic.SELECTED
SWITCH = classic.ACCENT
RELOAD = classic.CONTROL


def button(color, xpos=910):
    # Find the first painted control. Wrapping depends on the selected font.
    img = screen()
    return next(
        ((xpos, y + 10) for y in range(89, 730) if img.getpixel((xpos, y)) == color),
        None,
    )


def press(color, xpos=910):
    click(*wait(f"control {color}", lambda: button(color, xpos)))


def exercise(api, wid):
    def raw():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def command(text):
        x("type", text)
        x("key", "Return")

    tasks = Path("/proc") / x("getwindowpid", wid) / "task"

    def workers():
        count = 0
        for path in tasks.glob("*/comm"):
            try:
                count += path.read_text().strip() == "gladterm-view"
            except FileNotFoundError:
                continue  # The worker may have stopped since the directory read.
        return count

    wait("attached Bash", lambda: x("getwindowname", wid) == "GladTerm · Session 1")
    command("n=14; echo $((n*2))")
    wait("same Bash before installing", lambda: "\n28\n" in raw())
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    wait("commands painted", selected_row)
    x("type", "snippets")
    wait("no matching command before installation", lambda: not selected_row())
    x("key", "Escape")
    wait("menu closed", lambda: x("getwindowname", wid) == "GladTerm · Session 1")
    views = Path.home() / ".config/gladterm/views"
    views.mkdir(parents=True)
    file = views / "snippets.lua"
    shutil.copy(ROOT / "plugins/views/snippets.lua", file)
    invalid = Path.home() / "not-a-view"
    invalid.write_text("error('must not run')")
    (views / "0-symlink.lua").symlink_to(invalid)
    (views / "1-directory.lua").mkdir()
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    x("type", "snippets")
    wait("installed view listed", selected_row)
    assert workers() == 0
    x("key", "Return")
    return_to_main(wid)
    wait("Git snippets", lambda: button(SWITCH) and button(COPY))
    assert workers() == 1
    capture("dock-plugin")
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unchanged", check=True)
    press(COPY)
    wait(
        "Git command on clipboard", lambda: clipboard() == "git status --short --branch"
    )
    press(SWITCH)
    x(
        "mousemove", 875, 69, "click", 3, "key", "Home", "Return"
    )  # Move to the narrower left dock, keeping the Lua state.
    press(COPY, 220)
    wait("stateful button action", lambda: clipboard() == "cargo check --workspace")
    # Drag the running view into a split. Switching parents must not reset Lua.
    x(
        "mousemove",
        32,
        69,
        "mousedown",
        1,
        "sleep",
        0.1,
        "mousemove",
        917,
        460,
        "sleep",
        0.2,
        "mouseup",
        1,
        "mousemove",
        1200,
        980,
    )
    wait("Lua split", lambda: api.call("poll", id=1, after=0, wait=0)["cols"] == 53)
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"changed", check=True)
    press(COPY)
    wait(
        "same Lua view after the move", lambda: clipboard() == "cargo check --workspace"
    )
    assert workers() == 1
    x("mousemove", 100, 26, "click", 3)
    x("key", "Home", "Down", "Down", "Down", "Return")
    title(wid, "Session 1")
    wait(
        "Lua pinned to right",
        lambda: api.call("poll", id=1, after=0, wait=0)["cols"] > 47,
    )
    assert "cargo check" not in raw() and "git status" not in raw()

    file.write_text("function view(event) while true do end end")
    press(RELOAD)
    wait("runaway view stopped", lambda: not workers() and not button(COPY))
    command("echo $((n*3))")
    wait("Bash after plugin timeout", lambda: "\n42\n" in raw())

    file.write_text("""
function view(event)
    assert(event.kind == "open" and event.root and not event.lines)
    assert(not (io or require or load or dofile or os or debug))
    return {{kind="copy", text="本地文字 ✓"}}
end
""")
    press(RELOAD)
    press(COPY)
    wait("repaired plugin", lambda: clipboard() == "本地文字 ✓")
    assert workers() == 1
    click(922, 69)
    wait("view closed and thread reclaimed", lambda: not workers())
    command("echo $((n*4))")
    wait("same Bash after close", lambda: "\n56\n" in raw())
    print("Local view discovery, actions, copy, timeout, reload and close passed.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(api, wid)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-dock-plugin.png")
                raise
