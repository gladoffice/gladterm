"""Switch the conversation in Codex while Chat is open, and let a subagent ask.

native-ui/tests/run.sh native-ui/tests/codex_switch.py /path/to/codex
"""

import os
import re
import sys
import time

import codex_chat
import gi
from accessibility import accessibility_bus, descendants
from agent_replay import composer, focus
from crash import window
from flow import count, wait, x
from managed_shell import APP, HOME, local_agent, send
from screen_reader import find, nodes, text

from tests.test_daemon import visible

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

ADDED = (21, 54, 48)
ASKS = "Needs approval"


def main(binary):
    replies, requests = [], []

    def script(messages):
        said = [str(item["content"]) for item in messages if item.get("role") == "user"]
        # Codex adds its own instructions before the first message of a user.
        requests.append([line for line in said if "environment_context" not in line])
        if "helper" in said[-1]:
            done = any(item.get("type") == "function_call_output" for item in messages)
            return ("It is there.", None) if done else ask("helper.txt")
        if "slowly" in said[-1] and replies:
            time.sleep(12)
        return replies.pop(0)

    def ask(file):
        return "", {
            "id": file,
            "cmd": f"touch {file}",
            "sandbox_permissions": "require_escalated",
            "justification": f"Create {file}?",
        }

    stock = codex_chat.environment

    def environment(home, port, program):
        env, project = stock(home, port, program)
        config = home / ".codex/config.toml"
        config.write_text(
            config.read_text().replace(
                "agents.enabled = false", "agents.enabled = true"
            )
        )
        return env, project

    codex_chat.environment = environment
    with (
        local_agent("codex", binary, approval=True, script=script) as (
            api,
            _,
            project,
            _,
        ),
        window(cli=[APP, "open", "--cd", project]),
    ):

        def raw():
            return visible(api.call("poll", id=1, after=0, wait=0))

        def state():
            return api.call("overview")["sessions"][0].get("state")

        def chat():
            log = find(Atspi.Role.LOG, "Chat")
            return [node.get_name() for node in descendants(log)] if log else []

        def sends():
            return ("Send", "") in [
                (n.get_name(), n.get_description()) for n in nodes()
            ]

        def button(start):
            found = (n for n in nodes() if n.get_name().startswith(start))
            return next(found, None)

        def allow():
            yes = (Atspi.Role.RADIO_BUTTON, "Yes, proceed (y)")
            wait("yes", lambda: find(*yes)).do_action(0)
            wait("confirm", lambda: find(Atspi.Role.BUTTON, "Confirm")).do_action(0)

        def say(prompt, *answers):
            replies[:] = answers
            focus("Message")
            x("type", prompt)
            wait("prompt in Chat", lambda: text(composer()) == prompt)
            wait("Chat can send", sends, timeout=30)
            x("key", "Return")
            wait(f"{prompt} in Chat", lambda: prompt in chat(), timeout=20)

        def command(line, shown):
            x("key", "F6")
            wait("terminal", lambda: not find(Atspi.Role.ENTRY, "Message"))
            x("sleep", 0.4, "type", line)
            # Codex takes a fast Enter for a part of a pasted text.
            x("sleep", 0.6, "key", "Return")
            wait(line, lambda: shown in raw() and line not in raw())

        def back():
            x("sleep", 0.4, "key", "F6")
            composer()

        wait("shell", lambda: find(Atspi.Role.TERMINAL))
        send("codex")
        wait("Codex", lambda: "Ask Codex" in raw(), timeout=45)
        x("sleep", 1)
        back()
        say("Paint the boat", ("The boat is blue.", None))
        wait("first answer", lambda: "The boat is blue." in chat())

        command("/new", "Ask Codex")
        wait("another conversation", lambda: "The boat is blue." not in raw())
        back()
        wait("empty Chat", lambda: "Paint the boat" not in chat())
        assert "Session started" in chat(), chat()
        say("Paint the house", ("The house is red.", None))
        wait("second answer", lambda: "The house is red." in chat())
        assert len(requests[-1]) == 1, requests[-1]

        command("/resume", "Paint the boat")
        x("sleep", 0.4, "key", "Down", "sleep", 0.4, "key", "Return")
        wait("resumed", lambda: "The boat is blue." in raw())
        back()
        say("Paint the mast", ("The mast is white.", None))
        wait("third answer", lambda: "The mast is white." in chat())
        assert "Paint the house" not in chat(), chat()
        assert ["boat" in requests[-1][0], "mast" in requests[-1][1]] == [True, True]
        wait("ready", lambda: state() == "ready")

        # An edit shows its changes as its transcript keeps them.
        edit = ["*** Begin Patch", "*** Add File: sail.txt", "+canvas", "*** End Patch"]
        edit = "\n".join(["apply_patch <<'EOF'", *edit, "EOF"])
        say("Paint the sail", ("", {"id": "edit", "cmd": edit}), ("It is set.", None))
        allow()
        wait("its answer", lambda: "It is set." in chat())
        assert (project / "sail.txt").read_text() == "canvas\n"
        folded = [n for n in nodes() if n.get_name().startswith("File changes")]
        folded[-1].do_action(0)
        wait("the edit", lambda: button("Show changes: File changes")).do_action(0)
        wait("its changes", lambda: count(ADDED, (30, 60, 900, 700)) > 5000)
        logs = list(HOME.glob("gladterm-*/events-*/events.jsonl"))
        assert logs and all("canvas" not in log.read_text() for log in logs)
        wait("ready again", lambda: state() == "ready")

        # Look at the other conversation while this one works, and come back.
        say("Paint slowly", ask("slow.txt"))
        x("key", "F6", "sleep", 0.6, "key", "Left")
        wait("Command Center", lambda: "Command Center" in raw())
        x("sleep", 0.6, "key", "Down", "sleep", 0.4, "key", "Return")
        wait("the other one", lambda: "The house is red." in raw())
        back()
        wait("Chat leaves", lambda: "Paint slowly" not in chat())
        wait("the other one is ready", lambda: state() == "ready")
        x("key", "F6", "sleep", 0.6, "key", "ctrl+x", "key", "a")
        x("sleep", 0.4, "key", "Up", "sleep", 0.4, "key", "Return")
        wait("back", lambda: "The mast is white." in raw())
        wait("the service follows", lambda: state() in ("working", "approval"))
        back()
        # The Command Center beside it leaves no room for a form in Chat.
        wait("its request", lambda: find(Atspi.Role.BUTTON, ASKS), timeout=20)
        x("key", "F6", "sleep", 0.6, "key", "Escape")
        wait("refused", lambda: state() == "interrupted")
        x("key", "ctrl+x", "key", "a", "sleep", 0.6, "key", "Escape")
        wait("one conversation", lambda: "Command Center" not in raw())
        back()
        assert not (project / "slow.txt").exists()

        spawn = {
            "id": "spawn",
            "name": "spawn_agent",
            "namespace": "multi_agent_v1",
            "message": "You are a helper",
        }
        say("Ask an agent", ("", spawn), ("It works on it.", None))
        wait("request of the agent", lambda: "touch helper.txt" in raw(), timeout=20)
        wait("the service knows it", lambda: state() == "approval")
        wait("Chat names it", lambda: find(Atspi.Role.BUTTON, ASKS))
        # Its task is in the transcript of Codex only.
        wait("its task", lambda: any("You are a helper" in name for name in chat()))
        logs = list(HOME.glob("gladterm-*/events-*/events.jsonl"))
        assert logs and all("helper" not in log.read_text() for log in logs)
        # The turn of the conversation itself is over.
        wait("answer", lambda: "It works on it." in chat())
        assert state() == "approval" and not sends()
        assert not (project / "helper.txt").exists()
        # The form names who asks, as the terminal does.
        named = re.search(r"Thread: \w+", raw())[0]
        wait("form", lambda: any(n.get_name() == named for n in nodes()))
        allow()
        wait("its file", lambda: (project / "helper.txt").exists())
        wait("answered", lambda: state() == "ready")
    print("Chat followed /new, /resume and the Command Center and answered a subagent.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(sys.argv[1])
    finally:
        Atspi.exit()
        bus.down()
