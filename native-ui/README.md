# GladTerm native desktop

[User guide](../docs/guide/README.md) · [Desktop actions](../docs/actions.md) · [Extension guide](../docs/extensions/README.md) · [Plugin reference](../docs/worker.md) · [Agent sessions](../docs/agents.md) · [Run the checks](#checks)

This is the Rust and GPUI client for Linux, tested on X11 and Wayland. It connects to `gladtermd` over a Unix socket, locally or through an [SSH tunnel](../docs/remote.md). The host keeps the processes, terminal state and scrollback. A session can have several watchers and one controller. A detached session can also be taken over by the GTK comparison client.

## Desktop platform boundary

The GPUI client owns tabs, splits, Chat, drafts and the session protocol. Operating-system calls live under [platform](src/platform/mod.rs), selected at compile time. Keep `unsafe` out of the rest of the desktop application.

| Area | Shared client | Linux implementation |
|---|---|---|
| Input and focus | Pick the next target, check composition, wait for confirmation or cancellation | [Detect input methods and query Fcitx5](src/platform/input.rs), [restore Wayland windows](src/platform/window.rs) |
| Host connections | Route sessions, format messages, verify the ACP process before handing over a draft | [Check local peer PID](src/platform/local.rs), [manage SSH processes and forwarded sockets](src/platform/ssh.rs) |
| Chat events | Parse JSONL, follow new records, check log revision before sending | [Track open files and replacements](src/platform/log.rs), [check permissions and links](src/platform/files.rs) |
| Plugins and Git | Implement plugin requests, Git queries and timeouts | [Manage child processes, process groups and pipes](src/platform/process.rs) |

The [action catalog](../control/src/lib.rs) supplies command names, identifiers and defaults. [Window commands](src/tabs/commands.rs) determine availability and [the palette](src/tabs/palette.rs) resolves key overrides. [Grid input](src/grid.rs) encodes actual modifiers for the PTY. When changing a shortcut, check how the operating system maps GPUI's `secondary_key` and `secondary` and which Ctrl combinations reach shells and TUIs.

Only Linux has a desktop implementation. A port needs to check shortcuts and their labels, primary selection, [configuration paths](../shared/plugin_paths.rs) and input methods. A new desktop could first connect to a remote Linux host. Starting programs locally would also require a PTY, process tracking and signal support on that platform.

## Build and run

Run commands from the repository root. See the [installation guide](../docs/guide/README.md#build-and-install) for Ubuntu packages, updates and independent development builds. You need rustup, a C compiler, pkg-config, Python 3, fonts and a working Vulkan or OpenGL device. Build the host and desktop separately.

```bash
cargo build --release --locked
RUSTUP_HOME="$PWD/target/toolchain" rustup toolchain install 1.100.1 \
    --profile minimal --component rustfmt,clippy --no-self-update
./native-ui/build.sh
./gladterm
```

Skip the toolchain installation if you already have Rust 1.100.1. The script prefers an explicit `RUSTUP_HOME`, then `target/toolchain` in the checkout, then the normal rustup location. Earlier builds of pinned GPUI 0.3.0 with Rust 1.99 ran into unstable APIs.

Install `libxkbcommon-x11-dev` for the X11 linker name. The original Ubuntu x86_64 test machine had only `libxkbcommon-x11.so.0`. If that exact file exists, you can create a checkout-local linker name for this build. The build script adds the directory to `LIBRARY_PATH` when it finds the link.

```bash
mkdir -p native-ui/target/lib
ln -s /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 native-ui/target/lib/libxkbcommon-x11.so
./native-ui/build.sh
```

`./gladterm` starts the default local service if needed and [reopens your last window](#restore-the-last-window). On first launch, a new shell has keyboard focus and the left dock opens with **Sessions** selected and **Files** next to it. To open a fresh shell in the calling directory, use `./gladterm open`. Use `./gladterm open --cd "$HOME"` to set the initial directory explicitly.

The host records the requested launch directory. A new sibling tab or split inherits it when available, including for a local managed launcher that supplied a directory. Startup scripts can change the child's actual working directory. Running `cd` later in the shell leaves the recorded directory alone. With no parent session or launch directory, the service uses its own directory. An explicit `--socket` requires an existing service or tunnel. Supply an absolute **host** path for `--cd`. If Sessions cannot connect, restore the original connection and choose **Retry list**.

To try the raw terminal, launch Bash from a checkout. Run `cat tests/guide.txt` inside that shell. Press **F6** to select text, copy a URL or quote into a local draft. Press **F6** again to return to the same grid. Close the window, list sessions and replace `1` with the actual ID in the final command.

```bash
./gladterm open --ui gpui -- /bin/bash --noprofile --norc -i
./gladterm list
./gladterm attach --ui gpui 1
```

For integration tests, the direct invocation is `native-ui/target/release/gladterm-ui SOCKET [ID [--watch] [--plugin PATH] [--rich] [--observe] [--events FILE] [--rules FILE]...]`. `--watch` opens a read-only session. `--observe` restricts the Reader only. The original terminal can still accept input with `--observe`.

## Everyday controls

Choose **Settings → Appearance → Color mode** for Dark or Light. Each palette keeps its own colors. [Customize the active tab label, title and status with Lua](../docs/automation.md#format-a-running-window-with-lua).

See [Terminal and keyboard](../docs/guide/terminal.md) for grid controls, clipboard behavior, search and input methods. The [shortcut editor](../docs/guide/configuration.md#keyboard-shortcuts) uses **Ctrl+Alt+K**, the command palette **Ctrl+Shift+X** and Help **Ctrl+Alt+H**.

- **Title bar.** Click the logo, then a command, or move the selection with **↑**, **↓**, **Home** or **End** and press **Enter**. **Esc** or an outside click dismisses the menu. The active tab has an accent line along its top edge. Hover over a tab for the full name. The prompt, book and speech bubble icons switch between Terminal, Reader and Chat as applicable. Left-click **+** and **Search** to activate them. The logo menu also works over ordinary panels. Complete a pending confirmation or edit before switching.
- **Launch.** Click **+** for a shell tab. Hover over **+** to [choose a tab or split](../docs/guide/workspace.md#launch-a-tab-or-split) in the bottom row. **New tab** is the default. Click **Terminal** or a local agent at the top, or **Sessions**, **Files**, **Editor** or **Git** in the middle. **Esc** cancels.
- **Panels.** Left-click the magnifying glass. Use **Tab** or **Ctrl+Tab** to switch between **Search tabs** and **Search in terminal**. Panels dim the visible panes and receive typing and clicks. Close a panel with its upper-right **×**.
- **Selection.** Double-click splits words on whitespace and punctuation while preserving paths, URLs and combining marks. Triple-click includes visible soft wraps. Changes to content, style or wrapping invalidate affected selections. The grid exports the selection to Linux PRIMARY on mouse release. Programs can capture mouse input, including middle-click. Use **Shift+drag** or **Shift+right-click** to override them.
- **Context menus.** Reader and Chat copy visible selected text and can quote it into an open draft. Editors offer cut, copy, paste and select all. Use the arrow keys, Home or End to select an enabled command. **Enter** with no command selected leaves the shell and draft untouched. Paste uses the same checks as the keyboard and adds no return.
- **[Search in terminal](../docs/images/native-find.png).** In Terminal, press **Ctrl+Shift+F** to search the current screen and retained history. [Choose terminals](../docs/guide/quick-select.md#choose-terminals) to search across tabs and splits. The default Alacritty backend allows 1,000 history rows and 4 MiB of text. Hidden characters stay hidden. Focus reports from opening Search or switching tabs preserve the scroll position. A jump requires control and a current snapshot. Use **F5** to refresh. In Chat, **Ctrl+Shift+F** searches [recent replies](../docs/agents.md#long-conversations-and-search).
- **[Settings](../docs/theme.md).** Press **Ctrl+,** and use **Ctrl+Tab** to switch between **Appearance** and [Fonts & layout](../docs/images/native-fonts.png). Set colors, terminal background opacity and blur, language and scroll speed on the first page. Set font families, sizes and Chat width on the second. New windows load [ui.json](../docs/theme.md#edit-the-file-by-hand). Launch from a shell to diagnose invalid settings.

### Reader plugins and agent sessions

The [Reader](../docs/images/native-rich-reader.png) gives links, forms and cards their own layout. Resizing or collapsing cards sends no PTY mouse input. Returning to the grid updates the PTY size for the actual window. **F5** reloads a Reader and **Shift+F6** sends F6 from the grid. A plugin failure can pause terminal input. Follow the footer before resuming.

- **Select a plugin.** Open **Ctrl+Shift+P**. Use **Install / update…** to select a trusted local Lua or JSON file, or copy its absolute path and choose **Paste path**. Confirm and **Apply**. Stack JSON rules or choose **Disable** to return F6 to the application. The [plugin reference](../docs/worker.md) also covers trusted compiled programs. Only an explicit `.py` choice runs Python. Installed builds look for `ui/worker.py` in the application directory, checkout builds under the compile-time source path.
- **Match a foreground process.** Default [automatic matching](../docs/worker.md#select-an-adapter-by-foreground-program) needs a compatible host and client. After starting `command codex` directly, press F6 for a [local draft](../docs/agents.md#handing-a-draft-to-the-original-app). Press F5 after changing programs to match again. Select **Rust Lens** to pin the generic Reader. A screen match alone cannot tell you whether it is safe to paste. Check the real prompt first.
- **Launch with events.** In a new local default Bash or Zsh tab, [type the bare command](../docs/agents.md#bash-and-zsh-shortcuts) after changing into the project directory. Use **Ctrl+Shift+A** for [Claude Code](../docs/agents.md#launching-claude-code-in-one-step) or **Ctrl+Shift+D** for [Codex](../docs/agents.md#launching-codex-in-one-step) in a local tab. Equivalently, use `./gladterm claude` or `./gladterm codex` with optional `--cd`. The [managed adapters](../docs/extensions/chat.md#managed-claude-code-and-codex) can enter Chat on a recognized empty prompt. The composer grows as you type, then scrolls within the space available in the pane. **Enter** sends when enabled, **Shift+Enter** inserts a newline. See [Lua hooks](../docs/worker.md#add-lua-hooks-to-built-in-chat). Replies can remain in plaintext until session removal. Direct send requires matching service and launcher versions and a supported prompt.
- **ACP.** `./gladterm run opencode --acp` opens [bidirectional ACP Chat](../docs/agents.md#two-way-acp). F6 shows diagnostics. The **Adapter** panel identifies the event source, input method and conditions for sending.
- **Launch adapters.** Install a trusted example with `./gladterm plugin install plugins/status.adapter.lua` and run `./gladterm run status`. F6 shows Bash prompts and exit status. **Ctrl+Shift+E** opens a three-line draft. [Alt+1 through Alt+3](../docs/images/native-actions.png) insert local templates. An empty Bash prompt can offer reviewed paste on the grid. After reattachment, F6 uses the installed adapter of the same name. See the [launch adapter](../docs/worker.md#write-a-launch-adapter) and [input declarations](../docs/worker.md#input-templates-and-review-on-the-original-screen).
- **[History and completion](../docs/worker.md#draft-history-and-completion).** In an editable Reader, save with **Ctrl+S** and search with **Ctrl+R**. **Esc** cancels. **Copy draft** and successful reviewed paste also add entries. Keep up to 32 drafts per tab until detach or close. After three characters a prefix match can appear. **Tab** accepts a suggestion. Ordinary Reader **Enter** still adds a line. Launch adapters can declare slash commands.
- **Local events.** Add `--events FILE` to `open` or `attach`, then press F6. Add `--rich` to show the stream immediately. Switch between **Session events** (locally appended JSONL) and **Rust Lens** (grid) in Plugins. Sharing records with a third-party Reader requires explicit `--events FILE --plugin FILE` pairing. Some Codex prompts allow reviewed paste. Other read-only event sources allow copying. Submit and handle approvals on the original screen for these sources. See [event files](../docs/worker.md#read-your-own-event-file-with-lua).

### Reader interactions

| Feature | Behavior |
|---|---|
| [Inline controls](../docs/worker.md#add-actions-next-to-text) | Place interactive buttons beside matching text. A button can open a form. Dragging over it copies the underlying text. |
| [Card layout](../docs/worker.md#lay-out-the-output-and-composer) | Group paragraphs, line-numbered code or patches. Markdown supports Source and Preview. Rust, Python, JavaScript and JSON have highlighting. Diffs show old and new numbers and changes within single-line replacements. Toggle **Changes only** and **Show context**. Plugins choose draft rows, font and position, including side-by-side layouts. |
| [Fields and actions](../docs/worker.md#arrange-information-fields-and-buttons) | `facts` and `actions` provide wrapping summaries, full-width fields and grouped buttons. Click a field to copy. [Each button](../docs/worker.md#add-an-action-to-a-card) can define [a form](../docs/worker.md#add-a-form-to-a-card-action). Choose a button ending in an ellipsis, press Enter for more lines, then **Add to draft** or **Esc**. Switching tabs, leaving Reader or reloading discards unfinished form fields. |
| [Task cards](../docs/agents.md#tool-call-cards) | Two or more [cards](../docs/worker.md#task-cards) show a summary bar. **Collapse finished** and **Expand finished** act on completed tasks. Progress updates preserve selection. A body or status change reopens the affected card. |
| [Local follow-up](../docs/worker.md#custom-follow-up-questions) | Open **Draft** or press **Ctrl+Shift+E**, then **Quote** for the current text or [**Follow up…**](../docs/agents.md#asking-a-follow-up-about-a-tool-call) on a task. Choose a question, optionally quote details, add notes and choose **Add to draft**. Event plugins do not receive the question or notes, and incoming cards leave the draft intact. |

## Splits and docks

To put the file tree beside your shell, hover over **+**, choose **Split right**, then click **Files**. To give **Files** a tab of its own, leave **New tab** selected instead. Each tool has one location per window. Choosing it in **+** moves it. Its shortcut focuses it where it is or opens it in a [pinned dock](../docs/guide/workspace.md#docks-and-project-tools).

| Action | Default shortcut |
|---|---|
| Focus next pane | Ctrl+Shift+Space |
| [Browse files](../docs/guide/workspace.md#browse-local-folders) | Ctrl+Shift+B |
| Open the [Editor](../docs/guide/workspace.md#edit-a-local-file) | Ctrl+Shift+K |
| Review [Git history and changes](../docs/guide/workspace.md#inspect-git-changes) | Ctrl+Shift+J |
| Find a [local Lua view](../docs/worker.md#add-a-custom-docked-view) by name | Ctrl+Shift+X |

Drag a pane header onto another pane’s center to [stack views](../docs/guide/workspace.md#arrange-existing-views) or onto an edge to split that pane. Click a header to switch views in a stack. Drag a tool from a dock by its header to move it into the layout. Moving a terminal keeps the same PTY.

Drag a divider or double-click for equal halves. Focus a pane by clicking or use the keyboard to avoid a mouse event in an application. Check the highlighted top edge and the terminal’s footer ID. **Zoom** or **Ctrl+Shift+Z** temporarily expands a main pane while keeping docks visible. **Restore**, a second press or a focus change restores the split. Other programs continue to run. Detaching one pane fills the gap with the remaining panes.

Pinned docks stay in place across tabs. Drag the inner edge to resize a dock. Use a square icon to move a view to the left, right or bottom dock and **Close view** to remove just that view.

- Files, Editor and Git use a [local folder](../docs/guide/workspace.md#browse-local-folders). Enter a path or follow an active or specific local terminal. Remote output cannot select a local project path.
- Select a file in **Files** or enter a path in **Editor** with **Ctrl+L**. Text and Hex can edit complete files up to 256 KiB. Hex overwrites bytes without changing the file length. In Text, use the status bar for line wrapping, language and encoding, **Ctrl+F** to find and **Ctrl+G** to go to a line. **Ctrl+S** saves changes. Image previews support animated GIF and WebP files.
- In Git, click a commit for its patch and **History** to return to the list. Switch between **File** and **Project** for the same revision. **Worktree** compares tracked content with HEAD, including staged and unstaged changes.
- Use trusted local projects. Git disables external diffs and textconv and refuses working comparisons with clean or process filters. Concurrent changes to parent directories or Git configuration remain a risk. Use trusted Lua views too.

## Sessions and notifications

Open **Sessions** with **Ctrl+Shift+O** to see attached and detached sessions on the displayed host. Use a matching host version or [try a separate service](../docs/agents.md#trying-a-new-version-while-keeping-the-old-daemon-running) if older sessions are still running.

- Sessions starts as a flat list. [Filter and sort](../docs/guide/workspace.md#filter-and-sort) with **T** for type, **S** for status, **D** for directory and **O** for order. Press **G** to [group sessions](../docs/guide/workspace.md#how-groups-work). An explicit name such as `./gladterm open --workspace Web --cd "$PWD"` can group sessions across directories.
- Linux reads the executable in the PTY foreground process group. A wrapper may appear as its interpreter. A recognized Claude Code, Codex or OpenCode process launched in a regular shell can show Unknown. Only supported managed Claude Code, Codex and ACP events provide turn status. A custom Chat adapter supplies a name. Completed indicates a finished turn. Concurrent Claude permission requests for identically named tools may be indistinguishable. Check the actual application if events are missing or malformed.
- **Ctrl+Shift+M** opens [Inbox](../docs/guide/workspace.md#read-notifications) and marks alerts read. Click an alert to inspect the live session. **Clear** removes the window's alerts.

Use `./gladterm list --details` interactively or `./gladterm list --json` for scripts. The overview includes the service instance and sessions sorted by ID, workspace, directory, foreground program, PID, control status, agent state and latest notification marker. Protect paths and process information. Conversations, arguments, grid text and event paths are omitted. An explicit `--socket` selects the service that interprets paths.

## Tabs and sessions

Follow [tab navigation and reattachment](../docs/guide/workspace.md#reattach-and-restore) for normal use. New shell tabs run the default shell on the same host and apply [global startup](../docs/startup.md) once. A sibling shell starts in automatic mode without inheriting `--plugin`, `--events`, `--observe` or rules.

Double-click a tab title, choose **Rename tab** in the tab's right-click menu or press **Ctrl+Shift+R** to name a split group. Clear its name to revert to the automatic title. Press **Ctrl+Shift+G** to search by name, session number or remote host. **Current** marks the active tab. The accent bar follows the keyboard selection. Press **Enter** to switch to the selected tab or **Esc** to stay where you are.

Switching away stops polling and destroys the hidden tab's Reader plugin. The service keeps parsing. The tab keeps control, its last frame and local draft. On return the previous frame may briefly appear while the plugin reinitializes. If an application requests focus reporting, Reader tabs also report focus changes. Draft edits stay local and watchers send no such reports.

**Ctrl+Shift+O** opens or focuses the [Sessions pane](../docs/guide/workspace.md#sessions-and-inbox). Select with **↑**, **↓**, **Home** or **End**, then **Enter**, or click the row. **Switch** finds an open pane, **Attach** reconnects without rerunning startup, **View** opens a final screen and **Watch** joins read-only. Press **W** on an unopened row to watch deliberately. **F5** refreshes. The host checks ownership again when a client claims control. See [control handoff](../docs/remote.md#hand-off-control-between-machines).

Press **Ctrl+Shift+W** to close the selected view. Terminals detach and keep running. Middle-clicking a tab or clicking its **×** closes the entire group, including hidden views. The window’s **×** detaches all terminals and saves the layout. When prompted to [discard drafts](../docs/images/native-close.png), **Esc** or **Keep editing** preserves them. A crash or forced close loses unsaved drafts. `./gladterm attach ID` opens a new window for a running service.

To end every session in one tab, right-click it and choose [Close tab and session](../docs/guide/workspace.md#close-panes-and-tabs). This requires control of all its terminal sessions and explicit confirmation. It stops the programs and removes their terminal history.

Closing the last tab opens **Sessions** beside the empty workspace. Press **Enter** on a session to reconnect or **Ctrl+Shift+T** to start a new shell.

**Attach available** opens a tab for each available running session on the host. A [confirmation](../docs/guide/workspace.md#attach-available-sessions) appears before opening five or more. **End all** asks first, protects local drafts and skips sessions controlled elsewhere or watched in this window. It also deletes eligible finished sessions and their history.

In Sessions, [End or Remove](../docs/guide/workspace.md#end-a-session) deletes the session and its history, as does `./gladterm close ID`. Ending a live session stops the program. On glibc Linux, after the last removal and three idle seconds the service attempts to [release unused memory](../bench/soak.md#mvp-memory-use-after-closing-all-sessions). After a failed attach, use `./gladterm list` to check for a newly detached session.

### Slow connections and input methods

The first key goes immediately. While waiting for the host, adjacent queued raw input can be batched. It cannot cross paste review, scroll or resize requests. Mouse motion within a grid cell suppresses duplicate coordinates. A full client queue pauses typing. If the host rejects part of an input stream, the connection closes without resending queued returns. Inspect or clear partial input before continuing.

After restoring the [connection](../docs/remote.md), use **F5** or **Reconnect** on an offline pane. It only reconnects to the same service instance and PTY. The local draft survives. The controller pauses for a screen check before resuming input. If the service restarted, use **Copy draft** before reopening Sessions.

- **Wayland.** A click normally switches views or tabs. Finish or cancel composition first. When Fcitx5 is detected, mouse handoff checks asynchronously for a response. On timeout, wait for the input method to recover and follow the footer. **Esc** can confirm, **F6** can cancel. After reviewed paste, press Esc if prompted to resume. See the [Sway and Fcitx5 experiments](../research/display/README.md).
- **X11.** With `XMODIFIERS=@im=fcitx`, inactive Fcitx5 allows direct clicks, F6 and tab shortcuts. Rime's `UseOnTheSpot` can also allow direct switching once this window has seen inline preedit and composition has finished. Other input methods, hidden candidates, switching by mouse while active or unavailable status can require confirmation. Choose or cancel candidates first, including with Space in a draft. Then press plain **Esc** if asked, or **F6** to cancel a pending switch. Finish visible composition before initiating a switch.
- **Paste review.** If **Review paste** asks you to wait, press Esc to enter review when ready. With IME review enabled, **Ctrl+Shift+V** goes directly to review. Only **Paste once** sends it. After paste or a plugin error, follow the footer to resume. The input method may consume one Esc. Press again only if the prompt remains. A normal grid sends Esc through to the application.

[Real Fcitx5 and Rime tests](../research/ime/native.md) cover hidden candidates, clicks and delayed returns. They rely on ordered input delivery and the input method consuming Esc during composition. [GPUI 0.3.0's X11 interface](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1534) does not identify the original input target to the widget. Other input methods, reconnects after focus loss and IME service crashes require separate verification.

## Restore the last window

Close the whole window with your tabs open. Run `./gladterm` to [restore tabs, splits, stacks and built-in docks](../docs/guide/workspace.md#restore-a-window). Tabs with only built-in tools reopen even if the service has restarted. Terminal sessions require the same running service. `./gladterm --socket PATH` can use a new tunnel path to the same instance. Additional SSH hosts and custom Lua views must be reopened separately. With the same service, a window closed after removing every tab reopens with its docks and no tabs.

Hidden tabs wait until selected to resize. Earlier read-only tabs retain that access. Sessions controlled elsewhere open read-only. Missing sessions are skipped. If the focused view is gone, GladTerm keeps the same tab when possible. If ownership changes during restore, the client releases the batch of connections. Choose **Retry list** to see current ownership.

The client atomically replaces `last-window.json` using a private temporary file. The layout can include local folder and file paths. It excludes terminal contents, drafts, arguments and plugin paths. A close during handoff waits for confirmation of access changes. If saving fails, press **Esc** to continue or **Close without saving**. If the file is damaged, attach individual sessions or repair the file and reopen GladTerm.

## Checks

### Accessibility and input

Run these from the repository root after building both projects. In addition to the X11 test packages, the AT-SPI test needs `dbus-daemon`, `at-spi2-core` and `gir1.2-atspi-2.0` on Ubuntu. For the optional Wayland run, install `weston` with its X11 backend and Pixman renderer, plus `wl-clipboard`.

```bash
native-ui/tests/run.sh native-ui/tests/accessibility.py
native-ui/tests/run.sh native-ui/tests/accessibility.py --wayland
native-ui/tests/run.sh native-ui/tests/accessibility.py --large-dark
native-ui/tests/run.sh native-ui/tests/accessibility.py --wayland --large-light
native-ui/tests/run.sh native-ui/tests/tab_titles.py
native-ui/tests/run.sh native-ui/tests/chat_shortcuts.py
```

The accessibility test operates the title bar on a private D-Bus session through Linux AT-SPI. It activates New tab, verifies tab selection and search, checks menu focus, closes Sessions and Settings with Esc, then pastes two lines containing CJK text into Bash. Only pressing Enter should execute the commands. The Wayland variant runs a native client inside nested Weston. These tests do not establish that a screen reader announces each change or that IME preedit works. The tab title test exercises keyboard and pointer input. The shortcut test uses an isolated Bash alias and test executables to check managed and ordinary launches.

For a manual screen reader check, start GNOME Orca in a test desktop. Open a shell, press **Ctrl+Shift+T** and **Ctrl+Tab**, and listen for the changed session title. Open the logo menu and press **Home**, then **Down**. Check that the selected command is announced and **Esc** returns to the previous pane. Check the active tab at high zoom, with long names and in a narrow window. Run `research/ime/native.sh --on-the-spot chat-send` with the [IME test dependencies](../research/ime/native.md) to check composition and cancellation before sending.

The title bar exposes controls, selected tabs and menu focus through GPUI's AccessKit bridge. Terminal text, Chat content and full keyboard operation across every panel still need dedicated support. Track them in the [release checklist](../TODO.md).

### Build and test commands

The following commands assume the checkout-local Rust toolchain. X11 interaction tests require Xvfb, xauth, xdotool, xclip, python3-gi, gir1.2-gtk-3.0 and python3-pil. [run.sh](tests/run.sh) uses a private display and temporary HOME. The runner detects generic and architecture-specific Lavapipe manifests. Set `VK_DRIVER_FILES` before invoking it to select another path.

- `native-ui/tests/run.sh native-ui/tests/toolbar.py` runs an isolated Weston desktop inside Xvfb. It checks menus, panels, view changes, Bash echo, title-bar dragging, full screen and restore, maximization and minimization. Install Weston 14 and NumPy as well.
- `GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py --measure` measures the Chat composer and original prompt of the same CLI after two turns with fixed local replies. See the [key-to-pixel method](../bench/desktop.md). It requires PyGObject and GDK 3.

```bash
export RUSTUP_HOME="$PWD/target/toolchain"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
rustup run 1.100.1 cargo test --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace
rustup run 1.100.1 cargo clippy --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace --all-targets --no-deps -- -D warnings
native-ui/tests/run.sh native-ui/tests/daily.py
native-ui/tests/run.sh native-ui/tests/board.py
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/primary.py
native-ui/tests/run.sh native-ui/tests/selection.py
native-ui/tests/run.sh native-ui/tests/pressure.py
native-ui/tests/run.sh native-ui/tests/editor.py
native-ui/tests/run.sh native-ui/tests/history.py
native-ui/tests/run.sh native-ui/tests/undo.py
native-ui/tests/run.sh native-ui/tests/quick_select.py
./native-ui/build.sh --example rust_lens
native-ui/tests/run.sh native-ui/tests/flow.py
native-ui/tests/run.sh native-ui/tests/events.py
# Each requires the corresponding original CLI. Model replies come from a local fixture.
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --hooks
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --no-color
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py
native-ui/tests/run.sh native-ui/tests/activities.py
native-ui/tests/run.sh native-ui/tests/adapters.py
native-ui/tests/run.sh native-ui/tests/harness.py
native-ui/tests/run.sh tests/opencode_live.py  # Requires OpenCode 2
native-ui/tests/run.sh native-ui/tests/automatic.py
native-ui/tests/run.sh native-ui/tests/plugins.py
native-ui/tests/run.sh native-ui/tests/plugins.py --paths
native-ui/tests/run.sh native-ui/tests/plugin_install.py
native-ui/tests/run.sh native-ui/tests/actions.py
native-ui/tests/run.sh native-ui/tests/actions.py --readonly
native-ui/tests/run.sh native-ui/tests/actions.py --faults
native-ui/tests/run.sh native-ui/tests/actions.py --cards
native-ui/tests/run.sh native-ui/tests/forms.py
native-ui/tests/run.sh native-ui/tests/inline.py
native-ui/tests/run.sh native-ui/tests/rich.py
native-ui/tests/run.sh native-ui/tests/layout.py --builtin
native-ui/tests/run.sh native-ui/tests/layout.py --redraw
native-ui/tests/run.sh native-ui/tests/layout.py
# These IME checks also require Fcitx5 and Rime.
research/ime/native.sh pane
research/ime/native.sh --on-the-spot split
research/ime/native.sh --on-the-spot history
native-ui/tests/run.sh native-ui/tests/crash.py
native-ui/tests/run.sh native-ui/tests/tabs.py
native-ui/tests/run.sh native-ui/tests/tab_close.py
native-ui/tests/run.sh native-ui/tests/drag_tabs.py
native-ui/tests/run.sh native-ui/tests/window_actions.py
native-ui/tests/run.sh native-ui/tests/window_title.py
native-ui/tests/run.sh native-ui/tests/toolbar.py --actions  # Requires Weston
# Install Git for the built-in views.
native-ui/tests/run.sh native-ui/tests/panes.py
native-ui/tests/run.sh native-ui/tests/builtin_views.py
native-ui/tests/run.sh native-ui/tests/file_edit.py
native-ui/tests/run.sh native-ui/tests/file_gutter.py
native-ui/tests/run.sh native-ui/tests/file_browser.py
native-ui/tests/run.sh native-ui/tests/file_moves.py
native-ui/tests/run.sh native-ui/tests/dock_plugin.py
native-ui/tests/run.sh native-ui/tests/sessions.py
native-ui/tests/run.sh native-ui/tests/session_end.py
native-ui/tests/run.sh native-ui/tests/launcher.py
native-ui/tests/run.sh native-ui/tests/install.py
native-ui/tests/run.sh native-ui/tests/daily_install.py
native-ui/tests/run.sh native-ui/tests/preferences.py
native-ui/tests/run.sh native-ui/tests/opacity.py  # Also needs xcompmgr and python3-tk
native-ui/tests/run.sh native-ui/tests/tab_titles.py
native-ui/tests/run.sh native-ui/tests/workspace.py --failures
native-ui/tests/run.sh native-ui/tests/workspace.py --handoff
# Prepare the isolated OpenSSH fixture described in docs/remote.md for the next tests.
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/session_rename_scope.py
native-ui/tests/run.sh native-ui/tests/remote_chat.py codex "$(readlink -f "$(command -v codex)")"
native-ui/tests/run.sh native-ui/tests/remote_chat.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/workspace.py
# These need no further packages or CLIs.
for test in acp_status appearance automation chat_recovery clear_scrollback colors conflict \
    end_all end_tab floating font_selection ime_paste inline_reconnect kept_drafts language \
    launch_acp launch_menu long_chat palette panel_close project_recipe search_scope \
    session_picker session_scale sessions_replaced symlink_project window_events; do
    native-ui/tests/run.sh "native-ui/tests/$test.py" || echo "Failed: $test"
done
# These need stock CLIs or the packages and fixtures noted at the end of the line.
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/inline_chat.py
native-ui/tests/run.sh native-ui/tests/inline_codex.py "$(readlink -f "$(command -v codex)")"
native-ui/tests/run.sh native-ui/tests/managed_shell.py claude "$(command -v claude)"
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/agent_workspaces.py  # Also needs OpenCode 2
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"  # Also needs the OpenSSH fixture
native-ui/tests/run.sh native-ui/tests/pair.py  # Needs zbarimg and a private IPv4 LAN. See docs/remote.md
native-ui/tests/run.sh native-ui/tests/ime_wayland.py  # Needs Sway, Fcitx5 and Rime. See docs/ime.md
# Build a Ghostty-enabled service as described in docs/vt.md.
GLADTERM_ENGINE=ghostty native-ui/tests/run.sh native-ui/tests/tabs.py --scale
GLADTERM_ENGINE=ghostty taskset -c 0,2,4,6 native-ui/tests/run.sh native-ui/tests/workspace.py --scale
./native-ui/build.sh --example shape_cache
native-ui/tests/run.sh -c 'import os; os.execl("native-ui/target/release/examples/shape_cache","shape_cache")'
```

### What the interaction tests cover

The observations below describe earlier runs on the stated systems. They provide context for reproducing the tests and interpreting the measurements.

- [Launcher](tests/launcher.py) opened a window in a temporary HOME before starting the service. **Retry list** allowed a new shell from the empty list. Reopening kept the same PID and ran startup only once. Creating a second tab ran it again. [Service replacement](tests/crash.py) restarted the test service while Sessions was open. The old list could not claim a new session reusing the same number.
- [Sessions and drafts](tests/sessions.py) detached Bash through a window manager close request, reattached to the same PID and calculated 56 from a retained variable. When a competing connection took control, the UI reported a conflict and kept error-panel keys out of the PTY. Canceling a close preserved a background draft. Explicit discard released both claims and kept four processes alive. This ran once with each backend. On Alacritty, a fifth exited session allowed double-click copy of `archived` from the final screen. A 50-tab Ghostty run also navigated from the bottom of the list to the first row with Home, clicked that row and switched tabs again.
- [Tabs](tests/tabs.py) used Xvfb, Mesa software rendering and Alacritty, starting five Bash processes with five startup invocations. Mouse and keyboard navigation preserved two distinct drafts. Detached shells stayed alive. Two slow starts exposed a missing Enter after the first Bash expression. Tracing showed the text on the control connection without the first return. The old path accepted only plain text until the first frame was processed. The client now receives that frame before accepting keyboard input, either before window creation or in the background task opening a tab. [IME tests](../research/ime/native.md) separately check candidate ownership across switches.
- [Workspace restoration](tests/workspace.py) checks tab order, font sizes, access modes, Reader and the original Bash process over a fresh SSH tunnel. The service replacement case checks that a new service reusing the same session numbers starts a fresh shell. The scale case reopens 100 PTYs, checks control claims and sends an expression to the selected PTY.
- `workspace.py --failures` covers write failures, corrupted state and recovery after repairing the file. With `--handoff` the controller resized the PTY to 72 columns and 20 rows while the watcher had its list open. After takeover, `stty size` returned the new window's 40 rows and 100 columns. The test paused its own service, clicked Release and immediately closed the window. After the service resumed and closing finished, restoring kept the tab read-only.

### Many tabs

All tabs in a window share the GPUI background executor. Each has two independent asynchronous connections. Input commands queue and visibility drives frame requests. Hiding a tab allows the last in-flight response to finish, then stops further polls. If the host has discarded its [delta baseline](../docs/vt.md#what-belongs-in-the-core), the next changed frame includes every row. The terminal service owns the program and scrollback.

In the [100 Bash session measurement](../bench/desktop.md#the-cost-of-multiple-tabs-in-one-window), with four logical cores, GUI thread counts across the three sample points changed from 32 → 130 → 230 in the earlier implementation to 30 → 30 → 30. Each tab still uses two client file descriptors. Budget descriptors separately for the client, host and SSH forwarding processes. A window shares one drawing surface. See the [Intel GPU screenshots](../research/display/README.md#100-tabs-in-one-window) and [high-refresh tests](../research/display/README.md#grid-updates-on-high-refresh-rate-displays).

[Connection stall tests](tests/crash.py) set different variables in two Bash sessions, paused a private host, typed a command and either detached immediately or waited for timeout. Both paths allowed calculations in the other tab and reattachment to the original process. A timeout displayed **Disconnected**. Use `./gladterm list` to check control before reattaching from a new window. Unsent input goes away with the connection. Input already written to the socket may have taken effect. Check the screen before retyping.

[Grid tests](tests/grid.py) compare pixels, clipboard contents and bytes received by real PTY programs. Pausing only the test's own daemon verifies that keys following a pending or rejected paste cannot reach the PTY. The [Reader layout comparison](../research/layout/native.md) measures on-demand layout against a full container and gives procedures for long selections, scrolling and resizing. The [interaction suite](tests/flow.py) also includes optional theme selection in the original Claude Code when `GLADTERM_CLAUDE` points to its executable.

### Why the grid caches row data

Unchanged rows share the same `Arc<Vec<Run>>`. Color conversion happens once when decoding new rows. Each run is positioned and clipped using the host's starting column and width. Adjacent single-width ASCII shares one shaping request. Wide and combining characters are handled separately. Selection and cursor are separate drawing operations. GPUI's [LineLayoutCache](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#874) looks up layouts in the current and previous frame by text, font, size, fixed advance and other attributes. Font library changes invalidate it.

The [cache experiment](examples/shape_cache.rs) checks layout object identity for 2,000 distinct double-width Chinese characters over four window draws. Weak references avoid extending layout lifetimes. One Xvfb run used logical CPU 16 alone, the same release dependencies, rustc 1.100.1, optimization level 2 and 16 codegen units. Foreground colors changed every frame. Timings include string generation, shaping requests and identity comparisons. They exclude painting, compositing and presentation.

| Frame | Additional change | Layouts reused from previous frame | Generation, shaping and comparison |
|---|---|---:|---:|
| 0 | Cold start | 0 / 2000 | 98.146 ms |
| 1 | Replace the first 50 characters in row one | 1950 / 2000 | 7.192 ms |
| 2 | Change font size from 15 to 16 | 0 / 2000 | 117.758 ms |
| 3 | None | 2000 / 2000 | 8.342 ms |

This run demonstrates reuse. Other cores were compiling at the time, so these durations cannot predict interaction latency. In that build, `ShapedLine` itself occupied 2,984 bytes. In a worst-case 100 × 40 grid where every cell has independent styling, retaining another 4,000 full objects would cost about 11.38 MiB for their bodies alone. The client currently relies on GPUI's layout cache. Compare a lighter row cache if profiling identifies repeated lookup, string allocation or drawing-command construction as dominant costs.
