"""Run native-ui/tests/run.sh tests/opencode_acp.py with OpenCode 2 in PATH."""

import json
import os
import shutil
import subprocess as sp
import sys
import threading
from contextlib import closing
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from tests.processes import wait_for_service

sys.path.insert(0, str(Path.cwd() / "native-ui/tests"))
import classic
from crash import window
from editor import check_changed_draft, clipboard
from flow import (
    CLI,
    ROOT,
    Connection,
    chat_in_rows,
    click,
    count,
    screen,
    terminal_active,
    wait,
    x,
)
from workspace import send

from tests.test_daemon import visible


class Provider(BaseHTTPRequestHandler):
    """Only the model is local test data. OpenCode handles all ACP and tool calls."""

    def chunk(self, delta, reason=None):
        frame = {
            "id": "local",
            "object": "chat.completion.chunk",
            "created": 1700000000,
            "model": "sample",
            "choices": [{"index": 0, "delta": delta, "finish_reason": reason}],
        }
        if reason:
            frame["usage"] = {
                "prompt_tokens": 12000,
                "completion_tokens": 345,
                "total_tokens": 12345,
            }
        self.wfile.write(("data: " + json.dumps(frame) + "\n\n").encode())

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if self.path != "/v1/chat/completions" or body["model"] != "sample":
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()
        last = body["messages"][-1]
        reason = "stop"
        if not body.get("tools"):
            self.chunk({"content": "ACP demo"})  # OpenCode names the session.
        elif last["role"] == "tool":
            self.chunk({"content": "## Result\n\n```text\napproved\n```"})
        else:
            text = last["content"]
            self.server.prompts.append(text)
            if text == "Stream\na sample":
                self.chunk({"content": "## Streaming\n\n```text\npartial\n```\n"})
                # Hold the reply open until Stop reaches the provider.
                self.connection.settimeout(30)
                try:
                    assert not self.connection.recv(1)
                except ConnectionResetError:
                    pass
                self.server.cancelled.set()
                return
            assert text in ("deny", "approve"), text
            command = f"printf authorized > {text}.txt"
            call = {
                "index": 0,
                "id": f"call_{text}",
                "type": "function",
                "function": {
                    "name": "shell",
                    "arguments": json.dumps({"command": command}),
                },
            }
            self.chunk({"tool_calls": [call]})
            reason = "tool_calls"
        self.chunk({}, reason)
        self.wfile.write(b"data: [DONE]\n\n")


def configure(home, port):
    chat_in_rows()
    folder = home / ".config/opencode"
    folder.mkdir(parents=True)
    config = {
        "model": "fixture/sample",
        "permission": {"shell": "ask"},
        "providers": {
            "fixture": {
                "name": "Offline",
                "env": ["FIXTURE_KEY"],
                "package": "@opencode/ai/providers/openai-compatible",
                "settings": {"baseURL": f"http://127.0.0.1:{port}/v1"},
                "models": {
                    "sample": {
                        "name": "OfflineDemo",
                        "limit": {"context": 128000, "output": 4096},
                    }
                },
            }
        },
    }
    (folder / "opencode.json").write_text(json.dumps(config))


def ready():
    return count(classic.ACCENT, (700, 740, 920, 855)) > 440


def wait_ready():
    # Allow for cold initialization up to the ACP helper's 45-second deadline.
    wait("OpenCode ACP Chat", ready, timeout=50)


def action(color, top, bottom):
    image = screen()
    return next(
        (
            (col + 7, row + 7)
            for row in range(top, bottom, 4)
            for col in range(570, image.width - 30, 4)
            if image.getpixel((col, row)) == color
        ),
        None,
    )


def copy_last_code(expected):
    def header():
        image = screen()
        starts = [
            y
            for y in range(120, 690)
            if image.getpixel((450, y)) == (32, 44, 60)
            and image.getpixel((450, y - 1)) != (32, 44, 60)
        ]
        return starts and starts[-1]

    y = wait("Chat code block", header)
    image = screen()
    # The header ends with its bubble, before the edge of the window.
    right = next(
        x for x in range(450, image.width) if image.getpixel((x, y)) != (32, 44, 60)
    )
    click(right - 24, y + 18)
    actual = clipboard()
    assert actual == expected, actual


def exercise(project, provider):
    wait_ready()
    # The square mark has a charcoal center in both the tab and Chat header.
    for area in [(56, 14, 96, 42), (10, 59, 49, 92)]:
        wait("OpenCode logo", lambda area=area: count((75, 75, 75), area) > 16)
    x("type", "Stream")
    x("key", "shift+Return")
    x("type", "a sample")
    x("key", "Return")
    copy_last_code("partial")
    assert not provider.cancelled.is_set()
    click(*wait("Stop", lambda: action((60, 40, 45), 65, 85)))
    wait("OpenCode cancelled the model request", provider.cancelled.is_set)
    wait("ready after cancellation", ready)

    for prompt, color in (("deny", (53, 44, 45)), ("approve", (250, 193, 138))):
        x("type", prompt)
        x("key", "Return")
        button = wait("permission prompt", lambda color=color: action(color, 490, 750))
        assert not (project / f"{prompt}.txt").exists()
        if os.getenv("GLADTERM_CAPTURE") and prompt == "approve":
            screen().save(ROOT / "native-ui/target/chat-acp-permission.png")
        click(*button)
        wait(f"ready after {prompt}", ready)
        assert not (project / "deny.txt").exists()
    assert (project / "approve.txt").read_text() == "authorized"
    assert provider.prompts == ["Stream\na sample", "deny", "approve"]
    copy_last_code("approved")
    log = next(project.parent.glob("gladterm-*/events-*/events.jsonl")).read_text()
    assert "a sample" not in log and "rawInput" not in log
    status = [
        row["data"]
        for row in map(json.loads, log.splitlines())
        if row["event"] == "status"
    ]
    assert status[0]["model"] == "fixture/sample" and status[0]["mode"] == "build"
    assert status[-1]["size"] == 128000 and status[-1]["used"] > 0, status[-1]
    assert status[-1]["total"] >= 12345, status[-1]
    if os.getenv("GLADTERM_CAPTURE"):
        screen().save(ROOT / "native-ui/target/chat-acp.png")


