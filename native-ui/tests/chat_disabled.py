"""Turning Chat off waits for a message on its way and for a composition.

native-ui/tests/run.sh native-ui/tests/chat_disabled.py
"""

import json
import os
import signal
import socket
import struct
from time import monotonic, sleep

from accessibility import Atspi, accessibility_bus
from cli import HOME, main
from cli_agent import BIN, CONTROL, install, paste, start
from cli_pane import slow_service
from editor import check_kept_draft, keys
from flow import ROOT, screen, wait, x
from screen_reader import drain, heard, recording

SETTINGS = HOME / ".config/gladterm/settings.json"
REFUSED = "Chat mode is disabled in Settings."
UNKNOWN = "Delivery unknown. Check the terminal before continuing."


def disable(cli, value="true"):
    cli.text("settings", "set", f"chat_disabled={value}")


def service_pid():
    with socket.socket(socket.AF_UNIX) as client:
        client.connect(str(CONTROL))
        credentials = client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    return struct.unpack("3i", credentials)[0]


def disable_in_file():
    """The command line needs the service, but the window reads the file."""
    settings = json.loads(SETTINGS.read_text())
    SETTINGS.write_text(json.dumps(settings | {"chat_disabled": True}))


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
        # Who leaves an enabled Chat before the report keeps the text, with a warning.
        chat()
        x("type", "late")
        x("sleep", 0.5, "key", "Return")
        wait("the first message", lambda: agent.received() == paste("late"))
        events.clear()
        x("key", "F6")
        wait("the terminal at once", lambda: view() == "terminal")
        heard(events, UNKNOWN)
        # Its report comes after six seconds.
        sleep(8)
        x("key", "F6")
        wait("Chat again", lambda: view() == "chat")
        sleep(0.7)
        check_kept_draft("late")
        x("key", "ctrl+a", "BackSpace")
        x("type", "next")
        check_kept_draft("next")
        # A draft that was never sent stays.
        x("key", "F6")
        wait("the terminal once more", lambda: view() == "terminal")
        x("key", "F6")
        wait("Chat once more", lambda: view() == "chat")
        sleep(0.7)
        check_kept_draft("next")
        x("key", "ctrl+a", "BackSpace")

        # The report of this message comes after six seconds.
        x("type", "late")
        x("sleep", 0.5, "key", "Return")
        wait("the message", lambda: agent.received() == 2 * paste("late"))
        sent = monotonic()
        disable(cli)
        sleep(1)
        assert view() == "chat", "Chat left before the report"
        x("key", "Return")
        wait("the terminal after the report", lambda: view() == "terminal")
        assert monotonic() - sent > 4
        assert agent.received() == 2 * paste("late")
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
        wait("two", lambda: agent.received() == 2 * paste("late") + paste("silent"))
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

        # The user need not wait for the report. The draft stays in this case too.
        x("type", "silent")
        x("sleep", 0.5, "key", "Return")
        written = 2 * paste("late") + 2 * paste("silent")
        wait("three", lambda: agent.received() == written)
        disable(cli)
        sleep(1)
        events.clear()
        x("key", "F6")
        heard(events, UNKNOWN)
        assert view() == "terminal"
        disable(cli, "false")
        chat()
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("silent")
        x("key", "ctrl+a", "BackSpace")

        # The service refuses this one, because the screen changed. Chat is off by
        # then, so it does not try again.
        x("type", "refused")
        sleep(0.5)
        service = service_pid()
        os.kill(service, signal.SIGSTOP)
        try:
            os.kill(int(agent.dir.name), signal.SIGWINCH)
            x("key", "Return")
            sleep(0.3)
            disable_in_file()
            sleep(1)
        finally:
            os.kill(service, signal.SIGCONT)
        wait("the terminal after a refusal", lambda: view() == "terminal")
        sleep(1)
        assert agent.received() == written, "sent after Chat was disabled"
        disable(cli, "false")
        chat()
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("refused")
        x("key", "ctrl+a", "BackSpace")

        # Nothing changed on the screen for these, but they still waited in the window.
        for text in ("queued", "/compact"):
            x("type", text)
            x("sleep", 0.5, "key", "Escape")
            os.kill(service, signal.SIGSTOP)
            try:
                x("key", "Return")
                sleep(0.3)
                disable_in_file()
                sleep(1)
            finally:
                os.kill(service, signal.SIGCONT)
            wait("the terminal at once", lambda: view() == "terminal")
            sleep(1)
            assert agent.received() == written, f"{text} sent after Chat was disabled"
            disable(cli, "false")
            chat()
            x("key", "ctrl+r", "ctrl+s")
            check_kept_draft(text)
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
    assert agent.received() == written
    while_writing(cli, project)
    print("Chat closed after a report, a time limit, F6, a refusal and a composition.")


def while_writing(cli, project):
    """F6 comes before the service says that it wrote the message."""
    with slow_service() as relay, recording("object:announcement") as events:
        agent = start(cli, "start", "claude", "--cwd", project, "--focus")
        wait("agent reads its input", (agent.dir / "received").exists)
        assert cli.json(*agent.on("view", "chat", "--focus"))["view"] == "chat"
        sleep(0.7)
        x("type", "held")
        sleep(0.5)
        relay.hold = "chat_input"
        x("key", "Return")
        assert relay.asked.wait(10), "no message"
        disable_in_file()
        sleep(1)
        events.clear()
        x("key", "F6")
        heard(events, UNKNOWN)
        assert agent.received() == b""
        relay.go.set()
        wait("the message", lambda: agent.received() == paste("held"))
        cli.text(*agent.on("wait", "--timeout", 20))
        disable(cli, "false")
        assert cli.json(*agent.on("view", "chat", "--focus"))["view"] == "chat"
        sleep(0.7)
        x("key", "ctrl+r", "ctrl+s")
        check_kept_draft("held")
        drain()
    assert agent.received() == paste("held")


if __name__ == "__main__":
    os.environ["PATH"] = f"{BIN}:{os.environ['PATH']}"
    install()
    bus = accessibility_bus()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
