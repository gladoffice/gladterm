"""Use the public CLI, Lua and stdio MCP server against real GPUI windows."""

import json
import os
import subprocess as sp
from contextlib import chdir, closing
from pathlib import Path

from crash import window
from flow import (
    ROOT,
    Connection,
    child_window,
    click,
    drag_to_new_window,
    keep_sessions,
    visible_windows,
    wait,
    x,
)
from sessions import close_window
from workspace import send, title

from tests.processes import wait_for_service
from tests.test_daemon import visible

APP = ROOT / "gladterm"
HOME = Path.home()
BASH = ["/bin/bash", "--noprofile", "--norc", "-i"]


def run(*args, stdin="", reject=False):
    p = sp.run(
        [APP, *map(str, args)],
        input=stdin,
        check=False,
        capture_output=True,
        text=True,
        timeout=30,
    )
    if reject:
        assert p.returncode and p.stderr.strip(), (args, p.stdout)
        return p.stderr
    assert p.returncode == 0, (args, p.stderr)
    return p.stdout


def panes(pid):
    info = json.loads(run("cli", "--window", pid, "list", "--json"))
    assert info["window"] == pid
    return info["panes"]


def paste_expression(pid, pane, expression):
    # A new or reattached shell can finish redrawing after the daemon reports
    # its size. Check the window's copy of fresh input before the one paste.
    target = ("cli", "--window", pid)

    def line():
        return run(*target, "get-text", "--pane-id", pane).rstrip()

    x("type", "echo")
    wait("typed prefix in the selected pane", lambda: line().endswith("echo"))
    run(*target, "send-text", "--pane-id", pane, " " + expression)
    wait("paste without Enter", lambda: line().endswith("echo " + expression))


def mcp(pid, *calls, layout=False):
    init = {
        "protocolVersion": "2025-11-25",
        "capabilities": {},
        "clientInfo": {"name": "gladterm-test", "version": "1"},
    }
    requests = [
        {"id": 1, "method": "initialize", "params": init},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list", "params": {}},
    ]
    for i, (name, args) in enumerate(calls, 3):
        requests.append(
            {
                "id": i,
                "method": "tools/call",
                "params": {"name": name, "arguments": args},
            }
        )
    lines = "".join(json.dumps(dict(jsonrpc="2.0", **r)) + "\n" for r in requests)
    flags = ["--layout"] if layout else []
    output = run("mcp", "--window", pid, *flags, stdin=lines)
    replies = {r["id"]: r for r in map(json.loads, output.splitlines())}
    assert replies[1]["result"]["protocolVersion"] == init["protocolVersion"]
    tools = {t["name"] for t in replies[2]["result"]["tools"]}
    return tools, [replies[i] for i in range(3, 3 + len(calls))]


