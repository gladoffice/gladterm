"""Run native-ui/tests/run.sh native-ui/tests/inline_codex.py /path/to/codex [--yolo]."""

import json
import os
import sys
from pathlib import Path

from automation import APP, panes
from crash import window
from editor import clipboard
from flow import CHAT_X, ROOT, click, screen, terminal_active, wait, x
from managed_shell import local_agent, round_trip_draft
from workspace import send

from tests.test_daemon import visible


def exercise(api, wid, fixture):
    def session():
        (row,) = api.call("list", agents=True)["sessions"]
        return row

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def settled():
        seq = frame()["seq"]
        return (
            api.call("poll", id=1, after=seq, wait=500)["seq"] == seq
            and fixture.ready()
        )

    wait("default Bash", lambda: terminal_active() and "bracketed" in frame()["modes"])
    pid = session()["pid"]
    gui = int(x("getwindowpid", wid))
    send("PS1=original-shell; original=$$; echo $((7*9))")
    wait("shell variable set", lambda: "\n63\n" in visible(frame()))
    yolo = sys.argv[2:] == ["--yolo"]
    send("codex --yolo" if yolo else "codex")
    wait(
        "codex terminal",
        lambda: frame().get("inline") and terminal_active(),
        timeout=45,
    )
    x("sleep", 0.6)
    assert terminal_active()
    click(CHAT_X, 26)
    x("mousemove", 500, 300)
    wait("Codex Chat", fixture.ready, timeout=45)
    assert session()["agent"] == "codex" and len(panes(gui)) == 1
    prompt = "Tell me about colors"
    round_trip_draft(api, prompt, fixture.ready)
    wait("settled Codex prompt", settled)
    x("key", "Return")
    wait("prompt sent", lambda: any(prompt in p for p in fixture.inputs))
    wait("Codex reply", lambda: "separate conversation" in visible(frame()))
    wait("Chat ready", fixture.ready)
    fixture.copy_last()
    wait(
        "Chat copies the structured reply, without the terminal prompt",
        lambda: clipboard().startswith("## A separate conversation"),
    )
    if yolo:

        def turn_context():
            for path in (Path.home() / ".codex/sessions").rglob("rollout-*.jsonl"):
                for line in path.read_text().splitlines():
                    row = json.loads(line)
                    if row["type"] == "turn_context":
                        return row["payload"]

        context = wait("Codex persisted the interactive options", turn_context)
        assert context["approval_policy"] == "never"
        assert context["sandbox_policy"]["type"] == "danger-full-access"
    x("key", "F6")
    wait("Codex terminal", terminal_active)
    x("type", "/exit")
    x("sleep", 0.4, "key", "Return")
    wait(
        "original Bash prompt",
        lambda: (
            visible(frame()).rstrip().endswith("original-shell")
            and not session().get("agent")
        ),
        timeout=30,
    )
    send('test "$original" = "$$" && echo $((913*21))')
    wait("same Bash variables", lambda: "\n19173\n" in visible(frame()))
    assert session()["pid"] == pid and len(panes(gui)) == 1


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with (
        local_agent("codex", sys.argv[1]) as (api, _, project, fixture),
        window(cli=[APP, "open", "--cd", project]) as wid,
    ):
        try:
            exercise(api, wid, fixture)
        except Exception:
            screen().save(ROOT / "native-ui/target/failed-inline-codex.png")
            raise
    print("Stock Codex sent a prompt and exited to the original Bash in one pane.")
