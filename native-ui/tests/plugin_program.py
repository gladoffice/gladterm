"""The program of a plugin runs only after the user allowed its very files, and it
ends with the plugin and the window. What the plugin saved outlives both."""

import json
import os
import signal
from pathlib import Path

from accessibility import accessibility_bus
from chat_recovery import ordinary_service
from cli import APP, BASH, HOME, MISSING, Agent, Cli
from crash import window
from flow import (
    capture,
    keep_sessions,
    return_to_main,
    settings_window,
    terminal_active,
    wait,
    x,
)
from plugin_packages import PLUGINS, SETTINGS, named
from plugin_parts import SWITCHES

RIGHTS = "This plugin can do everything you can do. GladTerm cannot limit it."
STARTS = HOME / "starts"
STATE = HOME / ".local/state/gladterm/plugins/helper.json"
LUA = """
local said = "nothing"
local asked = false
local count
function on(event)
    if event.kind == "program" then said = event.data.said end
end
function view(ctx)
    if program and not asked then asked = program.send({say = "hello"}) end
    if not count then
        count = (saved.get() or {starts = 0}).starts + 1
        saved.set({starts = count})
    end
    return {kind = "row", gap = 6, children = {
        {kind = "text", text = "Helper said " .. said},
        {kind = "text", text = "Start " .. count},
    }}
end
"""
HELPER = f"""
import json, os, pathlib, sys, time
with open({str(STARTS)!r}, "a") as file:
    print(os.getpid(), file=file)
for line in sys.stdin:
    print(json.dumps({{"said": json.loads(line)["say"] + " back"}}), flush=True)
# Only a signal ends it.
while True:
    time.sleep(1)
"""


def starts():
    return STARTS.read_text().split() if STARTS.exists() else []


def runs(pid):
    return Path(f"/proc/{pid}").exists()


def exercise(api):
    keep_sessions()
    folder = PLUGINS / "helper"
    folder.mkdir(parents=True)
    (folder / "plugin.toml").write_text(
        'id = "helper"\nname = "Helper"\nversion = "1"\napi = 0\n'
        'places = ["status"]\nprogram = ["python3", "helper.py"]\n'
    )
    (folder / "main.lua").write_text(LUA)
    (folder / "helper.py").write_text(HELPER)

    def saved(name):
        return json.loads(SETTINGS.read_text()).get(name) if SETTINGS.exists() else None

    with window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid:
        cli = Cli(api, wid)

        def status():
            rows = cli.json("plugin", "status")["folders"]
            row = next(row for row in rows if row["name"] == "helper")
            return row["state"], row.get("error") or ""

        def switch(label, setting, on=True):
            x("key", "ctrl+shift+x")
            before = saved(setting)
            wait(RIGHTS, lambda: named(RIGHTS))
            assert named("python3 helper.py")
            assert wait(label, lambda: named(label, *SWITCHES)).do_action(0)
            wait("saved", lambda: saved(setting) != before)
            assert ("helper" in (saved(setting) or [])) == on
            capture("plugin-program-settings")
            x("windowfocus", "--sync", settings_window(wid), "key", "Escape")
            return_to_main(wid)

        # Turning on the plugin does not start its program.
        wait("terminal", terminal_active)
        switch("Helper", "enabled_plugins")
        wait("the plugin alone", lambda: named("Helper said nothing"))
        assert named("Start 1") and not starts()

        # An agent that may change settings cannot allow it.
        agent = Agent(api)
        cli.text("settings", "set", "agent_manage=allow")
        grant = HOME / "grant.json"
        grant.write_text(json.dumps({"plugin_programs": {"helper": "0" * 64}}))
        code, _, error = agent.run("settings", "import", grant)
        assert code == MISSING and "No setting" in error, (code, error)
        assert not saved("plugin_programs")

        switch("Helper: Run its program", "plugin_programs")
        wait("an answer", lambda: named("Helper said hello back"))
        (first,) = starts()
        assert runs(first) and status()[0] == "running"

        # It ends with a reason, and only the user starts it again.
        os.kill(int(first), signal.SIGTERM)
        wait("stopped", lambda: status()[0] == "failed")
        assert "program of the plugin ended" in status()[1], status()
        wait("nothing of it", lambda: not named("Helper said hello back"))
        assert starts() == [first]
        cli.text("plugin", "reload", "helper")
        wait("an answer", lambda: named("Helper said hello back"))
        second = starts()[-1]

        # Other files are another program.
        (folder / "helper.py").write_text(HELPER + "# other\n")
        cli.text("plugin", "reload", "helper")
        wait("stopped", lambda: "files changed" in status()[1])
        wait("the old one ended", lambda: not runs(second))
        assert len(starts()) == 2
        (folder / "helper.py").write_text(HELPER)
        cli.text("plugin", "reload", "helper")
        wait("an answer", lambda: named("Helper said hello back"))

        # Turning it off ends the program and forgets the answer.
        third = starts()[-1]
        cli.text("plugin", "off", "helper")
        wait("ended", lambda: not runs(third))
        switch("Helper", "enabled_plugins")
        wait("the plugin alone", lambda: named("Helper said nothing"))
        assert len(starts()) == 3 and not saved("plugin_programs")
        switch("Helper: Run its program", "plugin_programs")
        wait("an answer", lambda: named("Helper said hello back"))
        # Saying no ends it at once, even if that cannot be saved.
        fourth = starts()[-1]
        SETTINGS.parent.chmod(0o500)
        x("key", "ctrl+shift+x")
        label = "Helper: Run its program"
        assert wait(label, lambda: named(label, *SWITCHES)).do_action(0)
        wait("ended", lambda: not runs(fourth))
        wait("the plugin alone", lambda: named("Helper said nothing"))
        SETTINGS.parent.chmod(0o700)
        assert saved("plugin_programs") and len(starts()) == 4
        assert wait(label, lambda: named(label, *SWITCHES)).do_action(0)
        wait("saved", lambda: not saved("plugin_programs"))
        assert wait(label, lambda: named(label, *SWITCHES)).do_action(0)
        wait("an answer", lambda: named("Helper said hello back"))
        # A window that dies takes it along.
        os.kill(cli.window, signal.SIGKILL)
        fifth = starts()[-1]
        wait("ended with the window", lambda: not runs(fifth))

    with window(cli=[APP, "open", "--no-plugins", "--", *BASH]) as wid:
        wait("terminal without plugins", terminal_active)
        assert "helper" in saved("plugin_programs") and len(starts()) == 5
        # Every start counted, and the count goes with the plugin.
        assert json.loads(STATE.read_text())["starts"] >= 6
        assert STATE.stat().st_mode & 0o77 == 0
        cli = Cli(api, wid)
        cli.text("cli", "perform", "plugins.off")
        cli.text("plugin", "remove", "helper")
        assert not STATE.exists() and not folder.exists()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    try:
        with ordinary_service() as api:
            exercise(api)
    finally:
        bus.down()
    print("A program ran only with permission and ended with its plugin.")
