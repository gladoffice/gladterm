"""gladterm tab in a real window."""

import json
import os
import subprocess as sp

from cli import APP, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import wait, x
from workspace import send


def exercise(cli):
    # Later there are several windows.
    os.environ["GLADTERM_WINDOW"] = str(cli.window)

    def tabs():
        return cli.json("tab", "list")["tabs"]

    def titles():
        return [tab["title"] for tab in tabs()]

    def visible():
        return next(tab["pane"] for tab in tabs() if tab["active"])

    def session(number):
        return next(
            (s for s in cli.api.call("list")["sessions"] if s["id"] == number), None
        )

    (first,) = tabs()
    home = first["pane"]
    assert first["tab"] == 1 and first["active"] and first["sessions"] == [1]
    assert first["name"] is None and first["tool"] is None

    # Several calls at once must neither fail nor change the visible tab.
    calls = [
        sp.Popen(
            [APP, "tab", "new", "--title", f"Job {n}", "--json"],
            stdout=sp.PIPE,
            stderr=sp.PIPE,
            text=True,
        )
        for n in range(4)
    ]
    places = []
    for call in calls:
        out, err = call.communicate(timeout=30)
        assert call.returncode == 0, err
        places.append(json.loads(out))
    assert len({place["pane"] for place in places}) == 4
    assert len({place["session"] for place in places}) == 4
    assert not any(place["active"] for place in places)
    assert sorted(titles()[1:]) == [f"Job {n}" for n in range(4)]
    assert visible() == home
    # The keyboard still belongs to the first shell.
    send("touch typed-here")
    wait("keyboard in the first terminal", (HOME / "typed-here").exists)

    # A program, a folder and a position.
    folder = HOME / "work"
    folder.mkdir()
    made = cli.json(
        *("tab", "new", "--directory", folder, "--position", 1),
        *("--title", "Here", "--", "/bin/sh", "-c", "pwd > where; exec sleep 600"),
    )
    assert made["tab"] == 1 and titles()[0] == "Here"
    assert visible() == home
    wait("folder of the program", lambda: (folder / "where").exists())
    wait(
        "path in the file",
        lambda: (folder / "where").read_text().strip() == str(folder),
    )
    tool = cli.json("tab", "new", "--tool", "files")
    assert tool["session"] is None and tabs()[-1]["tool"] == "files"
    assert visible() == home
    cli.fails(USAGE, "tab", "new", "--tool", "git", "--agent", "claude")
    cli.fails(USAGE, "tab", "new", "--position", 0)
    cli.fails(USAGE, "tab", "new", "--watch")
    assert "Unknown agent" in cli.fails(MISSING, "tab", "new", "--agent", "nobody")

    # Titles.
    cli.text("tab", "rename", "Renamed", "--pane", made["pane"])
    assert titles()[0] == "Renamed"
    cli.text("tab", "rename", "--reset", "--pane", made["pane"])
    assert tabs()[0]["name"] is None
    cli.fails(USAGE, "tab", "rename", "--pane", made["pane"])
    cli.fails(FAILED, "tab", "rename", "y" * 81, "--pane", made["pane"])

    # Order and selection.
    count = len(tabs())
    assert cli.json("tab", "move", "--right", "--pane", made["pane"])["tab"] == 2
    assert cli.json("tab", "move", "--left", "--pane", made["pane"])["tab"] == 1
    moved = cli.json("tab", "move", "--position", 99, "--pane", made["pane"])
    assert moved["tab"] == count and visible() == home
    cli.fails(USAGE, "tab", "move", "--pane", made["pane"])
    shown = cli.json("tab", "focus", "--pane", made["pane"])
    assert shown["active"] and visible() == made["pane"]
    assert cli.json("tab", "last")["pane"] == home
    assert cli.json("tab", "previous")["tab"] == count
    assert cli.json("tab", "next")["pane"] == home
    cli.fails(MISSING, "tab", "focus", "--pane", 9999)
    cli.fails(MISSING, "tab", "close", "--keep", "--tab", 99)

    # Two windows.
    other = cli.json("window", "new")
    assert other["window"] != cli.window
    # Typed text must not reach the next tab when the visible one leaves.
    for place in (("--to-window", other["window"]), ("--new-window",)):
        message = cli.fails(USAGE, "tab", "move", "--pane", home, *place)
        assert "--focus" in message
    assert visible() == home
    away = cli.json(
        *("tab", "move", "--pane", made["pane"], "--to-window", other["window"]),
        *("--position", 1),
    )
    assert away["window"] == other["window"] and away["session"] == made["session"]
    assert away["tab"] == 1 and not away["active"]
    assert visible() == home and len(tabs()) == count - 1
    cli.fails(MISSING, "tab", "move", "--pane", home, "--to-window", 1)
    apart = cli.json(
        *("tab", "move", "--window", other["window"], "--pane", away["pane"]),
        "--new-window",
    )
    assert apart["window"] not in (cli.window, other["window"])
    assert apart["session"] == made["session"]

    # Closing: refuse without a decision, keep, attach again and end.
    victim = places[0]
    message = cli.fails(FAILED, "tab", "close", "--pane", victim["pane"])
    assert "--keep" in message and "--end" in message
    cli.text("tab", "close", "--keep", "--pane", victim["pane"])
    wait("session without a tab", lambda: not session(victim["session"])["controlled"])
    again = cli.json("tab", "new", "--attach", victim["session"])
    assert again["session"] == victim["session"]
    assert "already" in cli.fails(FAILED, "tab", "new", "--attach", victim["session"])
    cli.text("tab", "close", "--end", "--pane", again["pane"])
    assert session(victim["session"]) is None
    assert visible() == home

    # An agent may arrange tabs, but not run programs or end sessions here.
    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    code, out, err = agent.run("tab", "new", "--window", cli.window, "--json")
    assert code == 0, err
    own = json.loads(out)
    pane = str(own["pane"])
    for words in (
        ("tab", "new", "--", "true"),
        ("tab", "new", "--agent", "claude"),
        ("tab", "close", "--end", "--pane", pane),
    ):
        code, _, err = agent.run(*words[:2], "--window", cli.window, *words[2:])
        assert code == DENIED, (words, code, err)
    assert session(own["session"])

    # Unsaved text.
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")
    assert editor["active"]
    x("type", "unsaved")
    wait("typed text", lambda: cli.json("editor", "show", "--untitled")["unsaved"])
    message = cli.fails(FAILED, "tab", "close", "--pane", editor["pane"])
    assert "--discard" in message
    code, _, err = agent.run(
        *("tab", "close", "--discard", "--pane", str(editor["pane"])),
        *("--window", cli.window),
    )
    assert code == DENIED, err
    cli.text("tab", "close", "--discard", "--pane", editor["pane"])
    cli.text("tab", "focus", "--pane", home)

    # A dialog of the user stays, and a tab still opens behind it.
    x("key", "ctrl+shift+r")
    wait("rename dialog", lambda: cli.json("window", "get")["blocked"])
    cli.fails(FAILED, "tab", "next")
    behind = cli.json("tab", "new")
    assert not behind["active"] and cli.json("window", "get")["blocked"]
    x("key", "Escape")
    wait("dialog closed", lambda: not cli.json("window", "get")["blocked"])

    cli.text("tab", "close", "--others", "--keep", "--pane", home)
    assert [tab["pane"] for tab in tabs()] == [home]

    # Moving a background tab must leave typing in the pinned Editor.
    background = cli.json("tab", "new")["pane"]
    x("windowraise", cli.wid, "windowfocus", "--sync", cli.wid)
    cli.json("editor", "show", "--focus")
    x("type", "before")
    wait("typing in Editor", lambda: cli.json("editor", "show")["column"] == 7)
    cli.text("tab", "move", "--pane", background, "--to-window", other["window"])
    x("type", "after")
    wait("still in Editor", lambda: cli.json("editor", "show")["column"] == 12)
    cli.text("editor", "save-as", HOME / "typed.txt")
    assert (HOME / "typed.txt").read_text() == "beforeafter"


if __name__ == "__main__":
    main(exercise, keep=False)