def exercise(api, wid):
    pid = int(x("getwindowpid", wid))

    def cli(*args, reject=False):
        return run("cli", "--window", pid, *args, reject=reject)

    def frame(sid):
        return api.call("poll", id=sid, after=0, wait=0)

    title(wid, "Session 1")
    wait("Bash prompt", lambda: "bracketed" in frame(1)["modes"])
    (first,) = panes(pid)
    assert first["session"] == 1 and first["active"] and not first["watching"]
    project = HOME / "Web 中文 $HOME"
    project.mkdir()
    (project / "note").write_text("private screen text\n")
    left = int(cli("spawn", "--cwd", project, "--", *BASH))
    title(wid, "Session 2")
    wait("project prompt", lambda: "bracketed" in frame(2)["modes"])
    send("cat note")
    wait("literal project path", lambda: "private screen text" in cli("get-text"))
    cli("set-tab-title", "Private build")
    title(wid, "Session 2 · Private build")

    right = int(cli("split-pane", "--right", "--", *BASH))
    title(wid, "Session 3 · Private build")
    wait(
        "two half-width terminals",
        lambda: (
            frame(2)["cols"] == frame(3)["cols"] < frame(1)["cols"]
            and "bracketed" in frame(3)["modes"]
        ),
    )
    cli("activate-pane-direction", "right", reject=True)
    cli("adjust-pane-size", "taller", reject=True)
    title(wid, "Session 3 · Private build")
    cli("send-text", "--pane-id", left, "inactive", reject=True)
    cli("send-text", "--pane-id", right, "blocked\n", reject=True)
    paste_expression(pid, right, "$((6*7))")
    assert "echo $((6*7))" in visible(frame(3))
    assert "\n42\n" not in visible(frame(3))
    x("key", "Return")
    wait("user submits", lambda: "\n42\n" in visible(frame(3)))
    assert "blocked" not in visible(frame(3))
    assert "inactive" not in visible(frame(2))
    cli("activate-pane-direction", "left")
    title(wid, "Session 2 · Private build")
    wait(
        "original pane text",
        lambda: "private screen text" in cli("get-text", "--pane-id", left),
    )
    cli("activate-tab", "--tab-index", 1)
    title(wid, "Session 1")

    script = HOME / "project.lua"
    script.write_text(
        """
        local shell = {"/bin/bash", "--noprofile", "--norc", "-i"}
        local a = gladterm.spawn({argv = shell})
        gladterm.set_tab_title("Logs")
        local b = gladterm.split_pane({direction = "down", argv = shell})
        assert(a.tab == b.tab and a.pane ~= b.pane)
        gladterm.activate_pane(a.pane)
        """
    )
    run("lua", "--window", pid, script)
    title(wid, "Session 4 · Logs")
    wait(
        "vertical split",
        lambda: (
            frame(4)["rows"] == frame(5)["rows"] < frame(1)["rows"]
            and "bracketed" in frame(4)["modes"]
        ),
    )
    send("echo $((4*11))")
    wait("Lua chose upper pane", lambda: "\n44\n" in visible(frame(4)))
    assert "\n44\n" not in visible(frame(5))

    activate = ("gladterm_activate_pane", {"pane": right})
    tools, (listing, denied) = mcp(pid, ("gladterm_list_windows", {}), activate)
    assert tools == {"gladterm_list_windows"}
    (info,) = listing["result"]["structuredContent"]["windows"]
    assert info["window"] == pid and len(info["panes"]) == 5
    fields = {"pane", "tab", "active", "watching", "rows", "cols"}
    assert all(set(pane) == fields for pane in info["panes"])
    assert "Private build" not in json.dumps(listing)
    assert "private screen text" not in json.dumps(listing)
    assert denied["error"]["code"] == -32602
    title(wid, "Session 4 · Logs")
    run("mcp", "--layout", reject=True)
    _, (blocked, focused, zoomed) = mcp(
        pid,
        ("gladterm_layout", {"action": "tab.new"}),
        activate,
        ("gladterm_layout", {"action": "pane.zoom"}),
        layout=True,
    )
    assert blocked["result"]["isError"]
    assert not focused["result"].get("isError")
    assert not zoomed["result"].get("isError")
    title(wid, "Session 3 · Private build")
    wait("MCP zoom", lambda: frame(3)["cols"] == frame(1)["cols"])
    cli("perform", "pane.zoom")
    wait("CLI unzoom", lambda: frame(3)["cols"] == frame(2)["cols"])
    assert len(panes(pid)) == 5

    config = HOME / ".config/gladterm"
    config.mkdir(parents=True, exist_ok=True)
    (config / "window.lua").write_text('gladterm.set_tab_title("Startup")\n')
    with window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as other:
        other_pid = int(x("getwindowpid", other))
        title(other, "Session 6 · Startup")
        windows = json.loads(run("cli", "list-windows", "--json"))
        assert {w["window"] for w in windows} == {pid, other_pid}
        run("cli", "spawn", reject=True)
        wait("second window prompt", lambda: "bracketed" in frame(6)["modes"])
        # A shell knows its own session. An external process must choose a window.
        send("gladterm cli spawn")
        title(other, "Session 7")
        assert len(panes(other_pid)) == 2 and len(panes(pid)) == 5
        title(wid, "Session 3 · Private build")

    x("windowfocus", wid)
    top = int(cli("split-pane", "--top", "--", *BASH))
    assert int(cli("get-pane-direction", "down")) == right
    assert int(cli("get-pane-direction", "left")) == left
    cli("activate-pane", "--pane-id", top)
    new = int(cli("split-pane", "--left", "--", *BASH))
    assert int(cli("get-pane-direction", "right")) == top
    cli("perform", "pane.zoom")
    wait("small pane zoom", lambda: frame(9)["cols"] == frame(1)["cols"])
    cli("split-pane", "--right", reject=True)
    cli("perform", "pane.zoom")
    wait(
        "one toggle restores after failure", lambda: frame(9)["cols"] < frame(2)["cols"]
    )
    cli("perform", "pane.to_tab")
    wait("promoted pane", lambda: frame(9)["cols"] == frame(1)["cols"])
    assert next(p for p in panes(pid) if p["pane"] == new)["tab"] == 3

    # Action-based launches must return pane IDs and focus the same neighbours
    # as direct split-pane commands.
    for side, back in [
        ("up", "down"),
        ("down", "up"),
        ("left", "right"),
        ("right", "left"),
    ]:
        original = int(cli("perform", "tab.new"))
        child = int(cli("perform", f"pane.split_{side}"))
        assert int(cli("get-pane-direction", back)) == original
        cli("activate-pane-direction", back)
        assert int(cli("get-pane-direction", side)) == child
        active = next(p for p in panes(pid) if p["active"])
        assert active["pane"] == original
        title(wid, f"Session {active['session']}")

    # Renaming the project directory must not stop a Chat action from opening
    # beside the shell, and that shell must stay usable.
    cli("activate-pane", "--pane-id", left)
    project.rename(HOME / "Moved")
    assert int(cli("perform", "chat.claude")) in {p["pane"] for p in panes(pid)}
    cli("activate-pane", "--pane-id", left)
    title(wid, "Session 2 · Private build")
    send("echo $((7*11))")
    wait("shell after the Chat launch", lambda: "\n77\n" in visible(frame(2)))

    cli("activate-pane", "--pane-id", first["pane"])
    title(wid, "Session 1")
    close_window(wid)
    wait(
        "saved layout released",
        lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
    )


