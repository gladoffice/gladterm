# GladTerm MCP server

Use an MCP client to inspect local GladTerm windows. You can also let a trusted client focus and rearrange existing panes in **one** window. Start the server on the desktop host as the user running GladTerm. It communicates over standard input and output and opens no network port.

Layout actions require a local-only window. Use explicit local pane IDs in a mixed SSH window.

## Connect a client

If your client uses `mcpServers`, add this entry to its configuration. Replace `gladterm` with the absolute path to the executable if the client cannot find it on its PATH.

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

Ask the client to list windows and show the active pane in each. The default configuration exposes one read-only tool. To check the result directly from a checkout, open a GladTerm window and run the following command in another terminal.

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

Read `result.structuredContent.windows` in reply 3. Each `window` is a numeric ID for a local workspace. Two workspaces in the same process have distinct IDs. Each entry in `panes` reports a window-local `pane` ID, current one-based `tab` position (or `null` outside a tab), `active`, `watching`, `rows` and `cols`. The same JSON is available as text for clients that only display `content`. Treat window and pane IDs as temporary. Refresh the list after rearranging tabs.

## Grant layout access

Replace `12345` with a current window ID and restart the MCP server through your client.

| Server arguments | Access |
| --- | --- |
| `["mcp"]` | Read metadata for all local windows |
| `["mcp","--window","12345"]` | Read metadata for this window only |
| `["mcp","--window","12345","--layout"]` | Read metadata and adjust layout in this window only |

The client cannot change scope in a tool call. Look up the current ID after reopening a window. The same number may be reused after a process exits. **Focus changes affect where your next keystroke goes.** Enable client-side confirmation if a person will be typing in the same window. Layout changes can resize a running TUI.

| Tool | Example arguments | Effect |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | Return the metadata above |
| `gladterm_activate_pane` | `{"pane":3}` | Focus the listed pane |
| `gladterm_activate_tab` | `{"tab":2}` | Select the second tab |
| `gladterm_layout` | `{"action":"pane.balance"}` | Restore even splits in the active tab |

Only the first tool is available without `--layout`. The layout tool takes one action from the following list.

| Purpose | Actions |
| --- | --- |
| Switch tabs | `tab.next`, `tab.previous`, `tab.last` |
| Reorder tabs | `tab.move_left`, `tab.move_right` |
| Focus panes | `pane.next`, `pane.left`, `pane.right`, `pane.up`, `pane.down` |
| Resize panes | `pane.widen`, `pane.narrow`, `pane.taller`, `pane.shorter`, `pane.zoom`, `pane.balance` |
| Rearrange panes | `pane.rotate`, `pane.to_tab` (move the existing pane to its own tab) |

No tool exposes titles, terminal text, service instance IDs, session IDs or clipboard contents. No tool starts a PTY, runs a shell command, sends input or approves a prompt. These restrictions apply to this MCP server. An agent that can run commands in a shell can use the [command line](cli.md) instead, where the [permissions of agents](cli.md#permissions-of-agents) apply. They also cover agents that start this server.

## Protocol and troubleshooting

- The [stdio transport](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio) accepts one UTF-8 JSON-RPC 2.0 message per line, up to 1 MiB including the newline. Oversized lines are discarded through the next newline. Close stdin to stop the server. Calls run sequentially. Notifications receive no reply and cannot trigger actions. Cancellation cannot undo an action already sent to a window.
- [Per-request clients](https://modelcontextprotocol.io/specification/2026-07-28/basic/index) can use [server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), `ping`, `tools/list` and `tools/call`. Include `"io.modelcontextprotocol/protocolVersion":"2026-07-28"` and `"io.modelcontextprotocol/clientCapabilities":{}` in `params._meta` on each request. An unsupported version returns `-32022`.
- [Handshake clients](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle) can negotiate `2025-11-25`, `2025-06-18` or `2025-03-26` using `initialize`, then send `notifications/initialized`, as in the example.
- For an unknown tool (`-32602`), check `tools/list` and the launch flags. For `result.isError: true`, check the arguments against the tool schema and inspect the window again. Some actions require multiple panes or tabs. Avoid blindly retrying a failed call, especially a toggle or rotation.
