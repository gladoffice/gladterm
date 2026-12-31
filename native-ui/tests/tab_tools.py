"""Color, duplicate and reopen tabs in a real window."""

import os

from cli import HOME, MISSING, USAGE, main
from flow import capture, return_to_main, screen, title, wait, x
from workspace import palette, send

# The shades for a light and a dark tab.
BLUE = {(0x25, 0x63, 0xEB), (0x60, 0xA5, 0xFA)}


def tab_menu(left, *keys):
    """Keys that come before the menu shows would go elsewhere."""

    def shown():
        return screen().crop((0, 60, 500, 500)).tobytes()

    before = shown()
    x("mousemove", left, 28, "click", 3, "mousemove", 1200, 980)
    wait("menu of the tab", lambda: shown() != before)
    x("key", "Home", *keys)


def plugin_tab(cli):
    views = HOME / ".config/gladterm/views"
    views.mkdir(exist_ok=True)
    (views / "demo.lua").write_text(
        'function view(event) return {{kind="heading", text="Demo"}} end'
    )
    name = cli.json("dock", "show", "plugin:demo")["name"]
    cli.json("dock", "move", name, "tab", "--focus")
    reason = "This tab has no panes to duplicate."
    assert reason in cli.fails(MISSING, "tab", "duplicate", "--tab", 2)
    result = cli.result("cli", "--window", cli.window, "perform", "tab.duplicate")
    assert result.returncode and reason in result.stderr, result

    # Down skips both disabled actions (Duplicate and Reopen) and reaches Search.
    tab_menu(260, "Down", "Down", "Return")
    title(cli.wid, "Find")
    x("key", "Escape")
    return_to_main(cli.wid)
    x("key", "ctrl+alt+d")
    title(cli.wid, "View")
    x("key", "Escape")
    cli.text("tab", "close", "--tab", 2)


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

    (first,) = tabs()
    home = first["pane"]
    assert first["color"] == "none"
    assert "no closed tab" in cli.fails(MISSING, "tab", "reopen")

    plugin_tab(cli)

    # Color from the menu, the palette and the command line.
    x("mousemove", 1200, 980)
    before = blue()
    tab_menu(112, "Down", "Right", "Home", *(["Down"] * 4), "Return")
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
    right = cli.json(
        "pane", "split", "right", "--pane", tab["pane"], "--directory", other
    )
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
    capture("tab-colors")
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
    moved = cli.json(*("tab", "move", "--pane", copy["pane"], "--to-window", window))
    away = cli.json("tab", "list", "--window", window)["tabs"]
    assert away[moved["tab"] - 1]["color"] == "green"
    cli.fails(MISSING, "tab", "reopen")

    # Editor returns with its files in the same order.
    files = [str(work / name) for name in ("a.txt", "b.txt", "c.txt")]
    pane = cli.json("tab", "new", "--tool", "editor", "--focus")["pane"]
    for file in files:
        with open(file, "w") as out:
            out.write("text\n")
        cli.json("file", "open", file, "--keep", "--focus")

    def documents():
        found = cli.json("editor", "list")["documents"]
        return [(d["path"], d["current"]) for d in found if d["path"]]

    cli.json("editor", "show", files[1], "--focus")
    before = documents()
    assert sorted(before) == [(f, f == files[1]) for f in files], before
    cli.text("tab", "close", "--pane", pane)
    assert documents() == []
    tool = cli.json("tab", "reopen", "--focus")
    assert tool["session"] is None and tabs()[tool["tab"] - 1]["tool"] == "editor"
    wait("files are back", lambda: documents() == before)
    shown = cli.json("editor", "show", files[2], "--focus")
    assert shown["path"] == files[2] and shown["shows"] == "text", shown


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Use native-ui/tests/run.sh")
    config = HOME / ".config/gladterm"
    config.mkdir(parents=True, exist_ok=True)
    (config / "keys.json").write_text('{"tab.duplicate":"ctrl-alt-d"}')
    main(exercise, keep=False)
