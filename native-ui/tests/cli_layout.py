"""gladterm layout in a real window."""

import json

from cli import BASH, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import wait


def sessions(cli):
    return {s["id"] for s in cli.api.call("list")["sessions"]}


def panes(cli, window):
    """The terminals of a window. The list also has the views in tabs."""
    found = cli.json("pane", "list", "--window", window)["panes"]
    return [pane for pane in found if pane["kind"] == "terminal"]


def exercise(cli):
    """Test each command, a wrong target, a denied agent and the focus."""
    work = HOME / "work"
    work.mkdir()
    own = ("--window", cli.window)
    pane = cli.active()
    cli.text("dock", "show", "files")
    cli.text("dock", "new", "editor", "--to", "tab")

    printed = json.loads(cli.text("layout", "save"))
    assert len(printed["groups"]) == 2 and len(printed["tabs"]) == 1
    assert printed["tabs"][0]["directory"] == str(HOME)
    saved = cli.json("layout", "save", "first")
    assert saved["windows"] == 1 and saved["panes"] == 3 and saved["layout"] is None
    assert "--replace" in cli.fails(FAILED, "layout", "save", "first")
    cli.text("layout", "save", "first", "--replace")
    cli.fails(USAGE, "layout", "save", "../first")
    cli.fails(USAGE, "layout", "save", "first", "--file", "x.json")
    (entry,) = cli.json("layout", "list")["layouts"]
    assert (entry["name"], entry["windows"], entry["panes"]) == ("first", 1, 3)
    shown = cli.text("layout", "show", "first")
    assert f"terminal  {HOME}" in shown and "Left dock" in shown, shown
    cli.fails(MISSING, "layout", "show", "second")

    # The folder comes from the file, and a missing one is not an error.
    printed["tabs"][0]["directory"] = str(work)
    file = HOME / "layout.json"
    file.write_text(json.dumps(printed))
    before = sessions(cli)
    plan = cli.json("layout", "restore", "--file", file, "--dry-run")
    assert plan["dry_run"] and plan["windows"][0]["window"] is None
    (step,) = plan["windows"][0]["panes"]
    assert step["action"] == "start" and step["directory"] == str(work), step
    assert sessions(cli) == before and cli.active() == pane

    # A new window opens. This one keeps everything.
    done = cli.json("layout", "restore", "--file", file)
    (window,) = done["windows"]
    assert window["window"] != cli.window and window["closes"] == 0
    (new,) = sessions(cli) - before
    assert window["panes"][0]["session"] == new
    assert [p["session"] for p in panes(cli, window["window"])] == [new]
    assert [p["pane"] for p in panes(cli, cli.window) if p["active"]] == [pane]
    view = cli.json("dock", "list", "--window", window["window"])["views"]
    old = cli.json("dock", "list", *own)["views"]
    assert len(view) == len(old) == 2
    assert not {v["name"] for v in view} & {v["name"] for v in old}

    everything = cli.json("layout", "save", "--all", *own)
    assert everything["windows"] == 2 and everything["panes"] == 6
    both = HOME / "both.json"
    cli.text("layout", "save", "--all", "--file", both, *own)
    cli.fails(USAGE, "layout", "restore", "--file", both, "--here", *own)
    cli.fails(USAGE, "layout", "restore", "--file", both, "--only", 3, *own)

    # Add the tabs to this window.
    cli.text("layout", "restore", "--file", file, "--here", *own)
    here = panes(cli, cli.window)
    assert len(here) == 2 and [p["pane"] for p in here if p["active"]] == [pane]

    # Replace this window. Its first terminal stays the same pane.
    before = sessions(cli)
    plan = cli.json("layout", "restore", "first", "--replace", "--dry-run", *own)
    assert plan["windows"][0]["panes"][0]["action"] == "keep"
    assert plan["windows"][0]["closes"] == 4, plan
    assert len(panes(cli, cli.window)) == 2
    cli.text("layout", "restore", "first", "--replace", *own)
    (left,) = panes(cli, cli.window)
    assert left["pane"] == pane and left["session"] == 1 and left["active"]
    # The layout replaced the split. The user did not close it.
    again = cli.result("cli", "--window", cli.window, "perform", "tab.reopen")
    assert "Nothing to reopen" in again.stderr, again
    # The other shell only left the window.
    assert sessions(cli) == before

    # The project folder became a link. An added Editor opens the real file.
    real, link = HOME.resolve() / "real", HOME / "linked"
    real.mkdir()
    link.symlink_to(real)
    note = real / "note.txt"
    note.write_text("linked\n")
    linked = json.loads(json.dumps(printed))
    ((key, item),) = linked["tools"]
    shows = {"root": str(link), "file": str(link / note.name), "editor": None}
    linked["docks"] |= {"root": str(link), "panes": [[item["Tool"][1], shows]]}
    linked["tabs"], linked["active"] = [], key
    linked["groups"] = [g for g in linked["groups"] if g["selected"] == key]
    file.write_text(json.dumps(linked))
    cli.text("layout", "restore", "--file", file, "--here", "--focus", *own)
    opened = cli.json("editor", "show", note, "--focus", *own)
    assert opened["path"] == str(note) and opened["shows"] == "text", opened
    listed = cli.json("pane", "list", *own)["panes"]
    spare = next(p["pane"] for p in listed if p["active"])
    cli.text("tab", "close", "--keep", "--pane", spare, *own)

    # A layout keeps the folder that Files showed when it opened the document,
    # because that folder can become a link of its own later.
    app = HOME.resolve() / "app"
    app.mkdir()
    (app / "own.txt").write_text("own\n")
    cli.text("file", "folder", app, *own)
    cli.text("file", "open", app / "own.txt", "--focus", *own)

    def root():
        stored = json.loads(cli.text("layout", "save", *own))["docks"]["panes"]
        shown = (v for _, v in stored if v["file"] == str(app / "own.txt"))
        return next((v["root"] for v in shown), None)

    assert wait("the document in the layout", root) == str(app)

    # Files that are no layouts do not appear in the message.
    wrong = HOME / "wrong.json"
    wrong.write_text('{"token":"secret"}')
    assert "secret" not in cli.fails(FAILED, "layout", "show", "--file", wrong, *own)
    cli.fails(MISSING, "layout", "restore", "--file", HOME / "none.json", *own)

    # An agent may save and look, but not start programs.
    rules(read="deny", input="deny", manage="deny")
    agent = Agent(cli.api)
    before = sessions(cli)
    code, _, error = agent.run("layout", "save", "agent", *own)
    assert code == 0, error
    for command in (
        ("restore", "agent"),
        ("save", "--file", HOME / "agent.json"),
        ("save", "agent", "--replace"),
        ("show", "--file", file),
        ("restore", "--file", file, "--dry-run"),
        ("delete", "agent"),
        ("reset", "--yes"),
    ):
        assert agent.run("layout", *command, *own)[0] == DENIED, command
    assert agent.run("layout", "restore", "agent", "--dry-run", *own)[0] == 0
    assert sessions(cli) == before and not (HOME / "agent.json").exists()

    cli.text("layout", "delete", "agent", *own)
    cli.fails(MISSING, "layout", "delete", "agent", *own)

    # A free session of the layout is attached instead of starting a shell.
    free = cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    layout = json.loads(cli.text("layout", "save", *own))
    layout["tabs"][0]["id"] = free
    for group in layout["groups"]:
        if group["tree"] == {"Pane": 1}:
            group["selected"], group["tree"] = free, {"Pane": free}
    file.write_text(json.dumps(layout))
    plan = cli.json("layout", "restore", "--file", file, "--dry-run", *own)
    assert plan["windows"][0]["panes"][0]["action"] == "attach", plan

    cli.fails(USAGE, "layout", "reset", *own)
    cli.text("layout", "reset", "--yes", *own)
    assert [p["pane"] for p in panes(cli, cli.window)] == [pane]
    assert cli.json("dock", "list", *own)["views"] == []


if __name__ == "__main__":
    main(exercise)
