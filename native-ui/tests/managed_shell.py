"""Start stock Claude Code or Codex from Bash, send locally, detach and reattach."""

import os
import shlex
import subprocess as sp
import sys
import threading
from contextlib import closing, contextmanager
from http.server import ThreadingHTTPServer
from pathlib import Path
from time import sleep

import classic
import claude_chat
import codex_chat
from automation import APP, BASH, HOME
from crash import window
from editor import check_draft
from flow import (
    CHAT_X,
    ROOT,
    Connection,
    chat_active,
    click,
    count,
    keep_sessions,
    screen,
    terminal_active,
    wait,
    x,
)
from workspace import send, title

from bench.daemon import memory
from tests.processes import wait_for_service
from tests.test_daemon import visible


def round_trip_draft(api, prompt, ready):
    def foreground():
        return api.call("foreground", id=1)["target"]

    before = foreground()
    assert before
    x("type", prompt)
    x("key", "F6")
    wait("original terminal with draft held locally", terminal_active)
    assert prompt not in visible(api.call("poll", id=1, after=0, wait=0))
    x("key", "F6")
    wait("return to the same Chat", lambda: chat_active() and ready())
    assert foreground() == before
    check_draft(prompt)
    x("key", "End")


def tree_pss(pid):
    tasks = Path(f"/proc/{pid}/task")
    children = {
        int(child)
        for task in tasks.glob("*/children")
        for child in task.read_text().split()
    }
    return memory(pid)["Pss"] + sum(map(tree_pss, children))


def exercise(api, daemon, wid, name, project, fixture):
    def sessions():
        return sorted(api.call("list", agents=True)["sessions"], key=lambda s: s["id"])

    def shell_text():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def footprint(label):
        sleep(0.35)
        gui = int(x("getwindowpid", wid))
        print(
            label,
            "PSS KiB",
            "desktop",
            tree_pss(gui),
            "service",
            memory(daemon)["Pss"],
            "program trees",
            [tree_pss(s["pid"]) for s in sessions()],
            flush=True,
        )

    title(wid, "Session 1")
    wait(
        "shell", lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"]
    )
    wait("toolbar", terminal_active)
    initial = sessions()
    footprint("before")
    send(f"source {shlex.quote(str(ROOT / 'shell/gladterm-chat.sh'))}")
    send(f"cd {shlex.quote(str(project))} && echo $((7*9))")
    wait("project", lambda: "\n63\n" in shell_text())
    assert sessions() == initial
    footprint("sourced")
    send(f"gladterm cli chat {name}")
    title(wid, "Session 2")
    wait("automatic Chat", fixture.ready)
    shell, agent = sessions()
    assert shell == initial[0] and agent["agent"] == name
    row = next(s for s in api.call("overview")["sessions"] if s["id"] == 2)
    assert row["directory"] == str(project)
    footprint("new Chat")
    assert not fixture.inputs

    # The stock CLI can repaint after first displaying its prompt. Wait for a
    # stable frame before the one and only Enter; never retry a guarded send.
    def settled():
        seq = api.call("poll", id=2, after=0, wait=0)["seq"]
        return (
            api.call("poll", id=2, after=seq, wait=500)["seq"] == seq
            and fixture.ready()
        )

    x("type", "Tell me about colors")
    wait("settled prompt", settled)
    x("key", "Return")
    wait(
        "message sent by stock CLI",
        lambda: any("Tell me about colors" in p for p in fixture.inputs),
    )

    def completed():
        entry = next(s for s in api.call("overview")["sessions"] if s["id"] == 2)
        return (
            entry["state"] == "ready"
            and (entry["notice"] or [None, None])[1] == "completed"
        )

    wait("completed", completed)
    wait("Chat ready", fixture.ready)
    # Codex may make additional requests for a title or a summary. Verify
    # submission events, not the number of HTTP requests to the local model.
    log = next(HOME.glob("gladterm-*/events-*/events.jsonl"))
    marker = '"submitted"' if name == "claude" else '"turn/completed"'
    assert log.read_text().count(marker) == 1
    screen().save(ROOT / f"native-ui/target/shell-{name}.png")
    x("key", "ctrl+shift+w")
    title(wid, "Session 1")
    wait("controller released", lambda: not sessions()[1]["controlled"])
    assert sessions()[1]["agent"] == name
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "End")
    wait(
        "detached agent selected in Sessions",
        lambda: count(classic.SELECTED, (8, 285, 372, 333)) > 8000,
    )
    screen().save(ROOT / f"native-ui/target/sessions-{name}.png")
    x("key", "Return")
    title(wid, "Session 2")
    wait("reopened Chat", fixture.ready)
    assert sessions() == [shell, agent]
    assert log.read_text().count(marker) == 1


