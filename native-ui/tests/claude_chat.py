"""Exercise the GPUI composer and stock Claude Code with a loopback SSE fixture."""

import json
import os
import subprocess as sp
import sys
import threading
import time
import uuid
from contextlib import closing
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import classic
from conflict import conflict
from crash import window
from editor import clipboard, set_clipboard
from flow import (
    CLI,
    ROOT,
    SOCKET,
    TERMINAL_X,
    chat_active,
    chat_in_rows,
    click,
    count,
    screen,
    wait,
    x,
)

from tests.processes import wait_for_service
from ui.wire import Connection

RESPONSE = """## A terminal with two views

**One session**, two ways to work. A terminal grid and a chat can read from the same process.

- [x] Switch to the original screen with `F6`.
- [ ] Use **Shift + Enter** to write a second line.

```rust
fn main() {
    println!("Hello from GladTerm");
}
```

| Component | State |
| :--- | ---: |
| **PTY** | Connected |
| Renderer | `GPUI` |

> 原始终端仍然掌管确认和授权。
"""


SUGGESTION = "给这个函数加上测试"
# Claude asks for a suggestion while its Stop hooks still run, and drops one that
# arrives before they end. No model answers that fast, so this server waits.
SUGGESTING = "[SUGGESTION MODE"
turn_ended = threading.Event()


class Provider(BaseHTTPRequestHandler):
    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if "/v1/messages" not in self.path:
            return self.send_error(404)
        inputs.append(str(data["messages"][-1]))
        if gate := getattr(self.server, "hold_reply", None):
            gate.wait(45)
        suggestions = getattr(self.server, "suggestions", False)
        if suggestions and SUGGESTING in inputs[-1]:
            turn_ended.wait(45)
        msg = {
            "type": "message",
            "id": f"msg_{uuid.uuid4().hex}",
            "role": "assistant",
            "model": data["model"],
            "content": [],
            "stop_reason": None,
            "stop_sequence": None,
            "usage": {"input_tokens": 38, "output_tokens": 0},
        }
        if suggestions:
            msg["usage"].update(input_tokens=4380, cache_read_input_tokens=20000)
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()

        def event(t, **args):
            self.wfile.write(
                (
                    "event: "
                    + t
                    + "\ndata: "
                    + json.dumps(dict(type=t, **args))
                    + "\n\n"
                ).encode()
            )
            self.wfile.flush()

        event("message_start", message=msg)
        read = "Read fixture file" in str(data["messages"])
        tool = "Read" if read else "Write"
        script = getattr(self.server, "script", None)
        if script is not None and data.get("tools"):
            # The text can also come in parts.
            text, call = script(data["messages"])
            blocks = [{"type": "text", "text": text}] if text else []
            blocks += [{"type": "tool_use", **call}] if call else []
        elif (
            (read or "Request fixture write" in str(data["messages"]))
            and any(t.get("name") == tool for t in data.get("tools", []))
            and not getattr(self.server, "requested", False)
        ):
            self.server.requested = True
            args = {"file_path": str(Path.home() / "demo" / "approval-fixture.txt")}
            if not read:
                args["content"] = "fixture"
            blocks = [
                {"type": "tool_use", "id": "toolu_fixture", "name": tool, "input": args}
            ]
        else:
            answer = SUGGESTION if suggestions else RESPONSE
            if read:
                answer = "Finished reading the fixture."
            blocks = [{"type": "text", "text": answer}]
        for index, block in enumerate(blocks):
            if block["type"] == "text":
                start = {"text": ""}
                text = block["text"]
                parts = [text] if isinstance(text, str) else text
                deltas = ({"type": "text_delta", "text": part} for part in parts)
            else:
                start = {"input": {}}
                text = json.dumps(block["input"])
                deltas = [{"type": "input_json_delta", "partial_json": text}]
            event("content_block_start", index=index, content_block=block | start)
            for delta in deltas:
                event("content_block_delta", index=index, delta=delta)
            event("content_block_stop", index=index)
        used = blocks[-1]["type"] == "tool_use"
        event(
            "message_delta",
            delta={
                "stop_reason": "tool_use" if used else "end_turn",
                "stop_sequence": None,
            },
            usage={"output_tokens": 30},
        )
        event("message_stop")

    def do_GET(self):
        self.send_error(404)


inputs = []


def shot(name):
    screen().save(ROOT / "native-ui/target" / ("chat-" + name + ".png"))


SEND_COLORS = (
    classic.ACCENT,
    classic.mix(classic.ACCENT, (255,) * 3, 12),
)  # normal and hover


def ready():
    return any(count(c, (700, 580, 930, 840)) > 440 for c in SEND_COLORS)


