# Add GladTerm Chat to a program

Install a `NAME.chat.lua` file to use the built-in conversation list, Markdown rendering, tool cards, drafts, quotes, history and [Chat hooks](worker.md#add-lua-hooks-to-built-in-chat). You can do this without rebuilding GPUI. The program keeps running in its original PTY. Press **F6** to switch between Chat and Terminal.

| What you have or need | Where to start |
|---|---|
| Only the text on screen | Stay in Terminal until the program exposes a reliable [event source](#minimal-interface). |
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

You can also press **Ctrl+Shift+X** in a local window, select `length.chat.lua` and click **Open Chat tab**. To use the keyboard, move with the arrow keys, press **Space** to select and **Enter** to launch. The new tab gets its own PTY. The process and draft in the original tab stay intact. Windows opened with `--socket` omit the local launch option.

The [OpenCode 2 example](../plugins/opencode/README.md) pairs the original TUI with a server plugin. Available events vary by application. In this example, OpenCode itself loads the companion JavaScript file. You do not need it for daily use, because [OpenCode has built-in Chat](agents.md#opencode-in-chat).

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

- `NAME` is the filename without `.chat.lua`. Use a unique name starting with an ASCII letter or digit.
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

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Compare with the real program

[agent_replay.py](../native-ui/tests/agent_replay.py) holds a conversation with a stock CLI in a real window. A loopback server plays the model. Use it to check a new CLI version.

```bash
native-ui/tests/run.sh native-ui/tests/agent_replay.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/agent_replay.py codex "$(command -v codex)"
```

The six turns contain a repeated question, a successful and a failed read, an approved file and a refused one. The test reads Chat as a screen reader does and compares it with the CLI's own log of the conversation, before and after **F5**:

- The number and order of messages and calls, the text of each message, and the name, target and outcome of each call. Chat leaves out the output of a call, so the test does not compare it.
- Each change of status in Chat and of the service's status: ready, working, waiting for approval and interrupted. Neither may look ready while the model still owes a reply.
- Whether Chat can send while the CLI shows a request, or offers an answer when there is none. The test takes a sample several times a second. It also presses **Enter** with a draft and runs `gladterm agent message` as soon as the request is on screen. Neither may answer the request or send the draft. Before it allows a file, the test checks that Chat names that file and selects the choice for this one time.

The result names the CLI version. CI runs the test with the [pinned versions](../tests/agents/package.json).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

The four Claude Code versions sent the same hooks, so they share one set of recordings, written by hand. A pass says nothing about differences between them. To list the number of events, messages, calls and changes of status that were compared for each program, add `-- --show-output` to the second command.

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event. A separate test also writes the journal byte by byte and cuts it before and after the end of every record. Part of a record never counts.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, keeps a message back although Claude Code shows its empty prompt again, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, done, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Warnings of Codex | — | One line for each that Codex adds to its conversation once a turn has started, such as a refusal by its automatic review |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures | Small previews of pictures that the program read or sent. Those that you pasted only if `claude` was typed in a shell. | Name of the call |
| Long output | Name of the call. Output stays in the program. | Same |
| Line breaks in messages and answers | Kept, as in the program | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. A command such as `/context` shows its output only if `claude` was typed in a shell. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

[Long conversations](../native-ui/tests/long_agents.py) run with the real programs and a local test model. Claude Code 2.1.357 and Codex 0.179.0 each took 300 turns, every third with more than 1,000 lines of output. The test scrolls to the oldest line, copies, searches, cuts a record of Claude Code into pieces and restarts the window while an approval waits.

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
