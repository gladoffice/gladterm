"""gladterm host with a second private service as the host. No SSH server runs."""

import json
import os
import signal
import subprocess as sp
from contextlib import closing
from pathlib import Path
from time import sleep

import classic
from cli import APP, BASH, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from cli_notification import SHOWN, desktop
from crash import serve
from flow import (
    SOCKET,
    Connection,
    click,
    count,
    double_click,
    return_to_main,
    screen,
    terminal_active,
    title,
    wait,
    x,
)

from tests.test_daemon import visible

HOSTS = HOME / ".config/gladterm/hosts.json"
SETTINGS = HOME / ".config/gladterm/settings.json"

SSH_PID, SLOW, LISTS = HOME / "ssh-pid", HOME / "slow", HOME / "lists"
HELD, ASKS = HOME / "held", HOME / "asks"

# Takes the arguments of the real client and forwards the socket locally. It
# notes the questions for a list, and holds them up while the file `slow` exists.
# With the file `held`, the host never learns that a connection is gone. While
# the file `asks` exists, the key waits for its user.
SSH = f"""#!/usr/bin/python3 -I
import os, socket, sys, threading, time
if sys.argv[-1] == "broken":
    sys.exit(255)
open({str(SSH_PID)!r}, "w").write(str(os.getpid()))
"""
SSH += f"SLOW, LISTS, HELD = {str(SLOW)!r}, {str(LISTS)!r}, {str(HELD)!r}\n"
SSH += f"ASKS = {str(ASKS)!r}"
SSH += """
while os.path.exists(ASKS):
    time.sleep(0.05)
local, remote = sys.argv[sys.argv.index("-L") + 1].split(":")
def copy(source, target):
    while data := source.recv(65536):
        if b'"op":"list"' in data:
            open(LISTS, "ab").write(data)
            while os.path.exists(SLOW):
                time.sleep(0.05)
        target.sendall(data)
    target.shutdown(socket.SHUT_WR)
listener = socket.socket(socket.AF_UNIX)
listener.bind(local)
listener.listen()
while True:
    client = listener.accept()[0]
    server = socket.socket(socket.AF_UNIX)
    server.connect(remote)
    if os.path.exists(HELD) and not os.fork():
        listener.close()
        client.close()
        while os.path.exists(HELD):
            time.sleep(0.05)
        os._exit(0)
    for pair in ((client, server), (server, client)):
        threading.Thread(target=copy, args=pair, daemon=True).start()
"""


def saved():
    return [entry["target"] for entry in json.loads(HOSTS.read_text())]


def one_forgotten(cli):
    """The next host comes under the pointer while the user double-clicks."""

    def forget():
        image = screen()
        for y in range(230, 800):
            for left in range(500, 930):
                r, g, b = image.getpixel((left, y))
                if r > 215 and r - b > 65 and r - g > 65:
                    return left + 4, y + 4

    names = ["one", "two", "three"]
    for name in names:
        cli.text("host", "add", name, "--socket", SOCKET)
    x("key", "ctrl+shift+h")
    title(cli.wid, "Hosts")
    double_click(*wait("Forget", forget))
    assert saved() == names[1:], saved()
    x("key", "Escape")
    return_to_main(cli.wid)
    for name in names[1:]:
        cli.text("host", "remove", name)


def exercise(cli):
    one_forgotten(cli)
    with serve() as (_, remote):
        sessions_tab(cli, remote)
        hosts(cli, remote)
        network(cli, remote)
        slow_answer(cli, remote)
        connections(cli, remote)
    with serve() as (_, remote):
        replaced_service(cli, remote)


def state(cli, name="lab"):
    entries = cli.json("host", "list")["hosts"]
    return next((h["state"] for h in entries if h["host"] == name), None)


def lose_connection():
    os.kill(int(SSH_PID.read_text()), signal.SIGKILL)


def folder(remote, session):
    sessions = remote.call("list", folders=True)["sessions"]
    return next(s["current_directory"] for s in sessions if s["id"] == session)


