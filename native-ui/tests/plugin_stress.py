"""Plugins that hang, flood, crash, change and disappear while the shell works."""

import os
import signal
from pathlib import Path
from time import monotonic, sleep

from cli import FAILED, HOME, main
from flow import click, screen, wait, x

from tests.test_daemon import visible

CONFIG = HOME / ".config/gladterm"
COUNTER = """
local count = 0
function view(event)
    if event.id == "more" then count = count + 1 end
    return {{kind = "button", id = "more", text = "VERSION " .. count}}
end
"""
BROKEN = {
    "hang": "while true do end",
    "memory": "local t = {} while true do t[#t + 1] = ('x'):rep(100000) .. #t end",
    "recursion": "local function f() return 1 + f() end return f()",
    "rows": "local t = {} for i = 1, 100000 do t[i] = {kind='text', text='x'} end return t",
    "text": "return {{kind = 'text', text = ('x'):rep(4000000)}}",
}


def exercise(cli):
    views = CONFIG / "views"
    views.mkdir()
    keys = 0

    def shell_answers():
        nonlocal keys
        keys += 1
        start = monotonic()
        x("type", f"echo key-$(({keys}+1000))")
        x("key", "Return")
        wait(
            "the shell",
            lambda: (
                f"key-{keys + 1000}"
                in visible(cli.api.call("poll", id=1, after=0, wait=0))
            ),
        )
        assert monotonic() - start < 5

    def state(name):
        scripts = cli.json("plugin", "status")["scripts"]
        return next((s["state"] for s in scripts if s["name"] == name), None)

    # Broken from the start and broken by an update of a running view.
    counter = views / "counter.lua"
    for name, body in BROKEN.items():
        (views / f"{name}.lua").write_text(f"function view(event) {body} end")
        cli.fails(FAILED, "plugin", "open", name)
        assert state(name) == "failed", name
        shell_answers()
        counter.write_text(COUNTER.replace("VERSION", "First"))
        cli.text(
            "plugin", "reload" if state("counter") != "installed" else "open", "counter"
        )
        assert "First 1" in cli.text("plugin", "press", "counter", "more")
        counter.write_text(f"function view(event) {body} end")
        # The running view keeps the code that the user started.
        assert "First 2" in cli.text("plugin", "press", "counter", "more")
        cli.fails(FAILED, "plugin", "reload", "counter")
        shell_answers()

    # Upgrade and removal while it runs.
    counter.write_text(COUNTER.replace("VERSION", "First"))
    cli.text("plugin", "reload", "counter")
    new = counter.with_suffix(".new")
    new.write_text(COUNTER.replace("VERSION", "Second"))
    new.replace(counter)
    assert "First 1" in cli.text("plugin", "press", "counter", "more")
    cli.text("plugin", "reload", "counter")
    assert "Second 0" in cli.text("plugin", "show", "counter")
    counter.unlink()
    assert "Second 1" in cli.text("plugin", "press", "counter", "more")
    assert cli.result("plugin", "reload", "counter").returncode
    shell_answers()

    # The script that names the window hangs on every change.
    events = CONFIG / "window-events.lua"
    events.write_text("function window(e) while true do end end")
    cli.text("plugin", "reload", "window-events")
    wait("the end of the script", lambda: state("window-events") == "failed")
    wait(
        "a title of our own", lambda: x("getwindowname", cli.wid).endswith("Session 1")
    )
    shell_answers()

    # An adapter of a later version, one that crashes and one that floods.
    adapters = CONFIG / "plugins"
    adapters.mkdir(exist_ok=True)
    (adapters / "later.chat.lua").write_text("return {api = 999, command = {'cat'}}")
    (adapters / "syntax.chat.lua").write_text("function (")
    for name in "later", "syntax":
        cli.result("plugin", "open", name)
        shell_answers()

    # The window freezes for longer than a request may take. A request that was
    # under way has expired by then, and F5 connects again.
    counter.write_text(COUNTER)
    pid = cli.window
    cli.text("plugin", "reload", "counter")
    os.kill(pid, signal.SIGSTOP)
    sleep(6)
    os.kill(pid, signal.SIGCONT)
    assert "VERSION 1" in cli.text("plugin", "press", "counter", "more")

    def controlled():
        return cli.api.call("list")["sessions"][0]["controlled"]

    sleep(1)
    if not controlled():
        x("key", "F5")
        wait("control again", controlled)
        sleep(0.5)
        click(300, 700)  # Resume, as the status line asks.
    shell_answers()

    # No worker of a broken script goes on in the background.
    def ticks():
        fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
        return int(fields[11]) + int(fields[12])

    sleep(1)
    before = ticks()
    sleep(3)
    assert ticks() - before < 150, "Something still works in the background"


def pictured(cli):
    try:
        exercise(cli)
    except Exception:
        screen().save("native-ui/target/failed-plugin-stress.png")
        raise


if __name__ == "__main__":
    main(pictured)