def edit_long_draft(poll):
    # Locate the strip above the input. The field and Chat can share a background.
    def top():
        img = screen()
        return next(
            y for y in range(480, 738) if img.getpixel((851, y)) == classic.COMPOSER
        )

    original = poll()
    initial = top()
    draft = "中文草稿\n" + "A long line of wrapped text. " * 22
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=draft.encode(), check=True)
    x("key", "ctrl+v")
    wait("composer grows on wrapped text", lambda: top() < initial - 65)
    assert top() >= initial - 140
    shot("long-draft")
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"cleared", check=True)
    x("key", "ctrl+a", "ctrl+c")
    wait("complete local draft", lambda: clipboard() == draft)
    x("key", "BackSpace")
    wait("composer shrinks again", lambda: top() == initial)
    frame = poll()
    assert (frame["cols"], frame["rows"]) == (original["cols"], original["rows"])
    assert "中文草稿" not in str(frame["lines"])


def measure_input(poll):
    """Same CLI and conversation, alternating x and BackSpace. No submission."""
    sys.path.insert(0, str(ROOT / "bench"))
    from desktop import controls, keyboard, memory
    from keystroke import Gdk

    root = Gdk.get_default_root_window()
    with controls() as (win, press, _, _):
        pid = int(x("getwindowpid", win))
        for view in ["chat", "original"]:
            if view == "chat":
                y = 690
                assert ready()
            else:
                row = max(
                    i
                    for i, line in enumerate(poll()["lines"])
                    if line and line[0][1] == "❯"
                )
                y = 64 + row * 18

            def grab(top=y):
                return Gdk.pixbuf_get_from_window(root, 20, top, 170, 19).get_pixels()

            keyboard("claude/" + view, press, grab)
            print(view, "GUI KiB", memory(pid), flush=True)
            x("key", "F6")
            wait(
                "switch view", lambda current=view: chat_active() != (current == "chat")
            )
            time.sleep(0.5)
        wait("empty prompt after benchmark", ready)


def menu(xpos, ypos, row):
    def opened():
        return screen().getpixel((xpos + 8, ypos + 8)) == classic.TOOLBAR

    x("mousemove", xpos, ypos, "click", 3)
    wait("context menu", opened)
    if row == "last":
        x("key", "End", "Return")
    else:
        click(xpos + 55, ypos + 21 + row * 32)
    wait("context menu closed", lambda: not opened())


def code_header():
    # The original CLI can show an extra status row below the editor.
    image = screen()
    return next(y for y in range(330, 475) if image.getpixel((706, y)) == (32, 44, 60))


def select_heading(heading_y):
    x(
        "mousemove",
        32,
        heading_y,
        "mousedown",
        1,
        "sleep",
        0.1,
        "mousemove",
        480,
        heading_y,
        "sleep",
        0.1,
        "mouseup",
        1,
    )


def markdown_source(top):
    click(840, top - 177)  # Source

    def preview_button():
        # Switching to source changes the height of the last reply.
        image = screen()
        return next(
            (y for y in range(101, 390) if image.getpixel((840, y)) == (24, 67, 98)),
            None,
        )

    y = wait("reply in source view", preview_button) + 13
    # The message header can be clipped at the top of Chat.
    image = screen()
    first = next(i for i in range(y, y + 50) if image.getpixel((52, i)) == (11, 16, 24))
    select_heading(first + 12)
    x("key", "ctrl+c")
    wait(
        "source selection keeps Markdown",
        lambda: clipboard() == RESPONSE.splitlines()[0],
    )
    click(840, first - 22)  # Visible center of the Preview button.
    wait(
        "syntax highlighting restored",
        lambda: screen().getpixel((706, top + 8)) == (32, 44, 60),
    )


def selection_actions(heading_y):
    # Copy uses the displayed heading without ##.
    select_heading(heading_y)
    heading = "A terminal with two views"
    menu(153, heading_y, 0)
    assert clipboard() == heading, repr(clipboard())
    menu(172, 706, 2)  # paste
    menu(172, 706, "last")  # select all
    set_clipboard("unchanged")
    menu(172, 706, 0)  # cut
    assert clipboard() == heading, repr(clipboard())
    menu(155, heading_y, 1)  # quote the same selection
    menu(172, 706, 3)
    menu(172, 706, 1)
    assert clipboard() == f"> {heading}\n", repr(clipboard())
    x("key", "BackSpace")


def environment(home, port, binary):
    chat_in_rows()
    project = home / "demo"
    project.mkdir()
    (home / "bin").mkdir(exist_ok=True)
    (home / "bin" / "claude").symlink_to(Path(binary).absolute())
    (home / ".claude.json").write_text(
        json.dumps(
            {
                "customApiKeyResponses": {"approved": ["local-test-only"]},
                "hasCompletedOnboarding": True,
                "theme": "dark",
                "projects": {str(project): {"hasTrustDialogAccepted": True}},
            }
        )
    )
    env = {
        "HOME": str(home),
        "PATH": str(home / "bin") + ":/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "ANTHROPIC_API_KEY": "local-test-only",
        "ANTHROPIC_BASE_URL": "http://127.0.0.1:" + str(port),
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
        "DISABLE_AUTOUPDATER": "1",
        "TERM": "xterm-256color",
    }
    return env, project


