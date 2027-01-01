# GladTerm native desktop

[User guide](../docs/guide/README.md) · [Desktop actions](../docs/actions.md) · [Extension guide](../docs/extensions/README.md) · [Plugin reference](../docs/worker.md) · [Agent sessions](../docs/agents.md) · [Run the checks](#checks)

This is the Rust and GPUI client for Linux, tested on X11 and Wayland. Early previews also run on [macOS](#macos) and [Windows](#windows). It connects to `gladtermd` over a Unix socket, locally or through an [SSH tunnel](../docs/remote.md). The host keeps the processes, terminal state and scrollback. A session can have several watchers and one controller. A detached session can also be taken over by the GTK comparison client.

## Desktop platform boundary

The GPUI client owns tabs, splits, Chat, drafts and the session protocol. Operating-system calls live under [platform](src/platform/mod.rs), selected at compile time. Keep `unsafe` out of the rest of the desktop application.

| Area | Shared client | Linux implementation |
|---|---|---|
| Text layout | [Space mixed scripts and align wide editor characters](src/spacing.rs) before GPUI wraps or caches the line | [Wrap the GPUI text backend](src/platform/text.rs) |
| Input and focus | Pick the next target, check composition, wait for confirmation or cancellation | [Detect input methods and query Fcitx5](src/platform/input.rs), [restore Wayland windows](src/platform/window.rs) |
| Host connections | Route sessions, format messages, verify the ACP process before handing over a draft | [Check local peer PID](src/platform/local.rs), [manage SSH processes and forwarded sockets](src/platform/ssh.rs) |
| Chat events | Parse JSONL, follow new records, check log revision before sending | [Track open files and replacements](src/platform/log.rs), [check permissions and links](src/platform/files.rs) |
| Plugins and Git | Implement plugin requests, Git queries and timeouts | [Manage child processes, process groups and pipes](src/platform/process.rs) |

[East Asian spacing](https://www.unicode.org/reports/tr59/) uses a checked-in lookup table. Only Unicode updates require running `python3 scripts/east_asian_spacing.py` with the Python `regex` version listed in the script. The desktop uses the table directly.

The [action catalog](../control/src/lib.rs) supplies command names, identifiers and defaults. [Window commands](src/tabs/commands.rs) determine availability and [the palette](src/tabs/palette.rs) resolves key overrides. [Grid input](src/grid.rs) encodes actual modifiers for the PTY. When changing a shortcut, check how the operating system maps GPUI's `secondary_key` and `secondary` and which Ctrl combinations reach shells and TUIs.

### macOS

The files named `macos.rs` below [platform](src/platform/mod.rs) hold what differs. [One table](src/platform/shortcuts.rs) maps the shortcuts in the code, which are written as on Linux, to those of macOS. Apart from **Ctrl+Tab**, the terminal gets every plain Ctrl combination. Option acts as Alt with the US and ABC keyboard layouts. Other layouts need it to type characters.

These features are missing or differ:

- Scroll select has no source of pictures and there is no primary selection. Menus leave both out.
- Files cannot open SFTP folders mounted by GVfs. Mount an SSH file system instead.
- The system hides the environment of its own programs. Folder changes in `/bin/zsh` fall back to a `cd` command that you review.
- Previews of videos, fonts and PDF files need the same tools as on Linux, for example from Homebrew. Office documents need LibreOffice in Applications. The memory limit of these tools is checked at intervals.
- File systems without persistent file IDs, such as exFAT, check the real path of an opened folder again before each use.

### Windows

The files named `windows.rs` below [platform](src/platform/mod.rs) hold what differs. GPUI draws with Direct3D 11 and finds fonts through DirectWrite. Our copy of its [Windows backend](../vendor/gpui_platform_windows) looks at bundled fonts first and draws their color emoji. The window keeps the frame of the system, and GladTerm draws the title bar with its buttons.

File operations work on `\\?\` paths, so long and unusual names are safe. While GladTerm checks and changes an item, it holds the folders above it open, and nobody can replace them. Helpers belong to a job that ends with the window. The [guide for Windows](../docs/windows.md#desktop) lists what is missing.

On Windows, build with `cargo build --release --locked` here and in the root, and copy `gladterm-ui.exe` next to `gladterm.exe`. `python tests/windows/test_desktop.py` drives a real window with keys and mouse.

## Build and run

Run commands from the repository root. See the [installation guide](../docs/guide/README.md#build-and-install) for Ubuntu packages, updates and independent development builds. You need rustup, a C compiler, pkg-config, Python 3, fonts and a working Vulkan or OpenGL device. Build the host and desktop separately.

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

The desktop build script also downloads the official [7-Zip](../scripts/fetch_7zip.py) once, checks it and puts it beside the desktop program for [archives](../docs/guide/workspace.md#extract-and-compress-archives). A plain `cargo build` uses `7zz` or `7z` from your `PATH`. Use a recent version, because older ones lack options that GladTerm passes.

It also [builds a small FFmpeg](../scripts/build_ffmpeg.py) for [videos](../docs/guide/workspace.md#play-a-video) and [some sounds](../docs/guide/workspace.md#play-a-sound-file) and puts it there too. This needs curl, make, pip and, on x64, nasm. If one is missing, the script says so and goes on without the small FFmpeg, and both use the `ffmpeg` from your `PATH`. The first time it downloads the source and a compiler and takes one to five minutes. Later builds reuse the result in `target/ffmpeg`. A plain `cargo build` uses the `ffmpeg` from your `PATH`. To add the small one, run `python3 scripts/build_ffmpeg.py`.

The first command installs the Rust version named in `rust-toolchain.toml` if needed. The desktop build script prefers an explicit `RUSTUP_HOME`, then `target/toolchain` in the checkout, then the normal rustup location. Earlier builds of pinned GPUI 0.3.0 with Rust 1.99 ran into unstable APIs.

Install `libxkbcommon-x11-dev` for the X11 linker name. The original Ubuntu x86_64 test machine had only `libxkbcommon-x11.so.0`. If that exact file exists, you can create a checkout-local linker name for this build. The build script adds the directory to `LIBRARY_PATH` when it finds the link.

```bash
mkdir -p native-ui/target/lib
ln -s /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 native-ui/target/lib/libxkbcommon-x11.so
./native-ui/build.sh
```

`./gladterm` starts the default local service if needed and [reopens your last window](#restore-the-last-window). On first launch, a single shell has keyboard focus. To open a fresh shell in the calling directory without replacing the saved layout, use `./gladterm open`. Use `./gladterm open --cd "$HOME"` to set the initial directory explicitly.

New tabs and splits inherit the [current directory](../docs/guide/workspace.md#launch-a-tab-or-split) of the session leader on Linux. Try `cd src` in a shell opened at the repository root, press **Ctrl+Shift+T** and run `pwd`. If the leader’s directory is unavailable, the service tries the launch directory and then its own directory. An explicit starting directory takes precedence. An explicit `--socket` requires an existing service or tunnel. Supply an absolute **host** path for `--cd`. If Sessions cannot connect, restore the original connection and choose **Retry list**.

To try the raw terminal, launch Bash from a checkout. Run `cat tests/guide.txt` inside that shell. Drag over a line and press **Ctrl+Shift+C** to copy it. Use the wrench to [save a screenshot](../docs/guide/terminal.md#save-a-screenshot). Close the window, choose **Keep running**, list sessions and replace `1` with the actual ID in the final command.

```bash
./gladterm open --ui gpui -- /bin/bash --noprofile --norc -i
./gladterm list
./gladterm attach --ui gpui 1
```

For integration tests, the direct invocation is `native-ui/target/release/gladterm-ui SOCKET [ID [--watch]]`. `--watch` opens a read-only session.

## Everyday controls

Choose **Settings → Appearance → Color mode** for Dark or Light. Each palette keeps its own colors. [Customize the active tab label, title and status with Lua](../docs/automation.md#format-a-running-window-with-lua).

See [Terminal and keyboard](../docs/guide/terminal.md) for grid controls, clipboard behavior, search and input methods. The [shortcut editor](../docs/guide/configuration.md#keyboard-shortcuts) uses **Ctrl+Alt+K**, the command palette **Ctrl+Shift+P** and Help **Ctrl+Alt+H**.

- **Title bar.** Click the logo for Settings. The active tab has an accent line along its top edge. As space runs out, tabs hide the close button and then the title. Hover for the full name. When the current program offers a second view, the speech bubble on the left opens Chat and the prompt icon on the right returns to Terminal.
- **Launch.** Click **+** for a shell tab. Hover over **+** for programs or **New pane** for tools. [Choose a destination](../docs/guide/workspace.md#launch-a-tab-or-split), then click a program or tool. Both menus offer four splits, **New tab** and **New window**. Tools can also be pinned to the left, right or bottom of the window. Click **New pane** to add missing Files, Sessions and Git tabs to the left dock. Files opens first and follows the selected local session. With no terminal selected, Files starts at `/`.
- **Search.** Click the magnifying glass to search terminal output, tab names and session numbers. The search starts with the current terminal and opens in its own window. Hover to choose **Terminal**, **File**, **AI conversations**, **Commands** or **Help**. Use **Ctrl+Tab** and **Ctrl+Shift+Tab** to change sections. Manage [local indexes](../docs/guide/index.md) in Settings.
- **Selection.** Double-click splits words on whitespace and punctuation while preserving paths, URLs and combining marks. Triple-click includes visible soft wraps. Shift+click extends a selection across scrollback. Scrolling while dragging extends it to the row under the pointer. Changes to content, style or wrapping invalidate affected selections. The grid exports the selection to Linux PRIMARY on mouse release. Programs can capture mouse input, including middle-click. Use **Shift+drag** or **Shift+right-click** to override them.
- **Context menus.** Chat copies visible selected text and can quote it into an open draft. Editors offer cut, copy, paste and select all. Use the arrow keys, Home or End to select an enabled command. **Enter** with no command selected leaves the shell and draft untouched. Paste uses the same checks as the keyboard and adds no return.
- **Terminal search.** In Terminal, press **Ctrl+Shift+F** to search the current screen and retained history. Search opens in its own window and highlights the matches in the terminals too. [Check more sessions](../docs/guide/terminal.md#choose-sessions) to search across tabs, splits and detached sessions. The service keeps up to 4,000 history rows and gives a search up to 4 MiB of text. Hidden characters stay hidden. Focus reports from opening Search or switching tabs preserve the scroll position. A jump requires control and a current snapshot. Use **F5** to refresh. In Chat, **Ctrl+Shift+F** searches [the current conversation](../docs/agents.md#long-conversations-and-search).
- **[Settings](../docs/theme.md).** Press **Ctrl+,** to open a separate window. **Ctrl+Tab** cycles through Appearance, Fonts & layout, Terminal, Agents, Language, Hosts, Plugins, Keyboard shortcuts, Search, Tools & Notifications, CLI permissions and About & updates. Appearance controls the window, terminal and editor palettes, opacity and blur. Terminal controls wheel scrolling and right-click behavior. Choose the interface language and regional CJK glyphs on the [Language page](../docs/languages.md). Set font families, sizes and Chat width on the second page. New windows load [settings.json](../docs/theme.md#edit-the-file-by-hand). Launch from a shell to diagnose invalid settings.

[settings.json](settings.json) defines the sidebar, page and row order, grouping, spacing, preview placement, field types, bindings, choices, ranges, keywords and help text. The desktop embeds this layout at build time. Rust implements the controls, validation and specialized editors for launchers, SSH connections, plugins and keyboard shortcuts. **Ctrl+F** filters across pages. The code button edits [the current page’s configuration file](../docs/guide/configuration.md). The user’s `settings.json` contains preferences only. The layout file in this directory is a separate build input.

### Agent sessions

Type `claude` or `codex` in a new default Linux Bash or Zsh shell. Switch the managed session to Chat with **F6**. For a recognized local ACP program, **Chat** opens a new conversation in a separate tab. See [agents](../docs/agents.md) and [extensions](../docs/extensions/README.md).

When a response looks wrong, compare **Source** with **Preview**. Check the message in `agent.rs` and `feed.rs` before changing the layout. The Markdown parser in `worker/rich/markdown.rs` projects source ranges onto displayed text. Keep the link ranges in `worker/links.rs` and selection behavior in `chat_view.rs` consistent with that projection. The full message, a dragged table selection and one copied link have different clipboard formats.

To check a table and a queued message with local replies, run these commands from the repository root. The first uses an ACP fixture alone. The second requires Claude Code and runs it against a loopback server. It does not verify provider sign-in or a live account.

```bash
native-ui/tests/run.sh native-ui/tests/chat_table.py
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_busy.py --withdraw
```

The second case queues a follow-up from Chat, withdraws it in the Claude TUI and submits a replacement. For this failure, inspect `chat/queue.rs` and `platform/transcript.rs`. Match the live process and queue events. The newest transcript in a directory may belong to a different conversation.

## Splits and docks

To put the file tree beside your shell, hover over **New pane**, choose **Split right**, then click **Files**. To give **Files** a tab of its own, select **New tab** instead. Every choice creates a separate instance. Drag a tab to move it. Use the editor selector in Files to target an editor in any window in this process. The tool’s shortcut focuses it where it is or opens it in a [pinned dock](../docs/guide/workspace.md#docks-and-project-tools).

| Action | Default shortcut |
|---|---|
| Focus next pane | Ctrl+Shift+Space |
| [Browse files](../docs/guide/workspace.md#browse-local-folders) | Ctrl+Shift+B |
| Open the [Editor](../docs/guide/workspace.md#edit-a-local-file) | Ctrl+Shift+K |
| Review [Git history and changes](../docs/guide/workspace.md#inspect-git-changes) | Ctrl+Shift+G |
| Find a [local Lua view](../docs/worker.md#add-a-custom-docked-view) by name | Ctrl+Shift+P |

For a terminal without a header next to a split tool, use the six-dot grip to the left of the PTY number. Drag the grip or a pane header onto another pane’s center to [stack views](../docs/guide/workspace.md#arrange-existing-views) or onto an edge to split that pane. Click a header to switch views in a stack. Drag a tool from a dock by its header to move it into the layout. You can split a pinned dock horizontally or vertically by dropping a tool at a pane edge.

During a drag, **New tab** and **New window** replace the three title bar buttons beside the tabs. Drop a pane or dock tab on **New tab** to give it a tab of its own. Drop an existing top-level tab there to move it to the end of the strip. **New window** opens a separate window with the dragged view or [the entire split group](../docs/guide/workspace.md#move-work-to-another-window). Terminal sessions keep running and Editor keeps unsaved changes. Each window has its own tabs, splits and docks. For automation, use the window ID from `./gladterm cli list-windows`.

Drag a divider or double-click for equal halves. Focus a pane by clicking or use the keyboard to avoid a mouse event in an application. Check the highlighted top edge and the terminal’s footer ID. **Zoom** or **Ctrl+Shift+Z** temporarily expands a main pane while keeping docks visible. **Restore**, a second press or a focus change restores the split. Other programs continue to run. Detaching one pane fills the gap with the remaining panes.

Pinned docks stay in place across tabs. [Split a pinned dock](../docs/guide/workspace.md#split-a-pinned-dock) to keep Files beside Editor. Drag the dock’s inner edge to resize the dock or an internal divider to resize adjacent tools. Right-click a tool header to move it to another dock. **Close view** removes just that view.

- Files, Editor and Git use a [local folder](../docs/guide/workspace.md#browse-local-folders). Enter a path or follow an active or specific local terminal. Remote output cannot select a local project path.
- Select a file in **Files** or enter a path in **Editor** with **Ctrl+L**. Text keeps the decoded document in memory without a fixed file size cutoff. For large documents the editor lays out and highlights text near the viewport. Hex can edit files up to 256 KiB. Hex overwrites bytes without changing the file length. In Text, use the status bar for line wrapping, language and encoding, **Ctrl+F** to find and **Ctrl+G** to go to a line. **Ctrl+S** saves changes. Image previews support animated GIF and WebP files.
- In Git, click a commit for its patch and **History** to return to the list. Switch between **File** and **Project** for the same revision. **Worktree** compares tracked content with HEAD, including staged and unstaged changes.
- Use trusted local projects. Git disables external diffs and textconv and refuses working comparisons with clean or process filters. Concurrent changes to parent directories or Git configuration remain a risk. Use trusted Lua views too.

## Sessions and notifications

Open **Sessions** with **Ctrl+Shift+O** to see attached and detached sessions on the displayed host. Use a matching host version or [try a separate service](../docs/agents.md#trying-a-new-version-while-keeping-the-old-daemon-running) if older sessions are still running.

- Sessions starts as a flat list. [Filter and sort](../docs/guide/workspace.md#filter-and-sort) with **T** for type, **S** for status, **D** for directory and **O** for order. Press **G** to [group sessions](../docs/guide/workspace.md#how-groups-work). An explicit name such as `./gladterm open --workspace Web --cd "$PWD"` can group sessions across directories.
- Linux reads the executable in the PTY foreground process group. For a script that Node.js, Bun, Python or a shell runs, it also checks the script. Managed Claude Code, Codex and ACP events provide exact turn status. For [22 agents without events](../docs/agents.md#status-of-agents-without-events) the service reads the screen, and the status can stay Unknown. A custom Chat adapter supplies a name. Completed indicates a finished turn. Concurrent Claude permission requests for identically named tools may be indistinguishable. Check the actual application if events are missing or malformed.
- **Ctrl+Shift+M** or a click on the bell opens the [notifications](../docs/guide/workspace.md#read-notifications). Click one to go to its live session, which removes it from the list. **Clear all** empties the list.

Use `./gladterm list --details` interactively or `./gladterm list --json` for scripts. The overview includes the service instance and sessions sorted by ID, workspace, directory, foreground program, PID, control status, agent state and latest notification marker. Protect paths and process information. Conversations, arguments, grid text and event paths are omitted. An explicit `--socket` selects the service that interprets paths.

## Tabs and sessions

Follow [tab navigation and reattachment](../docs/guide/workspace.md#reattach-and-restore) for normal use. New shell tabs run the default shell on the same host and apply [global startup](../docs/startup.md) once.

Double-click a tab title, choose **Rename tab** in the tab's right-click menu or press **Ctrl+Shift+R** to name a split group. Clear its name to revert to the automatic title. Press **Ctrl+Alt+P** to search by name, session number or remote host. **Current** marks the active tab. The accent bar follows the keyboard selection. Press **Enter** to switch to the selected tab or **Esc** to stay where you are.

Switching away stops polling. The service keeps parsing. The tab keeps control, its last frame and local draft. On return the previous frame may briefly appear while the plugin reinitializes. If an application requests focus reporting, Chat tabs also report focus changes. Draft edits stay local and watchers send no such reports.

**Ctrl+Shift+O** opens or focuses the [Sessions pane](../docs/guide/workspace.md#sessions-and-notifications). Select with **↑**, **↓**, **Home** or **End**, then **Enter**, or click the row. **Switch** finds an open pane, **Attach** reconnects without rerunning startup, **View** opens a final screen and **Watch** joins read-only. Press **W** on an unopened row to watch deliberately. **F5** refreshes. The host checks ownership again when a client claims control. See [control handoff](../docs/remote.md#hand-off-control-between-machines).

Press **Ctrl+Shift+W** to close the selected view. Choose **Keep running** to detach or **End session** to stop the program and delete its history. Middle-clicking a tab or clicking its **×** closes the entire group, including hidden views. The window’s **×** follows the separate [window close policy](../docs/guide/configuration.md#closing). Both policies ask by default. When prompted to discard drafts, **Esc** or **Keep editing** preserves them. A crash or forced close loses unsaved drafts. `./gladterm attach ID` opens a new window for a running service.

To end every session in one tab, right-click it and choose [Close tab and session](../docs/guide/workspace.md#close-panes-and-tabs). This requires control of all its terminal sessions and explicit confirmation. It stops the programs and removes their terminal history.

Closing the last tab keeps your pinned docks. An empty window closes if another one is open. The last one stays as an empty workspace. Press **Ctrl+Shift+O** to open **Sessions**. Press **Enter** on a session to reconnect or **Ctrl+Shift+T** to start a new shell.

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

Under [Settings → Terminal → Startup](../docs/guide/configuration.md#startup), choose whether to restore the layout and window geometry independently. Both options start enabled. **Show Sessions and Files by default** starts off.

Close the main window with your tabs open. The next launch restores its window size and maximized state. Window placement depends on the compositor. To include other local windows in the same process, turn on **Restore additional windows** and close the main window first. A separate `./gladterm open` process leaves the saved layout untouched. Run `./gladterm` to [restore tabs, splits, stacks and built-in docks](../docs/guide/workspace.md#restore-a-window), including splits within a dock. Tabs with only built-in tools reopen even if the service has restarted. Terminal sessions require the same running service. After a restart, supported agents [continue their conversations](../docs/agents.md#continuing-after-a-restart) in new sessions. `./gladterm --socket PATH` can use a new tunnel path to the same instance. Additional SSH hosts and custom Lua views must be reopened separately. With the same service, a main window closed after removing every tab reopens with its docks and no tabs.

Hidden tabs wait until selected to resize. Earlier read-only tabs retain that access. Sessions controlled elsewhere open read-only. Missing sessions are skipped. The window keeps its saved docks even if all sessions are gone. If the focused view is gone, GladTerm keeps the same tab when possible. If ownership changes during restore, the client releases the batch of connections. Choose **Retry list** to see current ownership.

The client atomically replaces `last-window.json` using a private temporary file. The layout can include local folder and file paths. For an agent pane it includes the conversation ID and folder, or the command that the agent [reported](../docs/agents.md#programs-that-report-how-to-resume-them). It excludes terminal contents, drafts, the arguments of other programs and plugin paths. While agents run, the main window also saves the layout about every 15 seconds. A close during handoff waits for confirmation of access changes. If saving fails, press **Esc** to continue or **Close without saving**. If the file is damaged, attach individual sessions or repair the file and reopen GladTerm.

## Checks

### Accessibility and input

Run these from the repository root after building both projects. In addition to the X11 test packages, the AT-SPI test needs `dbus-daemon`, `at-spi2-core` and `gir1.2-atspi-2.0` on Ubuntu. For the optional Wayland run, install `weston` with its X11 backend and Pixman renderer, plus `wl-clipboard`.

```bash
native-ui/tests/run.sh native-ui/tests/accessibility.py
native-ui/tests/run.sh native-ui/tests/accessibility.py --wayland
native-ui/tests/run.sh native-ui/tests/accessibility.py --large-dark
native-ui/tests/run.sh native-ui/tests/accessibility.py --wayland --large-light
native-ui/tests/run.sh native-ui/tests/screen_reader.py
native-ui/tests/run.sh native-ui/tests/screen_reader.py --chat
native-ui/tests/run.sh native-ui/tests/orca_speech.py
native-ui/tests/run.sh native-ui/tests/orca_speech.py --chat
native-ui/tests/run.sh native-ui/tests/tab_titles.py
native-ui/tests/run.sh native-ui/tests/chat_shortcuts.py
```

The accessibility test operates the title bar on a private D-Bus session through Linux AT-SPI. It activates New tab, verifies tab selection and search, opens the command palette and the Plugins page, closes Sessions and Settings with Esc, then pastes two lines containing CJK text into Bash. Only pressing Enter should execute the commands. The Wayland variant runs a native client inside nested Weston. The screen reader test reads terminal text, the caret, a selection, a hidden password line and Chat, and checks what the events of new output contain. These tests do not establish that a person can follow a screen reader or that IME preedit works. The tab title test exercises keyboard and pointer input. The shortcut test uses an isolated Bash alias and test executables to check managed and ordinary launches.

`orca_speech.py` needs Orca and is not part of CI. It runs the real Orca with a silent speech service and writes what it says to `native-ui/target/orca-speech.txt`. For an Orca that is unpacked and not installed, set `GLADTERM_ORCA` to the folder that contains its `usr`.

For a person with a screen reader there is a [trial of 20 minutes](../docs/screen-reader-trial.md). For a quick manual check, start GNOME Orca in a test desktop. Open a shell, press **Ctrl+Shift+T** and **Ctrl+Tab**, and listen for the changed session title. Click the logo and press **Ctrl+Tab**. Check that the selected settings page is announced and **Esc** returns to the previous pane. Check the active tab at high zoom, with long names and in a narrow window. Run `research/ime/native.sh --on-the-spot chat-send` with the [IME test dependencies](../research/ime/native.md) to check composition and cancellation before sending.

[speech.rs](src/speech.rs) adds the text of terminals and input fields to GPUI's AccessKit tree. It exists only while assistive technology is active. A pane then keeps the text it last gave out and replaces it when output pauses, or every five seconds while it does not. On Linux it first removes the rows that scrolled away, because AT-SPI describes a change by the shared start and end of two texts. Orca reads text that a terminal inserts. macOS and Windows get an announcement of at most ten lines instead. The service reports `hidden_input` when a terminal reads whole lines without echo.

### Build and test commands

X11 interaction tests require Xvfb, xauth, xdotool, xclip, python3-dbus, dbus-daemon, python3-gi, gir1.2-gtk-3.0 and python3-pil. [run.sh](tests/run.sh) uses a private display and temporary HOME. The runner detects generic and architecture-specific Lavapipe manifests. Set `VK_DRIVER_FILES` before invoking it to select another path.

- `native-ui/tests/run.sh native-ui/tests/toolbar.py` runs an isolated Weston desktop inside Xvfb. It checks menus, panels, view changes, Bash echo, title-bar dragging, full screen and restore, maximization and minimization. Install Weston 14 and NumPy as well.
- `native-ui/tests/run.sh native-ui/tests/window_drop.py` uses the same Weston setup to move a live Bash between windows and type into the resulting split. The X11 drag tests are in `native-ui/tests/panes.py`.
- `native-ui/tests/run.sh native-ui/tests/scroll_select.py` shares a drawn window through a private PipeWire and a fake portal. It never contacts your desktop. Install python3-dbus, pipewire-bin and the [GStreamer packages](../docs/guide/terminal.md#join-a-long-page-with-scroll-select). It skips without the tools.
- `GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py --measure` measures the Chat composer and original prompt of the same CLI after two turns with fixed local replies. See the [key-to-pixel method](../bench/desktop.md). It requires PyGObject and GDK 3.

```bash
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
python3 scripts/fetch_7zip.py  # The archive tests need 7-Zip.
python3 scripts/build_ffmpeg.py  # The video tests use it, or the ffmpeg of the system.
cargo test --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace
cargo clippy --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace --all-targets --no-deps -- -D warnings
native-ui/tests/run.sh native-ui/tests/spacing.py
native-ui/tests/run.sh native-ui/tests/acp_tui.py
native-ui/tests/run.sh native-ui/tests/launch_acp.py --agy
native-ui/tests/run.sh native-ui/tests/launch_acp.py --dsh
native-ui/tests/run.sh native-ui/tests/daily.py
native-ui/tests/run.sh native-ui/tests/board.py
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/tools.py
native-ui/tests/run.sh native-ui/tests/ime_paste.py
native-ui/tests/run.sh native-ui/tests/grid_reuse.py
native-ui/tests/run.sh native-ui/tests/primary.py
native-ui/tests/run.sh native-ui/tests/selection.py
native-ui/tests/run.sh native-ui/tests/pressure.py
# Each requires the corresponding original CLI. Model replies come from a local fixture.
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --hooks
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --no-color
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py
native-ui/tests/run.sh native-ui/tests/harness.py
native-ui/tests/run.sh tests/opencode_live.py  # Requires OpenCode 2
# These IME checks also require Fcitx5 and Rime.
research/ime/native.sh pane
research/ime/native.sh --on-the-spot split
research/ime/native.sh --on-the-spot history
native-ui/tests/run.sh native-ui/tests/crash.py
native-ui/tests/run.sh native-ui/tests/tabs.py
native-ui/tests/run.sh native-ui/tests/tab_close.py
native-ui/tests/run.sh native-ui/tests/closing.py
native-ui/tests/run.sh native-ui/tests/drag_tabs.py
native-ui/tests/run.sh native-ui/tests/window_actions.py
native-ui/tests/run.sh native-ui/tests/window_title.py
native-ui/tests/run.sh native-ui/tests/toolbar.py --actions  # Requires Weston
# Install Git for the built-in views.
native-ui/tests/run.sh native-ui/tests/panes.py
native-ui/tests/run.sh native-ui/tests/session_panes.py
native-ui/tests/run.sh native-ui/tests/resize_corners.py
native-ui/tests/run.sh native-ui/tests/builtin_views.py
native-ui/tests/run.sh native-ui/tests/git_source.py
native-ui/tests/run.sh native-ui/tests/file_edit.py
native-ui/tests/run.sh native-ui/tests/file_folds.py
native-ui/tests/run.sh native-ui/tests/file_segments.py
native-ui/tests/run.sh native-ui/tests/file_gutter.py
native-ui/tests/run.sh native-ui/tests/shared_editor.py
native-ui/tests/run.sh native-ui/tests/file_browser.py
native-ui/tests/run.sh native-ui/tests/file_moves.py
native-ui/tests/run.sh native-ui/tests/file_index.py
native-ui/tests/run.sh native-ui/tests/index_settings.py
native-ui/tests/run.sh native-ui/tests/project_location.py
native-ui/tests/run.sh native-ui/tests/chat_links.py
native-ui/tests/run.sh native-ui/tests/dock_plugin.py
native-ui/tests/run.sh native-ui/tests/plugin_packages.py
native-ui/tests/run.sh native-ui/tests/plugin_parts.py
native-ui/tests/run.sh native-ui/tests/sessions.py
native-ui/tests/run.sh native-ui/tests/session_end.py
native-ui/tests/run.sh native-ui/tests/launcher.py
native-ui/tests/run.sh native-ui/tests/startup.py
native-ui/tests/run.sh native-ui/tests/install.py
native-ui/tests/run.sh native-ui/tests/daily_install.py
native-ui/tests/run.sh native-ui/tests/preferences.py
native-ui/tests/run.sh native-ui/tests/settings_search.py
native-ui/tests/run.sh native-ui/tests/settings_files.py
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
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py
native-ui/tests/run.sh native-ui/tests/mixed_hosts.py --protocols
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/workspace.py
# These need no further packages or CLIs.
for test in acp_status agy_chat appearance automation chat_earlier chat_forms chat_recovery clear_scrollback colors conflict \
    end_all end_tab floating font_selection ime_paste inline_reconnect kept_drafts language \
    launch_acp launch_menu long_chat palette panel_close project_recipe search_memory search_scope search_slow \
    session_picker session_scale sessions_replaced symlink_project ui_scale window_events; do
    native-ui/tests/run.sh "native-ui/tests/$test.py"
done
# These need stock CLIs or the packages and fixtures noted at the end of the line.
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/inline_chat.py
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_pictures.py
native-ui/tests/run.sh native-ui/tests/inline_codex.py "$(readlink -f "$(command -v codex)")"
native-ui/tests/run.sh native-ui/tests/managed_shell.py claude "$(command -v claude)"
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/agent_workspaces.py  # Also needs OpenCode 2
native-ui/tests/run.sh native-ui/tests/remote_agents.py codex "$(command -v codex)"  # Or claude. Also needs the OpenSSH fixture
native-ui/tests/run.sh native-ui/tests/pair.py  # Needs zbarimg and a private IPv4 LAN. See docs/remote.md
native-ui/tests/run.sh native-ui/tests/ime_wayland.py  # Needs Sway, Fcitx5 and Rime. See docs/ime.md
# Build a service with libghostty as described in docs/vt.md.
native-ui/tests/run.sh native-ui/tests/tabs.py --scale
taskset -c 0,2,4,6 native-ui/tests/run.sh native-ui/tests/workspace.py --scale
./native-ui/build.sh --example shape_cache
native-ui/tests/run.sh -c 'import os; os.execl("native-ui/target/release/examples/shape_cache","shape_cache")'
```

### What the interaction tests cover

The observations below describe earlier runs on the stated systems. They provide context for reproducing the tests and interpreting the measurements.

- [Launcher](tests/launcher.py) opened a window in a temporary HOME before starting the service. **Retry list** allowed a new shell from the empty list. Reopening kept the same PID and ran startup only once. Creating a second tab ran it again. [Service replacement](tests/crash.py) restarted the test service while Sessions was open. The old list could not claim a new session reusing the same number.
- [Sessions and drafts](tests/sessions.py) detached Bash through a window manager close request, reattached to the same PID and calculated 56 from a retained variable. When a competing connection took control, the UI reported a conflict and kept error-panel keys out of the PTY. Canceling a close preserved a background draft. Explicit discard released both claims and kept four processes alive. This ran once with each backend. On Alacritty, a fifth exited session allowed double-click copy of `archived` from the final screen. A 50-tab Ghostty run also navigated from the bottom of the list to the first row with Home, clicked that row and switched tabs again.
- [Tabs](tests/tabs.py) used Xvfb, Mesa software rendering and Alacritty, starting five Bash processes with five startup invocations. Mouse and keyboard navigation preserved two distinct drafts. Detached shells stayed alive. Two slow starts exposed a missing Enter after the first Bash expression. Tracing showed the text on the control connection without the first return. The old path accepted only plain text until the first frame was processed. The client now receives that frame before accepting keyboard input, either before window creation or in the background task opening a tab. [IME tests](../research/ime/native.md) separately check candidate ownership across switches.
- [Workspace restoration](tests/workspace.py) checks tab order, font sizes, access modes and the original Bash process over a fresh SSH tunnel. The service replacement case checks that a new service reusing the same session numbers starts a fresh shell. The scale case reopens 100 PTYs, checks control claims and sends an expression to the selected PTY.
- `workspace.py --failures` covers write failures, corrupted state and recovery after repairing the file. With `--handoff` the controller resized the PTY to 72 columns and 20 rows while the watcher had its list open. After takeover, `stty size` returned the new window's 40 rows and 100 columns. The test paused its own service, clicked Release and immediately closed the window. After the service resumed and closing finished, restoring kept the tab read-only.

### Many tabs

All tabs in a window share the GPUI background executor. Each has two independent asynchronous connections. Input commands queue and visibility drives frame requests. Hiding a tab allows the last in-flight response to finish, then stops further polls. If the host has discarded its [delta baseline](../docs/vt.md#what-belongs-in-the-core), the next changed frame includes every row. The terminal service owns the program and scrollback.

In the [100 Bash session measurement](../bench/desktop.md#the-cost-of-multiple-tabs-in-one-window), with four logical cores, GUI thread counts across the three sample points changed from 32 → 130 → 230 in the earlier implementation to 30 → 30 → 30. Each tab still uses two client file descriptors. Budget descriptors separately for the client, host and SSH forwarding processes. A window shares one drawing surface. See the [Intel GPU screenshots](../research/display/README.md#100-tabs-in-one-window) and [high-refresh tests](../research/display/README.md#grid-updates-on-high-refresh-rate-displays).

[Connection stall tests](tests/crash.py) set different variables in two Bash sessions, paused a private host, typed a command and either detached immediately or waited for timeout. Both paths allowed calculations in the other tab and reattachment to the original process. A timeout displayed **Disconnected**. Use `./gladterm list` to check control before reattaching from a new window. Unsent input goes away with the connection. Input already written to the socket may have taken effect. Check the screen before retyping.

[Grid tests](tests/grid.py) compare pixels, clipboard contents and bytes received by real PTY programs. Pausing only the test's own daemon verifies that keys following a pending or rejected paste cannot reach the PTY. The historical [Reader layout comparison](../research/layout/native.md) measures on-demand layout against a full container and gives procedures for long selections, scrolling and resizing. The [interaction suite](tests/flow.py) also includes optional theme selection in the original Claude Code when `GLADTERM_CLAUDE` points to its executable.

### Terminal screenshot export

The [Tools menu](src/tabs/tools.rs) starts a background job in [grid/capture.rs](src/grid/capture.rs). It uses the client's current frame, or asks the service for one if the tab is hidden. A separate read connection then fetches styled rows from the same service instance and revision. It uses neither the plaintext search transcript nor simulated scrolling. Each page reuses the terminal's font shaping and palette. The encoder streams one physical row at a time into a private file and publishes the PNG only on success.

[platform/portal.rs](src/platform/portal.rs) asks the desktop for an area or a color. [Its test](tests/tools.py) runs a [stand-in service](tests/fake_portal.py) on a private D-Bus daemon. Never point it at your own session bus. Add `GLADTERM_CAPTURE=1` to keep pictures of the menus in `native-ui/target`. The test uses synthetic output. Never capture personal scrollback for a fixture.

### Why the grid caches row data

The tab strip tracks the bounds of every tab for navigation and drag targets. It lays out the contents of visible tabs, or every tab when accessibility is active. The local program watcher runs only for the active terminal. Settings discovers plugins and available font names when their page or search needs them. Monospace detection starts on the Fonts page.

Unchanged rows share the same `Arc<[Run]>`. Color conversion happens once when decoding new rows. Each run is positioned and clipped using the host's starting column and width. Adjacent single-width ASCII shares one shaping request. Adjacent components of a single emoji with the same style share shaping and selection while retaining the terminal’s full cell span. Other wide and combining characters are handled separately. Selection and cursor are separate drawing operations. GPUI's [LineLayoutCache](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#874) looks up layouts in the current and previous frame by text, font, size, fixed advance and other attributes. Font library changes invalidate it.

The [cache experiment](examples/shape_cache.rs) checks layout object identity for 2,000 distinct double-width Chinese characters over four window draws. Weak references avoid extending layout lifetimes. One Xvfb run used logical CPU 16 alone, the same release dependencies, rustc 1.100.1, optimization level 2 and 16 codegen units. Foreground colors changed every frame. Timings include string generation, shaping requests and identity comparisons. They exclude painting, compositing and presentation.

| Frame | Additional change | Layouts reused from previous frame | Generation, shaping and comparison |
|---|---|---:|---:|
| 0 | Cold start | 0 / 2000 | 98.146 ms |
| 1 | Replace the first 50 characters in row one | 1950 / 2000 | 7.192 ms |
| 2 | Change font size from 15 to 16 | 0 / 2000 | 117.758 ms |
| 3 | None | 2000 / 2000 | 8.342 ms |

This run demonstrates reuse. Other cores were compiling at the time, so these durations cannot predict interaction latency. In that build, `ShapedLine` itself occupied 2,984 bytes. In a worst-case 100 × 40 grid where every cell has independent styling, retaining another 4,000 full objects would cost about 11.38 MiB for their bodies alone.

The [grid](src/grid/layout.rs) keeps shared references to GPUI's color-independent `LineLayout` objects for visible rows. Scrolling moves the original immutable rows between screen positions when the host verifies their contents. A font or cell-size change drops the cached layouts. Hiding a tab releases them. This saves shaping and lookup work. The renderer still submits drawing commands for visible cells, including [lines, blocks and similar symbols](src/grid/blocks.rs) drawn directly to the cell edges. The [scroll and resize test](tests/grid_reuse.py) checks actual pixels before and after scrolling, resizing, editing and moving the cursor.
