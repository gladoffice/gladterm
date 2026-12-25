"""gladterm host with a second private service as the host. No SSH server runs."""

import json
import os
from pathlib import Path

import classic
from cli import BASH, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main
from crash import serve
from flow import SOCKET, count, screen, terminal_active, title, wait, x

HOSTS = HOME / ".config/gladterm/hosts.json"
SETTINGS = HOME / ".config/gladterm/settings.json"

# Takes the arguments of the real client and forwards the socket locally.
SSH = """#!/usr/bin/python3 -I
import os, socket, sys, threading
if sys.argv[-1] == "broken":
    sys.exit(255)
local, remote = sys.argv[sys.argv.index("-L") + 1].split(":")
def copy(source, target):
    while data := source.recv(65536):
        target.sendall(data)
    target.shutdown(socket.SHUT_WR)
listener = socket.socket(socket.AF_UNIX)
listener.bind(local)
listener.listen()
while True:
    client = listener.accept()[0]
    server = socket.socket(socket.AF_UNIX)
    server.connect(remote)
    for pair in ((client, server), (server, client)):
        threading.Thread(target=copy, args=pair, daemon=True).start()
"""


def saved():
    return [entry["target"] for entry in json.loads(HOSTS.read_text())]


def exercise(cli):
    with serve() as (_, remote):
        sessions_tab(cli, remote)
        hosts(cli, remote)


def sessions_tab(cli, remote):
    """Sessions in a tab shows the host of the terminal in front, as in a dock."""
    rows = (0, 200, 900, 700)
    active = cli.active()
    shell = remote.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    cli.text("host", "add", "lab", "--socket", SOCKET)
    cli.text("tab", "new", "--tool", "sessions", "--focus")
    title(cli.wid, "Sessions")
    wait("local list", lambda: count(classic.SELECTED, rows) > 2000)
    local = screen().crop(rows).tobytes()
    cli.text("host", "open", "lab", "--attach", shell["id"], "--focus")
    wait("remote tab selected", lambda: "lab" in x("getwindowname", cli.wid))
    x("key", "ctrl+shift+o")
    title(cli.wid, "Sessions")
    wait(
        "list of the host",
        lambda: (
            count(classic.SELECTED, rows) > 2000
            and screen().crop(rows).tobytes() != local
        ),
    )
    x("key", "68")  # Physical F2. Both hosts have a session 1.
    title(cli.wid, "Rename session")
    x("type", "far")
    x("key", "Return")
    wait("renamed on the host", lambda: remote.call("list")["sessions"][0].get("name"))
    assert all(s.get("name") != "far" for s in cli.api.call("list")["sessions"])
    title(cli.wid, "Sessions")
    x("key", "ctrl+shift+w")
    # Ending a terminal by its pane works on the host, too.
    other = remote.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    cli.text("host", "open", "lab", "--attach", other["id"], "--focus")
    cli.text("pane", "close", "--pane", cli.active(), "--end", "--force")
    left = [s["id"] for s in remote.call("list")["sessions"] if s["exit"] is None]
    assert left == [shell["id"]], left
    cli.text("host", "disconnect", "lab")
    cli.text("host", "remove", "lab")
    wait("released", lambda: not remote.call("list")["sessions"][0]["controlled"])
    remote.call("close", id=shell["id"])
    cli.text("pane", "focus", "--pane", active)