def still(poll):
    seq = poll()["seq"]
    time.sleep(1)
    return poll()["seq"] == seq


def check_suggestions(poll):
    def prompt():
        rows = [r for r in poll()["lines"] if r and r[0][1] == "❯"]
        return "".join(run[1] for run in rows[-1][2:]).rstrip() if rows else ""

    wait("empty prompt with startup example", ready, timeout=30)
    for turn in ["Test message", "List missing tests for this code."]:
        x("type", turn)
        x("key", "Return")
        wait("prompt received", lambda turn=turn: any(turn in i for i in inputs))
        wait("ready after turn", ready, timeout=20)
        time.sleep(0.6)
    log = next(Path.home().glob("events-*/events.jsonl"))
    wait("second Stop event", lambda: log.read_text().count('"Stop"') == 2)
    wait("suggestion requested", lambda: any(SUGGESTING in i for i in inputs))
    # The spinner moves until the hooks are done.
    wait("end of the turn", lambda: still(poll))
    turn_ended.set()
    wait("native Claude suggestion", lambda: prompt() == SUGGESTION)
    wait("suggestion leaves Send available", ready)
    for key in ["Tab", "Right"]:
        x("key", key, "ctrl+a", "ctrl+c")
        wait("editable Chinese suggestion", lambda: clipboard() == SUGGESTION)
        x("key", "BackSpace")
        time.sleep(0.2)
        sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"clear", check=True)
    assert log.read_text().count('"submitted"') == 2
    x("type", "My own message")
    x("key", "Return")
    wait("independent message", lambda: any("My own message" in i for i in inputs))
    assert not any(SUGGESTION + "My own message" in i for i in inputs)
    print("Native suggestion accepted locally or replaced by an explicit message.")


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run using native-ui/tests/run.sh")
    server = ThreadingHTTPServer(("127.0.0.1", 0), Provider)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    home = Path.home()
    env, project = environment(home, server.server_port, os.environ["GLADTERM_CLAUDE"])

    if "--suggestions" in sys.argv:
        env["CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION"] = "true"
        server.suggestions = True

    with sp.Popen([*CLI, "serve"], env=env, cwd=home) as proc:
        try:
            wait_for_service(proc, SOCKET)
            sid = int(
                sp.check_output([*CLI, "claude", "--cd", project, "--detach"], env=env)
            )
            with closing(Connection(SOCKET)) as api, window(sid):

                def poll():
                    return api.call("poll", id=sid, after=0, wait=0)

                try:
                    if getattr(server, "suggestions", False):
                        check_suggestions(poll)
                        sys.exit(0)
                    wait("enabled Send button", ready)
                    time.sleep(0.25)
                    shot("initial")
                    x("type", "/")
                    wait(
                        "local slash menu",
                        lambda: count((24, 67, 98), (26, 420, 925, 838)) > 2500,
                    )
                    x("key", "Down", "Return", "ctrl+a", "ctrl+c")
                    wait(
                        "Enter accepts a local command", lambda: clipboard() == "/help"
                    )
                    x("type", "/mo")
                    wait(
                        "filtered command",
                        lambda: count((24, 67, 98), (26, 420, 925, 838)) > 2500,
                    )
                    shot("claude-commands")
                    x("key", "Tab", "ctrl+a", "ctrl+c")
                    wait(
                        "Tab completes the model command",
                        lambda: clipboard() == "/model",
                    )
                    assert (
                        chat_active()
                        and not inputs
                        and "/mo" not in str(poll()["lines"])
                    )

                    # Chat never sends into a screen that is just being redrawn.
                    wait("Claude Code at rest", lambda: still(poll))
                    x("key", "End", "Return")
                    wait(
                        "original model picker, no model prompt",
                        lambda: (
                            not chat_active() and "Select model" in str(poll()["lines"])
                        ),
                    )
                    assert not inputs
                    shot("claude-model")
                    x("key", "Escape")
                    wait(
                        "model picker dismissed",
                        lambda: "Select model" not in str(poll()["lines"]),
                    )
                    x("key", "F6")
                    wait("composer after canceling the model picker", ready)
                    edit_long_draft(poll)
                    x("type", "Show me a Rust example.")
                    x("key", "shift+Return")
                    x("type", "Include a short explanation.")
                    x("key", "Return")
                    log = next(home.glob("events-*/events.jsonl"))
                    wait("submitted to CLI", lambda: '"submitted"' in log.read_text())
                    wait("Stop event", lambda: '"Stop"' in log.read_text())
                    overview = api.call("overview")["sessions"][0]
                    assert (overview["agent"], overview["state"]) == (
                        "claude",
                        "ready",
                    )
                    assert overview["notice"][1] == "completed"
                    assert "Rust example" not in json.dumps(overview)
                    wait("send after answer", ready)
                    time.sleep(0.4)
                    shot("answer")
                    assert '"prompt"' not in log.read_text()
                    assert "Show me a Rust example." not in log.read_text()
                    assert any(
                        "Show me a Rust example." in i
                        and "Include a short explanation." in i
                        for i in inputs
                    )
                    assert log.read_text().count('"submitted"') == 1
                    top = code_header()
                    click(891, top + 14)
                    code = RESPONSE.split("```rust\n")[1].split("\n```")[0]
                    wait("copied code", lambda: clipboard() == code)
                    markdown_source(top)
                    selection_actions(top - 126)
                    click(TERMINAL_X, 25)
                    wait("original terminal", lambda: not chat_active())
                    conflict(
                        "claude",
                        lambda: "\n".join(
                            "".join(c[1] for c in row) for row in poll()["lines"]
                        ),
                        ready,
                    )
                    assert log.read_text().count('"submitted"') == 1
                    x("type", "How about a table?")
                    image = screen()
                    send_y = next(
                        y
                        for y in range(700, 810)
                        if image.getpixel((845, y)) in SEND_COLORS
                    )
                    click(861, send_y + 15)
                    wait("send button", lambda: log.read_text().count('"Stop"') == 2)
                    wait("ready after two turns", ready)
                    time.sleep(0.5)
                    shot("two-turns")
                    top = code_header()
                    # Copy the header and first row without a blank TSV record
                    # for the Markdown delimiter between them.
                    x(
                        "mousemove",
                        37,
                        top + 132,
                        "mousedown",
                        1,
                        "sleep",
                        0.1,
                        "mousemove",
                        902,
                        top + 164,
                        "sleep",
                        0.1,
                        "mouseup",
                        1,
                    )
                    x("key", "ctrl+c")
                    wait(
                        "table header and first row",
                        lambda: clipboard() == "Component\tState\nPTY\tConnected",
                    )
                    click(871, top - 177)
                    wait(
                        "whole message keeps Markdown",
                        lambda: "| **PTY** | Connected |" in clipboard(),
                    )
                    click(144, 702)
                    if "--measure" in sys.argv:
                        measure_input(poll)
                    # Only the transcript should move. Keep the editor controls
                    # and the original CLI status line fixed under it.
                    before = screen()
                    x("mousemove", 480, 356, "click", "--repeat", 6, "4")
                    # Compare the title, prose and code. Message actions can
                    # still be hovered, and the table selection remains visible.
                    body = (75, top - 144, 795, top + 103)
                    # Claude hides a hint at the right of its status line by itself.
                    footer = (75, 755, 340, 835)
                    wait(
                        "scroll to earlier messages",
                        lambda: (
                            screen().crop(body).tobytes() != before.crop(body).tobytes()
                        ),
                    )
                    assert (
                        screen().crop(footer).tobytes() == before.crop(footer).tobytes()
                    )
                    shot("history")

                    def latest():
                        img = screen()
                        return next(
                            (
                                (i + 10, y)
                                for y in range(74, 160, 12)
                                for i in range(380, 830)
                                if img.getpixel((i, y)) == (32, 56, 80)
                            ),
                            None,
                        )

                    click(*wait("Latest above transcript", latest))
                    wait(
                        "restored latest reply without moving the editor",
                        lambda: (
                            screen().crop(body).tobytes() == before.crop(body).tobytes()
                        ),
                    )
                    assert not latest()
                    # Test a hook arriving while a third draft is in progress.
                    x("type", "unfinished")
                    first = json.loads(log.read_text().splitlines()[0])
                    with log.open("a") as out:
                        print(
                            json.dumps(
                                {
                                    "session_id": first["session_id"],
                                    "event": "tool",
                                    "phase": "PermissionRequest",
                                    "name": "Read",
                                }
                            ),
                            file=out,
                        )
                    wait(
                        "permission locks Send in Chat",
                        lambda: chat_active() and not ready(),
                    )
                    x("key", "Return")
                    time.sleep(0.2)
                    assert log.read_text().count('"submitted"') == 2
                    print("two turns, terminal guard, permission handoff OK")
                except Exception:
                    shot("failure")
                    print(poll()["cursor"], poll()["modes"])
                    print(
                        "".join(
                            c[1] for l in poll()["lines"] for c in l if c[1].strip()
                        )[-740:]
                    )
                    for f in home.glob("events-*/events.jsonl"):
                        print(f.read_text()[-470:])
                    raise
        finally:
            proc.terminate()
            server.shutdown()
