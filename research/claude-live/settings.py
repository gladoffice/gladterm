"""Generate temporary Claude settings. Each command sends one projection to the viewer."""

import json
import shlex

PROJECTIONS = {
    "SessionStart": '{event:"ready", settings:true}',
    "MessageDisplay": '{event:"message", message_id, index, delta, final}',
    "Interrupt": '{event:"interrupt", reason}',
    "Stop": '{event:"hook", name:.hook_event_name}',
    "StopFailure": '{event:"hook", name:.hook_event_name}',
}
for tool in ("PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"):
    PROJECTIONS[tool] = '{event:"tool", name:.tool_name, phase:.hook_event_name}'


def hook(projection):
    projection += " + {session_id}"
    # socat parses options in its address. Limit that argument to a simple Unix path.
    command = (
        '[[ "$GLADTERM_CLAUDE_SOCKET" =~ ^/[a-zA-Z0-9._/-]+$ ]] && '
        f'/usr/bin/jq -ecM {shlex.quote(projection)} | '
        '/usr/bin/socat -u - "UNIX-CONNECT:$GLADTERM_CLAUDE_SOCKET"'
    )
    command = shlex.join(["/bin/bash", "-o", "pipefail", "-c", command])
    return [{"hooks": [{"type": "command", "command": command, "timeout": 2}]}]


if __name__ == "__main__":
    print(json.dumps({"hooks": {name: hook(expr) for name, expr in PROJECTIONS.items()}}))
