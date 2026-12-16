# Reading events from the original Claude Code CLI

For everyday use, see [Launch Claude Code in one step](../../docs/agents.md#launching-claude-code-in-one-step). `./gladterm claude` runs a standalone [Rust program](../../src/bin/gladterm-claude.rs) that generates settings for the session, then uses `exec` to hand the PTY to the original CLI. Claude Code starts the same binary as needed to read hook input. Commands contain only fixed arguments and shell-escaped absolute paths. The hooks append filtered data to the session log and send no instructions to standard output. This setup needs no persistent listener, Python, jq, or socat.

## Test automatic session binding

First [build the backend and native client](../../native-ui/README.md#build-and-run). These tests use standalone Claude Code, bubblewrap, and the GPUI Xvfb test environment. They mount only a temporary `HOME`, test directories, system tools, required binaries, and read-only machine policies. They run without signing in or sending requests to a model.

```bash
# Networking is off by default. The test passes --init-only to the original CLI.
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/managed.py
# Optional. Allow the first-run connectivity check and interact only with the theme picker.
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/managed.py --theme
```

The following [tests](managed.py) ran on Linux x86-64 with Claude Code 2.1.346, GPUI, and Mesa software rendering.

| Test | What it verified |
|---|---|
| `test_start_reconnect_and_quote` | The original CLI emitted `SessionStart`. Pressing F6 allowed the test to select and copy the startup status, which remained available after reconnecting. The test then passed a locally constructed `MessageDisplay` event to the generated command to check Chinese text, emoji, an empty final batch, copying a whole card, quoting, and independent drafts. Closing the session removed its files. |
| `test_user_hooks_and_separate_projects` | Two projects started concurrently with `--detach`. A separate `SessionStart` hook in the temporary user settings recorded both working directories. The settings stayed unchanged and the two GladTerm logs had distinct session IDs. |
| `test_theme` | The test started the original interactive CLI, changed the highlighted theme, pressed F6 to open the event view, and typed a local draft. Back on the original screen, the test verified that the CLI had received no draft text and that the arrow keys still moved the selection back to Auto. With networking disabled, the first-run connectivity check exits before the theme picker opens. |

These tests exclude signed-in conversations, real tool calls, and permission prompts. A startup record confirms only that a callback arrived. The input field may still be unavailable. Hooks provide no history replay. Never retry automatically or assume the original program has stopped because a card is missing.

## Display hook overhead

[MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) blocks terminal display until the hook returns. The [comparison script](hook_cost.py) fed both the original experimental command and the new command the same 528 bytes of Chinese, English, and emoji. It pinned them to logical CPUs 14 and 15, warmed up each command five times, then timed 100 runs each, alternating which ran first and comparing the outputs record by record. Adjust the CPU numbers for your machine. The comparison requires jq, socat, and Python.

```bash
taskset -c 14,15 /usr/bin/python3 -I -B research/claude-live/hook_cost.py
```

| Command run through Bash | Median | P95 |
|---|---:|---:|
| jq and socat forwarding to a persistent Python listener | 14.255 ms | 19.857 ms |
| Rust command hook writing directly to a file | 5.634 ms | 7.835 ms |

Timing starts when the test launches Bash and ends when the command exits. It includes process creation, input transfer, and waiting for exit. The original listener may finish writing to disk later. Figures exclude Claude Code scheduling, inference, and GUI rendering. Each short-lived command still incurs startup overhead. The cumulative delay for a long response remains unmeasured.

## Early Mod and standalone listener

The [Mod](draft-bridge/hooks/register.ts) receives [official events](https://code.claude.com/docs/en/plugins/mods/overview) inside the original CLI launched by the user. The viewer can request a single draft snapshot or a single insertion at the current cursor. The plugin never writes to the PTY, submits input, answers approvals, changes requests or models, or collects credentials. As the user types, it sends only the draft length and cursor position. It also forwards displayed assistant text to the local viewer. **That text may contain sensitive user information.**

[Anthropic's gateway documentation](https://code.claude.com/docs/en/llm-gateway) explicitly excludes routing Claude Code to non-Claude models through a gateway. The [Ollama integration guide](https://docs.ollama.com/integrations/claude-code) describes a third-party approach. The automated tests here use neither a model connection nor a user account. Live responses, interactive editing, and observation of real tool execution remain unverified.

## Reproduce the isolated tests

Run from the repository root on Linux. You need a standalone Claude Code executable on `PATH`, bubblewrap with user namespaces enabled, Python 3, socat, and jq under `/usr/bin`, and `/bin/bash`.

Each run uses system programs and fresh temporary directories. The CLI environment contains only a new `HOME`, path, locale, terminal type, private socket, and flags to disable nonessential traffic. `bwrap --unshare-all` isolates the process from external networks. If present, the system-wide `/etc/claude-code` mounts read-only. The tests run without signing in, handling approvals, invoking tools, or writing to user settings.

```sh
/usr/bin/python3 -I -B research/claude-live/probe.py
# The window test also requires a GladTerm build and the Xvfb test environment.
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/gui.py
```

All three tests passed on Ubuntu 26.04 with Claude Code 2.1.346, Python 3.14.4, bubblewrap 0.11.1, socat 1.8.1.1, and jq 1.8.1. Processes ran on logical CPUs 14 and 15. Two tests launched the CLI and one exercised the forwarding command in isolation.

| [Test](probe.py) | Actions and observations |
| --- | --- |
| `test_viewer_cannot_insert_without_a_composer` | `--init-only` loaded the local Mod. A test-only `SessionStart` command waited 3 seconds to give the viewer time to act. After `ready`, a read returned empty text and cursor 0. Inserting `A中😀` into the main input field returned `no_composer`. An unknown operation returned `error`. The round trips took 16.17, 15.47, and 6.10 ms respectively, one sample each including local transport and Mod execution. |
| `test_viewer_receives_session_start_without_a_mod` | The same CLI loaded only the temporary settings. Its `SessionStart` command reported `ready` and `settings=true` to the viewer. |
| `test_observer_sends_empty_final_and_omits_tool_data` | The generated shell command processed 11 local samples. It preserved multibyte text, line breaks, and an empty final batch. It omitted tool arguments, results, directories, and the full reply in stop events. Standard output stayed empty. From launch through exit and reading the socket, the median was 28.37 ms and the maximum was 31.89 ms. CPU frequency was about 600 MHz before and after the test. The CLI never ran, so these timings cannot predict total display latency. |

The original `claude plugin validate` passed locally. Marketplace review is separate. The example uses the [project license](../../LICENSE) and has no marketplace icon. Strict type checking passed with the [2.1.346 declarations](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts) and TypeScript 5.9.3. Follow the [earlier temporary installation steps](../harness/README.md), changing the file to check to `research/claude-live/draft-bridge/hooks/register.ts`.

The [window test](gui.py) used the original `--init-only` invocation to trigger the settings hook. It selected and copied the two lines “Claude Code” and “Session started” in GPUI. Once the CLI exited, Bash resumed in the same PTY. The test checked that no input had slipped through in read-only mode and that commands worked after switching back. It covers only the real startup event. See the [window screenshot](../../docs/images/native-events-claude.png).

## Connect to the same terminal process

Before starting each PTY, create an `AF_UNIX` `SOCK_STREAM` listener in its own temporary directory with mode `0700`. Set `GLADTERM_CLAUDE_SOCKET` for that CLI child to the absolute socket path. Use only ASCII letters, digits, slashes, dots, underscores, and hyphens. Close connections and remove the directory on exit. Other processes running as the same user may still reach the socket. Never rely on it for identity or approvals. Use it only with a viewer the user has reviewed and explicitly chosen.

- **Interactive mode.** Add `--plugin-dir /absolute/path/research/claude-live/draft-bridge` to the original CLI command. The Mod starts socat through the [official subprocess API](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L5163-L5212) to maintain a bidirectional connection to the viewer. The original process retains control of the CLI, session, and permission decisions.
- **Observe events only.** If the user opts in and [administrative policy](https://code.claude.com/docs/en/plugins/mods/admin) allows it, run `python3 -I -B research/claude-live/settings.py` separately. Save standard output as `settings.json` in the temporary directory and add `--settings /absolute/path/settings.json` to the original CLI command. A short-lived command opens and closes a fresh connection for each event. This mode cannot send draft commands. Enabling it alongside the Mod would duplicate some events.

Hooks send one UTF-8 JSON object per line over the socket. Split on newlines, as a single read may contain a partial line or several lines. For GPUI, [listen.py](listen.py) writes incoming messages in plain text to the `events` file in the specified temporary directory. Remove the directory after testing. Settings hooks also include `session_id` in the events below so Reader can detect messages from another session. Render received content as plain text. Never interpret it as commands, terminal control sequences, or button actions.

| Direction | Format and meaning |
| --- | --- |
| Mod → viewer | `{"event":"ready"}` confirms the connection. Observation-only mode includes `"settings":true`. The input field may still be unavailable. |
| Viewer → Mod | Send `{"op":"read"}` only when the user clicks to read. A snapshot looks like `{"event":"read","text":"A中😀","cursor":4}`. Empty text and 0 can also mean no input field is bound yet. |
| Viewer → Mod | Send `{"op":"insert","text":"some text"}` only when the user clicks to insert. Insertion uses the cursor position at execution time. The response is `{"event":"insert","isFilled":true}` or has `isFilled` set to `false`. Failures may include `refusal`. Unknown operations return `event=error`. |
| Mod → viewer | `edit` and `change` include `length` and `cursor` in UTF-16 code units. `change` also includes an `origin` such as `history`. Edits may arrive in batches. Moving the cursor alone may produce no event. |
| Both modes → viewer | `message` carries only `message_id`, `index`, `delta`, and `final`. Update the display by message and batch. Even an empty final batch ends the message. A `tool` event contains only `name` and `phase`. Phases include `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionRequest`, and `PermissionDenied`. Concurrent calls with the same name cannot be paired. |
| Both modes → viewer | `interrupt` includes a `reason`. The Mod also reports `stop` when the user presses Stop and `turn` with a `reason` when the main turn ends. Observation-only mode reports `hook` with `name=Stop` or `StopFailure` when the corresponding hook fires. Never infer permission state from these events. |

Send one draft command at a time. On [`dialog`, `no_composer`, `unanswered`, or an unknown refusal](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L13610-L13644), or if the connection drops, keep the local text and ask the user to check the original input field. An unanswered request may already have inserted the text. Never retry, submit automatically, or send keystrokes to fill in missing text. Leave ownership checks, authorization, permission choices, and cancellation to the original window.

[MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) batches complete lines and blocks display until the hook returns. It carries assistant text only, so a tool-only turn may produce no such event. The Mod forwards observations asynchronously and returns the original hook chain's result. Observation-only mode launches a command per batch, adding latency to display. Neither mode replays history. If events are missing, rely on the original screen.
