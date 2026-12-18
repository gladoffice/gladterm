"""Configure an ACP command, negotiate in isolation, then start real Chat from New."""

import json
import os
import subprocess as sp
from contextlib import closing
from time import sleep

import classic
from automation import APP, BASH, HOME
from crash import window
from editor import keys
from flow import ROOT, Connection, click, count, screen, terminal_active, wait, x
from tab_titles import paste
from workspace import send, title

from tests.opencode_acp import ready
from tests.test_acp import STATUS_AGENT

config = HOME / ".config/gladterm/acp.json"
marker = HOME / "initialized"
calls = HOME / "calls"
logo = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">\n<rect width="24" height="24" fill="#fe37ab"/>\n</svg>'
pink = (254, 55, 171)


def settings(wid):
    wait("terminal", terminal_active)
    keys("ctrl+comma")
    title(wid, "Settings")
    keys("ctrl+4")
    sleep(0.6)


def exercise(api, wid, command):
    title(wid, "Session 1")
    settings(wid)
    for value in (
        "test-cli",
        "Orchid",
        str(command),
        "--stdio 'literal value' '$HOME'",
    ):
        paste(value)
        sleep(0.65)  # Keep the X11 clipboard owner until GPUI handles the paste.
        keys("Tab")
    paste("<svg")
    keys("ctrl+s")
    sleep(0.4)
    assert not config.exists()
    keys("ctrl+a")
    paste(logo)
    wait("live SVG preview", lambda: count(pink, (425, 170, 924, 740)) > 1300)
    screen().save(ROOT / "native-ui/target/custom-acp.png")
    assert not calls.exists()
    keys("ctrl+Return")
    wait("ACP initialized", marker.exists, timeout=25)
    sleep(0.5)
    assert calls.read_text().splitlines() == ["initialize"]
    assert len(api.call("list")["sessions"]) == 1
    keys("ctrl+s")
    wait("saved", config.exists)
    (entry,) = json.loads(config.read_text())
    assert entry["id"] == "test-cli" and entry["args"] == [
        "--stdio",
        "literal value",
        "$HOME",
    ], entry
    assert entry["svg"] == logo
    keys("Escape")
    title(wid, "Session 1")
    x("mousemove", 224, 26)
    wait("saved launcher in New", lambda: count(pink, (208, 98, 240, 132)) > 150)
    assert calls.read_text().splitlines() == ["initialize"]
    click(224, 115)
    wait("custom ACP", ready, timeout=30)
    assert calls.read_text().splitlines() == ["initialize", "initialize", "session/new"]
    for rect in [(204, 12, 262, 42), (8, 52, 54, 112)]:
        wait("custom logo", lambda rect=rect: count(pink, rect) > 100)
    send("status please")
    wait("live ACP reply", lambda: count(classic.ACCENT, (776, 814, 940, 834)) >= 15)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    program = HOME / "my cli"
    program.write_text(
        "#!/usr/bin/python3\nimport sys, pathlib\n"
        "assert sys.argv[1:]==['--stdio','literal value','$HOME']\n"
        + STATUS_AGENT.replace(
            "return json.loads(input())",
            """frame = json.loads(input())
    with (pathlib.Path.home() / "calls").open("a") as log:
        print(frame["method"], file=log)
    (pathlib.Path.home() / "initialized").touch()
    return frame""",
        )
    )
    program.chmod(0o700)
    os.environ["PATH"] = f"{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait("private service", control.is_socket)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid,
            ):
                try:
                    exercise(api, wid, program)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-custom.png")
                    raise
        finally:
            daemon.terminate()
