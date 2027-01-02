"""Private HOME, stock Codex and a local Responses SSE server. No user login."""

import json
import os
import subprocess as sp
import sys
import threading
import time
from contextlib import closing
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import classic
from conflict import conflict
from crash import window
from editor import check_changed_draft, check_draft, clipboard
from flow import (
    CLI,
    ROOT,
    chat_active,
    chat_in_rows,
    click,
    count,
    screen,
    terminal_active,
    wait,
    widen_sessions,
    x,
)
from launch_menu import hover_plus

from tests.processes import wait_for_service
from ui.wire import Connection

sys.path.append(str(ROOT / "research/codex-live"))
from inside import CONFIG

inputs = []
RESPONSE = None


class Responses(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if not self.path.startswith("/v1/responses"):
            return self.send_error(404)
        inputs.append(str(body["input"]))
        n = len(inputs)
        # GladTerm joins the thread during its first turn. No real model answers
        # before that, but a local reply can end the turn too early.
        time.sleep(0.5)
        self.send_response(200)
        self.send_header("Content-type", "text/event-stream")
        self.end_headers()

        def event(t, **data):
            self.wfile.write(
                (
                    "event: "
                    + t
                    + "\ndata: "
                    + json.dumps(dict(type=t, **data))
                    + "\n\n"
                ).encode()
            )
            self.wfile.flush()

        text = (
            RESPONSE
            or f"## A separate conversation\n\nThis reply belongs to **Codex**.\n\n- One input field\n- Reply {n}"
        )
        rid = f"resp_{n}"
        event(
            "response.created",
            response={"id": rid, "status": "in_progress", "output": []},
        )
        call = None
        script = getattr(self.server, "script", None)
        if script is not None and body.get("tools"):
            # The text can also come in parts.
            text, call = script(body["input"])
        elif "Request fixture write" in inputs[-1] and not getattr(
            self.server, "requested", False
        ):
            self.server.requested = True
            text = ""
            call = {
                "id": "call_fixture",
                "cmd": "touch approval-fixture.txt",
                "sandbox_permissions": "require_escalated",
                "justification": "Request fixture write?",
            }
        output = []
        if text:
            msg = {
                "id": f"msg_{n}",
                "type": "message",
                "role": "assistant",
                "status": "in_progress",
                "content": [],
            }
            event("response.output_item.added", output_index=0, item=msg)
            event(
                "response.content_part.added",
                item_id=msg["id"],
                output_index=0,
                content_index=0,
                part={"type": "output_text", "text": "", "annotations": []},
            )
            parts = [text] if isinstance(text, str) else text
            text = ""
            for part in parts:
                text += part
                event(
                    "response.output_text.delta",
                    item_id=msg["id"],
                    output_index=0,
                    content_index=0,
                    delta=part,
                )
            msg.update(
                status="completed",
                content=[{"type": "output_text", "text": text, "annotations": []}],
            )
            output.append(msg)
        if call:
            call_id = call.pop("id")
            tool = {
                "type": "function_call",
                "id": f"fc_{call_id}",
                "call_id": call_id,
                "name": call.pop("name", "exec_command"),
                **{key: call.pop(key) for key in ("namespace",) if key in call},
                "arguments": json.dumps(call),
                "status": "completed",
            }
            output.append(tool)
        for index, item in enumerate(output):
            event("response.output_item.done", output_index=index, item=item)
        event(
            "response.completed",
            response={
                "id": rid,
                "status": "completed",
                "output": output,
                "usage": {"input_tokens": 7, "output_tokens": 20, "total_tokens": 27},
            },
        )


def ready():
    return chat_active() and count(classic.ACCENT, (700, 580, 930, 840)) > 440


def copy_last(*, watching=False, bottom=629):
    """Copy the lowest reply. Returns None while the replies still move."""

    def buttons():
        img = screen()
        # Locate Copy and Quote. Only Copy is there when watching.
        columns = [(890, 914)] if watching else [(859, 883), (890, 914)]
        for y in range(bottom, 110, -1):
            if all(
                any(img.getpixel((x, y))[0] > 110 for x in range(*column))
                for column in columns
            ):
                return y

    y = buttons()
    time.sleep(0.15)
    if y is None or y != buttons():
        return None
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unchanged", check=True)
    click(902 if watching else 871, y - 5)
    wait("copied reply", lambda: clipboard() != "unchanged")
    return clipboard()


def exercise_hooks(log, raw):
    folder = Path.home() / ".config/gladterm/chat-hooks"
    folder.mkdir(parents=True)
    (folder / "10-privacy.lua").write_bytes(
        (ROOT / "plugins/chat-hooks/10-privacy.lua").read_bytes()
    )
    policy = folder / "20-test.lua"
    policy.write_text("""
function handle(e)
    assert(e.harness == "codex")
    if e.kind == "before_message_display" then
        return {text = e.initial and "Old reply" or "New reply"}
    end
    if e.text == "[email]" then return {text = "check [email]"} end
    return {}
end
""")

    def reload_chat():
        x("key", "F5")
        time.sleep(0.45)
        wait("reloaded", ready)

    reload_chat()
    wait("old reply copied", lambda: copy_last() == "Old reply")
    x("type", "PRIVATE: blocked")
    x("key", "Return")
    time.sleep(0.45)
    x("key", "ctrl+a", "ctrl+c")
    wait("blocked draft copied", lambda: clipboard() == "PRIVATE: blocked")
    x("type", "private@example.com")
    x("key", "Return")
    check_changed_draft("check [email]")
    assert log.read_text().count('"turn/completed"') == 2
    x("key", "End", "Return")
    wait("reviewed and sent", lambda: log.read_text().count('"turn/completed"') == 3)
    wait("new reply", ready)
    assert any("check [email]" in body for body in inputs)
    assert all(
        "PRIVATE: blocked" not in body and "private@example.com" not in body
        for body in inputs
    )
    wait("new reply copied", lambda: copy_last() == "New reply")
    assert "separate conversation" in raw(2)
    assert "New reply" not in log.read_text()
    policy.write_text(
        'function handle(e) if e.kind=="before_prompt_send" then while true do end end return {} end'
    )
    reload_chat()
    x("type", "do not send")
    x("key", "Return")
    time.sleep(0.6)
    x("key", "ctrl+a", "ctrl+c")
    wait("draft preserved after hook timeout", lambda: clipboard() == "do not send")
    assert log.read_text().count('"turn/completed"') == 3
    x("key", "BackSpace")
    policy.unlink()
    (folder / "10-privacy.lua").unlink()
    reload_chat()


def exercise(api):
    def raw(sid):
        f = api.call("poll", id=sid, after=0, wait=0)
        return "\n".join("".join(r[1] for r in row) for row in f["lines"])

    with window(
        cli=[
            CLI[0],
            "open",
            "--cd",
            project,
            "--",
            "bash",
            "--noprofile",
            "--norc",
            "-i",
        ]
    ) as wid:
        wait("painted", terminal_active)
        wait(
            "Shell",
            lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"],
        )
        x("type", "echo keep-shell")
        wait("original draft", lambda: "echo keep-shell" in raw(1))
        hover_plus()

        # The position depends on the other installed agents. Find Codex by color.
        def codex():
            image = screen()
            return next(
                (
                    i
                    for i in range(130, 370)
                    if image.getpixel((i, 71)) == (119, 153, 255)
                ),
                None,
            )

        click(wait("Codex in the launcher", codex) + 8, 72)
        wait("new tab", lambda: x("getwindowname", wid).endswith("Session 2"))
        wait("automatic Codex Chat", ready)
        wait("Codex status", lambda: "/example" in raw(2))

        def settled():
            # A stock CLI can animate its splash after displaying the prompt.
            seq = api.call("poll", id=2, after=0, wait=0)["seq"]
            return api.call("poll", id=2, after=seq, wait=350)["seq"] == seq and ready()

        wait("startup redraws finished", settled)
        if "--no-color" in sys.argv:
            frame = api.call("poll", id=2, after=0, wait=0)
            row = frame["cursor"][1]
            assert not frame["lines"][row - 1] and not frame["lines"][row + 1]
        log = next(control.parent.glob("events-*/events.jsonl"))
        x("type", "/")
        wait(
            "Terminal suggestions offered",
            lambda: count(classic.SELECTED, (200, 540, 780, 815)) > 8_000,
        )
        assert "› /" not in raw(2)
        x("type", "mo")
        x("key", "Tab")
        wait(
            "Codex suggests /model for the unsubmitted token",
            lambda: terminal_active() and "/model" in raw(2) and "› /mo" in raw(2),
        )
        assert not inputs
        x("key", "ctrl+u")
        wait("cleared command prefix", lambda: "› /mo" not in raw(2))
        x("key", "F6")
        wait("returned to the same Chat", settled)
        for n in [1, 2]:
            text = f"Describe {n} colors"
            x("type", text)
            x("key", "shift+Return")
            x("type", "in detail")
            x("key", "Return")
            try:
                wait(
                    "Codex completion",
                    lambda n=n: log.read_text().count('"turn/completed"') == n,
                )
            except TimeoutError:
                screen().save(ROOT / "native-ui/target/codex-error.png")
                print(raw(2)[-800:], log.read_text()[-600:])
                raise
            wait("ready again", ready)
            overview = api.call("overview")["sessions"][1]
            assert (overview["agent"], overview["state"]) == ("codex", "ready")
            assert overview["notice"][1] == "completed"
            assert text not in json.dumps(overview)
            assert text not in log.read_text()
            assert any(text in i and "in detail" in i for i in inputs)
            wait("TUI reply", lambda: "separate conversation" in raw(2))
        time.sleep(0.3)
        screen().save(ROOT / "native-ui/target/chat-codex.png")
        x("key", "ctrl+shift+o")
        widen_sessions()
        wait(
            "Codex ready in Sessions",
            lambda: count((147, 212, 255), (0, 280, 375, 342)) > 15,
        )
        x("key", "t", "Down", "Return")
        wait(
            "Codex ready under Agents",
            lambda: count((147, 212, 255), (0, 237, 375, 283)) > 15,
        )
        screen().save(ROOT / "native-ui/target/board-codex.png")
        click(364, 69)  # Close Sessions before exercising the full-width composer.
        wait("Chat restored", ready)
        if "--hooks" in sys.argv:
            exercise_hooks(log, raw)
        # Codex opens its list for the last word. It does not take the Enter, and
        # the message arrives as it was written.
        for text in ("Check the boat with $review", "First line\nthen ask @review"):
            done = log.read_text().count('"turn/completed"')
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input=text.encode(),
                check=True,
            )
            x("key", "ctrl+v", "Return")
            wait(
                f"turn of {text!r}",
                lambda done=done: log.read_text().count('"turn/completed"') > done,
            )
            assert repr(text) in inputs[-1], inputs[-1][-600:]
            wait("ready after a skill", ready)
        done = log.read_text().count('"turn/completed"')
        text = "Check the harbor with $review"
        sp.run([CLI[0], "agent", "message", text, "--session", "2"], check=True)
        wait(
            "turn from the command line",
            lambda: log.read_text().count('"turn/completed"') > done,
        )
        assert repr(text) in inputs[-1], inputs[-1][-600:]
        wait("ready after the command line", ready)
        # Codex journals a local shell command as its own turn.
        before = log.read_text().count('"turn/completed"')
        sp.run(
            ["xclip", "-selection", "clipboard", "-i"],
            input=b"!echo $((321*543))",
            check=True,
        )
        x("key", "ctrl+v", "Return")
        wait(
            "Codex shell command result",
            lambda: terminal_active() and "174303" in raw(2),
        )
        assert not any("321*543" in body for body in inputs)
        x("key", "F6")
        wait("Chat after running a shell command", ready)
        wait(
            "shell turn finished",
            lambda: log.read_text().count('"turn/completed"') == before + 1,
        )
        x("key", "F6")
        wait("original", lambda: not chat_active())
        conflict("codex", lambda: raw(2), ready)
        x("key", "F6")
        wait("back to Codex", lambda: not chat_active())
        # User-entered text identical to the empty placeholder, cursor at Home.
        sp.run(
            ["xclip", "-selection", "clipboard", "-i"],
            input=b"Ask Codex to do anything",
            check=True,
        )
        x("key", "ctrl+shift+v")
        time.sleep(0.4)
        x("key", "ctrl+a")
        time.sleep(0.3)
        x("key", "F6")
        wait("reopened Chat", chat_active)
        time.sleep(0.35)
        assert not ready()
        x("type", "draft only")
        x("key", "Return")
        time.sleep(0.3)
        check_draft("draft only")
        assert log.read_text().count('"turn/completed"') == before + 1
        x("key", "ctrl+Page_Up")
        wait("same Bash", lambda: x("getwindowname", wid).endswith("Session 1"))
        x("key", "Return")
        wait("still usable", lambda: "\nkeep-shell\n" in raw(1))