def network(cli, remote):
    """The laptop gets another address, so the host keeps the dead connection."""
    active = cli.active()
    cli.text("host", "add", "lab", "--socket", SOCKET)
    shell = remote.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]

    def controlled():
        sessions = remote.call("list")["sessions"]
        return next(s["controlled"] for s in sessions if s["id"] == shell)

    HELD.touch()
    cli.text("host", "open", "lab", "--attach", shell, "--focus")
    wait("remote tab selected", lambda: "lab" in x("getwindowname", cli.wid))
    assert controlled()
    lose_connection()
    wait("lost", lambda: state(cli) == "lost")
    assert controlled(), "the host noticed"
    x("key", "F5")
    wait("own connection replaced", lambda: state(cli) == "connected")
    click(700, 500)  # Resume typing.
    x("type", "echo $((6*7))")
    x("key", "Return")
    wait(
        "typing works",
        lambda: "\n42\n" in visible(remote.call("poll", id=shell, after=0, wait=0)),
    )

    # Somebody else took over during an outage. That stays theirs.
    lose_connection()
    wait("lost again", lambda: state(cli) == "lost")
    HELD.unlink()
    wait("released", lambda: not controlled())
    with closing(Connection(SOCKET)) as other:
        other.call("claim", id=shell)
        x("key", "F5")
        sleep(2)
        assert state(cli) == "lost"
        other.call("input", id=shell, data=list(b"echo mine\n"))
    wait("free again", lambda: not controlled())
    x("key", "F5")
    wait("connected", lambda: state(cli) == "connected")
    cli.text("host", "disconnect", "lab")
    cli.text("host", "remove", "lab")
    wait("released", lambda: not controlled())
    remote.call("close", id=shell)
    cli.text("pane", "focus", "--pane", active)


def slow_answer(cli, remote):
    """The key asks its user, who takes a while or gives up."""
    active = cli.active()
    cli.text("host", "add", "lab", "--socket", SOCKET)
    ASKS.touch()
    with sp.Popen([APP, "host", "open", "lab", "--focus", "--", *BASH]) as opening:
        sleep(14)
        ASKS.unlink()
        assert opening.wait(30) == 0
    wait("remote tab selected", lambda: "lab" in x("getwindowname", cli.wid))

    lose_connection()
    wait("lost", lambda: state(cli) == "lost")
    ASKS.touch()
    SSH_PID.write_text("")
    x("key", "F5")
    process = Path("/proc", wait("ssh asks", SSH_PID.read_text))
    x("key", "Escape")
    wait("ssh canceled", lambda: not process.exists())
    assert state(cli) == "lost"
    ASKS.unlink()
    x("key", "F5")
    wait("connected", lambda: state(cli) == "connected")

    # Reopening a closed tab connects as well. Escape keeps it for the next try.
    click(700, 500)
    x("key", "ctrl+shift+w")
    wait("tunnel closed", lambda: state(cli) == "closed")
    ASKS.touch()
    SSH_PID.write_text("")
    x("key", "ctrl+alt+shift+t")
    process = Path("/proc", wait("ssh asks again", SSH_PID.read_text))
    x("key", "Escape")
    wait("ssh canceled again", lambda: not process.exists())
    wait("terminal usable", terminal_active)
    ASKS.unlink()
    x("key", "ctrl+alt+shift+t")
    wait("tab came back", lambda: state(cli) == "connected")
    cli.text("host", "disconnect", "lab")
    cli.text("host", "remove", "lab")
    remote.call("close", id=max(s["id"] for s in remote.call("list")["sessions"]))
    cli.text("pane", "focus", "--pane", active)


