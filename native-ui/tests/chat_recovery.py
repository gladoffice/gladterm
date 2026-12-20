"""Replay approvals and lose a send in flight with a local stand-in for Claude."""

import json
import os
import shutil
import signal
import subprocess as sp
from pathlib import Path
from time import sleep

from codex_chat import ready
from crash import serve
from editor import check_draft
from flow import ROOT, chat_active, child_window, drag, screen, visible_windows, wait, x
from long_chat import PTY, chat_window
from sessions import close_window
from workspace import title

DRAFT = "keep this message"


def footer():
    # The notice only. The cell count and connection state are on the right.
    return screen().crop((0, 838, 700, 866)).tobytes()


def exercise(daemon, api):
    home = Path.home()
    # The Linux foreground check uses the executable name, not argv[0].
    program = shutil.copy("/usr/bin/python3", home / "claude")
    api.call(
        "spawn",
        argv=[str(program), "-I", "-c", PTY],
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
                dict(session_id="test", hook_event_name=event, **fields)
            ).encode(),
            check=True,
            timeout=5,
        )

    def ask():
        hook("UserPromptSubmit")
        hook("PermissionRequest", tool_name="Bash")

    def finish():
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
        check_draft(DRAFT)
        assert received.read_bytes() == b""

    hook("SessionStart")
    ask()
    with chat_window() as parent:
        title(parent, "Session 1")
        wait("Chat with an earlier request", chat_active)
        sleep(1)
        assert chat_active(), "Replaying a request left Chat"
        x("type", DRAFT)
        blocked()
        finish()
        wait("request settled", ready)

        # A detached Chat must keep its draft and process approvals in the new
        # window even after the original window and its listeners are gone.
        drag(105, 26, 254, 26)
        wid = child_window(parent, "Session 1")
        close_window(parent)
        wait("only the moved Chat remains", lambda: visible_windows(wid) == [wid])
        x("windowfocus", wid)
        wait("Chat ready in the new window", ready)
        check_draft(DRAFT)
        assert controlled() and received.read_bytes() == b""

        # The same request now arrives live. Only this one leaves Chat.
        ask()
        wait("paused for the live request", lambda: not chat_active())
        x("type", "y")
        x("key", "Return")
        sleep(0.3)
        assert received.read_bytes() == b""
        x("key", "F6")
        wait("Chat reopened", chat_active)
        sleep(1)
        blocked()

        # Another request leaves Chat even while the first one is still open.
        hook("PermissionRequest", tool_name="Bash")
        wait("paused for the second request", lambda: not chat_active())
        x("key", "F6")
        wait("Chat reopened again", chat_active)
        sleep(1)
        hook("PostToolUse", tool_name="Bash")
        blocked()
        # A parallel Bash call can finish without ever asking for permission.
        hook("PostToolUse", tool_name="Bash")
        wait(
            "Sessions keeps the unresolved approval",
            lambda: api.call("overview")["sessions"][0]["state"] == "approval",
        )
        blocked()
        hook("PostToolBatch")
        wait(
            "batch settled, model still working",
            lambda: api.call("overview")["sessions"][0]["state"] == "working",
        )
        blocked()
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
        check_draft(DRAFT)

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
            check_draft(DRAFT)
            return notice

        quiet = reconnect()
        assert received.read_bytes() == b""
        unknown = reconnect(send=True)
        assert unknown != quiet, "A lost send looked like an ordinary reconnect"
        # The service may have read the message before it noticed the disconnect.
        # It is never sent again.
        once = f"\x1b[200~{DRAFT}\x1b[201~\r".encode()
        assert received.read_bytes() in (b"", once)
        before = received.read_bytes()
        assert reconnect() == quiet, "The warning outlived its message"
        assert received.read_bytes() == before


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (daemon, api):
        exercise(daemon, api)
    print("Replayed and live approvals, and one send lost with its connection.")
