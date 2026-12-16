# Add GladTerm Chat to a program

On Linux, install a `NAME.chat.lua` file to use the built-in conversation list, Markdown rendering, tool cards, drafts, quotes, history and [Chat hooks](worker.md#add-lua-hooks-to-built-in-chat). You can do this without rebuilding GPUI. The program keeps running in its original PTY. Press **F6** to switch between Chat and Terminal.

| What you have or need | Where to start |
|---|---|
| Only the text on screen | Use [`PROGRAM.auto.lua`](worker.md#select-an-adapter-by-foreground-program) to build a view from the screen. |
| Custom cards, draft templates or a review step before pasting | Write a [`NAME.adapter.lua`](worker.md#write-a-launch-adapter) file. |
| A separate event source for each session and a ready-made conversation view | Use `NAME.chat.lua` as described below. |
| Changes to prompts or replies in an existing Chat | Use [send and display hooks](worker.md#add-lua-hooks-to-built-in-chat). |

If the program already provides a working ACP v1 server, you can [start a two-way ACP session](agents.md#two-way-acp) without a Lua adapter. The `source = "acp"` option below only reads notifications from an existing file.

## Try Chat without a model

Review [length.chat.lua](../plugins/length.chat.lua), then run these commands from the repository root.

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

Type `hello` in the composer and press **Enter**. The example uses Bash Readline to read a line and count its characters. The reply shows **5** in bold. Press **F6**, type a few characters in Terminal and press **F6** again. Chat pauses sending until you return to Terminal and clear the line. The example never runs your input as a command.

You can also press **Ctrl+Shift+P** in a local window, select `length.chat.lua` and click **Open Chat tab**. To use the keyboard, move with the arrow keys, press **Space** to select and **Enter** to launch. The new tab gets its own PTY. The process and draft in the original tab stay intact. Windows opened with `--socket` omit the local launch option.

The [OpenCode 2 example](../plugins/opencode/README.md) pairs the original TUI with a server plugin. Available events vary by application. In this example, OpenCode itself loads the companion JavaScript file.

## Minimal interface

This example assumes the program accepts `--events FILE` and appends UTF-8 JSONL records to that file. Adjust the arguments and event mapping to match your CLI. If the program lacks an event interface, find another reliable public data source.

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

- `NAME` is the filename without `.chat.lua`. Start with an ASCII letter or digit. You can also use periods, underscores and hyphens after the first character. GladTerm reserves `claude` and `codex` for built-in hook IDs. Choose a name distinct from any installed `NAME.adapter.lua`.
- `launch(ctx)` runs once in a new PTY. It can read `ctx.cwd`, `ctx.args`, `ctx.events` and `ctx.plugin_dir`. Return a nonempty argument array `argv` and, optionally, a table `env` of environment variable names and string values. The launcher runs the program directly from the argument array. **It can run commands with your permissions. Install only code you trust.**
- `handle(row)` runs on a separate worker thread. Return one event or `{type="skip"}` for each source record. Skip only records you know are irrelevant. Never infer approvals or idle status from display text. If your adapter controls sending and encounters an unknown state, return a `busy` event or call `error("…")`.
- **F5** reloads the installed copy, creates a fresh Lua state and replays the file from the first line. Use the same deterministic mapping for history and live updates. Switching to Terminal releases the worker thread. Start a new session after changing the launch command or the program's event observer.
- GladTerm installs plugins in `${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`. Run `gladterm plugin remove NAME.chat.lua` to remove the local copy. Open views release it the next time you switch views or reload. **Starting the program by name in a regular shell does not set up an event source.**

## Events

Return a flat table. Every record except `skip` needs nonempty strings for `session` and `type`. Keep each event file limited to a single session. IDs must also be nonempty strings. A Rust program can serialize [`Record` and `Event`](../native-ui/plugin-api/src/harness.rs) and pass each row through Lua with `function handle(row) return row end`.

| `type` | Other fields | Effect |
|---|---|---|
| `submitted` | Optional `text` | Confirms that the program received one user submission. By default, record only the marker. GladTerm fills in the text sent from this tab. |
| `message.delta` | `id`, `text` | Appends text to the message with this ID. |
| `message.end` | `id` | Finishes a streamed message and keeps the accumulated text. |
| `message` | `id`, `text` | Supplies the full final message, either on its own or replacing earlier deltas. Finish a stream with either `message` or `message.end`. |
| `tool` | `id`, `name`, `phase` | Updates the same tool call in place. Valid phases are `pending`, `in_progress`, `completed` and `failed`. |
| `permission`, `resolved` | `id` | Opens or resolves a permission request. GladTerm tracks concurrent requests by ID. |
| `idle`, `busy`, `failed`, `interrupted` | None | Updates the program state. Sending requires an explicit `idle` event and no pending permission requests. |

Keep tool arguments, credentials, reasoning and verbatim user input out of event files by default. The raw log exists in plaintext before Lua processes it. The service removes the temporary directory when the session closes.

Each Lua adapter source log can hold up to 1 MiB. A single Lua return table can be up to 256 KiB and the mapped data can total up to 4 MiB. If you hit a limit, continue in Terminal. See the [worker documentation](worker.md#add-lua-hooks-to-built-in-chat) for limits on individual Lua calls. Before processing each new record, the worker checks the time left in the batch. Initial replay gets 1 second and live updates get 350 ms per batch.

## Input options

1. **Drafts only.** Set just `title` and `program`. **Enter** inserts a newline. Copy the draft, press **F6**, check the original prompt and paste. Viewing Chat and switching views leave PTY input untouched.
2. **Fixed single-line prompt.** Add `chat.prompt`, for example `"Text> "`. Use this only for programs that read one line at a time, enable bracketed paste and have a fixed prompt. The prompt must be 1–128 bytes of printable ASCII. Include every trailing space. Emit `submitted` for each accepted input and `idle` when the work finishes. If confirmation is missing, GladTerm keeps the draft and skips retries. Check Terminal before sending again.
3. **Built-in event formats.** Set `source = "acp"` in `chat` to read ACP `session/update` notifications for one session. This gives you copy-only drafts and opens no two-way ACP connection. For `source = "claude"` or `source = "codex"`, the program name must match the source and the file must follow the format of GladTerm's [Claude](../src/bin/gladterm-claude.rs) or [Codex](../src/bin/gladterm-codex/events.rs) observer. Omit `prompt` for all three formats. None requires `handle`. The launcher must still provide the event source, and the CLI must support the relevant protocol.

Chat can open automatically in a local tab where you have control. A Lua adapter tries to switch once the application enables bracketed paste. Press **F6** if the view stays in Terminal. If Chat is blank, press **F6** to check for sign-in prompts, trust requests or CLI errors. Only an installed Chat adapter that GladTerm binds automatically can request direct sending. Manually attaching a log grants no input access.

For a fixed prompt, GladTerm checks the foreground program, active window, editing and input method state, empty prompt line and cursor position on the original grid, blank lines below it, and the event file and screen revisions. Sending pauses for full-screen mode, mouse capture, line breaks or an unidentified program. If a send hook rewrites the text, review and confirm it again. GladTerm combines the bracketed paste and **Enter** into one guarded write.

These checks cannot detect state the program hides from both the screen and the event stream. The PTY write and log update can still occur separately. Avoid generic prompt matching for programs with hidden drafts, approval dialogs that look like ordinary prompts or multiple input modes. New cursor and style detectors for complex TUIs still require Rust.

## Offline replay

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

The command reads the installed Chat plugin and current display hooks, then prints the state, paragraphs and groups as JSON. It skips `launch`, opens no window or PTY connection and sends no input. End the last line of the test file with a newline.

Use replay to check messages, tool updates and permission state. Test foreground process detection, screen recognition and input in a real terminal. See the [GUI test](../native-ui/tests/harness.py).
