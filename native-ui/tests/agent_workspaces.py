"""Launch stock Claude Code and OpenCode in one project with independent drafts."""

import os
import subprocess as sp
import threading
from contextlib import closing
from http.server import ThreadingHTTPServer

import claude_chat
from automation import APP, BASH, HOME
from board import FIRST_ROW, READY
from crash import window
from editor import clipboard
from flow import ROOT, Connection, count, screen, wait, x
from workspace import title

from tests import opencode_acp
from tests.processes import wait_for_service

OUT = ROOT / "native-ui/target"


def exercise(api, wid, project, provider):
    def sessions():
        return {s["id"]: s for s in api.call("overview")["sessions"]}

    title(wid, "Session 1")
    x("key", "ctrl+shift+a")
    title(wid, "Session 2")
    wait("Claude Code", claude_chat.ready)
    assert sessions()[2]["agent"] == "claude"
    x("type", "Review the color palette")
    x("key", "ctrl+a", "ctrl+c")
    wait("local draft", lambda: clipboard() == "Review the color palette")
    x("key", "ctrl+shift+p")
    title(wid, "Command palette")
    x("type", "New OpenCode")
    x("key", "Return")
    title(wid, "Session 3")
    opencode_acp.wait_ready()
    data = sessions()
    assert data[3]["agent"] == "opencode", data[3]
    assert all(s["directory"] == str(project) for s in data.values())
    assert all(s["workspace"] == "Web" for s in data.values())
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "t", "Down", "Return")
    for top in [FIRST_ROW, FIRST_ROW + 48]:
        wait(
            "agent ready in Sessions",
            lambda top=top: count(READY, (0, top, 375, top + 48)) > 18,
        )
    screen().save(OUT / "mixed-agents.png")
    x("key", "Escape")
    title(wid, "Session 3")
    x("type", "Revised")
    x("key", "ctrl+a", "ctrl+c")
    wait("independent new draft", lambda: clipboard() == "Revised")
    x("key", "ctrl+alt+2")
    title(wid, "Session 2")
    wait("Claude reselected", claude_chat.ready)
    x("key", "ctrl+a", "ctrl+c")
    wait(
        "original draft still present",
        lambda: clipboard() == "Review the color palette",
    )
    assert not provider.prompts and not claude_chat.inputs
    pid = x("getwindowpid", wid)
    other = HOME / "other"
    other.mkdir()
    sp.check_output(
        [APP, "cli", "--window", pid, "chat", "opencode"], cwd=other, timeout=15
    )
    title(wid, "Session 4")
    opencode_acp.wait_ready()
    assert sessions()[4]["agent"] == "opencode"
    assert sessions()[4]["directory"] == str(other)
    assert not provider.prompts and not claude_chat.inputs


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    control = HOME / f"gladterm-{os.getuid()}/control"
    with (
        ThreadingHTTPServer(("127.0.0.1", 0), claude_chat.Provider) as cc,
        ThreadingHTTPServer(("127.0.0.1", 0), opencode_acp.Provider) as acp,
    ):
        env, project = claude_chat.environment(
            HOME, cc.server_port, os.environ["GLADTERM_CLAUDE"]
        )
        env.update(
            XDG_RUNTIME_DIR=str(HOME),
            PS1="$ ",
            SHELL="/bin/bash",
            FIXTURE_KEY="loopback-only",
            OPENCODE_DISABLE_MODELS_FETCH="true",
            OPENCODE_DISABLE_AUTOUPDATE="true",
        )
        acp.prompts = []
        opencode_acp.configure(HOME, acp.server_port)
        for provider in [cc, acp]:
            threading.Thread(target=provider.serve_forever, daemon=True).start()
        os.environ["PATH"] = f"{env['PATH']}:{os.environ['PATH']}"
        with sp.Popen([APP, "serve"], env=env, cwd=HOME) as daemon:
            try:
                wait_for_service(daemon, control)
                with (
                    closing(Connection(str(control))) as api,
                    window(
                        cli=[
                            APP,
                            "open",
                            "--workspace",
                            "Web",
                            "--cd",
                            project,
                            "--",
                            *BASH,
                        ]
                    ) as wid,
                ):
                    try:
                        exercise(api, wid, project, acp)
                    except Exception:
                        screen().save(OUT / "agent-launch-failure.png")
                        raise
            finally:
                daemon.terminate()
                cc.shutdown()
                acp.shutdown()
    print(
        "Workspace Chat, independent drafts and CLI launch passed with no submissions."
    )


if __name__ == "__main__":
    main()
