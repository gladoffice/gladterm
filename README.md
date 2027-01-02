# <img src="assets/gladterm.svg" width="36" alt=""> GladTerm

[简体中文](README.zh.md) · [Website](https://gladterm.com/) · [User guide](docs/guide/README.md) · [CLI and Lua](docs/cli.md) · [Actions](docs/actions.md) · [MCP](docs/mcp.md) · [Extensions](docs/extensions/README.md) · [Coming from WezTerm](docs/wezterm.md)

**Linux x64 and ARM64, macOS and Windows previews · `v1.0.0-beta.1` beta** · [Release checklist](TODO.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [License](LICENSE) · [Notices](NOTICE.md)

GladTerm is a programmable terminal built with Rust and GPUI. It is made for Linux first, with early previews for macOS and Windows. Arrange terminals, files and Git changes side by side, close the window while a build runs, then reconnect to the same shell. A background service keeps each program, its pseudoterminal (PTY) and its screen alive.

Start in Terminal. For a supported agent, click **Chat** to read messages, inspect tool calls and compose a reply.

## Try the preview

[Find Linux x64 and ARM64 packages on GitHub Releases](https://github.com/gladoffice/gladterm/releases). Use the installation instructions for the tag you download. Choose **deb** for Ubuntu or Debian, **rpm** for Fedora or **pkg.tar.zst** for Arch Linux. To run without sudo, launch the **AppImage** or install the **tar.gz** archive in your home directory. Before installing, [verify the signed build provenance](docs/linux-release.md#verify-the-download) for your download. The packages include the desktop, command-line tools, shell integration, fonts and themes. You can also [build from source](#first-launch). Install agent CLIs separately. Read the [preview notes and known limits](docs/alpha-notes.md) before upgrading and see [what stays compatible](docs/compatibility.md).

For a per-user installation, [review the installer](https://gladterm.com/install.sh) and run the following command. It verifies the archive for your CPU and installs GladTerm in `~/.local` without sudo.

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

With [Nix flakes](docs/linux-release.md#run-or-install-with-nix), use `nix run github:gladoffice/gladterm` to try GladTerm or `nix profile add github:gladoffice/gladterm` to install it. Both methods use the published Linux binaries.

**On a Mac?** The release also has an early, unsigned preview for macOS 11 or later. It was tested on macOS 11 and 15 with Intel, and with Apple silicon only on GitHub's Macs. Follow [GladTerm on macOS](docs/macos.md) to check and open it.

**On Windows 11?** There is a new preview for x64 and ARM64 with an installer and a portable ZIP. It has hardly been tried on real computers. The installer is not signed, so SmartScreen warns about an unknown publisher. Follow [GladTerm on Windows](docs/windows.md) to check and open it, and read what is missing.

**Using dev.3?** Choose the **tar.gz** archive. The dev.3 deb and rpm packages prevent regular users from launching GladTerm. See the [upgrade and rollback guide](docs/linux-release.md#install-a-system-package).

Use [private reporting](https://github.com/gladoffice/gladterm/security/advisories/new) for security issues. For other bugs, include the output of `gladterm --version` and steps using sample data.

## First launch

Install the [desktop dependencies and Rust 1.100.1](native-ui/README.md) for GPUI. Run these commands from the repository root on Linux. The reference system is Ubuntu 26.04.1 x86-64.

```sh
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

1. Run `cat tests/guide.txt`. Select a line and press **Ctrl+Shift+C** to copy it.
2. Hover over **+**, choose **Split right**, then click **Terminal**. Use **Ctrl+Shift+Space** to switch panes.
3. Close the window, choose **Keep running** and run `./gladterm list --details` in the original terminal to see both sessions. Run `./gladterm` to restore the workspace.

### Install for your Linux account

Run `./scripts/install.sh` after building. Open **GladTerm** from the desktop menu or run `~/.local/bin/gladterm`. GladTerm starts with one terminal. Later launches restore your last layout when possible. Click **New pane** to add **Files**, **Git** and **Sessions** on the left. To open a fresh shell without replacing the saved layout, right-click the launcher and choose **New terminal window** or run `gladterm open`. The installer leaves your `PATH` and shell settings alone.

See the [Linux preview and rollback guide](docs/linux-release.md). Try the [beginner’s guide to customizing GladTerm](docs/customize.md) to open three shells with one script or build a panel of favorite commands.

Enable optional [Bash or Zsh completion](docs/cli.md#shell-completion) to finish commands, options and action names with **Tab**.

## Everyday controls

Click the logo to open **Settings** in its own window. Press **Ctrl+Shift+P** for the command palette, which finds actions by name, such as **Toggle fullscreen**.

- Click **+** for a new shell tab. Click **New pane** to add **Files**, **Git** and **Sessions** to the left dock. It opens only the missing tools. Files opens first and follows the working directory of the active local terminal. With no terminal selected, Files starts at `/`. Click the path or the icon before it to [change the project of **Files** and **Git**](docs/guide/workspace.md#change-the-project-of-files-and-git) or [follow any running local session](docs/guide/workspace.md#follow-a-terminal), including a shell in another window or one with no open tab.
- Hover over **+** for programs or **New pane** for tools. [Choose a destination](docs/guide/workspace.md#launch-a-tab-or-split), then click a program or tool. Both menus offer four split directions, **New tab** and **New window**. Choose a tool again to create another instance. Tools can also stay pinned to the left, right or bottom across tabs. Each Files pane can [open files in a specific editor](docs/guide/workspace.md#choose-an-editor-for-a-file-tree), even in another window. **Esc** cancels.

On a Mac, most of these shortcuts use Command instead of Ctrl, for example **Command+N** for a new window. **Ctrl+Tab** stays the same. See the [macOS keyboard table](docs/macos.md#keyboard) for those that differ.

| Default shortcut | What you can do |
|---|---|
| Ctrl+Shift+P | Search the command palette by name, [action ID](docs/actions.md) or shortcut. |
| Ctrl+Shift+X | Open Plugins. |
| Ctrl+Alt+K / Ctrl+Alt+H | Edit shortcuts, with [several keys for one action](docs/guide/configuration.md#keyboard-shortcuts) if you like, or open Help. Use **Reset all keys** in Keyboard shortcuts to restore the default bindings. |
| Ctrl+, | Open [Settings](docs/theme.md). **Ctrl+Tab** cycles through Appearance, Fonts & layout, Terminal, Chat mode, Agents, Language, Hosts, Plugins, Keyboard shortcuts, Search, Tools & Notifications, CLI permissions and About & updates. **Ctrl+1** through **Ctrl+9** and **Ctrl+0** open the first ten directly. |
| Ctrl+Shift+T / Ctrl+Shift+W | Open a shell tab or close the selected view. Choose **Keep running** to reconnect later. |
| Ctrl+Shift+N | Open a new window with a shell in the folder of the last active terminal. In Files, it creates a folder. |
| Ctrl+Tab / Ctrl+PageUp / Ctrl+PageDown | Cycle tabs or switch to the previous or next tab. **Ctrl+Alt+1** through **Ctrl+Alt+9** jump by position. |
| Ctrl+Shift+Page Up / Ctrl+Shift+Page Down | Move the active tab left or right. |
| Ctrl+Alt+Shift+T | [Reopen the last closed tab, pane or view](docs/guide/workspace.md#reopen-a-closed-tab). |
| Ctrl+Shift+R / Ctrl+Alt+P | Rename the current tab or search tab titles, panes and terminal output. |
| Ctrl+Shift+Space | Focus the next pane. You can also find **Focus next pane** in the command palette. |
| Ctrl+Shift+B / Ctrl+Shift+K | Browse [Files](docs/guide/workspace.md#browse-local-folders) or open the [Editor](docs/guide/workspace.md#edit-a-local-file) for text, hex and images. Without a file, Editor starts with an empty document. |
| Ctrl+Shift+G | Review [Git history and diffs](docs/guide/workspace.md#inspect-git-changes) for a project or file, or [stage individual hunks, commit, switch branches and inspect line history](docs/guide/git.md). |
| Ctrl+Shift+M | Open or close the list of [notifications](docs/guide/workspace.md#read-notifications) under the bell and jump to a session. |
| Ctrl+Shift+O / Ctrl+Shift+H | Open [Sessions](docs/guide/workspace.md#sessions-and-notifications) to find agents or terminals by project, folder or workspace. Use [Hosts](docs/remote.md) for pairing and SSH. |
| Ctrl+Alt+F | [Search files](docs/guide/workspace.md#search-a-project) by name and contents. Press **Alt+1** for filenames only. You can [index folders](docs/guide/index.md) or [replace text across files](docs/guide/replace.md). |
| Ctrl+Alt+A | Search [saved AI conversations](docs/agents.md#search-saved-conversations) in the selected folder. Press **Alt+A** for all local projects. |
| Ctrl+Shift+F | Search the current terminal and highlight every match in it. Select with **↑** or **↓**, copy the line with **Ctrl+C** or jump with **Enter**. In [Chat](docs/agents.md#long-conversations-and-search), search the current conversation. |
| Ctrl+Z / Ctrl+Shift+Z | [Undo or redo](docs/guide/editing.md) in a Chat draft. |

Click the magnifying glass or press **Ctrl+Alt+P** to open the **Terminal** search in its own window. It starts with the current terminal, or with all sessions if you last searched **All**. Type text from a command’s output, a tab title or a PTY number. Use **Ctrl+Tab** to cycle through **Terminal**, **File**, **AI conversations**, **Commands** and **Help**. You can also hover over the magnifying glass to pick a section directly.

[Check the sessions to search](docs/guide/terminal.md#choose-sessions) in one list (**Alt+Down**), or press **Alt+A** to check all of them or none. Sessions outside this window are read-only. **F3** and **Shift+F3** move between individual matches. Press **F5** to refresh.

Drag a pane header, a dock tab or the six-dot grip to the left of a terminal’s PTY number onto another pane. An edge splits that pane and the center [stacks the views](docs/guide/workspace.md#arrange-existing-views). Drop on **New tab** or **New window** in the title bar, or on another window, to [move the view there](docs/guide/workspace.md#move-work-to-another-window). Shells keep running and editors keep unsaved text. Docks accept tools only. They can [keep Files and Editor side by side](docs/guide/workspace.md#split-a-pinned-dock) across terminal tabs.

Middle-click a tab or click its **×** to close all its panes. By default, GladTerm asks whether to keep the sessions running or end them. To reconnect, press **Ctrl+Shift+O** for **Sessions**, select a row and press **Enter**.

Right-click a tab to rename it, give it a color, [duplicate it](docs/guide/workspace.md#duplicate-a-tab) or close other tabs. **Close tab and session** [ends the programs](docs/guide/workspace.md#close-panes-and-tabs) in that tab and removes their terminal history after confirmation. You need control of every terminal session in that tab. Press **Esc** to cancel.

In Settings, press **Ctrl+F** to filter all pages as you type. Search in English or the current interface language. Press **Enter** to jump to the best match. The info button shows descriptions. The code button opens the same draft as [editable JSON](docs/theme.md#edit-the-file-by-hand).

Open the [theme comparison](docs/color-study.html) in a browser to preview light and dark colors side by side. The page works offline and leaves your settings unchanged.

| Task | Where to start |
|---|---|
| Choose colors | **Settings → Appearance** starts with **Graphite Gray**, **GladTerm** and **Follow terminal**. Each of the 17 theme pairs has a light and a dark variant. Switch modes without losing the selected pair. |
| Match pane backgrounds | **Always use scheme background** is on by default. Turn it off to see each theme’s own background. GladTerm keeps the terminal and editor backgrounds identical in both modes. |
| Share a palette | Use **Edit colors** to save, import or export a [custom palette](docs/theme.md#save-and-exchange-colors). GladTerm reads themes from VS Code, Zed, iTerm2, Ghostty, Kitty, Alacritty, WezTerm, Windows Terminal, Sublime Text, TextMate and JetBrains. |
| Change file icons | **File icon theme** in **Settings → Appearance** offers Material, Catppuccin, Symbols and Seti. [Import or export](docs/theme.md#file-icon-themes) VS Code icon extensions. |
| Change the terminal cursor | In **Settings → Terminal**, choose **Solid block** (default), **Hollow block** or **Vertical bar**. **Always blink** is off by default. |
| Copy or paste by right-clicking | In **Settings → Terminal**, enable **Right-click to copy or paste**. Right-click copies selected text or pastes when nothing is selected. **Shift+right-click** opens the menu. |
| Copy or cut a line | In the text editor, **Ctrl+C** or **Ctrl+X** acts on the whole line when nothing is selected. |
| Edit a picture | Click the pencil below a PNG, JPEG, WebP or BMP picture in Editor to [crop, rotate, resize or draw on it](docs/guide/workspace.md#edit-a-picture). |
| Play sounds and videos | Open a [sound](docs/guide/workspace.md#play-a-sound-file) or [video](docs/guide/workspace.md#play-a-video) in Editor. The common formats play without an FFmpeg of your own. |
| Preview other files | Editor also shows [HEIC photos, fonts and PDF files](docs/guide/workspace.md#preview-other-formats), and [Office documents](docs/guide/workspace.md#preview-an-office-document) if LibreOffice is installed. PDF files and Office documents need Poppler. |
| See what a file contains | Press **Alt+Enter** in Files for its [**Properties**](docs/guide/workspace.md#find-duplicate-and-inspect-entries), such as the camera of a photo or the length of a video. |
| Extract or compress an archive | Right-click it in Files and choose **Extract**, or select files and choose [**Compress…**](docs/guide/workspace.md#extract-and-compress-archives). |

In **Settings → Language** (**Ctrl+6**), choose one of [42 interface languages](docs/languages.md). Set the [spacing between CJK and Latin text and the regional form of CJK characters](docs/theme.md#language) on the same page. Right-to-left layout for Arabic, Hebrew and Persian is still limited.

In **Settings → Fonts & layout**, set a font with two optional fallbacks, a size and **Ligatures** for each of the eight [font roles](docs/theme.md#fonts--layout), such as Terminal, Editor and Chat. The preview compares scripts and operators such as `4!=9`.

The code button opens the current page’s [configuration file](docs/guide/configuration.md). Appearance, Fonts & layout, Terminal, Language, Tools & Notifications, CLI permissions and About & updates share `settings.json`. Shortcuts and hosts use `keys.json` and `hosts.json`. Agents uses `tui.json` and `acp.json`. On Plugins, the folder button opens `plugins/`.

Choose **Reset all** at the bottom of the Settings sidebar or press **Alt+Shift+R**. Confirming restores all preferences and keyboard shortcuts, discards unsaved edits and keeps hosts, changed and custom agents, installed plugins and sessions. [Plugins in folders](docs/worker.md#plugins-in-folders-experimental) are turned off, and you can turn them on again.

Open an [SSHFS or SFTP mount](docs/guide/remote.md#open-a-mounted-remote-folder) from the folder menu in Files. **Ctrl+Alt+F** searches the selected tree. To edit repeated text in a file, use [**Ctrl+D** or **Alt+click**](docs/guide/editing.md#multiple-selections-in-the-file-editor).

- **Files.** Click a file to preview it while the keyboard stays in Files. Double-click it to go to Editor and keep its tab open. Choose [icons, a list or sortable details](docs/guide/workspace.md#icons-list-and-details) with the view button above the address. Click the [bookmark](docs/guide/workspace.md#bookmark-folders-and-files) in the address to keep a folder at hand. Right-click a folder to make it the root, to change the terminal directory or to create and paste entries. Drag an entry onto a folder and confirm to move it. **Undo** moves it back. Use **Up** and **Down** to select an entry, **Enter** to open it and **F2** to rename it. See all [Files shortcuts](docs/guide/workspace.md#files-shortcuts).
- **Editor.** Press **Ctrl+F** to find text, **Ctrl+G** to go to a line, **Ctrl+/** to toggle comments and **Ctrl+S** to save. Each document keeps its own undo history. Use **Hex** to overwrite bytes and the status bar to change the language or encoding. Right-click and choose **Copy path & line #** to copy a reference such as `/project/main.rs#L2-L18`. You can [fold blocks](docs/guide/editing.md#fold-code-in-the-file-editor). UTF-8 files over 64 MiB open in [editable pages](docs/guide/large-files.md).

- Press **Ctrl+Shift+S** to save any part of your screens as a PNG through the system dialog. Point at the wrench beside the tabs to save all scrollback of an open terminal or pick a color. Windows has neither the area capture nor the color picker. Pictures go to **Pictures/GladTerm** unless you choose another folder in Settings.
- Double-click a word or triple-click a line. To select across screens, click, scroll and **Shift+click**, or scroll while dragging. Copy with **Ctrl+Shift+C** and paste with **Ctrl+Shift+V**. Enable **Ctrl+C** for selections and **Ctrl+V** independently in **Settings → Terminal**. Right-click for a menu, or enable **Right-click to copy or paste** there for the terminal. Hold **Shift** to override mouse capture.
- Hold **Shift** with **PageUp** or **PageDown** to scroll, **Home** or **End** to jump to the oldest or latest output. Each PTY keeps up to 4,000 rows of scrollback in memory. GladTerm creates no scrollback file. Use `Ctrl+=`, `Ctrl+-` and `Ctrl+0` to enlarge, shrink and reset the grid font.
- On X11, shortcuts work directly when Fcitx5 reports it is inactive. If a yellow prompt appears, finish choosing a candidate and follow the footer to confirm with **Esc**. External input methods can also require **Paste once** on the grid. See [input method tests and limitations](research/ime/native.md).

The default grid shows [pictures](docs/guide/terminal.md#show-pictures) from SIXEL, the Kitty graphics protocol with animations and Unicode placeholders, and iTerm2 inline PNGs. Ctrl-click an OSC 8 link to a web page or a file of this computer to open it. Ctrl+Shift+Up and Ctrl+Shift+Down move between OSC 133 prompts, which new Bash and Zsh tabs [mark by themselves](docs/startup.md#marks-of-prompts-and-commands). Applications can request Kitty enhanced keys or xterm modifyOtherKeys. OSC 7, 9, 99, 777 and 7501 supply directory, progress, notification and activity hints. OSC 7577 lets an agent report [how to resume it](docs/agents.md#programs-that-report-how-to-resume-them). OSC 52 lets the program in the focused pane copy text but never read the clipboard. Chat shows live terminal attachments separately from agent messages.

Terminals, Chat and the controls describe themselves to [screen readers](docs/guide/terminal.md#use-a-screen-reader). Automated tests check this on Linux. Nobody has tried Orca on a real desktop yet.

## Control GladTerm from a shell or an agent

Everything you can do in the window is meant to have a [command](docs/cli.md). With one window open, try these. New tabs and panes open without taking the keyboard.

```sh
./gladterm window list
./gladterm tab new --title Tests -- top
./gladterm pane split right --size 40%
./gladterm terminal list
```

`./gladterm --help` lists the groups, and the [reference](docs/commands.md) has every option. Add `--json` in scripts. The older `gladterm cli` commands still work.

AI agents can use the same commands. GladTerm [asks you](docs/cli.md#permissions-of-agents) before an agent reads other terminals, types in them, starts programs, changes settings or ends sessions. This prevents mistakes, but it does not stop a hostile program that runs as your user. `gladterm skill --install claude` or `gladterm skill --install codex` teaches an agent the commands. Then you can also ask it to [change GladTerm](docs/guide/configuration.md#let-an-agent-change-gladterm), such as its font or shortcuts.

The [example script](examples/window.lua) opens a **Development** tab with three shells. Run it with `./gladterm lua examples/window.lua "$PWD"`.

To open several projects side by side, run `./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"`. The [multi-project script](docs/automation.md#open-several-projects-together) opens a tab with two shells per directory.

With several windows open, find the number with `./gladterm window list` and add `--window N` to a command. For a script, put it after `lua`. See [startup layouts](docs/cli.md#on-startup) for `window.lua`.

The [MCP server](docs/mcp.md) exposes window metadata by default. An explicit `--window ID --layout` also allows focus and layout changes in that window. See [automation](docs/automation.md) for scope and permissions.

## Chat and agent tools

Sign in with the original CLI first. Google Antigravity uses the `agy` executable. [Freehand](docs/acp-agents.md) uses `freehand acp` and runs commands without requesting ACP approval. In a new default Bash or Zsh pane, type `claude`, `codex` or `opencode`. The original TUI opens first. Click **Chat** or press **F6** to switch views in that session. On Linux this also works for [`agy`](docs/agents.md#antigravity-in-its-terminal) after your first message. For `dsh` and other recognized ACP programs, right-click the tab and choose **New ACP conversation** to start a separate conversation in a new tab in the foreground program’s directory. Return to the original tab to continue the TUI. [Shell details](docs/agents.md#bash-and-zsh-shortcuts).

**Chat** and **Terminal** are two views of the same running Claude Code, Codex, [OpenCode](docs/agents.md#opencode-in-chat) or (on Linux) Antigravity process. If you start Claude Code without the Bash and Zsh shortcuts, Chat uses a verified local transcript when available. Otherwise it shows the current TUI output and keeps the original input target.

In a local tab, hover over **+** or use a shortcut to open Chat in the terminal’s current working directory. Your existing program and draft stay in their pane.

Hover over **+** to see the installed agents. A click starts the original program in a terminal for the [22 agents that GladTerm recognizes on screen](docs/agents.md#status-of-agents-without-events). Other agents open in Chat over [ACP](docs/acp-agents.md). Right-click an agent to choose a way to open it, for example **OpenCode TUI** or **OpenCode ACP**. GladTerm looks for agents on the desktop PATH, in `~/.local/bin`, in the default Node.js installation managed by NVM and in [other usual folders](docs/acp-agents.md), without running them. Reopen the menu after installing an agent.

[Sessions](docs/guide/workspace.md#sessions-and-notifications) shows whether an agent works, waits for you or is ready, also for [22 agents started in a plain shell](docs/agents.md#status-of-agents-without-events). Use [`gladterm wait`](docs/cli.md#wait-for-a-status) to wait for a status in a script.

In **Settings → Agents**, [choose the agents of the + menu](docs/agents.md#choose-and-change-agents), change their name, program and arguments or add your own, such as Claude Code with `--model opus`. Paste optional SVG code to preview a logo. In the **ACP** tab, **Check adapter** runs the selected program and tests the ACP handshake without starting a conversation. Use only trusted programs.

When the CLI needs input, use [**Original prompt**](docs/agents.md#use-the-original-prompt-inside-chat) inside Claude Code or Codex Chat. Choose **Show composer** to return to your draft. Press **F6** for the full terminal at any time.

In Claude Code Chat, type `/mo` and press **Tab** to complete `/model` locally. Press **Enter** to open Claude's model picker. Click [Terminal suggestions](docs/agents.md#native-commands-in-chat) for the full CLI list. In Codex Chat, **Tab** opens native completion. **Add to Chat** appends a visible single-line terminal draft to your Chat draft and clears the original without submitting. A single line starting with `!` can run a shell command immediately. Press **F6** to return to Chat.

| Program | New tab | New window |
|---|---|---|
| Codex | Ctrl+Shift+D | [`./gladterm codex`](docs/agents.md#launching-codex-in-one-step) or `./gladterm codex --cd ~/project` |
| Claude Code | Ctrl+Shift+A | [`./gladterm claude`](docs/agents.md#launching-claude-code-in-one-step) or `./gladterm claude --cd ~/project` |
| [OpenCode](docs/agents.md#opencode-in-chat) | Hover over **+** and click **OpenCode**. Press **F6** for Chat | `./gladterm run opencode --native` |

To find an existing agent, open **Sessions** with **Ctrl+Shift+O**, press **T** and choose **Agents**. Select a session and press **Enter**.

The Claude Code and Codex launchers connect to local session events. Claude Code uses per-session hooks. When launched from **+**, Chat opens when GladTerm recognizes an empty prompt. **Enter** sends when enabled, **Shift+Enter** adds a line and **F6** returns to the original CLI for commands and full status. Chat shows most questions and permission requests as [forms](docs/agents.md#answer-questions-and-permission-requests-in-chat). Reattaching to a managed Codex session reconnects its event stream. **Replies can remain on disk in plaintext until session removal.** Both adapters accept [Lua hooks before sending and displaying messages](docs/worker.md#add-lua-hooks-to-built-in-chat).

- The Chat composer grows as you type and scrolls inside the pane for longer drafts. In **Fonts & layout**, set message and input sizes independently or choose **Full width**.
- **Find in conversation** (**Ctrl+Shift+F**) searches [your messages and the replies](docs/agents.md#long-conversations-and-search) of the current Chat. To search the original screens and retained scrollback, press **Ctrl+Alt+P**.
- **Sending paused?** Click the Chat status badge. The Adapter panel shows the event source, foreground app, send method, hook status and reason. **Copy details** copies just the panel information. If the connection drops during a send, look for **Delivery unknown…** after you reconnect and check the terminal before sending again.
- Task lists and tables show checkboxes, alignment, emphasis and inline code. Copy a table selection as tab-separated text for a spreadsheet. Choose **Copy** for the full Markdown or use the copy icon for code. Right-click a link to copy its address or path. [Click links](docs/agents.md#open-links-and-files) to open the browser or reveal local files in Files and Editor. Tables wider than eight columns or containing images or HTML keep their text layout.
- Chat of Claude Code, Codex, OpenCode and Antigravity shows [what the agent is doing](docs/agents.md#follow-what-the-agent-is-doing) in one line, then what it did, such as *Ran 3 commands, read 2 files*. Click the line to list the calls.
- After a restart of the service or computer, Claude Code, Codex, OpenCode with Chat, Antigravity on Linux and supported ACP agents [continue their conversations](docs/agents.md#continuing-after-a-restart) when you open their tabs.
- For [two-way ACP](docs/agents.md#two-way-acp), run `./gladterm run opencode --acp` to ask questions, inspect tool requests and approve once or deny. **Stop** interrupts generation. **F6** shows diagnostics. Claude and Codex bridges are optional. Start with `--native` if you need to switch back to the original TUI.
- For agents that support [saved ACP sessions](docs/agents.md#continuing-a-saved-acp-conversation), use `./gladterm run agy --acp --list-sessions` in your project and `./gladterm run agy --acp --resume ID` to continue a conversation. Add words such as `"release notes"` after `--list-sessions` to search titles and IDs. Replace `agy` with the installed agent.
- Press **Ctrl+Alt+A** to find a [saved conversation](docs/agents.md#search-saved-conversations) and **Enter** to read its whole session from that message. Copying text from several messages names each speaker.

For the original CLI without managed observers, use `./gladterm open -- codex` or `./gladterm open -- claude`. You can start other installed programs the same way, such as `./gladterm open -- vim`. Applications keep their own sign-in and permission flows.

[Codex with a local model](docs/agents.md) has been tested with live questions, streaming replies, reading, interruption and F6 switching on the same PTY. [Claude Code tests](research/claude-live/README.md) covered two turns with fixed local replies. Conversations with a signed-in Claude Code account were tried by hand, including its questions and plan approvals.

## Extend GladTerm

Review a [Chat adapter](docs/chat-adapters.md) before installing it. A launcher can run programs as you.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

See [extension points](docs/extensions/README.md) for Chat hooks, dock views and startup scripts.

### Run a script for each new terminal

On the service host, save this as `~/.config/gladterm/startup.lua`. On Windows, use `%APPDATA%\gladterm\startup.lua`. An absolute `XDG_CONFIG_HOME` replaces the first folder. The script runs once per new PTY. Switching views or tabs and reconnecting leave the program running. Without the file, the program starts directly. With it, new tabs have [no prompt marks and shell shortcuts](docs/startup.md#marks-of-prompts-and-commands).

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

You can also compile a [Rust startup program](examples/startup.rs) and set `GLADTERM_STARTUP_EXEC` to its absolute path in the service environment. It takes precedence over Lua. Both run with your account's permissions. See [startup configuration, recovery and timings](docs/startup.md).

## Sessions and the service

In [Sessions](docs/guide/workspace.md#find-and-organize-sessions), press **Ctrl+F** to search, **G** to group by project or **F2** to rename a session. Press **Space** to mark rows, then **Alt+A** to attach the available ones. With a local Chat draft, choose **Keep draft & detach** to resume editing in the same window.

Local `gladterm`, `open`, `codex`, `claude` and `run` start the service on demand. Programs inherit the service's launch environment, except the variables of other terminals. Local `gladterm open` starts in your current directory. Use `gladterm open --cd ~/project` to pick another. After `cd`, new tabs, splits and program windows inherit the shell’s current directory.

In **Settings → Terminal → Startup**, choose whether to restore the previous layout, remember the window size and position, or open Sessions and Files by default. **Reset layout** keeps one terminal and leaves the other sessions running.

In [Settings → Terminal → Closing](docs/guide/configuration.md#closing), set separate defaults for tabs and windows. **Remember my choice** changes only the corresponding setting. Check the total on the red button. **End sessions** immediately stops all affected programs and deletes their terminal history, even if the warning lists only some of them. If you choose automatic termination, GladTerm still asks by default when a program may be running.

To resume your work, close the whole window with your tabs open and choose **Keep running**. Run `./gladterm` to [restore your tabs](native-ui/README.md#restore-the-last-window), including splits, stacks and docks. Terminals reconnect to the same running service. On Wayland, the compositor chooses the window position. If the saved sessions are gone and there are no tool panes to restore, you get a new shell. Use **Ctrl+Shift+O** to attach other sessions.

Use `./gladterm list --json` in scripts. Each ID belongs to one service instance. Replace `1` below with the ID from your list.

```sh
./gladterm open -- bash --noprofile --norc -i
./gladterm open --detach -- bash --noprofile --norc -i
./gladterm list
./gladterm attach 1
```

Run `./gladterm attach 1 --watch` in another terminal for a read-only view. In the original window, press **Ctrl+Shift+O** and choose **Release**. In the watcher, choose **Take control**. Only one connection can type, resize or scroll. Closing the controlling window releases control. The list shows `controlled` or `detached`. [Local and SSH handoff](docs/remote.md#hand-off-control-between-machines) use the same service. See also [mobile access](mobile/README.md).

For [short-lived text access](docs/remote.md#pair-without-ssh) from another desktop or a phone, press **Ctrl+Shift+H** and choose **Share this computer**. Select **Wi-Fi / LAN** on the same network or [Cloudflare Tunnel](docs/remote.md#use-your-own-cloudflare-tunnel) across networks. For a test without a domain, run `cloudflared tunnel --url http://127.0.0.1:7676` on the host and enter the temporary `trycloudflare.com` hostname. Start read-only. Keep the one-time invitation private, then stop sharing and close the tunnel when done.

For [Chat over SSH](docs/remote.md#pick-up-a-running-claude-code-or-codex-session), start `gladterm claude --detach` or `gladterm codex --detach` on the host. On the desktop, press **Ctrl+Shift+H**, connect to that host and select the session. Use **F6** to switch between Chat and the original program.

To [end a session](docs/guide/workspace.md#end-a-session), open **Sessions** and click the trash can in its row. It ends a running program or removes a finished session. **Both delete terminal history for everyone.** Press **Y** to confirm or **Esc** to cancel.

If the service is busy, choose **Detach pane** in the command palette and retry. If `open` lost its reply, check `gladterm list` before launching again. Keep the same `--socket` option for that check. An explicit socket requires the selected service or tunnel. It disables local auto-start and fallback. The `attach`, `list`, `close` and plugin commands also leave a stopped service alone.

### Update or uninstall

GladTerm asks GitHub once a day whether a newer release exists and shows an icon at the right of the title bar when it does. Click it for the release notes and the steps for your kind of installation. GladTerm never downloads or installs an update itself. The request says nothing about you or your version. To turn the checks off, use [Settings → About & updates](docs/guide/README.md#update-notices).

On Windows, [run the new installer](docs/windows.md#update). The steps below are for Linux.

Keep your previous installer and back up your settings. When changing preview builds, use the [upgrade and rollback instructions](docs/linux-release.md#upgrade-without-interrupting-work) to remove retired helpers before installing the new files.

To reinstall the same build, run `./scripts/install.sh`. Open windows and the service keep their loaded versions. To use the new version, [restart the window and the service](docs/guide/README.md#restart-after-an-update). To stop the service yourself, check `gladterm list`, save your work and remove each unneeded session with `gladterm close ID` (for example, `./gladterm close 1`). **Closing a session can terminate the program and discards its history.** Even an exited program retains its final screen. Once the list is empty, run `gladterm stop`. The next launch uses the new build.

To uninstall, stop the service when ready and run `./scripts/install.sh --uninstall`. It removes the installed files under `~/.local/lib/gladterm`, the command, icon and `${XDG_DATA_HOME:-~/.local/share}/applications/gladterm.desktop`. Running processes, configuration, plugins and saved window state remain intact.

### Run the service manually

Run `./gladterm serve` in a separate terminal for logs or a dedicated environment. The packages contain two terminal engines, libghostty and Alacritty, and **Terminal engine** in Settings chooses one for new sessions. A plain `cargo build` contains only Alacritty. To add libghostty, check the [requirements](docs/vt.md#build-for-other-targets) and use these commands.

```sh
scripts/build_ghostty.py
cargo build --release --locked --features ghostty
./gladterm serve
```

Leave the service running and use `./gladterm` in another terminal. The GPUI grid resizes with the window. The optional GTK comparison client displays one session at its initial grid size. Install `python3-gi`, `python3-gi-cairo` and `gir1.2-gtk-3.0` and use `--ui gtk` with `open` or `attach`.

### Trust and lifetime

- Anyone with access to the Unix socket can launch programs as you. Keep it private and off the network. For a separate instance, use `./gladterm --socket /absolute/path/control serve` in a directory you own with mode `0700`. Use the same socket for clients. [SSH access and recovery](docs/remote.md) were tested over isolated loopback connections.
- Pressing **Ctrl+C** in a foreground service ends all its sessions. A crash, logout or reboot can also end them. A restart can clear a stale default socket that refuses connections. It cannot recover lost sessions, but supported agents can [continue their conversations](docs/agents.md#continuing-after-a-restart).
- Install only trusted [plugins](docs/worker.md). Keep sign-in and sensitive confirmations in Terminal. Check the draft before sending. Switching views keeps the draft in the tab.

## Development and research

Start with the [source and test map](CONTRIBUTING.md#find-the-code-and-a-test) and [engineering conventions](AGENTS.md). Use the [user guide](docs/guide/README.md) for current behavior. The [architecture](docs/architecture.md) page explains the processes and the local protocol. The [original project scope](docs/conclusions.md) and [first architecture study](docs/architecture-study.md) record the early design. Later work covers the [terminal engine](docs/vt.md), [desktop client](docs/client.md), [agent integrations](docs/agents.md) and [extension points](docs/extensions/README.md). The core builds independently of the research projects. Each lists its own dependencies. Run their builds one at a time to limit memory use and thermal throttling.

<details>
<summary>Reproduce the automated tests</summary>

```sh
sudo apt install xvfb xauth xdotool xclip vim-tiny python3-numpy python3-pil python3-gi python3-gi-cairo gir1.2-gtk-3.0
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n gladterm
ruff check --no-cache .
cargo build --release --locked
cargo build --release --locked --example startup
./native-ui/build.sh
tests/run.sh
```

`tests/run.sh` isolates Xvfb and HOME and keeps input off your desktop. To save local screenshots of Markdown Preview in `native-ui/target/`, run the following command after building the desktop.

```sh
GLADTERM_CAPTURE=1 native-ui/tests/run.sh native-ui/tests/markdown_preview.py
```

[GPUI tests and resource measurements](native-ui/README.md#checks) include Vim file saves, Claude theme changes, Bash recovery and clipboard use. Run `native-ui/tests/run.sh native-ui/tests/install.py` for install, upgrade and removal in an isolated HOME and Xvfb. Chinese input uses a separate real input method experiment. The [website](site/README.md#check-the-static-site) has a separate Chromium suite for the demo, downloads and published guides.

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
| 100 tabs with 12 background redraws | [Linux preview latency and memory](bench/desktop.md#linux-preview-with-50-and-100-terminals) · [GPU memory and screenshots](research/display/README.md#100-tabs-in-one-window) |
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

GladTerm is licensed under [Apache-2.0](LICENSE). See [third-party notices](NOTICE.md) for dependencies, tools and artwork under their own terms. The [launcher icon inventory](NOTICE.md#product-names-trademarks-and-fair-use) identifies the third-party marks used in New, tabs and Chat. All builds use the same launcher icons. Linux archives exclude screenshots.

Run `./gladterm --version` to identify a build. A build from a Git checkout also prints its commit.
