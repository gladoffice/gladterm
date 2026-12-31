"""Turning Chat off waits for a message on its way and for a composition.

native-ui/tests/run.sh native-ui/tests/chat_disabled.py
"""

import os
from time import monotonic, sleep

from accessibility import Atspi, accessibility_bus
from cli import HOME, main
from cli_agent import BIN, install, paste, start
from editor import check_kept_draft, keys
from flow import ROOT, screen, wait, x
from screen_reader import drain, heard, recording

REFUSED = "Chat mode is disabled in Settings."
UNKNOWN = "Delivery unknown. Check the terminal before continuing."


def disable(cli, value="true"):
    cli.text("settings", "set", f"chat_disabled={value}")


def composing():
    """Press the dead key. The button for sending is not blue while it composes.

    The window can miss the first press, for which xdotool changes the keyboard map.
    """
    keys("dead_acute")
    sleep(0.5)
    red, _, blue = screen().convert("RGB").getpixel((848, 814))
    return red > blue


def exercise(cli):
    project = HOME / "project"
    project.mkdir()
    agent = start(cli, "start", "claude", "--cwd", project, "--focus")
    wait("agent reads its input", (agent.dir / "received").exists)

    def view(*args):
        return cli.json(*agent.on("view", *args))["view"]

    def chat():
        assert view("chat", "--focus") == "chat"
        sleep(0.7)

    with recording("object:announcement") as events:
        # The report of this message comes after six seconds.
        chat()
        x("type", "late")
        x("sleep", 0.5, "key", "Return")
        wait("the message", lambda: agent.received() == paste("late"))
        sent = monotonic()
        disable(cli)
        sleep(1)
        assert view() == "chat", "Chat left before the report"
        x("key", "Return")
        heard(events, REFUSED)
        wait("the terminal after the report", lambda: view() == "terminal")
        assert monotonic() - sent > 4
        assert agent.received() == paste("late")
        cli.text(*agent.on("wait", "--timeout", 20))
        disable(cli, "false")
        chat()
        x("key", "ctrl+r", "ctrl+s")
        x("type", "new")
        check_kept_draft("new")
        x("key", "ctrl+a", "BackSpace")

        # Nothing ever reports this one. Its draft stays, and nobody sends it again.
        x("type", "silent")
        x("sleep", 0.5, "key", "Return")
        wait("two", lambda: agent.received() == paste("late") + paste("silent"))
        disable(cli)
        sleep(5)
        assert view() == "chat"
        wait("the terminal in the end", lambda: view() == "terminal")
        screen().save(ROOT / "native-ui/target/chat-disabled-unknown.png")
        events.clear()
        x("key", "F6")
        heard(events, REFUSED)
        disable(cli, "false")
        chat()
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("silent")
        x("key", "ctrl+a", "BackSpace")

        # A composition also holds Chat, and its text is in the draft.
        x("type", "caf")
        wait("the composition", composing)
        disable(cli)
        sleep(2)
        assert view() == "chat", "Chat left during a composition"
        keys("e")
        wait("the terminal after it", lambda: view() == "terminal")
        events.clear()
        x("key", "F6")
        heard(events, REFUSED)
        disable(cli, "false")
        chat()
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("caf\u00e9")
        drain()
    assert agent.received() == paste("late") + paste("silent")
    print("Chat closed after the report, the time limit and the composition.")


if __name__ == "__main__":
    os.environ["PATH"] = f"{BIN}:{os.environ['PATH']}"
    install()
    bus = accessibility_bus()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
