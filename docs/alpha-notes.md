# GladTerm v1.0.0-alpha.1 alpha

GladTerm is a terminal for people who keep many shells and coding agents open. Programs keep running when you close the window, and files, an editor, Git and Chat for agents such as Claude Code and Codex sit beside them. This is the first public alpha. It is made for Linux first. Keep another terminal installed.

- **Linux, x64 and ARM64:** run `curl -fsSL https://gladterm.com/install.sh | sh` or [choose a package](linux-release.md#choose-a-package). It needs glibc 2.39 or later, as in Ubuntu 24.04.
- **macOS 11 or later:** an early preview, hardly tested. [Open the disk image](macos.md#install) for your processor. It is not notarized, so macOS blocks the first launch until you [allow it](macos.md#open-an-application-that-is-not-notarized).
- **Windows 11, x64 and ARM64:** an early preview, hardly tested. [Run the installer or extract the ZIP](windows.md#choose-a-package). It is not signed, so SmartScreen [warns](windows.md#open-an-unsigned-installer), and Smart App Control can block it.
- **Coming from dev.8 or earlier?** Read [Before you upgrade](#before-you-upgrade) first.

New in this version:

- Claude Code, Codex and other agents can [continue their conversations](agents.md#continuing-after-a-restart) after a restart.
- [Commands](cli.md) control windows, terminals, files and agents. GladTerm asks you before an agent uses most of them.
- [Pictures](guide/terminal.md#show-pictures) appear in the terminal, also inside tmux.
- Files has [icons and details](guide/workspace.md#icons-list-and-details) and [extracts and compresses archives](guide/workspace.md#extract-and-compress-archives). Editor can [crop and annotate pictures](guide/workspace.md#edit-a-picture) and plays [sounds](guide/workspace.md#play-a-sound-file) and [videos](guide/workspace.md#play-a-video).
- [Themes](theme.md#save-and-exchange-colors) come in from VS Code, iTerm2, Kitty and eight other apps.

[Verify your download](linux-release.md#verify-the-download) before you install it. Earlier previews are in the [preview history](preview-history.md).

## Before you upgrade

Installing new files does not change open windows or the running service. They keep the old version until you restart them.

1. Save your work. Close GladTerm's windows and choose **Keep running**.
2. Make a private copy of `~/.config/gladterm` and `~/.local/state/gladterm`. You need it to go back.
3. [Install the new version](guide/README.md#update-or-uninstall) and open GladTerm. Your layout and running sessions return. Windows of dev.8 and earlier have no **Restart window**, and `gladterm restart window` cannot restart them.
4. When the programs in your terminals are finished, choose **Settings → About & updates → Restart service**. **This ends every terminal and deletes its history.** GladTerm shows the list and waits for your answer. Then the layout returns with new shells, and saved agent conversations continue when you open their tabs.

Until step 4, these features do not work or are incomplete: new pictures and notifications, the status of agents in a plain shell, most commands for terminals and agents, and the questions about what agents may do.

### What behaves differently

- **Colors.** The default color scheme is Graphite Gray instead of Classic Black. You see it if you never saved Settings. To return, choose **Classic Black** in **Settings → Appearance**.
- **Terminal engine.** New sessions use [libghostty](vt.md) instead of Alacritty to interpret the output of programs. In our tests it needed about half the memory. If a program looks wrong, choose **Alacritty** in **Settings → Terminal → Terminal engine** and open a new session. Running sessions keep their engine.
- **Settings.** The pages have a new order, so most of their numbers changed. **Ctrl+2** opens Fonts & layout, **Ctrl+3** Terminal and **Ctrl+5** Language. Tools and Notifications share [one page](guide/configuration.md#appearance-and-scrolling), and Terminal has a section for each topic. Your settings files stay the same.
- **Keys.** **Ctrl+Shift+N** opens a window, **Ctrl+Alt+Shift+T** reopens a tab, **Ctrl+Alt+Shift+N** and **Ctrl+Alt+Shift+P** open the **+** and **New pane** menus, **Ctrl+Alt+G** goes to the question of an agent, and **Ctrl+Alt+J** goes to the buttons. Programs in a terminal no longer receive these keys. Change them in [Keyboard shortcuts](guide/configuration.md#keyboard-shortcuts).
- **Agents in the + menu.** A click on Antigravity, OpenCode and other recognized agents starts their terminal program instead of a conversation over ACP. OpenCode, and Antigravity on Linux, show that same conversation in Chat. Right-click for ACP.
- **Removed launchers.** The **JSON**, **SDK** and **RPC** buttons and the commands `gladterm run claude --headless`, `gladterm run claude --sdk` and `gladterm run codex --headless` are gone. Start Claude Code or Codex and press **F6** for Chat.
- **Search.** It opens in a window of its own. A terminal search ignores case and covers only the current terminal. The four scopes on **Alt+1** to **Alt+4** are gone. Each section [remembers its last inputs and filters](guide/terminal.md#what-search-remembers). Press **Alt+A** for all sessions and **Alt+C** to match case.
- **Agents continue by themselves.** After a restart, opening the tab of a saved agent starts the agent again. It sends no message. Turn this off in **Settings → Terminal → Startup**.
- **Saved conversations are indexed.** Searching **AI conversations** keeps an unencrypted copy of prompts and replies in your state folder. It never leaves the computer. You can [delete it](agents.md#the-local-index-of-conversations).
- **A daily request to GitHub** looks for a new release. Turn it off in **Settings → About & updates**.
- **Files.** A click shows a file but leaves the keyboard in Files. Moving by drag asks first.
- **Editor.** A new Editor opens in the left dock, between Files and the terminal, instead of the right dock. Saved layouts keep their places. A new left dock is narrower, 220 pixels for all tools except Git alone. Double-click its divider for the new width.
- **Windows.** A window closes with its last tab and dock if another one is open.
- **Exit codes** of the command line tell errors apart. Until dev.8, every error was 1 in the commands that dev.8 already had. The [table](cli.md) lists all codes.
  - **4:** the result is unknown, because the reply to `open`, `run`, `codex`, `claude`, `close`, `stop` or `cli` was lost. Check before you repeat the command.
  - **3:** the target does not exist, such as a session or a folder.
  - **6:** wrong arguments. One line names the wrong word instead of the whole help.
  - **1:** any other failure. `cli`, `lua` and `actions` keep 1 for every error except a lost reply to `cli`.
  - A service from before the update answers 1 for a missing folder until you restart it.

### Go back to dev.8

**dev.8 does not open a window if alpha.1 has saved a setting.** A change in Settings, another view in Files or **Remember my choice** is enough. Stop the service and [install the old version](linux-release.md#remove-or-roll-back). Then restore your copy of `~/.config/gladterm`. Without a copy, move the file away, and dev.8 starts with its defaults:

```sh
mv ~/.config/gladterm/settings.json "$(mktemp -d ~/.config/gladterm/settings-newer.XXXXXX)/"
```

dev.8 also ignores shortcuts with several keys. The conversations that Claude Code and Codex save themselves are not affected.

## What changed in alpha.1

### Terminal and windows

- **See pictures in the terminal.** GladTerm now shows [SIXEL, animations of the Kitty protocol and Unicode placeholders](guide/terminal.md#show-pictures), which let pictures work inside tmux. The number and size of the pictures in each terminal are limited.
- **Borders and blocks without gaps.** GladTerm now [draws](guide/terminal.md) round, double and mixed frames, shades, diagonals, quadrants, Braille and prompt segments itself. They fill their cells at every font size and scale, also in saved pictures and in the status line of Chat.
- **Color, copy and reopen tabs.** Right-click a tab to [give it a color](guide/workspace.md#arrange-tabs-and-panes) or [duplicate it](guide/workspace.md#duplicate-a-tab). **Ctrl+Alt+Shift+T** [reopens the last closed tab](guide/workspace.md#reopen-a-closed-tab). Commands do not run again.
- **Several keys for one action.** [Keyboard shortcuts](guide/configuration.md#keyboard-shortcuts) shows all keys of an action and adds or removes them one by one. The **+** and **New pane** menus, paste review and dialogs work without a mouse.
- **Press buttons with the keyboard.** **Ctrl+Alt+J** goes to the [buttons at the top of the window](guide/workspace.md#press-buttons-with-the-keyboard) and again to those of the pane. Tab and the arrow keys move, **Enter** presses and **Esc** returns.
- **Marks for prompts.** New Bash and Zsh tabs, and [PowerShell on Windows](windows.md#shells), [mark their prompts and commands](startup.md#marks-of-prompts-and-commands). **Ctrl+Shift+Up** jumps to the previous prompt, and `gladterm terminal run` knows the exit code. Your shell files stay unchanged. Turn it off for Bash and Zsh in **Settings → Terminal**.
- **Use a screen reader.** Terminals, Chat, input fields and menus now [describe themselves](guide/terminal.md#use-a-screen-reader) to screen readers. Automated tests check this only on Linux, through the interface that Orca uses. Nobody has tried Orca on a real desktop yet.
- **Notifications of programs.** Programs can send [OSC 99 notifications](guide/workspace.md#notifications-from-programs) and use the [pixel mouse](vt.md#mode-1016-and-osc-99).
- **Icons on tool tabs.** The tabs of Files, Editor, Git and Sessions show an icon, so more of them fit in a narrow dock. Hover over one for its name. Plugin views keep their names.
- **Search in its own window.** Terminal, File, AI conversations, Commands and Help open in one window that you can move aside. While you search terminal output, the terminals highlight every match. Pick the [sessions to search](guide/terminal.md#choose-sessions) in one list. The window stays open when you jump to a match.
- **Paste while a program redraws.** Earlier versions often refused a paste while Claude Code was working. A paste now arrives in order with the keys you type.
- **Paste a picture with Ctrl+V.** With **Ctrl+V to paste** turned on, a clipboard that holds only a picture sends Ctrl+V to the program, so Claude Code can attach it.
- **See when a new release is out.** GladTerm asks GitHub for the latest release once a day and shows an icon in the title bar when there is a newer one. Click it for the release notes and the update steps. GladTerm never downloads or installs an update. The request does not contain your version or an identifier, but GitHub sees your IP address, as with any request. Turn the [check](guide/README.md#update-notices) off in **Settings → About & updates**.
- Windows that draw their own frame have a thin border. **Ctrl+,** also opens Settings while Files, Git or Editor in a dock has the focus.
- **Open a window with Ctrl+Shift+N** (Command+N on macOS). It starts a shell in the folder of the last active terminal. In Files, Ctrl+Shift+N creates a folder instead.
- **Stricter with untrusted content.** GladTerm limits the work and memory that terminal output, pictures and imported files can cause. Invisible characters that change the text direction show as small marks in Files, Editor and Git. Copying and saving keep the original text.
- **Scrolled-back output stays in place** while a program scrolls part of the screen.
- **Busy terminals stay out of the way.** A terminal with a flood of output no longer holds up the other terminals. This needs a restarted service.
- **Drop files to open them.** Drag a file from your file manager onto a window to [open it in Editor](guide/workspace.md#browse-local-folders). The highlight shows where it goes, as for a tab: a split at the edge of a pane, a stack in its center, a new tab or a new window. A folder opens in Files. Terminals receive nothing.
- **Drag files to other programs.** Drag an entry or a selection out of the window, for example [to the upload field of a browser](guide/workspace.md#browse-local-folders), a chat or a file manager. The other program gets a copy and the original stays in place.
- **Sharper saved pictures.** Saved pictures of terminals, files and diffs are as sharp as their window on HiDPI screens. Very tall ones use a smaller scale.
- **Edit settings files with any program.** All windows apply changes of `settings.json`, `keys.json`, `tui.json`, `acp.json` and color themes at once. A file with an error keeps the values in use and [shows the place](guide/configuration.md#changes-from-other-programs).
- **Restart after an update.** From this version on, **Settings → About & updates** and the commands `gladterm restart window` and `gladterm restart service` start the installed version. A window comes back with its running sessions. The service first lists what it would end and waits for you. See [what stays](guide/README.md#restart-after-an-update).
- **Window shortcuts work in every tool.** New tabs, the command palette, Help and others no longer stop while Files, Editor or Git has the keyboard. **Ctrl+Shift+W** closes the tool that you are in.
- **Broken settings no longer keep GladTerm closed.** From this version on, a window opens with its defaults and says what is wrong. The file stays as it is until you save. Settings of a newer version are kept.
- **Unplug a monitor safely.** On GNOME with Wayland, a maximized window no longer returns to a monitor that is gone when you restore its size.
- **Empty windows close.** A window closes when its last tab and dock are closed or moved away and another window is open. The last window stays.
- **Smaller fixes.** Open Chats take over a new interface language, buttons no longer stay highlighted when the pointer leaves the window, and **Esc** cancels a slow reload of the session list.

### Agents and sessions

- **Continue agent conversations after a restart.** Terminal sessions still end when the service stops or the computer restarts. When you reopen the main window and show the tab of Claude Code, Codex, OpenCode with Chat or a supported ACP agent, GladTerm now starts the agent's own resume command in the saved folder. Pi and other known agents that you start from the **+** menu can report their command. GladTerm saves the conversation ID, folder and reported command, but no prompts or replies. It never sends a message. See [what comes back](agents.md#continuing-after-a-restart).
- **See the status of agents started in a plain shell.** Sessions and the notifications now show whether 22 agents work, wait for you or are ready, even without GladTerm's launchers. GladTerm reads this from the screen, so it can be wrong or stay **Unknown**. It never uses it to send or approve anything. `gladterm explain ID` shows the reason, and you can add [your own rules](agents.md#status-of-agents-without-events). [`gladterm wait`](cli.md#wait-for-a-status) waits for a status in a script.
- **See when an agent waits for you.** The new **Notifications** button in the title bar shows the number of [unread notifications](guide/workspace.md#read-notifications), also while Sessions is closed. The dot on the logo is gone. Questions of Codex now add a notification, too. The list keeps only the last one of each session. What was called Inbox is now a list under this button. Hover over it to look, or click it or press **Ctrl+Shift+M** to use the keyboard. A notification leaves the list once you click it or go to its session, and **Clear all** empties it.
- **Hear or see it while you do something else.** What happens in a session now also appears [on your desktop](guide/workspace.md#desktop-notifications-and-sound) while another program is in front, and a short sound tells you when you are not looking at that terminal. **Settings → Tools & Notifications** turns pop-ups or the sound off, changes the sound and, on Linux, keeps the number off the app icon.
- **Start agents in their own interface.** A click on an agent in the **+** menu now starts its original terminal program for the [22 agents that GladTerm recognizes](agents.md#status-of-agents-without-events), such as Antigravity, OpenCode and Gemini CLI. Right-click the agent and choose its **ACP** entry for a separate conversation in Chat. Agents without a recognized terminal program still open in Chat.
- **Choose the agents of the + menu.** **Settings → Agents** replaces the ACP page. It lists the installed agents, hides those you never use and sets the [arguments of terminal programs](agents.md#choose-and-change-agents), such as `--model opus` for Claude Code. You can also add another entry for the same program. Your `acp.json` keeps working.
- **Find a session by its folder.** Rows in Sessions show the full path of the current folder beside the number, with the status and process ID below. A notification shows the logo, number, time, status and path in the same way. [Group them by project](guide/workspace.md#how-groups-work) with **G**, and search for the project. Questions, menus and notifications now name a session with its name, number and folder. Hover over a tab for its folder, and over a logo for the name of the agent. Until you restart the service, the folder is the one where the session started.
- **Tabs name their agent.** A tab shows the name and logo of an agent that you started in a shell. The active tab keeps enough room for its title.
- **Sort and group by agent.** [Sessions](guide/workspace.md#filter-and-sort) can sort or group by **Category & Agent**, with terminals first.
- **Chat stays ready.** After **Esc** or a failed turn in Codex, Chat accepts your next message. Chat also shows errors, plans, reviews and the start of a compaction.
- **Chat follows Claude Code.** After `/resume` or `/clear`, Chat shows the new conversation and keeps your draft. A message that you sent just before never goes to the new one.
- **Fewer interruptions in Chat.** Unusual text from Claude Code or an ACP agent no longer ends Chat, and it accepts messages after a very short first turn in Codex.
- **See what you approve.** The request of an ACP agent shows the whole command with its line breaks. Invisible characters show as codes, and a request that is too long to show can only be rejected. After you answer in the original prompt, late keys cannot change or send your draft.
- **Keep your place in Chat.** The position and the selection stay when you change tabs, and **Send** goes to the end. Scroll up in a long conversation and earlier messages load in place, up to 2,000 lines. A button searches for the rest. **Page Up** and **Page Down** scroll the messages too.
- **Folders that do not answer.** A dead network folder no longer freezes other terminals. Restored windows no longer attach to unrelated sessions of a new service.

### Command line for people and agents

- **Control everything from a shell.** `gladterm GROUP COMMAND` works with windows, tabs, panes, docks, layouts, terminals, agents, files, search, screenshots, notifications, settings, themes and hosts. Start with `gladterm window list` or `gladterm --help`. Most commands need an open window. Commands for a terminal that you name by session number usually work without one. Every command has `--json` and clear exit codes. It leaves your keyboard focus alone unless you add `--focus`. See the [guide](cli.md) and [all commands](commands.md). The older `gladterm cli` commands still work.
- **Run, read and wait.** [`gladterm terminal`](cli.md#terminals) types into any session, reads its history and waits for text or the end of a command. The exit code of a command in your shell needs [marks](startup.md#marks-of-prompts-and-commands). `gladterm terminal new --wait` always knows it.
- **Save and restore layouts by name** with [`gladterm layout`](cli.md#layouts), and follow changes as JSON lines with [`gladterm events`](cli.md#events).
- **Decide what agents may do.** An agent can arrange tabs and panes. GladTerm asks you before it reads other terminals, types, starts programs, changes files or settings, or ends sessions. The question appears in an open window. **Ctrl+Alt+G** lets you answer it with the keyboard. Without a window, the command fails. Change this in **Settings → CLI permissions**. The [rules](cli.md#permissions-of-agents) prevent mistakes but do not stop a hostile program that runs as your user. Use a sandbox for that.
- **Teach your agent** the commands with `gladterm skill --install claude` or `gladterm skill --install codex`.
- **Ask an agent to change GladTerm.** [`gladterm guide`](guide/configuration.md#let-an-agent-change-gladterm) prints the guides to settings, shortcuts, themes, Lua scripts and plugins of the installed version, without a window or network. `gladterm settings schema` helps editors check `settings.json`.

### Chat and saved conversations

- **Follow what the agent is doing.** In Chat of Claude Code, Codex, OpenCode and Antigravity, a run of tool calls takes one line. It shows the current step, then a count such as *Ran 3 commands, read 2 files*. Click it to [list the calls](agents.md#follow-what-the-agent-is-doing). Chat marks failed calls and interrupted turns and shows Codex plans as a checklist. For Codex, the event file on disk now also holds one shortened line for each call, such as the command. That line can contain sensitive text. The file is normally removed with the session.
- **Use OpenCode and Antigravity in Chat.** Chat and Terminal now show the same conversation of [OpenCode 2](agents.md#opencode-in-chat) and, on Linux, of [Antigravity](agents.md#antigravity-in-its-terminal). Other recognized programs show no Chat button in their terminal, so a click never leads to a different conversation.
- **Answer questions and permission requests in Chat.** [Forms](agents.md#answer-questions-and-permission-requests-in-chat) show the questions, plans and permission requests of Claude Code and Codex, and some of Antigravity. Requests of OpenCode appear in Chat, too. The forms show the whole request, choose nothing in advance and mark choices that allow more than this one time. If the screen and the records of the program differ, the original prompt appears instead.
- **Stop a turn or change the mode in Chat.** With Claude Code, Codex and Antigravity, click **Stop** or press **Esc** twice, and press **Shift+Tab** for the [next mode](agents.md#stop-a-turn-or-change-the-mode-in-chat).
- **Use the buttons of messages without a mouse.** Press **Ctrl+Alt+J** twice, move to the messages with **Tab** and press **Enter**. The [arrow keys and Tab](agents.md#read-and-write-in-chat) then reach every message, button and link.
- **See what an ACP agent runs.** The card of a tool call in Chat now shows its command or path. The private event file on disk holds this shortened line, which can contain sensitive text.
- **Copy any text of a saved conversation.** Drag over the messages or the session information of a page in **AI conversations** and press **Ctrl+C**.
- **Find in conversation.** It replaces **Find replies** and also covers your own messages. Press **Ctrl+Shift+F** in Chat to open it in **AI conversations**. For Claude Code, Codex, OpenCode and Antigravity on this computer, it searches the whole session that the CLI saved. Other ACP agents and sessions over SSH have only the [messages that Chat still holds](agents.md#long-conversations-and-search).
- **Read a saved conversation as a whole.** A result in **AI conversations** opens its session at that message. Scroll up or down to load the rest. Select several messages with **Ctrl+click** or **Shift+click** to copy them together. The page shows the project, activity times, Git branch and model where the CLI recorded them. The separate sessions of Codex subagents no longer appear in the results. See [Search saved messages](agents.md#search-saved-conversations).
- **Filter saved conversations.** **AI conversations** lists the newest messages of Claude Code, Codex, OpenCode and Antigravity first and [filters them](agents.md#search-saved-conversations) by agent, sender, time and session ID.
- **Search saved conversations faster.** After the first search, **AI conversations** reads a [private local index](agents.md#the-local-index-of-conversations) and only the new parts of transcripts. The index holds the text of your prompts and replies and never leaves the computer.
- Messages that Claude Code records in your name, such as background task results and compaction summaries, are folded to one line. Earlier versions showed them as **You**.
- Links in Chat end where Chinese, Japanese or Korean text begins, so `改TODO.md吧` links only `TODO.md`. Put a path or URL with such characters in backticks, or only its first part becomes a link. A click on an archive such as `backup.zip` selects it in Files.
- **Shift+click** selects from the last click to the pointer. A selection stays while a reply grows below it. Copying text from several messages starts each one with its speaker.

### Files and Editor

- **Open files with GladTerm.** The file manager [offers GladTerm](guide/workspace.md#open-files-with-gladterm) for text files on Linux and macOS and, after the Windows installer, for every file. It never makes itself the default. Files open in Editor in the window that you used last. `gladterm edit FILE...` does the same in a shell. On macOS and Windows, nobody has tried this on a real computer yet.
- **See a whole commit.** A commit in the Git history now shows its ID, parents, author, committer, dates and message above the patch. The list shows the time to the minute.
- **Use the lists of Git without a mouse.** The arrow keys, **Enter** and **Space** [open commits and stage files or hunks](guide/git.md#use-git-with-the-keyboard).
- **Keep a commit message.** Closing Git, its tab or the window, and resetting the layout, no longer drop a message that you have not committed.
- **One folder menu for Files, Git and Search.** Click the path or the icon before it, or press **Ctrl+L**, to follow a terminal or go to a recent folder. In Files and Git it [changes the project of both](guide/workspace.md#change-the-project-of-files-and-git).
- **See files as icons, a list or details.** The view button above the address switches between large icons with previews, the tree and [sortable columns](guide/workspace.md#icons-list-and-details). Filter names with **Ctrl+F**, duplicate with **Ctrl+D** and show properties with **Alt+Enter**.
- **Hide files that Git ignores.** **Show ignored files** in the view menu, or **Alt+I**, hides folders such as `target/` and `node_modules/`. Files that Git tracks [stay visible](guide/workspace.md#icons-list-and-details).
- **Use every folder command on the root folder.** **Folder actions**, the three lines after the address in Files, [changes the terminal directory, copies the path, creates, renames and more](guide/workspace.md#browse-local-folders). A right-click on blank space opens the same menu.
- **Moving by drag asks first.** The question shows the names, the old folder and the new one. Afterwards, a note offers **Undo**. Drop on the address bar or an empty place to move to the root folder. Standard folders such as Documents have [extra protection](guide/workspace.md#browse-local-folders).
- **A click previews a file and the keyboard stays in Files.** So **Delete**, **F2** and **Ctrl+C** act on the file, and typed text does not reach the document. Double-click or press **Enter** to go to Editor.
- **Find highlights every match.** Press **Ctrl+F** in Editor and type. All matches light up, and the current one stands out.
- **Start with an empty document.** Without a file, Editor opens a document that you can type in. **Save** asks for a path and never replaces an existing file.
- **Zoom pictures by their own size.** Zoom steps now scale the picture itself, so a small one can shrink to its original size. **1:1** shows one picture pixel for each screen pixel.
- **Edit pictures.** Click the pencil below a PNG, JPEG, WebP or BMP picture, such as a new screenshot, to [crop, rotate, resize or annotate it](guide/workspace.md#edit-a-picture). Draw with a brush, rectangles, ellipses and text. Type on the picture itself and choose any installed font. The objects stay editable until you save. Animations, SVG and JPEG files with several pictures cannot be edited. Saving removes metadata such as the camera and location but keeps an RGB color profile, except in BMP. Each save of a JPEG loses a little detail.
- **Extract and compress archives.** Right-click an archive in Files to [extract it](guide/workspace.md#extract-and-compress-archives), or selected files to compress them as ZIP, 7z, tar.gz, tar.xz or, with `zstd` installed, tar.zst. ZIP and 7z archives can have a password. Editor shows an open archive as a table of names and sizes. The packages include 7-Zip.
- **Play sounds and videos.** Editor plays [WAV, MP3, OGG, FLAC, AIFF, Opus, M4A and AAC sounds](guide/workspace.md#play-a-sound-file) and [videos in MP4, MKV, WebM and other formats](guide/workspace.md#play-a-video). Nothing plays until you ask for it. The packages include a small FFmpeg, so you do not have to install one for the common formats.
- **See more in Properties.** **Alt+Enter** in Files also shows [what a file contains](guide/workspace.md#find-duplicate-and-inspect-entries), such as the camera of a photo, the length of a video, the author of a document or the encoding of a text. Click a value to copy it. **Calculate** gives the SHA-256 checksum of a file or the size of a folder. A line below pictures, sounds, videos, archives and other files without text shows the main facts.
- **Preview fonts.** Editor shows [font files](guide/workspace.md#preview-other-formats) with sample sentences and a line for each writing system. This needs no other program.
- **View HEIC photos.** Editor and the previews in Files show [photos from an iPhone](guide/workspace.md#preview-other-formats) with the FFmpeg in the packages.
- **Preview Office documents.** If LibreOffice and Poppler are installed, Editor shows the pages of [Word, Excel, PowerPoint and OpenDocument files](guide/workspace.md#preview-an-office-document). GladTerm converts a copy without running macros.
- **Files follows the active terminal.** A new Files pane beside a terminal [goes along](guide/workspace.md#follow-a-terminal) when you switch to another terminal tab or split.
- **Move around in wide content.** Drag an enlarged picture to move it. A scroll bar at the bottom moves pictures, pages and code that are wider than the pane.
- **Fold Markdown and code.** Headings, code fences, comments and regions [fold](guide/editing.md#fold-code-in-the-file-editor) as well as indented blocks. Use **Ctrl+Shift+[** and **Ctrl+Shift+]**, or **Fold all** and **Fold to level 1** to **3** in the command palette. Folds stay while you type, undo or save.
- **Changed lines in Git** use the colors of your scheme.
- **Old encodings stay intact.** Saving a file in GBK, Shift_JIS or a similar encoding could change characters that you did not edit. Editor now refuses and offers [Convert](guide/workspace.md#work-with-text).
- **Safer replacements.** With **Regex** on, the replacement `$1_item` deleted every match, because it names a group called `1_item`. GladTerm now refuses unknown groups and suggests `${1}_item`.
- **Copies to network drives** on Linux and macOS report a full drive or a lost connection instead of counting as complete.
- **Move by word.** **Ctrl+Left** and **Ctrl+Right** move by word in Editor and every text field, also in Chinese and Japanese text. **Ctrl+Backspace** and **Ctrl+Delete** [delete a word](guide/editing.md).
- Lists inside Markdown tables stay in their cell in Preview.

### Themes and icons

- **A new logo.** It shows a prompt with a smiling cursor.
- **Edited colors stay in one theme.** Saving an edit of a color scheme, terminal theme or editor theme now updates [**Custom**](theme.md#save-and-exchange-colors) instead of adding a numbered copy. **Save as** keeps several. Numbered copies from earlier versions stay until you delete them.
- **Use themes from other apps.** [Import colors](theme.md#save-and-exchange-colors) from VS Code, Zed, iTerm2, Ghostty, Kitty, Alacritty, WezTerm, Windows Terminal, Sublime Text, TextMate and JetBrains. Export to all of them except the last three.
- **Choose file icons.** [File icon theme](theme.md#file-icon-themes) in **Settings → Appearance** offers Material, Catppuccin, Symbols and Seti. Import and export VS Code icon extensions. The packages through dev.8 showed four generic icons. They now contain the full Material set.
- **Programs follow light and dark.** Programs that [ask for the terminal's colors](theme.md#programs-follow-your-theme) now get those of your theme. Before, the answer was always dark, so Claude Code with its automatic theme chose light text on a light background. Programs can also follow a change while they run, such as Claude Code with the theme **Auto (match terminal)**. Restart the session service first.
- **Readable text.** [Terminal text contrast](theme.md#terminal-text-contrast) darkens or lightens program text that is too close to its background. It is on by default with a ratio of 4.5. Turn it off in **Settings → Appearance**.

### First macOS preview

The release has a disk image for Intel and one for Apple silicon, for macOS 11 or later. Both contain the desktop, the background service and the command line. Read [GladTerm on macOS](macos.md) before you install it.

- **It is not signed by Apple.** The application is not notarized, so macOS blocks its first launch until you [allow it](macos.md#open-an-application-that-is-not-notarized).
- **Install with Homebrew.** `brew install --cask gladoffice/tap/gladterm` picks the version for your processor. macOS still blocks the first launch.
- **It is barely tested.** Automated tests ran only on GitHub's Macs with macOS 15, and one person tried the Intel version on macOS 11. Nobody has used the Apple silicon version by hand yet.
- **Command belongs to GladTerm and Control to the program in the terminal.** Command+N opens a window, Command+T a tab and Command+D splits. **Ctrl+Tab** still switches tabs. Some keys differ from Linux, so check the [keyboard table](macos.md#keyboard). Menus and hints show shortcuts with the usual Mac symbols, such as ⇧⌘P.
- **Some features are missing**, such as **Scroll select**, pictures of a window or tab, and the SFTP folders of GNOME. See all [limitations](macos.md#limitations).

### First Windows preview

The release has an installer and a portable ZIP for Windows 11, each for x64 and ARM64. Both contain the desktop, the background service and the command line. Read [GladTerm on Windows](windows.md) before you install it.

- **It is not signed.** Microsoft Defender SmartScreen warns about an unknown publisher until you [choose to run it](windows.md#open-an-unsigned-installer). Smart App Control can block it completely.
- **It is new and hardly tried on real computers.** Automated tests ran only on GitHub's Windows Server for x64 and Windows 11 for ARM64, without a graphics card.
- **An update can keep your sessions.** The installer [asks whether to keep or end them](windows.md#update). To update the ZIP, end your sessions first.
- **It does not run as administrator.** Use [`sudo` in a tab](windows.md#administrator-rights) instead.
- **Some features are missing**, such as **Scroll select**, screenshots of an area and the color picker. In a running shell, **F6** opens Chat only for ACP agents. For Claude Code and Codex, start a new tab with `gladterm claude` or `gladterm codex`. For OpenCode, use the **+** menu. See what differs on the [desktop](windows.md#desktop) and the other [limitations](windows.md#limitations).

### Speed and memory

We [compared a test build with dev.8](../bench/desktop.md#dev8-and-an-alpha1-test-build-december-23-2026) and found no clear change in startup time or typing delay. With 50 tabs, the window used about 11 MiB more memory and the service about 2 MiB more, mostly because the program files are larger. That build did not have the new pictures, prompt marks and screen reader support yet. Their effect on speed has not been compared with dev.8.

## Known limits

- **Terminals live only as long as the service.** Restarting the computer or the service ends them, and their history is lost. **End sessions** deletes the history at once. Unsaved documents and Chat drafts are not restored after a crash.
- **Do not open one agent conversation twice.** Two programs can damage it. GladTerm checks this and asks if it cannot tell.
- **Saving a picture replaces the file** and removes metadata such as the camera and location. Each save of a JPEG loses a little detail. Use **Save as…** to keep the original.
- **The permission questions for agents prevent mistakes.** They do not stop a hostile program that runs as your user.
- **No independent security review yet.** It is planned before 1.0.0.
- The status of agents without events comes from the screen. It was tested with recorded or written screens, not with running agents, and can be wrong.
- The options of the [command line](cli.md) and the names in `--json` can still change.
- **Scroll select** is experimental. Check the joined picture.
- Pairing over a local network was tested only on one Linux computer, not between two devices. A Cloudflare Tunnel was not tested.
- **macOS:** tested automatically with macOS 15 on both CPUs and by one person on an Intel Mac with macOS 11. Input methods, SSH hosts, pairing and real agents were not tested. See the [limitations](macos.md#limitations).
- **Windows:** Windows 10, screen readers, SSH hosts and real agents were not tested. Do not use remote hosts on a computer that others use at the same time. See the [limitations](windows.md#limitations).
- An alias or function named `claude` or `codex` takes precedence over GladTerm's integration. Codex supports [some options](agents.md#bash-and-zsh-shortcuts). Other arguments, pipes and redirections bypass it. Chat can then show only recent messages or the visible screen. Check the original program before you send something again.
- Install shells and agent programs separately. The packages contain no phone app, and there is no hosted connection service. See [remote setup](remote.md).

For feedback, include your operating system, the desktop and display server on Linux, the output of `gladterm --version`, steps and expected result. Remove private terminal contents, hostnames and file paths from examples. [Report possible vulnerabilities privately](https://github.com/gladoffice/gladterm/security/advisories/new). See the included SECURITY.md for guidance.