def connections(cli, remote):
    """What a window does while a host is slow or gone."""
    active = cli.active()
    cli.text("host", "add", "lab", "--socket", SOCKET)
    cli.text("host", "connect", "lab")
    assert state(cli) == "connected"
    # Sessions alone keeps the old socket too, in any window.
    made = cli.json("window", "new", "--window", cli.window)
    for window in (cli.window, made["window"]):
        change = ("host", "set", "lab", "--socket", "/tmp/other", "--window", window)
        assert "host disconnect lab" in cli.fails(FAILED, *change)
    cli.text("window", "close", "--end", "--window", made["window"])
    wait("one window", lambda: cli.result("host", "list").returncode == 0)

    # Sessions without a terminal tells that the connection is gone.
    lose_connection()
    wait("lost", lambda: state(cli) == "lost")
    cli.text("host", "connect", "lab")
    wait("connected", lambda: state(cli) == "connected")

    # Opening asks only for the numbers. A disconnect waits for it.
    shell = remote.call("spawn", argv=BASH, cwd="/tmp", cols=80, rows=24)["id"]
    sleep(1)  # Sessions reads its own list of the new shell.
    LISTS.write_bytes(b"")
    SLOW.touch()
    attach = ("host", "open", "lab", "--attach", str(shell), "--focus")
    with sp.Popen([APP, *attach], stdout=sp.PIPE) as opening:
        # Sessions can ask for its own list at the same time.
        brief = b'"agents":false,"folders":false'
        wait("question for the list", lambda: brief in LISTS.read_bytes())
        assert "still running" in cli.fails(FAILED, "host", "disconnect", "lab")
        SLOW.unlink()
        assert opening.wait(30) == 0
    pane = cli.active()
    assert pane != active

    # A pane that controls the session does not only watch it.
    assert f"Pane {pane} " in cli.fails(FAILED, *attach, "--watch")
    assert cli.json(*attach)["pane"] == pane

    # Sessions goes back to this computer while the host still answers. Its news
    # reaches the desktop all the same.
    noisy = remote.call("spawn", argv=BASH, cwd="/tmp", cols=80, rows=24)["id"]
    cli.text("pane", "focus", "--pane", active)
    sleep(6)  # A hidden list looks every five seconds.
    LISTS.write_bytes(b"")
    SLOW.touch()
    remote.call("input", id=noisy, data=list(b"exit 3\n"))
    wait("question for names", lambda: b'"folders":true' in LISTS.read_bytes())
    x("key", "ctrl+shift+o")
    sleep(2)
    with sp.Popen(["xev"], stdout=sp.DEVNULL) as other_app:
        try:
            shown = x("search", "--sync", "--onlyvisible", "--name", "Event Tester")
            x("windowfocus", "--sync", shown.splitlines()[0], "sleep", 0.5)
            SLOW.unlink()
            assert SHOWN.get(timeout=10)["title"].endswith(f" · {noisy}")
        finally:
            other_app.terminate()
    x("windowfocus", "--sync", cli.wid)
    cli.text("host", "connect", "lab")
    cli.text("notification", "clear")
    cli.text("pane", "focus", "--pane", pane)

    # Neither does a pane without a connection count as an open terminal.
    lose_connection()
    wait("lost", lambda: state(cli) == "lost")
    assert "F5" in cli.fails(FAILED, *attach)
    # The connection works again, but this pane shows only its old screen.
    other = remote.call("spawn", argv=BASH, cwd="/tmp", cols=80, rows=24)["id"]
    cli.text("host", "connect", "lab")
    sleep(1)
    remote.call("claim", id=shell)
    remote.call("input", id=shell, data=list(b"exit 3\n"))
    listed = ("notification", "list")
    wait("unread news", lambda: cli.json(*listed)["notifications"])
    sleep(3)
    assert cli.json(*listed)["notifications"], "nobody saw it"
    cli.text("notification", "clear")
    remote.call("watch")
    cli.text("host", "disconnect", "lab")

    # A tab opens again in the last folder on the host.
    cli.text("host", "open", "lab", "--attach", other, "--focus")
    wait("remote tab selected", lambda: "lab" in x("getwindowname", cli.wid))
    x("type", "cd /usr")
    x("key", "Return")
    wait("another folder", lambda: folder(remote, other) == "/usr")
    cli.text("host", "connect", "lab")
    x("type", "exit")
    x("key", "Return")
    before = {s["id"] for s in remote.call("list")["sessions"]}
    sleep(1)
    if cli.active() != active:
        x("key", "ctrl+shift+w")
    wait("closed tab", lambda: cli.active() == active)
    x("key", "ctrl+alt+shift+t")
    new = lambda: {s["id"] for s in remote.call("list")["sessions"]} - before
    wait("shell on the host", new)
    wait("last folder", lambda: folder(remote, *new()) == "/usr")
    cli.text("host", "disconnect", "lab")

    # The user agreed to the host as it was then.
    rules(manage="ask")
    agent = Agent(cli.api, "codex")
    call = agent.start("host", "connect", "lab", "--window", cli.window)
    sleep(2)
    assert not Path(f"{call}.code").exists()
    cli.text("host", "set", "lab", "--socket", "/tmp/other")
    x("key", "ctrl+alt+g", "Right", "sleep", 1, "key", "Return")
    code, _, error = agent.finish(call)
    assert "host changed" in error, (code, error)
    cli.text("host", "set", "lab", "--socket", SOCKET)

    # The next service gives the same numbers to other sessions.
    cli.text("host", "connect", "lab")


def replaced_service(cli, remote):
    shell = remote.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)["id"]
    attach = ("host", "open", "lab", "--attach", shell)
    # The tunnel to the old service can still break once.
    wait("replaced service", lambda: "replaced" in cli.fails(FAILED, *attach))
    assert not remote.call("list")["sessions"][0]["controlled"]
    cli.text("host", "connect", "lab")
    assert cli.json(*attach)["session"] == shell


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
    with desktop():
        main(exercise)
