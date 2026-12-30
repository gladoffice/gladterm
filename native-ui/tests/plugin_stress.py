"""Plugins that hang, flood, crash, change and disappear while the shell works."""

import os
import signal
from pathlib import Path
from time import sleep

from cli import FAILED, HOME, main
from flow import click, screen, wait, x

from tests.processes import alive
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
    "crash": "error('broken')",
    "wrong": "return false",
    "flood": "error(('x'):rep(500000))",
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
    active = cli.active()

    def shell_answers():
        nonlocal keys
        keys += 1
        x("type", f"echo key-$(({keys}+1000))")
        x("key", "Return")
        wait(
            "the shell",
            lambda: (
                f"key-{keys + 1000}"
                in visible(cli.api.call("poll", id=1, after=0, wait=0))
            ),
        )

    def state(name):
        scripts = cli.json("plugin", "status")["scripts"]
        return next((s["state"] for s in scripts if s["name"] == name), None)

    def threads():
        names = []
        for task in Path(f"/proc/{cli.window}/task").glob("*/comm"):
            try:
                names.append(task.read_text().strip())
            except FileNotFoundError:
                pass  # The thread ended after glob.
        return names.count("gladterm-view"), names.count("gladterm-window")

    # Leave ten independent views running while others fail and reload.
    healthy = [f"good{i}" for i in range(10)]
    for name in healthy:
        (views / f"{name}.lua").write_text(COUNTER.replace("VERSION", name))
        cli.text("plugin", "open", name)
    wait("ten view workers", lambda: threads() == (10, 0))

    def fails(action, name):
        error = cli.fails(FAILED, "plugin", action, name)
        assert "plugin reload" in error and len(error) < 1024, error
        wait("failed worker exits", lambda: threads() == (10, 0))
        assert cli.active() == active
        shell_answers()

    # Broken from the start and broken by an update of a running view.
    counter = views / "counter.lua"
    for count, (name, body) in enumerate(BROKEN.items(), 1):
        (views / f"{name}.lua").write_text(f"function view(event) {body} end")
        fails("open", name)
        assert state(name) == "failed", name
        counter.write_text(COUNTER.replace("VERSION", "First"))
        cli.text(
            "plugin", "reload" if state("counter") != "installed" else "open", "counter"
        )
        assert "First 1" in cli.text("plugin", "press", "counter", "more")
        counter.write_text(f"function view(event) {body} end")
        # The running view keeps the code that the user started.
        assert "First 2" in cli.text("plugin", "press", "counter", "more")
        fails("reload", "counter")
        assert f"good0 {count}" in cli.text("plugin", "press", "good0", "more")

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
    fails("reload", "counter")

    # The script that names the window hangs on every change.
    events = CONFIG / "window-events.lua"
    events.write_text("function window(e) while true do end end")
    cli.text("plugin", "reload", "window-events")
    wait("the end of the script", lambda: state("window-events") == "failed")
    wait(
        "a title of our own", lambda: x("getwindowname", cli.wid).endswith("Session 1")
    )
    shell_answers()

    wait("window worker exits", lambda: threads() == (10, 0))

    # A launcher failure ends only its own PTY. Check the actual screen and PID.
    adapters = CONFIG / "plugins"
    adapters.mkdir(exist_ok=True)
    for name, script in {
        "later": "return {api = 999, command = {'cat'}}",
        "syntax": "function (",
        "stuck": "function launch() while true do end end",
        "badtype": "function launch() return 7 end",
        "noisy": "function launch() error(('x'):rep(500000)) end",
    }.items():
        (adapters / f"{name}.chat.lua").write_text(script)
        sid = cli.json("plugin", "open", name)["session"]
        sessions = cli.api.call("list")["sessions"]
        child = next(s["pid"] for s in sessions if s["id"] == sid)

        def exited(sid=sid):
            frame = cli.api.call("poll", id=sid, after=0, wait=0)
            return frame if frame.get("exit") is not None else None

        output = visible(wait("adapter exits", exited)).replace("\n", "")
        assert f"{name}.chat.lua" in output and "gladterm open" in output, output
        wait("adapter reaped", lambda child=child: not alive(child))
        assert cli.active() == active
        shell_answers()

    for name in healthy:
        count = len(BROKEN) + 1 if name == "good0" else 1
        assert f"{name} {count}" in cli.text("plugin", "press", name, "more")
        cli.text("dock", "hide", f"plugin:{name}")
    wait("all ten views closed", lambda: threads() == (0, 0))
    shell_answers()

    # The window freezes for longer than a request may take. A request that was
    # under way has expired by then, and F5 connects again.
    counter.write_text(COUNTER)
    pid = cli.window
    cli.text("plugin", "reload", "counter")
    os.kill(pid, signal.SIGSTOP)
    try:
        sleep(6)
    finally:
        os.kill(pid, signal.SIGCONT)
    assert "VERSION 1" in cli.text("plugin", "press", "counter", "more")

    def controlled():
        return next(
            s["controlled"] for s in cli.api.call("list")["sessions"] if s["id"] == 1
        )

    sleep(1)
    if not controlled():
        x("key", "F5")
        wait("control again", controlled)
        before = visible(cli.api.call("poll", id=1, after=0, wait=0))

        def resumed():
            # The service has a controller before the window asks for this click.
            click(300, 700)
            x("key", "Return")
            sleep(0.2)
            return visible(cli.api.call("poll", id=1, after=0, wait=0)) != before

        wait("input again", resumed)
    shell_answers()

    cli.text("dock", "hide", "plugin:counter")
    wait("last view closed", lambda: threads() == (0, 0))


def pictured(cli):
    try:
        exercise(cli)
    except Exception:
        screen().save("native-ui/target/failed-plugin-stress.png")
        raise


if __name__ == "__main__":
    main(pictured)
