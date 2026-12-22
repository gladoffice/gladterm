"""GLADTERM_CLAUDE=$(command -v claude) native-ui/tests/run.sh native-ui/tests/inline_chat.py"""

import os
import subprocess as sp

from automation import APP, panes
from claude_chat import RESPONSE, inputs, ready
from crash import window
from editor import clipboard
from flow import CHAT_X, ROOT, chat_active, click, screen, terminal_active, wait, x
from managed_shell import local_agent, round_trip_draft
from workspace import send

from tests.test_daemon import visible


def exercise(api, wid):
    def session():
        (row,) = api.call("list", agents=True)["sessions"]
        return row

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    wait("default Bash", lambda: terminal_active() and "bracketed" in frame()["modes"])
    pid = session()["pid"]
    gui = int(x("getwindowpid", wid))
    send("PS1=inline-shell; original=$$; echo $((7*9))")
    wait("shell variable set", lambda: "\n63\n" in visible(frame()))

    def settled():
        seq = frame()["seq"]
        return api.call("poll", id=1, after=seq, wait=500)["seq"] == seq and ready()

    def code_header():
        image = screen()
        return next(
            (y for y in range(160, 560) if image.getpixel((706, y)) == (32, 44, 60)),
            None,
        )

    def conversation(attempt):
        send("claude")
        wait(
            "claude terminal",
            lambda: frame().get("inline") and terminal_active(),
            timeout=45,
        )
        x("sleep", 0.6)
        assert terminal_active()
        click(CHAT_X, 26)
        x("mousemove", 500, 300)
        wait("Chat opened in place", lambda: chat_active() and ready(), timeout=55)
        assert len(panes(gui)) == 1
        assert session()["pid"] == pid and session()["agent"] == "claude"
        assert not code_header(), "Previous reply carried over to a fresh launch"
        prompt = f"Show a Rust example for turn {attempt}"
        round_trip_draft(api, prompt, ready)
        wait("settled Claude prompt", settled)
        x("key", "Return")
        wait("Claude received prompt", lambda: any(prompt in p for p in inputs))
        y = wait("rendered Rust code", code_header, timeout=30)
        sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"cleared", check=True)
        click(891, y + 15)
        expected = RESPONSE.split("```rust\n")[1].split("\n```")[0]
        wait("copy from Chat", lambda: clipboard() == expected)
        wait("ready to leave Chat", ready)
        x("key", "F6")
        wait("original TUI", terminal_active)
        x("type", "/exit")
        x("sleep", 0.4, "key", "Return")
        wait(
            "original shell prompt",
            lambda: (
                visible(frame()).rstrip().endswith("inline-shell")
                and not session().get("agent")
            ),
            timeout=30,
        )
        send(f'test "$original" = "$$" && echo $((19173 + {attempt}))')
        wait(
            "same Bash variables", lambda: f"\n{19173 + attempt}\n" in visible(frame())
        )
        assert session()["pid"] == pid and len(panes(gui)) == 1

    conversation(1)
    conversation(2)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with (
        local_agent("claude", os.environ["GLADTERM_CLAUDE"]) as (api, _, project, _),
        window(cli=[APP, "open", "--cd", project]) as wid,
    ):
        try:
            exercise(api, wid)
        except Exception:
            screen().save(ROOT / "native-ui/target/failed-inline-chat.png")
            raise
    print("Two Claude conversations, one Bash process and one pane.")
