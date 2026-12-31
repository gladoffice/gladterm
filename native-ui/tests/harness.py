"""Install a third-party Chat adapter, type into GPUI and check the same live PTY."""

import json
import os
import subprocess as sp
import time
from contextlib import closing, contextmanager
from pathlib import Path

import classic
from crash import serve, window
from editor import check_changed_draft, check_draft, clipboard
from flow import (
    CLI,
    ROOT,
    Connection,
    chat_active,
    click,
    count,
    return_to_main,
    screen,
    settings_window,
    wait,
    x,
)

from tests.processes import wait_for_service


def plugin(*args):
    return sp.check_output([CLI[0], "plugin", *args], text=True)


def ready():
    return count(classic.ACCENT, (700, 580, 930, 840)) > 440


@contextmanager
def capture_failure():
    try:
        yield
    except Exception:
        screen().save(ROOT / "native-ui/target/length-error.png")
        raise


def adapter_details():
    click(144, 76)  # Chat status
    wait(
        "adapter status panel",
        lambda: count(classic.PANEL, (80, 110, 700, 160)) > 20000,
    )
    click(844, 120)  # Copy details, to the left of the close button
    wait("copy adapter details", lambda: "length.chat.lua" in clipboard())
    return clipboard()


def exercise():
    plugin("install", ROOT / "plugins/length.chat.lua")
    hooks = Path.home() / ".config/gladterm/chat-hooks"
    hooks.mkdir()
    (hooks / "test.lua").write_text("""
function handle(e)
    assert(e.harness == "length")
    if e.kind == "before_prompt_send" and e.text == "private" then
        return {text = "public"}
    end
    return {}
end
""")
    with serve() as (_, api), window(cli=[*CLI, "run", "length"]), capture_failure():

        def raw():
            f = api.call("poll", id=1, after=0, wait=0)
            return "\n".join("".join(r[1] for r in row) for row in f["lines"])

        wait("automatic Chat at the empty prompt", ready)
        details = adapter_details()
        assert "Ready to send" in details, details
        assert "Enabled" in details and "bash" in details
        click(144, 76)
        x("type", "first")
        x("key", "shift+Return")
        x("type", "second")
        x("key", "Return")
        time.sleep(0.35)
        check_draft("first\nsecond")
        # An empty line does not change the column of Up.
        x("type", "abcd")
        x("key", "shift+Return", "shift+Return")
        x("type", "abcd")
        x("key", "Up", "Up", "x")
        check_draft("abcdx\n\nabcd")
        assert "characters" not in raw()
        x("type", "private")
        x("key", "Return")
        check_changed_draft("public")
        assert "characters" not in raw()
        x("key", "End", "Return")
        wait("guarded send", lambda: "6 characters" in raw())
        wait("next empty prompt", ready)
        assert "private" not in raw()
        log = next(Path.home().glob("events-*/events.jsonl"))
        result = json.loads(plugin("replay", "length", log))
        assert result["prompts"] == 1 and result["idle"]
        assert any("**6**" in b["text"] for b in result["blocks"])
        x("key", "71")  # Physical F5 on the Xvfb keymap.
        time.sleep(0.35)
        wait("replayed Chat", ready)
        screen().save(ROOT / "native-ui/target/length-chat.png")
        x("key", "F6")
        wait("Terminal", lambda: not ready())
        x("type", "old")
        wait("original draft", lambda: "Text> old" in raw())
        x("key", "F6")
        wait("Chat with a draft in the terminal", chat_active)
        assert not ready()
        details = adapter_details()
        assert "empty prompt" in details and "old" not in details, details
        screen().save(ROOT / "native-ui/target/chat-adapter.png")
        click(144, 76)
        x("type", "new")
        x("key", "Return")
        time.sleep(0.25)
        assert raw().count("characters") == 1 and "new" not in raw()
        x("key", "F6")
        time.sleep(0.3)
        x("key", "Return")
        wait("original input kept", lambda: "3 characters" in raw())
        assert len(api.call("list")["sessions"]) == 1


def picker():
    home = Path.home()
    control = home / f"gladterm-{os.getuid()}/control"
    with sp.Popen([CLI[0], "serve"], cwd=home) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[CLI[0], "open", "--", "/bin/bash", "--norc", "-i"]) as win,
                capture_failure(),
            ):

                def title(suffix):
                    return x("getwindowname", win).endswith(suffix)

                wait("initial shell", lambda: title("Session 1"))
                x("key", "ctrl+shift+x")
                settings_window(win, "GladTerm · Plugins")
                x("key", "End", "space")
                time.sleep(0.2)
                assert len(api.call("list")["sessions"]) == 1
                x("key", "Return")
                return_to_main(win)
                wait("new adapter tab", lambda: title("Session 2") and ready())
                x("type", "test")
                x("key", "Return")
                wait(
                    "new tab sends",
                    lambda: any(
                        "4 characters" in "".join(r[1] for r in row)
                        for row in api.call("poll", id=2, after=0, wait=0)["lines"]
                    ),
                )
                x("key", "ctrl+Page_Up")
                wait("same shell", lambda: title("Session 1"))
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    exercise()
    picker()
    print(
        "Chat adapter installed, filtered, submitted, replayed and protected a PTY draft."
    )