def inline(api, provider):
    def session():
        (row,) = api.call("list", agents=True)["sessions"]
        return row

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def back(attempt):
        wait(
            "original shell",
            lambda: (
                terminal_active()
                and visible(frame()).rstrip().endswith("inline-shell")
                and not session().get("agent")
            ),
        )
        send(f'test "$original" = "$$" && echo $((913*21 + {attempt}))')
        wait(
            "same Bash variables",
            lambda: f"\n{19173 + attempt}\n" in visible(frame()),
        )
        assert session()["pid"] == pid

    wait("default Bash", lambda: terminal_active() and "bracketed" in frame()["modes"])
    pid = session()["pid"]
    send("PS1=inline-shell; original=$$; echo $((7*9))")
    wait("shell variable set", lambda: "\n63\n" in visible(frame()))
    send(f'"{CLI[0]}" inline opencode --acp')
    wait_ready()
    assert session()["agent"] == "opencode"
    x("type", "Stream")
    click(850, 74)
    x("key", "ctrl+a", "ctrl+c")
    assert clipboard() == "Stream"
    x("key", "End", "shift+Return")
    send("a sample")
    copy_last_code("partial")
    click(*wait("Stop", lambda: action((60, 40, 45), 65, 85)))
    wait("OpenCode cancelled the model request", provider.cancelled.is_set)
    wait("ready after cancellation", ready)
    click(850, 74)  # Exit ACP
    back(1)
    send(f'"{CLI[0]}" inline opencode --acp')
    wait_ready()
    x("key", "F6")
    wait("diagnostics", lambda: not ready())
    x("key", "ctrl+c")
    back(2)


def reattach(project, provider):
    hooks = project.parent / ".config/gladterm/chat-hooks"
    hooks.mkdir(parents=True)
    (hooks / "review.lua").write_text("""
function handle(e)
    assert(e.harness == "opencode")
    if e.kind == "before_prompt_send" and e.text == "review" then
        return {text = "approve"}
    end
    if e.kind == "before_message_display" and e.complete then
        local a, b = string.find(e.text, "approved")
        if a then return {text = e.text:sub(1, a-1) .. "done" .. e.text:sub(b+1)} end
    end
    return {}
end
""")

    def permit():
        return action((250, 193, 138), 490, 750)

    with window(cli=[CLI[0], "run", "opencode", "--acp", "--cd", project]):
        wait_ready()
        x("type", "review")
        x("key", "Return")
        check_changed_draft("approve")
        assert not provider.prompts
        x("key", "End", "Return")
        wait("pending tool", permit)

    # Reopen the same managed process with a pending reverse request.
    with window(sid=1, cli=[CLI[0]]):
        wait("pending request restored", permit)
        x("key", "F6")
        wait("read-only diagnostics", lambda: not permit())
        x("key", "F6")
        button = wait("live permission after F6", permit)
        assert (
            provider.prompts == ["approve"] and not (project / "approve.txt").exists()
        )
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / "native-ui/target/chat-acp-permission.png")
        click(*button)
        wait("ready after tool", ready)
        assert (project / "approve.txt").read_text() == "authorized"
        copy_last_code("done")
        x("key", "F5")
        wait("Chat ready after reload", ready)
        assert not permit() and provider.prompts == ["approve"]
        copy_last_code("done")


def main():
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh tests/opencode_acp.py")
    if not shutil.which("opencode"):
        raise RuntimeError("Install OpenCode 2 and add opencode to PATH.")
    home = Path.home()
    project = home / "example"
    project.mkdir()
    control = home / f"gladterm-{os.getuid()}/control"
    os.environ.update(
        SHELL="/bin/bash",
        FIXTURE_KEY="loopback-only",
        OPENCODE_DISABLE_MODELS_FETCH="true",
        OPENCODE_DISABLE_AUTOUPDATE="true",
    )
    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as provider:
        provider.prompts = []
        provider.cancelled = threading.Event()
        configure(home, provider.server_port)
        threading.Thread(target=provider.serve_forever, daemon=True).start()
        with sp.Popen([CLI[0], "serve"], cwd=home) as daemon:
            try:
                wait_for_service(daemon, control)
                if "--inline" in sys.argv:
                    with (
                        closing(Connection(str(control))) as api,
                        window(cli=[CLI[0], "open", "--cd", project]),
                    ):
                        try:
                            inline(api, provider)
                        except Exception:
                            screen().save(
                                ROOT / "native-ui/target/inline-acp-failed.png"
                            )
                            raise
                    print("Returned from inline OpenCode via Exit ACP and Ctrl+C.")
                    return
                if "--reattach" in sys.argv:
                    reattach(project, provider)
                    print(
                        "Reopened pending approval and verified Chat hooks and replay."
                    )
                    return
                with window(cli=[CLI[0], "run", "opencode", "--acp", "--cd", project]):
                    try:
                        exercise(project, provider)
                    except Exception:
                        screen().save(ROOT / "native-ui/target/opencode-acp-failed.png")
                        raise
            finally:
                daemon.terminate()
                provider.shutdown()
    print("OpenCode ACP: streamed, cancelled, rejected, approved, copied final reply.")


if __name__ == "__main__":
    main()
