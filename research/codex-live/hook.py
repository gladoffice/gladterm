"""Reviewed manually with /hooks. Only emit event name and prompt byte count."""

import json
import sys

payload = json.load(sys.stdin)
event = {"event": "hook/" + payload["hook_event_name"], "bytes": len(payload["prompt"].encode())}
with open("/events", "a") as out:
    out.write(json.dumps(event) + "\n")
