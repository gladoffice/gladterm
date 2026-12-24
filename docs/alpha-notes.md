# GladTerm v1.0.0-alpha.0.dev.8 pre-alpha

This preview is for testing. Keep another terminal available. Before installing a release package, [verify the build provenance](linux-release.md#verify-the-download). Before upgrading, save your work and read the [upgrade and rollback instructions](linux-release.md#upgrade-without-interrupting-work). Installing new files leaves the running daemon and its sessions on their original version.

The first alpha is made for Linux first, on x64 and ARM64. The same release has early previews for [macOS](#first-macos-preview) and [Windows 11 on x64 and ARM64](#first-windows-preview) with much less testing.

The first section lists what is new in alpha.1, the first public alpha. The sections after it cover the dev.4 to dev.8 previews, with instructions updated for the current version.

## What changed in alpha.1

### Terminal and windows

- **See pictures in the terminal.** GladTerm now shows [SIXEL, animations of the Kitty protocol and Unicode placeholders](guide/terminal.md#show-pictures), which let pictures work inside tmux. The number and size of the pictures in each terminal are limited.
- **Color, copy and reopen tabs.** Right-click a tab to [give it a color](guide/workspace.md#arrange-tabs-and-panes) or [duplicate it](guide/workspace.md#duplicate-a-tab). **Ctrl+Alt+Shift+T** [reopens the last closed tab](guide/workspace.md#reopen-a-closed-tab). Commands do not run again.
- **Several keys for one action.** [Keyboard shortcuts](guide/configuration.md#keyboard-shortcuts) shows all keys of an action and adds or removes them one by one. The **+** and **New pane** menus, paste review and dialogs work without a mouse.
- **Marks for prompts.** New Bash and Zsh tabs [mark their prompts and commands](startup.md#marks-of-prompts-and-commands). **Ctrl+Shift+Up** jumps to the previous prompt, and `gladterm terminal run` knows the exit code. Your shell files stay unchanged, and you can turn this off.
- **Use a screen reader.** Terminals, Chat, input fields and menus now [describe themselves](guide/terminal.md#use-a-screen-reader) to screen readers. Automated tests check this only on Linux, through the interface that Orca uses. Nobody has tried Orca on a real desktop yet.
- **Notifications of programs.** Programs can send [OSC 99 notifications](guide/workspace.md#notifications-from-programs) and use the [pixel mouse](vt.md#mode-1016-and-osc-99).
- **Search in its own window.** Terminal, File, AI conversations, Commands and Help now open in one window that you can move aside. While you search terminal output, the terminals highlight every match. Pick the [sessions to search](guide/terminal.md#choose-sessions) in one list with checkboxes. It replaces the four search scopes. A terminal search starts with the current terminal, ignores case and stays open when you jump to a match.
- **Open windows faster.** New windows, including Search and Settings, reuse the graphics pipelines of open ones instead of compiling them again.
- **Paste while a program redraws.** Earlier versions often refused a paste while Claude Code was working. A paste now arrives in order with the keys you type.
- **Paste a picture with Ctrl+V.** With **Ctrl+V to paste** turned on, a clipboard that holds only a picture sends Ctrl+V to the program, so Claude Code can attach it.
- **See when a new release is out.** GladTerm asks GitHub for the latest release once a day and shows an icon in the title bar when there is a newer one. Click it for the release notes and the update steps. GladTerm never downloads or installs an update. The request does not contain your version or an identifier, but GitHub sees your IP address, as with any request. Turn the [check](guide/README.md#update-notices) off in **Settings → About**.
- Windows that draw their own frame have a thin border. **Ctrl+,** also opens Settings while Files, Git or Editor in a dock has the focus.
- **Open a window with Ctrl+Shift+N** (Command+N on macOS). It starts a shell in the folder of the last active terminal. In Files, Ctrl+Shift+N creates a folder instead.
- **Safer with hostile output and files.** A flood of terminal queries no longer ends a session, and scrolled-back output stays in place while a program scrolls part of the screen. Large icons in Files follow the same checks as small ones when you import an icon theme. Invisible characters that change the text direction show as small marks in Files, Editor and Git. Copying and saving keep the original text.
- **Busy terminals stay out of the way.** A terminal with a flood of output no longer holds up the other terminals. This needs a restarted service.
- **Drop files to open them.** Drag a file from your file manager onto a window to [open it in Editor](guide/workspace.md#browse-local-folders). The highlight shows where it goes, as for a tab: a split at the edge of a pane, a stack in its center, a new tab or a new window. A folder opens in Files. Terminals receive nothing.
- **Sharper saved pictures.** Saved pictures of terminals, files and diffs are as sharp as their window on HiDPI screens. Very tall ones use a smaller scale.
- **Edit settings files with any program.** All windows apply changes of `settings.json`, `keys.json`, `acp.json` and color themes at once. A file with an error keeps the values in use and [shows the place](guide/configuration.md#changes-from-other-programs).
- **Restart after an update.** **Settings → About** and the commands `gladterm restart window` and `gladterm restart service` start the installed version. A window comes back with its running sessions. The service first lists what it would end and waits for you, then the layout returns and saved agent conversations continue. See [what stays](guide/README.md#restart-after-an-update).
- **Unplug a monitor safely.** On GNOME with Wayland, a maximized window no longer returns to a monitor that is gone when you restore its size.
- **Empty windows close.** A window closes when its last tab and dock are closed or moved away and another window is open. The last window stays.

### Agents and sessions

- **Continue agent conversations after a restart.** Terminal sessions still end when the service stops or the computer restarts. When you reopen the main window and show the tab of Claude Code, Codex or a supported ACP agent, GladTerm now starts the agent's own resume command in the saved folder. Pi and other known agents that you start from the **+** menu can report their command. GladTerm saves the conversation ID, folder and reported command, but no prompts or replies. It never sends a message. See [what comes back](agents.md#continuing-after-a-restart). Turn it off in **Settings → Terminal → Startup**.
- **See the status of agents started in a plain shell.** Sessions and Inbox now show whether 22 agents work, wait for you or are ready, even without GladTerm's launchers. GladTerm reads this from the screen, so it can be wrong or stay **Unknown**. It never uses it to send or approve anything. `gladterm explain ID` shows the reason, and you can add [your own rules](agents.md#status-of-agents-without-events). [`gladterm wait`](cli.md#wait-for-a-status) waits for a status in a script.
- **See when an agent waits for you.** The new **Inbox** button in the title bar shows a yellow dot for [unread alerts](guide/workspace.md#read-notifications), also while Inbox and Sessions are closed. The dot on the logo is gone. Questions of Codex now raise an alert, too. Inbox lists only the last alert of each session. **New pane** offers Inbox and adds it to the left dock.
- **Start agents in their own interface.** A click on an agent in the **+** menu now starts its original terminal program for the [22 agents that GladTerm recognizes](agents.md#status-of-agents-without-events), such as Antigravity, OpenCode and Gemini CLI. Right-click the agent to open it in Chat over ACP instead. Agents without a recognized terminal program still open in Chat.
- **Find a session by its folder.** Rows in Sessions show the status on the right and the folder and process ID below. Hover over a logo for the name of the agent.
- **Sort and group by agent.** [Sessions](guide/workspace.md#filter-and-sort) can sort or group by **Category & Agent**, with terminals first.
- **Chat stays ready.** After **Esc** or a failed turn in Codex, Chat accepts your next message. Results of background tasks no longer appear as **You**. Chat also shows errors, plans, reviews and the start of a compaction.
- **Folders that do not answer.** A dead network folder no longer freezes other terminals. Restored windows no longer attach to unrelated sessions of a new service.

### Command line for people and agents

- **Control everything from a shell.** `gladterm GROUP COMMAND` works with windows, tabs, panes, docks, layouts, terminals, agents, files, search, screenshots, notifications, settings, themes and hosts. Start with `gladterm window list` or `gladterm --help`. Most commands need an open window. Commands for a terminal that you name by session number usually work without one. Every command has `--json` and clear exit codes. It leaves your keyboard focus alone unless you add `--focus`. See the [guide](cli.md) and [all commands](commands.md). The older `gladterm cli` commands still work.
- **Run, read and wait.** [`gladterm terminal`](cli.md#terminals) types into any session, reads its history and waits for text or the end of a command. The exit code of a command in your shell needs [marks](startup.md#marks-of-prompts-and-commands), which new Bash and Zsh tabs have. `gladterm terminal new --wait` always knows it.
- **Save and restore layouts by name** with [`gladterm layout`](cli.md#layouts), and follow changes as JSON lines with [`gladterm events`](cli.md#events).
- **Decide what agents may do.** An agent can arrange tabs and panes. GladTerm asks you before it reads other terminals, types, starts programs, changes files or settings, or ends sessions. The question appears in an open window. **Ctrl+Alt+G** lets you answer it with the keyboard. Without a window, the command fails. Change this in **Settings → Agent permissions**. The [rules](cli.md#permissions-of-agents) prevent mistakes but do not stop a hostile program that runs as your user. Use a sandbox for that.
- **Teach your agent** the commands with `gladterm skill --install claude` or `gladterm skill --install codex`.
- **Ask an agent to change GladTerm.** [`gladterm guide`](guide/configuration.md#let-an-agent-change-gladterm) prints the guides to settings, shortcuts, themes, Lua scripts and plugins of the installed version, without a window or network. `gladterm settings schema` helps editors check `settings.json`.

**Restart after an upgrade.** Open windows and a running service keep their old version. [Restart the window](guide/README.md#restart-after-an-update) to use the new commands. The status of agents in a plain shell, reported resume commands, the new pictures and notifications, most commands for terminals and agents, and the permission questions also need a [restarted service](guide/README.md#restart-after-an-update). Finish the work in your sessions first.

### Chat and saved conversations

- **Follow what the agent is doing.** In Claude Code and Codex Chat, a run of tool calls takes one line. It shows the current step, then a count such as *Ran 3 commands, read 2 files*. Click it to [list the calls](agents.md#follow-what-the-agent-is-doing). Chat marks failed calls and interrupted turns and shows Codex plans as a checklist. For Codex, the event file on disk now also holds one shortened line for each call, such as the command. That line can contain sensitive text. The file is normally removed with the session.
- **Find in conversation.** It replaces **Find replies** and also covers your own messages. Press **Ctrl+Shift+F** in Chat to open it in **AI conversations**. For Claude Code and Codex on this computer, it searches the whole session that the CLI saved. ACP agents and sessions over SSH have only the [messages that Chat still holds](agents.md#long-conversations-and-search).
- **Read a saved conversation as a whole.** A result in **AI conversations** opens its session at that message. Scroll up or down to load the rest. Select several messages with **Ctrl+click** or **Shift+click** to copy them together. The page shows the project, activity times, Git branch and model where the CLI recorded them. The separate sessions of Codex subagents no longer appear in the results. See [Search saved messages](agents.md#search-saved-claude-code-and-codex-messages).
- **Search saved conversations faster.** After the first search, **AI conversations** reads a [private local index](agents.md#the-local-index-of-conversations) and only the new parts of transcripts. The index holds the text of your prompts and replies and never leaves the computer.
- Messages that Claude Code records in your name, such as background task results and compaction summaries, are folded to one line. Earlier versions showed them as **You**.
- **Shift+click** selects from the last click to the pointer. A selection stays while a reply grows below it. Copying text from several messages starts each one with its speaker.

### Files and Editor

- **Open files with GladTerm.** The file manager now [offers GladTerm for text files](guide/workspace.md#open-files-with-gladterm) on Linux, macOS and Windows, and you can choose it for any other file or make it the default for a type yourself. Files open in Editor in the window that you used last. `gladterm edit FILE...` does the same in a shell. On macOS and Windows, nobody has tried this on a real computer yet.
- **See a whole commit.** A commit in the Git history now shows its ID, parents, author, committer, dates and message above the patch. The list shows the time to the minute.
- **See which project you are in.** The address row of Files and Git names the computer, the folder and the branch. Click the computer or press **Alt+P** to [change the project of both](guide/workspace.md#change-the-project-of-files-and-git).
- **See files as icons, a list or details.** The view button above the address switches between large icons with previews, the tree and [sortable columns](guide/workspace.md#icons-list-and-details). Filter names with **Ctrl+F**, duplicate with **Ctrl+D** and show properties with **Alt+Enter**.
- **Moving by drag asks first.** The question shows the names, the old folder and the new one. Afterwards, a note offers **Undo**. Drop on the address bar or an empty place to move to the root folder. Standard folders such as Documents have [extra protection](guide/workspace.md#browse-local-folders).
- **A click previews a file and the keyboard stays in Files.** So **Delete**, **F2** and **Ctrl+C** act on the file, and typed text does not reach the document. Double-click or press **Enter** to go to Editor.
- **Start with an empty document.** Without a file, Editor opens a document that you can type in. **Save** asks for a path and never replaces an existing file.
- **Zoom pictures by their own size.** Zoom steps now scale the picture itself, so a small one can shrink to its original size. **1:1** shows one picture pixel for each screen pixel.
- **Edit pictures.** Click the pencil below a PNG, JPEG, WebP or BMP picture, such as a new screenshot, to [crop, rotate, resize or annotate it](guide/workspace.md#edit-a-picture). Draw with a brush, rectangles, ellipses and text. Type on the picture itself and choose any installed font. The objects stay editable until you save. Animations, SVG and JPEG files with several pictures cannot be edited. Saving removes metadata such as the camera and location but keeps an RGB color profile, except in BMP. Each save of a JPEG loses a little detail.
- **Move by word.** **Ctrl+Left** and **Ctrl+Right** move by word in Editor and every text field, also in Chinese and Japanese text. **Ctrl+Backspace** and **Ctrl+Delete** [delete a word](guide/editing.md).
- Lists inside Markdown tables stay in their cell in Preview.

### Themes and icons

- **Use themes from other apps.** [Import colors](theme.md#save-and-exchange-colors) from VS Code, Zed, iTerm2, Ghostty, Kitty, Alacritty, WezTerm, Windows Terminal, Sublime Text, TextMate and JetBrains. Export to all of them except the last three. Files that GladTerm exports for Alacritty and WezTerm can be imported again.
- **Choose file icons.** [File icon theme](theme.md#file-icon-themes) in **Settings → Appearance** offers Material, Catppuccin, Symbols and Seti. Import and export VS Code icon extensions. The packages through dev.8 showed four generic icons. They now contain the full Material set.
- **Graphite Gray is the new default color scheme.** Its dark background is slightly darker than before. If Settings already saved your colors, they stay. If you never saved Settings, you get the new default. Choose the scheme in **Settings → Appearance**.

### First macOS preview

The release has a disk image for Intel and one for Apple silicon, for macOS 11 or later. Both contain the desktop, the background service and the command line. Read [GladTerm on macOS](macos.md) before you install it.

- **It is not signed by Apple.** The application is not notarized, so macOS blocks its first launch until you [allow it](macos.md#open-an-application-that-is-not-notarized).
- **It is barely tested.** Automated tests ran only on GitHub's Intel Macs with macOS 15, and one person tried it on macOS 11. The Apple silicon version has never been started on a Mac.
- **Command belongs to GladTerm and Control to the program in the terminal.** Command+N opens a window, Command+T a tab and Command+D splits. **Ctrl+Tab** still switches tabs. Some keys differ from Linux, so check the [keyboard table](macos.md#keyboard).
- **Some features are missing**, such as **Scroll select**, GladTerm Daily, pictures of a window or tab, and the SFTP folders of GNOME. See all [limitations](macos.md#limitations).

### First Windows preview

The release has an installer and a portable ZIP for Windows 11, each for x64 and ARM64. Both contain the desktop, the background service and the command line. Read [GladTerm on Windows](windows.md) before you install it.

- **It is not signed.** Microsoft Defender SmartScreen warns about an unknown publisher until you [choose to run it](windows.md#open-an-unsigned-installer). Smart App Control can block it completely.
- **It is new and hardly tried on real computers.** Automated tests ran only on GitHub's Windows Server, without a graphics card.
- **An update keeps your sessions.** The installer [asks whether to keep or end them](windows.md#update).
- **It does not run as administrator.** Use [`sudo` in a tab](windows.md#administrator-rights) instead.
- **Some features are missing**, such as **Scroll select**, screenshots of an area, the color picker and GladTerm Daily. See what differs on the [desktop](windows.md#desktop) and the other [limitations](windows.md#limitations).

### Speed and memory

We [compared a test build with dev.8](../bench/desktop.md#dev8-and-an-alpha1-test-build-december-23-2026) and found no clear change in startup time or typing delay. With 50 tabs, the window used about 11 MiB more memory and the service about 2 MiB more, mostly because the program files are larger. That build did not have the new pictures, prompt marks and screen reader support yet. Their effect on speed has not been compared with dev.8.

## Changes in dev.8

- **Copying from Claude Code and other programs works reliably.** Earlier versions ignored OSC 52, the terminal's own way to copy. Claude Code could show **copied** although its `wl-copy` helper had failed. The program in the focused pane now copies through GladTerm, also over SSH. Programs can never read your clipboard. See [Select, copy and paste](guide/terminal.md#select-copy-and-paste) to turn this off. After an upgrade, this needs a [restarted service](linux-release.md#switch-the-daemon).

## Changes in dev.7

### Terminal and windows

- **Save a screenshot.** Press **Ctrl+Shift+S** to select any part of your screens in the system dialog. Point at the wrench beside the tabs and open **Screenshot** to save **All scrollback** of any open terminal. A notice shows where the PNG went. **Scroll select**, an experiment, joins a long page while you scroll it. **Pick a color** is in the same menu. Choose the folder in **Settings → Tools → Screenshot folder**. After an upgrade, scrollback screenshots need a [restarted service](linux-release.md#switch-the-daemon).
- **Search in one place.** The magnifying glass covers terminals, project files, saved AI conversations, commands and help. [Optional indexes](guide/index.md) speed up repeated searches in large folders.
- **Work across windows.** Drag tabs and panes into another open window without restarting their shells. Turn on **Restore additional windows** to bring back several windows at the next launch.
- **Quick Select is gone.** The **Alt+Q** mode of terminal search and the `terminal.quick_select` action were removed. Search the output and copy the line, or select the text on the grid. A leftover key binding appears as an unknown action in Keyboard shortcuts.
- **Open a tool more than once.** Each Files, Editor or Git pane can show a different folder, file or repository.

### Chat

- Claude Code Chat shows Claude’s short progress summaries and lists the messages it has not read yet as **Queued**.
- You can send a follow-up while Claude Code is working. Chat checks the original prompt again right before sending and never repeats a write with an unknown result.
- Chat cleans pasted text before sending, removing color codes, invisible characters and trailing newlines. Drafts can contain up to 64 KiB.

### Files, Editor and Git

- [Read Markdown](guide/workspace.md#read-markdown) as a formatted document with tables, highlighted code, formulas and Mermaid diagrams. Switch between **Code** and **Preview** beside the path. Preview never uses the network.
- [Copy a file tree](guide/workspace.md#copy-a-file-tree) as text from the new Files menu or a folder's context menu.
- Use the new Editor menu to open a file in its default app, select it in Files or show its folder.
- Edit UTF-8 files over 64 MiB [one page at a time](guide/large-files.md), use [multiple selections](guide/editing.md#multiple-selections-in-the-file-editor) and [fold code and Markdown](guide/editing.md#fold-code-in-the-file-editor).
- Review and [replace text across a project](guide/replace.md).
- [Stage files or single hunks](guide/git.md), commit, manage local branches and see who last changed a line.

## Changes in dev.6

### Move a running shell to a second window

Start a build in one pane and keep editing in another. Drag the build pane’s header or the six-dot grip beside its PTY number to **New window** in the title bar. The same shell keeps running in a separate window. Drag the top-level tab instead to take the whole split layout with you. Moving an Editor pane carries its unsaved text.

To start fresh, hover over **+** for a program or **New pane** for a tool. Choose **New window** at the end of the bottom row, then click what you want to open. You can position the new window independently, give it its own tabs and docks, and keep it open after closing the original window.

By default, only the main window saves its layout for the next launch. To reopen the others too, turn on **Settings → Terminal → Startup → Restore additional windows** and close the main window first. Save your edits before closing a window. To reconnect to a shell left running in another window, choose **Keep running** when closing it, then use **Ctrl+Shift+O** in the remaining window.

For automation, run `gladterm window list` and use the listed number with `--window N`. The first window in a process uses its process ID. Additional windows have their own IDs. The list includes workspaces with only tools or no tabs.

### Split a pinned dock

Click **New pane** to add **Files**, **Sessions**, **Git** and **Inbox** on the left. Files is selected. It follows the working directory of the selected local session, even when you change tabs. With no terminal selected, Files opens at `/`.

Open a text file and drag the **Editor** header to the right edge of **Files**. The two tools stay side by side when you switch terminal tabs. Drop on the bottom edge to stack panes vertically, or in the center to share the same space as tabs. The main window restores dock splits on its next launch when layout restoration is enabled.

### Search tabs, output and commands

Click the magnifying glass or press **Ctrl+Alt+P** to open **Terminal**. The search starts with the current terminal. Press **Alt+A** to include all sessions and find tabs, panes and retained output with one query. Hover over the magnifying glass to pick **Terminal**, **File**, **AI conversations**, **Commands** or **Help**. Press **Ctrl+Shift+P** for Commands. In the search window, **Ctrl+Tab** cycles through the sections.

In narrow windows the tabs shrink to icons. Hover for the title, or press **Ctrl+Alt+P** and then **Alt+A** to find a tab. Terminal and Chat controls appear when there is another view to switch to.

### Type Chinese after opening an X11 window

An early focus event could interrupt the X11 input method connection and leave the terminal typing literal pinyin. GladTerm now waits for the relevant input method replies before sending focus and caret requests. This change does not delay opening the window. See the [Linux input checks](https://gladterm.com/docs/ime/) for the Fcitx5 and Rime cases.

## Changes in dev.5

Linux downloads now cover x64 and ARM64. Both architectures offer DEB, RPM, pacman, AppImage and tar.gz. Run `uname -m` and use the [package guide](linux-release.md#choose-a-package) to pick one. Existing x64 installations can stay on their current format. The AppImage keeps a local copy of its tools so a background session can continue when the last window closes.

## Changes in dev.4

### Launch a system installation

The dev.3 deb and rpm packages installed their program directory with access restricted to root. The dev.4 packaging scripts use `/usr/libexec/gladterm` with permissions that let regular users launch `/usr/bin/gladterm`. To [roll back](linux-release.md#remove-or-roll-back) to dev.3, use its tar.gz archive.

### Resume a workspace

The first launch opens one terminal. Click **New pane** to add Files, Sessions, Git and Inbox on the left. Hover over **+**, choose **Split right** and click **Terminal**. Close the whole window with the tabs still open and choose **Keep running**. Click the desktop icon or run `gladterm` to return to the split and the original shells.

- **Settings → Terminal → Startup** controls layout restoration, window geometry and the optional sidebar separately. On Wayland the compositor chooses the window position.
- **New terminal window** and `gladterm open` start a fresh window without replacing the saved layout.
- Drag a dialog by its top edge to see the live panes behind it. If you close all tabs and docks, **New terminal** and **Show sidebar** let you start again.

### Choose what keeps running

**Settings → Terminal → Closing** has separate choices for a tab or pane and for a whole window. Both default to **Ask every time**. **Remember my choice** changes only the corresponding setting.

- Press **Enter** to keep the sessions running or **Esc** to cancel. Press **Ctrl+Shift+O** to open Sessions, select a detached shell and press **Enter** to reconnect.
- **End sessions** stops all affected programs and deletes their terminal history immediately. Only running sessions are affected. To delete the history of an exited session, remove it in Sessions. Check the total on the red button. The warning lists only sessions that may still be busy. Read-only views and sessions controlled elsewhere are excluded.
- If you choose automatic termination, GladTerm still asks by default before ending sessions that may be busy. That prompt starts on **Cancel**.

### Edit larger files

Text mode can edit UTF-8 files beyond the old 256 KiB limit. It lays out the visible rows as you scroll. Files up to 64 MiB load in full. Larger UTF-8 files open in [editable pages](guide/large-files.md) of about 2 MiB, and Find, Replace all and undo apply to the current page. Hex editing remains limited to 256 KiB and overwrites bytes without changing the file length.

- Right-click an entry in **Files** or text in **Editor** for grouped commands and shortcuts. Press **F2** in Files to rename an entry.
- In Text mode, press **Ctrl+G** to jump to a line or **Ctrl+End** to reach the end. Use **Ctrl+/** to toggle comments on the current line or selection in supported languages. When a programming ligature wraps across rows, each row shows its own characters.
- If a file has unsaved edits, closing it or switching files prompts you to **Save**, **Don’t save** or **Cancel**. Save can refuse to replace a file with metadata it cannot preserve, including custom access control lists.
- Moves, renames and copies require a destination filesystem that supports atomic rename without overwriting existing entries. If it lacks this support, GladTerm leaves the original in place. Use your file manager instead.

### Customize the desktop

Click the logo or press **Ctrl+,** to open **Settings**. In **Fonts & layout**, change **Tool panes** to adjust pane titles, lists and address bars independently. Seven of the eight font roles default to 14 px. **Status bar** defaults to 12 px. In **Terminal**, choose a solid block, hollow block or vertical bar cursor and set blinking separately. Open **About** to check the desktop version.

### Switch between Terminal and Chat

In a new default local Bash or Zsh pane, type `claude` or `codex` without arguments. The original interface appears first. Press **F6** to switch views on the same conversation. Handle sign-in and approvals in Terminal. Exit the agent to resume the shell.

Claude Code now tracks parallel approval requests by agent and batch. After a confirmed stop, a late tool result no longer pauses Chat input if the original prompt is ready.

For `opencode` and other recognized ACP programs, click **Chat** to start a separate conversation in a new tab. Your original interface stays in its own tab.

## Known limits

- LAN pairing, disconnecting and revoking a device were tested only between isolated network namespaces on one Linux computer. They have not been tested between two real devices, and neither has a Cloudflare Tunnel.
- **Scroll select** screenshots are experimental. Check the joined picture before you rely on it.
- The status of agents without events was tested with recorded Claude Code and Codex prompts and written screens for the others. No agent was tested live.
- The [command line](cli.md) is new and its options can still change before a stable release. Names in `--json` can also change.
- The macOS application has only an ad hoc signature. Apple has not notarized it. Automated tests ran only on GitHub's Intel Macs with macOS 15 and used stand-ins for the agent programs. One person tried it on macOS 11. macOS 12 to 14 are untested. The Apple silicon version was built but has never been run. The window test covers typing, pasting, tabs, splits, a second window, switching to Chat, Files, Search, Settings, Editor, picture editing and quitting. It does not cover a conversation with a real agent, input methods, SSH hosts, pairing or screenshots. **Scroll select** and GladTerm Daily are not available on macOS. The [macOS guide](macos.md#limitations) lists more limits.
- The Windows application is unsigned. Automated tests ran only on GitHub's Windows Server for x64 and Windows 11 for ARM64 and used stand-ins for the agent programs. They do not cover Windows 10, screen readers, SSH hosts or a conversation with a real agent. Do not use remote hosts on a computer that others use at the same time. The [Windows guide](windows.md#limitations) lists more limits.
- Versions through dev.8 have no update check, so they cannot tell you about alpha.1 or later releases. Check the [releases page](https://github.com/gladoffice/gladterm/releases) and update them by hand.
- Existing aliases or functions take precedence. Codex supports [interactive options](agents.md#bash-and-zsh-shortcuts). Other arguments, pipes and redirections bypass automatic shell integration. Without startup events, Chat can show recent messages from a matching Claude transcript or only the visible terminal screen. Missing reply fragments can leave gaps. Check the original program before resending.
- In the dev.4 through dev.6 desktop builds, **End sessions** in the close dialog requires a daemon from dev.4 or later. If an older daemon is still running, choose **Keep running** and end individual sessions in **Sessions**. Newer desktop builds can also end sessions on an older daemon.
- A session survives only while its daemon runs. Rebooting ends sessions. Supported agents can continue their conversations in a new session. Other programs and unsaved drafts cannot be recovered.
- Built-in agent launchers show each agent’s own mark. Install shells and agent CLIs separately. Additional scripts may require system fonts. The preview excludes a mobile client and a hosted connection service. See [remote setup](remote.md) for SSH and temporary sharing.

For feedback, include your operating system, the desktop and display server on Linux, the output of `gladterm --version`, steps and expected result. Remove private terminal contents, hostnames and file paths from examples. [Report possible vulnerabilities privately](https://github.com/gladoffice/gladterm/security/advisories/new). See the included SECURITY.md for guidance.
