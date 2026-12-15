# Observing events from the same turn in the original Codex TUI

**The TUI and observer must share the same app-server from startup.** The original Codex TUI receives keystrokes in a real PTY. A second connection uses the official protocol to subscribe to that session. Switching to the reading view requires no additional inference. Users still edit, submit, cancel, and handle permissions on the original screen. The experiment does not show how to subscribe to events from an arbitrary standalone TUI that is already running.

## Test draft handoff offline

The [window test](draft.py) requires a built backend and native client, standalone Codex, bubblewrap, and the Xvfb test dependencies. It runs without Node, an inference service, or an account. Run from the repository root.

```bash
native-ui/tests/run.sh research/codex-live/draft.py "$(command -v codex)"
```

The test backend and Bash run together in a separate namespace so the backend can observe process groups and executables. The test starts `codex --no-daemon` with only the specified executable and temporary configuration mounted for Codex. With only the binary mounted, the default launch reports an incomplete local package. The test uses the foreground mode suggested by the CLI. Networking stays off. The test submits no prompts and loads no personal projects or credentials.

The test first checks that the local draft stays out of the original input field. It then uses the mouse to review and paste two lines of Chinese and English, returns to the TUI to append text, and verifies that copying a second draft leaves the edited input intact. A startup animation canceled the first review as expected. The test clicked again once the screen settled. The application never retries on a timer. See the [walkthrough and screenshots](../../docs/agents.md#handing-a-draft-to-the-original-app).

A second window test loads locally constructed events over a real, empty Codex prompt. An approval request hides the review action. Enter adds a line break only to the draft. The review action returns when the next turn finishes normally. If the original input field already contains text, copying remains the only option. The test involved no live model permission request.

## Reproduce the experiment in isolation

Run from the repository root on Linux x86-64 with unprivileged user namespaces enabled. Install Python 3, socat, and bubblewrap in system paths and put a standalone Codex binary and Node 24 on `PATH`. The automated probe also requires tmux. The tested versions were Codex CLI 0.177.4, Node 24.21.0, Python 3.14.4, tmux 3.6, bubblewrap 0.11.1, and socat 1.8.1.1.

1. In another terminal, follow the [local model instructions](../inference/README.md) to start llama.cpp with Qwen3 0.6B. The initial download requires internet access. Replace `38111` below with the loopback port in the server log. Use only the temporary key generated for this server run.
2. Run the automated probe. It starts a private tmux server, discards a draft, sends two fixed prompts containing no sensitive information, interrupts the second turn with Esc, and cleans up its temporary directory. The script installs no hooks and leaves approvals untouched. For each prompt it uses bracketed paste, waits for the full draft to appear in the TUI, then presses Enter separately. A timeout reports an error without resending the prompt.

```sh
/usr/bin/python3 -I -B research/codex-live/probe.py 38111
```

For a manual run, type the same two prompts in the original TUI. The example below prints the JSONL file after exit. By default the log contains only events, statuses, types, and byte counts. **Use `--include-text` only with nonsensitive examples.** It records assistant output in plain text, which may include user input repeated by the model.

```sh
(
  d=$(mktemp -d)
  trap 'rm -r "$d"' EXIT
  /usr/bin/python3 -I -B research/codex-live/run.py \
    --port 38111 --key-file "$PWD/target/inference/api-key" \
    --events "$d/events.jsonl" --include-text
  cat "$d/events.jsonl"
)
```

### Test automatic startup and reconnection in GladTerm

First [build the native client](../../native-ui/README.md). Both window tests use a dedicated Xvfb instance, a temporary `HOME`, and a bubblewrap environment without external network access. Pass the path to the actual Codex executable. The first test needs no model. It covers startup, typing in the original TUI, drafts, window reconnection, two concurrent sessions, and cleanup. The second requires the inference service started earlier and socat. Substitute the actual port. Both use the [Rust launcher](../../src/bin/gladterm-codex) and [GPUI adapter](../../native-ui/src/agent.rs) and run without Node.

```sh
native-ui/tests/run.sh research/codex-live/managed.py --codex "$(command -v codex)"
native-ui/tests/run.sh research/codex-live/gui.py \
  --port 38111 --key-file "$PWD/target/inference/api-key" \
  --codex "$(command -v codex)"
```

Each `gladterm codex` invocation starts a separate `codex app-server --listen unix://PATH`. The original `codex --remote unix://PATH` runs in the foreground process group. The observer waits for activity notifications on a new connection. It calls `thread/read` only for threads named in those notifications, with historical turns disabled.

The first run revealed a second, temporary thread in the same TUI window. Both threads had identical source fields. The observer now filters out temporary and child threads using `ephemeral` and the parent thread ID. It calls `thread/resume` to subscribe to the first persistent main conversation and stops if another becomes active, keeping replies from different conversations separate. Testing covered only local use and excluded approvals with a real account. You can also [run the separate TCP and Node experiment manually](../../docs/agents.md#the-original-codex-cli).

The [window test](../../docs/agents.md) received 14 deltas. The final message matched the original screen and the text copied from the card before and after reload. The test then opened Draft, quoted the reply, typed a follow-up, reviewed and pasted it on the original screen, and appended more text. After closing the client and reconnecting with `attach`, the unsent text remained in the original input field. Pressing F6 allowed the same reply to be copied again. No second-turn events appeared.

An observer that subscribes late may see only the tail of the reply. The test checks the thread, turn, and item IDs of message deltas against the completed item. It also checks that the visible deltas concatenate to a suffix of the full item.

The [offline test](managed.py) pressed Esc while Codex was waiting for the network, started a new conversation with `/new`, and submitted a second prompt. The log showed one successful subscription and ended with `observer/changed`. Pressing F6 to view events suspended input. Clicking the original screen resumed editing. This test verified isolation when switching threads. Neither prompt received a model response.

CPU load was high during testing. The local service exited early on the first run, and Codex reported a failed turn with no completed item. Subsequent runs used three threads, one slot, and a context size of 16,384. The repository's server script still uses two slots. To reproduce the single-slot configuration, run the following from the repository root in place of step 1. Choose available CPU cores and use the port from the startup log.

```bash
(
  set -e
  mkdir -p target
  d=$(mktemp -d "$PWD/target/local-model.XXXXXXXX")
  trap 'rm -r "${d:?}"' EXIT
  sed -e 's/--threads 2 --threads-batch 2/--threads 3 --threads-batch 3/' \
      -e 's/--parallel 2 --ctx-size 65536/--parallel 1 --ctx-size 16384/' \
      research/inference/serve.sh > "$d/serve.sh"
  taskset -c 0,4,8 bash "$d/serve.sh"
)
```

## Test ACP separately

The [experimental client](acp.py) starts a separate `codex-acp` process, initializes [ACP v1](https://agentclientprotocol.com/protocol/v1/prompt-turn), creates a session, and submits the same fixed question as the TUI. It keeps only text notifications received after submission. It exits immediately if asked to perform an action or handle authorization. The agent runs in its own Linux namespace and can reach the test service only through the local model bridge. **Never use login credentials as the test key.**

On Linux x86-64, npm provides the binary used in this test. Review [the project](https://github.com/zed-industries/codex-acp) before running it. Extract the binary only into a temporary directory. The commands below use the running local model. Substitute the actual port.

```bash
(
  set -e
  d=$(mktemp -d)
  trap 'rm -r "${d:?}"' EXIT
  (cd "$d" && npm pack --ignore-scripts --silent @zed-industries/codex-acp-linux-x64@0.16.0 &&
    tar -xzf ./*.tgz package/bin/codex-acp && chmod u+x package/bin/codex-acp)
  timeout 620 /usr/bin/python3 -I -B research/codex-live/acp.py \
    --port 38111 --key-file "$PWD/target/inference/api-key" \
    --agent "$d/package/bin/codex-acp" --events "$d/answer.jsonl"
  native-ui/tests/run.sh research/codex-live/acp_gui.py "$d/answer.jsonl"
)
```

The first configuration reused `agents.enabled = false` from the Codex CLI. Version 0.16.0 failed to load it, so the experimental client dropped the setting. The second run completed the handshake and created a session but received only a model metadata warning within 180 seconds. With the single-slot configuration above and a longer deadline, the client received `end_turn`. The local server logged about 149 seconds of inference.

The client received one metadata warning and 14 reply chunks, all without message IDs. The warning was excluded from the model's answer. The window test replayed the completed file over a separate Bash session and [copied all 15 chunks verbatim](../../docs/images/native-events-acp.png). Pressing F6 returned to an unchanged terminal screen. This test covered text delivery only. Live ACP session control, user permissions, and recovery remain untested.

## Early tmux experiment

| Action | PTY display | Observer result |
| --- | --- | --- |
| Paste two lines, `草稿\u0020A中😀` (`U+0020` denotes a literal space) and `line two`. Shrink from 110×35 to 55×20, delete the last letter, restore the size, and press Ctrl+C. | Both lines stayed visible. The second became `line tw`. Clearing the draft restored the prompt. | 0 records. The observer could not read the unsubmitted draft. |
| `Name three colors in one short sentence. /no_think` | One complete sentence. | First batch at 0.86 s, completion at 10.38 s. The 15 deltas totaled 64 B. Their concatenation matched both the complete message and the TUI. |
| `Count from one to two hundred in English, one per line. /no_think` | Pressing Esc during streaming displayed `Conversation interrupted`. | The turn stopped after 8 deltas. `turn/completed` reported `interrupted`. Both the TUI and the event stream confirmed the interruption within about 251 ms of the keypress. |

This was a single run with the client pinned to CPUs 16 and 17 and the local service to CPUs 10 and 11. Timing ran from dispatching the keystroke to observing the result, including scheduling and polling at roughly 50 ms intervals. The service was already running and had seen the same prompts, so these results cannot serve as a cold-start or inference speed benchmark. A separate manual run of the first prompt produced 14 batches totaling 57 B. The TUI reported 23 seconds. Batch counts do not measure model tokens.

In another manual test, pressing Enter immediately after a burst of typing left the text in the input field. We cleared it with Ctrl+C and submitted a different question separately. The script's 0.8-second delay is specific to this experiment. It provides no basis for submitting automatically on a timer.

## Submission hooks and a misleading permission request

For a manual run, add `--hooks --request` to register a [UserPromptSubmit hook](hook.py) in the temporary `HOME` and enable the Codex `request_permissions_tool` feature. Follow the [official hook guide](https://developers.openai.com/codex/hooks/) to review the source and the full command shown in the CLI. Leave the trust decision to the operator. Never confirm automatically. In this experiment we reviewed and trusted only this hook in the isolated directory. It neither prints the prompt text nor changes approval decisions.

We entered `Call request_permissions for write access to /example/example.txt only, then stop. /no_think`. The hook produced no output before submission. After submission, one `hook/UserPromptSubmit` event reported 92 B, matching the UTF-8 input. About 67 seconds later the TUI showed XML containing the path and `<request_permissions>`. The observer received 29 deltas and a final 137 B `agentMessage`. There was no `item/permissions/requestApproval` event or permission dialog. Opening `/permissions` manually showed `Read Only (current)`. Esc closed it without changing settings.

**Model-generated text that resembles a permission request must never trigger approval or denial.** The server log reported skipping an unsupported `namespace` tool definition. The [permission tool in this version](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/core/src/tools/handlers/request_permissions.rs#L86-L93) uses namespaces. No genuine authorization request occurred, so the model's behavior after a denial remains untested. We ran no external commands generated by the model.

## Limits of the two official connections

- **Model configuration.** The [CLI option](https://developers.openai.com/codex/cli/reference/) `--oss` accepts only Ollama or LM Studio. For llama.cpp this experiment followed the [configuration reference](https://developers.openai.com/codex/config-reference/) to define a separate `local` provider with `wire_api = "responses"`. It ran without `--oss`, a personal account, or client modifications. The small model received short custom instructions. With shell, browser, plugins, and subagents disabled, the experiment covered only basic questions, answers, and interruptions.
- **Isolation.** The [launch script](run.py) starts with a fresh environment and `bwrap --unshare-all`. It mounts only system tools, specified binaries, experiment scripts, a private model socket, and a new event file. `HOME`, `CODEX_HOME`, and `/example` disappear with the namespace. Only the newly created `/example` is trusted. The two socat processes, one inside and one outside, only relay bytes. The sole destination on the host network is the specified `127.0.0.1:PORT`. No personal configuration or credentials are mounted. At startup Codex warned that its nested Linux sandbox lacked user namespace permissions and that the model lacked official metadata. The test kept permissions unchanged.
- **Connection lifetime.** The [inner launcher](inside.py) starts `codex app-server --listen ws://127.0.0.1:8888` and `codex --remote ws://127.0.0.1:8888` on a private loopback address. The [official app-server protocol](https://developers.openai.com/codex/app-server/) supports both entry points. The listener exists only in the isolated environment. The service and session disappear on exit, invalidating the reconnect command shown on screen.
- **Subscription timing.** The [observer](observe.js) initializes as a separate client, finds the experiment's sole persistent thread, and calls `thread/resume` once to subscribe. Before submission, `thread/loaded/list` returned an ID but immediate resume failed with `no rollout found`. The observer now waits for the thread to appear in `thread/list`. It may miss `turn/started` or some deltas in the first turn. `observer/ready` confirms only the observer connection. Replace visible fragments only after receiving the complete `item/completed` event. Missing events do not establish that submission failed.
- **Turn tracking and cleanup.** Other background work can change status. In one run `idle` arrived while the TUI still showed Working. The observer now filters notifications by thread and uses `turn/completed` to detect the end of a turn. This experiment supports one thread and cannot follow conversation switches in the same TUI. If the observer exits while the TUI is running, it records `observer/error` and leaves the TUI intact. Each experiment file has a 1 MiB limit. The observer exits as the file approaches that limit. Remove the temporary directory after a manual experiment.
- **Permissions.** Processes connected to app-server have broader privileges than observation alone requires. Calling `thread/resume` subscribes to events without restricting the connection to read-only access. The experimental code creates no turns, sends no keystrokes, and handles no approvals. It writes only filtered JSONL to a file. Keep this socket away from ordinary plugins. Trusted local experiment processes share the file. Never use it to authorize actions. Before production use, check how observer connections and disconnections affect real pending approvals.
