"""gladterm settings in a real window."""

import json
import os
import shutil
from concurrent.futures import ThreadPoolExecutor
from threading import Barrier

from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import return_to_main, settings_window, title, visible_windows, wait, x
from PIL import ImageGrab, ImageStat

CONFIG = HOME / ".config/gladterm"
FILE = CONFIG / "settings.json"


def saved():
    return json.loads(FILE.read_text())


def read(cli):
    settings = cli.json("settings", "list")["settings"]
    names = {s["setting"] for s in settings}
    assert {"font_size", "language", "close_tab", "font_fallbacks"} <= names
    # The user's file is partial. The rest has its default.
    changed = cli.json("settings", "list", "--changed")["settings"]
    assert {s["setting"] for s in changed} == {"close_tab", "close_window"}
    fonts = cli.json("settings", "list", "--page", "fonts")["settings"]
    assert {s["page"] for s in fonts} == {"fonts"}
    # The former page of notifications is a part of Tools.
    former = cli.json("settings", "list", "--page", "notifications")["settings"]
    assert {s["page"] for s in former} == {"tools"}
    assert {"popup_notifications", "screenshot_folder"} <= {
        s["setting"] for s in former
    }
    found = cli.json("settings", "list", "wheel")["settings"]
    assert "wheel_lines" in {s["setting"] for s in found}
    size = cli.json("settings", "get", "font_size")
    assert (size["min"], size["max"], size["value"]) == (10, 32, 14)
    assert (size["kind"], size["applies"]) == ("integer", "now")
    assert "solid_block" in cli.json("settings", "get", "cursor_shape")["values"]
    assert "Allowed: 10 to 32" in cli.text("settings", "get", "font_size")
    assert cli.json("settings", "get", "agent_manage")["values"] == [
        "ask",
        "allow",
        "deny",
    ]
    assert "gladterm host" in cli.fails(MISSING, "settings", "get", "connections")


def protect(cli):
    """An agent that may change settings still cannot change its permissions."""
    agent = Agent(cli.api)
    rules(manage="deny")
    code, _, error = agent.run("settings", "set", "font_size=20")
    assert code == DENIED and "does not allow" in error, (code, error)
    rules(manage="allow")
    before = FILE.read_bytes()
    grant = HOME / "grant.json"
    grant.write_text('{"agent_input": "allow"}')
    for command in (
        ("set", "agent_input=allow"),
        ("set", "wheel_lines=5", "agent_read=allow"),
        ("reset", "agent_manage"),
        ("reset", "--page", "permissions"),
        ("reset", "--all"),
        ("import", grant),
    ):
        code, _, error = agent.run("settings", *command)
        assert code == DENIED and "agent_" in error, (command, error)
    assert FILE.read_bytes() == before
    code, _, error = agent.run("settings", "set", "wheel_lines=5")
    assert code == 0, error
    # Without permission to write, it can only print.
    rules(input="deny")
    for group in ("settings", "shortcut"):
        copy = HOME / f"agent-{group}.json"
        for replace in ((), ("--replace",)):
            code, *_ = agent.run(group, "export", copy, *replace)
            assert code == DENIED and not copy.exists(), (group, replace)
        assert agent.run(group, "export")[0] == 0
    # The person at the command line may.
    cli.text("settings", "reset", "agent_manage", "agent_input", "wheel_lines")
    assert saved()["agent_manage"] == "ask"


