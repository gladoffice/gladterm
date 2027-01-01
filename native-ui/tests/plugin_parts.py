"""A plugin draws parts of the window, and GladTerm draws them again when the
plugin has nothing for them, fails or is turned off. It also keeps a value."""

import json
import os
from time import sleep

from accessibility import Atspi, accessibility_bus
from chat_recovery import ordinary_service
from cli import APP, BASH, HOME, Cli
from cli_permission import read_on
from crash import window
from editor import check_kept_draft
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
from flow import count as count_color
from plugin_packages import DOT, PLUGINS, SETTINGS, box, look, named, press
from settings_files import copy_json

from tests.test_acp import STATUS_AGENT

INK = (8, 36, 57)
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
# PANE stands for a pane without this Chat.
DRAFTS = r"""
local function offer(name, text, more)
    local run = {"agent draft", text = text}
    for key, value in pairs(more or {}) do run[key] = value end
    return {kind = "button", text = name, run = run}
end

function view(ctx)
    if ctx.place ~= "chat-welcome" then return nil end
    return {kind = "column", gap = 8, children = {
        {kind = "text", text = "Folder: " .. tostring(ctx.folder)},
        offer("Hidden", "a\u{202e}b"),
        offer("Long", "one" .. string.rep("\n", 12) .. "two"),
        offer("Endless", ("字"):rep(900) .. "end"),
        offer("First", "one\ntwo"),
        offer("Second", "other"),
        offer("Replace", "other", {replace = true}),
        offer("Elsewhere", "other", {[2] = {pane = PANE}}),
    }}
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


def drafts(cli, write, shell):
    """A press puts a text into the empty message box, and only there."""

    def starts(name):
        return look(
            lambda nodes: next(
                (n for n in nodes if n.get_name().startswith(name)), None
            )
        )

    def offer(name):
        # A button that has just come does not count a click.
        sleep(1)
        press(starts(f"{name}. Runs: gladterm agent draft").get_name())

    def fails(name, reason):
        offer(name)
        wait(
            reason, lambda: starts(f"The command of the plugin parts failed. {reason}")
        )
        assert not named("Deny", Atspi.Role.BUTTON)

    def asks(name, answer="Deny"):
        offer(name)
        wait("the question", lambda: named("Deny", Atspi.Role.BUTTON))
        sleep(1)
        press(answer, Atspi.Role.BUTTON)
        wait("no question", lambda: not named("Deny", Atspi.Role.BUTTON))

    def folder(name):
        wait(f"folder {name}", lambda: named(f"Folder: {name}"))

    write(DRAFTS.replace("PANE", str(shell)))
    folder(HOME)
    # The user can forbid both. The folder tells when the window knows it.
    cli.text("settings", "set", "agent_input=deny", "agent_layout=ask")
    folder("nil")
    fails("First", "The user does not allow")
    cli.text("settings", "set", "agent_input=ask", "agent_layout=allow")
    folder(HOME)
    fails("Hidden", "Remove controls and invisible")
    # The box would not show all of it.
    asks("Long")
    # This works only if the box is still empty.
    offer("First")
    check_kept_draft("one\ntwo")
    fails("Second", "Chat has an unsent draft.")
    check_kept_draft("one\ntwo")
    for name in ("Replace", "Elsewhere"):
        asks(name)
        check_kept_draft("one\ntwo")
    capture("plugin-draft")
    x("key", "ctrl+a", "BackSpace")
    # The keyboard stays in the box. Someone who allows the text has read it.
    asks("Long", "Allow once")
    check_kept_draft("one" + "\n" * 12 + "two")
    x("key", "ctrl+a", "BackSpace")
    # Nobody can allow a text before its end was visible.
    offer("Endless")
    wait("the question", lambda: named("Deny", Atspi.Role.BUTTON))
    sleep(1)
    press("Allow once", Atspi.Role.BUTTON)
    sleep(1)
    assert named("Deny", Atspi.Role.BUTTON)
    read_on()
    press("Allow once", Atspi.Role.BUTTON)
    wait("no question", lambda: not named("Deny", Atspi.Role.BUTTON))
    check_kept_draft("字" * 900 + "end")
    # A tab with a draft would not close.
    x("key", "ctrl+a", "BackSpace")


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

        shell = cli.active()
        cli.text("tab", "new", "--agent", "orchid", "--focus")
        wait("welcome", lambda: mine("chat-welcome"))
        # What GladTerm drew stands below it. Chat itself has the name of the agent.
        assert named("Send a prompt here. Press F6 for the connection log.")
        capture("plugin-places-chat")
        # An agent without a logo has a mark that is dark on a light window.
        cli.text("theme", "mode", "light")
        left, top, right, _ = box("Chat with Orchid ACP", Atspi.Role.LABEL)
        for area in ((8, 52, 54, 98), (left, top - 60, right, top - 8)):
            wait("a dark mark", lambda a=area: count_color(INK, a) > 40)
        capture("plugin-places-chat-light")
        cli.text("theme", "mode", "dark")
        drafts(cli, write, shell)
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
        # Settings can turn it off without its folder. Then it can come back.
        away = HOME / "away" / "parts"
        away.parent.mkdir()
        parts.rename(away)
        refused = cli.result("plugin", "install", away)
        assert row() and refused.returncode and "Turn off" in refused.stderr
        switch("parts")
        wait("nothing of it", lambda: not mine("tab-content"))
        assert enabled() == [] and STATE.exists()
        cli.text("plugin", "install", away)
        assert row()["state"] == "off"
        cli.text("plugin", "remove", "parts")
        assert not STATE.exists()

        # A long list has all the room and shows that it goes on.
        for n in range(9):
            folder(f"More{n}", ["tab-content"], SECOND)
        x("key", "ctrl+shift+x")
        settings_window(wid)
        wait("the list", lambda: named("More8", *SWITCHES))
        bar = (926, 210, 934, 680)
        wait("its scroll bar", lambda: len(screen().crop(bar).getcolors()) > 1)
        capture("plugin-long-list")
        # A screen reader can press a switch below the visible part.
        last = named("More8", *SWITCHES)
        place = Atspi.Component.get_extents(last, Atspi.CoordType.WINDOW)
        assert place.y > bar[3], place.y
        main = PLUGINS / "more8/main.lua"
        main.write_text("function view(ctx) error('broken') end")
        before = enabled()
        assert last.do_action(0)
        wait("a change", lambda: enabled() != before)
        assert sorted(enabled()) == sorted([*before, "more8"]), enabled()
        wait("its error", lambda: row("more8")["state"] == "failed")
        main.write_text(SECOND)
        button = wait("Reload", lambda: named("Reload", Atspi.Role.BUTTON))
        place = Atspi.Component.get_extents(button, Atspi.CoordType.WINDOW)
        assert place.y > bar[3], place.y
        assert button.do_action(0)
        wait("it works", lambda: row("more8")["state"] == "running")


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
