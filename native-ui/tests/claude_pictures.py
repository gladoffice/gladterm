"""GLADTERM_CLAUDE=$(command -v claude) native-ui/tests/run.sh native-ui/tests/claude_pictures.py

Stock Claude Code shows pasted and read pictures in the window. With --off the user
has turned them off, and with --tmux it runs inside tmux, where it must show no boxes."""

import json
import os
import shutil
import subprocess as sp
import sys
import threading
from contextlib import closing
from http.server import ThreadingHTTPServer
from pathlib import Path

import claude_chat
from crash import window
from editor import set_clipboard
from flow import CLI, SOCKET, at_rest, capture, chat_active, count, wait, x
from flow import terminal_active as in_terminal
from PIL import Image

from tests.processes import wait_for_service
from ui.wire import Connection

RED, BLUE = (200, 40, 40), (40, 60, 210)
GRID = (20, 64, 920, 700)
# The pictures of the terminal that Chat lacks.
ABOVE = (0, 56, 940, 98)
HOME = Path.home()


def script(messages):
    last = str(messages[-1]["content"])
    if "Look at blue" in last and "tool_result" not in last:
        path = str(HOME / "demo/blue.png")
        return "", {"id": "toolu_blue", "name": "Read", "input": {"file_path": path}}
    return "Finished.", None


def main(mode):
    with ThreadingHTTPServer(("127.0.0.1", 0), claude_chat.Provider) as server:
        server.script = script
        binary = os.environ["GLADTERM_CLAUDE"]
        env, project = claude_chat.environment(HOME, server.server_port, binary)
        (HOME / ".claude").mkdir()
        (HOME / ".claude/settings.json").write_text(json.dumps({"tui": "fullscreen"}))
        for name, color in [("red", RED), ("blue", BLUE)]:
            Image.new("RGB", (640, 400), color).save(project / f"{name}.png")
        if mode == "--off":
            env["CLAUDE_CODE_IMAGE_THUMBNAILS"] = "0"
        command = ["claude", "--cd", project, "--detach"]
        if mode == "--tmux":
            # As if Claude Code itself had started the service.
            env["CLAUDE_CODE_FORCE_TERMINAL_IMAGES"] = "1"
            env["CLAUDE_CODE_IMAGE_THUMBNAILS"] = "1"
            tmux = ["tmux", "-S", HOME / "tmux", "-f", "/dev/null", "new", "claude"]
            command = ["open", "--cd", project, "--detach", "--", *tmux]
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([*CLI, "serve"], env=env, cwd=HOME) as daemon:
            try:
                wait_for_service(daemon, SOCKET)
                sid = int(sp.check_output([*CLI, *command], env=env))
                with closing(Connection(SOCKET)) as api, window(sid):
                    look(api, sid, mode, project)
            finally:
                daemon.terminate()
                server.shutdown()


def look(api, sid, mode, project):
    def lines():
        rows = api.call("poll", id=sid, after=0, wait=0)["lines"]
        return ["".join(run[1] for run in row) for row in rows]

    def text():
        return "\n".join(lines())

    def answers():
        return text().count("● Finished.")

    def area(color):
        return count(color, GRID)

    if mode != "--tmux":
        wait("Chat", lambda: chat_active() and claude_chat.ready(), timeout=60)
        x("key", "F6")
    wait("prompt", lambda: in_terminal() and "❯" in text(), timeout=60)
    at_rest(GRID)
    # Claude Code attaches the file of a pasted path.
    set_clipboard(str(project / "red.png"))
    x("key", "ctrl+shift+v")
    wait("attached picture", lambda: "[Image #1]" in text())
    x("type", " What is this?")
    x("key", "Return")
    wait("first answer", lambda: answers() == 1)
    shown = mode is None
    if shown:
        wait("pasted picture", lambda: area(RED) > 10_000)
    x("type", "Look at blue")
    wait("typed", lambda: "Look at blue" in text())
    x("key", "Return")
    wait("second answer", lambda: answers() == 2)
    if not shown:
        at_rest(GRID)
        assert not area(RED) and not area(BLUE) and "╭──" not in text(), text()
        return
    wait("picture that Claude read", lambda: area(BLUE) > 10_000)
    capture("claude-pictures")
    small = area(RED), area(BLUE)
    x("key", "F6")
    wait("Chat again", chat_active)
    wait("pictures in Chat", lambda: area(RED) > 1500 and area(BLUE) > 1500)
    at_rest(GRID)
    # They are on the terminal's screen too, but one of each is enough.
    assert not count(RED, ABOVE) and not count(BLUE, ABOVE)
    x("key", "F6")
    wait("same pictures", lambda: in_terminal() and (area(RED), area(BLUE)) == small)


if __name__ == "__main__":
    if "--tmux" in sys.argv and not shutil.which("tmux"):
        print("Skipped. This needs tmux.")
        sys.exit()
    main(*(sys.argv[1:] or [None]))
    print("Claude Code pictures passed")
