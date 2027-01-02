# GladTerm v1.0.0-beta.1 beta

These are the changes since [v1.0.0-alpha.1](https://github.com/gladoffice/gladterm/blob/v1.0.0-alpha.1/docs/alpha-notes.md).

GladTerm is a terminal for people who keep many shells and coding agents open. Programs keep running when you close the window. Files, an editor, Git and Chat for agents such as Claude Code and Codex sit beside them. It is made for Linux first. macOS and Windows are early previews. Keep another terminal installed.

- **Linux, x64 and ARM64:** run `curl -fsSL https://gladterm.com/install.sh | sh` or [choose a package](linux-release.md#choose-a-package). It needs glibc 2.39 or later, as in Ubuntu 24.04.
- **macOS 11 or later:** an early preview, hardly tested. [Open the disk image](macos.md#install) for your processor. It is not notarized, so macOS blocks the first launch until you [allow it](macos.md#open-an-application-that-is-not-notarized).
- **Windows 11, x64 and ARM64:** an early preview, hardly tested. [Run the installer or extract the ZIP](windows.md#choose-a-package). It is not signed, so SmartScreen [warns](windows.md#open-an-unsigned-installer), and Smart App Control can block it.

New in this version:

- **Files on an SSH host, without a mount.** See, search and edit the project of an SSH terminal, and look at its changes and history in Git. **Ctrl+click** a place such as `src/main.rs:12` in that terminal to open the file of the host.
- **Bookmarks and recent files.** Click the bookmark in the address of Files or Editor to keep a folder or file at hand. Editor also lists the last 100 files that you opened.
- **Pictures in Claude Code.** Its small previews now work in the terminal, and Chat shows pictures that Claude Code reads or sends you. Right-click a picture in the terminal to open, copy or save it.
- **Chat with speech bubbles on two sides.** Your messages stand on the right and those of the agent on the left. You can also put all of them on the left.
- **Chat shows more of the work.** You see the task list of Claude Code and Codex, the changes of a Claude Code edit, and a line above new messages.
- **Write to Codex while it works.** Chat sends your message during the turn. Your own commands and skills are in Chat, too: type `/` for Claude Code or `$` for Codex.
- **Reopen what you closed last.** **Ctrl+Alt+Shift+T** now brings back panes and views such as Files or Git, not only tabs.
- **Stricter protections.** Several of them changed, so we recommend that you update. The new rules for permissions apply fully only after you restart the open windows and the service.

Read [Before you upgrade](#before-you-upgrade) first if you use scripts or saved drafts in Chat.

## Before you upgrade

Installing new files does not change open windows or the running service. They keep the old version until you restart them. Restart both, the windows and the service: only then do the new rules for permissions fully apply.

1. Save your work and everything you edited in Settings, also new hosts. Send your drafts in Chat or copy them to a file, also those that you saved with **Ctrl+S**: they are lost when a window restarts or closes. If you chose **End sessions** under **Settings → Terminal → When closing a window**, change it to **Ask every time** and save. Otherwise closing a window ends its programs, maybe without a question.
2. Make a private copy of `~/.config/gladterm` and `~/.local/state/gladterm`. On Windows, copy `%APPDATA%\gladterm` and `%LOCALAPPDATA%\gladterm`. If you set `XDG_CONFIG_HOME` or `XDG_STATE_HOME`, copy the `gladterm` folder there instead.
3. Install the new version as described for your package below. The website script and Nix get it a few minutes after the release. Your terminals go on, except with Homebrew and the Windows ZIP.
4. When your programs are finished, choose **Restart service** in **Settings → About & updates**. **This ends every terminal and deletes its history.** Until then, the new rules for permissions do not fully apply and some other changes do not work. After an update with Homebrew or the Windows ZIP, you do not need this step.

How to do step 3:

- **deb, rpm, Arch package, tar.gz or website script:** install it, then choose **Restart window** in **Settings → About & updates**.
- **AppImage:** download the new file and make it executable. Close all windows with **Keep running** and open the new file.
- **Nix:** run `nix profile upgrade gladterm`, or `nix run --refresh github:gladoffice/gladterm` if you start it that way. Close all windows with **Keep running** and open GladTerm again.
- **Homebrew on macOS or Linux:** end your sessions, quit GladTerm and run `gladterm stop` in another terminal. Then run `brew update && brew upgrade --cask gladterm` there.
- **macOS disk image:** close all windows with **Keep running** and quit GladTerm. Replace it in **Applications** and open it again.
- **Windows installer:** run it and keep the choice **Keep all sessions running**. Then choose **Restart window** in **Settings → About & updates**.
- **Windows ZIP:** end your terminals and close all windows. Run `.\gladterm.exe stop` in the folder of GladTerm with another terminal, replace the folder and open GladTerm.

`gladterm stop` refuses while `gladterm list` shows a session, even if its program has ended. Save the output that you need, then remove each one with `gladterm close ID`. **This ends its program and deletes its history.**

On macOS, you have to [allow the first launch](macos.md#open-an-application-that-is-not-notarized) again.

**Restart window** refuses while a window has unsaved edits, a draft, a tab of another host or a view of a plugin. Close these first.

**Remote hosts:** update GladTerm on each SSH host, too. Both sides need the same version, and a restart here does not restart the service there. **Files on the host** works only after the service on the host has started with the new version.

To go back, end your terminals, close all windows and run `gladterm stop` in another terminal. Then install the older version again. v1.0.0-alpha.1 replaces FFmpeg and 7-Zip in its folder, even if you put your own there. On Windows, it also deletes files with names such as `gladterm.exe.old-1`. Move your own copies first. v1.0.0-alpha.1 opens with the settings of a newer version and uses its defaults for those that it does not know. Older versions need your copy.

### What behaves differently

The shortcuts here are those of Linux and Windows. macOS uses **Command** for most of them. **Settings → Keyboard shortcuts** shows yours.

- **Page numbers in Settings moved.** The new Chat mode page has **Ctrl+4**. Agents is now **Ctrl+5**, Language **Ctrl+6**, Hosts **Ctrl+7**, Plugins **Ctrl+8**, Keyboard shortcuts **Ctrl+9** and Search **Ctrl+0**. Tools & Notifications has no number any more.
- **No draft history in Chat.** **Ctrl+S** and **Ctrl+R** no longer save and find drafts in the message box, and the button is gone. Use the magnifier in Chat or **AI conversations** (**Ctrl+Alt+A**) for messages that you sent.
- **The index of conversations is built again.** The first search in **AI conversations** can therefore take longer. The index of the old version goes away after a week without use.
- **The wheel moves several lines in `less` and `man`.** Before, it was one. **Wheel lines** in **Settings → Terminal** sets the number, 3 by default.
- **More keys with Ctrl do what they do in xterm.** **Ctrl+Shift+\\** did nothing before. Now it quits many programs, as **Ctrl+\\** does.
- **Git and Editor follow other programs by themselves** while you see them. Editor reloads a file only if you have no unsaved edits. Git still needs **Refresh** in some cases, for example after `git push`.
- **Page Up and Page Down** move the cursor by one screen in the text and hex editors. With **Shift** they select.
- **See the whole command of an agent before you allow it.** The answers that allow a long command work only after its end was visible. **End** goes there. After the window changes its size, look at the end again.
- **Some agents wait for a click after a restart.** If an agent reported its own command to resume, it continues by itself only if the command adds nothing to the one its session started with. Another conversation, model, provider or thinking level is fine. With anything else, the pane shows the command and **Continue here**.
- **Always allow lasts until you remove it in Settings.** After you remove it and save, agents that are already running are asked about again, too.
- **On Linux and macOS, the default folder of the service must be private.** `gladterm` commands connect only if it belongs to you and other users have no access to it, as with mode 0700. The error names the folder. A socket in another folder that you choose with `--socket` is not affected.
- **Variables of other terminals do not reach your programs.** This covers `TERM_PROGRAM`, `TMUX`, `VTE_VERSION`, `WT_SESSION` and similar ones. If you set one on purpose, do it in the startup file of your shell. `startup.lua` works, too, but new tabs then have no prompt marks and no shell shortcuts.
- **Settings stays open while an agent, a host or a JSON file has unsaved edits.** Save or discard them first. This also applies before you save another page.
- **Editor keeps a document whose file is gone,** for example after another program deleted it. **Save** does not create the file again.
- **Windows and GNOME ask about unsaved work** before you sign out, restart or shut down. If you go on anyway, unsaved work is lost. GNOME goes on by itself after about a minute if you do not cancel. It asks only if GladTerm is in the menu of applications, which an AppImage is not by itself. A forced shutdown or restart, for example for an update at night, does not ask.
- **Two files with one name in a ZIP, 7z or RAR archive are both kept.** The later one gets a number, as in `name_1.txt`. On macOS and Windows, this includes `README` and `readme`.
- **Git runs the first `git` in your `PATH`** on Linux and macOS, for example the one of Homebrew or Nix. It needs Git 2.26 or later.
- **A new question in Chat takes no keys for half a second.** This holds for forms, permission cards and the original prompt. Letters that you were typing can then not answer it. A key that you hold counts only after you release it. Clicks count at once.
- **Return is ignored for a second after a refused paste** in every program, so that it cannot run what is left at the prompt. You can go on typing.
- **Very long slash commands to Codex are refused in Chat,** because Codex takes more than 1,000 characters as plain text. Use **F6**.
- **GladTerm sets two variables for Claude Code:** `CLAUDE_CODE_IMAGE_THUMBNAILS` and `CLAUDE_CODE_FORCE_TERMINAL_IMAGES`. To turn the pictures off, set the first one to `0`. Inside tmux and screen, and in a `claude` that you start over SSH, GladTerm sets nothing.
- **On Linux, notifications carry the name GladTerm.** If you made rules for `gladterm-ui` in your desktop's settings, make them again.

### For scripts and agents

- **`gladterm wait` and `gladterm agent wait` end with exit code 3** about five seconds after the agent has left, unless you also wait for `exited`. Before, it could take the state of the shell for the state of the agent.
- **`gladterm agent message --wait` ends with exit code 4** if GladTerm cannot tell which reply belongs to your message. Check the terminal and do not send it again.
- **`gladterm agent message` runs your prompt hooks** also when no Chat is open. If a hook changes or blocks the text, nothing is sent.
- **`gladterm agent draft` is refused** while the message box has the keyboard, even if the box is empty. `--replace` also refuses if Undo could not bring the old draft back.
- **`gladterm terminal close` needs `--force`** also while the shell itself waits for input, for example in `read`. This works in shells that mark their commands, as new Bash, Zsh and PowerShell tabs do unless you use `startup.lua`. `gladterm pane close --end` needs it for background jobs, too.
- **`gladterm editor find` needs the permission Read.** By default, GladTerm asks you before an agent uses it.
- **`gladterm cli send-text` and `gladterm.send_text` in Lua are refused** while the agent in that terminal waits for an approval.
- **Two different numbers for one target are an error** with exit code 6. Repeating the same number still works. `--tab` is also an error if the tab has several terminals that could be meant. Use `--pane` then.
- **`gladterm terminal wait --text` and `--regex`** return a position behind the line that matched. The same match does not count again. For a program that goes on in that line, use the position minus 1.
- **Lua scripts** must list the terminals again or open a new one after the service restarts. Old session numbers are refused.
- **`gladterm file checksum --save`** does not write to a symbolic link.
- **`gladterm layout save` refuses a layout that could not be restored,** such as one with more than 16 windows or 200 panes.
- **`gladterm skill --install`** does not replace a file that you changed.

## What changed in beta.1

The changes under [What behaves differently](#what-behaves-differently) are not repeated here.

### New

#### Chat

- **Messages on two sides.** Your messages stand on the right and those of the agent on the left, in bubbles. **Copy**, **Quote** and the other buttons of a message show when the pointer is over it.
- **A page for Chat in Settings.** **Settings → Chat mode** puts all messages on the left, makes bubbles as wide as Chat or always shows the buttons. **Disable Chat mode** keeps agents in their terminal.
- **Your own messages** keep their line breaks and show their Markdown formatted, like replies. A message with Markdown, yours or a reply, has a button that shows its source.
- **Videos that Claude Code sends** have a small preview. Click it to play the video in Editor.
- **Right-click a picture in Chat** to open it in Editor or another app, copy it or save it.
- **Tasks.** A line above the message box shows how many tasks of Claude Code or Codex are done and which one is current. Click it for the full list. It goes away when everything is done.
- **Changes of an edit.** In a local Claude Code chat, click **Edit**, **MultiEdit** or **Write** to see what changed. Click again to hide it. This also works with the keyboard.
- **New messages.** If replies arrive while you read further up or in another tab, a line marks the first one and **Latest** shows the count.
- **Jump between your own messages** with **Alt+Shift+Page Up** and **Alt+Shift+Page Down** (Option instead of Alt on macOS).
- **Commands and skills.** The list after `/` includes your own Claude Code commands and skills, from your home folder and the project. In Codex, `$` lists your skills. Choosing one only fills in the text. Skills that come with plugins of these programs are not listed.
- **Messages to Codex during a turn.** Codex adds the message to the running turn or keeps it for the next one. Chat lists it as **Queued** for as long as Codex does.
- **More file changes as a form.** When Claude Code changes several places in a file, Chat now shows the request as a form. On Linux, it also does so when Antigravity wants to create a file and offers to always allow access. In doubt, the original prompt stays.
- **Output of local commands.** If you typed `claude` in a shell, Chat shows commands that Claude Code runs itself, such as `/context`, and what they print.
- **Reasons for waiting.** Chat names more screens that keep it from sending, such as a question about trusting a folder or a used-up quota in Antigravity.
- **Dialogs of MCP servers.** In a local Claude Code session, Chat shows the original prompt when an MCP server asks you something.
- **Requests in desktop notifications.** While a tab shows Chat, a notification can show the command, the file name or the first line of a question. Turn on **Show agent requests on the desktop** in Settings. It is off by default, because the text can appear on the lock screen. GladTerm hides likely secrets but can miss some.
- **Select text in the status lines** below the message box by dragging, double-clicking or triple-clicking.
- **Warnings of Codex** appear as a line in Chat, for example when its automatic review refuses something.
- **Replies after a turn.** Chat shows what an ACP agent writes by itself, for example when a background command ends.
- **Compressed Codex conversations** (`.jsonl.zst`) can be read and searched.
- **Pictures and files of Claude Code.** In a local conversation, Chat shows small previews of pictures that Claude Code reads. Files that it sends you appear as its message with caption, size and previews. If you typed `claude` in a shell, Chat also shows the pictures that you paste.
- **Findings of a review** by Claude Code appear as a list.

#### Terminal and tabs

- **Pictures in Claude Code.** Its previews need Claude Code 2.1.346 or later with fullscreen rendering, on Linux or macOS. Start it from the **+** menu, with `gladterm claude` or in a Bash or Zsh tab.
- **Use a picture from the terminal elsewhere.** Right-click it to open it in Editor or your default app, to copy it or its path, or to save it. Hold **Shift** while you right-click in a program that uses the mouse, such as Claude Code, or if a right-click pastes.
- **Reopen closed panes and views, too.** **Ctrl+Alt+Shift+T** brings back the tab, pane or view that you closed last, such as Files or Git, but not Files on the host. Press it again for the one before, up to ten. Panes and views are forgotten when their window closes.
- **A clear message when no more terminals can open.** It asks you to close some that you do not need.

#### Files and Editor

- **Files on the host.** Choose it in the menu of an SSH terminal's tab or in the command palette. It shows texts up to 4 MiB and pictures up to 8 MiB and searches by text or name. **Ctrl+S** saves your edits. Git changes and history are only for reading. GladTerm checks right before saving whether the file changed meanwhile, and then does not save over it. If the connection ends while saving, it says when it cannot know the result.
- **Bookmarks** for up to 100 folders and 100 files, shared by all windows. They follow a file that you rename or move in GladTerm.
- **Recently opened files.** Click the address in Editor or press **Ctrl+L**. Type part of a name to filter the list. **Clear history** empties it for all windows and keeps your bookmarks.
- **Tasks in Markdown.** Click a box in the preview to check or clear it. **Save**, **Discard** and **Ctrl+Z** work as after typing. Boxes inside a table do not react.
- **More with the keyboard.** The color picker for drawing on pictures and the list of encodings now work with the arrow keys.

#### Settings

- **Plugins** shows the name, version, places and files of each plugin in a folder before you turn it on. It also shows the differences before an update.
- **Plugin strip height** sets the space for plugins below the terminal, from 24 to 96 pixels.
- **Parts of the window.** Below a plugin that is on, a switch for each part says whether the plugin or GladTerm draws it.
- **Alt+I** shows the help, and **Alt+S** opens the JSON file of a page.

#### Command line and plugins

- **Plugins in folders, as an experiment.** A plugin can draw in tabs, the toolbar, the status bar, Chat and a panel. `gladterm plugin install FOLDER` installs one and leaves it off until you turn it on. A button of a plugin can run a GladTerm command, but only when you press it. The [permissions of agents](cli.md#permissions-of-agents) apply to it. Install only plugins that you trust.
- **Plugins can replace parts of the window:** the empty window, the welcome page of Chat, the title in a tab and the left of the status bar. If the plugin fails or is off, GladTerm draws them itself.
- **Plugins can save a small state and draft for you.** A button can put text into the empty message box of Chat. It asks first if the box cannot show all of it, and it never sends.
- **Turn plugins off** with `gladterm plugin off`, with **Turn off all plugins** in the command palette, or start with `gladterm --no-plugins`.
- **Completion for Fish.** Load the file from the source code [once](cli.md#shell-completion), and **Tab** completes GladTerm commands.
- **`gladterm permission list`** also names the sessions in which an agent has a permission until they end.
- **[A page about compatibility](compatibility.md).** It says which systems are supported, what an update changes and what scripts can rely on.

#### macOS

- **A reason for programs that look signed out.** If a command over SSH started the service, programs in its terminals cannot use the login keychain. GladTerm now says so and tells you what to do.
- **Programs in a terminal can ask for access** to Bluetooth, contacts, calendars, photos and your location. macOS asks you. This was not tried on a real Mac yet.

### Changed

#### Chat

- **Waiting ends after 15 seconds.** If a program does not confirm a message, Chat stops waiting and keeps your draft. Check the terminal before you send it again.
- **Short read errors** no longer close Chat. It tries again for three seconds without sending anything.
- **Plans** can be approved in Chat only when the whole plan is visible. If the preview would hide a part, Chat shows the source.
- **Your prompts appear as you wrote them.** Characters such as `**` and `#` no longer disappear.

#### Terminal and tabs

- **Permission questions are stricter.** **Allow once** for a terminal counts only while the same program runs there. If something changed, GladTerm refuses the command. The question shows invisible characters and the number of the terminal.
- **Closing is more careful.** GladTerm looks again right before it closes something and asks about work or programs that are new since your answer.
- **Pasting is checked again** right before the text reaches the program.
- **Commands do not type into a terminal** whose screen shows a permission question that GladTerm knows.
- **Invitations for another device** end after two minutes, also if the computer sleeps in between.
- **A double click counts once** on a question or a button such as **Stage file**, **Replace all** or **Forget**. It no longer also presses what appears in the same place.
- **Better with a screen reader.** Lists say your position, and dialogs, questions and errors are read. So are the state of the agent in a tab, checksums and the rows of the Tools menu. A window stays silent while you use another one.
- **Messages and notices** move with their terminal to another window.
- **More agents are recognized correctly.** Sixteen agents were started with their real programs. Cursor keeps its name and logo, Cline and Gemini CLI show that they ask about a folder, and Kilo and Letta show when they are ready.

#### Files and Editor

- **Save as** no longer replaces or removes a file that another program put at the same place meanwhile. If a new file could not be written in full and a part of it is left, GladTerm names it.
- **Checksums.** **Reset** calculates again at once. A pasted list is compared by complete file names.
- **Refresh in Files** is now in the upper row, beside **Parent folder**. The address has more room.
- **A link to a folder in Markdown** without a `README.md` selects the folder in Files instead of opening another program.

#### Settings

- **Muted text and links are easier to read** in all bundled themes. In the light theme, so are labels, inline code, status colors and permission cards.
- **About 500 translated texts** were corrected.

#### Command line and plugins

- **Bash and Zsh completion** knows more commands and options, such as `inline` and `--no-plugins`.

#### Windows

- **New terminals see changed variables.** A program that you install later is found without a restart of the service.
- **The installer touches less.** It ends only the service of the folder that it updates, and removes only files and a PATH entry that it noted as its own. It leaves menu entries and folders of other programs alone. The PATH entry of alpha.1 has no such note, so remove it yourself if you uninstall GladTerm.

### Fixed

#### Chat

- **Send** no longer stays locked in a hidden tab, and a message that arrived no longer comes back as a draft. Its pane can move to another window only after the agent has received it.
- Chat follows `/clear` and `/resume` also when you started `claude` without GladTerm's launcher.
- Chat follows `/branch` to the new conversation. This needs Claude Code 2.1.214 or later.
- Chat sends a message to Codex also if it ends with a skill or a name, such as `$review` or `@name`. Before, the text stayed in the input of Codex.
- Chat goes on after `/tui` and `/restart`, and on this computer also after `/fork`.
- Messages before a large picture stay in Chat, and a broken character no longer hides a message or ends an ACP session.
- After you approve a command, Chat can send to a managed Claude Code over SSH again before the command ends.
- **Copy** and **Quote** take the whole message, also when Chat shows only its end.
- **Copy code** copies all lines of a diff.
- Links with Chinese, Japanese or Korean names in a table keep their whole address.
- Replies of ACP agents no longer go missing because of their message IDs.
- An answered question of OpenCode closes even if another one waits.
- After `/fork` or `/background`, a message goes only to the conversation that Chat shows. If GladTerm cannot tell, Chat stops and keeps your draft.
- A request of OpenCode or an ACP agent shows everything that it asks for before you can allow it.
- The search in **AI conversations** also finds conversations if the project or the history folder is a link.
- A failed answer to OpenCode can be given again.
- Closing the window of **AI conversations** also stops its index.

#### Terminal and tabs

- **Clicks on notifications.** On Wayland, a click on a desktop notification now brings the GladTerm window to the front. Before, the right tab opened, but the window stayed behind other programs. A click on a question of GladTerm now shows the window that asks.
- The window no longer crashes at the first start after a restart of the computer.
- A split with too little room no longer crashes the window.
- **Backspace** erases a whole character in programs that read lines, such as `cat`. Before, a part of a Chinese character stayed in the input.
- Closing a terminal also ends programs that its program started, even if something like `nohup` started the service.
- A click on a view or a menu entry that has just closed no longer ends the window.
- Pictures that you copy in GladTerm can be pasted into other Linux programs.
- A key that you still hold after a menu or dialog closes no longer types into the terminal.
- A late copy no longer replaces something that you copied after it.
- An agent that ended no longer leaves its status or its keyboard modes behind for the shell.
- **Ctrl+Z** no longer freezes the tab of Codex or OpenCode.
- A slow or unreachable settings folder no longer stops all terminals.
- GladTerm opens its windows also when a saved project folder on the network does not answer.
- On Linux, terminals and local files keep working while a network folder does not answer. With more than 64 actions waiting for it, each further one can still hold up terminals for a few seconds.
- The search window opens without waiting for its saved inputs.
- A muted terminal stays quiet in every window.
- Text beside wide characters and pictures no longer loses letters with the Alacritty engine.
- A saved picture of the scrollback shows underlines as the window does and follows the setting for less motion.
- **Ctrl+C** and other keys work in the shell again after Vim ends.
- Emacs chooses readable colors on a dark theme and understands **Alt+Backspace** and **Alt+Enter**.
- `tput init` and `tset` no longer clear the screen.
- `tmux` starts also when GladTerm's service was started inside tmux.
- Programs can copy text and show iTerm2 pictures also when the data has line breaks, as the `base64` command writes it.
- Pictures of the current `imgcat` appear. They have the size that the program asks for and shrink to fit the line.
- Prompt marks and pictures stay with their text when the width changes, also if a prompt starts in the middle of a row. **Ctrl+Shift+Up** also finds prompts from before **Ctrl+L**. A new width while a full-screen program runs still drops them.
- A picture that is too large for the graphics chip no longer hides the rest of the terminal.
- Keycaps such as 1️⃣, and on Windows the flags of England, Scotland and Wales, appear as one emoji.
- On Windows and macOS, new windows, Settings and Search open on the screen that you use, and a saved window returns to its screen.
- A tiny picture stays sharp when it is enlarged, and its edges no longer take on colors of other pictures.
- A paste over 128 KiB is refused without pausing the terminal.
- Mouse movement can no longer block the keyboard when a program stops reading.

#### Remote hosts

- After a change of network, **F5** connects a tab again and takes control back. If you closed the tab instead, open its session with **Watch** and choose **Take control**. This works until you quit GladTerm. Both computers need the new version for this.
- A failed port forward or `ClearAllForwardings yes` in your SSH settings no longer prevents the connection.
- You have a minute to confirm an SSH key or touch a security key. **Esc** cancels.
- A long paste arrives over slower connections than before. See [Known limits](#known-limits) for very long ones.
- GladTerm can connect again after the system cleaned its temporary folder.
- If the host refuses something, GladTerm gives the reason instead of reporting a failed connection.

#### Files and Editor

- Moving left past a joined emoji no longer crashes the window.
- **Ctrl+S** while you still draw on a picture saves the stroke, too.
- Closing a picture asks about a crop or size that you have not applied yet.
- With one file in two Editors, an edit in one no longer disturbs text that you compose in the other.
- Two windows on one computer can no longer save the same file on NFS at the same moment and lose one version.
- Files can be saved on network drives without file locks.
- Renaming only the letter case works on disks that ignore it.
- On Linux, long lines in Arabic, Hebrew or Persian show all of their text when they wrap.
- A link in an archive can no longer replace another file that was extracted before it.
- Copied folders keep their permissions. Copying a log that still grows comes to an end.
- **Cut** keeps the text if the clipboard does not take it.
- Source Control no longer misses files that were saved while it was busy.
- Search works in folders on Linux kernels before 5.8.
- Files shows a folder again when it comes back, for example after you switch branches.
- The preview of a Markdown file shows a new picture beside the file by itself. Other new or changed pictures appear while their folder is open in Files.
- **Up** and **Down** keep the column across shorter lines.
- Zooming with **Ctrl** and a touchpad no longer jumps to the largest or smallest size.
- A Live Photo keeps its video button when you switch tabs while it loads.
- Editor no longer misses a change that is saved while it still loads the file.
- More SVG drawings, such as those of Illustrator, open as pictures in Editor.
- You can drop a file from a linked folder into Editor.
- Files can close a folder that it cannot read, and says when a folder has only hidden entries.
- ZIP files with old Chinese, Japanese or Korean names show and extract readable names on Linux and macOS. A few short names can still be guessed wrong.
- Checksum lists from Windows PowerShell can be read. Files that hide their size, such as `/proc/version`, no longer get a wrong checksum.
- Commits and Worktree show when a submodule points to another commit.
- Git opens repositories of other accounts that you added to `safe.directory`. This needs Git 2.38 or later.
- In a partial clone, switching the branch no longer removes files if contents are missing. GladTerm refuses before it changes anything.
- Text files in Git LFS no longer look completely changed.
- If loading more of the Git history fails, the list stays. Merges show their patch whatever `log.diffMerges` says.
- Git notices unsaved edits also in files that you opened through a link.
- If extracting an archive fails at the end, files of other programs stay.

#### Settings

- Resetting the last searches keeps the grouping of Sessions.
- A color or font that you change as JSON from **About & updates** is no longer lost when you save.
- Color themes that are symbolic links appear in the list.
- Every open window takes new colors and fonts at once.
- Themes from VS Code, JetBrains and Sublime Text keep more of their colors.
- **Plugins** and **Hosts** show changes that were made outside of Settings.
- If a folder cannot get a search index, the message gives the real reason.
- Long texts stay inside their dialogs, and shortened ones show in full in a tooltip.

#### Command line and plugins

- `gladterm terminal get` and `terminal list` keep the title that a program set.
- `gladterm terminal read --wrapped` no longer skips the rest of a long line.
- `gladterm terminal run` notices unfinished text at the prompt also when the cursor is at its start.
- `gladterm search terminals` and `gladterm search files` with `--context` no longer return nothing when there are many matches.
- A wrong time limit is refused before a command runs, not after it.
- An error of a plugin or script is one short line that names what failed.
- If a plugin cannot be removed completely, the installed version stays or the message names the folder that is left.

#### Windows

- The history of a terminal stays complete when the window gets a new size.
- Letters typed with AltGr, such as `@`, `ą` or `ś`, arrive in the terminal and in every text field instead of running a shortcut. This was not tried on a real computer yet.
- Agents are recognized whether their program name has upper or lower case letters, such as `PI.EXE`.
- Chat with Claude Code works without Git for Windows also if the path has a space or letters such as `陈`.
- Pi from npm returns to its conversation after a restart.
- Paths with `\` in the arguments of an agent stay as you typed them in Settings.
- **Ctrl+Shift+S** and other keys of actions that Windows does not have are free for your own shortcuts.
- `gladterm terminal signal` reports if it could not end the program.
- A `gladterm` command that waits no longer hangs after the service or the window has closed.
- A relative program such as `.\tool.exe` starts from the folder of the new terminal.

#### macOS

- Agents that run in the Python of python.org or Homebrew now have a name and a status.
- Every notch of a mouse wheel scrolls the terminal, also when you turn it slowly.

#### Linux

- Uninstalling with the installation script removes only files that an installer put there. It can run again after an interruption.

#### Phone app

The packages contain no phone app. If you build it yourself, build it again together with this version.

- A line without an answer stays as **Delivery unknown** and is never sent again by itself.
- Drafts stay if the connection is lost while the app is open.

## Known limits

- **Terminals live only as long as the service.** Restarting the computer or the service ends them, and their history is lost. Unsaved documents and Chat drafts are not restored after a crash.
- **Plugins in folders are an experiment.** The interface can change in any release. They were not tried on macOS or Windows.
- **Do not open one agent conversation twice.** Two programs can damage it. GladTerm checks this and asks if it cannot tell.
- **The status of some agents is a guess from the screen.** Amp, Cursor, Devin, Droid and Kiro were not tested after signing in.
- **The permission questions for agents prevent mistakes.** They do not stop a hostile program that runs as your user or an agent that was told to go around them. Use a sandbox for that.
- **No independent security review yet.**
- **Open only folders that you trust.** Files and Git run Git in them.
- **A remote host needs Linux or macOS.** Do not use remote hosts on a Windows computer that others use at the same time.
- **Screen readers** were checked with automated tests, not by a person who uses one.
- **Commands and options** can still change during the beta.
- **macOS** is an early preview and not notarized. macOS blocks the first launch until you allow it. It was hardly tested on real Macs.
- **Windows** is an early preview and not signed, so SmartScreen warns. It was hardly tested on real computers.
- **Emoji of several characters,** such as families, can leave a gap behind them.
- **Questions before a logout.** What GNOME and KDE do comes from reading their source code. Nobody has tried it by hand yet. On other desktops, and in KDE Plasma on X11, save your work first.
- **Wrapped Hebrew and Arabic text.** The order of rows, the cursor and the selection are not right yet. The text itself, copying and searching are not affected.
- **A very long paste over a slow line** can end the connection.
- **Very many saved conversations.** With far more than 10 GB, a search for rare text can take minutes, because the index holds about 512 MB.
- **Saving a picture from the terminal under an existing name** can be refused on macOS 15 and later. Choose another name.
- **Pictures in Chat.** Chat shows none for remote conversations. If GladTerm started Claude Code, it leaves out the pictures in your own messages.
- Install agent programs separately. The packages contain no phone app.
- **Included programs.** The packages contain [FFmpeg 8.0.4](https://github.com/FFmpeg/FFmpeg/commit/254f19d922331abe208bd4f0b7df0fb0d493fd4a) and [7-Zip 26.06](https://github.com/ip7z/7zip/commit/d3296e39e1f1f92c7b41c0c3848e65640428d42d). The links lead to the source of exactly these versions. [NOTICE.md](../NOTICE.md) has the licenses and how FFmpeg was built.
