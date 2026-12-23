"""Color, duplicate and reopen tabs in a real window."""

import os

from cli import HOME, MISSING, USAGE, main
from flow import screen, wait, x
from workspace import palette, send

# The shades for a light and a dark tab.
BLUE = {(0x25, 0x63, 0xEB), (0x60, 0xA5, 0xFA)}


def exercise(cli):
    os.environ["GLADTERM_WINDOW"] = str(cli.window)

    def tabs():
        return cli.json("tab", "list")["tabs"]

    def sessions():
        return {s["id"]: s for s in cli.api.call("list")["sessions"]}

    def folder(session):
        return os.readlink(f"/proc/{sessions()[session]['pid']}/cwd")

    def blue():
        colors = screen().crop((0, 0, 500, 56)).getcolors(1 << 20)
        return sum(n for n, color in colors if color in BLUE)

    def tab_menu(*keys):
        x("mousemove", 112, 28, "click", 3, "mousemove", 1200, 980)
        x("key", "Home", *keys)

    (first,) = tabs()
    home = first["pane"]
    assert first["color"] == "none"
    assert "no closed tab" in cli.fails(MISSING, "tab", "reopen")

    # Color from the menu, the palette and the command line.
    x("mousemove", 1200, 980)
    before = blue()
    tab_menu("Down", "Right", "Home", *(["Down"] * 4), "Return")
    wait("blue tab", lambda: tabs()[0]["color"] == "blue")
    wait("line on the tab", lambda: blue() > before + 100)
    palette(cli.wid, "tab.color", "Session 1")
    x("key", "Home", "Return")
    wait("no color", lambda: tabs()[0]["color"] == "none")
    wait("no line", lambda: blue() == before)
    cli.fails(USAGE, "tab", "color", "pink")

    # A copy has the folders, splits, name and color, but no command.
    work, other = HOME / "work", HOME / "other"
    work.mkdir()
    other.mkdir()
    tab = cli.json("tab", "new", "--directory", work, "--title", "Build")
    right = cli.json("pane", "split", "--pane", tab["pane"], "--directory", other)
    at = ("--pane", tab["pane"])
    cli.text("tab", "color", "green", *at)
    cli.text("terminal", "wait", "--text", "$ ", *at, "--timeout", 10)
    cli.text("terminal", "run", "echo once >> count; mkdir deep; cd deep", *at)
    old = set(sessions())
    copy = cli.json("tab", "duplicate", *at)
    assert copy["tab"] == tab["tab"] + 1 and not copy["active"]
    listed = tabs()[copy["tab"] - 1]
    assert (listed["name"], listed["color"]) == ("Build", "green")
    assert len(listed["sessions"]) == 2 and not old & set(listed["sessions"])
    assert [folder(s) for s in listed["sessions"]] == [str(work / "deep"), str(other)]
    assert (work / "count").read_text() == "once\n"
    assert next(t["pane"] for t in tabs() if t["active"]) == home

    # A session that still runs comes back, at its old position.
    kept = tabs()[tab["tab"] - 1]["sessions"]
    assert kept == [tab["session"], right["session"]]
    cli.text("tab", "close", "--keep", *at)
    wait("tab closed", lambda: len(tabs()) == 2)
    wait("released", lambda: not sessions()[kept[0]]["controlled"])
    back = cli.json("tab", "reopen")
    assert back["tab"] == tab["tab"] and tabs()[back["tab"] - 1]["sessions"] == kept
    assert not back["active"]
    cli.fails(MISSING, "tab", "reopen")

    # An ended one becomes a new shell in the last folder. The shortcut shows it.
    cli.text("tab", "close", "--end", "--pane", back["pane"])
    assert not set(kept) & set(sessions())
    x("key", "ctrl+alt+shift+t")
    wait("tab is back", lambda: len(tabs()) == 3)
    again = tabs()[tab["tab"] - 1]
    assert again["active"] and (again["name"], again["color"]) == ("Build", "green")
    assert [folder(s) for s in again["sessions"]] == [str(work / "deep"), str(other)]
    assert (work / "count").read_text() == "once\n"
    send("touch here")
    wait(
        "keyboard in the reopened tab",
        lambda: (work / "deep/here").exists() or (other / "here").exists(),
    )

    # The color goes to another window with the tab.
    window = cli.json("window", "new")["window"]
    moved = cli.json(
        *("tab", "move", "--pane", copy["pane"], "--to-window", window)
    )
    away = cli.json("tab", "list", "--window", window)["tabs"]
    assert away[moved["tab"] - 1]["color"] == "green"
    cli.fails(MISSING, "tab", "reopen")

    # Files returns to its folder.
    tool = cli.json("tab", "new", "--tool", "files", "--directory", work)
    cli.text("tab", "close", "--pane", tool["pane"])
    tool = cli.json("tab", "reopen")
    assert tool["session"] is None and tabs()[tool["tab"] - 1]["tool"] == "files"


if __name__ == "__main__":
    main(exercise, keep=False)
