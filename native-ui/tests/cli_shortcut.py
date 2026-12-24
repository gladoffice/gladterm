"""gladterm shortcut in a real window."""

import json

from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import wait, x

FILE = HOME / ".config/gladterm/keys.json"


def saved():
    return json.loads(FILE.read_text())


def shortcut(cli, action):
    rows = cli.json("shortcut", "list")["shortcuts"]
    return next(row for row in rows if row["action"] == action)


def exercise(cli):
    """Test each command, a wrong target, a denied caller and the focus."""
    pane, window = cli.active(), x("getwindowfocus")
    row = shortcut(cli, "tab.new")
    assert row["keys"] == row["default"] == ["ctrl-shift-t"] and not row["custom"]
    assert cli.text("shortcut", "find", "Ctrl-Shift-T").strip() == "tab.new"
    assert cli.json("shortcut", "find", "ctrl-alt-1")["reserved"]
    assert cli.json("shortcut", "find", "ctrl-alt-y")["action"] is None
    assert cli.text("shortcut", "find", "Ctrl+Shift+T").strip() == "tab.new"
    assert cli.json("shortcut", "find", "ctrl++")["key"] == "ctrl-+"
    assert "tab.new" in cli.text("shortcut", "list", "Ctrl+Shift+T")
    cli.fails(USAGE, "shortcut", "find", "ctrl+")
    assert "tab.new" in cli.text("shortcut", "list", "new tab")
    assert cli.text("shortcut", "conflicts").strip() == "No conflicts."

    rules(manage="deny")
    code, _, error = Agent(cli.api).run("shortcut", "set", "tab.new", "ctrl-alt-y")
    assert code == DENIED and "does not allow" in error, (code, error)
    cli.fails(MISSING, "shortcut", "set", "tab.nothing", "ctrl-alt-y")
    cli.fails(FAILED, "shortcut", "set", "tab.new", "y")
    cli.fails(FAILED, "shortcut", "set", "tab.new", "ctrl-alt-1")
    cli.fails(USAGE, "shortcut", "set", "tab.new", "ctrl-nothing")
    taken = cli.fails(FAILED, "shortcut", "set", "tab.new", "ctrl-shift-f")
    assert "Search in terminal" in taken
    assert not FILE.exists()

    # The new key works at once and the old one no longer does.
    new = cli.json("shortcut", "set", "pane.split_right", "Ctrl-Alt-Y")
    assert new["keys"] == ["ctrl-alt-y"] and new["custom"]
    assert saved() == {"pane.split_right": "ctrl-alt-y"}
    assert cli.active() == pane and x("getwindowfocus") == window
    x("key", "ctrl+alt+y")
    wait("a split", lambda: len(cli.json("pane", "list")["panes"]) == 2)

    cli.text("shortcut", "remove", "terminal.find")
    assert shortcut(cli, "terminal.find")["keys"] == []
    cli.text("shortcut", "set", "tab.new", "ctrl-shift-f")
    found = cli.json("shortcut", "conflicts")
    assert found == {"conflicts": [], "problem": None}
    cli.fails(FAILED, "shortcut", "reset", "terminal.find")
    custom = cli.json("shortcut", "list", "--custom")["shortcuts"]
    assert {row["action"] for row in custom} == set(saved())

    # An action can have several keys. The first one is for menus.
    several = "ctrl-shift-u", "ctrl-alt-y"
    assert cli.json("shortcut", "set", "pane.split_right", *several)["keys"] == [
        *several
    ]
    added = cli.json("shortcut", "add", "pane.split_right", "ctrl-alt-shift-y")
    assert added["keys"] == [*several, "ctrl-alt-shift-y"]
    assert saved()["pane.split_right"] == added["keys"]
    cli.fails(FAILED, "shortcut", "add", "pane.zoom", "ctrl-alt-y")
    cli.fails(FAILED, "shortcut", "remove", "pane.split_right", "ctrl-alt-j")
    cli.fails(USAGE, "shortcut", "add", "pane.zoom")
    left = cli.json("shortcut", "remove", "pane.split_right", *several)
    assert left["keys"] == ["ctrl-alt-shift-y"]
    assert saved()["pane.split_right"] == "ctrl-alt-shift-y"
    cli.text("shortcut", "remove", "pane.split_right")
    assert saved()["pane.split_right"] == ""
    # The defaults stay beside an added key.
    assert cli.json("shortcut", "add", "pane.zoom", "ctrl-alt-j")["keys"] == [
        *shortcut(cli, "pane.zoom")["default"],
        "ctrl-alt-j",
    ]

    copy = HOME / "keys-copy.json"
    cli.text("shortcut", "export", copy)
    cli.fails(FAILED, "shortcut", "export", copy)
    assert json.loads(copy.read_text()) == saved()
    cli.fails(USAGE, "shortcut", "reset")
    cli.text("shortcut", "reset", "tab.new")
    assert "tab.new" not in saved()
    cli.text("shortcut", "reset", "--all")
    assert saved() == {}
    cli.text("shortcut", "import", copy)
    assert saved() == json.loads(copy.read_text())
    known = cli.json("shortcut", "schema")["schema"]["properties"]
    actions = cli.json("shortcut", "list")["shortcuts"]
    assert set(known) == {row["action"] for row in actions} | {"$schema"}
    copy.write_text(json.dumps(saved() | {"$schema": "./keys.schema.json"}))
    cli.text("shortcut", "import", copy)
    assert cli.json("shortcut", "conflicts")["problem"] is None
    cli.text("shortcut", "set", "pane.split_down", "ctrl-alt-z")
    assert saved()["$schema"] == "./keys.schema.json"
    copy.write_text('{"tab.new": "y"}')
    cli.fails(FAILED, "shortcut", "import", copy)
    assert saved()["tab.new"] == "ctrl-shift-f"
    # Another action has the default key of an unchanged one.
    copy.write_text('{"terminal.find": "ctrl-shift-t"}')
    cli.text("shortcut", "import", copy)
    conflict = cli.json("shortcut", "conflicts")["conflicts"]
    assert conflict == [
        {"key": "ctrl-shift-t", "action": "tab.new", "used_by": "terminal.find"}
    ]


if __name__ == "__main__":
    main(exercise)
