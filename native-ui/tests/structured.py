"""Use real Claude Code, Agent SDK or Codex with a loopback model and private HOME."""

import json
import os
import sys
from pathlib import Path

from automation import APP, HOME
from codex_chat import copy_last
from crash import window
from editor import clipboard
from flow import ROOT, chat_active, click, paste, screen, wait, x
from launch_menu import hover_plus
from managed_shell import local_agent

from tests.opencode_acp import action, copy_last_code, ready
from tests.test_daemon import visible


def exercise(api, project, name, mode, fixture, menu):
    if menu:
        wait(
            "original shell",
            lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"],
        )
        hover_plus()
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / f"native-ui/target/menu-{name}{mode}.png")
        click(283 if mode == "--sdk" else 244, 115)
        x("mousemove", 600, 300)
    log = wait(
        "event journal",
        lambda: next(HOME.glob("gladterm-*/events-*/events.jsonl"), None),
    )

    def events(kind):
        return [
            row.get("data", True)
            for line in log.read_text().splitlines(keepends=True)
            if line.endswith("\n") and (row := json.loads(line))["event"] == kind
        ]

    wait("structured Chat", lambda: chat_active() and ready(), timeout=65)
    prompt = "Request fixture write"
    paste(prompt)
    x("sleep", 0.3, "key", "Return")
    target = project / "approval-fixture.txt"
    button = wait(
        "one-time permission", lambda: action((53, 44, 45), 450, 750), timeout=40
    )
    assert not target.exists()
    click(*button)
    wait("first reply", lambda: events("finished"), timeout=50)
    assert events("finished") == ["end_turn"], events("finished")
    assert not target.exists() and events("resolved")
    assert prompt not in log.read_text()
    assert events("permission") == events("resolved")
    marker = (
        "A terminal with two views" if name == "claude" else "A separate conversation"
    )
    assert "".join(e["text"] for e in events("text")).count(marker) == 1
    wait("ready for another turn", ready)
    paste("请继续")
    x("sleep", 0.3, "key", "Return")
    wait("second reply", lambda: len(events("finished")) == 2, timeout=50)
    assert events("finished")[-1] == "end_turn"
    assert "".join(e["text"] for e in events("text")).count(marker) == 2
    assert len(api.call("list")["sessions"]) == (2 if menu else 1)
    # Copy the second visible response from the Chat card.
    x("sleep", 0.5)
    if name == "claude":
        copy_last_code(fixture.RESPONSE.split("```rust\n")[1].split("\n```")[0])
    else:
        copy_last(bottom=592)
        wait("copy response", lambda: marker in clipboard())
    print(name, mode, "two replies in one session, copied from Chat.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    name, binary, mode, *options = sys.argv[1:]
    if mode == "--sdk":
        venv = HOME / ".local/share/gladterm/claude-sdk"
        venv.parent.mkdir(parents=True)
        venv.symlink_to(Path(options.pop(0)).resolve())
    menu = "--menu" in options
    os.environ["PATH"] = f"{HOME}/bin:{ROOT}/target/x11/usr/bin:/usr/bin:/bin"
    with (
        local_agent(name, binary, approval=True) as (api, _, project, fixture),
        window(
            cli=[APP, "open", "--cd", project]
            if menu
            else [APP, "run", name, mode, "--cd", project]
        ),
    ):
        try:
            exercise(api, project, name, mode, fixture, menu)
        except Exception:
            screen().save(ROOT / f"native-ui/target/failed-{name}{mode}.png")
            print(
                visible(
                    api.call(
                        "poll", id=len(api.call("list")["sessions"]), after=0, wait=0
                    )
                )[-450:]
            )
            raise
