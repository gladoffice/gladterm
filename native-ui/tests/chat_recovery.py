"""Replay approvals and lose a send in flight with a local stand-in for Claude."""

import json
import os
import re
import shutil
import signal
import subprocess as sp
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

import classic
from automation import APP, BASH
from cli import DENIED
from codex_chat import ready
from crash import serve, window
from editor import check_draft, check_kept_draft, clipboard, keys, set_clipboard
from flow import (
    CHAT_X,
    ROOT,
    Connection,
    chat_active,
    child_window,
    click,
    drag,
    drag_to_new_window,
    screen,
    terminal_active,
    terminal_selected,
    visible_windows,
    wait,
    x,
)
from long_chat import PTY, chat_window
from workspace import title

from tests.processes import wait_for_service

DRAFT = "keep this message"
# Claude replaces its prompt with a dialog while it waits for an approval.
FIXTURE = (
    PTY.replace("{line}", "{line[:-13]} processing ─", 1)
    .replace("❯", "{mark}")
    .replace(
        "    os.write",
        '    mark = "?" if os.path.exists("asking") else "❯"\n    os.write',
        1,
    )
)


def footer():
    # The notice only. The cell count and connection state are on the right.
    return screen().crop((0, 838, 700, 866)).tobytes()


def prompt_y(column=3):
    # The PTY fixture draws the cursor at row 2, column 3. It remains at
    # those coordinates as we resize its cropped view inside Chat.
    image = screen()
    return next(
        (
            y
            for y in range(125, 800)
            if image.getpixel((20 + (column - 1) * 8, y)) == classic.CURSOR
        ),
        None,
    )


def draft_empty():
    # Copying nothing keeps the clipboard.
    set_clipboard("nothing copied")
    keys("ctrl+a", "ctrl+c")
    x("sleep", 1)
    return clipboard() == "nothing copied"


