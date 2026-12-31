# Chat adapters and hooks

[Extension guide](README.md) · [Startup](startup.md)

Chat combines messages from a structured source, a local editor, and status supplied by the adapter. The original CLI keeps its authentication, tools and conversation state. **Adapter** shows the event source, foreground program, send method, loaded hooks and reasons that input is paused. **Copy details** omits the draft and message bodies.

| Starting point | What GladTerm can do |
|---|---|
| A CLI started inside an existing shell | [Shell shortcuts and foreground programs](../agents.md#bash-and-zsh-shortcuts) |
| A fresh managed Claude Code or Codex session | Observe the original TUI's documented events and gate Chat submission using app-specific screen checks |
| A program with its own JSONL or event observer | Map records in [Lua](#write-an-adapter), optionally declare a fixed line prompt |
| A saved ACP notification log | Display updates and copy a draft |
| A trusted ACP stdio server | Start a new [live ACP](#live-acp) session with prompts, cancellation and permission requests |

Opening Chat cannot retroactively install an event source into a running process. Events in a file cannot authorize an action. Use **F6** to inspect the original program, or the diagnostic terminal in ACP mode.

## First adapter without a model

Review [length.chat.lua](../../plugins/length.chat.lua). It starts Bash Readline, counts characters and logs lengths. No entered line is evaluated as a command.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Enter `hello` and press Enter. Look for a reply containing a bold **5**. Press **F6**, type some characters at the original prompt, then return to Chat. Sending should pause. Clear the line on the original screen to resume. To open another local tab, press **Ctrl+Shift+X**, select `length.chat.lua` and choose **Open Chat tab**. Local launch shortcuts are hidden with an explicit `--socket`.

### Offline replay

Keep the adapter installed. This command uses only your test file, the installed mapping and display hooks. It prints JSON with state, paragraphs and groups. It never calls `launch`, connects to a PTY or sends input.

```sh
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

End the final line with a newline. Test deltas followed by a final snapshot, interleaved tool events, outstanding approvals, interrupted turns and mixed session IDs. Replaying a transcript cannot validate screen recognition or submission. Use the [GUI test](../../native-ui/tests/harness.py) for those. Remove the installed example with `./gladterm plugin remove length.chat.lua` when finished.

## Write an adapter

Name the file `NAME.chat.lua` using the [plugin naming rules](README.md#installation-and-recovery). Reserve `claude` and `codex` for their built-in identities. Specify a nonblank single-line `chat.title` up to 48 characters and `chat.program`, the executable basename up to 128 bytes, following the same naming rules.

The following example assumes **your own** program already implements `--events PATH` and emits the illustrated source fields. Change the executable and mapping to its actual API. The [length example](../../plugins/length.chat.lua) is self-contained.

```lua
chat = {title = "My agent", program = "my-agent"}

function launch(ctx)
    return {argv = {"my-agent", "--events", ctx.events}}
end

function handle(row)
    if row.kind == "answer" then
        return {type = "message", session = row.session, id = row.id, text = row.body}
    end
    if row.kind == "heartbeat" then return {type = "skip"} end
    error("Unknown event. Check the original program and update this mapping.")
end
```

Install with `./gladterm plugin install /path/to/NAME.chat.lua` and use `./gladterm run NAME`. The [launch contract](../chat-adapters.md#minimal-interface) includes `ctx.cwd`, `ctx.args`, `ctx.events` and `ctx.plugin_dir`. The mapper runs in its own [restricted Lua](README.md#lua-environment-and-trust) state and receives **one source record** per call. **F5** reloads the mapping and replays the file from its first line. Use a new session for launch or upstream observer changes. Auto-entry needs a controlled local tab and for a Lua TUI can wait for bracketed paste. If the view stays empty, inspect startup or login on the grid.

### Semantic events

Return one flat table per record. Include `type` and a nonempty string `session`. Keep a single session per file. Use nonempty string IDs. Except for message text, values must be nonblank single lines of at most 256 characters without controls or directional overrides. The only exception is `{type = "skip"}` for a known irrelevant row. Preserve event order, keep IDs stable and stop on unknown state. A Rust event producer can serialize [Record and Event](../../native-ui/plugin-api/src/harness.rs) directly, then use `function handle(row) return row end`.

| `type` | Additional fields | Meaning |
|---|---|---|
| `submitted` | Optional `text` | The application observed a user submission. Prefer a marker so the sending tab can supply its local copy. |
| `message.delta` | `id`, `text` | Append a fragment to this assistant message. |
| `message.end` | `id` | Close an existing stream and retain its accumulated text. |
| `message` | `id`, `text` | Complete snapshot, replacing any earlier deltas. Use instead of `message.end`. |
| `tool` | `id`, `name`, `phase` | Update one tool card by ID. Examples include `pending`, `in_progress`, `completed` and `failed`. |
| `permission` | `id` | Add one outstanding permission request. |
| `resolved` | `id` | Resolve the matching request only. |
| `idle`, `busy`, `failed`, `interrupted` | None | Report explicit program state. Only idle with no pending approval can permit submission. |

A Lua adapter source log may contain up to 1 MiB. A Lua result is limited to 256 KiB and cumulative mapped data to 4 MiB. In addition to per-call Lua limits, mapping checks elapsed time before each row, including skipped records. The initial batch gets 1 second and subsequent batches 350 ms. Keep logs small at the producer. Store only necessary fields and avoid user prompts, tool arguments, authentication data and private reasoning. Source logs are plaintext even if the mapper discards fields.

### Choose the input policy

1. **Draft only.** The default for a custom mapper. Enter inserts a newline. Copy the draft, use **F6**, verify the destination and paste manually. Prefer this for full-screen TUIs, hidden input or ambiguous prompts.
2. **Exact line prompt.** For a simple line editor add `chat.prompt = "Text> "` at file scope. Use 1–128 printable ASCII bytes with at least one non-space character and include trailing spaces. Emit `submitted` on actual receipt and `idle` only when ready. The host requires a single printable line of at most 64 KiB, correct foreground process, empty visible prompt and cursor, blank lines below, latest primary grid, bracketed paste, no mouse capture, no pending approval, stable input state and matching event and screen revisions. Confirmation sends one guarded bracketed paste plus Return. The host never retries missing acknowledgments. Inspect the original program first. This cannot detect hidden drafts or make the event file and PTY atomic. Complex screen detectors still require Rust.
3. **Built-in source.** Omit `handle` and `prompt` when specifying `chat.source`. `"acp"` reads one session's existing `session/update` notifications and supports copying a draft. `"claude"` or `"codex"` requires the matching `program` and actual [Claude](../../src/bin/gladterm-claude.rs) or [Codex](../../src/bin/gladterm-codex/events.rs) observer format. The launcher must still supply that data. Manual file binding cannot grant direct send.

### OpenCode with the original TUI

The [Lua launcher and mapper](../../plugins/opencode.chat.lua) uses an [OpenCode server plugin](../../plugins/opencode/index.js) to observe a single session. Review both files. Assuming `config` points to the desktop [config root](README.md#installation-and-recovery) and the destination is new, run the following.

```sh
./gladterm plugin install plugins/opencode.chat.lua
mkdir -p "${config:?}/plugins/opencode"
cp -i plugins/opencode/index.js "$config/plugins/opencode/"
./gladterm run opencode
```

The launcher sets `OPENCODE_CONFIG_CONTENT` for this process and starts a private standalone session. Switching sessions inside OpenCode leaves the Chat binding on the original session. Copy a draft and use **F6** to paste, review and submit in OpenCode. Handle approvals there too. To remove the extension, remove `opencode.chat.lua` through the plugin command and delete the installed companion `index.js`. [Integration example](../../tests/opencode_live.py)

## Managed Claude Code and Codex

Use `./gladterm claude` or `./gladterm codex`. In a local tab, hover over **+** to [choose a destination](../guide/workspace.md#launch-a-tab-or-split) and click **Claude Code** or **Codex**. The shortcuts **Ctrl+Shift+A** and **Ctrl+Shift+D** launch those agents in new tabs. These launches create separate PTYs using the source tab's current directory. For an exact directory pass `--cd DIR` on the command line. The daemon must find the original CLI on its PATH. Complete setup, trust and login in the original UI. Once the host recognizes a ready empty prompt, Chat can open automatically.

- **Claude Code** uses temporary per-session `--settings` command hooks. Assistant content requires `MessageDisplay` and permission to run hooks. The [observer](../../src/bin/gladterm-claude.rs) writes selected events, skipping subagent records. A `UserPromptSubmit` marker indicates receipt by the program. It says nothing about model completion. Chat forwards [commands](../agents.md#native-commands-in-chat) to the original CLI and shows the terminal for interactive choices. Answer questions and permission requests in the [form in Chat](../agents.md#answer-questions-and-permission-requests-in-chat) or in the original program. You can also [stop a turn](../agents.md#stop-a-turn-or-change-the-mode-in-chat) in Chat.
- **Codex** uses a private app-server per session and an observer. The original executable needs Unix socket support for `app-server --listen` and `--remote`. The [adapter](../../native-ui/src/worker/adapters.rs) tracks one main conversation. Changing conversations, disconnection or unexpected ordering can interrupt projection. Start a fresh managed session if the conversation changes. Distinguishing placeholder text from a real draft can require dim style information, which an older daemon may lack.
- **Submission** requires source readiness, foreground identity and app-specific checks of the live grid, cursor, styles and bracketed paste. Press **Enter** or **Send** for a normal prompt, **Shift+Enter** for a line break. Use at most 64 KiB. Chat removes trailing newlines and invisible characters first, but keeps emoji and icon-font symbols. The host checks for conflicts again before writing. Chat never answers an approval by itself. Decide in its form or in the original TUI. A version, theme or mode change can pause sending.
- **Draft conflict.** If the host can read a single visible line with the cursor at its end, **Draft in Terminal** offers **Add to Chat**. This appends the visible text locally, then requests a single **Ctrl+U** in the verified terminal. If the original remains, use **Edit in Terminal** to review and clear it before sending. Multiline or folded text, attachments and hidden values may be impossible to reconstruct.
- **Lifecycle.** Use `--detach` for an ID, then `./gladterm attach ID` to connect.

[Claude GUI test](../../native-ui/tests/claude_chat.py) · [Codex GUI test](../../native-ui/tests/codex_chat.py) · [Screen checks](../../native-ui/src/chat.rs)

## Chat hooks

Install trusted UTF-8 Lua files directly under `chat-hooks/` in the desktop config root. They run in sorted filename order with one state per script per active Chat. The output of one becomes input to the next. To try the examples, review [privacy](../../plugins/chat-hooks/10-privacy.lua) and [language](../../plugins/chat-hooks/20-language.lua), then copy them.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/chat-hooks"
cp -i plugins/chat-hooks/10-privacy.lua plugins/chat-hooks/20-language.lua "$config/chat-hooks/"
```

Press **F5** in each managed Chat. An outgoing draft containing `private@example.com` changes to show `[email]`. A draft containing Han characters gains a request for a Chinese reply. Inspect and confirm the revised text. `PRIVATE:` blocks the draft. These examples replace one literal address and use a rough character heuristic. To disable them move their installed files out of the directory and reload.

```lua
function handle(event)
    if event.harness ~= "length" then return {} end
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove private details and send again."}
    end
    if event.kind == "before_message_display" and event.complete then
        return {text = "**Result**\n" .. event.text}
    end
    return {}
end
```

| `event.kind` | Payload and timing |
|---|---|
| `before_prompt_send` | `text` is the submitted draft. `initial = false` and `complete = true`. Native commands and requests for terminal suggestions also pass through this hook. A rewrite cannot introduce a new command prefix (`!` or `/`). Other rewrites show a new draft for review. The next send runs the whole chain again, so avoid repeated prefixes. Draft-only Chat has no send action. |
| `before_message_display` | `text` is the accumulated assistant body for a changed message, once per batch before Markdown layout. `initial` marks the initial read and `complete` a finished message. Reload reprocesses history. |

The value of `event.harness` names the agent:

- `claude`, `codex`, `opencode` or `agy` (Antigravity) in the built-in Chat of these programs
- the filename without `.chat.lua` for a Chat adapter
- the NAME specified at launch for [live ACP](#live-acp), for example `claude-agent-acp`. From the **+** menu it is the ID of the entry, which is the executable name for a built-in one.

Identical names across modes share hooks: OpenCode is `opencode` in its terminal and over ACP. A hook that protects private text should not check `event.harness` at all, because a list of names misses every agent that you add later.

Return `{}` to keep text, `{text = "..."}` to replace with up to 64 KiB, or `{block = "reason"}` to stop processing. Unknown keys fail. Send errors preserve the draft. On display errors inspect the original screen with F6. Hooks can see incoming and outgoing text. They cannot change tools, permissions or send checks. Screen contents, raw event files and early streaming fragments can still contain private text. [Hook implementation](../../native-ui/src/worker/hooks.rs)

## Live ACP

From a local tab, hover over **+**, right-click **OpenCode** and choose **OpenCode ACP**. You can also find **New OpenCode** in the command palette or run `gladterm cli chat opencode`. Select the [status strip](../agents.md#reading-live-acp-status) for reported model, effort, context, usage and activity. Agent-supplied values are indicators. They cannot authorize a tool.

A local ACP v1 stdio connection starts one new agent session. **F6** shows a read-only diagnostic terminal in this mode. The agent communicates over standard streams and has no interactive TUI in this session. Install and authenticate the chosen program separately. Each program determines supported accounts, models and billing.

| Command | Required executable |
|---|---|
| `./gladterm run opencode --acp` | `opencode acp` |
| `./gladterm run claude --acp` | `claude-agent-acp` |
| `./gladterm run codex --acp` | `codex-acp` |
| `./gladterm run my-agent --acp -- --stdio` | A trusted `my-agent` accepting these arguments |

The launcher searches absolute entries on the caller's PATH. The child inherits the daemon environment. Use `--cd DIR` or `--detach` as needed. Local ACP cannot use `--socket` forwarding. Only run trusted agents with appropriate project permissions.

- Enter sends one nonblank text prompt up to 64 KiB. Shift+Enter inserts a newline. One turn can run at a time. **Stop** requests cancellation and cancels outstanding approvals. Wait for the agent to end the turn.
- Inspect the complete live permission request, command and directory before **Allow once** or **Reject**. Approval needs an unambiguous single-use option and clear details. Rejection uses a single-use rejection when available, otherwise cancellation. Agents can have existing permissions. Replaying a log cannot approve anything.
- **F5** rebuilds the view and hooks. `./gladterm attach ID` can reconnect to a running agent. The private helper socket trusts processes running as the same user. The event file can contain assistant output, tool kinds, IDs, state, errors and one shortened line for each call, such as its command or path. The [managed log](../agents.md#long-conversations-and-search) rotates between turns. If a single turn exhausts the journal, check your work before starting another session.
- The [helper](../../src/bin/gladterm-acp/main.rs) limits protocol lines to 8 MiB and pending permissions to 16. A request that takes more than 44,000 characters to show cannot be approved. Startup has a 90-second timeout. If cancellation goes unconfirmed for 12 seconds the connection closes. Check project state before continuing.
- Continue a [saved conversation](../agents.md#continuing-a-saved-acp-conversation) with `--resume ID` if the agent supports it. Interactive ACP login, images, model selection and client file or terminal requests are outside this implementation. See [protocol tests](../../tests/test_acp.py) and [OpenCode integration](../../tests/opencode_acp.py).
