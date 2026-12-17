"""Launch an installed ACP preset through the real GPUI New menu."""

import os
import subprocess as sp
import sys
from contextlib import closing

from automation import APP, BASH, HOME
from crash import window
from flow import ROOT, Connection, click, count, screen, terminal_active, wait, x
from workspace import send, title

from tests.opencode_acp import ready
from tests.test_acp import STATUS_AGENT


def exercise(api, wid):
    title(wid, "Session 1")
    wait("terminal", terminal_active)
    x("mousemove", 224, 26)
    # Wait for the SVGs themselves, not just their light backgrounds.
    for center in (204, 244):
        wait(
            "installed ACP icon",
            lambda x=center: count((0, 0, 0), (x - 11, 103, x + 11, 125)) > 5,
        )
    screen().save(ROOT / "native-ui/target/launch-acp.png")
    assert not (HOME / "invoked").exists()
    name = "qwen" if "--qwen" in sys.argv else "codebuddy"
    click(244 if name == "qwen" else 204, 115)
    wait(f"{name} ACP session", ready)
    session = next(s for s in api.call("list", agents=True)["sessions"] if s["id"] == 2)
    assert session["agent"] == name, session
    send("status please")
    wait("agent reported usage", lambda: count((56, 189, 248), (776, 814, 940, 834)) >= 15)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    # The desktop and daemon both lack the interactive shell's NVM path.
    nvm = HOME / ".nvm"
    node = nvm / "versions/node/v24.21.0/bin"
    node.mkdir(parents=True)
    (nvm / "alias").mkdir()
    (nvm / "alias/default").write_text("24\n")
    (node / "node").symlink_to("/usr/bin/python3")
    for name in ("codebuddy", "qwen"):
        program = (node if name == "codebuddy" else HOME) / name
        interpreter = "/usr/bin/env node" if name == "codebuddy" else "/usr/bin/python3"
        flags = ["--acp"] if name == "codebuddy" else ["--acp", "--experimental-skills"]
        program.write_text(
            f"#!{interpreter}\nimport sys, pathlib\n"
            "pathlib.Path.home().joinpath('invoked').touch()\n"
            f"assert sys.argv[1:] == {flags!r}\n"
            + STATUS_AGENT
        )
        program.chmod(0o700)
    os.environ["PATH"] = f"{HOME}:{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    control = HOME / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=HOME) as daemon:
        try:
            wait("private service", control.is_socket)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[APP, "open", "--cd", HOME, "--", *BASH]) as wid,
            ):
                try:
                    exercise(api, wid)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-launch-acp.png")
                    raise
        finally:
            daemon.terminate()