def exercise(daemon, api):
    home = Path.home()
    # The Linux foreground check uses the executable name, not argv[0].
    program = shutil.copy("/usr/bin/python3", home / "claude")
    api.call(
        "spawn",
        argv=[
            str(program),
            "-I",
            "-c",
            FIXTURE,
        ],
        cwd=str(home),
        cols=100,
        rows=40,
        events="claude",
    )
    received = home / "received"
    wait("prompt", received.exists)
    log = next(home.glob("events-*/events.jsonl"))

    def hook(event, **fields):
        sp.run(
            [ROOT / "target/release/gladterm-claude", "--hook", log],
            input=json.dumps(
                {"session_id": "test", "hook_event_name": event, **fields}
            ).encode(),
            check=True,
            timeout=5,
        )

    def dialog(shown):
        asking = home / "asking"
        asking.touch() if shown else asking.unlink(missing_ok=True)
        os.kill(api.call("list")["sessions"][0]["pid"], signal.SIGWINCH)

    def ask(shown=True):
        hook("UserPromptSubmit")
        hook("PermissionRequest", tool_name="Bash")
        dialog(shown)

    def finish():
        dialog(False)
        hook("PostToolUse", tool_name="Bash")
        hook("Stop")

    def controlled():
        (row,) = api.call("list")["sessions"]
        return row["controlled"]

    def blocked():
        # Chat is open and keeps the draft, but Return must not submit it.
        check_draft(DRAFT)
        x("key", "End", "Return")
        sleep(0.4)
        assert chat_active() and not ready()
        check_kept_draft(DRAFT)
        assert received.read_bytes() == b""

    hook("SessionStart")
    # The log ends in an old request, but the program is back at its prompt.
    ask(shown=False)
    with chat_window() as parent:
        title(parent, "Session 1")
        wait("Chat with an earlier request", chat_active)
        sleep(1)
        assert chat_active(), "Replaying a request left Chat"
        x("type", DRAFT)
        wait("an answered request does not block the prompt", ready)
        check_kept_draft(DRAFT)
        assert received.read_bytes() == b""
        finish()
        wait("request settled", ready)

        # A detached Chat must keep its draft and process approvals in the new
        # window. The original window has no tab left and closes by itself.
        pid = x("getwindowpid", parent)
        drag_to_new_window(105, 26)
        wid = child_window(parent, "Session 1", pid)
        wait("only the moved Chat remains", lambda: visible_windows(wid) == [wid])
        x("windowfocus", "--sync", wid)
        wait("Chat ready in the new window", ready)
        check_kept_draft(DRAFT)
        assert controlled() and received.read_bytes() == b""

        # A fresh request reveals a live but noninteractive preview. Enter
        # cannot accept it until the original prompt has been focused.
        ask()
        y = wait("original prompt visible above the Chat draft", prompt_y)
        blocked()
        click(90, y)
        wait("focus the original prompt", lambda: (prompt_y() or 0) > y + 50)
        assert chat_active() and received.read_bytes() == b""

        # A second request suspends that input and restores the local draft.
        hook("PermissionRequest", tool_name="Bash")
        wait(
            "second approval requires a new click", lambda: (prompt_y() or 900) < y + 30
        )
        # A key for the first request cannot join the draft.
        x("type", "1")
        x("key", "Return")
        sleep(0.4)
        click(400, 750)
        blocked()
        hook("PostToolUse", tool_name="Bash")
        blocked()
        # A parallel Bash call can finish without ever asking for permission.
        hook("PostToolUse", tool_name="Bash")
        wait(
            "Sessions keeps the unresolved approval",
            lambda: api.call("overview")["sessions"][0]["state"] == "approval",
        )
        blocked()
        # The empty prompt is back, so the last request was answered. Claude
        # reports the batch only after every tool in it has finished.
        dialog(False)
        wait("follow-ups while the approved tools run", ready)
        assert api.call("overview")["sessions"][0]["state"] == "approval"
        hook("PostToolBatch")
        wait(
            "batch settled, model still working",
            lambda: api.call("overview")["sessions"][0]["state"] == "working",
        )
        wait("Claude accepts follow-ups after the last approval", ready)
        check_kept_draft(DRAFT)
        assert received.read_bytes() == b""
        # Lose a middle display batch. A delayed tool result after Stop must
        # neither start a new turn nor consume the draft.
        hook("MessageDisplay", message_id="gap", index=0, delta="start", final=False)
        hook("MessageDisplay", message_id="gap", index=2, delta="end", final=True)
        finish()
        wait("ready after the live request", ready)
        hook("PostToolUse", tool_name="Read")
        hook("MessageDisplay", message_id="gap", index=1, delta=" middle ", final=False)
        sleep(0.4)
        wait("ready after late tool and display hooks", ready)
        check_kept_draft(DRAFT)
        # Once the original prompt has the answer, the composer returns.
        ask()
        y = wait("original prompt of the next request", prompt_y)
        click(90, y)
        wait("focus it for the answer", lambda: (prompt_y() or 0) > y + 50)
        finish()
        wait("composer after the answer", ready)
        # Late keys for the original prompt neither send nor change the draft.
        x("key", "Return")
        x("type", "1")
        x("key", "Return")
        sleep(0.4)
        assert received.read_bytes() == b""
        # The shortcut in the status bar gives the keys to the open composer.
        x("key", "ctrl+shift+e")
        check_kept_draft(DRAFT)
        assert received.read_bytes() == b""
        # The same program opens another conversation and comes back. Chat
        # follows, keeps the draft and never sends it. A late hook of the
        # conversation before changes nothing.
        for session in ("other", "test"):
            hook("SessionStart", source="resume", session_id=session)
            hook("Stop", session_id="test" if session == "other" else "other")
            sleep(0.6)
            wait(f"ready in the conversation {session}", ready)
            check_kept_draft(DRAFT)
            assert received.read_bytes() == b""

        def reconnect(send=False):
            daemon.send_signal(signal.SIGSTOP)
            try:
                os.waitid(os.P_PID, daemon.pid, os.WSTOPPED)
                if send:
                    x("key", "End", "Return")
                wait("offline", lambda: not chat_active())
            finally:
                daemon.send_signal(signal.SIGCONT)
            wait("controller released", lambda: not controlled())
            x("key", "F5")
            wait("controller restored", controlled)
            title(wid, "Session 1")
            sleep(0.3)
            assert not chat_active()
            notice = footer()
            x("key", "F6")
            wait("Chat after reconnecting", ready)
            check_kept_draft(DRAFT)
            return notice

        quiet = reconnect()
        assert received.read_bytes() == b""
        x("key", "F6")
        wait("terminal without a message", lambda: not chat_active())
        plain = footer()
        x("key", "F6")
        wait("Chat with the draft", ready)
        check_kept_draft(DRAFT)
        # The terminal has a message as soon as it is written. F6 before the hook
        # reports it keeps the text, says so and sends nothing again.
        x("key", "End", "Return")
        once = f"\x1b[200~{DRAFT}\x1b[201~\r".encode()
        wait("message in the terminal", lambda: received.read_bytes() == once)
        x("key", "F6")
        wait("original terminal", lambda: not chat_active())
        unknown = footer()
        assert unknown not in (quiet, plain), "Nothing says that the message is unconfirmed"
        hook("UserPromptSubmit")
        hook("Stop")
        x("key", "F6")
        wait("Chat after the message", ready)
        check_kept_draft(DRAFT)
        assert received.read_bytes() == once

        unknown = reconnect(send=True)
        assert unknown != quiet, "A lost send looked like an ordinary reconnect"
        # The service may have read the message before it noticed the disconnect.
        # It is never sent again.
        assert received.read_bytes() in (once, once + once)
        before = received.read_bytes()
        assert reconnect() == quiet, "The warning outlived its message"
        assert received.read_bytes() == before

        # Manually use and resize the real prompt, then get the draft back.
        original = api.call("foreground", id=1)["target"]
        ask()
        y = wait("request above the draft", prompt_y)
        click(90, y)
        top = wait(
            "original prompt inside Chat",
            lambda: (at := prompt_y() or 0) > y + 50 and at,
        )
        drag(240, top - 35, 240, top - 145)
        wait("prompt grew upward", lambda: (prompt_y() or 900) < top - 70)
        x("type", "z")
        edited_y = wait(
            "original prompt displays the typed letter before pasting",
            lambda: received.read_bytes() == before + b"z" and prompt_y(column=4),
        )
        text = "中文, test ➜"
        sp.run(
            ["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True
        )
        x("key", "ctrl+shift+v")
        pasted = f"\x1b[200~{text}\x1b[201~".encode()
        wait(
            "paste reaches the same prompt without Enter",
            lambda: received.read_bytes() == before + b"z" + pasted,
        )
        assert chat_active() and api.call("foreground", id=1)["target"] == original
        click(815, 76)
        wait(
            "composer returns below the original draft",
            lambda: (prompt_y(column=4) or 900) < edited_y - 50,
        )
        assert chat_active() and not ready()
        check_draft(DRAFT)
        finish()
        wait("ready before the tab changes", ready)
        x("key", "ctrl+shift+t")
        wait("second tab", lambda: not chat_active())
        x("key", "ctrl+Page_Up")
        wait("ready beside a second tab", ready)

        def leave(report):
            """Send, hide the tab and return after the time for a report."""
            before = received.read_bytes()
            x("key", "End", "Return")
            wait(
                "message in the terminal",
                lambda: received.read_bytes() == before + once,
            )
            x("key", "ctrl+Page_Down")
            wait("tab hidden", lambda: not chat_active())
            sleep(0.5)
            if report:
                hook("UserPromptSubmit")
                hook("Stop")
            sleep(16)
            x("key", "ctrl+Page_Up")
            wait("tab shown again", ready)
            assert received.read_bytes() == before + once

        # Nothing reports the message, so F6 must not take its draft either.
        leave(report=False)
        x("key", "F6")
        wait("original terminal", lambda: not chat_active())
        x("key", "F6")
        wait("Chat again", ready)
        check_kept_draft(DRAFT)
        # A late report confirms the message. It is no draft any more.
        leave(report=True)
        assert draft_empty()


@contextmanager
def ordinary_service():
    """Only windows of the default service look for agents started in a shell."""
    control = Path.home() / f"gladterm-{os.getuid()}/control"
    with sp.Popen([APP, "serve"], cwd=Path.home()) as daemon:
        try:
            wait_for_service(daemon, control)
            with closing(Connection(str(control))) as api:
                yield api
        finally:
            daemon.terminate()


def background_command(api):
    """Send while a background command outlives the turn of a plain Claude."""
    home = Path.home()
    work = home / "plain"
    work.mkdir()
    program = home / "claude"
    if not program.exists():
        shutil.copy("/usr/bin/python3", program)
    script = work / "agent.py"
    script.write_text(FIXTURE)
    claude = home / ".claude"
    project = claude / "projects" / re.sub("[^A-Za-z0-9]", "-", str(work))
    project.mkdir(parents=True)
    (claude / "sessions").mkdir(exist_ok=True)
    turn = [
        {"type": "user", "message": {"content": "Start the build"}},
        {
            "type": "assistant",
            "message": {"content": [{"type": "text", "text": "It runs."}]},
        },
    ]
    (project / "f00.jsonl").write_text("".join(json.dumps(r) + "\n" for r in turn))

    def foreground():
        target = api.call("foreground", id=1).get("target")
        return target and target["program"] == "claude" and target["group"]

    def report(status, **more):
        new = home / "status"
        row = {
            "pid": pid,
            "procStart": start,
            "sessionId": "f00",
            "cwd": str(work),
            "status": status,
        }
        new.write_text(json.dumps(row | more))
        new.replace(claude / "sessions" / f"{pid}.json")

    def dialog(shown):
        asking = work / "asking"
        asking.touch() if shown else asking.unlink(missing_ok=True)
        os.kill(pid, signal.SIGWINCH)

    def record(name="f00", **row):
        with (project / f"{name}.jsonl").open("a") as log:
            log.write(json.dumps(row) + "\n")

    with window(cli=[APP, "open", "--cd", work, "--", *BASH]):
        wait("shell", terminal_active)
        x("type", f"{program} -I {script}")
        x("key", "Return")
        pid = wait("plain Claude", foreground)
        received = work / "received"
        wait("plain prompt", received.exists)
        # Hooks also check a message while no Chat is open.
        hooks = home / ".config/gladterm/chat-hooks"
        hooks.mkdir(parents=True, exist_ok=True)
        hook = hooks / "no.lua"
        hook.write_text("function handle(e) return {block = 'Not this one.'} end")
        command = [APP, "agent", "message", "Hello", "--session", "1"]
        done = sp.run(command, check=False, capture_output=True, text=True, timeout=60)
        assert done.returncode == DENIED, done
        assert "Not this one." in done.stderr, done
        assert received.read_bytes() == b""
        hook.rename(home / "no.lua")
        # The prompt is free, even without a file that names the conversation.
        done = sp.run(command, check=False, capture_output=True, text=True, timeout=60)
        assert done.returncode == 0, done
        first = b"\x1b[200~Hello\x1b[201~\r"
        assert received.read_bytes() == first
        stat = Path(f"/proc/{pid}/stat").read_text()
        start = stat.rpartition(")")[2].split()[19]
        report("busy")
        wait("Chat offered for it", lambda: terminal_selected())
        click(CHAT_X, 26)
        wait("Chat of the plain Claude", chat_active)
        x("type", DRAFT)
        wait("ready during the turn", ready)
        # A dialog of Claude keeps the message back.
        dialog(True)
        report("waiting")
        wait("not ready during a dialog", lambda: chat_active() and not ready())
        dialog(False)
        report("a later status")
        wait("ready with an unknown status", ready)
        # Chat has to read the report before the prompt is back. Until then any
        # screen could be from before the dialog.
        report("waiting")
        wait("not ready during another dialog", lambda: chat_active() and not ready())
        dialog(True)
        x("sleep", 0.5)
        # The empty prompt is back before the status changes, or without that.
        dialog(False)
        wait("ready with an old status", ready)
        # Claude Code reports "shell" instead of "idle" while a command runs.
        report("shell")
        wait("ready with a background command", ready)
        # Claude Code writes its file in place. The end of a longer one can stay,
        # and a look can find it empty. Chat waits and keeps the draft.
        session = claude / "sessions" / f"{pid}.json"
        whole = session.read_text()
        session.write_text("")
        wait("not ready without its status", lambda: not ready())
        assert chat_active()
        session.write_text(whole + '"}')
        wait("ready with the rest of an old status", ready)
        assert received.read_bytes() == first
        x("key", "End", "shift+Return")
        x("type", "and this line")
        x("key", "Return")
        text = f"{DRAFT}\nand this line"
        sent = first + f"\x1b[200~{text}\x1b[201~\r".encode()
        wait("message sent", lambda: received.read_bytes() == sent)
        # Another window would show it as a draft until Claude records it.
        command = [APP, "pane", "move", "--new-window", "--focus"]
        done = sp.run(command, check=False, capture_output=True, text=True, timeout=60)
        assert done.returncode, done
        assert "has received the message" in done.stderr, done
        # Claude Code records a paste between tags.
        tag = 'pasted_content id="0a1b"'
        text = f"<{tag}>\n{text}\n</{tag}>"
        record(type="queue-operation", operation="enqueue", content=text)
        wait("sent message gone from the draft", draft_empty)
        x("type", "next")
        check_draft("next")
        # Text that is typed after a click in the messages goes to the draft.
        wait("ready again", ready)
        x("key", "End")
        click(500, 500)
        x("key", "Return")
        x("type", " one")
        check_draft("next one")
        x("key", "End", "BackSpace")
        assert received.read_bytes() == sent
        # /clear and /resume open another conversation. Chat follows, keeps the
        # draft and sends it there.
        said = {"type": "user", "message": {"content": "Another one"}}
        record("f01", **said)
        report("idle", sessionId="f01")
        sleep(1)
        wait("ready in the other conversation", ready)
        check_draft("next on")
        x("key", "End", "Return")
        sent += b"\x1b[200~next on\x1b[201~\r"
        wait("message to the other conversation", lambda: received.read_bytes() == sent)
        record("f01", type="user", message={"content": "next on"})
        wait("ready after it", ready)
        # Keys for a dialog of one conversation never answer one of another.
        dialog(True)
        report("waiting", sessionId="f01")
        wait("original prompt of the dialog", prompt_y)
        # Its panel reaches the final height a moment later.
        sleep(1)
        y = prompt_y()
        click(90, y)
        wait("focus the original prompt", lambda: (prompt_y() or 0) > y + 50)
        report("waiting")
        wait("another dialog needs a click", lambda: (prompt_y() or 900) < y + 30)
        x("type", "1")
        sleep(0.4)
        assert received.read_bytes() == sent
        dialog(False)
        report("idle")
        wait("ready after the dialog", ready)
        # A hook can refuse a message without any record of it. The draft stays
        # and only the user sends it again.
        click(400, 750)
        x("key", "ctrl+a", "BackSpace")
        x("type", "refused")
        x("key", "Return")
        sent += b"\x1b[200~refused\x1b[201~\r"
        wait("message without a record", lambda: received.read_bytes() == sent)
        sleep(1)
        assert not ready()
        sleep(15)
        wait("ready without a report", ready)
        check_draft("refused")
        x("key", "BackSpace")
        assert received.read_bytes() == sent
        # After /resume the program can show a background session.
        report("idle", parkedJobId="0a1b2c3d")
        wait("Chat of another conversation closed", lambda: not chat_active())
        assert received.read_bytes() == sent
        command = [APP, "agent", "message", "Hello", "--session", "1"]
        done = sp.run(command, check=False, capture_output=True, text=True, timeout=60)
        assert done.returncode == DENIED, done
        assert "Conversation changed" in done.stderr, done
        assert received.read_bytes() == sent


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (daemon, api):
        exercise(daemon, api)
    with ordinary_service() as api:
        background_command(api)
    print(
        "Replayed and live approvals, one send lost with its connection and one "
        "beside a background command."
    )
