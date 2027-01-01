"""Reopen a managed conversation through an OpenSSH host in a fresh desktop."""

import os
import shlex
import subprocess as sp
import sys
import threading
from contextlib import closing, contextmanager
from http.server import ThreadingHTTPServer
from pathlib import Path
from time import sleep

import claude_chat
import codex_chat
from codex_chat import copy_last, ready
from crash import shell, window
from flow import (
    CLI,
    Connection,
    at_rest,
    chat_active,
    click,
    count,
    keep_sessions,
    screen,
    title,
    wait,
    x,
)
from hosts import local_service
from sessions import close_window

from tests.processes import wait_for_service
from tests.ssh_tunnel import isolated_server
from tests.test_daemon import visible


@contextmanager
def managed(harness, binary, socket):
    # Separate homes, daemons and event directories. Only the server runs the CLI.
    home = socket.parent
    home.mkdir(mode=0o700)
    fixture, provider = {
        "codex": (codex_chat, codex_chat.Responses),
        "claude": (claude_chat, claude_chat.Provider),
    }[harness]
    cli = [CLI[0], "--socket", socket]
    with ThreadingHTTPServer(("127.0.0.1", 0), provider) as server:
        env, project = fixture.environment(home, server.server_port, binary)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([*cli, "serve"], env=env, cwd=home) as daemon:
            try:
                wait_for_service(daemon, socket)
                sid = sp.check_output(
                    [*cli, harness, "--cd", project, "--detach"], env=env, timeout=10
                )
                assert int(sid) == 1
                with closing(Connection(str(socket))) as remote:
                    yield remote, fixture.inputs
            finally:
                daemon.terminate()
                server.shutdown()


@contextmanager
def desktop(accept, new_host=None):
    with window(1, cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+h")
        title(wid, "Hosts")
        if new_host is None:
            at_rest()  # The title changes before the button shows.
            click(873, 321)  # Connect to the saved host
        else:
            x("type", "workstation")
            x("key", "Tab")
            x("type", new_host)
            x("key", "Return")
        with accept():
            title(wid, "Sessions")
            x("key", "Return")
            try:
                yield wid
            except Exception:
                screen().save("native-ui/target/failed-remote-chat.png")
                raise


def exercise(local, remote, socket, accept, harness, inputs):
    def raw(api):
        return visible(api.call("poll", id=1, after=0, wait=0))

    def session():
        return remote.call("list")["sessions"][0]

    # A client hook distinguishes the structured transcript from a grid scrape
    # and makes an incorrect replay as a live event visible to the user.
    hooks = Path.home() / ".config/gladterm/chat-hooks"
    hooks.mkdir(parents=True)
    (hooks / "10-test.lua").write_text("""
function handle(e)
    if e.kind == "before_message_display" then
        return {text = e.initial and "Restored reply" or "Live reply"}
    end
    return {}
end
""")
    assert shell(local)["id"] == 1
    pid = session()["pid"]
    # A single turn can issue multiple model requests. Count CLI completions.
    if harness == "claude":
        answer, completed = "A terminal with two views", '"Stop"'
    else:
        answer, completed = "separate conversation", '"turn/completed"'
    log = next(socket.parent.glob("events-*/events.jsonl"))
    with desktop(accept, new_host=socket) as wid:
        title(wid, "Session 1 · workstation")
        wait("automatic remote Chat", ready)
        # Sessions stays docked after attach. Check the SSH badge in the Chat pane.
        wait("Chat host badge", lambda: count((24, 67, 98), (390, 52, 700, 165)) > 500)
        assert session()["controlled"]
        x("type", "Explain rain")
        x("key", "Return")
        wait("CLI response in the original PTY", lambda: answer in raw(remote))
        wait("CLI completion", lambda: completed in log.read_text())
        wait("remote Chat ready again", ready)
        assert any("Explain rain" in body for body in inputs)
        assert "Explain rain" not in raw(local) and "Live reply" not in raw(remote)
        wait("live response copied from Chat", lambda: copy_last() == "Live reply")
        close_window(wid)
        wait("controller released", lambda: not session()["controlled"])

    remote.call("claim", id=1)
    with desktop(accept) as wid:
        title(wid, "Watching 1 · workstation")
        x("key", "F6")
        wait("read-only Chat", chat_active)
        sleep(0.3)
        assert not ready()
        wait(
            "remote history copied",
            lambda: copy_last(watching=True) == "Restored reply",
        )
        x("type", "should never run")
        x("key", "Return")
        sleep(0.3)
        assert all("should never run" not in body for body in inputs)
        assert "should never run" not in raw(remote)
        assert log.read_text().count(completed) == 1
        assert session()["pid"] == pid
    print(f"SSH {harness} sent once, reopened history read-only and kept the PTY.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    harness, binary = sys.argv[1:]
    socket = Path.home() / "remote/control"
    with (
        managed(harness, binary, socket) as (remote, inputs),
        local_service() as local,
        isolated_server(socket) as (config, accept),
    ):
        ssh = Path.home() / "ssh"
        ssh.write_text(
            f'#!/bin/sh\nexec /usr/bin/ssh -F {shlex.quote(str(config))} "$@"\n'
        )
        ssh.chmod(0o700)
        os.environ["PATH"] = f"{Path.home()}:{os.environ['PATH']}"
        exercise(local, remote, socket, accept, harness, inputs)
