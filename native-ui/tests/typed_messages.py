"""GLADTERM_CLAUDE=$(command -v claude) native-ui/tests/run.sh native-ui/tests/typed_messages.py

Chat shows what was typed into a managed Claude Code, also in a new window. The event
file never holds the text."""

import os
import subprocess as sp
import threading
from http.server import ThreadingHTTPServer
from pathlib import Path

import claude_chat
from crash import window
from editor import clipboard, set_clipboard
from flow import CLI, SOCKET, at_rest, chat_active, click, terminal_active, wait, x

from tests.processes import wait_for_service

HOME = Path.home()


TYPED = ["Typed in the terminal", "<bash-input>ls</bash-input> Why?", "Also typed"]


def copied():
    """Use Copy of each message. Replies and messages take turns."""
    for row, text in enumerate(TYPED):
        set_clipboard("nothing")
        click(871, 137 + 178 * row)
        wait(f"{text!r} in Chat", lambda t=text: clipboard() == t)


def main():
    with ThreadingHTTPServer(("127.0.0.1", 0), claude_chat.Provider) as server:
        server.script = lambda messages: ("Finished.", None)
        binary = os.environ["GLADTERM_CLAUDE"]
        env, project = claude_chat.environment(HOME, server.server_port, binary)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([*CLI, "serve"], env=env, cwd=HOME) as daemon:
            try:
                wait_for_service(daemon, SOCKET)
                command = [*CLI, "claude", "--cd", project, "--detach"]
                sid = int(sp.check_output(command, env=env))
                look(sid)
            finally:
                daemon.terminate()
                server.shutdown()


def look(sid):
    with window(sid):
        wait("Chat", lambda: chat_active() and claude_chat.ready(), timeout=45)
        x("key", "F6")
        wait("Terminal", terminal_active)
        at_rest()
        log = next(HOME.glob("events-*/events.jsonl"))
        for number, text in enumerate(TYPED, 1):
            x("type", text)
            x("sleep", 0.6, "key", "Return")
            wait("reply", lambda n=number: log.read_text().count('"Stop"') == n)
            at_rest()
            assert text not in log.read_text()
        x("key", "F6")
        wait("Chat again", lambda: chat_active() and claude_chat.ready())
        at_rest()
        copied()
    with window(sid):
        wait("a new window", lambda: chat_active() and claude_chat.ready(), timeout=30)
        at_rest()
        copied()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run using native-ui/tests/run.sh")
    main()
