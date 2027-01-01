"""gladterm plugin in a real window."""

import json
import os
from shutil import copy, copytree

from accessibility import Atspi, GLib, accessibility_bus, descendants
from cli import DENIED, FAILED, HOME, MISSING, ROOT, USAGE, Agent, main
from cli_permission import answer, button
from editor_presses import center
from flow import hold_reader, return_to_main, settings_window, terminal_active, wait, x

CONFIG = HOME / ".config/gladterm"
SETTINGS = CONFIG / "settings.json"
VIEW = """
local count = 0
function view(event)
    if event.id == "more" then count = count + 1 end
    return {
        {kind = "heading", text = "Checks"},
        {kind = "copy", text = "cargo check"},
        {kind = "button", id = "more", text = "Pressed " .. count},
    }
end
"""


def shows(text, count=1):
    """Whether this many parts of the windows have a name with this text."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        names = [node.get_name() or "" for node in descendants(Atspi.get_desktop(0))]
    except GLib.Error:
        return False  # The tree changed.
    return sum(text in name for name in names) >= count


def changed_outside(cli):
    """Settings reads plugins and hosts again when it gets the keyboard."""
    main_window = cli.wid
    x("key", "ctrl+shift+x")
    settings = settings_window(main_window)
    wait("plugins page", lambda: shows("Paste path"))
    assert not shows("Blob")
    x("windowfocus", "--sync", main_window)
    # Without the newer key, so that an older GladTerm can run this test too.
    blob = HOME / "blob"
    copytree(ROOT / "plugins/blob", blob)
    about = blob / "plugin.toml"
    lines = about.read_text().splitlines(keepends=True)
    about.write_text("".join(n for n in lines if not n.startswith("replaces")))
    cli.text("plugin", "install", blob)
    x("windowfocus", "--sync", settings)
    wait("installed plugin", lambda: shows("Blob"))
    x("windowfocus", "--sync", main_window)
    cli.text("plugin", "remove", "blob")
    x("windowfocus", "--sync", settings)
    wait("removed plugin", lambda: not shows("Blob"))

    # What the user entered stays when hosts.json changes. A disk that does not
    # answer holds up nothing, and what the user types meanwhile stays too.
    hosts = CONFIG / "hosts.json"
    lab = {"target": "lab", "socket": "/run/lab"}
    x("key", "ctrl+shift+h")
    wait("hosts page", lambda: shows("Save & connect"))
    x("type", "enter")
    x("windowfocus", "--sync", main_window)
    os.mkfifo(hosts)
    x("windowfocus", "--sync", settings)
    x("type", "ed")
    x("sleep", 0.5)
    cli.json("pane", "list")
    assert not shows("Forget")

    def answer():
        try:
            pipe = os.open(hosts, os.O_WRONLY | os.O_NONBLOCK)
        except OSError:
            return False  # Nobody reads it.
        with os.fdopen(pipe, "w") as file:
            file.write(json.dumps([lab]))
        return True

    wait("Settings to read the file again", answer)
    wait("host from the file", lambda: shows("Forget"))
    hosts.unlink()
    hosts.write_text(json.dumps([lab]))

    # The main window waits for a new title, so it cannot connect.
    x("windowfocus", "--sync", main_window, "key", "ctrl+shift+r", "sleep", 0.5)
    x("windowfocus", "--sync", settings, "key", "Tab")
    x("type", "/run/entered")
    x("key", "Return")
    wait("both hosts", lambda: shows("Forget", 2))
    assert json.loads(hosts.read_text()) == [
        lab,
        {"target": "entered", "socket": "/run/entered"},
    ]
    wait("reason", lambda: shows("Finish the current operation"))

    # Another desktop changes the host while its form is open. The first save
    # shows that and writes nothing.
    x("windowfocus", "--sync", settings)
    x("type", "2")
    x("windowfocus", "--sync", main_window)
    changed = json.dumps([lab, {"target": "entered", "socket": "/run/elsewhere"}])
    hosts.write_text(changed)
    x("windowfocus", "--sync", settings)
    x("sleep", 0.5)  # The list follows, and the form stays.
    x("key", "Return")
    wait("refused save", lambda: shows("This host changed or was removed"))
    assert hosts.read_text() == changed
    # So does another change after the first one.
    changed = changed.replace("elsewhere", "third")
    hosts.write_text(changed)
    x("key", "Return", "sleep", 1)
    assert hosts.read_text() == changed
    assert shows("This host changed or was removed")
    x("key", "Return")
    wait("second save", lambda: "/run/entered2" in hosts.read_text())
    wait("reason again", lambda: shows("Finish the current operation"))
    x("windowfocus", "--sync", main_window, "key", "Escape", "sleep", 0.3)
    x("windowfocus", "--sync", settings)

    # A press on a host does not count for the address that it gets meanwhile.
    # A changed host goes to the end of the list, so keep one that stays in place.
    cli.text("host", "remove", "entered")
    wait("one host", lambda: not shows("Forget", 2))
    forget = wait("Forget", lambda: (node := button("Forget")) and center(node))
    # The place of a button counts from the corner of its window.
    x("mousemove", "--window", settings, *forget, "mousedown", 1, "sleep", 0.2)
    cli.text("host", "set", "lab", "--socket", "/run/other")
    x("sleep", 0.3, "mouseup", 1, "sleep", 0.3)
    assert json.loads(hosts.read_text()) == [{"target": "lab", "socket": "/run/other"}]
    x("key", "Escape")
    return_to_main(main_window)
    hosts.unlink()

    # Settings also opens while the disk with the hosts does not answer.
    os.mkfifo(hosts)
    cli.text("settings", "open", "appearance", "--focus")
    settings_window(main_window)
    cli.json("pane", "list")
    with hold_reader(hosts) as pipe:
        pipe.write(json.dumps([lab]))
    hosts.unlink()
    x("key", "Escape")
    return_to_main(main_window)


def exercise(cli):
    def script(name):
        scripts = cli.json("plugin", "status")["scripts"]
        return next((s for s in scripts if s["name"] == name), None)

    assert cli.json("plugin", "status") == {"scripts": [], "folders": []}
    folder = cli.text("plugin", "folder", "view").strip()
    assert folder == str(CONFIG / "views")
    assert not (CONFIG / "views").exists()
    (CONFIG / "views").mkdir()
    (CONFIG / "chat-hooks").mkdir()
    view = CONFIG / "views/review.lua"
    view.write_text(VIEW)
    copy(ROOT / "plugins/chat-hooks/10-privacy.lua", CONFIG / "chat-hooks")

    # Looking at the list runs nothing.
    assert script("review")["state"] == "installed"
    assert script("10-privacy")["kind"] == "hook"
    cli.fails(MISSING, "plugin", "show", "review")
    cli.fails(MISSING, "plugin", "open", "nothing")

    # A view opens without the keyboard and answers its buttons.
    active = cli.active()
    cli.text("plugin", "open", "review")
    assert script("review")["state"] == "open"
    assert cli.active() == active and terminal_active()
    x("type", "echo typed-here > kept")
    x("key", "Return")
    wait("keyboard stays in the shell", (HOME / "kept").exists)
    rows = cli.json("plugin", "show", "review")["rows"]
    assert [row["kind"] for row in rows] == ["heading", "copy", "button"]
    assert "[more] Pressed 1" in cli.text("plugin", "press", "review", "more")
    assert "[more] Pressed 2" in cli.text("plugin", "press", "review", "more")
    cli.fails(MISSING, "plugin", "press", "review", "less")
    cli.text("plugin", "open", "review")
    assert "Pressed 2" in cli.text("plugin", "show", "review")

    # An error in the file is the result, and a fixed file works again.
    view.write_text("function view() return {} end")
    assert "1–64" in cli.fails(FAILED, "plugin", "reload", "review")
    assert script("review")["state"] == "failed"
    assert "1–64" in script("review")["error"]
    view.write_text(VIEW)
    cli.text("plugin", "reload", "review")
    assert "Pressed 0" in cli.text("plugin", "show", "review")

    # window-events reports why it stopped.
    cli.fails(MISSING, "plugin", "reload", "window-events")
    events = CONFIG / "window-events.lua"
    events.write_text("function window(e) return {title = 'Mine ' .. e.tab} end")
    cli.text("plugin", "reload", "window-events")
    wait("title", lambda: x("getwindowname", cli.wid) == "Mine 1")
    assert script("window-events")["state"] == "running"
    events.write_text("function window(e) error('broken on purpose') end")
    cli.text("plugin", "reload", "window-events")
    wait("failure", lambda: script("window-events")["state"] == "failed")
    assert "broken on purpose" in script("window-events")["error"]

    # Adapters: the older commands still work, update needs --yes.
    source = HOME / "length.chat.lua"
    copy(ROOT / "plugins/length.chat.lua", source)
    cli.fails(MISSING, "plugin", "update", source, "--yes")
    assert cli.text("plugin", "install", source).startswith("Installed ")
    installed = CONFIG / "plugins/length.chat.lua"
    assert cli.text("plugin", "list") == f"Adapter\t{installed}\n"
    # These know no --json.
    for code, text, *args in (
        (MISSING, "plugin list", "remove", "nope"),
        (MISSING, "plugin list", "remove", "nope.chat.lua"),
        (MISSING, "plugin list", "remove", installed),
        (MISSING, "does not exist", "install", HOME / "nope.chat.lua"),
        (MISSING, "plugin list", "replay", "nope", HOME / "events.jsonl"),
        (USAGE, "Usage", "remove"),
    ):
        p = cli.result("plugin", *args)
        assert (p.returncode, text in p.stderr) == (code, True), (args, p.stderr)
    before = installed.read_text()
    source.write_text(before + "-- New\n")
    assert "--yes" in cli.fails(USAGE, "plugin", "update", source)
    assert installed.read_text() == before

    # An agent may look. Running and replacing code is up to the user.
    settings = json.loads(SETTINGS.read_text())
    rules = {"agent_input": "deny", "agent_manage": "deny"}
    SETTINGS.write_text(json.dumps(settings | rules))
    agent = Agent(cli.api)
    window = ("--window", cli.window)
    assert agent.run("plugin", "status", *window)[0] == 0
    for command in (
        ["open", "length"],
        ["press", "review", "more"],
        ["update", source, "--yes"],
    ):
        assert agent.run("plugin", *command, *window)[0] == DENIED, command
    for command in (["install", source], ["remove", "length.chat.lua"]):
        assert agent.run("plugin", *command)[0] == DENIED, command
    assert agent.run("plugin", "list")[0] == 0
    assert installed.read_text() == before
    assert "Pressed 0" in cli.text("plugin", "show", "review")

    cli.text("plugin", "update", source, "--yes")
    assert installed.read_text() == before + "-- New\n"
    assert "up to date" in cli.fails(FAILED, "plugin", "update", source, "--yes")

    # install and remove ask the same question for an agent, each time.
    SETTINGS.write_text(json.dumps(settings))
    base = agent.start("plugin", "remove", "length.chat.lua")
    answer("Deny")
    assert agent.finish(base)[0] == DENIED and installed.exists()
    base = agent.start("plugin", "remove", "length.chat.lua")
    answer("Allow once")
    assert agent.finish(base)[0] == 0 and not installed.exists()
    # What it installs is the text from before the question.
    asked_about = source.read_text()
    base = agent.start("plugin", "install", source)
    wait("question", lambda: button("Allow once"))
    source.write_text(asked_about + "-- Changed behind the question\n")
    answer("Allow once")
    assert agent.finish(base)[0] == 0 and installed.read_text() == asked_about

    # The answer was for one update, and update keeps its text too.
    changed = source.read_text()
    base = agent.start("plugin", "update", source, "--yes", *window)
    wait("question", lambda: button("Allow once"))
    source.write_text(asked_about)
    answer("Allow once")
    assert agent.finish(base)[0] == 0 and installed.read_text() == changed
    base = agent.start("plugin", "remove", "length.chat.lua")
    answer("Deny")
    assert agent.finish(base)[0] == DENIED and installed.exists()

    # An adapter starts in its own tab. The shell keeps the keyboard.
    opened = cli.json("plugin", "open", "length")
    assert opened["pane"] != active and opened["session"]
    assert cli.active() == active
    wait("running adapter", lambda: script("length")["state"] == "open")
    changed_outside(cli)


if __name__ == "__main__":
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