def change(cli):
    protect(cli)
    before = FILE.read_bytes()
    # One wrong value stops all of them.
    for wrong in ("font_size=99", "editor_wrap=on", "cursor_shape=round", "font_size"):
        cli.fails(USAGE, "settings", "set", "wheel_lines=5", wrong)
    cli.fails(FAILED, "settings", "set", "wheel_lines=5", "ui_family=No such font")
    cli.fails(MISSING, "settings", "set", "wheel_lines=5", "nothing=1")
    assert FILE.read_bytes() == before

    pane, window = cli.active(), x("getwindowfocus")
    rows = cli.json("pane", "list")["panes"][0]["rows"]
    done = cli.json("settings", "set", "font_size=24", "restore_layout=false")
    changes = {c["setting"]: c for c in done["changes"]}
    assert changes["font_size"]["old"] == 14 and changes["font_size"]["new"] == 24
    assert changes["font_size"]["applies"] == "now"
    assert changes["restore_layout"]["applies"] == "next_start"
    assert saved()["font_size"] == 24 and saved()["close_tab"] == "keep"
    wait(
        "a larger font leaves fewer rows",
        lambda: cli.json("pane", "list")["panes"][0]["rows"] < rows,
    )
    assert cli.active() == pane and x("getwindowfocus") == window

    cli.text("settings", "set", "chat_fallbacks=Inter,Geist")
    assert saved()["chat_fallbacks"] == ["Inter", "Geist"]
    cli.text("settings", "reset", "font_size", "chat_fallbacks")
    assert saved()["font_size"] == 14 and saved()["chat_fallbacks"] == ["", ""]
    cli.text("settings", "set", "wheel_lines=9")
    cli.text("settings", "reset", "--page", "terminal")
    assert saved()["wheel_lines"] == 3 and saved()["close_tab"] == "ask"
    cli.fails(USAGE, "settings", "reset")
    cli.fails(USAGE, "settings", "reset", "--page", "hosts")
    assert cli.json("settings", "set", "wheel_lines=3") == {"changes": []}


def files(cli):
    cli.text("settings", "set", "wheel_lines=8")
    copy = HOME / "saved.json"
    cli.text("settings", "export", copy)
    assert json.loads(copy.read_text())["wheel_lines"] == 8
    assert json.loads(cli.text("settings", "export"))["wheel_lines"] == 8
    assert "--replace" in cli.fails(FAILED, "settings", "export", copy)
    cli.text("settings", "export", copy, "--replace")
    cli.text("settings", "reset", "wheel_lines")
    cli.text("settings", "import", copy)
    assert saved()["wheel_lines"] == 8
    before = FILE.read_bytes()
    copy.write_text('{"wheel_lines": 4, "font_size": 99}')
    cli.fails(FAILED, "settings", "import", copy)
    copy.write_text('{"wheel_line": 4}')
    cli.fails(MISSING, "settings", "import", copy)
    cli.fails(MISSING, "settings", "import", HOME / "none.json")
    assert FILE.read_bytes() == before
    copy.write_text('{"wheel_lines": 4}')
    cli.text("settings", "import", copy)
    cli.text("settings", "reset", "wheel_lines")


def open_window(cli):
    """Change settings while a person edits others."""
    window = cli.wid
    cli.text("settings", "open", "terminal", "--focus")
    settings_window(window)
    # The fifth control is the stepper of the wheel lines.
    x("key", *(["Tab"] * 5), "sleep", 0.3)

    def desktop():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).tobytes()

    shown = desktop()
    x("key", "Right")
    wait("changed value", lambda: desktop() != shown)
    before = FILE.read_bytes()
    cli.fails(DENIED, "settings", "set", "wheel_lines=9")
    cli.fails(FAILED, "settings", "reset", "--all")
    assert FILE.read_bytes() == before
    cli.text("settings", "set", "bar_size=15")
    assert saved()["wheel_lines"] == 3 and saved()["bar_size"] == 15
    x("key", "ctrl+s")
    return_to_main(window)
    assert saved()["wheel_lines"] == 4 and saved()["bar_size"] == 15

    cli.text("settings", "open", "about")
    wait("Settings", lambda: len(visible_windows(window)) == 2)
    x("windowfocus", "--sync", window)
    cli.text("settings", "open", "fonts")
    assert x("getwindowfocus") == window
    settings_window(window)
    x("key", "Escape", "Escape")
    return_to_main(window)


