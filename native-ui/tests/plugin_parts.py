"""A plugin draws parts of the window, and GladTerm draws them again when the
plugin has nothing for them, fails or is turned off. It also keeps a value."""

import json
import os
from time import sleep

from accessibility import Atspi, accessibility_bus
from chat_recovery import ordinary_service
from cli import APP, BASH, HOME, Cli
from crash import window
from flow import (
    at_rest,
    capture,
    click,
    keep_sessions,
    return_to_main,
    screen,
    settings_window,
    terminal_active,
    wait,
    x,
)
from plugin_packages import DOT, PLUGINS, SETTINGS, named, press
from settings_files import copy_json

from tests.test_acp import STATUS_AGENT

# Where "PTY 1" is.
BAR = (18, 842, 62, 862)
PARTS = ("empty-window", "chat-welcome", "tab-content", "status-content")
STATE = HOME / ".local/state/gladterm/plugins/parts.json"

LUA = """
function on(event)
    if event.id == "count" then saved.set({n = (saved.get() or {n = 0}).n + 1}) end
end

function view(ctx)
    local rows = {
        {kind = "icon", file = "dot.svg", label = "Dot in " .. ctx.place, color = "accent"},
        {kind = "text", text = "Mine: " .. ctx.place},
    }
    if ctx.place == "tab-content" then return {kind = "row", gap = 4, children = rows} end
    if ctx.place == "status-content" then
        local n = (saved.get() or {n = 0}).n
        rows[3] = {kind = "button", id = "count", text = "Count " .. n}
    else
        rows[3] = {kind = "button", text = "Add tab", run = {"tab new"}}
    end
    rows[4] = {kind = "original"}
    local kind = ctx.place == "status-content" and "row" or "column"
    return {kind = kind, gap = 8, align = "center", children = rows}
end
"""
# It takes all it can get, without GladTerm's own part.
GREEDY = """
function view(ctx)
    local rows = {}
    for i = 1, 60 do
        rows[i] = {kind = "text", text = "Loud " .. ctx.place, style = "heading"}
    end
    return {kind = "column", children = rows}
end
"""
SECOND = """
function view(ctx) return {kind = "text", text = "Second tab"} end
"""
SWITCHES = [
    getattr(Atspi.Role, role)
    for role in ("SWITCH", "TOGGLE_BUTTON", "CHECK_BOX")
    if hasattr(Atspi.Role, role)
]


def folder(name, parts, source):
    path = PLUGINS / name.lower()
    path.mkdir(parents=True)
    (path / "plugin.toml").write_text(
        f'id = "{name.lower()}"\nname = "{name}"\nversion = "1"\napi = 0\n'
        f"replaces = {json.dumps(parts)}\n"
    )
    (path / "main.lua").write_text(source)
    return path