def reattach_after_detach(api):
    with window(cli=[APP]) as wid:
        title(wid, "Session 1")
        restored = panes(int(x("getwindowpid", wid)))
        assert len(restored) > 1 and not any(p["title"] == "Startup" for p in restored)
    wait(
        "restored window released",
        lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
    )
    with window(2, cli=[APP]) as wid:
        title(wid, "Session 2")
        pid = int(x("getwindowpid", wid))
        (old,) = panes(pid)
        x("key", "ctrl+shift+w")
        wait("blank workspace", lambda: x("getwindowname", wid) == "GladTerm")
        x("key", "ctrl+shift+o")
        title(wid, "Sessions")
        x("key", "Home", "Return")
        title(wid, "Session 1")

        # A stale ID must not redirect a paste to the newly active shell.
        paste = ("cli", "--window", pid, "send-text", "--pane-id")
        run(*paste, old["pane"], "wrong shell", reject=True)
        restored = panes(pid)
        assert all(p["pane"] != old["pane"] for p in restored)
        active = next(p for p in restored if p["active"])
        assert active["session"] == 1
        paste_expression(pid, active["pane"], "$((7*13))")
        x("key", "Return")
        wait(
            "restored shell accepts its new pane ID",
            lambda: "\n91\n" in visible(api.call("poll", id=1, after=0, wait=0)),
        )


