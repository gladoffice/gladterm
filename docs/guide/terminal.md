# Terminal and keyboard

[Guide](README.md) · [All desktop actions](../actions.md) · [Tabs and panes](workspace.md)

A shell starts in **Terminal**. When GladTerm offers a second view, the title bar shows **Chat** on the left and **Terminal** on the right. Select **Terminal** to work directly with the program.

In the native window, programs can request a steady or blinking block, underline or vertical bar cursor with DECSCUSR. They can also switch blinking on or off with private mode 12. **Always blink** in Terminal settings overrides a program's request for a steady cursor. Unfocused panes show an outline.

The grid draws single, double, wavy, dotted and dashed underlines. A syllable or emoji can occupy more than one cell. If its cells share the same style, it is selected as a whole.

The grid draws lines, frames, blocks, shades, Braille patterns, prompt segments and Git branch symbols itself, so they join without gaps at every font size and scale. The status line below the message in Chat does the same.

The service keeps scrollback in memory and discards the oldest rows as the limit is reached. The shell maintains its own command history separately.

## Find a command

Click the GladTerm logo at the top left to open **Settings**. Select **Hosts** to connect to another computer. Choose **Toggle fullscreen** from the command palette for full screen.

Click **+** to start a shell. Hover over **+** for programs or **New pane** for tools to [choose a tab, split or window](workspace.md#launch-a-tab-or-split). Hover over the magnifying glass and choose **Commands** to open the command palette. It is a section of the [search window](#scroll-and-find). Programs keep running behind an open dialog. In a dialog, **Tab**, **Shift+Tab** and the arrow keys move between the buttons, a ring marks the one that **Enter** presses, and **Esc** cancels. In a terminal, **Tab** and **Shift+Tab** always go to the program.

- **Ctrl+Shift+P** opens the command palette. Search by title, action ID or displayed shortcut. Try `pane.balance` in a split tab, select the row and press **Enter**. The search window closes and the command runs in the active tab.
- **Ctrl+Alt+K** opens the [shortcut editor](configuration.md#keyboard-shortcuts).
- **Ctrl+Alt+H** opens Help. This guide lists Linux defaults. A desktop environment can intercept a shortcut before GladTerm sees it.

## Select, copy and paste

Drag from one edge of a character to the other to select just that character. Selection snaps to the nearest cell boundary and keeps wide characters intact. Double-click a word or triple-click a visible logical line, including soft wraps. To select across screens, click the start, scroll to the other end and **Shift+click**. You can also keep the left button down and roll the wheel while dragging. Release to finish. A new click starts a new selection. Resizing, changes to selected rows or losing retained history can invalidate the selection. Hold **Shift** to select or right-click when a terminal application has captured the mouse.

**Settings → Terminal** has two independent options, both off by default. **Ctrl+V to paste** uses the same clipboard checks as **Ctrl+Shift+V**. If the clipboard holds only a picture, the program receives Ctrl+V, so Claude Code can attach it. **Ctrl+C to copy when text is selected** copies a selection and otherwise sends Ctrl+C to the program. Clear the selection before interrupting a running command. Leave Ctrl+V off if you use it for literal input in a shell or block selection in Vim.

Programs in the focused pane can copy text with OSC 52, for example when you select text in Claude Code. Vim, Neovim and tmux need their own OSC 52 option. This also works over SSH, needs no helper such as `wl-copy` and accepts up to about 768 KiB. GladTerm ignores requests from other panes, from inactive windows and from sessions you only watch. A window that becomes active again within two seconds still accepts the request, because a tool such as `wl-copy` can take the focus for a moment. Programs can never read the clipboard. To turn this off, clear **Settings → Terminal → Let programs copy to the clipboard**. A session service started before an upgrade needs a [restart](../linux-release.md#switch-the-daemon) first.

Programs that capture the mouse can receive vertical and horizontal wheel events. GladTerm supports legacy cell coordinates and the [xterm extended coordinate formats](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h3-Extended-coordinates) UTF-8 (1005), SGR (1006) and SGR pixels (1016). Pixels refer to cells of 9 by 19, the size that programs get when they ask. They stay the same at every font size and scale, in splits and over SSH. A program using SGR receives a separate release for each button you press. Hold **Shift** and scroll to read local history instead.

| In the terminal grid | Action |
|---|---|
| Ctrl+Shift+C or Ctrl+Insert | Copy the selection. Plain Ctrl+C goes to the program by default. |
| Ctrl+Shift+V | Paste the clipboard |
| Shift+Insert or middle-click | Paste the Linux primary selection. A program using the mouse may receive the click itself. |
| Right-click | Open the terminal menu by default. With **Settings → Terminal → Right-click to copy or paste** enabled, copy and clear the selection, or paste if nothing is selected. |
| Shift+right-click | Open the terminal menu even when the program captures the mouse. |
| Ctrl+click a source location | Open `src/main.rs:12:4` or `/path/file#L12` in Editor. Relative paths use the local foreground process's working directory at click time. On Windows, a path on another computer, such as `\\server\share\main.rs:12` or one on a mapped network drive, opens only if that directory is on the same share or drive. In an SSH terminal, the file [opens in Files on the host](remote.md#look-at-files-on-the-host) and never on this computer. A `file://` address of this computer works in the same way, also without a line number and as the target of an OSC 8 link, such as those of `ls --hyperlink`. One that names a folder opens it in Files. Explicit sockets and programs capturing the mouse keep their own behavior. |
| Ctrl+= or Ctrl++ / Ctrl+- / Ctrl+0 | Enlarge, shrink or reset the grid font in this pane |

Releasing a drag also writes the selection to Linux PRIMARY. Other applications can read it. Both paste paths reject control characters. Newlines and tabs require the program to enable bracketed paste. If blocked, remove any trailing newline or paste one line at a time. GladTerm adds no Enter. An interactive program can still act on a single character.

## Use a screen reader

GladTerm describes its window to Orca on Linux, VoiceOver on macOS and NVDA or Narrator on Windows. There is nothing to turn on. The description exists only while such a program runs.

- A terminal offers the rows you see, the cursor and the selection. New output is read when it pauses. During a long stream the text updates every five seconds and only the last screen counts.
- On Linux and macOS, while a program reads a password without showing it, the terminal becomes a password field without any text. This includes the text above the prompt. It returns after **Enter**.
- Full-screen programs such as Vim offer their text for review. On macOS and Windows their changes are not read aloud.
- Chat offers each message below a heading with its author. A reply is read once it is complete, up to 1,000 characters. Permission requests are read at once. Tool calls are not read aloud.
- When you choose an answer with the keyboard, on a request of an agent for GladTerm, before a paste or in a [form in Chat](../agents.md#answer-questions-and-permission-requests-in-chat), the selected answer is read. A choice that allows more than this one request also says "Warning".
- In a saved AI conversation, the arrow keys read one message after the other.
- In Files, Git, the lists of Search and Settings and the menus, the arrow keys read the row they select, also while a text field above it keeps the keyboard.
- Lists, menus and the tree of Files say the position of a row and how many rows there are.
- The hex editor offers each row of bytes, and the arrow keys read the selected byte. The preview of a Markdown file offers its headings and text. Links in that text need the mouse.
- Questions, errors and notices are read once when they appear. A dialog offers all its text. The question of an agent for GladTerm names the shortcut that moves the keyboard to it.
- Tabs and panes that you cannot see offer nothing. A window announces nothing while you are in another one. A question that waits there is read when you return. Notices and errors that appeared while you were away are read then too.
- A tab says whether its agent works, waits for you, failed or finished.

GladTerm cannot detect a password prompt on Windows, inside SSH, tmux or a program that reads single keys, such as `sudo` when it shows asterisks. GladTerm gives out no characters that the program does not show, but the text around the prompt remains readable. A screen reader that speaks keys itself, such as NVDA or VoiceOver, can still speak what you type there. Turn off its key echo first. A session service from before an upgrade reports no hidden input until you [restart it](../linux-release.md#switch-the-daemon).

## Save a screenshot

Hover over the wrench at the right of the tabs, or click it, and point at **Screenshot**. Press **Ctrl+Shift+J** to open the same menu from the keyboard. The arrow keys move through it, **→** or **Enter** opens a submenu, **←** goes back and **Esc** closes one level at a time.

- **Select an area** (**Ctrl+Shift+S**) opens the screenshot dialog of your desktop, where you choose any part of any monitor. GladTerm moves the result to your screenshot folder, so the copy that desktops such as GNOME save in their own folder goes away. Canceling saves nothing. On Linux, this needs `xdg-desktop-portal` with a backend for your desktop. On Windows, press **Win+Shift+S** instead.
- **All scrollback** lists every open view that can save its whole content, the current one first. A terminal includes the oldest retained row through the live screen, up to 4,000 history rows plus the screen. A tab in the background is saved without switching to it. If output changes during export, wait for the command to finish and try again. A full-screen program using the alternate screen has its own grid without the shell's history.
- **Scroll select** is experimental. It [joins a page of any application](#join-a-long-page-with-scroll-select) while you scroll.

Bind **Screenshot the whole view** (`screenshot.all`) in Keyboard shortcuts to save the current view directly.

Pictures go to the local **Pictures/GladTerm** folder. Choose another one in **Settings → Tools & Notifications → Screenshot folder**. A notice at the top right shows the path for ten seconds, with **Open**, **Copy image**, **Copy path** and **Open containing folder**. **Open** shows the picture in Editor, where the pencil below it lets you [crop and annotate it](workspace.md#edit-a-picture). Pictures over 8,192 pixels in height or width, 32 MiB or 128 MiB in memory are too large for Editor and open in the default app instead. The notice never takes the keyboard. If saving fails, it explains why and stays until you close it. Pictures of terminals, files and diffs are as sharp as their window: at a display scale of 200% they have twice the pixels in each direction. Above 160 million pixels GladTerm uses a smaller scale, down to 100%. A terminal picture contains only the grid, without tabs, selection or the blinking cursor. Review the image for private data before sharing it.

Scrollback export needs a session service with screenshot support. After upgrading, [restart the service](README.md#restart-after-an-update). Until then the notice reports that the session service is too old. **Select an area** works with any service.

### Save a whole file or diff

**All scrollback** also lists open text files and Git diffs, and saves each as one tall picture.

- **Editor** saves the complete text, including unsaved edits and folded lines, with line numbers, Git marks and the current theme and font. Lines wrap as in the pane. With **Wrap lines** off, the picture grows up to 2,400 pixels of text and wraps only longer lines. If you select text, only the selected lines are saved, as whole lines.
- **Git** saves the open diff, unified or side by side. A diff that the view shows only in part ends with a note.

A picture of a file or diff holds up to 10,000 rows and 160 million pixels. For more, select fewer lines or open the diff of a single file. Hex views, archives, images, files over 64 MiB, the file tree, commit history and the Source Control list cannot be saved this way.

### Join a long page with Scroll select

**Scroll select** makes one tall picture of anything that scrolls, in any application. It is experimental and needs Linux.

1. Bring the application to the place where the picture should start. Choose **Tools → Screenshot → Scroll select** and pick the window or screen in the dialog of your desktop. Prefer the window. Other windows cannot cover it in the picture.
2. Drag over the part that scrolls, without side bars and toolbars. With no area marked, **Enter** takes everything. **Esc** cancels. If GladTerm covers the application on a shared screen, choose **Retake in 3 seconds** and bring the application to the front.
3. Scroll slowly down in the application. Then come back and press the red **Stop** button, which replaces the wrench.

GladTerm saves the picture in the [screenshot folder](#save-a-screenshot). It joins two frames only when their overlap leaves one clear answer. Scroll by less than half of the marked height at a time. After a larger jump, scroll back up until the earlier rows are visible again and continue from there. If the end did not fit, the notice says that content may be missing. A long run of identical rows gives no clear answer either and is left out. Bars that stay in place appear once. The picture ends at 30,000 pixels.

Your desktop asks each time and shows that the screen is shared until you stop. GladTerm remembers no permission, hides the pointer and sends no input to the application. Frames stay on this computer.

The desktop needs the ScreenCast portal and PipeWire. On Debian and Ubuntu, install `gstreamer1.0-tools`, `gstreamer1.0-pipewire`, `gstreamer1.0-plugins-base` and `gstreamer1.0-plugins-good`. GladTerm names a missing package. In an X11 session it works only if the desktop offers the same portal. Many do not.

## Pick a color

Choose **Pick a color** in the Tools menu, then click any point on your screens. GladTerm copies the color as `#rrggbb` and shows it in a notice. This uses the same desktop service as **Select an area** and is not available on Windows.

## Scroll and find

Bind `scroll.line_up` and `scroll.line_down` in Keyboard shortcuts to move one row at a time. On the normal screen, use the wheel, **Shift+PageUp** or **Shift+PageDown**. **Shift+Home** jumps to the oldest retained row and **Shift+End** returns to live output. Typing also returns to live output. **Ctrl+Shift+Up** and **Ctrl+Shift+Down** jump to the previous and next prompt. New Bash and Zsh tabs [mark their prompts](../startup.md#marks-of-prompts-and-commands). These two keys are not in Keyboard shortcuts and cannot be changed. Full-screen alternate-screen programs receive the scrolling keys themselves.

Click the magnifying glass or press **Ctrl+Shift+F** or **Ctrl+Alt+P** to search. Search opens in its own window, one for each main window. Move it aside to keep the terminals in view. Minimizing the main window leaves it open. Hover over the magnifying glass to choose a section directly. In the search window, **Ctrl+Tab** cycles through **Terminal**, [File](workspace.md#search-a-project), [AI conversations](../agents.md#search-saved-conversations), **Commands** and **Help**. Text that you type to find stays when you switch between the first three. The **×** in a field clears it, and **Ctrl+Z** brings the text back.

Enter some text from terminal output, a tab title or a PTY number. **Ctrl+Shift+F** starts with the current terminal. [Check more sessions](#choose-sessions) to search them together. While **Terminal** is open, the terminals highlight every match on their screens and the selected one stands out.

1. Press **Ctrl+Shift+F** in Terminal and type a literal query. While the search window is open, press it in another terminal to search that one with the same query. Sessions that are already checked stay checked.
2. Upper and lower case match each other. Toggle **Match case** with **Alt+C** and **Regex** with **Alt+R**. For example, try `error|warning` with Regex on.
3. Use **↑** or **↓** to select a line. Each logical line appears once, with all visible matches highlighted. **F3** and **Shift+F3** step through individual matches, including repeated text on the same line. **Enter**, **F3**, **Shift+F3** and a click bring the terminal forward and scroll it to the physical row where the match starts, even on a soft-wrapped line. The search window stays open.
4. **Copy line** or **Ctrl+C** copies the entire line. While text in the search field is selected and you have not moved to a match, **Ctrl+C** copies that text. **Ctrl+Shift+C** always copies the line. A watcher can search and copy but not scroll. **Esc** closes the window, removes the highlights and returns to the terminal.
5. Results stay still as output arrives. If the screen has changed or a jump is refused, use **F5** for a fresh snapshot with the same query and options.

Terminal search reads each selected screen and its retained history. The service keeps up to 4,000 history rows and limits each snapshot to 4 MiB. Overwritten TUI frames and external log files fall outside the search. In Chat, **Ctrl+Shift+F** searches [the current conversation](../agents.md#long-conversations-and-search), your messages and the replies. To search the underlying grid while in Chat, press **Ctrl+Alt+P**.

To discard earlier rows, return to **Terminal**, press **Ctrl+Shift+P**, search for **Clear scrollback** and press **Enter**. This immediately removes the session’s retained rows for all viewers and returns the viewport to the live screen. The current screen, shell command history, Chat events and any copies already made in Search or the clipboard stay intact. The action sends no keystrokes to the running program. You need control of the session and the normal screen. You can bind `terminal.clear_scrollback` in Keyboard shortcuts.

### What Search remembers

Each section opens with the text, options and folder that you used there last, also after a restart. The old text is selected, so typing replaces it. **Commands** always starts empty. **Terminal** remembers whether you searched the current terminal or **All** sessions, but no other selection. If a session that **File** or **AI conversations** followed has ended, they follow the active terminal instead.

Some searches bring their own scope, such as **Ctrl+Shift+F**, **Related conversations** and `gladterm search window` with a query. They leave the remembered one alone until you change something. To forget everything, press **Reset** (**Alt+R**) in **Settings → Search**.

If **File** or **AI conversations** finds nothing while filters are on, it names them. Choose **Clear filters** or press **Alt+F**.

Search keeps this in the unencrypted file `~/.local/state/gladterm/search.json`, which only your account can read. Texts over 4 KiB are not kept.

### Choose sessions

Click the button below the query, or press **Alt+Down**, to list every session in this window and the other sessions on the same services. The active terminal carries the note **(Current)** and is the only one checked at first, unless **Ctrl+Alt+P** opens Search after you last searched **All**. Each check applies at once, and the button shows the name, the number of sessions or **All**.

- **All** at the top is filled while every session is checked. Click it, or press **Alt+A**, to check all of them or none.
- In the open list, move with **↑** and **↓**, toggle with **Space** and close with **Esc**.
- Checks belong to sessions. Switching tabs moves only the **(Current)** note.
- With **All**, the results also include the titles of tool panes, and sessions that start later are checked too.

When several sessions are checked, each result names its source. Press **Enter** on a tab or pane to focus it. Sessions of other windows and detached sessions can be searched and copied from, but not scrolled. Search never attaches a session or takes control. If some sessions are unavailable, hover over the count for details. Use **F5** to retry or refresh changed output.

Terminal search reads the original grid and retained output. Text hidden by a Chat display hook may still appear in it.

## Show pictures

Programs can show pictures between the text of a terminal. This needs no setting.

- **SIXEL** works with programs such as `img2sixel`, `chafa` and `gnuplot`. A picture belongs to its rows. It scrolls with them, and later text replaces what it covers. A narrower window cuts it at the edge.
- **Kitty graphics** work with direct transfers in RGB, RGBA and PNG. Pictures can have several frames. Only pictures you can see move, and none does if the system asks for reduced motion.
- **Unicode placeholders** let Kitty pictures work inside tmux. Allow them with `set -g allow-passthrough on` in tmux.
- **iTerm2** inline pictures work as PNG, also those of the current `imgcat`.

### Pictures in Claude Code

In [fullscreen rendering](https://code.claude.com/docs/en/fullscreen), Claude Code 2.1.346 and later shows small pictures for images that you paste or that it reads. Click one to enlarge it. Claude Code turns this on by itself only in terminals that it knows by name. GladTerm therefore sets two [documented variables](https://code.claude.com/docs/en/env-vars) for Claude Code and no other program, unless you have set them: `CLAUDE_CODE_IMAGE_THUMBNAILS=1` and `CLAUDE_CODE_FORCE_TERMINAL_IMAGES=1`. The second one also shows the pictures of Claude Code mods.

- **Turn it off** with `export CLAUDE_CODE_IMAGE_THUMBNAILS=0` in your shell settings, or with `"env": {"CLAUDE_CODE_IMAGE_THUMBNAILS": "0"}` in the settings of Claude Code.
- **Where it works.** For Claude Code from the **+** menu, `gladterm claude` and `claude` in a default Bash or Zsh tab, on Linux and macOS. After `command claude`, with your own alias or function named `claude` or in another shell, set both variables yourself.
- **tmux and screen.** GladTerm sets nothing there, because Claude Code would show empty boxes while tmux does not pass pictures on. With `allow-passthrough` on, you can set both variables inside tmux. If Claude Code itself starts tmux or another terminal, that one inherits them. Unset `CLAUDE_CODE_FORCE_TERMINAL_IMAGES` there if you see empty boxes.
- **SSH.** A `claude` that you start in an SSH session does not get the variables. Set them on that computer, but only for sessions from a terminal that shows pictures. In [tabs of a GladTerm host](../remote.md#full-desktop-tabs-over-ssh), start Claude Code with `gladterm claude`. It sets them there.

### Limits

Pictures stay when you close the window and open the session again. They disappear with their rows from the scrollback. If you change the width while a full-screen program such as Vim runs, the pictures and prompt marks from before it are gone when it ends. Copying text next to a picture leaves the picture out.

Right-click a picture to use it outside the program. These entries stand above the usual ones of the menu:

- **Open in Editor** shows it in GladTerm's own picture viewer, and **Open with default app** in the one of your system.
- **Copy image** copies the picture itself. **Copy path** copies the full path of a file with it, which you can paste into any program.
- **Save image as…** asks for a place and then shows the same links as after a screenshot.

If a program uses the mouse, such as Claude Code, hold **Shift** while you right-click. Do the same if **Right-click to copy or paste** is on in Settings. You always get the whole picture in its own size with its transparency, even if the terminal shows it smaller or cuts it. An animation gives the frame that it showed when you clicked. You get the picture you clicked even if it scrolls away or the program replaces it while the menu is open. This also works for a session on a remote host. The file is then on this computer.

A program sends only the pixels, so GladTerm does not know the original file. **Open in Editor**, **Open with default app** and **Copy path** write a PNG file such as `terminal-picture-2027-01-01-124705-0123456789abcdef.png`, which only you can read. The same picture uses the same file again. The files are in `~/.cache/gladterm/terminal-pictures` on Linux, `~/Library/Caches/gladterm/terminal-pictures` on macOS and `%LOCALAPPDATA%\gladterm\terminal-pictures` on Windows. They stay after you close the window, for 30 days after the last use. If they need more than 256 MB together, the oldest go earlier, but none that you used in the last week. GladTerm cleans up when you use the next picture. A picture that you changed, or saved there under another name, stays. Use **Save image as…** for one you want to keep.

Each terminal keeps up to 64 pictures with 8 million pixels and 6 MiB in total. All frames of an animation count. The oldest pictures go first. A larger picture is not shown. All animations of a terminal together can paint about 33 million pixels. A program that needs more gets an error and can send the picture again. Programs cannot make GladTerm read a picture from a file or shared memory.

## Input methods

Finish choosing a candidate or cancel composition before changing panes, switching views or sending a draft. If a yellow prompt appears, read the footer. A pending view switch may ask for plain **Esc** to confirm or **F6** to cancel. The input method may consume the first Esc. In a live terminal, Esc goes to the running program.

On X11, Fcitx5 can report when the input method is inactive. Hidden candidates or unavailable status may require an extra confirmation. On Wayland, a slow input method can also delay switching. If paste opens a review, inspect the target and text before clicking **Paste once**. With the keyboard, **Enter** cancels until you select **Paste once** with **→** or **Tab**. Resume typing as indicated in the footer.

## Chat

Run `claude`, `codex` or `opencode` in a fresh default Bash or Zsh tab, then press **F6** to switch to Chat. The switch in the title bar always shows two views of the same conversation. **Ctrl+Z** does not suspend Codex or OpenCode in such a tab, because no shell could continue them.

Your messages and the replies show Markdown formatted. Only a message with Markdown has the Markdown button beside **Copy** and **Quote**. It shows the source, and a second click shows the formatted text again. **Copy** always copies the source. The buttons appear when the pointer is over the message. On a touchscreen, the first tap on their place shows them and the second one uses them. [Chat mode](../theme.md#chat-mode) in Settings can show them always and change the bubbles.

**Disable Chat mode** on the same page keeps agents in their terminal. An open Chat goes back to its terminal and keeps its draft. It first waits until the agent reports a message that is on its way, for at most 15 seconds, and until you finish composing text with an input method. Nothing new can be sent meanwhile. If no report comes, or if you press **F6** earlier, the sent text stays as a draft. Look in the terminal before you send it again. **F6** and the commands that open Chat only say that Chat is disabled, and no Chat reads a conversation. The adapter of OpenCode still reads its session, because the status of the agent comes from there. A conversation over ACP has no terminal and stays in Chat. Turn the setting off again and press **F6** to continue.

[OpenCode](../agents.md#opencode-in-chat) needs version 2. On Linux this also works for Antigravity (`agy`). Chat shows each of its answers when it is complete, and edits without a diff. See [Antigravity in its terminal](../agents.md#antigravity-in-its-terminal).

Another recognized ACP program has no such switch, because GladTerm cannot show its conversation in Chat. To start another conversation with the same agent, right-click its tab and choose **New ACP conversation**, or find it in the command palette. It opens in a new tab in the same folder. Your program keeps running in its own tab.

A conversation over ACP has a **Connection log** in the same menu and in the command palette. **F6** switches between Chat and the log. **Return to Chat** in the title bar also closes the log.

In a local Claude Code chat, expand a group of tool calls and click **Edit**, **MultiEdit** or **Write** to see the recorded changes, then click again to hide them. If Chat cannot find the transcript in the expected project folder, it uses another Claude Code project folder only when exactly one file matches the full session ID.

Type `/` at the start of the Chat draft and keep typing to filter by name. Click a suggestion or choose it with the arrow keys and **Tab** or **Enter**. This inserts the text for review. **Esc** closes the list.

- Claude Code shows common commands, skills from `.claude/skills/NAME/SKILL.md` and Markdown commands from `.claude/commands`, both from your home folder and from the project up to the root of its repository. For example, `commands/tools/check.md` appears as `/tools:check`. An absolute `CLAUDE_CONFIG_DIR` replaces `~/.claude`.
- For Codex, type `$` to list skills from `.agents/skills` in the project and your home folder, and from `$CODEX_HOME/skills` (normally `~/.codex/skills`).

Chat looks on the computer where the session runs when you open the list, and reuses the result for ten seconds. It reads the start of each file, uses only the header and leaves out skills that you cannot call yourself. Skills of plugins are not in the list. **Terminal suggestions** shows the list of the program itself.

Click **Tasks** above the message box to see the full Claude Code or Codex checklist while work remains.

When you scroll up or switch tabs, **New messages** marks the first arrival and **Latest** shows the count. In Chat, press **Alt+Shift+Page Up** or **Alt+Shift+Page Down** (Option instead of Alt on macOS) to jump to your previous or next message.

In Chat, **Enter** sends when enabled and **Shift+Enter** adds a line. You can also write to Codex while it works. Chat shows the message as **Queued** for as long as Codex lists it. With Claude Code, Codex and Antigravity, **Esc** twice [stops the turn and **Shift+Tab** changes the mode](../agents.md#stop-a-turn-or-change-the-mode-in-chat). See [agent setup](../agents.md) and [extensions](../extensions/README.md).