def search_window(cli):
    """An open search gets a new look although nothing happens in it."""
    window = cli.wid
    x("mousemove", 1250, 990)
    x("key", "ctrl+shift+f")
    search = settings_window(window)
    place = x("getwindowgeometry", "--shell", search).splitlines()
    place = {key: int(value) for key, value in (line.split("=") for line in place)}
    left, top = place["X"], place["Y"]
    box = (left, top, left + place["WIDTH"], top + place["HEIGHT"])
    # The caret of a search with the keyboard would draw it again.
    x("windowfocus", "--sync", window, "sleep", 0.5)

    def brightness():
        picture = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=box)
        return ImageStat.Stat(picture.convert("L")).mean[0]

    assert brightness() < 100
    cli.text("settings", "set", "appearance=light")
    wait("light search window", lambda: brightness() > 180, timeout=5)
    cli.text("settings", "reset", "appearance")
    wait("dark search window", lambda: brightness() < 100, timeout=5)
    x("windowfocus", "--sync", search, "key", "Escape")
    return_to_main(window)


def fonts(cli):
    mono = cli.json("settings", "fonts", "--monospace")["fonts"]
    names = {font["name"] for font in mono}
    assert "JetBrains Mono" in names and "Inter" not in names
    assert cli.text("settings", "fonts", "jetbrains mono").strip() == "JetBrains Mono"
    assert cli.text("settings", "fonts", "no such font").strip() == "No matches."
    assert cli.json("settings", "fonts", "no such font") == {"fonts": []}
    fixed = cli.fails(FAILED, "settings", "set", "font_family=Inter")
    assert "fixed-width" in fixed


def agents(cli):
    known = {a["id"]: a for a in cli.json("settings", "agents")["agents"]}
    assert not known["opencode"]["custom"]
    true = shutil.which("true")
    command = ["--", true, "--api-key", "hidden", "--acp"]
    cli.fails(USAGE, "settings", "set-agent", "mine", "--name", "Mine")
    new = cli.json("settings", "set-agent", "mine", "--name", "Mine", *command)
    assert new["command"] == [true, "--api-key", "***", "--acp"]
    assert "hidden" not in cli.text("settings", "agents")
    assert "hidden" in (CONFIG / "acp.json").read_text()
    # What is left out stays.
    cli.text("settings", "set-agent", "mine", "--name", "Other")
    entry = json.loads((CONFIG / "acp.json").read_text())[0]
    assert (entry["name"], entry["args"][1]) == ("Other", "hidden")
    logo = HOME / "logo.svg"
    logo.write_text('<svg xmlns="http://www.w3.org/2000/svg"')
    cli.fails(FAILED, "settings", "set-agent", "mine", "--svg", logo)
    for bad in ("Bad Name", "codex"):
        message = cli.fails(USAGE, "settings", "set-agent", bad, "--", true)
        assert bad in message and "letters" in message, message
    cli.fails(FAILED, "settings", "set-agent", "mine", "--", "no-such-program")
    cli.fails(FAILED, "settings", "check-agent", "mine")
    cli.text("settings", "remove-agent", "mine")
    cli.fails(MISSING, "settings", "remove-agent", "mine")
    cli.fails(MISSING, "settings", "remove-agent", "opencode")
    terminal_agents(cli, true)


def concurrent_agents(cli):
    # Several clients change existing entries in the same catalog.
    ids = [f"parallel-{i}" for i in range(8)]
    path = CONFIG / "acp.json"
    entries = [
        {"id": key, "name": key, "program": "true", "args": ["x" * 32768]}
        for key in ids
    ]
    path.write_text(json.dumps(entries))
    wait(
        "agents loaded",
        lambda: cli.json("settings", "agents")["agents"][0]["id"] == ids[0],
    )
    start = Barrier(len(ids))

    def change(key):
        start.wait(timeout=10)
        return cli.json("settings", "set-agent", key, "--name", key.upper())["name"]

    with ThreadPoolExecutor(max_workers=len(ids)) as pool:
        accepted = list(pool.map(change, ids))
    assert accepted == [key.upper() for key in ids]
    assert [a["name"] for a in json.loads(path.read_text())] == accepted


