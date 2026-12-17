# <img src="assets/gladterm.svg" width="36" alt=""> GladTerm

[简体中文](README.zh.md) · [User guide](docs/guide/README.md) · [CLI and Lua](docs/cli.md) · [Actions](docs/actions.md) · [MCP](docs/mcp.md) · [Extensions](docs/extensions/README.md) · [Coming from WezTerm](docs/wezterm.md)

**Linux preview · `0.1.0-alpha.1` in development** · [Release checklist](TODO.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [License](LICENSE) · [Notices](NOTICE.md)

GladTerm is a programmable Linux terminal built with Rust and GPUI. Arrange terminals, files and Git changes side by side, close the window while a build runs, then reconnect to the same shell. A background service keeps each program, its pseudoterminal (PTY) and its screen alive.

Press **F6** to open Reader, where text reflows to fit the window. Quote a passage into a local draft and press **F6** again to return to the live terminal. The default launcher and Reader run in Rust. Building the desktop needs Python 3. Running it does not.

[![Four GPUI tabs with inline links in Bash output and a separate local draft](docs/images/native-tabs.png)](docs/images/native-tabs.png)

## First launch

Install the [desktop dependencies and Rust 1.100.1](native-ui/README.md) for GPUI. Run these commands from the repository root on Linux. The build was tested on Ubuntu 26.04.1 x86-64.

```sh
cargo build --release --locked
./native-ui/build.sh
./gladterm open
```

1. In the new shell, run `cat tests/guide.txt`. Press **F6** and click **Copy** beside a link. Select some text and click **Quote selection**. The buttons wrap with the text and stay out of the copy.
2. Press **F6** again. Hover over **+**, choose **Split right**, then click **Terminal**. Use **Ctrl+Shift+Space** to [switch panes](docs/images/native-panes.png). Use **Ctrl+Shift+P** to find `pane.balance` and press **Enter** to give the panes equal space.
3. Close the whole window and discard the sample draft when prompted. Run `./gladterm list --details` in the original terminal to see both sessions. Run `./gladterm` to [reopen the split](docs/guide/workspace.md#restore-a-window) and continue in the same shells.

### Install for your Linux account

Run `./scripts/install.sh` after building. Open **GladTerm** from the desktop menu or run `~/.local/bin/gladterm`. On first launch you get a shell with **Sessions** selected and **Files** next to it in the left dock. Later launches restore your last window when possible. For a fresh shell, right-click the launcher and choose **New terminal window** or run `gladterm open`. The installer leaves your `PATH` and shell settings alone.

See the [Linux preview and rollback guide](docs/linux-release.md). To keep work separate from development, install [GladTerm Daily](docs/daily.md) with `./scripts/install.sh --daily`. Start **GladTerm Daily** from the app menu or run `~/.local/bin/gladterm-daily`. It keeps its own binaries, settings, plugins, layouts and sessions. Try the [beginner’s guide to customizing Daily](docs/customize.md) to open three shells with one script or build a panel of favorite commands.

Enable optional [Bash or Zsh completion](docs/cli.md#shell-completion) to finish launcher flags and window action names with **Tab**.

## Everyday controls

Click the logo for the app menu. Drag the empty title bar to move the window. The buttons on the right minimize, maximize or restore, and close. Use **Toggle fullscreen** in the command palette for full screen. Floating panels dim the panes behind them and take keyboard and mouse input.

Click **+** for a new shell tab. Hover over **+** to [choose what opens where](docs/guide/workspace.md#launch-a-tab-or-split). The bottom row defaults to **New tab**. To split the current pane, choose left, right, above or below. Then click **Terminal** or a local agent. Hover over **New pane** beside **+** for **Sessions**, **Files**, **Editor** or **Git**. This menu defaults to **Split left**. Click the button itself to add missing Sessions and Files tabs to the left dock. **Esc** cancels.

| Default shortcut | What you can do |
|---|---|
| Ctrl+Shift+P | Search the [command palette](docs/images/native-commands.png) by name, [action ID](docs/actions.md) or shortcut. |
| Ctrl+Shift+X | Open Plugins. |
| Ctrl+Alt+K / Ctrl+Alt+H | Edit shortcuts or open Help. |
| Ctrl+, | Open [Settings](docs/theme.md). Use **Ctrl+Tab** to switch between **Appearance** and [Fonts & layout](docs/images/native-fonts.png). |
| Ctrl+Shift+T / Ctrl+Shift+W | Open a shell tab or close the selected view. Closing a terminal detaches it and keeps its session running. |
| Ctrl+Tab / Ctrl+PageUp / Ctrl+PageDown | Cycle tabs or switch to the previous or next tab. **Ctrl+Alt+1** through **Ctrl+Alt+9** jump by position. |
| Ctrl+Shift+Page Up / Ctrl+Shift+Page Down | Move the active tab left or right. |
| Ctrl+Shift+R / Ctrl+Alt+P | Rename the current tab or [search open tabs](docs/images/native-tab-search.png) in this window. |
| Ctrl+Shift+Space | Focus the next pane. You can also find **Focus next pane** in the command palette. |
| Ctrl+Shift+B / Ctrl+Shift+K | Browse [Files](docs/guide/workspace.md#browse-local-folders) or open the [Editor](docs/guide/workspace.md#edit-a-local-file) for text, hex and images. |
| Ctrl+Shift+G | Review [Git history and diffs](docs/guide/workspace.md#inspect-git-changes) for a project or file. |
| Ctrl+Shift+M | Open [Inbox](docs/guide/workspace.md#read-notifications) to review notifications and jump to a session. |
| Ctrl+Shift+O / Ctrl+Shift+H | Open [Sessions](docs/guide/workspace.md#sessions-and-inbox) to find agents or terminals by workspace or launch directory. Use [Hosts](docs/remote.md) for pairing and SSH. |
| Ctrl+Shift+F | [Search in terminal](docs/images/native-find.png). Select with **↑** or **↓**, copy the line with **Ctrl+Shift+C** or jump with **Enter**. In [Chat](docs/agents.md#long-conversations-and-search), search recent replies and press **Enter** to copy a line. In either panel, press **Alt+Q** for [Quick Select](docs/guide/quick-select.md). |
| Ctrl+Z / Ctrl+Shift+Z | [Undo or redo](docs/guide/editing.md) in a Reader or Chat draft. |

Left-click the magnifying glass beside **New pane** to open **Search**. Press **Tab** or **Ctrl+Tab** to switch between **Search tabs** and **Search in terminal**. [Search terminal output](docs/guide/quick-select.md#choose-terminals) in the current terminal (**Alt+1**), all terminals in this window (**Alt+2**) or selected terminals (**Alt+3**). Press **F5** to refresh.

Drag a tab to reorder its panes as a group. Middle-click a tab or click its **×** to close its tools and detach its terminals. The sessions keep running. Closing the last tab opens **Sessions** beside the empty workspace. Select a row and press **Enter** to reconnect.

Right-click a tab to rename it or close other tabs. **Close tab and session** [ends the programs](docs/guide/workspace.md#close-panes-and-tabs) in that tab and removes their terminal history after confirmation. You need control of every terminal session in that tab. Press **Esc** to cancel.

In Settings, follow the system language or search [42 interface languages](docs/languages.md) by native name, English name or two- or three-letter language code. OpenCC generates Traditional Chinese from Simplified Chinese using its Taiwan phrase dictionary.

Drag a pane header onto another pane’s edge to split it or onto its center to [stack the views](docs/guide/workspace.md#arrange-existing-views). You can drag a tool out of a pinned dock the same way. Each tool has one location per window. Choosing it from **New pane** moves it. Its shortcut focuses it where it is or opens it in a dock. Find [custom Lua views](docs/worker.md#add-a-custom-docked-view) by name in the command palette.

In **Files**, drag an entry onto a highlighted folder to move it. Right-click a folder and choose **Change terminal directory** to switch directories at the shell prompt. Select a file in **Files** or press **Ctrl+L** in **Editor** to enter its path. GladTerm recognizes text, binary files and images, including animated GIFs. In **Text**, double-click a word to select it. Use the status bar to choose a language for highlighting or change the encoding. Press **Ctrl+G** to go to a line or **Ctrl+F** to find text. Use **Hex** to overwrite bytes. **Ctrl+S** saves your edits.

- Double-click a word or triple-click a line. Use **Ctrl+Shift+C** and **Ctrl+Shift+V** to copy and paste. Right-click a selection to copy, or an editor to cut, copy, paste or select all. Hold **Shift** to override mouse capture.
- Hold **Shift** with **PageUp** or **PageDown** to scroll, **Home** or **End** to jump to the oldest or latest output. Use `Ctrl+=`, `Ctrl+-` and `Ctrl+0` to enlarge, shrink and reset the grid font.
- On X11, shortcuts work directly when Fcitx5 reports it is inactive. If a yellow prompt appears, finish choosing a candidate and follow the footer to confirm with **Esc**. External input methods can also require **Paste once** on the grid. See [input method tests and limitations](research/ime/native.md).

The default grid renders static direct Kitty RGB, RGBA and PNG images and iTerm2 inline PNGs. Ctrl-click an OSC 8 web link to open it. Ctrl+Shift+Up and Ctrl+Shift+Down move between OSC 133 prompts. Applications can request Kitty enhanced keys or xterm modifyOtherKeys. OSC 7, 9, 777 and 7501 supply directory, progress, notification and activity hints. Chat shows live terminal attachments separately from agent messages.

## Control a local window

With one local window open, run these commands from another terminal in the checkout. The [example script](examples/window.lua) opens a **Development** tab with three shells. The final command lists the new layout.

```sh
./gladterm cli list-windows
./gladterm lua examples/window.lua "$PWD"
./gladterm cli list
```

To open several projects side by side, run `./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"`. The [multi-project script](docs/automation.md#open-several-projects-together) opens a tab with two shells per directory.

Run `./gladterm actions` for available commands and `./gladterm cli perform pane.rotate` to rotate the panes. With several windows open, put `--window PID` after `cli` or `lua` to target the PID from `list-windows`, as in `./gladterm cli --window PID list`. See [CLI and Lua](docs/cli.md) for startup layouts with `window.lua`.

The [MCP server](docs/mcp.md) exposes window metadata by default. An explicit `--window PID --layout` also allows focus and layout changes in that window. See [automation](docs/automation.md) for scope and permissions.

## Reader and local drafts

Print Markdown with fenced code or run `git diff`, then press **F6** for [highlighted code and diff line numbers](docs/images/native-rich-reader.png). Click a heading to fold a card or **Changes only** to hide context. Drag and press **Ctrl+C** for visible text. The card's **Copy** and **Quote** use the full block.

1. Try `/upper hello` in **Local draft** and click **Transform**. The result stays in your draft. Click **Review paste** to inspect the original screen.
2. **Choose Paste once only when the foreground program is editing text.** GladTerm adds no Enter, but even a single character can trigger a command. In Bash, press **Ctrl+C** to discard the test input.
3. **F5** reloads Reader. **F6** returns to the terminal, where **Shift+F6** sends F6 to the application. Programs using the alternate screen or capturing the mouse can require the grid. If a plugin fails, follow the footer to resume typing.

| Quote selected Bash output from the sample file | Review the terminal after transforming a draft |
|---|---|
| [![Quote](docs/images/reader.png)](docs/images/reader.png) | [![Review](docs/images/review.png)](docs/images/review.png) |

In an editable Reader, press **Ctrl+S** to save a draft and **Ctrl+R** to [search this tab’s draft history](docs/images/native-draft-history.png). Type at least three characters and press **Tab** to accept a matching prefix. The Bash example also supports [slash commands](docs/images/native-slash-commands.png). Type `/br` on an empty line and press **Tab** to insert `git branch --show-current` into the draft. See [history and completion](docs/worker.md#draft-history-and-completion).

Run `command codex` in a shell to bypass the Chat shortcut and wait for the original input box. Press **F6** to compose a [multiline draft](docs/images/native-prompt-codex.png). Review the target before pasting, then decide whether to submit in Codex. If the prompt contains text or GladTerm cannot confirm an empty prompt, use **Copy draft**. See [matching limits](docs/agents.md#handing-a-draft-to-the-original-app) and [custom Lua adapters](docs/worker.md#select-an-adapter-by-foreground-program).

## Chat and agent tools

Install and sign in to the original CLI first. In a new default Linux Bash or Zsh pane, type `claude`, `codex` or `opencode` to use Chat in the same terminal. **F6** shows the original Claude Code or Codex TUI, or ACP diagnostics for OpenCode. Exit the program to return to your shell. If the agent exits while Chat is open, GladTerm pauses typing and keeps your draft in the tab. Click the terminal to continue in the shell. See [shell shortcuts](docs/agents.md#bash-and-zsh-shortcuts) for aliases, other ACP servers and opt-out.

When you start Claude Code or Codex from the shell in this pane, GladTerm gives the agent a separate PTY. Unread messages stay off the shell input queue when the agent exits. Upgrade the service and launcher together.

In a local tab, hover over **+** or use a shortcut to open Chat in the current tab's launch directory. Your existing program and draft stay in their pane.

The launcher shows Claude Code, Codex, OpenCode and other [ACP agents](docs/acp-agents.md) only when it finds their executables. It checks the desktop PATH, `~/.local/bin` and the default Node.js installation managed by NVM. Reopen the menu after installing an agent. Detection does not run the program.

In managed Claude Code or Codex Chat, type `/mo` and press **Tab** to see [native command suggestions](docs/agents.md#native-commands-in-chat). Submit `/model` to open the CLI's picker. A single line starting with `!` can run a shell command immediately. Press **F6** to return to Chat.

| Program | New tab | New window |
|---|---|---|
| [Codex](docs/images/native-chat-codex.png) | Ctrl+Shift+D | [`./gladterm codex`](docs/agents.md#launching-codex-in-one-step) or `./gladterm codex --cd ~/project` |
| [Claude Code](docs/images/native-chat-claude.png) | Ctrl+Shift+A | [`./gladterm claude`](docs/agents.md#launching-claude-code-in-one-step) or `./gladterm claude --cd ~/project` |
| [OpenCode](docs/agents.md#two-way-acp) | Hover over **+** → **New OpenCode** | `./gladterm run opencode --acp` |

To find an existing agent, open **Sessions** with **Ctrl+Shift+O**, press **T** and choose **Agents**. Select a session and press **Enter**.

The Claude Code and Codex launchers connect to local session events. Claude Code uses per-session hooks. Chat opens when GladTerm recognizes an empty prompt. **Enter** sends when enabled, **Shift+Enter** adds a line and **F6** returns to the original CLI for commands, approvals and full status. Reattaching to a managed Codex session reconnects its event stream. **Replies can remain on disk in plaintext until session removal.** Both adapters accept [Lua hooks before sending and displaying messages](docs/worker.md#add-lua-hooks-to-built-in-chat).

- The Chat composer grows as you type and scrolls inside the pane for longer drafts. In **Fonts & layout**, set message and input sizes independently or choose **Full width**.
- **Sending paused?** The [Adapter panel](docs/images/native-chat-adapter.png) shows the event source, foreground app, send method, hook status and reason. **Copy details** copies just the panel information. If the connection drops during a send, look for **Delivery unknown…** after you reconnect and check the terminal before sending again.
- [Task lists and tables](docs/images/native-chat-markdown.png) show checkboxes, alignment, emphasis and inline code. Copy a table selection as tab-separated text for a spreadsheet. Choose **Copy** for the full Markdown or **Copy code** for just the code. Tables wider than eight columns or containing links, images or HTML keep their text layout.
- Codex, Claude Code and ACP events can produce [tool cards](docs/agents.md#tool-call-cards). Press **Ctrl+Shift+E** and choose [Follow up…](docs/agents.md#asking-a-follow-up-about-a-tool-call) to add a question to the draft. Lua and Rust plugins share these [task cards](docs/worker.md#task-cards). The [Bash adapter](docs/worker.md#write-a-launch-adapter) shows how to customize questions.
- For [two-way ACP](docs/agents.md#two-way-acp), run `./gladterm run opencode --acp` to ask questions, inspect tool requests and approve once or deny. **Stop** interrupts generation. **F6** shows diagnostics. Claude and Codex bridges are optional. Start with `--native` if you need to switch back to the original TUI.
- To choose a local event file, run `./gladterm attach 1 --events /absolute/path/session.jsonl` on the controlling computer. GladTerm reads only the file you specify and skips automatic history searches. Use [Codex, Claude Code bridge or ACP notifications](docs/agents.md), or [map a custom format with Lua](docs/worker.md#read-your-own-event-file-with-lua).

For the original CLI without managed observers, use `./gladterm open -- codex` or `./gladterm open -- claude`. You can start other installed programs the same way, such as `./gladterm open -- vim`. Applications keep their own sign-in and permission flows.

| Claude Code 2.1.346 theme picker | Read-only Reader for the same running process |
|---|---|
| [![Grid](docs/images/claude-grid.png)](docs/images/claude-grid.png) | [![Reader](docs/images/claude-reader.png)](docs/images/claude-reader.png) |

Pressing **↓** focused **Dark mode** while **Auto** stayed selected. The code is Claude's own color sample. This capture involved no login, model request or approval. The projection recognizes the tested English first-run screen. Use an isolated test to reproduce it and keep your own settings intact.

[Codex with a local model](docs/agents.md) has been tested with live questions, streaming replies, reading, interruption and F6 switching on the same PTY. [Claude Code tests](research/claude-live/README.md) covered two turns with fixed local replies. Cloud conversations remain unverified.

## Extend GladTerm

Start with the [extension guide](docs/extensions/README.md) and [extension points and permissions](docs/worker.md#extension-points). Press **Ctrl+Shift+X** for [Plugins](docs/images/native-plugins.png). Choose **Install / update…**, select a trusted Lua or JSON file and review changes before confirming an update. Select the script and click **Apply**. Stack JSON rules or choose **Disable** to give F6 back to the program. See [plugin management](docs/worker.md#manage-plugins-for-the-current-tab).

| Example | Try it |
|---|---|
| [commands.lua](plugins/commands.lua) | Group output by command and move the draft to the right in [wide windows](docs/images/native-split.png). **Review diff** appends the question and patch to the draft. [Layout API](docs/worker.md#lay-out-the-output-and-composer) |
| [inline.lua](plugins/inline.lua) | Add [Copy and Ask…](docs/images/native-inline.png) beside ticket numbers. Choose **Ask…** and add a note to draft a question. [Inline actions](docs/worker.md#add-actions-next-to-text) |
| [review.lua](plugins/review.lua) | Click a [summary field](docs/images/native-card-layout.png) to copy a line range. **Test plan** drafts a question. [Review…](docs/images/native-form.png) and **Explain…** open different forms. [Fields and buttons](docs/worker.md#arrange-information-fields-and-buttons) · [Lua and Rust forms](docs/worker.md#add-a-form-to-a-card-action) |
| [Draft actions](docs/images/native-actions.png) | With [review.lua](plugins/review.lua) active, enter text and press **Alt+1** to add a review request or **Alt+3** to remove the prefix. [Rust API](native-ui/plugin-api/src/lib.rs) · [Add actions](docs/worker.md#add-draft-actions) |
| [JSON rules](docs/extensions.md) | Add `--rules plugins/guide.json` after `open` to style paragraphs and add copy buttons for Chinese and Greek text. |

### Connect a program

Read the [Bash example](plugins/status.adapter.lua) first. Launch adapters can execute local commands.

```sh
./gladterm plugin install plugins/status.adapter.lua
./gladterm run status
```

Run `true` and `false` in the new window. **F6** shows two exit-status cards. Open the [draft with templates](docs/images/native-adapter-input.png) with **Ctrl+Shift+E**. **Alt+1** inserts `pwd`. Press **Ctrl+A**, then **Alt+2**, to get `help pwd`. Review the original terminal before choosing **Paste once**. Press Enter yourself when ready. See [launch adapters](docs/worker.md#write-a-launch-adapter).

Write a [NAME.chat.lua adapter](docs/chat-adapters.md) to reuse messages, Markdown, tool cards, a separate composer and Lua hooks. In the local Plugins panel select an installed adapter and click **Open Chat tab**. Try the [single-line direct send sample](plugins/length.chat.lua) or [OpenCode 2](plugins/opencode/README.md). The [OpenCode example](docs/images/native-chat-opencode.png) sends from the original screen. Use ACP for direct Chat input.

### Run a script for each new terminal

On the service host, save this as `~/.config/gladterm/startup.lua`. An absolute `XDG_CONFIG_HOME` replaces `~/.config`. The script runs once per new PTY. Switching views or tabs and reconnecting leave the program running. Without the file, the program starts directly.

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

You can also compile a [Rust startup program](examples/startup.rs) and set `GLADTERM_STARTUP_EXEC` to its absolute path in the service environment. It takes precedence over Lua. Both run with your account's permissions. See [startup configuration, recovery and timings](docs/startup.md).

## Sessions and the service

In [Sessions](docs/guide/workspace.md#find-and-organize-sessions), press **Ctrl+F** to search, **G** to group by project or **F2** to rename a session. Press **Space** to mark rows, then **Alt+A** to attach the available ones. With a local Chat draft, choose **Keep draft & detach** to resume editing in the same window.

Local `gladterm`, `open`, `codex`, `claude` and `run` start the service on demand. Programs inherit the service's launch environment. Local `gladterm open` starts in your current directory. Use `gladterm open --cd ~/project` to pick another. New tabs inherit the launch directory even after a later `cd` in the shell.

Close the whole window with your tabs open. Run `./gladterm` to [restore your tabs](native-ui/README.md#restore-the-last-window), including splits, stacks, the focused pane and built-in docks. Tabs containing only built-in tools also reopen. Terminals reconnect to the same running service. If the saved sessions are gone and there are no tool panes to restore, you get a new shell. With the same service, a window you left empty reopens with its docks and no tabs. Use **Ctrl+Shift+O** to attach other sessions.

Use `./gladterm list --json` in scripts. Each ID belongs to one service instance. Replace `1` below with the ID from your list.

```sh
./gladterm open -- bash --noprofile --norc -i
./gladterm open --detach -- bash --noprofile --norc -i
./gladterm list
./gladterm attach 1
./gladterm attach 1 --rich --plugin "$PWD/plugins/lens.lua"
```

Run `./gladterm attach 1 --watch` in another terminal for a read-only view. In the original window, press **Ctrl+Shift+O** and choose **Release**. In the watcher, choose **Take control**. Only one connection can type, resize or scroll. Closing the controlling window releases control. The list shows `controlled` or `detached`. [Local and SSH handoff](docs/remote.md#hand-off-control-between-machines) use the same service. See also [mobile access](mobile/README.md).

For [Chat over SSH](docs/remote.md#pick-up-a-running-claude-code-or-codex-session), start `gladterm claude --detach` or `gladterm codex --detach` on the host. On the desktop, press **Ctrl+Shift+H**, connect to that host and select the session. Use **F6** to switch between Chat and the original program.

To [end a session](docs/guide/workspace.md#end-a-session), open **Sessions** and choose **End** for a running program or **Remove** for a finished one. **Both delete terminal history for everyone.** Press **Y** to confirm or **Esc** to cancel.

If the service is busy, detach an unused pane with **Ctrl+Shift+W** and retry. If `open` lost its reply, check `gladterm list` before launching again. Keep the same `--socket` option for that check. An explicit socket requires the selected service or tunnel. It disables local auto-start and fallback. The `attach`, `list`, `close` and plugin commands also leave a stopped service alone.

### Update or uninstall

Rebuild and rerun `./scripts/install.sh`. Open windows and the service keep their loaded versions. To switch the service, check `gladterm list`, save your work and remove each unneeded session with `gladterm close ID` (for example, `./gladterm close 1`). **Closing a session can terminate the program and discards its history.** Even an exited program retains its final screen. Once the list is empty, run `gladterm stop`. The next launch uses the new build.

To uninstall, stop the service when ready and run `./scripts/install.sh --uninstall`. It removes the installed files under `~/.local/lib/gladterm`, the command, icon and `${XDG_DATA_HOME:-~/.local/share}/applications/gladterm.desktop`. Running processes, configuration, plugins and saved window state remain intact.

### Run the service manually

Run `./gladterm serve` in a separate terminal for logs or a dedicated environment. Alacritty is the default engine. To try libghostty-vt 1.1.0, check the [engine requirements](docs/vt.md) and use these commands instead.

```sh
scripts/build-ghostty.sh
cargo build --release --locked --features ghostty
./gladterm serve --engine ghostty
```

Leave the service running and use `./gladterm` in another terminal. The GPUI grid resizes with the window. The optional GTK comparison client displays one session at its initial grid size. Install `python3-gi`, `python3-gi-cairo` and `gir1.2-gtk-3.0` and use `--ui gtk` with `open` or `attach`.

### Trust and lifetime

- Anyone with access to the Unix socket can launch programs as you. Keep it private and off the network. For a separate instance, use `./gladterm --socket /absolute/path/control serve` in a directory you own with mode `0700`. Use the same socket for clients. [SSH access and recovery](docs/remote.md) were tested over isolated loopback connections.
- Pressing **Ctrl+C** in a foreground service ends all its sessions. A crash, logout or reboot can also end them. A restart can clear a stale default socket that refuses connections. It cannot recover lost sessions.
- Load only trusted [plugins](docs/worker.md), including those written in Lua or Rust. They can see the viewport and may run with your account's permissions. Plain terminal mode starts no plugin interpreter. Handle credentials, login and sensitive confirmations on the original screen.
- A draft can contain multiple lines and quotes. Reviewed paste from a regular Reader accepts a single line of printable text. A recognized empty Codex prompt also accepts multiple lines. Both require bracketed paste and allow up to 8 KiB. Switching views keeps the draft. **Copy draft** remains available with a hidden editor, after program exit or after a plugin error. Closing the window loses local drafts. So does detaching, unless you choose **Keep draft & detach** for a local Chat.

## Development and research

Read the [architecture decisions and MVP scope](docs/conclusions.md) first. The [original architecture study](docs/architecture.md) records early assumptions. Later work covers the [terminal engine](docs/vt.md), [desktop client](docs/client.md), [agent integrations](docs/agents.md) and [plugin composition](docs/extensions.md). The core builds independently of the research projects. Each lists its own dependencies. Run their builds one at a time to limit memory use and thermal throttling.

<details>
<summary>Reproduce the automated tests</summary>

```sh
sudo apt install xvfb xauth xdotool xclip vim-tiny python3-numpy python3-pil python3-gi python3-gi-cairo gir1.2-gtk-3.0
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n gladterm
ruff check ui tests plugins bench
cargo build --release --locked --example startup
./native-ui/build.sh
tests/run.sh
```

`tests/run.sh` isolates Xvfb and HOME and keeps input off your desktop. The optional Claude Code test requires a standalone local CLI. It uses arrow keys and local views and leaves CLI networking enabled. The test skips if Claude is absent. The capture option below updates `docs/images`.

```sh
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_CAPTURE=1 tests/run.sh tests.test_window
```

[GPUI tests and resource measurements](native-ui/README.md#checks) include Vim file saves, Claude theme changes, Bash recovery and clipboard use. Run `native-ui/tests/run.sh native-ui/tests/install.py` for install, upgrade and removal in an isolated HOME and Xvfb. Chinese input uses a separate real input method experiment. This project has no web client or browser test suite.

The original run extracted the distribution's Xvfb package into a temporary directory. If X11 libraries and xauth are already available, you can add it to the current shell's path before testing.

```sh
tools=$(mktemp -d)
(cd "$tools" && apt download xvfb && dpkg-deb -x xvfb_*.deb .)
export PATH="$tools/usr/bin:$PATH"
```

</details>

<details>
<summary>Benchmarks and experiments</summary>

| Question | Results and methods |
|---|---|
| Memory for a whole window with 1 or 20 Bash sessions | [GladTerm and WezTerm on the same display](bench/window_pss.md) |
| 100 tabs with 12 background redraws | [Threads, memory and key echo](bench/desktop.md#the-cost-of-multiple-tabs-in-one-window) · [GPU memory and screenshots](research/display/README.md#100-tabs-in-one-window) |
| GPUI and GTK, Intel graphics, hidden and multiple windows | [X11](bench/desktop.md) · [Wayland](research/display/README.md) |
| Variable-height lists and input methods | [Layout](research/layout/native.md) · [Chinese input](research/ime/native.md) |
| Two engines on real PTYs, incremental frames and slow readers | [50 sessions](bench/engines.md) |
| Recording differences checked against xterm | [Control sequences and double-width text](research/replay/README.md) |
| History compression, zoom, caching and FFI | [First scrollback](research/history/README.md) · [Visible rows](research/ghostty-export/README.md) |
| Key-to-display latency and plugin reflow | [X11 pixel sampling](bench/gui.md) |
| 50 Bash sessions, heavy output, slow readers and cleanup | [Service](bench/daemon.md) · [100 sessions and 12 redraw streams](bench/engines.md) · [Long runs](bench/soak.md) |
| Agent integration and service failure | [Local models](research/inference/README.md) · [Codex](research/codex-live/README.md) · [Claude Code](research/claude-live/README.md) · [Service crashes](docs/client.md#disconnections-and-daemon-restarts) |
| Declarative rules and isolation | [Overlaps](research/rules/README.md) · [Python call chain](research/chain/README.md) · [Wasm limits](research/isolation/README.md) |
| Chunking, reflow, 45 recordings and licensing | [Three terminal engines](research/engines/README.md) |
| tmux, WezTerm, tty7, Rex and the first scrollback memory spike | [Multiplexing](research/mux/README.md) |
| GPUI and GTK, glyphs, input timing and platform choice | [Native GUI](research/gui/README.md) |
| Chinese preedit, focus loss and unintended sends | [Fcitx5 Rime](research/ime/README.md) |
| Plugin runtimes, batching and isolation | [Rust, Lua, Wasm, Node and Python](research/runtime/README.md) |
| Risks of rewriting PTY bytes | [Bash control sequences](research/middleware/README.md) |
| Character grids, free layout and selection | [xterm.js, Pango and GTK](research/layout/README.md) |
| Official Claude and Codex APIs and observable events | [Original CLI experiments](research/harness/README.md) |

</details>

GladTerm is licensed under [Apache-2.0](LICENSE). See [third-party notices](NOTICE.md) for dependencies, tools and artwork under their own terms. Run `./gladterm --version` to identify a build. A build from a Git checkout also prints its commit.
