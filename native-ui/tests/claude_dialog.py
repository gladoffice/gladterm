"""Answer dialogs of Claude Code that no hook reports, from Chat beside a shell.

native-ui/tests/run.sh native-ui/tests/claude_dialog.py PROGRAM
"""

import json
import os
import sys
from time import sleep

from accessibility import accessibility_bus
from agent_replay import composer, focus
from automation import APP, HOME
from crash import window
from flow import click, wait, x
from gi.repository import Atspi
from managed_shell import local_agent
from screen_reader import find, text
from workspace import send

from tests.test_daemon import visible

ANSWERS = HOME / "answers"
# Its only tool asks the user for a color. The result is the answer.
SERVER = f"""
import json, sys
def send(**values):
    print(json.dumps(dict(values, jsonrpc="2.0")), flush=True)
for line in sys.stdin:
    message = json.loads(line)
    method, number = message.get("method"), message.get("id")
    if method == "initialize":
        version = message["params"]["protocolVersion"]
        send(id=number, result=dict(protocolVersion=version, capabilities=dict(tools={{}}),
            serverInfo=dict(name="ask", version="1")))
    elif method == "tools/list":
        schema = dict(type="object", properties={{}})
        send(id=number, result=dict(tools=[dict(name="color", inputSchema=schema)]))
    elif method == "tools/call":
        call = number
        schema = dict(type="object", properties=dict(color=dict(type="string")), required=["color"])
        send(id="color", method="elicitation/create",
            params=dict(message="Which color?", requestedSchema=schema))
    elif number == "color":
        with open({str(ANSWERS)!r}, "a") as answers:
            print(json.dumps(message["result"]), file=answers)
        send(id=call, result=dict(content=[dict(type="text", text="done")]))
    elif number is not None:
        send(id=number, error=dict(code=-32601, message="Unknown method"))
"""


def script(messages):
    if "Ask me" in str(messages) and "tool_result" not in str(messages):
        return "", {"id": "toolu_color", "name": "mcp__ask__color", "input": {}}
    return "Understood.", None


def exercise(api):
    def frame():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def original():
        return find(Atspi.Role.LABEL, "Original prompt")

    def answer(title, *keys):
        """Chat shows the dialog, answers nothing itself and returns to the draft."""
        wait("dialog in Chat", lambda: find(Atspi.Role.LABEL, "Check Terminal"))
        focus("Message")
        x("type", "draft")
        x("key", "Return")
        sleep(1)
        assert title in frame() and text(composer()) == "draft"
        box = Atspi.Component.get_extents(original(), Atspi.CoordType.WINDOW)
        click(box.x + 100, box.y + 60)
        wait("keyboard in the dialog", lambda: not find(Atspi.Role.ENTRY, "Message"))
        for key in keys:
            sleep(0.5)
            x(*key)
        wait("dialog closed", lambda: title not in frame())
        wait("composer", lambda: find(Atspi.Role.ENTRY, "Message") and not original())
        assert text(composer()) == "draft"
        focus("Message")
        x("key", "ctrl+a", "BackSpace")

    wait("shell", lambda: find(Atspi.Role.TERMINAL))
    send("claude")
    wait("Claude Code", lambda: "❯" in frame(), timeout=45)
    sleep(2)
    send("/model")
    wait("model picker", lambda: "Select model" in frame())
    x("key", "F6")
    answer("Select model", ("key", "Escape"))
    assert "Kept model" in frame()

    x("key", "F6")
    wait("Terminal", lambda: not find(Atspi.Role.ENTRY, "Message"))
    send("/config")
    wait("settings", lambda: "Verbose output" in frame())
    x("key", "F6")
    # The first one leaves the search.
    answer("Verbose output", ("key", "Escape"), ("key", "Escape"))

    wait("Chat can send", lambda: find(Atspi.Role.BUTTON, "Send"))
    send("Ask me")
    wait("question of the MCP server", lambda: "Which color?" in frame())
    enter = "key", "Return"
    answer("Which color?", ("type", "blue"), enter, enter)
    (result,) = map(json.loads, ANSWERS.read_text().splitlines())
    assert result == {"action": "accept", "content": {"color": "blue"}}
    wait("the turn goes on", lambda: "Understood." in frame())


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        with local_agent("claude", sys.argv[1], script=script) as (api, _, project, _):
            settings = HOME / ".claude/settings.json"
            settings.parent.mkdir(exist_ok=True)
            settings.write_text('{"permissions":{"allow":["mcp__ask"]}}')
            config = HOME / ".claude.json"
            server = {"command": "/usr/bin/python3", "args": ["-c", SERVER]}
            servers = {"mcpServers": {"ask": server}}
            config.write_text(json.dumps(json.loads(config.read_text()) | servers))
            with window(cli=[APP, "open", "--cd", project]):
                exercise(api)
    finally:
        Atspi.exit()
        bus.down()
    print("Chat answered a setting and an MCP server in the dialogs of Claude Code.")