def terminal_agents(cli, true):
    """The programs that start in a terminal have a file of their own."""
    acp = (CONFIG / "acp.json").read_text()

    def saved():
        return json.loads((CONFIG / "tui.json").read_text())

    def claude():
        found = cli.json("settings", "agents", "--tui")["agents"]
        return next(a for a in found if a["id"] == "claude")

    edit = ("settings", "set-agent", "claude", "--tui")
    before = claude()
    assert before["command"] == ["claude"] and not before["custom"]
    # A built-in entry stores only what differs.
    cli.text(*edit, "--off", "--", true, "--model", "opus")
    args = ["--model", "opus"]
    assert saved() == [{"id": "claude", "program": true, "args": args, "off": True}]
    assert claude()["off"] and claude()["name"] == "Claude Code"
    cli.text(*edit, "--on")
    assert saved() == [{"id": "claude", "program": true, "args": args}]
    cli.fails(USAGE, *edit, "--on", "--off")
    # Chat passes this option itself.
    cli.fails(FAILED, *edit, "--", "claude", "--settings", "x")
    cli.text("settings", "remove-agent", "claude", "--tui")
    assert saved() == [] and claude() == before
    # The switch needs no installed program, and a reset leaves it alone.
    assert not shutil.which("maki")
    edit = ("settings", "set-agent", "maki", "--tui")
    cli.text(*edit, "--off")
    assert saved() == [{"id": "maki", "off": True}]
    listed = cli.json("settings", "agents", "--tui")["agents"]
    maki = next(a for a in listed if a["id"] == "maki")
    assert maki["off"] and not maki["custom"]  # There is nothing to remove.
    cli.text(*edit, "--name", "Other")
    cli.text("settings", "remove-agent", "maki", "--tui")
    assert saved() == [{"id": "maki", "off": True}]
    cli.fails(MISSING, "settings", "remove-agent", "maki", "--tui")
    cli.text(*edit, "--on")
    assert saved() == []
    assert (CONFIG / "acp.json").read_text() == acp


def repair(cli):
    FILE.write_text("{")
    assert "Fix JSON" in cli.fails(FAILED, "settings", "set", "wheel_lines=5")
    assert FILE.read_text() == "{"
    cli.text("settings", "reset", "--all")
    assert saved()["wheel_lines"] == 3
    assert (CONFIG / "settings.json.backup").read_text() == "{"
    # An earlier backup never blocks the next repair.
    FILE.write_text("{2")
    (CONFIG / "keys.json").write_text("[")
    cli.text("settings", "reset", "--all")
    assert saved()["wheel_lines"] == 3
    assert (CONFIG / "settings.json.backup").read_text() == "{"
    assert (CONFIG / "settings.json.backup-2").read_text() == "{2"
    assert (CONFIG / "keys.json.backup").read_text() == "["


def schema(cli):
    rules = cli.json("settings", "schema")["schema"]["properties"]
    assert set(saved()) <= set(rules)
    for setting in cli.json("settings", "list")["settings"]:
        rule = rules[setting["setting"]]
        if setting["setting"] != "language":
            assert rule["default"] == setting["default"], setting
        if setting["kind"] == "choice":
            assert rule["enum"] == setting["values"], setting
        assert (rule.get("minimum"), rule.get("maximum")) == (
            setting["min"],
            setting["max"],
        )
    # An entry for editors stays.
    FILE.write_text(json.dumps(saved() | {"$schema": "./schema.json"}))
    cli.text("settings", "set", "wheel_lines=6")
    assert saved()["$schema"] == "./schema.json" and saved()["wheel_lines"] == 6
    assert "$schema" not in json.loads(cli.text("settings", "export"))
    cli.text("settings", "reset", "wheel_lines")


def exercise(cli):
    title(cli.wid, "Session 1")
    read(cli)
    change(cli)
    files(cli)
    open_window(cli)
    search_window(cli)
    fonts(cli)
    agents(cli)
    concurrent_agents(cli)
    schema(cli)
    repair(cli)


if __name__ == "__main__":
    main(exercise)
