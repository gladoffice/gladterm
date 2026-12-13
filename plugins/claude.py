"""One-way view of Claude Code settings hooks for a short demonstration."""

import json
import os


def handle(event):
    if event["kind"] != "screen":
        raise ValueError("Edit prompts in the original terminal.")
    blocks = [
        {"style": "title", "text": "Claude Code"},
        {"style": "label", "text": "READ ONLY     /     F6 for input and permissions"},
    ]
    with open(os.environ["GLADTERM_AGENT_EVENTS"], "rb") as stream:
        raw = stream.read(1024 * 1024 + 1)
    if len(raw) > 1024 * 1024:
        raise ValueError("Long conversation. Continue in Terminal.")
    positions = {}
    for record in raw.split(b"\n")[:-1]:
        data = json.loads(record)
        match data["event"]:
            case "ready":
                blocks.append({"style": "accent", "text": "Session started"})
            case "message":
                msg = data["message_id"]
                if positions.get(msg, 0) != data["index"]:
                    raise ValueError(
                        "Missing or repeated message batch. Check Terminal."
                    )
                positions[msg] = None if data["final"] else data["index"] + 1
                if data["index"] == 0:
                    blocks.append({"style": "label", "text": "ASSISTANT"})
                for line in data["delta"].splitlines():
                    blocks.append({"style": "body", "text": line})
            case "tool":
                blocks.append(
                    {"style": "code", "text": f"{data['name']}   ·   {data['phase']}"}
                )
            case "interrupt":
                blocks.append({"style": "removed", "text": "Interrupted"})
            case "hook":
                blocks.append({"style": "label", "text": data["name"]})
    return {"blocks": blocks, "readonly": True}
