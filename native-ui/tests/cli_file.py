"""gladterm file in a real window."""

import subprocess as sp
from pathlib import Path

from builtin_views import text_at
from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from editor import clipboard, keys
from flow import click, wait, x

ROOT = HOME.resolve() / "work"


def names(cli, *args):
    result = cli.json("file", "entries", *args)
    return [Path(entry["path"]).name for entry in result["entries"]]


def exercise(cli):
    for path in ("src/inner", "docs"):
        (ROOT / path).mkdir(parents=True)
    for path in ("a.txt", "b.txt", ".hidden", "src/main.rs"):
        (ROOT / path).write_text("one\ntwo wörds\nthree\n")
    before = cli.active()
    assert cli.json("file", "views")["views"] == []
    cli.fails(MISSING, "file", "folder", ROOT)

    # A folder adds a Files view behind the terminal, which keeps the keyboard.
    opened = cli.json("file", "open", ROOT)
    assert opened["kind"] == "files" and opened["path"] == str(ROOT)
    files = opened["view"]
    assert cli.active() == before
    (view,) = cli.json("file", "views")["views"]
    assert view["view"] == files and view["folder"] == str(ROOT)
    cli.fails(MISSING, "file", "refresh", "--view", 987654)
    cli.fails(MISSING, "file", "folder", ROOT / "nothing")
    cli.fails(USAGE, "file", "folder", ROOT / "a.txt")

    # The list of a view that is shown.
    shown = cli.json("file", "show", "--focus")
    assert shown["view"] == files and shown["visible"]
    assert shown["hidden"] and ".hidden" in names(cli)
    cli.json("file", "set", "--hidden", "off")
    listing = names(cli)
    assert "a.txt" in listing and ".hidden" not in listing
    view = cli.json(
        "file", "set", "--hidden", "on", "--mode", "details", "--sort", "size"
    )
    assert (view["hidden"], view["mode"], view["sort"]) == (True, "details", "size")
    assert ".hidden" in names(cli)
    cli.json("file", "set", "--hidden", "off", "--mode", "list", "--sort", "name")
    first = cli.json("file", "entries", "--limit", 2)
    assert len(first["entries"]) == 2 and first["next"] == 2
    cli.fails(USAGE, "file", "entries", "--limit", 0)
    cli.fails(USAGE, "file", "set", "--columns", "nothing")
    assert "size" in cli.text("file", "columns")

    cli.json("file", "expand", ROOT / "src")
    assert "main.rs" in names(cli)
    cli.json("file", "collapse", ROOT / "src")
    assert "main.rs" not in names(cli)
    cli.fails(MISSING, "file", "expand", HOME)
    cli.fails(USAGE, "file", "expand", ROOT / "b.txt")
    assert cli.json("file", "views")["views"][0]["expanded"] == []
    view = cli.json("file", "select", ROOT / "a.txt", ROOT / "b.txt")
    assert sorted(view["selected"]) == [str(ROOT / "a.txt"), str(ROOT / "b.txt")]
    view = cli.json("file", "set", "--filter", "b.t")
    assert view["filter"] == "b.t"
    cli.json("file", "set", "--filter", "")
    # A filter takes the selection only while it hides the entry.
    cli.json("file", "select", ROOT / "a.txt")
    for text, selected in (("a.t", True), ("b.t", False), ("", True)):
        view = cli.json("file", "set", "--filter", text)
        assert view["selected"] == [str(ROOT / "a.txt")] * selected, (text, view)
    # It does not return after the user selected nothing.
    cli.json("file", "set", "--filter", "b.t")
    cli.json("file", "select")
    assert cli.json("file", "set", "--filter", "")["selected"] == []

    # Another folder, back, up and a reveal.
    assert cli.json("file", "folder", ROOT / "src")["folder"] == str(ROOT / "src")
    assert cli.json("file", "folder", "--go", "back")["folder"] == str(ROOT)
    assert cli.json("file", "folder", "--go", "up")["folder"] == str(ROOT.parent)
    view = cli.json("file", "show", ROOT / "src/main.rs")
    assert view["selected"] == [str(ROOT / "src/main.rs")]
    assert cli.json("file", "folder", ROOT)["folder"] == str(ROOT)
    assert cli.json("file", "follow", "fixed")["follow"] == "fixed"
    cli.fails(MISSING, "file", "follow", "session", "--session", 987654)

    # A file opens at a line and column, counted in characters.
    text = ROOT / "a.txt"
    opened = cli.json("file", "open", text, "--line", 2, "--column", 7, "--focus")
    assert opened["kind"] == "editor" and opened["current"]
    (document,) = [
        d for d in cli.json("editor", "list")["documents"] if d["path"] == str(text)
    ]
    assert (document["line"], document["column"]) == (2, 7), document
    cli.fails(MISSING, "file", "open", ROOT / "nothing")
    cli.fails(USAGE, "file", "open", ROOT, "--line", 2)
    # Somebody has the keyboard there now. The next file stays behind.
    opened = cli.json("file", "open", ROOT / "b.txt")
    assert not opened["current"]

    # Changes on the disk. Open documents follow, and nothing is replaced.
    done = cli.json("file", "rename", text, "c.txt")
    text = ROOT / "c.txt"
    assert done["changes"] == [{"path": str(ROOT / "a.txt"), "to": str(text)}]
    assert str(text) in [d["path"] for d in cli.json("editor", "list")["documents"]]
    cli.fails(FAILED, "file", "rename", text, "b.txt")
    cli.fails(USAGE, "file", "rename", text, "x/y")
    cli.json("file", "move", text, "--to", ROOT / "docs")
    assert (ROOT / "docs/c.txt").is_file() and not text.exists()
    # Files offers to undo it, as after a move with the mouse.
    wait("Undo", lambda: text_at((165, 808, 212, 832)))
    click(188, 820)
    wait("undone move", text.is_file)
    assert not (ROOT / "docs/c.txt").exists()
    cli.json("file", "copy", ROOT / "b.txt", "--to", ROOT / "docs")
    # An item that is named twice counts once.
    twice = [ROOT / "b.txt"] * 2
    (copied,) = cli.json("file", "duplicate", *twice)["changes"]
    assert Path(copied["to"]).read_text() == (ROOT / "b.txt").read_text()
    cli.fails(USAGE, "file", "move", ROOT / "b.txt")

    # Standard folders need an option. Without it nothing happens.
    config = HOME / ".config"
    cli.fails(USAGE, "file", "rename", config, "moved")
    cli.fails(USAGE, "file", "move", config, "--to", ROOT)
    cli.fails(USAGE, "file", "trash", config)
    cli.fails(USAGE, "file", "trash", HOME)
    assert config.is_dir()

    properties = cli.json("file", "properties", ROOT / "b.txt")
    assert "size" in [p["column"] for p in properties["properties"]]

    # A failed request leaves the list, and after a click elsewhere the address
    # names the listed folder again.
    def state():
        return cli.json("file", "views")["views"][0]

    cli.json("file", "folder", ROOT)
    cli.json("file", "show", "--focus")
    keys("ctrl+l", "ctrl+a")
    x("type", str(ROOT / "nothing"))
    keys("Return")
    wait("failed request", lambda: "Cannot list" in (state()["notice"] or ""))
    assert state()["folder"] == str(ROOT)
    click(120, 500)  # An empty part of the list.
    sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
    keys("ctrl+l", "ctrl+a", "ctrl+c")
    assert clipboard() == str(ROOT)
    keys("Escape")

    # New files and Move to keep following the terminal.
    assert cli.json("file", "follow", "active")["follow"] == "active"
    wait("folder of the terminal", lambda: state()["folder"] == str(HOME.resolve()))
    cli.json("file", "show", "--focus")
    keys("ctrl+n")
    x("type", "made.txt")
    keys("Return")
    made = HOME.resolve() / "made.txt"
    wait("new file", made.is_file)
    assert state()["follow"] == "active"
    wait("listed file", lambda: "made.txt" in names(cli))
    cli.json("file", "select", made)
    cli.json("file", "show", "--focus")
    keys("ctrl+m")
    x("type", str(ROOT / "docs"))
    keys("Return")
    wait("moved file", (ROOT / "docs/made.txt").is_file)
    assert state()["follow"] == "active"

    # Agents need the permission to change files.
    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    code, _, _ = agent.run("file", "move", ROOT / "b.txt", "--to", ROOT / "src")
    assert code == DENIED and (ROOT / "b.txt").exists()
    code, _, _ = agent.run("file", "trash", ROOT / "b.txt")
    assert code == DENIED and (ROOT / "b.txt").exists()
    code, out, err = agent.run("file", "views", "--json")
    assert code == 0, (out, err)


if __name__ == "__main__":
    main(exercise)
