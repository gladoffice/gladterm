"""Run native-ui/tests/run.sh tests/opencode_live.py with stock OpenCode 2 in PATH."""

import json
import os
import shutil
import subprocess as sp
import sys
import threading
from contextlib import closing
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path.cwd() / "native-ui/tests"))
from crash import window
from editor import clipboard
from flow import CLI, ROOT, SOCKET, click, count, screen, wait, x

from ui.wire import Connection

PROMPT = "check the local adapter"
CODE = "Hello from OpenCode"


class Provider(BaseHTTPRequestHandler):
    """Only the model is a fixture. OpenCode and both plugins run unmodified."""

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if self.path != "/v1/chat/completions" or body["model"] != "sample":
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()
        for text in ("## Local answer\n\n```text\n", CODE + "\n```", ""):
            frame = {
                "id": "local",
                "object": "chat.completion.chunk",
                "created": 1700000000,
                "model": "sample",
                "choices": [
                    {
                        "index": 0,
                        "delta": {"content": text} if text else {},
                        "finish_reason": None if text else "stop",
                    }
                ],
            }
            self.wfile.write(("data: " + json.dumps(frame) + "\n\n").encode())
        self.wfile.write(b"data: [DONE]\n\n")


def install(home, port):
    folder = home / ".config/opencode"
    folder.mkdir(parents=True)
    config = {
        "model": "fixture/sample",
        "providers": {
            "fixture": {
                "name": "Offline",
                "env": ["FIXTURE_KEY"],
                "package": "@opencode/ai/providers/openai-compatible",
                "settings": {"baseURL": f"http://127.0.0.1:{port}/v1"},
                "models": {"sample": {"name": "OfflineDemo"}},
            }
        },
    }
    (folder / "opencode.json").write_text(json.dumps(config))
    sp.run([*CLI, "plugin", "install", ROOT / "plugins/opencode.chat.lua"], check=True)
    dest = home / ".config/gladterm/plugins/opencode"
    dest.mkdir()
    shutil.copy(ROOT / "plugins/opencode/index.js", dest)


def exercise(api, sid):
    def raw():
        frame = api.call("poll", id=sid, after=0, wait=0)
        return "\n".join("".join(c[1] for c in line) for line in frame["lines"])

    def composer():
        return count((24, 35, 51), (120, 650, 800, 841)) > 20000

    def code_header():
        image = screen()
        return next(
            (y for y in range(120, 640) if image.getpixel((450, y)) == (32, 44, 60)),
            None,
        )

    wait("OpenCode selected the loopback model", lambda: "OfflineDemo" in raw())
    wait("Chat opened the draft composer", composer)
    x("type", PROMPT)
    x("key", "ctrl+a", "ctrl+c")
    assert clipboard() == PROMPT and PROMPT not in raw()
    x("key", "F6")
    wait("original TUI", lambda: not composer())
    x("key", "ctrl+shift+v")
    wait("pasted draft", lambda: PROMPT in raw())
    x("key", "Return")
    x("key", "F6")
    log = next(Path.home().glob("events-*/events.jsonl"))
    wait("OpenCode finished", lambda: "session.execution.succeeded" in log.read_text())
    wait("OpenCode rendered the same answer", lambda: CODE in raw())
    y = wait("Chat code block", code_header)
    if os.getenv("GLADTERM_CAPTURE"):
        screen().save(ROOT / "native-ui/target/chat-opencode.png")
    click(815, y + 15)
    assert clipboard() == CODE, clipboard()
    records = [json.loads(line) for line in log.read_text().splitlines()]
    assert len({r["session"] for r in records}) == 1
    names = [r["event"] for r in records]
    assert names.count("session.inbox.enqueued") == 1 and PROMPT not in log.read_text()
    assert "session.text.delta" in names and names.count("session.text.ended") == 1
    print(
        "OpenCode TUI → private stream → Chat code copy OK. One prompt, no prompt log."
    )


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh tests/opencode_live.py")
    binary = shutil.which("opencode")
    if not binary:
        raise RuntimeError("Install OpenCode 2 and add opencode to PATH.")
    home = Path.home()
    project = home / "example"
    project.mkdir()
    env = {
        "HOME": str(home),
        "PATH": str(Path(binary).parent) + ":/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "FIXTURE_KEY": "loopback-only",
        "OPENCODE_DISABLE_MODELS_FETCH": "true",
        "OPENCODE_DISABLE_AUTOUPDATE": "true",
    }
    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server:
        install(home, server.server_port)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with sp.Popen([*CLI, "serve"], env=env, cwd=home) as daemon:
            try:
                wait("daemon", Path(SOCKET).is_socket)
                sid = int(
                    sp.check_output(
                        [*CLI, "run", "opencode", "--cd", project, "--detach"]
                    )
                )
                with closing(Connection(SOCKET)) as api, window(sid):
                    try:
                        exercise(api, sid)
                    except Exception:
                        screen().save(ROOT / "native-ui/target/opencode-failed.png")
                        raise
                    finally:
                        api.call("close", id=sid)
            finally:
                daemon.terminate()
                server.shutdown()


if __name__ == "__main__":
    main()
