"""Read-only projection of the private, short-lived codex-live experiment."""

import json
import os

LIMIT = 1024 * 1024


def block(style, text):
    return {"text": text, "style": style}


def project(events):
    status = "Waiting for a turn"
    items = []
    current = ""
    streaming = False
    for data in events:
        event = data["event"]
        if event == "turn/started" or (
            event == "observer/ready" and data.get("status") == "active"
        ):
            items.clear()
            current = ""
            streaming = False
            status = "Working"
        elif event == "item/started" and data["item"] == "agentMessage":
            current = ""
            streaming = True
            status = "Writing"
        elif event == "item/agentMessage/delta":
            current += data["text"]
            streaming = True
            status = "Writing"
        elif event == "item/completed" and data["item"] == "agentMessage":
            # The complete item supersedes its deltas. A late attachment may
            # have seen only a suffix, or none of those deltas at all.
            items.append(data["text"])
            streaming = False
            current = ""
        elif event.endswith("/requestApproval"):
            status = "Check permissions in Terminal"
        elif event == "serverRequest/resolved":
            status = "Working"
        elif event == "turn/completed":
            status = {
                "completed": "Completed",
                "interrupted": "Interrupted",
                "failed": "Failed",
            }.get(data["status"], "Check Terminal")
        elif event == "observer/error":
            raise ValueError("Observer disconnected. Continue in Terminal.")
        elif event == "error":
            status = "Check Terminal"

    blocks = [
        block("title", "Codex"),
        block("accent" if status == "Completed" else "code", status),
        block("label", "ASSISTANT"),
    ]
    if streaming and current:
        items.append(current)
    for item in items:
        blocks.extend(block("body", line) for line in item.splitlines())
    if not items:
        blocks.append(block("body", "No response text received yet."))
    blocks.extend(
        [
            block("label", "READ ONLY"),
            block(
                "body",
                "Use F6 for input, permissions and cancellation in the original terminal.",
            ),
        ]
    )
    return {"readonly": True, "blocks": blocks}


def handle(event):
    if event["kind"] != "screen":
        raise ValueError("Use Terminal to edit the prompt.")
    with open(os.environ["GLADTERM_AGENT_EVENTS"], "rb") as stream:
        raw = stream.read(LIMIT + 1)
    if len(raw) > LIMIT:
        raise ValueError("Long conversation. Continue in Terminal.")
    # Only complete records, including after a reload mid-write.
    return project(json.loads(line) for line in raw.split(b"\n")[:-1])
