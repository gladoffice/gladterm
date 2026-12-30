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

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay:: -- --show-output)
python3 -m unittest discover -s native-ui/tests -p test_chat_capture.py
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

The [version table](../native-ui/src/worker/replay_versions.rs) from `replay_accuracy_by_cli_version` counts the prompts and replies in the final conversation of each case. Each row also reports missing and extra messages, text differences, calls and results, status changes, and false permissions to send or offer a form. Each original case counts once per applicable version. The four newer Claude Code versions share the same hook fixtures and use the 2.1.353 screen strips. Only the captured rejection is available for 2.1.353. Codex includes both the capture and the hand-written cases.

The test compares reply IDs and exact text at every complete record, including partial replies. Managed journals omit the user's words, so the test checks submission markers there and actual prompt text in the Claude transcript. It checks each numbered tool's name and outcome and the lines under folded summaries. Results include failures reported only in that transcript. A request interrupted before a result can leave a call without one. Private command output stays out of the samples.

The [expected status](../shared/replay_state.rs) comes from each CLI input and the recorded observations. A successful turn counts as done even though it shares the idle badge. Sessions must publish its completion notice at the right record. The test counts changes after the first status in each case and checks the order, including approval, interruption and failure.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event. The file tests append one byte at a time, read the same offset again and reopen successively shorter journals, both before and after each newline. They keep old request details available while changing the journal. Claude transcript reads also split UTF-8 characters and JSON escapes.
- The [terminal test](../src/agents/tests.rs) redraws the recorded rows with standard cursor and style sequences and splits them inside the sequences and UTF-8 characters. The original captures contain styled cells only.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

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
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, the timing of a live redraw, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