def exercise(api):
    keep_sessions()
    parts = folder("Parts", PARTS, LUA)
    (parts / "dot.svg").write_text(DOT)
    second = folder("Second", ["tab-content"], SECOND)
    program = HOME / "orchid"
    program.write_text("#!/usr/bin/python3\n" + STATUS_AGENT)
    program.chmod(0o700)
    entry = {"id": "orchid", "name": "Orchid", "program": str(program), "args": []}
    (PLUGINS.parent / "acp.json").write_text(json.dumps([entry]))

    with window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid:
        cli = Cli(api, wid)

        def mine(part):
            return named(f"Mine: {part}")

        def row(name="parts"):
            rows = cli.json("plugin", "status")["folders"]
            return next(row for row in rows if row["name"] == name)

        def saved(name, default):
            known = json.loads(SETTINGS.read_text()) if SETTINGS.exists() else {}
            return known.get(name, default)

        def enabled():
            return saved("enabled_plugins", [])

        def chosen():
            return saved("plugin_parts", {})

        def switch(name):
            before = enabled(), chosen()
            x("key", "ctrl+shift+x")
            assert wait(name, lambda: named(name, *SWITCHES)).do_action(0)
            wait(f"{name} saved", lambda: (enabled(), chosen()) != before)
            capture("-".join(["plugin-switch", *name.lower().replace(":", "").split()]))
            x("windowfocus", "--sync", settings_window(wid), "key", "Escape")
            return_to_main(wid)

        def write(source):
            (parts / "main.lua").write_text(source)
            cli.text("plugin", "reload", "parts")

        def bar():
            """The number of the terminal at the left of the status bar. The tab has
            the same words for a screen reader, so only the picture tells."""
            return screen().crop(BAR).convert("RGB").tobytes()

        def own_bar():
            wait("own status bar", lambda: bar() == own)

        def count(n):
            wait(f"count {n}", lambda: named(f"Count {n}", Atspi.Role.BUTTON))

        # A folder that is off changes nothing.
        wait("terminal", terminal_active)
        at_rest(BAR)
        own = bar()
        assert len(set(own)) > 3
        assert not mine("tab-content")
        switch("Parts")
        for part in ("tab-content", "status-content"):
            wait(part, lambda p=part: mine(p))
        wait("another status bar", lambda: bar() != own)
        assert row()["state"] == "running"
        capture("plugin-places-terminal")

        def offers_off():
            x("mousemove", 90, 30, "click", 3)
            wait("the menu", lambda: named("Rename tab"))
            offers = named("Turn off this plugin")
            x("key", "Escape")
            wait("no menu", lambda: not named("Rename tab"))
            return bool(offers)

        # The tab is still a tab, whatever is in it.
        assert offers_off()

        # The value outlives a reload and the switch.
        count(0)
        assert not STATE.exists()
        for n in (1, 2):
            sleep(1)
            press(f"Count {n - 1}", Atspi.Role.BUTTON)
            count(n)
        assert json.loads(STATE.read_text()) == {"n": 2}
        write(LUA)
        count(2)
        switch("Parts")
        wait("nothing of it", lambda: not mine("status-content"))
        own_bar()
        assert row()["state"] == "off"
        switch("Parts")
        count(2)
        # Nobody overwrites a value that cannot be read.
        STATE.write_text("{")
        cli.text("plugin", "reload", "parts")
        wait("stopped", lambda: row()["state"] == "failed")
        assert "saved state" in row()["error"] and STATE.read_text() == "{"
        wait("nothing of it", lambda: not mine("status-content"))
        own_bar()
        STATE.write_text('{"n": 7}')
        cli.text("plugin", "reload", "parts")
        count(7)

        # The one that was turned on last draws a part that both replace.
        switch("Second")
        wait("the second", lambda: named("Second tab"))
        assert not mine("tab-content") and mine("status-content")

        # The user can give it to the other one, to GladTerm and back.
        switch("Parts: Tab title")
        wait("the first", lambda: mine("tab-content"))
        assert not named("Second tab") and chosen() == {"tab-content": "parts"}
        switch("Parts: Tab title")
        wait("own tab", lambda: not mine("tab-content"))
        assert not named("Second tab") and chosen() == {"tab-content": ""}
        switch("Second: Tab title")
        wait("the second again", lambda: named("Second tab"))
        (second / "main.lua").write_text("function view() error('no') end")
        cli.text("plugin", "reload", "second")
        wait("stopped", lambda: row("second")["state"] == "failed")
        wait("own tab", lambda: not named("Second tab"))
        assert not mine("tab-content")
        # Saving the JSON text from before does not turn it on again.
        x("key", "ctrl+comma")
        settings_window(wid)
        x("key", "ctrl+2", "sleep", 0.5)
        click(804, 131)
        wait("the JSON text", lambda: '"second"' in copy_json())
        cli.text("plugin", "off", "second")
        x("key", "ctrl+s")
        return_to_main(wid)
        assert enabled() == ["parts"]
        wait("the first again", lambda: mine("tab-content"))

        cli.text("tab", "new", "--agent", "orchid", "--focus")
        wait("welcome", lambda: mine("chat-welcome"))
        # What GladTerm drew stands below it. Chat itself has the name of the agent.
        assert named("Send a prompt here. Press F6 for the connection log.")
        capture("plugin-places-chat")
        write(GREEDY)
        wait("a loud tab", lambda: named("Loud tab-content"))
        click(90, 30)
        wait("the first tab", terminal_active)
        x("type", "touch typed")
        x("key", "Return")
        # Its part ends where the bar does.
        wait("a loud bar", lambda: named("Loud status-content"))
        assert len(screen().crop((20, 300, 900, 835)).getcolors()) == 1
        wait("the terminal has the keyboard", (HOME / "typed").exists)
        capture("plugin-places-greedy")

        # Nothing to draw and an error bring the parts back.
        write("function view(ctx) return nil end")
        own_bar()
        wait("own tab", lambda: not named("Loud tab-content"))
        assert row()["state"] == "running" and not offers_off()
        for broken in (
            "function view(ctx) error('no') end",
            "function view(ctx) while true do end end",
            "function view(ctx) return {kind = 'original', text = 'no'} end",
        ):
            write(LUA)
            wait("mine again", lambda: mine("status-content"))
            write(broken)
            wait("stopped", lambda: row()["state"] == "failed")
            wait("nothing of it", lambda: not mine("status-content"))
            own_bar()

        # The start page, with a button for a new tab.
        write(LUA)
        for tab in reversed(cli.json("tab", "list")["tabs"]):
            cli.text("tab", "close", "--end", "--tab", tab["tab"])
        wait("empty window", lambda: mine("empty-window"))
        assert named("Homepage")
        capture("plugin-places-window")
        # A button that has just come does not count a click.
        sleep(1)
        press("Add tab. Runs: gladterm tab new", Atspi.Role.BUTTON)
        wait("a terminal", terminal_active)
        wait("its tab", lambda: mine("tab-content"))
        cli.text("plugin", "off", "parts")
        wait("nothing of it", lambda: not mine("tab-content"))
        assert enabled() == [] and STATE.exists()
        cli.text("plugin", "remove", "parts")
        assert not STATE.exists()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    try:
        with ordinary_service() as api:
            exercise(api)
    finally:
        bus.down()
    print("A plugin replaced four parts, gave them back and kept its value.")
