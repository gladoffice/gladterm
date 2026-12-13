# Draft Bridge

This local Claude Code mod forwards editing metadata, displayed assistant lines, tool names and turn events to a trusted local viewer. It sends draft contents only on a read request. Insertion uses the original prompt's caret. The bridge never presses a key, submits a prompt, or answers a permission request. Anyone controlling the viewer can read and change the draft.

Review the source, then use an absolute private Unix socket path in GLADTERM_CLAUDE_SOCKET with /usr/bin/socat installed. The viewer must listen before launching Claude Code with --plugin-dir pointing here. See the parent directory for the protocol and the network-isolated test.
