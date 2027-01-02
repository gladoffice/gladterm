"""gladterm dock in a real window."""

import classic
from cli import FAILED, HOME, MISSING, USAGE, Agent, main
from flow import screen, wait, x


def views(cli, *args):
    return {v["name"]: v for v in cli.json("dock", "list", *args)["views"]}


def narrow_sessions(cli):
    """A narrow list still names the folder and the process of a session."""
    cli.text("dock", "show", "sessions", "--focus")
    cli.text("dock", "resize", "left", "--size", 240)

    def folder():
        image = screen()
        rows = range(180, 700)
        top = next((y for y in rows if image.getpixel((120, y)) == classic.SELECTED), 0)
        # The word of the action alone would end before this part.
        line = image.crop((95, top + 24, 150, top + 42))
        return top and line.getextrema()[0][1] > 120

    wait("folder and process in a narrow row", folder)
    cli.text("dock", "hide", "left")


def editor_beside_files(cli):
    """A new Editor stands beside Files, unless the command names a place."""
    files = cli.json("dock", "show", "files")["name"]
    cli.json("dock", "resize", "left", "--size", 240)

    def left():
        return cli.json("dock", "list")["docks"][0]

    first = cli.json("dock", "new", "editor")
    assert first["place"] == "left" and first["visible"], first
    assert views(cli)[files]["visible"]
    assert left()["stacks"] == [[files], [first["name"]]], left()
    assert left()["size"] == left()["shown"] == 240 + 6 + 460, left()
    second = cli.json("dock", "new", "editor", "--to", "left")
    assert second["stack"] == [first["name"], second["name"]], second
    cli.text("dock", "resize", files, "--percent", 50)
    cli.text("dock", "hide", second["name"])
    cli.text("dock", "hide", first["name"])
    assert left()["size"] == 240 and left()["stacks"] == [[files]], left()
    assert cli.json("dock", "new", "editor", "--to", "right")["place"] == "right"
    cli.text("dock", "move", "editor", "left", "--split", "right", "--beside", files)
    assert left()["size"] == 560 and len(left()["stacks"]) == 2, left()
    cli.text("dock", "move", "editor", "right")
    assert left()["size"] == 240 and left()["stacks"] == [[files]], left()
    cli.text("dock", "move", "editor", "left", "--beside", files)
    assert left()["size"] == 240 and len(left()["stacks"]) == 1, left()
    cli.text("dock", "hide", "left")


def editor_keeps_keyboard(cli):
    """A tab that closes right after takes nothing from a new Editor."""
    pane = cli.json("tab", "new", "--focus")["pane"]
    cli.json("dock", "show", "editor", "--focus")
    cli.text("tab", "close", "--pane", pane, "--keep")
    x("type", "note")

    def column():
        (document,) = cli.json("editor", "list")["documents"]
        return document["column"]

    wait("text in the Editor", lambda: column() == 5)
    x("key", "ctrl+z")
    wait("an empty Editor", lambda: column() == 1)
    cli.text("dock", "hide", "editor")


