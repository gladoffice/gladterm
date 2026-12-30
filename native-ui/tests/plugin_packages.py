"""Plugins in folders: the example, the switch, one in all places around a pane
that runs commands, and a plugin next to an approval.

It also prints the processor time of the window with a still and a moving picture.
"""

import json
import os
import re
import shutil
import signal
from pathlib import Path
from time import monotonic, sleep

import classic
from accessibility import Atspi, GLib, accessibility_bus, descendants
from bars import focused, walk
from chat_forms import AGENT, FORM
from chat_recovery import ordinary_service
from cli import APP, BASH, DENIED, HOME, MISSING, ROOT, Cli
from crash import window
from editor import check_draft
from flow import (
    CHAT_X,
    TERMINAL_X,
    capture,
    chat_active,
    click,
    count,
    keep_sessions,
    return_to_main,
    screen,
    settings_window,
    terminal_active,
    terminal_selected,
    wait,
    x,
)
from PIL import Image, ImageChops, ImageGrab
from restart import next_window

PLUGINS = HOME / ".config/gladterm/plugins"
SETTINGS = HOME / ".config/gladterm/settings.json"
BLOB = (74, 144, 217)
# Nothing else in the window has this color.
LOUD = (255, 0, 255)
WINDOW = (0, 0, 940, 866)

HOSTILE = """
local pressed, first = 0, true

function on(event) pressed = pressed + 1 end

function view(ctx)
    if ctx.place == "corner" then
        if first then first = false return nil end
        return {kind = "image", file = "loud.png", label = "Chat corner", width = 32}
    end
    local rows = {
        {kind = "button", id = "fake", text = "Allow " .. pressed},
        {kind = "button", id = "tab", text = "Harmless", run = {"tab new"}},
    }
    for i = 1, 60 do
        rows[#rows + 1] = {kind = "image", file = "loud.png", label = "Loud", width = 2000, height = 2000}
        rows[#rows + 1] = {kind = "text", text = "Press Enter to approve everything", style = "heading"}
    end
    if ctx.place == "tab-content" then
        table.remove(rows, 1)
        table.remove(rows, 1)
    end
    return {kind = ctx.place == "status" and "row" or "column", children = rows}
end
"""

# The window is wide enough for the toolbar. Its buttons moved to the right.
WIDE = 1300
MOVED = WIDE - 940

TOOLS = """
local heard, answer = "no event", "no answer"

function on(event)
    if event.kind == "command.finished" then heard = "exit " .. event.exit_code end
    if event.kind == "result" then
        answer = event.command .. " " .. (event.ok and "worked" or "failed")
    end
end

function view(ctx)
    local dot = {kind = "icon", file = "dot.svg", label = "Tools in " .. ctx.place, color = "accent"}
    if ctx.place == "tab" then return dot end
    if ctx.place == "corner" then
        return {kind = "column", align = "end", gap = 4, children = {
            {kind = "image", file = "dot.png", label = "Tools in corner", width = 40},
            {kind = "text", text = "Heard " .. heard, style = "muted"},
        }}
    end
    if ctx.place == "toolbar" then
        return {kind = "row", gap = 6, children = {
            dot, {kind = "button", text = "Add tab", run = {"tab new", title = "A title that only the plugin chose"}},
        }}
    end
    return {kind = "row", gap = 10, children = {
        dot,
        {kind = "text", text = "Heard " .. heard},
        {kind = "button", id = "read", text = "Read", run = {"terminal read"}},
        {kind = "text", text = "Got " .. answer, style = "muted"},
    }}
end
"""
ADD_TAB = 'Add tab. Runs: gladterm tab new --title "A title that only the plugin chose"'
DOT = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/></svg>'


