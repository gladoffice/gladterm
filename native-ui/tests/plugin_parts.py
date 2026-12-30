"""A plugin draws the parts of the window that the user chose for it, and GladTerm
draws them again when the plugin has nothing for them, fails or is turned off."""

import json
import os
from time import sleep

from accessibility import Atspi, accessibility_bus
from chat_recovery import ordinary_service
from cli import APP, BASH, HOME, Cli
from crash import window
from flow import (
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

from tests.test_acp import STATUS_AGENT

PARTS = {
    "empty-window": "Replace the empty window",
    "chat-welcome": "Replace the welcome page of Chat",
    "tab-content": "Replace the content of tabs",
    "status-content": "Replace the content of the status bar",
}

LUA = """
function view(ctx)
    local rows = {
        {kind = "icon", file = "dot.svg", label = "Dot in " .. ctx.place, color = "accent"},
        {kind = "text", text = "Mine: " .. ctx.place},
    }
    if ctx.place == "tab-content" then return {kind = "row", gap = 4, children = rows} end
    rows[3] = {kind = "button", text = "Add tab", run = {"tab new"}}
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
SWITCHES = [
    getattr(Atspi.Role, role)
    for role in ("SWITCH", "TOGGLE_BUTTON", "CHECK_BOX")
    if hasattr(Atspi.Role, role)
]


def exercise(api):
    keep_sessions()
    folder = PLUGINS / "parts"
    folder.mkdir(parents=True)
    names = ", ".join(f'"{part}"' for part in PARTS)
    (folder / "plugin.toml").write_text(
        f'id = "parts"\nname = "Parts"\nversion = "1"\napi = 0\nreplaces = [{names}]\n'
    )
    (folder / "main.lua").write_text(LUA)
    (folder / "dot.svg").write_text(DOT)
    program = HOME / "orchid"
    program.write_text("#!/usr/bin/python3\n" + STATUS_AGENT)
    program.chmod(0o700)
    entry = {"id": "orchid", "name": "Orchid", "program": str(program), "args": []}
    (PLUGINS.parent / "acp.json").write_text(json.dumps([entry]))

    with window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid:
        cli = Cli(api, wid)

        def mine(part):
            return named(f"Mine: {part}")

        def state():
            rows = cli.json("plugin", "status")["folders"]
            return next(row["state"] for row in rows if row["name"] == "parts")

        def switch(*labels):
            x("key", "ctrl+shift+x")
            for label in labels:
                assert wait(label, lambda n=label: named(n, *SWITCHES)).do_action(0)
                wait(f"{label} on", lambda n=label: chosen(n))
            capture("plugin-parts-settings")
            x("windowfocus", "--sync", settings_window(wid), "key", "Escape")
            return_to_main(wid)

        def chosen(label):
            saved = json.loads(SETTINGS.read_text()) if SETTINGS.exists() else {}
            if label == "Parts":
                return "parts" in saved.get("enabled_plugins", [])
            part = next(p for p, text in PARTS.items() if label.endswith(text))
            return saved.get("plugin_parts", {}).get(part) == "parts"

        def write(source):
            (folder / "main.lua").write_text(source)
            cli.text("plugin", "reload", "parts")

        # Turning it on gives it nothing yet. Each part has its own switch.
        wait("terminal", terminal_active)
        switch("Parts")
        assert not mine("tab-content") and not mine("status-content")
        assert named("PTY 1")
        switch(*(f"Parts: {text}" for text in PARTS.values()))
        for part in ("tab-content", "status-content"):
            wait(part, lambda p=part: mine(p))
        # Its own text stands beside what GladTerm drew.
        assert named("PTY 1") and state() == "running"
        capture("plugin-parts-terminal")

        # The tab is still a tab, whatever is in it.
        cli.text("tab", "new", "--agent", "orchid", "--focus")
        wait("welcome", lambda: mine("chat-welcome"))
        assert named("Chat with Orchid ACP")
        capture("plugin-parts-chat")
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
        capture("plugin-parts-greedy")

        # Nothing to draw, an error and turning it off all bring the parts back.
        write("function view(ctx) return nil end")
        wait("own status bar", lambda: named("PTY 1"))
        wait("own tab", lambda: not named("Loud tab-content"))
        assert state() == "running"
        for broken in (
            "function view(ctx) error('no') end",
            "function view(ctx) while true do end end",
            "function view(ctx) return {kind = 'original', text = 'no'} end",
        ):
            write(LUA)
            wait("mine again", lambda: mine("status-content"))
            write(broken)
            wait("stopped", lambda: state() == "failed")
            wait("own status bar", lambda: named("PTY 1"))
            wait("nothing of it", lambda: not mine("status-content"))

        # The start page, with a button for a new tab.
        write(LUA)
        for tab in reversed(cli.json("tab", "list")["tabs"]):
            cli.text("tab", "close", "--end", "--tab", tab["tab"])
        wait("empty window", lambda: mine("empty-window"))
        assert named("Homepage")
        capture("plugin-parts-window")
        # A button that has just come does not count a click.
        sleep(1)
        press("Add tab. Runs: gladterm tab new", Atspi.Role.BUTTON)
        wait("a terminal", terminal_active)
        wait("its tab", lambda: mine("tab-content"))
        cli.text("plugin", "off", "parts")
        wait("nothing of it", lambda: not mine("tab-content"))
        # The choice waits for the plugin, and goes with it.
        assert chosen("Parts: Replace the empty window")
        cli.text("plugin", "remove", "parts")
        assert not json.loads(SETTINGS.read_text()).get("plugin_parts")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    try:
        with ordinary_service() as api:
            exercise(api)
    finally:
        bus.down()
    print("A plugin replaced four parts and gave them back.")
