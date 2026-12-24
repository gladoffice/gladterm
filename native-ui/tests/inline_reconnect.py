"""End an inline agent while its tab is offline, then use the same shell again."""

import os
import signal

from acp_fixture import chat, desktop, frame, kill, typing
from editor import check_draft, check_kept_draft
from flow import chat_active, click, wait, x
from workspace import send, title

from tests.test_daemon import visible


def exercise(daemon, api, wid):
    def session():
        (row,) = api.call("list", agents=True)["sessions"]
        return row

    wait("interactive shell", lambda: typing(api))
    pid = session()["pid"]
    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("first ACP Chat", chat)
    x("type", "offline draft")
    check_draft("offline draft")
    group = api.call("foreground", id=1)["target"]["group"]

    # A stopped service times out like a lost connection and keeps its sessions.
    daemon.send_signal(signal.SIGSTOP)
    try:
        os.waitid(os.P_PID, daemon.pid, os.WSTOPPED)
        wait("offline", lambda: not chat_active())
        kill(group)
    finally:
        daemon.send_signal(signal.SIGCONT)
    wait("agent gone", lambda: "inline" not in frame(api))
    wait("controller released", lambda: not session()["controlled"])

    x("key", "F5")
    wait("controller restored", lambda: session()["controlled"])
    title(wid, "Session 1")
    # Reconnecting pauses the shell. It must not stay bound to the dead agent.
    x("type", "never-sent")
    x("key", "Return")
    x("sleep", 0.3)
    assert not chat_active()
    assert "never-sent" not in visible(frame(api))
    click(400, 500)
    wait("click resumed the shell", lambda: typing(api))
    send("stty sane; echo $((21*21))")
    wait("same shell accepts typing", lambda: "\n441\n" in visible(frame(api)))
    assert session()["pid"] == pid and not session().get("agent")

    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("second ACP Chat", chat)
    assert session()["agent"] == "kimi" and session()["pid"] == pid
    check_kept_draft("offline draft")
    assert "offline draft" not in visible(frame(api))


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with desktop("inline-reconnect") as context:
        exercise(*context)
    print("An agent ended offline. The shell took input and opened Chat again.")