def detached_workspace(api):
    sid = api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    with window(sid, cli=[APP]) as parent:
        title(parent, f"Session {sid}")
        pid = int(x("getwindowpid", parent))
        (original,) = panes(pid)
        # An empty window would close by itself.
        x("key", "ctrl+shift+t")
        wait("second tab", lambda: len(panes(pid)) == 2)
        kept = next(p for p in panes(pid) if p["pane"] != original["pane"])
        title(parent, f"Session {kept['session']}")
        drag_to_new_window(106, 26, tabs=2)
        child = child_window(parent, f"Session {sid}")
        assert int(x("getwindowpid", child)) == pid
        windows = json.loads(run("cli", "list-windows", "--json"))
        (moved,) = [w for w in windows if w["window"] != pid]
        target = moved["window"]
        assert [p["session"] for p in panes(pid)] == [kept["session"]]
        assert panes(target)[0]["session"] == sid
        listing = run("cli", "list-windows")
        for wid in (pid, target):
            assert f"\n{wid}\t" in listing
        run("cli", "set-window-title", "Ambiguous", reject=True)
        run(
            "cli",
            "--window",
            pid,
            "get-text",
            "--pane-id",
            original["pane"],
            reject=True,
        )
        send("gladterm cli set-window-title Child")
        wait(
            "session selects its new window",
            lambda: x("getwindowname", child) == "Child",
        )
        assert x("getwindowname", parent) == f"GladTerm · Session {kept['session']}"
        close_window(parent)
        wait("only the child remains", lambda: visible_windows(child) == [child])
        run("cli", "--window", pid, "list", reject=True)
        script = HOME / "child.lua"
        script.write_text('gladterm.set_window_title("Still here")\n')
        run("lua", "--window", target, script)
        wait("Lua after detach", lambda: x("getwindowname", child) == "Still here")
        _, (reply,) = mcp(target, ("gladterm_list_windows", {}))
        (info,) = reply["result"]["structuredContent"]["windows"]
        assert info["window"] == target and info["panes"][0]["active"]
        socket = HOME / f"gladterm-{os.getuid()}/windows/{target}"
        assert socket.is_socket()
        close_window(child)
        wait("last window releases its endpoint", lambda: not socket.exists())


def dialog_keeps_the_keyboard(api):
    folder = HOME / "names"
    folder.mkdir()
    sid = api.call("spawn", argv=BASH, cwd=str(folder), cols=80, rows=24)["id"]

    def frame():
        return api.call("poll", id=sid, after=0, wait=0)

    # Files opens the folder that started the desktop.
    with chdir(folder), window(sid, cli=[APP]) as wid:
        title(wid, f"Session {sid}")
        wait("shell prompt", lambda: "bracketed" in frame()["modes"])
        pid = int(x("getwindowpid", wid))
        (pane,) = panes(pid)
        columns = frame()["cols"]
        x("key", "ctrl+shift+b")
        wait("Files beside the shell", lambda: frame()["cols"] < columns)
        click(200, 143)  # Folder actions
        x("key", *["Down"] * 8, "Return", "sleep", 0.3)  # New file
        x("type", "ab")
        target = ("cli", "--window", pid)
        run(*target, "activate-pane", "--pane-id", pane["pane"], reject=True)
        x("type", "cd")
        x("key", "Return")
        wait("file named in the dialog", (folder / "abcd").is_file)
        assert "cd" not in visible(frame())


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    # The Chat action needs an executable named claude. Never start a real one.
    (HOME / "claude").symlink_to("/usr/bin/false")
    os.environ["PATH"] = f"{HOME}:{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    control = HOME / f"gladterm-{os.getuid()}/control"
    env = os.environ | {
        "SHELL": "/bin/bash",
        "PATH": f"{ROOT}:/usr/bin:/bin",
        "PS1": "$ ",
    }
    with sp.Popen(
        [APP, "serve", "--engine", env["GLADTERM_ENGINE"]], cwd=HOME, env=env
    ) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(
                    api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"],
                    cli=[APP],
                ) as first_window,
            ):
                exercise(api, first_window)
                reattach_after_detach(api)
                detached_workspace(api)
                dialog_keeps_the_keyboard(api)
            print("CLI, Lua, MCP permissions and detached window routing passed")
        finally:
            daemon.terminate()