def exercise(cli):
    """Test each command, a wrong target, an agent and the focus."""
    listing = cli.json("dock", "list")
    assert listing["window"] == cli.window and listing["views"] == []
    assert [d["side"] for d in listing["docks"]] == ["left", "right", "bottom"]
    assert all(d["shown"] == 0 and d["active"] is None for d in listing["docks"])
    pane = cli.active()
    title = x("getwindowname", cli.wid)

    # Show opens in the usual dock and finds the same view the next time.
    files = cli.json("dock", "show", "files")
    assert files["place"] == "left" and files["visible"], files
    name = files["name"]
    assert name.startswith("files:") and files["stack"] == [name]
    assert cli.json("dock", "show", "files")["name"] == name
    assert cli.json("dock", "show", name)["name"] == name
    assert name == f"files:{files['view']}"
    assert cli.json("dock", "show", files["view"])["name"] == name
    assert cli.active() == pane and x("getwindowname", cli.wid) == title
    # The keyboard still belongs to the shell.
    x("type", "touch typed")
    x("key", "Return")
    wait("keys in the terminal", (HOME / "typed").exists)

    # Several of one kind need their numbers.
    second = cli.json("dock", "new", "files", "--to", "left")
    assert second["stack"] == [name, second["name"]] and second["visible"]
    assert not views(cli)[name]["visible"]
    assert name in cli.fails(USAGE, "dock", "hide", "files")
    cli.fails(MISSING, "dock", "hide", "files:999999")
    cli.fails(MISSING, "dock", "show", "nothing")
    cli.fails(MISSING, "dock", "list", "--window", 1)

    # Order in the stack, a split of the dock and its share.
    moved = cli.json("dock", "move", second["name"], "left", "--position", 1)
    assert moved["stack"] == [second["name"], name], moved
    cli.fails(USAGE, "dock", "move", name, "left", "--position", 0)
    split = cli.json("dock", "move", name, "left", "--split", "down")
    assert split["stack"] == [name] and split["visible"]
    dock = cli.json("dock", "resize", name, "--percent", 30)
    assert dock["stacks"] == [[second["name"]], [name]], dock
    assert cli.json("dock", "balance", "left")["side"] == "left"
    cli.fails(USAGE, "dock", "resize", name, "--size", 300)

    # Sizes have the limits of the mouse.
    assert cli.json("dock", "resize", "left", "--size", 300)["size"] == 300
    assert cli.json("dock", "resize", "left", "--by=-40")["size"] == 260
    assert cli.json("dock", "resize", "left", "--size", 1)["size"] == 170
    assert cli.json("dock", "resize", "left", "--reset")["size"] == 220
    cli.fails(USAGE, "dock", "resize", "left")
    cli.fails(USAGE, "dock", "resize", "left", "--reset", "--size", 300)
    cli.fails(MISSING, "dock", "resize", "right", "--size", 300)

    # A tab of its own does not become the visible tab.
    tab = cli.json("dock", "move", second["name"], "tab")
    assert tab["place"] == "tab" and tab["tab"] == 2 and not tab["visible"], tab
    assert cli.active() == pane
    joined = cli.json("dock", "move", second["name"], "tab", "--beside", pane)
    assert joined["stack"] == [str(pane), second["name"]] and joined["tab"] == 1
    assert not joined["visible"] and cli.active() == pane
    beside = cli.json(
        *("dock", "move", second["name"], "tab"),
        *("--beside", pane, "--split", "right"),
    )
    assert beside["visible"] and beside["stack"] == [second["name"]]
    cli.fails(MISSING, "dock", "move", name, "tab", "--beside", 999)

    # The buttons in the header.
    pinned = cli.json("dock", "pin", second["name"])
    assert pinned["place"] == "right", pinned
    cli.fails(USAGE, "dock", "pin", second["name"], "--to", "left")
    unpinned = cli.json("dock", "unpin", second["name"])
    assert unpinned["place"] == "tab" and unpinned["visible"], unpinned
    cli.fails(USAGE, "dock", "unpin", second["name"])
    cli.text("dock", "hide", second["name"])
    assert list(views(cli)) == [name] and cli.active() == pane

    assert cli.json("dock", "toggle", "sessions")["place"] == "left"
    assert cli.json("dock", "toggle", "sessions")["place"] == "closed"
    # The notifications left the docks. The error names the command that opens them.
    for command in ("show", "toggle", "hide"):
        assert "notification open" in cli.fails(USAGE, "dock", command, "notifications")
    side = cli.json("dock", "sidebar")
    kinds = {v.split(":")[0] for stack in side["stacks"] for v in stack}
    assert kinds == {"files", "git", "sessions"}, side
    git = cli.json("dock", "show", "git", "--focus")
    assert git["visible"] and git["place"] == "left"
    # Files with the keyboard can change its dock, but not leave the keyboard.
    cli.json("dock", "show", name, "--focus")
    assert "--focus" in cli.fails(USAGE, "dock", "move", name, "tab")
    assert "--focus" in cli.fails(USAGE, "dock", "move", name, "window")
    assert cli.json("dock", "move", name, "bottom")["place"] == "bottom"
    assert cli.json("dock", "move", name, "left")["place"] == "left"
    cli.text("dock", "hide", "left")
    cli.fails(MISSING, "dock", "hide", "left")

    narrow_sessions(cli)
    editor_beside_files(cli)
    editor_keeps_keyboard(cli)

    # Another window. From now on each command needs its number.
    own = ("--window", cli.window)
    other = cli.json("dock", "new", "sessions", "--to", "window")["window"]
    there = ("--window", other)
    assert other != cli.window
    (row,) = views(cli, *there).values()
    assert row["place"] == "tab" and row["title"], row
    editor = cli.json("dock", "show", "editor", *own)["name"]
    sent = cli.json("dock", "move", "editor", "right", "--to-window", other, *own)
    assert sent["window"] == other and sent["place"] == "right", sent
    assert editor not in views(cli, *own) and editor in views(cli, *there)
    cli.fails(MISSING, "dock", "show", "files", "--window", 3)
    cli.fails(MISSING, "dock", "move", "editor", "left", "--to-window", 3, *there)
    assert editor in views(cli, *there)

    # Arranging is allowed for an agent.
    code, _, error = Agent(cli.api).run("dock", "show", "files", "--window", cli.window)
    assert code == 0, error

    # An open dialog belongs to the user.
    x("windowfocus", "--sync", cli.wid)
    x("key", "ctrl+shift+r")
    wait(
        "rename dialog", lambda: x("getwindowname", cli.wid) == "GladTerm · Rename tab"
    )
    cli.fails(FAILED, "dock", "show", "git", "--window", cli.window)
    x("key", "Escape")


if __name__ == "__main__":
    main(exercise)