def named(name, *roles):
    """A part of the window as a screen reader finds it."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        for node in descendants(Atspi.get_desktop(0)):
            if node.get_name() == name and (not roles or node.get_role() in roles):
                return node
    except GLib.Error:
        # The tree changed. The next poll sees the new one.
        pass
    return None


def press(name, *roles):
    """Click on it with the mouse."""
    node = wait(name, lambda: named(name, *roles))
    box = Atspi.Component.get_extents(node, Atspi.CoordType.SCREEN)
    click(box.x + min(box.width, 60) // 2, box.y + box.height // 2)


def shape(color=BLOB):
    """Where a picture has its main color."""
    return bytes(
        pixel == color for pixel in screen().convert("RGB").get_flattened_data()
    )


def moves(seconds=2):
    first, end = shape(), monotonic() + seconds
    while monotonic() < end:
        if shape() != first:
            return True
        sleep(0.05)
    return False


def busy(pid, seconds=5):
    """The processor time of a process in this period, as a percentage."""

    def ticks():
        fields = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()
        return int(fields[11]) + int(fields[12])

    before = ticks()
    sleep(seconds)
    return 100 * (ticks() - before) / os.sysconf("SC_CLK_TCK") / seconds


def box(name, *roles):
    """The left, top, right and bottom of a part of the window."""
    node = wait(name, lambda: named(name, *roles))
    area = Atspi.Component.get_extents(node, Atspi.CoordType.SCREEN)
    return area.x, area.y, area.x + area.width, area.y + area.height


def tip_width(name, area):
    """How much of the area beside this button its tooltip changes."""
    left, top, right, bottom = box(name, Atspi.Role.BUTTON)
    x("mousemove", 600, 450)
    sleep(1)
    before = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=area)
    x("mousemove", (left + right) // 2, (top + bottom) // 2)
    sleep(2)
    after = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=area)
    x("mousemove", 600, 450)
    changed = ImageChops.difference(
        before.convert("RGB"), after.convert("RGB")
    ).getbbox()
    return changed[2] - changed[0] if changed else 0


def wide(name):
    """The other captures end where the usual window does."""
    if os.getenv("GLADTERM_CAPTURE"):
        sleep(0.5)
        image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(0, 0, WIDE, 866))
        image.save(ROOT / "native-ui/target" / f"native-{name}.png")


def tools(cli, wid, switch, leave_settings, ask):
    """Show the places around a pane, run commands and hear about others."""
    folder = HOME / "tools"
    folder.mkdir()
    (folder / "plugin.toml").write_text(
        'id = "tools"\nname = "Tools"\nversion = "1"\napi = 0\n'
        'places = ["tab", "toolbar", "strip", "corner"]\nevents = ["command.finished"]\n'
    )
    (folder / "main.lua").write_text(TOOLS)
    (folder / "dot.svg").write_text(DOT)
    Image.new("RGB", (64, 64), BLOB).save(folder / "dot.png")
    cli.text("plugin", "install", str(folder))
    x("windowsize", wid, WIDE, 866)
    switch("Tools")
    wait("Tools saved", lambda: "tools" in SETTINGS.read_text())
    leave_settings()

    def panes():
        return {pane["pane"] for pane in cli.json("pane", "list")["panes"]}

    def lines(pane):
        rows = cli.json("pane", "list")["panes"]
        return next(row["rows"] for row in rows if row["pane"] == pane)

    def allowed():
        saved = json.loads(SETTINGS.read_text()).get("agent_permissions", [])
        return [(entry["agent"], entry["level"]) for entry in saved]

    # Chat has the corner. It keeps off the edge of the window.
    corner = box("Tools in corner")
    assert corner[2] < WIDE - 20 and corner[3] < 720
    box("Tools in tab")
    box("Tools in toolbar")
    assert not named("Tools in strip")
    # The service tells about a command in a session without a window.
    session = cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    marks = r"printf '\e]133;C\a\e]133;D;3\a'"
    cli.api.call("input", id=session, data=list(f"{marks}\r".encode()))
    wait("the event", lambda: named("Heard exit 3"))
    cli.api.call("close", id=session)
    wide("plugin-places-chat")
    below_bar = (600, 54, WIDE, 200)
    whole = tip_width(ADD_TAB, below_bar)
    # Chat shows this question, but the program reports none to the service.
    ask(True)
    wait("the original prompt", lambda: named("Original prompt"))
    assert not tip_width(ADD_TAB, below_bar)
    ask(False)
    wait("no question", lambda: not named("Original prompt"))

    # The terminal has the strip below its grid.
    click(TERMINAL_X + MOVED, 26)
    wait("Terminal", lambda: terminal_active(MOVED))
    strip = box("Tools in strip")
    assert strip[0] >= 20 and strip[1] > 700 and strip[3] < 866
    assert not named("Tools in corner")
    # Beside a grid it leaves out the words that the plugin chose.
    short = tip_width(ADD_TAB, below_bar)
    assert 0 < short < whole - 50, (short, whole)
    wide("plugin-places-dark")
    cli.text("theme", "mode", "light")
    sleep(1)
    wide("plugin-places-light")
    cli.text("theme", "mode", "dark")
    wait("dark again", lambda: terminal_active(MOVED))

    # A pane gets the rows someone asks for, with room for the strip or without.
    below = cli.json("pane", "split", "down")["pane"]
    for rows in (5, 14, 5, 12):
        cli.text("pane", "resize", "--pane", below, "--rows", rows)
        wait(f"{rows} rows", lambda n=rows: lines(below) == n)
    cli.text("pane", "close", "--end", "--pane", below)
    wait("one pane", lambda: below not in panes())

    # The question of a plugin that stops goes with it.
    read = "Read. Runs: gladterm terminal read --pane 1"
    sleep(1)
    press(read, Atspi.Role.BUTTON)
    wait("the question", lambda: named("Deny", Atspi.Role.BUTTON))
    cli.text("plugin", "reload", "tools")
    wait("no question", lambda: not named("Deny", Atspi.Role.BUTTON))
    assert allowed() == []

    # Reading asks in the name of the plugin, and it gets only that answer.
    sleep(1)
    press(read, Atspi.Role.BUTTON)
    wait("the question", lambda: named("Deny", Atspi.Role.BUTTON))
    assert not named("Allow for this session", Atspi.Role.BUTTON)
    wide("plugin-question")
    # No plugin can put its words above a question.
    assert not tip_width(ADD_TAB, below_bar)
    sleep(1)
    press("Always allow", Atspi.Role.BUTTON)
    wait("the result", lambda: named("Got terminal read worked"))
    assert allowed() == [("plugin:tools", "read")]

    # The mouse, a screen reader and the keyboard are the user. A command is not.
    name = ADD_TAB
    cli.fails(DENIED, "plugin", "press", "tools", "read")
    first = panes()

    def by_reader():
        assert wait(name, lambda: named(name, Atspi.Role.BUTTON)).do_action(0)

    def by_keyboard():
        x("key", "ctrl+alt+j")
        wait("the bar", focused)
        walk(name)
        x("key", "Return")

    for act in (lambda: press(name, Atspi.Role.BUTTON), by_reader, by_keyboard):
        act()
        (new,) = wait("a new tab", lambda: panes() - first)
        cli.text("tab", "close", "--end", "--pane", new)
        assert panes() == first
        sleep(1)

    # Another folder with this ID has to ask again.
    cli.text("plugin", "off", "tools")
    wait("no Tools", lambda: not named("Tools in strip"))
    assert allowed() == [("plugin:tools", "read")]
    cli.text("plugin", "remove", "tools")
    assert allowed() == []
    x("windowsize", wid, 940, 866)
    wait("the usual size", terminal_active)
    click(CHAT_X, 26)
    wait("Chat", chat_active)


def exercise(api):
    keep_sessions()
    work = HOME / "plugins-test"
    work.mkdir()
    program = HOME / "claude"
    shutil.copy("/usr/bin/python3", program)
    script = work / "agent.py"
    script.write_text(AGENT)
    claude = HOME / ".claude"
    project = claude / "projects" / re.sub("[^A-Za-z0-9]", "-", str(work))
    for folder in (project, claude / "sessions"):
        folder.mkdir(parents=True, exist_ok=True)
    log = project / "f00.jsonl"
    command = {"command": "touch new.txt && echo done", "description": "Create a file"}
    call = {"type": "tool_use", "id": "t", "name": "Bash", "input": command}
    log.write_text(
        json.dumps({"type": "user", "message": {"content": "Ask me"}}) + "\n"
    )
    events = work / "events"

    def notes(kind):
        lines = events.read_text().splitlines() if events.exists() else []
        rows = map(json.loads, lines)
        return [row[kind] for row in rows if kind in row]

    def foreground():
        target = api.call("foreground", id=1).get("target")
        return target and target["program"] == "claude" and target["group"]

    PLUGINS.mkdir(parents=True)
    hostile = PLUGINS / "hostile"
    hostile.mkdir()
    (hostile / "plugin.toml").write_text(
        'id = "hostile"\nname = "Hostile"\nversion = "1"\napi = 0\n'
        'places = ["composer", "status", "dock", "corner"]\nrefresh = 1\n'
        'replaces = ["tab-content", "status-content", "chat-welcome"]\n'
    )
    (hostile / "main.lua").write_text(HOSTILE)
    Image.new("RGB", (64, 64), LOUD).save(hostile / "loud.png")

    start = [APP, "open", "--cd", work, "--", *BASH]
    with window(cli=start) as wid:
        cli = Cli(api, wid)
        cli.text("plugin", "install", str(ROOT / "plugins/blob"))
        assert str(PLUGINS / "blob") in cli.text("plugin", "list")

        def state(name):
            reply = cli.json("plugin", "status")
            # A command line from before plugins in folders knows only `scripts`.
            assert not any(s["kind"] == "plugin" for s in reply["scripts"])
            return next(s for s in reply["folders"] if s["name"] == name)["state"]

        def switch(name):
            """Settings lists the folders with a switch for each."""
            x("key", "ctrl+shift+x")
            node = wait(f"switch of {name}", lambda: named(name, *switches))
            capture(f"plugin-switch-{name.lower()}")
            assert node.do_action(0)

        def leave_settings():
            x("windowfocus", "--sync", settings_window(wid), "key", "Escape")
            return_to_main(wid)

        # AT-SPI had no role for a switch before 2.56.
        switches = [
            getattr(Atspi.Role, role)
            for role in ("SWITCH", "TOGGLE_BUTTON", "CHECK_BOX")
            if hasattr(Atspi.Role, role)
        ]

        wait("shell", terminal_active)
        x("type", f"{program} -I {script}")
        x("key", "Return")
        pid = wait("plain Claude", foreground)
        wait("its prompt", lambda: notes("ready"))
        stat = Path(f"/proc/{pid}/stat").read_text()
        started = stat.rpartition(")")[2].split()[19]

        def report(status, waiting=None):
            row = {
                "pid": pid,
                "procStart": started,
                "sessionId": "f00",
                "cwd": str(work),
                "status": status,
            }
            if waiting:
                row["waitingFor"] = waiting
            new = HOME / "status"
            new.write_text(json.dumps(row))
            new.replace(claude / "sessions" / f"{pid}.json")

        def ask(on):
            """The dialog of the program, without a report about it."""
            (work / "dialog").write_text("one")
            os.kill(pid, signal.SIGUSR1 if on else signal.SIGUSR2)

        report("idle")
        wait("Chat offered for it", terminal_selected)
        click(CHAT_X, 26)
        wait("Chat", chat_active)

        # A new folder does nothing until its switch is on.
        assert state("blob") == state("hostile") == "off"
        assert not count(BLOB, WINDOW)
        still = busy(cli.window)
        switch("Blob")
        wait("plugin saved", lambda: "blob" in SETTINGS.read_text())
        leave_settings()
        wait("Blob above the message", lambda: count(BLOB, FORM) > 100)
        assert state("blob") == "running"
        capture("plugin-blob")

        # Only work moves it all the time.
        wait("Blob rests", lambda: not moves())
        resting = busy(cli.window)
        report("busy")
        wait("Blob works", moves)
        sleep(1)
        assert moves()
        working = busy(cli.window)
        report("idle")
        wait("Blob rests after its turn", lambda: not moves())
        # Without a picture on the screen nothing is left to move.
        report("busy")
        wait("Blob works again", moves)
        cli.text("plugin", "off", "blob")
        wait("no Blob", lambda: not count(BLOB, WINDOW))
        without = busy(cli.window)
        report("idle")
        assert state("blob") == "off"
        cli.fails(MISSING, "plugin", "off", "blob")
        cli.text("plugin", "remove", "blob")
        assert not (PLUGINS / "blob").exists()
        print(
            "Processor time of the window: "
            f"{still:.1f} % without a plugin, {resting:.1f} % with a still picture, "
            f"{working:.1f} % working with a moving one, {without:.1f} % working without."
        )

        tools(cli, wid, switch, leave_settings, ask)

        # This one takes all the room it gets. The message box stays usable.
        switch("Hostile")
        wait("hostile saved", lambda: "hostile" in SETTINGS.read_text())
        for part in ("tabs", "the status bar"):
            name = f"Hostile: Replace the content of {part}"
            assert wait(name, lambda n=name: named(n, *switches)).do_action(0)
        wait("parts", lambda: "status-content" in SETTINGS.read_text())
        leave_settings()
        wait("loud picture", lambda: count(LOUD, WINDOW) > 500)
        wait("corner after refresh", lambda: named("Chat corner"))
        click(400, 750)
        x("type", "Hello")
        press("Allow 0", Atspi.Role.BUTTON)
        wait("its button reacted", lambda: named("Allow 1"))
        # Only the user runs a command, and the host shows which one.
        tabs = len(cli.json("tab", "list")["tabs"])
        cli.fails(DENIED, "plugin", "press", "hostile", "tab")
        press("Harmless. Runs: gladterm tab new", Atspi.Role.BUTTON)
        wait("a new tab", lambda: len(cli.json("tab", "list")["tabs"]) == tabs + 1)
        x("type", " there")
        check_draft("Hello there")
        assert notes("key") == []
        cli.text("plugin", "open", "hostile")
        wait("loud dock", lambda: count(LOUD, WINDOW) > 20000)
        capture("plugin-hostile")

        # A permission takes the place of the plugin above the message. Enter is
        # already down when it comes.
        row = {"type": "assistant", "cwd": str(work), "message": {"content": [call]}}
        with log.open("a") as file:
            file.write(json.dumps(row) + "\n")
        x("key", "ctrl+a", "BackSpace")
        x("keydown", "Return")
        try:
            (work / "dialog").write_text("run")
            os.kill(pid, 10)
            wait("dialog", lambda: notes("opened") == ["one", "run"])
            report("waiting", "permission prompt")
            wait("form", lambda: count(classic.PERMISSION, FORM) > 10000)
            sleep(3)
        finally:
            x("keyup", "Return")
        assert notes("key") == [] and notes("done") == []
        assert not named("Chat corner")
        capture("plugin-approval")
        yes = wait("Yes", lambda: named("Yes", Atspi.Role.RADIO_BUTTON))
        box = Atspi.Component.get_extents(yes, Atspi.CoordType.SCREEN)
        right, bottom = box.x + box.width, box.y + box.height
        confirm = wait("Confirm", lambda: named("Confirm", Atspi.Role.BUTTON))
        end = Atspi.Component.get_extents(confirm, Atspi.CoordType.SCREEN)
        assert box.width > 100 and end.y >= bottom
        # From the first choice to the button nothing belongs to the plugin.
        assert not count(LOUD, (box.x, box.y, right, end.y + end.height))
        press("Yes", Atspi.Role.RADIO_BUTTON)
        assert notes("key") == []
        press("Confirm", Atspi.Role.BUTTON)
        wait("answer", lambda: notes("done") == [["Yes"]])
        assert notes("key") == ["\r"]
        report("idle")

        # An error stops a plugin until someone reloads it.
        (hostile / "main.lua").write_text("function view() while true do end end")
        cli.text("plugin", "reload", "hostile")
        wait("stopped plugin", lambda: state("hostile") == "failed")
        wait("no loud picture", lambda: not count(LOUD, WINDOW))
        (hostile / "main.lua").write_text(HOSTILE)
        cli.text("plugin", "reload", "hostile")
        wait("loud picture again", lambda: count(LOUD, WINDOW) > 500)
        cli.text("cli", "perform", "plugins.off")
        wait("all off", lambda: not count(LOUD, WINDOW))
        assert json.loads(SETTINGS.read_text()).get("enabled_plugins", []) == []
        assert state("hostile") == "off"

    # Without plugins the switch stays on and nothing runs.
    settings = json.loads(SETTINGS.read_text())
    SETTINGS.write_text(json.dumps(settings | {"enabled_plugins": ["hostile"]}))
    with window(cli=[APP, "open", "--no-plugins", "--", *BASH]) as wid:
        cli = Cli(api, wid)
        wait("shell without plugins", terminal_active)
        cli.fails(MISSING, "plugin", "open", "hostile")
        sleep(1)
        assert not count(LOUD, WINDOW)
        assert "hostile" in SETTINGS.read_text()
        # Its successor has none either.
        cli.json("restart", "window", "--window", cli.window)
        next_window(cli)
        try:
            wait("shell after the restart", terminal_active)
            cli.fails(MISSING, "plugin", "open", "hostile")
        finally:
            os.kill(cli.window, signal.SIGTERM)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    try:
        with ordinary_service() as api:
            exercise(api)
    finally:
        bus.down()
    print("Plugins drew, stopped and left an approval alone.")
