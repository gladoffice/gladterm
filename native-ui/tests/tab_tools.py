"""Color, duplicate and reopen tabs in a real window."""

import os
from pathlib import Path

from cli import HOME, MISSING, USAGE, main
from flow import capture, return_to_main, screen, tab_menu, title, wait, x
from workspace import palette, send

# The shades for a light and a dark tab.
BLUE = {(0x25, 0x63, 0xEB), (0x60, 0xA5, 0xFA)}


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
    tab_menu(260)
    x("key", "Home", "Down", "Down", "Return")
    title(cli.wid, "Find")
    x("key", "Escape")
    return_to_main(cli.wid)
    x("key", "ctrl+alt+d")
    title(cli.wid, "View")
    x("key", "Escape")
    cli.text("tab", "close", "--tab", 2)


def panes_and_views(cli):
    """Closed panes and docked views return to their places, in order with tabs."""

    def reopen():
        # The window ignores keys until the pane from before is ready.
        x("sleep", 0.5)
        x("key", "ctrl+alt+shift+t")

    def docks():
        found = cli.json("dock", "list")["docks"]
        return [(d["side"], d["size"], d["stacks"]) for d in found]

    def tabs():
        return [t["panes"] for t in cli.json("tab", "list")["tabs"]]

    def close_view(name):
        before = docks()
        cli.json("dock", "show", name, "--focus")
        x("key", "ctrl+shift+w")
        wait(f"{name} closed", lambda: docks() != before)

    def documents():
        found = cli.json("editor", "list")["documents"]
        return [(d["path"], d["current"]) for d in found if d["path"]]

    def files():
        (view,) = cli.json("file", "views")["views"]
        return view["folder"], view["follow"]

    def places():
        return [
            (p["cols"], p["rows"])
            for p in cli.json("pane", "list")["panes"]
            if p["tab"] == 1
        ]

    def nothing():
        result = cli.result("cli", "--window", cli.window, "perform", "tab.reopen")
        assert result.returncode and "Nothing to reopen" in result.stderr, result

    folder = HOME / "views"
    folder.mkdir()
    names = [str(folder / name) for name in ("one.txt", "two.txt")]
    for name in names:
        with open(name, "w") as out:
            out.write("on disk\n")
    ready = "terminal", "wait", "--text", "$ ", "--timeout", 10, "--pane"
    (home,) = tabs()[0]
    cli.text(*ready, home)
    cli.text("terminal", "run", f"cd {folder}", "--pane", home)
    nothing()
    # Files and Sessions share a stack. Editor stands beside them.
    cli.json("dock", "show", "files")
    cli.json("file", "follow", "active")
    wait("folder of the terminal", lambda: files() == (str(folder), "active"))
    # Files stops following behind Sessions.
    cli.json("dock", "show", "sessions")
    for name in names:
        cli.json("file", "open", name, "--keep", "--focus")
    cli.json("editor", "show", names[0], "--focus")
    cli.json("dock", "resize", "left", "--size", 600)
    placed, shown, listed = docks(), documents(), files()
    assert [n for n, _ in shown] == names, (listed, shown)

    # A tab, a view, a pane and two more views. The last one comes first.
    git = cli.json("tab", "new", "--tool", "git", "--focus")["pane"]
    split = ("pane", "split", "down", "--pane", home, "--directory", folder)
    kept = cli.json(*split)
    down = ("pane", "split", "down", "--pane", kept["pane"], "--directory", folder)
    ended = cli.json(*down)
    cli.text(*ready, ended["pane"])
    cli.text("terminal", "run", "echo once >> count", "--pane", ended["pane"])
    wait("command", (folder / "count").exists)
    cli.text("pane", "focus", "--pane", home)
    old = places()
    cli.text("tab", "close", "--pane", git)
    close_view("files")
    cli.text("pane", "close", "--keep", "--pane", kept["pane"])
    cli.text("pane", "close", "--end", "--pane", ended["pane"])
    close_view("editor")
    close_view("sessions")
    assert all(not stacks for _, _, stacks in docks()), docks()
    assert tabs() == [[home]]
    # Moving a view adds nothing.
    reopen()
    wait("Sessions", lambda: any(stacks for _, _, stacks in docks()))
    cli.json("dock", "move", "sessions", "right")
    cli.json("dock", "move", "sessions", "left")
    reopen()
    wait("both files", lambda: documents() == shown)
    reopen()
    wait("ended pane", lambda: len(tabs()[0]) == 2)
    reopen()
    wait("kept pane", lambda: len(tabs()[0]) == 3)
    reopen()
    wait("Files", lambda: docks() == placed)
    assert files() == listed
    capture("reopened")
    reopen()
    wait("Git", lambda: len(tabs()) == 2)
    cli.text("pane", "focus", "--pane", home)
    wait("the same places", lambda: places() == old)
    sessions = cli.json("tab", "list")["tabs"][0]["sessions"]
    assert sessions[1] == kept["session"] and sessions[2] != ended["session"], sessions
    assert (folder / "count").read_text() == "once\n"
    nothing()

    # Hiding adds nothing, and Files that the user opened again is not doubled.
    cli.text("dock", "hide", "sessions")
    nothing()
    close_view("files")
    cli.json("dock", "show", "files")
    assert files() == listed
    nothing()

    # A view that opens again leaves the list at once and pushes out nothing.
    close_view("files")
    for _ in range(10):
        cli.json("dock", "show", "sessions", "--focus")
        x("key", "Escape")
        wait("Sessions closed", lambda: "sessions" not in str(docks()))
    cli.json("dock", "show", "sessions")
    cli.text("dock", "hide", "sessions")
    reopen()
    wait("Files again", lambda: "files" in str(docks()))
    nothing()
    cli.json("tab", "new", "--tool", "sessions")
    cli.text("dock", "hide", "sessions")
    nothing()

    # Text that the user discarded stays away.
    cli.json("editor", "show", names[0], "--focus")
    x("type", "unsaved")
    before = docks()
    x("key", "ctrl+shift+w")
    title(cli.wid, "Unsaved changes")
    x("key", "Left", "Return")  # Don't save
    wait("Editor closed", lambda: docks() != before)
    reopen()
    wait("Editor again", lambda: documents() == shown)
    cli.json("editor", "show", names[0], "--focus")
    assert not any(d["unsaved"] for d in cli.json("editor", "list")["documents"])
    assert Path(names[0]).read_text() == "on disk\n"

    # Leave one tab, and no closed one.
    cli.text("dock", "hide", "left")
    (view,) = tabs()[1]
    cli.json("dock", "move", "git", "bottom")
    assert all(view not in part for part in tabs())
    cli.text("dock", "hide", "bottom")
    for pane in tabs()[0][1:]:
        cli.text("pane", "close", "--end", "--pane", pane)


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
    panes_and_views(cli)

    # Color from the menu, the palette and the command line.
    x("mousemove", 1200, 980)
    before = blue()
    tab_menu(112)
    x("key", "Home", "Down", "Right", "Home", *(["Down"] * 4), "Return")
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
