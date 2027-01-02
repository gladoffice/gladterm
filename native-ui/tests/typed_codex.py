"""native-ui/tests/run.sh native-ui/tests/typed_codex.py /path/to/codex

Chat shows what was typed into a managed Codex, also during a turn and in a new window.
The event file never holds the text."""

import os
import subprocess as sp
import sys
import threading
from http.server import ThreadingHTTPServer
from pathlib import Path

import codex_chat
from crash import window
from editor import clipboard, set_clipboard
from flow import CLI, SOCKET, at_rest, chat_active, click, terminal_active, wait, x

from tests.processes import wait_for_service

HOME = Path.home()
may_answer = threading.Event()


class Responses(codex_chat.Responses):
    def do_POST(self):
        may_answer.wait(30)
        super().do_POST()


# Each message and the place of its Copy button.
TYPED = {
    "Typed in the terminal": 137,
    "Typed before a reply": 342,
    "Typed during a turn": 431,
    "Typed for the next turn": 609,
}


def copied():
    click(500, 110)
    x("key", "Home")
    at_rest()
    for text, y in TYPED.items():
        set_clipboard("nothing")
        click(871, y)
        wait(f"{text!r} in Chat", lambda t=text: clipboard() == t)


def main():
    codex_chat.RESPONSE = "Finished."
    with ThreadingHTTPServer(("127.0.0.1", 0), Responses) as server:
        env, project = codex_chat.environment(HOME, server.server_port, sys.argv[1])
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([*CLI, "serve"], env=env, cwd=HOME) as daemon:
            try:
                wait_for_service(daemon, SOCKET)
                command = [*CLI, "codex", "--cd", project, "--detach"]
                look(int(sp.check_output(command, env=env)))
            finally:
                daemon.terminate()
                server.shutdown()


def look(sid):
    with window(sid):
        wait("Chat", codex_chat.ready, timeout=45)
        x("key", "F6")
        wait("Terminal", terminal_active)
        at_rest()
        log = next(HOME.glob("events-*/events.jsonl"))

        def say(text, key="Return"):
            x("type", text)
            x("sleep", 0.6, "key", key)

        def recorded(what, count):
            wait(f"{count} {what}", lambda: log.read_text().count(what) == count)

        first, second, steering, queued = TYPED
        may_answer.set()
        say(first)
        recorded('"turn/completed"', 1)
        at_rest()
        may_answer.clear()
        say(second)
        recorded('"turn/started"', 1)
        at_rest((0, 100, 900, 700))
        say(steering)
        x("sleep", 0.6)
        say(queued, "Tab")
        x("sleep", 0.6)
        may_answer.set()
        recorded('"turn/completed"', 3)
        assert not any(text in log.read_text() for text in TYPED)
        x("key", "F6")
        wait("Chat again", codex_chat.ready)
        at_rest()
        copied()
    with window(sid):
        wait("a new window", lambda: chat_active() and codex_chat.ready(), timeout=30)
        at_rest()
        copied()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run using native-ui/tests/run.sh")
    main()