def hosts(cli, remote):
    def state(name):
        entries = cli.json("host", "list")["hosts"]
        return next((h for h in entries if h["host"] == name), None)

    # The saved list. Nothing dials.
    assert cli.json("host", "list") == {"hosts": []}
    cli.text("host", "add", "lab", "--socket", SOCKET)
    cli.text("host", "add", "broken")
    assert saved() == ["lab", "broken"]
    assert HOSTS.stat().st_mode & 0o077 == 0
    assert "host set" in cli.fails(USAGE, "host", "add", "lab")
    cli.fails(USAGE, "host", "add", "-oProxyCommand=x")
    cli.fails(USAGE, "host", "add", "a b")
    cli.fails(USAGE, "host", "set", "lab", "--socket", "relative")
    cli.fails(MISSING, "host", "set", "nobody", "--socket", SOCKET)
    cli.fails(MISSING, "host", "remove", "nobody")
    cli.fails(MISSING, "host", "connect", "nobody")
    cli.fails(MISSING, "host", "disconnect", "lab")
    assert state("lab") == {
        "host": "lab",
        "saved": True,
        "state": "closed",
        "terminals": 0,
        "here": 0,
    }
    assert SOCKET not in cli.text("host", "list")

    # An agent may look, but change nothing without the user.
    settings = json.loads(SETTINGS.read_text())
    SETTINGS.write_text(json.dumps(settings | {"agent_manage": "deny"}))
    agent = Agent(cli.api)
    code, out, _ = agent.run("host", "list", "--json", "--window", cli.window)
    assert code == 0 and len(json.loads(out)["hosts"]) == 2
    for command in (["remove", "lab"], ["connect", "lab"], ["open", "lab"]):
        code, _, error = agent.run("host", *command, "--window", cli.window)
        assert code == DENIED, (command, code, error)
    assert saved() == ["lab", "broken"]
    assert remote.call("list")["sessions"] == []

    # A refused login is the answer. No dialog opens and the focus stays.
    active = cli.active()
    assert "ssh broken" in cli.fails(FAILED, "host", "connect", "broken")
    assert cli.active() == active and terminal_active()

    # Connect shows the sessions of the host beside the terminal.
    shell = remote.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    listing = cli.json("host", "connect", "lab")
    assert [s["session"] for s in listing["sessions"]] == [shell["id"]]
    assert state("lab")["state"] == "connected"
    assert cli.active() == active
    x("type", "echo typed-here > kept")
    x("key", "Return")
    wait("keyboard stays in the shell", (HOME / "kept").exists)

    # Terminals on the host, without focus and with it.
    cli.fails(USAGE, "host", "open", "lab", "--cwd", "relative")
    cli.fails(USAGE, "host", "open", "lab", "--attach", 1, "--", "true")
    cli.fails(MISSING, "host", "open", "lab", "--attach", 99)
    opened = cli.json("host", "open", "lab", "--cwd", "/tmp", "--", *BASH)
    assert opened["host"] == "lab" and opened["tab"] == 2
    assert cli.active() == active
    assert len(remote.call("list")["sessions"]) == 2
    attached = cli.json("host", "open", "lab", "--attach", shell["id"], "--focus")
    assert attached["session"] == shell["id"]
    wait("remote tab selected", lambda: "lab" in x("getwindowname", cli.wid))
    again = cli.json("host", "open", "lab", "--attach", shell["id"])
    assert again["pane"] == attached["pane"]
    assert state("lab")["terminals"] == 2 and state("lab")["here"] == 2
    cli.fails(FAILED, "host", "set", "lab", "--socket", "/tmp/other")

    # A second window has its own connection. Both count it, each closes its own.
    made = cli.json("window", "new", "--window", cli.window)
    first, second = ("--window", cli.window), ("--window", made["window"])

    def lab(window):
        entries = cli.json("host", "list", *window)["hosts"]
        return next(h for h in entries if h["host"] == "lab")

    cli.fails(MISSING, "host", "disconnect", "lab", *second)
    cli.json("host", "open", "lab", *second, "--", *BASH)
    for window, here in ((first, 2), (second, 1)):
        assert (lab(window)["terminals"], lab(window)["here"]) == (3, here)
    closed = cli.json("host", "disconnect", "lab", *second)
    assert closed == {"host": "lab", "detached": 1, "remaining": 2}
    assert (lab(first)["state"], lab(first)["here"]) == ("connected", 2)
    cli.text("window", "close", "--end", *second)
    wait("one window", lambda: cli.result("host", "list").returncode == 0)

    # Removing the entry keeps the terminals. Disconnecting keeps the programs.
    cli.text("host", "remove", "lab")
    assert saved() == ["broken"]
    assert state("lab")["saved"] is False
    closed = cli.json("host", "disconnect", "lab")
    assert closed == {"host": "lab", "detached": 2, "remaining": 0}
    assert state("lab") is None
    sessions = remote.call("list")["sessions"]
    assert len(sessions) == 3 and all(s["exit"] is None for s in sessions)
    wait(
        "released",
        lambda: not any(s["controlled"] for s in remote.call("list")["sessions"]),
    )
    assert cli.active() == active

    assert cli.json("host", "pairing") == {
        "sharing": "off",
        "devices": 0,
        "control": False,
        "joined": False,
    }
    assert isinstance(cli.json("host", "folders")["folders"], list)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    programs = Path.home() / "bin"
    programs.mkdir()
    (programs / "ssh").write_text(SSH)
    (programs / "ssh").chmod(0o700)
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise)
