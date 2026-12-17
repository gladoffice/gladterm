# Reading application events in the terminal

## Open Chat from your shell

In a new default Linux shell, type `claude`, `codex` or `opencode` for [Chat in this pane](#bash-and-zsh-shortcuts). To keep the current shell available and start a **new tab**, run one of these commands in the project directory.

```sh
gladterm cli chat claude
gladterm cli chat codex
gladterm cli chat opencode
```

For Claude Code and Codex, GladTerm opens the original CLI in a new tab in the shell's current directory. The desktop resolves the executable before the daemon starts the program in its own environment. Sign in and handle trust and permission prompts in the original CLI. Chat opens when GladTerm detects a ready prompt. **F6** switches between Chat and the original program. **Ctrl+PageUp** returns to the previous tab.

OpenCode runs as `opencode acp`. GladTerm checks the [agent search paths](acp-agents.md) and then the installer location `~/.opencode/bin/opencode`. The **New OpenCode** action is available from the **+** launcher, command palette, custom key bindings and `gladterm.perform("chat.opencode")` in a window script. Press **F6** in ACP for diagnostics.

To start another agent in a named workspace, switch to a local tab in that workspace and use the [title bar launcher](guide/workspace.md#launch-a-tab-or-split). Each agent has its own draft, history, connection, permissions and tools. Use separate Git worktrees to isolate simultaneous edits.

### Bash and Zsh shortcuts

In a new default local Bash or Zsh pane on Linux, `cd` into the project and run a bare command. Keep **Match foreground app** selected. The shell waits in the same pane. Claude Code and Codex each run on a private PTY for the duration of the command. When the agent exits, GladTerm discards unread input before returning control to the shell. ACP messages use a separate protocol connection. Exiting returns to the same shell, including unexported variables. No additional tab or PTY is created.

| Command | What opens | How to return to the shell |
|---|---|---|
| `claude` | Original Claude Code with launch hooks | Press **F6** in Chat, then use `/exit` in Claude Code |
| `codex` | Original Codex with the managed event connection | Press **F6** in Chat, then use `/exit` in Codex |
| `opencode` | OpenCode in ACP mode | Use **Exit ACP** while idle with an empty draft. **F6** shows diagnostics where **Ctrl+C** interrupts the helper |

For native programs, finish sign-in or trust prompts in Terminal. Chat opens when the prompt is ready. A missing event source cannot be reconstructed by inspecting the screen. In ACP mode, sign in before starting. Check pending work before interrupting an agent. The original OpenCode TUI is available separately via `command opencode`.

When an executable is on PATH at shell startup, GladTerm also sets up these ACP shortcuts. Existing aliases and functions take priority. A shortcut only selects the launch arguments. It cannot determine whether the installed version implements ACP, has signed in, or supports a particular feature.

| Bare command | Arguments passed to the executable |
|---|---|
| `kimi`, `kiro-cli`, `kilo`, `cursor-agent` | `acp` |
| `qwen` | `--acp --experimental-skills` |
| `gemini`, `qodercli`, `codebuddy`, `cline`, `auggie`, `autohand` | `--acp` |

For other [ACP servers](acp-agents.md), run `gladterm inline NAME --acp -- ARG ...`. Omit the separator when there are no arguments. This opens a fresh ACP conversation in this pane. A short alias such as `alias chatgoose='gladterm inline goose --acp -- acp'` works for programs that take a subcommand. Use the matching launcher name for Daily. For GitHub Copilot, check that `copilot` is the CLI and supports `--acp` before using `gladterm inline copilot --acp -- --acp`. Some systems install an editor shim under the same name.

The [helper](../shell/gladterm-chat.sh) loads after your shell settings, without changing your dotfiles or PATH. Bash loads the user's .bashrc. Zsh installs the helper at the first prompt. A custom Zsh setup that replaces all prompt hooks may skip it.

- Simple aliases like `alias cc=claude` and `alias cx=codex` use the shortcuts. An existing alias or function named `claude`, `codex` or `opencode` wins. A wrapper that calls the bare name may itself call the shortcut.
- Arguments, pipelines, redirection and noninteractive scripts retain their original behavior. Use `command claude`, `command codex` or `command opencode` for direct execution. If startup fails, check the error in Terminal before trying again.
- Set `GLADTERM_CHAT_SHORTCUTS=0` before opening the desktop to opt out. Explicit commands, remote launches, detached launches and custom PTY startup programs skip automatic setup. After handing a local shell to another host, use `command` to bypass a shortcut in that existing shell.
- Use a matching Linux daemon and shell. A shell created before the daemon upgrade lacks the socket environment variable. Start a fresh shell on the updated service. Keep existing work open until you are ready to end those sessions.

If an ordinary CLI is **already running**, the automatic Reader can recognize the foreground executable on Linux, including one started with an alias. **F6** shows a screen view and a **Local draft**. With an eligible local controller, **New Claude Code Chat** or **New Codex Chat** opens a fresh conversation in another tab using the recorded launch folder. History, custom arguments and drafts are not transferred. A wrapper that remains the foreground executable, such as a script interpreter, can prevent matching. Use the **+** launcher in that case. For other programs see [Lua adapters](worker.md#write-a-launch-adapter).

To check shell routing on Linux, run [`tests/chat-shell.sh`](../tests/chat-shell.sh) from the checkout. It runs Bash and Zsh in temporary terminals using `script` from util-linux. Local command recorders capture the arguments without starting an agent. Run the following separately from the repository root with the original programs installed. These tests use private shells and local model fixtures. They verify the original Bash process, shell variables and return from Chat.

```sh
GLADTERM_CLAUDE=$(command -v claude) native-ui/tests/run.sh native-ui/tests/inline_chat.py
native-ui/tests/run.sh native-ui/tests/inline_codex.py "$(readlink -f "$(command -v codex)")"
native-ui/tests/run.sh tests/opencode_acp.py --inline
```

The separate `native-ui/tests/run.sh native-ui/tests/acp_shortcuts.py` test uses local ACP fixtures under two executable names. It checks argument selection and logo rendering without contacting those vendors.

### Launch from the desktop

Run `gladterm open`. Hover over **+** to [choose a tab or split](guide/workspace.md#launch-a-tab-or-split). In the bottom row, leave **New tab** selected or pick a split direction. Click an installed agent in the top row. GladTerm hides missing programs, including Claude Code, Codex and OpenCode. Press **Esc** to cancel before launching.

**Ctrl+Shift+A** opens Claude Code in a new tab and **Ctrl+Shift+D** opens Codex. Press **Ctrl+PageUp** to return to the original tab. These agent launchers require a local session and are unavailable with an explicit `--socket`.

These desktop shortcuts use the source tab's startup directory. After changing directories in the shell, use `gladterm cli chat` above to launch in the new directory. Existing processes, chat history and drafts stay in the original tab. A new window can reattach to an existing managed session. Upgrading the program files leaves the running daemon and its sessions unchanged.

| [Claude Code with two Lua scripts](images/native-chat-claude.png) | [A multi-turn Codex conversation](images/native-chat-codex.png) |
| --- | --- |
| ![Requesting replies in Chinese and replacing email addresses](images/native-chat-claude.png) | ![Separate message area, input box, and status bar for the original Codex CLI](images/native-chat-codex.png) |

These screenshots show the original Claude Code 2.1.347 and Codex 0.177.4 with fixed streaming responses from a local server. If you add [hooks for sending and displaying messages](worker.md#add-lua-hooks-to-built-in-chat), you must confirm any rewritten input a second time.

### Read and write in Chat

Click a message or tool heading to fold or reopen its contents. Choose **Source** on a reply to inspect the Markdown after any display hooks, then **Preview** to return to the rendered text. The message's **Copy** and **Quote** actions use the entire message with Markdown intact. Selecting text and copying it uses the visible text in the current view. **Copy code** copies only the contents of a fenced block.

Click the status next to the agent name or **Adapter** to see how GladTerm receives events and whether the agent can accept input. An **SSH** badge identifies a remote session. In a narrow pane the host name stays in the bottom status bar.

After scrolling up to earlier replies, click **↓ Latest** at the top of the message area to return to the latest reply. Narrow panes show only **↓**. Press **Shift+Enter** for a line break. The input box grows as text wraps, and you can scroll within it to read long drafts. Editing a draft leaves the original PTY's row and column counts unchanged. If sending pauses, read the reason next to the input box, then press **F6** to see the original program or diagnostics.

### When both the terminal and Chat have drafts

Chat pauses sending when the original Claude Code or Codex input box contains text. If GladTerm recognizes a single line of input with the cursor at the end, the top bar shows **Draft in Terminal** and a preview appears above the Chat input box. [Before import](images/chat-conflict.png) · [After import](images/chat-import.png)

1. To combine both drafts in Chat, click **Add to Chat**. GladTerm appends the visible text on a new line, preserving the existing draft and the original input box without using the clipboard. It skips the line if the Chat draft already contains an identical full line.
2. Click **Edit in Terminal** to return to the original screen and continue editing there. To send from Chat, compare the two drafts, clear the original input box yourself, then press **F6** to return to Chat.
3. Make sure the send button is active, review the draft, and press **Enter**. Switching views or importing text never submits a message. Save any Chat drafts you want to keep before closing the window.

If the cursor is elsewhere, the input spans multiple lines, the text has styling, or a pasted block is collapsed, GladTerm may be unable to reconstruct the full input. Press F6 and handle it in the original program. The preview shows only visible text. It cannot recover attachments or hidden parts of a paste.

Both built-in adapters use Rust to check the [prompt line and conditions for sending](../native-ui/src/chat.rs). Sending depends on the foreground process, event state, cursor, text styling, and paste mode. A prompt symbol alone cannot distinguish a permission screen from a regular message. The theme, version, and display mode can also affect detection. Lua adapters can provide event cards, drafts, and review conditions. They cannot yet register the full logic for Chat detection and direct sending.

### Developing GladTerm inside GladTerm

After installation with `scripts/install.sh`, `~/.local/bin/gladterm` points to a separate copy under `~/.local/lib/gladterm/`. Run `./gladterm` in the repository to use the development build. Rebuilding leaves the installed files untouched. Both builds connect to the same daemon by default, so use the separate socket described below when testing daemon changes. Use `./gladterm` for both the program under test and the launcher.

Closing the window leaves the original PTY running. Find it with `gladterm list` and reconnect with `gladterm attach ID`. To resume a saved conversation after the original Codex process exits, run `gladterm open -- codex resume` as the same user in the same project directory. You can append a specific session ID. [Codex manages its own conversation history](https://learn.chatgpt.com/docs/codex/cli). This command opens a regular terminal. Handle the environment, unsent drafts, and in-process state separately. Let the original session finish its work first so two clients do not modify the same project at once.

### Trying a new version while keeping the old daemon running

If `gladterm list` shows sessions you need to keep, open two more shells on the same Linux machine. In the first shell, start a separate temporary daemon.

```bash
d=$(mktemp -d)
echo "$d/control"
gladterm --socket "$d/control" serve
```

In the second shell, replace the path below with the absolute path printed above. Run the command from your project directory and check that you can access the local program and event file.

```bash
gladterm --socket /tmp/your-directory/control codex --cd "$PWD"
```

You can replace `codex` with `claude`. Once you have saved all work in the temporary session, press Ctrl+C in the first shell to stop the temporary daemon. To switch to the new version for everyday use, wait until you can close all sessions on the original daemon. Close them, run `gladterm stop`, then run `gladterm open` to start the new version automatically. Existing PTYs cannot move between daemons.

## Launching Codex in one step

On Linux, [build the daemon and GPUI client](../native-ui/README.md#build-and-run). Make sure the daemon can find the original `codex` executable on its PATH. Check `codex app-server --help` and `codex --help` for Unix socket support with `--listen` and `--remote`, respectively. The tested version was 0.177.4. Run `./gladterm serve` in one terminal unless a daemon of the same version is already running. In another terminal, run one of these commands.

```bash
./gladterm codex                  # Start in the caller's current working directory
./gladterm codex --cd ~/project   # Specify a project directory
```

1. Sign in and confirm trust in the original Codex CLI. Chat opens automatically when GladTerm detects an empty prompt. Press **Enter** or click **Send** to submit a regular message. Use **Shift+Enter** for a line break and **Quote** to quote a reply. Use [native commands](#native-commands-in-chat) for the model picker and shell mode. Press **F6** for approvals or cancellation.
2. After closing the window, run `./gladterm` to resume the last window or `./gladterm attach ID` to open just this session. You can also append `--detach` to the launch command to print just the ID. When you reattach as the controller, F6 still shows replies from that session. Unsubmitted text in the original program stays there. Closing the window discards the local draft.
3. To delete the session's event log, save your work in the program, find the ID with `./gladterm list`, and run `./gladterm close ID`. This ends the entire session. To leave only the reading view, press F6.

**What gets saved**

Each PTY launched this way gets its own local app-server. A private directory (0700) next to the control socket holds `app.sock` and a plaintext `events.jsonl` (0600). The log contains assistant text, statuses, types, and related IDs. It omits prompt text, command output, and approval details, although replies can repeat sensitive information. Logging continues when you close Reader, disable plugins, or detach the window. GladTerm keeps [recent turns](#long-conversations-and-search) in a rolling log. You can still use the original screen. Closing the session or stopping the daemon normally removes the directory. Killing the daemon may leave files behind. Codex manages its own history and settings.

**When you can send**

The updated observer must report that it is ready or that the previous turn completed successfully, with no pending approvals. The default Alacritty backend preserves the faint attribute (SGR 2). This distinguishes a gray placeholder from a real draft where someone typed the same text and pressed Home. GladTerm also checks the alternate screen, single-line layout, bracketed paste, foreground program, and screen and event versions. If an older daemon or the experimental Ghostty backend lacks the faint attribute, use the original screen. After submitting, wait for the original program's turn event. If it never arrives, press F6 to check first. The client never resends automatically.

**When input pauses**

Press F6 to check the original input box. Handle any drafts or approvals there first. If the box is empty and GladTerm asks you to check `gladtermd`, an older daemon still running after an upgrade may have dropped the placeholder styling. Check your sessions with `gladterm list`, then follow the steps for [trying a new version while keeping the old daemon running](#trying-a-new-version-while-keeping-the-old-daemon-running). F5 reloads only the view. It cannot replace the daemon. With `NO_COLOR=1`, GladTerm allows blank lines with the default background to be compressed. The placeholder still needs the faint attribute.

**Limits**

The desktop can open events for managed sessions locally or through the [SSH host picker](remote.md#pick-up-a-running-claude-code-or-codex-session). A regular `./gladterm open -- codex` starts without an observer, and you cannot add live events to it later. Read-only sessions skip automatic Chat. In a managed SSH tab, use F6 to read the conversation. Each session follows one main conversation and may miss updates emitted before subscription.

The [window test](../native-ui/tests/codex_chat.py) uses a temporary HOME and fixed local responses to check one-step launch, consecutive multiline submissions, Lua interception and reload, protection of drafts on the original screen, and switching back to the shell. The first message occasionally failed to send because the welcome animation kept changing the screen version after the input box appeared. On first connection, GladTerm now waits for the screen version to stay stable for at least 180 ms before enabling Send. The daemon still refuses to write if the screen redraws just as you submit. Check the draft and the original screen before sending again. The client never retries automatically.

**Switching conversations**

After `/new`, you may still see cards from the previous turn. When the event reader detects activity in another main conversation, it displays **Conversation changed** and pauses input. Click the original screen to keep working. To get live cards for the new conversation, start another `./gladterm codex` session.

The [Rust launcher](../src/bin/gladterm-codex) uses the [Codex app-server protocol](https://developers.openai.com/codex/app-server/) over a separate local connection. The observer only verifies the thread, subscribes to events, and filters them. It never creates turns or answers approval requests. The connection itself has broader privileges. Tests covered questions, replies, and window reconnection only with an [isolated local model](../research/codex-live/README.md). Cloud accounts, real tool approvals, and other versions still need testing.

## Launching Claude Code in one step

On Linux, [build and start the local daemon](../native-ui/README.md#build-and-run). Make sure the daemon can find `claude` on its PATH. In another terminal, run `./gladterm claude`. It uses the caller's current working directory by default. You can also specify a project or start a detached session and attach later.

```bash
./gladterm claude --cd ~/project
# Or start detached
sid=$(./gladterm claude --cd ~/project --detach)
./gladterm attach "$sid"
```

1. Choose a theme, sign in, and confirm trust in the original CLI. The local controller window automatically opens Chat when it detects an empty prompt line. **F6** switches between Chat and the original screen of the same process. Running `command claude` directly skips these hooks.
2. Click **Send** or press **Enter** to submit a regular message. Use **Shift+Enter** for a line break, **Quote** to quote a reply or selection, and **Copy code** to copy code. **Ctrl+Shift+E** collapses or expands the input box. Use [native commands](#native-commands-in-chat) for the model picker and shell mode. Return to the original screen for approvals and cancellation.
3. After closing the window, reattach from the session list or with `./gladterm attach ID`. The local controller window automatically selects **Session events**. To end the session and remove its temporary settings and event file, confirm the ID with `./gladterm list` and run `./gladterm close ID`. A regular `./gladterm open -- claude` starts without GladTerm hooks.

### Native commands in Chat

In Claude Code and Codex, type a single line starting with `/` or `!` and press **Enter** or click **Send**. For example, `/model` opens the original CLI's model picker. A command like `!pwd` can execute immediately with your shell permissions. Check it before submitting. GladTerm shows the original terminal so you can select a model, cancel a dialog or inspect command output. Press **F6** to return to Chat.

For native completion, type `/` or a prefix such as `/mo`, then press **Tab** or click **Terminal suggestions**. This passes the prefix to the CLI without Enter. The original CLI controls the suggestions, keyboard, permissions and available commands.

Both actions use the same live prompt checks and hooks as messages. A rewritten draft requires another explicit action. Commands clear from the composer after the guarded terminal write succeeds. A write does not confirm that the CLI ran a command. These actions require a managed native Chat. In ACP Chat, GladTerm keeps `/model` and shell commands in the draft. Use the original interactive CLI to run them.

**Display and sending limits**

Claude Code and Codex share the same GPUI message list, editor, and status area. Each gets its messages from its own session events. Chat supports headings, bold text, lists, block quotes, inline code, syntax highlighting, and simple tables. It preserves unrecognized source text and never executes HTML. The status area uses each program's prompt pattern to extract up to five lines below the prompt. Long content gets truncated. Press F6 for the full original screen. Detection can vary with the version, theme, and prompt style.

Direct sending to Claude requires idle hook status, the original program in the foreground, an empty prompt on the live screen, and bracketed paste enabled. Press F6 to check any text already on the original screen. Before sending, GladTerm checks the event file and the daemon rechecks the screen version and program. GladTerm sends one bracketed paste followed by Enter. It rejects drafts over 8 KiB and drafts with trailing newlines or control characters. For a regular message, it clears an unchanged draft only after receiving `UserPromptSubmit`. This confirms that the program received the submission. Model processing may still be pending. If Chat keeps waiting, press F6 to check before you risk sending a duplicate. A permission request that arrives while Chat is open pauses input and displays the original screen. Click the screen to handle the request yourself. Claude Code reports when an approved tool finishes, not when you approve it. You can open Chat and read while the tool runs. Sending stays off until it finishes. Another request returns you to the original screen. Requests carry only a tool name, so parallel calls to the same tool can clear the notice early. Check the original screen when several run at once. The interface can change between the terminal's write and the program's read.

**Data and permissions**

The [Rust launcher](../src/bin/gladterm-claude.rs) uses [`--settings`](https://code.claude.com/docs/en/cli-reference) to load command hooks for this session, leaving personal and project settings untouched. Each hook invocation writes only filtered JSONL and returns no content or approval decision to Claude Code. Records contain submission markers, assistant replies, tool names, phases, batches, and session IDs. The current tab keeps the last 32 prompts sent from Chat in memory for display. Prompts sent from the original screen or before reconnection appear as placeholders. Only the most recent part of long conversations appears in Chat. Press F6 for the full original screen. Subagent messages and tool activity are skipped. Only their permission requests appear, with the tool name and subagent ID. After a subagent asks, GladTerm records the results of its later tools and its end to tell when the request is settled. After an upgrade, update the service, launcher and desktop together. An older desktop shows these records as part of the parent conversation. GladTerm omits user prompt fields, tool arguments, execution results, and approval details, although assistant text can still contain that information.

**What gets saved**

A private directory (0700) next to the control socket holds `settings.json` and a plaintext `events.jsonl` (0600). An empty `agent-*` file marks each subagent that asked for approval. The upstream hooks keep running when you close the window or reading view, or disable plugins. GladTerm keeps [recent turns](#long-conversations-and-search) and stops following events on a malformed or oversized record. The original screen stays usable. Shutting down the daemon normally also removes these files. Killing the daemon may leave files behind. A managed SSH tab reads complete records through the host daemon. If the session ID changes in the same window, Reader refuses to mix records. Start another `./gladterm claude` session.

**Test coverage**

[Isolated tests](../research/claude-live/README.md) with the original 2.1.346 release covered the first-run theme screen, startup events, coexistence with user hooks, concurrent projects, and reconnection. A separate [native window test](../native-ui/tests/claude_chat.py) started the original 2.1.347 release with a temporary HOME and routed model requests to a local server with fixed responses. It covered multiline submissions, two turns of replies, copying and quoting selections, protection of drafts on the original screen, and simulated permission events. Cloud conversations and real approvals with a signed-in account remain untested. Reading message text requires [MessageDisplay, introduced in 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152), and permission to run session hooks. The version number alone cannot tell you whether Chat will work.

Run the window test from the repository root. It requires Xvfb, xdotool, xclip, and a standalone Claude Code executable.

```bash
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py
```

## Handing a draft to the original app

Use this manual review process when you start the original program from a regular shell or attach an event file to Reader manually. The managed Chat sessions described above submit directly when the conditions for sending are met.

Use the same GladTerm version for the daemon and the client. In Bash, run `command codex`, wait for the original prompt, then press F6. You can also run `./gladterm open -- codex` directly. Make sure [Match foreground app](images/native-prompt-plugins.png) is selected in the plugin panel. Press F5 to run detection again.

| Edit a separate draft | Review on the original screen | Keep editing in Codex |
|---|---|---|
| [![Local draft in English and Chinese](images/native-prompt-codex.png)](images/native-prompt-codex.png) | [![Review on the original screen](images/native-prompt-review.png)](images/native-prompt-review.png) | [![Adding text manually after pasting](images/native-prompt-grid.png)](images/native-prompt-grid.png) |

1. Type, quote, or paste into the local draft. Enter adds a line break. On the Codex welcome screen, Reader collapses recognized ASCII art and keeps the directory, prompt line, and warnings visible. The draft is independent of the original input box. Switching tabs, returning to the original screen, and reloading plugins all preserve the local text.
2. **Review paste** appears only when GladTerm recognizes the tested empty Codex prompt. The alternate screen and bracketed paste must be active, the view must show the latest screen, and the cursor must be in column 3 on a line that reads `› Ask Codex to do anything`. You can review up to 8 KiB of text, including line breaks. GladTerm rejects trailing newlines, control characters, and invisible separators. The generic Reader still has a single-line limit.
3. Check the original program, its input box, and the entire text to paste. You can scroll the preview at the top. **Paste once** sends a single bracketed paste without pressing Enter or submitting. A screen change cancels review. Press F6 to return to Reader and check again. In one test, the startup animation invalidated the review. When accepting a paste, the daemon rechecks the screen version, foreground process group, and executable name. In the [process replacement test](../tests/test_daemon.py), Python used `exec` to become `cat` without a redraw or a PID change. The daemon rejected the old target.
4. Only **Copy draft** is available if the input box contains text, the language or version differs, or the prompt is unfamiliar. This also applies to local drafts for Claude Code started from a regular shell. Press F6 to return to the original screen and decide whether to paste. Explicitly read-only screens such as Claude's theme picker hide the draft. The original program handles approvals, cancellation, and sending.

**Limits**

GladTerm uses the app name and visible prompt only to choose the interface. The terminal cannot verify hidden drafts or permission dialogs. It may miss obscured content, identical-looking text, a replacement process with the same name, or a state change between the daemon accepting a paste and the program reading it. Always check the original input box before pasting. GladTerm uses the [Linux foreground matching rules](worker.md#select-an-adapter-by-foreground-program) to get the current process group name. With an SSH shell, tmux, or a wrapper, it may recognize only the outer process.

The [offline window test](../research/codex-live/draft.py) launched the original Codex CLI 0.177.4 from Bash in isolation. It verified that two lines of English and Chinese text reached the original input box, that the user could continue typing, and that only copying was available for a second draft. The test made no model requests. It did not cover editing conversations in a signed-in Claude Code session. GladTerm has no general two-way draft synchronization for arbitrary TUIs.

## Long conversations and search

In Chat, press **Ctrl+Shift+F** or click **Find replies**. Use **↑** and **↓** to select a matching line and **Enter** to copy it. Use **Alt+Q** for links, paths and commit IDs. Press **Esc** to return to the draft. Reopen search for newer replies. To search the original output across panes, click the magnifying glass and choose [Search in terminal](guide/quick-select.md#choose-terminals). That view can include text hidden by Chat display hooks.

Search takes a snapshot of recent assistant replies after Chat display hooks run. It can reach beyond the visible cards. It omits prompts, tool cards and permission dialogs. The snapshot holds up to 10,000 nonempty lines or 1 MiB of text, whichever comes first. The reader keeps up to 198 entries and trims older text to a 1 MiB budget as new turns start. A large current answer can use more. Reopening Chat can show a different slice of history.

The built-in Claude Code, Codex and ACP launchers keep a temporary plaintext journal. Once it exceeds 2 MiB, the next submission can remove older turns. GladTerm looks for a turn boundary that retains up to 768 KiB of prior records. A single large turn can fall outside this window. An unresolved permission can delay cleanup. If part of a Claude Code reply never arrives, for example after you press Esc, GladTerm keeps the text it has. Late parts are accepted until the second submission after the reply started. A checkpoint keeps the submission count and the last reported ACP status. A connected reader continues from its position. A reader that fell behind rebuilds from the checkpoint. Rebuilding the view never sends a prompt or answers a permission request.

A record can be at most 1 MiB including its newline. The journal has a 16 MiB ceiling with space reserved for an error. If a turn exhausts it, check Claude Code or Codex in Terminal. For ACP, check the result of the last request before starting a new session. Use the original application's history for older work. Closing the session removes the temporary journal during normal cleanup.

The [journal writer](../shared/journal.rs) and [reader](../shared/event_log.rs) share this format only for managed sessions. Files attached with `--events` and event logs for custom Lua adapters must stay append-only and fit in 1 MiB.

## Attaching a read-only event file

On the Linux controller, run `./gladterm attach 1 --events /absolute/path/session.jsonl`, replacing 1 with the session ID. You can also specify the file with `open`. Press F6 to see live cards, use **Copy** to copy the text, press F5 to reread the file, and press F6 again to resume typing in the same PTY. Ctrl+Shift+X switches between **Session events**, **Rust Lens**, and other plugins. For a quick demo, try the [Lua example that runs without a model](worker.md#read-your-own-event-file-with-lua).

**Choosing an event source**

When you pass `--events` explicitly, Reader reads only the file you specify. It never scans local history, takes over a running application, or starts a model. Use one file per source and session. IDs can reveal mixed sessions, but cannot prove that a file is trustworthy or belongs to the current PTY. Even when connected to a remote daemon, the local window reads the file. A path on the remote host alone will not work.

| Source | File to use | Test coverage |
|---|---|---|
| Codex | `gladterm codex` attaches the file automatically. For manual attachment, use JSONL from the [experimental observer](../research/codex-live/observe.js) with message text enabled. | The original TUI and observer shared an app-server. Tests covered a real exchange with a local model, copying, reloading, quoting, and review on the original screen. |
| Claude Code | `gladterm claude` attaches the file automatically. You can also specify the [experimental listener's file](../research/claude-live/listen.py). | The original CLI produced an offline [SessionStart](images/native-events-claude.png). Test data covered incremental replies, an empty final batch, and permission prompts. |
| ACP | One JSON-RPC `session/update` notification per line | A separate experimental client completed a real exchange with a local model. GPUI [replayed text notifications](images/native-events-acp.png). The experiment left existing CLI sessions alone. |
| Custom | `gladterm run NAME` attaches the file automatically. Alternatively, write one JSON object per line and pass `--events FILE --plugin FILE`. | [Lua task cards](../plugins/tasks.lua) updated live. Switching tabs kept event streams separate. For the Rust process interface, see [Request::Events](../native-ui/plugin-api/src/lib.rs). |

| Original Codex CLI 0.177.4 | GPUI Reader for the same PTY |
|---|---|
| [![Original Codex screen](images/native-events-codex-grid.png)](images/native-events-codex-grid.png) | [![Codex reply](images/native-events-codex.png)](images/native-events-codex.png) |

**Test environment**

Tests ran on Ubuntu x86-64 with the Alacritty engine, GPUI, a separate Xvfb instance, and Mesa software rendering. Codex and ACP used a local Qwen3 0.6B model for a fixed exchange with no sensitive content. Tests used no subscriptions, cloud inference, personal projects, or real tool approvals. See the [isolation setup](../research/codex-live/README.md) for the model metadata and sandbox warnings on the original screen.

## Tool call cards

Press F6 in the event view to return to the original screen at any time. Click a card title to collapse its details. When there are at least two task cards, the top bar shows counts. **Collapse finished** collapses only cards marked **Finished**. **Expand finished** restores their details. **Failed** and **Check** both count toward the total needing review. Counts reflect only the records received. An old record cannot tell you whether a permission request is still pending.

| Source | How cards update | How to read them |
|---|---|---|
| Codex | Within a turn, `itemId` identifies updates to commands, file changes, MCP calls, and searches. If you attach late, you may see a completion record first. Each new turn gets new cards. | **Started** and **Finished** reflect start and end events forwarded by the project's observer. The observer supplies no command exit code. **Finished** means only that an end event arrived. |
| Claude Code | Each hook event appears separately. `PreToolUse` shows **Pending**, `PostToolUse` shows **Finished**, and `PostToolUseFailure` shows **Failed**. | The hooks keep only the tool name and phase, so records with the same name stay separate. Both `PermissionRequest` and `PermissionDenied` show **Check**, with the original phase in the details. |
| ACP | `toolCallId` identifies title and status updates. Updates without a title keep the previous one. | Cards show only the title and phase. An unfamiliar status appears as **Unknown**, with the original value in the details. |

On an expanded card, **Copy** copies the visible tool name and phase. Open the local draft and click **Quote** to quote the details as they appear at that moment. Cards have no approval or execution controls. **Make permission decisions in the original terminal.** Adding cards left the fields collected upstream unchanged.

The [window test](../native-ui/tests/activities.py) ran under Xvfb with locally constructed Codex and ACP events and samples filtered through the actual `gladterm-claude --hook` executable. It checked the order of concurrent events, permission prompts, copying in read-only mode, and expanding cards across turns. It made no cloud tool calls with a signed-in account.

### Asking a follow-up about a tool call

1. In an event view with tool calls, click **Draft** or press **Ctrl+Shift+E**. Expand the card and click **Follow up…**. This option is unavailable on cards marked **Check** and in read-only windows. Always handle permission requests on the original screen.
2. Choose **Explain**, **Check risks**, or **Next steps**. The full question appears above. Turn off **Quote details** to quote only the title. You can also enter multiline notes below. [Launch adapters can define their own questions](worker.md#custom-follow-up-questions).
3. Click **Add to draft**. GladTerm appends the quote, question, and notes to your existing draft in that order. Event plugins never receive this text. To leave your draft unchanged, click **×** in the form’s upper right, click **Cancel**, or press **Esc**. Collapsing **Draft**, leaving Reader, switching tabs, or reloading also discards fields you have yet to add.
4. Check the quote before deciding whether to share it. Quotes use the card's source text and may include Markdown syntax hidden in the rendered view. Built-in tool cards contain only the name and phase. They omit raw arguments and return values. With Claude Code and ACP, you can copy the draft. With Codex, you can also confirm a paste on the original screen when the [review conditions](#drafting-a-reply-while-reading-events) are met.

Progress updates continue while you fill out the form. If the card disappears or its title, status, or body changes, the old form stays open so you can copy your notes, but you can no longer add it to the draft. After Codex starts a new turn, reopen the form even if a tool appears with the same name and status.

The [offline window test](../research/codex-live/draft.py) used locally constructed tool records and the original Codex CLI. After two explicit user actions, a follow-up with Chinese notes appeared in the original input box and remained editable. The test sent no question and triggered no real tool call.

## Drafting a reply while reading events

These instructions apply to Reader with a manually attached event file. For Chat sessions started through the launcher, see [Claude Code](#launching-claude-code-in-one-step) and [Codex](#launching-codex-in-one-step) above.

1. Press F6 to enter the event view, then click **Draft** or press **Ctrl+Shift+E**. The input box starts at the bottom and moves to the right when the pane reaches 1040 pixels wide. Editing is unavailable with `--observe` and `--watch`.
2. Click **Quote** on a card, or drag to select text and click **Quote selection**. The quote preserves the text as it was when you clicked. Later card updates leave the quote and draft cursor untouched. Enter adds a line break. Toggle **Draft** again to collapse it. Reloading with F5 and switching tabs both preserve the draft.
3. **Copy draft** copies the text to your local clipboard. Claude Code, ACP, and manually attached custom event plugins all use this method. Event plugins receive only event records. Adapters started with `gladterm run NAME` can declare [local input templates and conditions for single-line review](worker.md#input-templates-and-review-on-the-original-screen). Regular screen plugins have separate [draft actions that you trigger yourself](worker.md#add-draft-actions).
4. **Review paste** appears only after the built-in Codex adapter receives a successful turn completion, with no pending approvals, `codex` in the foreground, and an [empty prompt on the original screen](#handing-a-draft-to-the-original-app). New activity hides the review option. If the program started after you opened Reader, press F5 to detect it again. If your draft contains only a quote, delete the trailing newline or add a follow-up question.
5. Starting review leaves the event view and stops following the file. **Check the original screen and the paste preview.** When you click **Paste once**, GladTerm checks the local log that produced the card. If the file has grown, been replaced, or become unreadable, GladTerm cancels the paste and keeps the draft. Press F6 to read the latest events, handle approvals on the original screen, then review again. After a successful paste, you still decide whether to submit.

**Why GladTerm might cancel a paste when the screen looks unchanged**

An approval event can arrive before the original program redraws. The [offline window test](../research/codex-live/draft.py) kept the original Codex prompt empty and appended a sample approval to the test log after review opened. In earlier versions, confirming would fill the original input box with the draft. GladTerm now refuses the paste, and you can still copy the local draft when you return to Reader. The test made no model requests and handled no real approvals.

The check compares only the file's identity, length, and change time against the values seen when Reader last read a complete record. The file may contain old records or belong to the wrong session. The terminal can miss a change if an event is still unwritten, if it arrives after confirmation, or if the file system delays metadata updates. Use only trusted local event files.

| Quote and edit | Review on the original screen | Keep typing after pasting |
|---|---|---|
| [![Quoting a reply in the same window](images/native-events-draft.png)](images/native-events-draft.png) | [![Checking the draft against the original program](images/native-events-review.png)](images/native-events-review.png) | [![More text added without submitting](images/native-events-unsent.png)](images/native-events-unsent.png) |

## The original Codex CLI

For everyday use, see [Launching Codex in one step](#launching-codex-in-one-step). This manual experiment uses a standalone Node observer to compare explicit and automatic attachment.

First [build GPUI and the daemon](../native-ui/README.md), then start [research/inference/serve.sh](../research/inference/README.md) in another terminal. Follow the [isolation instructions](../research/codex-live/README.md) to prepare Node, Codex, socat, and bubblewrap. This example starts a separate daemon and runs the server and viewer on the same Linux machine. During the run, it writes assistant replies in plaintext to a private temporary file. Use only short examples without sensitive content.

```bash
(
  set -e
  port=38111  # Use the actual port from the local model's startup log
  d=$(mktemp -d)
  /usr/bin/python3 -I -B research/codex-live/run.py \
    --codex "$(command -v codex)" --node "$(command -v node)" \
    --port "$port" --key-file "$PWD/target/inference/api-key" \
    --service-dir "$d/service" --events "$d/events" --include-text &
  service=$!
  cleanup() {
    kill "$service" 2>/dev/null || true
    wait "$service" || true
    rm -r "${d:?}"
  }
  trap cleanup EXIT
  socket="$d/service/control"
  for i in {1..120}; do test -S "$socket" && break; sleep .1; done
  test -S "$socket"
  ./gladterm --socket "$socket" open --events "$d/events" -- \
    /opt/codex --remote ws://127.0.0.1:8888
)
```

On the original screen, type `Name three colors in one short sentence. /no_think`, check the text, and press Enter. Press F6 to see events while Codex works. Once the reply is complete, try **Draft** and **Quote**. Closing the window ends the entire isolated example and removes the temporary files. Stop the local inference service separately. Sessions on a regular GladTerm daemon survive window closure.

The [window test](../research/codex-live/gui.py) uses a separate Xvfb instance, HOME, and daemon. It compares messages, text copied from cards, and text after reloading against the original TUI, then checks that a pasted follow-up remains editable. The [offline window test](../research/codex-live/draft.py) uses the original Codex CLI and synthetic events to check that an approval request hides the review option and that a nonempty original input box allows copying only. Neither test attempted to paste during a real approval.

A separate tmux probe pressed Esc after batch 8 of the second turn. Both the original screen and the event stream showed an interruption about 251 ms later. The probe measured only the time to interruption. It could not establish the GUI's rendering latency per batch or whether the GUI drew every batch.

## Claude Code integration

For everyday use, see [Launching Claude Code in one step](#launching-claude-code-in-one-step). This section compares earlier experiments with a Mod and a standalone listener. Install observation hooks only once per launch.

- The [actual theme picker](client.md) uses a projection of the terminal grid. It needs no account, extra plugin, or model. Detection covers only this screen in the tested language and version. During the test, a first launch with networking disabled exited at a connection check before showing the theme picker. A separate run with a temporary HOME and normal network access completed theme selection. The startup hook test can still run entirely offline.
- The [Mod and settings hooks](../research/claude-live/README.md) each connected to the original process in an isolated launch. The official prompt interface returned empty text and a cursor position of zero to the Mod. The subsequent insertion returned `no_composer`. A successful read alone cannot establish that editing works. The Mod supports only reading and explicit insertion. It exposes no send action, and the viewer never retries insertion automatically.
- The [built-in adapter](../native-ui/src/agent.rs) reads events such as [MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) via settings hooks. It checks each batch sequence number within a message and accepts an empty final batch. The app can deliver multiple lines per batch. A noninteractive invocation may deliver only the complete final message. Since events for tools with the same name lack reliable pairing information, the adapter lists each name and phase as received. Tests used **locally constructed events** with the actual hook command, socket, and plugin to cover Chinese text, an empty final batch, and errors. Conversations, reading and writing the same draft, message ordering, cancellation, and permissions still need testing in a signed-in window of the original app.

**Running the experiment manually with your account**

If you choose to use an account, review the scripts first. Run the following commands in the repository with a separate empty project directory and a dedicated daemon. Passing the empty directory explicitly to `open` keeps the session out of the caller's repository. The dedicated daemon sets `GLADTERM_NO_STARTUP=1` to prevent global startup scripts from switching directories. The read-only relay accepts neither drafts nor input commands. Tool names, replies, and any information repeated in replies reside briefly on local tmpfs and may reach swap.

```bash
d=$(mktemp -d /dev/shm/gladterm.XXXXXXXX)
project=$(mktemp -d)
GLADTERM_NO_STARTUP=1 ./gladterm --socket "${d:?}/control" serve &
server=$!
python3 -I -B research/claude-live/settings.py > "$d/settings.json"
python3 -I -B research/claude-live/listen.py "$d" &
listener=$!
for i in {1..50}; do test -S "$d/control" && test -S "$d/viewer.sock" && break; sleep .05; done
sid=
test -S "$d/viewer.sock" && sid=$(./gladterm --socket "$d/control" open --cd "${project:?}" --detach -- /usr/bin/env \
    GLADTERM_CLAUDE_SOCKET="$d/viewer.sock" "$(command -v claude)" --settings "$d/settings.json")
./gladterm --socket "$d/control" attach "${sid:?}" --events "$d/events"
```

Handle the original trust, sign-in, and permission prompts yourself. Try a prompt without private information that asks for a multiline reply. Compare the original screen with the F6 view. Switch back during generation and press Esc. If the helper process or settings are disabled, return to the original screen. GladTerm makes no attempt to grant permissions for you.

After the test, exit the CLI, close the window, and run `./gladterm --socket "$d/control" close "$sid"`, `kill "$listener" "$server"`, `wait "$server"`, and `rm -r "${d:?}"`. Inspect the files in the temporary project directory and remove them only once you know you no longer need them. For automated offline tests, run `/usr/bin/python3 -I -B research/claude-live/probe.py` and `/usr/bin/python3 -m unittest discover -s research/claude-live`. These tests run without the manual setup above.

## Two-way ACP

See the [ACP agent catalog](acp-agents.md) for additional programs and arguments.

On Linux, use the local GPUI client to open a new [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) session. Before launching, sign in as required by your chosen agent and check which directories and tools it can access. The launcher never downloads software or retrieves credentials. For a quick trial, run `gladterm run opencode --acp` in your project directory.

| Program | GladTerm command | Required executable |
|---|---|---|
| OpenCode | `gladterm run opencode --acp` | [opencode acp](https://opencode.ai/docs/cli/acp/) |
| Claude Agent | `gladterm run claude --acp` | [claude-agent-acp](https://github.com/agentclientprotocol/claude-agent-acp) via the Claude Agent SDK |
| Codex | `gladterm run codex --acp` | [codex-acp](https://github.com/agentclientprotocol/codex-acp) via Codex App Server |
| A trusted ACP server of your choice | `gladterm run my-agent --acp -- --stdio` | `my-agent` on PATH. Set the trailing arguments according to the program's instructions. |

The launcher searches absolute directories on the caller's PATH for the program. Child processes inherit the daemon's environment, including the search path for interpreters such as Node. Install the bridges as needed, for example with npm using `@agentclientprotocol/claude-agent-acp` or `@agentclientprotocol/codex-acp`. Your chosen program determines sign-in, available models, subscriptions, and costs. A signed-in TUI alone cannot tell you which settings apply. For the original terminal interface, use `gladterm run claude --native`, `gladterm run codex --native`, or the [OpenCode Lua adapter](../plugins/opencode/README.md).

### Reading live ACP status

To add OpenCode to an existing Daily window, run `gladterm-daily run opencode --acp --cd "$PWD" --detach` in a local shell on the same host. Note the session number, press **Ctrl+Shift+O** in the window, select that session and press **Enter**. In the development build use `./gladterm` instead of `gladterm-daily` for both the window and the new session.

Click the [Chat status strip](images/native-acp-status.png) or **Adapter** for the full values, including the launch directory. This is the folder passed to the agent at startup. It does not follow directory changes inside a tool. Narrow windows can show fewer fields in the strip. **Copy details** omits the directory and live metrics.

- [Session configuration](https://agentclientprotocol.com/protocol/v1/session-config-options) can identify the model, mode and reasoning effort. Agents can omit any of these.
- [OpenCode usage updates](https://opencode.ai/docs/cli/acp/#usage) can supply context tokens used, window size and cost. The percentage is the fraction of context in use. Last-turn token totals can cover multiple model calls. Neither value measures a subscription balance.
- **Tool calls** counts the running and pending calls the server has reported. **Child sessions seen** counts distinct child sessions observed during the current or last turn, including work carried into the turn. **Running child sessions** requires explicit lifecycle reports such as [OpenCode’s optional extension](https://github.com/anomalyco/opencode/blob/v2.0.32/packages/cli/src/acp/child.ts). A background child can outlive the parent turn. On a narrow strip, child activity takes priority over tool and plan counts. Open **Adapter** for the separate numbers.
- Child reply text stays out of the parent answer. Review child requests during an active turn. A new permission request after the parent has stopped is canceled. Run the task in the foreground to review such requests.
- The [agent plan](https://agentclientprotocol.com/protocol/v1/agent-plan) shows progress on reported checklist entries. A checklist cannot establish how many independent processes or agents are running.

Reattaching restores the latest reported values. Missing data stays absent. These indicators have no effect on sending, stopping or approving.

### Sending, stopping, and approving

- Press **Enter** to send and **Shift+Enter** for a line break. Each text message can contain up to 64 KiB. Replies stream in as they arrive, and tool cards update by ID. **Stop** requests an interruption. Wait for the agent to end the turn before sending again.
- When a [permission request](https://agentclientprotocol.com/protocol/v1/tool-calls) arrives, [review the command, directory, and full request](images/native-acp-permission.png) before choosing **Reject** or **Allow once**. Approval requires a clear description of the action and exactly one option for a one-time grant. **Reject** uses a one-time rejection if available and otherwise cancels the request. Stopping cancels all pending approvals. An agent may act without asking GladTerm if it already has permission.
- Click [**Adapter**](images/native-chat-adapter.png) to see the event source, foreground program, sending method, hooks, and reason for any current pause. **Copy details** omits drafts and chat text. Press **F6** for read-only diagnostics and again to return to Chat. ACP servers communicate over standard streams and have no original TUI. If sign-in fails, resolve it in a regular terminal and reopen the session.
- [Chat hooks](worker.md#add-lua-hooks-to-built-in-chat) can process messages before submission and before display. `event.harness` is the NAME from the launch command. If a hook rewrites your input, submit it again to confirm. **F5** rebuilds the Chat view and hooks without starting a second agent or resending messages.
- Use `--cd DIR` to set the working directory and `--detach` to start in the background. After closing the window, use `gladterm attach ID` to reattach to the same running session. Resolved approvals never reappear as actionable requests. End the session with `gladterm close ID`. This launch method does not support `--socket` forwarding.

### Lifecycle and data

The same local daemon manages each [ACP helper process](../src/bin/gladterm-acp/main.rs) and its diagnostic terminal. Each helper starts one agent, creates one new session, and handles at most one turn at a time. It provides a control socket in the private session directory. The UI verifies the peer process. The helper checks the turn and the current approval ID. The UI fetches approval details on demand from the running helper. Replaying a log cannot grant permission. This design trusts local programs running as the same system user and cannot isolate a malicious process running under that account. Start only programs you trust.

The event file stores assistant replies, submission markers, tool IDs and statuses, approval sequence numbers, reported configuration identifiers, usage and plan summaries, and errors in plaintext. The launch directory is provided separately when connecting. Only the sending tab keeps the original prompts, with the most recent 32 available for redrawing. Replies and errors may also contain sensitive information. If you close the window and reconnect, placeholders appear for submitted prompts. The helper [reclaims old turns](#long-conversations-and-search) as you work. If it runs out of space within a turn, check the last request before starting another session. Closing the session on the daemon removes the directory. The agent manages its own history and credentials.

Each single-line protocol message can be up to 8 MiB. Up to 16 approval requests can be pending at once. GladTerm disables approval when request details exceed 16 KiB. Startup times out after 45 seconds. If the agent fails to acknowledge a stop request within 12 seconds, the connection closes. Check the state of your project before continuing.

GladTerm currently supports ACP v1 over standard streams, plain-text conversations, tool status, and one-time approvals. Interactive ACP sign-in, loading agent-side history, images, model switching, and client file and terminal RPCs are unavailable. The PTY is for diagnostics only and never sends messages. If you need to sign in or resolve a missing local dependency, use the original program.

### Reproducing the tests

Tests ran with an isolated HOME, Xvfb, and Mesa software rendering, using the original OpenCode 2.0.32, Claude Agent ACP 0.117.1, and Codex ACP 2.15.0. A local HTTP test server supplied model responses. Cloud models, subscriptions, and real accounts were outside the scope of these tests. [Build GladTerm](../native-ui/README.md#build-and-run), put the relevant programs and bridges on PATH, then run these commands from the repository root.

```bash
python3 -m unittest -v tests.test_acp tests.opencode_children
native-ui/tests/run.sh native-ui/tests/acp_status.py
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/agent_workspaces.py
native-ui/tests/run.sh tests/opencode_acp.py
native-ui/tests/run.sh tests/opencode_acp.py --reattach
native-ui/tests/run.sh tests/acp_bridges.py claude
native-ui/tests/run.sh tests/acp_bridges.py codex
python3 -m unittest tests.test_acp
```

The [OpenCode tests](../tests/opencode_acp.py) cover real multiline input, copying during streaming, cancellation, rejection, and one-time permission to write a temporary file. They also cover closing and reattaching the window during an approval, loading hooks, and redrawing. The [bridge tests](../tests/acp_bridges.py) check actual submission and clipboard results. The [protocol error tests](../tests/test_acp.py) use a purpose-built peer to exercise wrong sessions, revocation, stale buttons, reused sequence numbers, and incompatible versions.

## ACP and the original program

Input for an [ACP prompt turn](https://agentclientprotocol.com/protocol/v1/prompt-turn) requires an explicit session. To view an existing session, give Reader the notifications filtered by the existing client. Append records in the format below. Storing full text has privacy implications. Keep requests, credentials, and full communication logs out of plugins.

```json
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"example","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hello"}}}}
```

The [built-in implementation](../native-ui/src/agent.rs) displays only text and [tool titles and statuses](https://agentclientprotocol.com/protocol/v1/tool-calls). It omits reasoning, user input, tool arguments, and results. Tool updates use `toolCallId`. Reader separates adjacent text by [messageId](https://agentclientprotocol.com/protocol/v1/schema) and keeps consecutive chunks together when IDs are absent. A user message or another tool block starts a new segment. If the input file lacks message boundaries, Reader may be unable to reconstruct individual replies.

A [single-turn experiment](../research/codex-live/README.md#test-acp-separately) started a separate session with codex-acp 0.16.0. The first text chunk was an adapter warning. The next 14 chunks formed the reply. None had message IDs or separating newlines. The window shows the original sequence as **Agent stream** without guessing from the text which part came from the model. A manually specified notification file supports reading only. To submit, cancel, or approve, use [two-way ACP](#two-way-acp).

## Constraints and counterexamples

1. **The host enforces read-only mode.** In GPUI, `--observe` affects only Reader. Even when a plugin requests editing, Reader provides no way to send a draft on either the normal or alternate screen. The original view still accepts input. Tests covered this with real Bash and Vim sessions. A manually selected generic plugin still pauses on the alternate screen or when the application takes over the mouse. An automatically matched adapter can offer a separate draft. A read-only view cannot restrict the system privileges of a trusted Python script.
2. **Never grant permission based on screen text.** A local model once produced XML resembling a permission request. The protocol contained only `agentMessage`, and the original TUI showed no approval prompt. An active helper thread also reported `idle`. Determine status from the thread and turn, and treat model output as ordinary text. Even when an approval event arrives, the event viewer only directs you to the original screen to confirm. A missing event cannot establish failure or justify resending.
3. **Screen updates and events can arrive at different times.** In the Codex experiment, the TUI and observer share a separate app-server from startup and support just one thread. Subscription may occur after the first message. GladTerm assembles the current turn by `turnId` and `itemId`, replacing incremental updates with complete items. Reader with a manually attached file keeps only the current turn. Chat keeps the most recent turns. Only unit tests covered interleaved items. Real concurrent tasks, approvals after reconnection, and thread switching still need testing. The reviewed bridge must keep control of the connection. Never hand it to a regular UI plugin.
4. **Replay has no side effects.** When Reader opens, the [event reader](../native-ui/src/feed.rs) starts watching the file before reading it and delivers complete newline-terminated records independently of PTY redraws. Pressing F5, reopening Reader, or switching back to the tab starts a new instance and rereads the history. Closing the view releases the watcher and plugin while upstream collection continues. The built-in display never triggers commands. Manually attached files are limited to 1 MiB. Each document can contain up to 200 blocks, 65,536 code points, and 64 inline copy buttons. Custom event writers must only append. Detected truncation, replacement, or a parse failure pauses input. An in-place overwrite followed by rapid growth may go undetected. Earlier Python experiments with [Codex](../plugins/turns.py) and [Claude Code](../plugins/claude.py) relied on screen refreshes and remain available for comparison.
5. **When to expand editing permissions.** Consider one-time draft insertion only after testing how the target version's collaboration API handles rejection during editing, cursor movement, multiline paste, dialogs, disconnection, and interruption. Use only interfaces the target app explicitly supports for file and image attachments. If the API exposes only a visible string with no way to conditionally replace it atomically, keep separate drafts and let the user review the handoff.