@contextmanager
def local_agent(name, binary, *, approval=False, hold_reply=None, script=None):
    fixture, provider = {
        "codex": (codex_chat, codex_chat.Responses),
        "claude": (claude_chat, claude_chat.Provider),
    }[name]
    control = HOME / f"gladterm-{os.getuid()}/control"
    with ThreadingHTTPServer(("127.0.0.1", 0), provider) as server:
        server.hold_reply = hold_reply
        server.script = script
        env, project = fixture.environment(HOME, server.server_port, binary)
        if name == "claude" and approval:
            (HOME / ".claude").mkdir(exist_ok=True)
            (HOME / ".claude/settings.json").write_text(
                '{"permissions":{"ask":["Write"]}}'
            )
        if name == "codex" and approval:
            config = HOME / ".codex/config.toml"
            # Commands need a PATH, as they have by default.
            config.write_text(
                config.read_text()
                .replace("shell_tool = false", "shell_tool = true")
                .replace('policy.inherit = "none"', 'policy.inherit = "core"')
            )
        env.update(
            PATH=f"{ROOT}:" + env["PATH"],
            XDG_RUNTIME_DIR=str(HOME),
            SHELL="/bin/bash",
            PS1="$ ",
        )
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([APP, "serve"], env=env, cwd=HOME) as daemon:
            try:
                wait_for_service(daemon, control)
                with closing(Connection(str(control))) as api:
                    yield api, daemon.pid, project, fixture
            finally:
                daemon.terminate()
                server.shutdown()


def main(name, binary, mode=None):
    approval = mode == "--approval"
    with (
        local_agent(name, binary, approval=approval) as (api, daemon, project, fixture),
        window(
            cli=[APP, "open", "--cd", project]
            if approval
            else [APP, "open", "--cd", HOME, "--", *BASH]
        ) as wid,
    ):
        try:
            if approval:
                wait("shell", terminal_active)
                send(name)

                def agent_started():
                    frame = api.call("poll", id=1, after=0, wait=0)
                    return (
                        frame.get("inline")
                        and "bracketed" in frame["modes"]
                        and terminal_active()
                    )

                wait("original agent TUI", agent_started, timeout=45)
                click(CHAT_X, 26)
                x("mousemove", 500, 300)
                wait("ready", lambda: chat_active() and fixture.ready(), timeout=60)
                x("type", "Request fixture write")

                def settled():
                    seq = api.call("poll", id=1, after=0, wait=0)["seq"]
                    return (
                        api.call("poll", id=1, after=seq, wait=700)["seq"] == seq
                        and fixture.ready()
                    )

                wait("stable input", settled, timeout=15)
                x("key", "Return")

                def state():
                    return api.call("overview")["sessions"][0].get("state")

                def raw():
                    return visible(api.call("poll", id=1, after=0, wait=0))

                wait(
                    "approval",
                    lambda: (
                        state() == "approval"
                        and chat_active()
                        and "approval-fixture.txt" in raw()
                    ),
                    timeout=20,
                )
                # The first Enter after a permission handoff must never approve.
                x("key", "Return")
                sleep(0.55)
                assert (
                    state() == "approval"
                    and not (project / "approval-fixture.txt").exists()
                )
                # Chat shows the whole request. Tab goes to it from the draft.
                wait(
                    "request as a form",
                    lambda: count(classic.PERMISSION, (20, 120, 920, 700)) > 30000,
                )
                x("key", "Tab", "sleep", 0.8, "key", "Escape")
                wait("rejected", lambda: state() != "approval", timeout=12)
                assert not (project / "approval-fixture.txt").exists()
                print(
                    name,
                    "blocked stray Enter and rejected the write in a form of Chat.",
                )
                return
            exercise(api, daemon, wid, name, project, fixture)
        except Exception:
            screen().save(ROOT / f"native-ui/target/failed-shell-{name}.png")
            raise
    print(name, "launched in the shell's new directory, sent once and reattached.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    main(*sys.argv[1:])