def environment(home, port, binary):
    chat_in_rows()
    project = home / "example"
    project.mkdir()
    (home / "bin").mkdir(exist_ok=True)
    (home / "bin/codex").symlink_to(Path(binary).absolute())
    (home / ".codex").mkdir()
    (home / "instructions").write_text("Answer briefly.")
    (home / ".codex/config.toml").write_text(
        CONFIG.replace('env_key = "GLADTERM_LOCAL_KEY"', "")
        .replace("8080", str(port))
        .replace("/instructions", str(home / "instructions"))
        .replace("/example", str(project))
    )
    env = os.environ | {
        "HOME": str(home),
        "XDG_RUNTIME_DIR": str(home),
        "SHELL": "/bin/bash",
        "PS1": "ready> ",
        "PATH": f"{home}/bin:/usr/bin:/bin",
    }
    return env, project


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    home = Path.home()
    control = home / f"gladterm-{os.getuid()}/control"
    server = ThreadingHTTPServer(("127.0.0.1", 0), Responses)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env, project = environment(home, server.server_port, sys.argv[1])
    skill = home / ".codex/skills/review/SKILL.md"
    skill.parent.mkdir(parents=True)
    skill.write_text("---\nname: review\ndescription: Look twice\n---\nLook twice.\n")
    if "--no-color" in sys.argv:
        env["NO_COLOR"] = "1"
    os.environ["PATH"] = f"{env['PATH']}:{os.environ['PATH']}"
    with sp.Popen([CLI[0], "serve"], env=env, cwd=home) as daemon:
        try:
            wait_for_service(daemon, control)
            with closing(Connection(str(control))) as api:
                exercise(api)
            print(
                "Codex Chat auto-opened, sent two multiline turns, protected a draft and returned to Bash."
            )
        finally:
            daemon.terminate()
