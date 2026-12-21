# Terminal and keyboard

[Guide](README.md) · [All desktop actions](../actions.md) · [Tabs and panes](workspace.md)

A shell starts in **Terminal**. When GladTerm offers a second view, the title bar shows **Chat** on the left and **Terminal** on the right. Select **Terminal** to work directly with the program.

In the native window with the default engine, programs can request a steady or blinking block, underline or vertical bar cursor with DECSCUSR. They can also switch blinking on or off with private mode 12. **Always blink** in Terminal settings overrides a program's request for a steady cursor. Unfocused panes show an outline.

The grid draws single, double, wavy, dotted and dashed underlines for programs that use them to distinguish diagnostics. A syllable or emoji can occupy more than one cell. When the cells share the same style, the grid keeps the grapheme together for rendering, selection and the block cursor, while preserving the program's column positions.

The default engine keeps scrollback in memory and discards the oldest rows as the limit is reached. The shell maintains its own command history separately.

## Find a command

Click the GladTerm logo at the top left to open **Settings**. Select **Hosts** to connect to another computer. Drag the empty part of the title bar to move the window. Double-click that area to toggle maximization. The buttons at the right minimize, maximize or restore, and close the window. Choose **Toggle fullscreen** from the command palette for full screen.

Click **+** to start a shell. Hover over **+** for programs or **New pane** for tools to [choose a tab, split or window](workspace.md#launch-a-tab-or-split). Hover over the magnifying glass and choose **Commands** to open the command palette. Panels float over the dimmed panes and handle keyboard and mouse input while the programs keep running. Click **×** in a panel’s upper-right corner to dismiss it.

- **Ctrl+Shift+P** opens the command palette. Search by title, action ID or displayed shortcut. Try `pane.balance` in a split tab, select the row and press **Enter**.
- **Ctrl+Alt+K** opens the [shortcut editor](configuration.md#keyboard-shortcuts).
- **Ctrl+Alt+H** opens Help. This guide lists Linux defaults. A desktop environment can intercept a shortcut before GladTerm sees it.

## Select, copy and paste

Drag from one edge of a character to the other to select just that character. Selection snaps to the nearest cell boundary and keeps wide characters intact. Double-click a word or triple-click a visible logical line, including soft wraps. To select across screens, click the start, scroll to the other end and **Shift+click**. You can also keep the left button down and roll the wheel while dragging. Release to finish. A new click starts a new selection. Resizing, changes to selected rows or losing retained history can invalidate the selection. Hold **Shift** to select or right-click when a terminal application has captured the mouse.

**Settings → Terminal** has two independent options, both off by default. **Ctrl+V to paste** uses the same clipboard checks as **Ctrl+Shift+V**. **Ctrl+C to copy when text is selected** copies a selection and otherwise sends Ctrl+C to the program. Clear the selection before interrupting a running command. Leave Ctrl+V off if you use it for literal input in a shell or block selection in Vim.

Programs that capture the mouse can receive vertical and horizontal wheel events. The default engine supports legacy cell coordinates and the [xterm extended coordinate formats](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html#h3-Extended-coordinates) UTF-8 (1005) and SGR (1006). A program using SGR receives a separate release for each button you press. Hold **Shift** and scroll to read local history instead.

| In the terminal grid | Action |
|---|---|
| Ctrl+Shift+C or Ctrl+Insert | Copy the selection. Plain Ctrl+C goes to the program by default. |
| Ctrl+Shift+V | Paste the clipboard |
| Shift+Insert or middle-click | Paste the Linux primary selection. A program using the mouse may receive the click itself. |
| Right-click | Open the terminal menu by default. With **Settings → Terminal → Right-click to copy or paste** enabled, copy and clear the selection, or paste if nothing is selected. |
| Shift+right-click | Open the terminal menu even when the program captures the mouse. |
| Ctrl+click a source location | Open `src/main.rs:12:4` or `/path/file#L12` in Editor. Relative paths use the local foreground process's working directory at click time. Remote connections, explicit sockets and programs capturing the mouse keep their own behavior. |
| Ctrl+= or Ctrl++ / Ctrl+- / Ctrl+0 | Enlarge, shrink or reset the grid font in this pane |

Releasing a drag also writes the selection to Linux PRIMARY. Other applications can read it. Both paste paths reject control characters. Newlines and tabs require the program to enable bracketed paste. If blocked, remove any trailing newline or paste one line at a time. GladTerm adds no Enter. An interactive program can still act on a single character.

## Save a terminal screenshot

Right-click inside the terminal. Use **Shift+right-click** if the program captures the mouse or you enabled right-click paste.

- **Save visible screen as PNG** captures the rows you can see, even when you have scrolled up.
- **Save all scrollback as PNG** includes the oldest retained row through the live screen, up to 4,000 history rows plus the screen. If output changes during export, wait for the command to finish and try again. A full-screen program using the alternate screen has its own grid without the shell's history.

The file is saved locally in **Pictures → GladTerm**. The status bar shows the path. Only the terminal grid is included. Tabs, other panes, selection and the blinking cursor stay out of the picture. Review the image for private data before sharing it.

Scrollback export needs the default Alacritty backend and a session service with screenshot support. After upgrading, let your sessions finish before running `gladterm stop` and reopening GladTerm. You can save the visible screen while the old service is running.

## Scroll and find

Bind `scroll.line_up` and `scroll.line_down` in Keyboard shortcuts to move one row at a time. On the normal screen, use the wheel, **Shift+PageUp** or **Shift+PageDown**. **Shift+Home** jumps to the oldest retained row and **Shift+End** returns to live output. Typing also returns to live output. Full-screen alternate-screen programs receive the scrolling keys themselves.

Click the magnifying glass or press **Ctrl+Alt+P** to open **Terminal** with **All** selected. Hover over the magnifying glass to choose a section directly. Inside the search panel, **Ctrl+Tab** cycles through **Terminal**, [File](workspace.md#search-a-project), [AI conversations](../agents.md#search-saved-claude-code-and-codex-messages), **Commands** and **Help**.

Enter a tab title, PTY number or text from terminal output. **All** combines tab and pane matches with matches on the screens and in the retained history of this window’s terminals. Press **Enter** on a tab or pane to focus it. Output results arrive as each terminal responds.

1. Press **Ctrl+Shift+F** in Terminal to start with **Current**. [Choose terminals](quick-select.md#choose-terminals) with **Alt+1** for the current terminal, **Alt+2** for all terminals in this window, **Alt+3** for selected terminals or **Alt+4** for sessions on the current daemon, including other windows and detached sessions.
2. Start with a literal, case-sensitive query. Toggle **Match case** with **Alt+C** and **Regex** with **Alt+R**. For example, try `error|warning` with Regex on and Match case off.
3. Use **↑** or **↓** to select a line. Each logical line appears once, with all visible matches highlighted. **F3** and **Shift+F3** step through individual matches, including repeated text on the same line. **Enter** jumps to the physical row where the selected match starts, even on a soft-wrapped line.
4. **Ctrl+Shift+C** copies the entire line. **Enter** jumps to the matching pane and line if you control that session. A watcher can search and copy. **Esc** closes Search.
5. Results stay still as output arrives. If the screen has changed or a jump is refused, use **F5** for a fresh snapshot with the same query and options.

Terminal search reads each selected screen and its retained history. The default Alacritty backend keeps up to 4,000 history rows and limits each snapshot to 4 MiB. Overwritten TUI frames and external log files fall outside the search. The experimental Ghostty backend lacks this search. In Chat, **Ctrl+Shift+F** searches [recent replies](../agents.md#long-conversations-and-search) after display hooks run. To search the underlying grid while in Chat, press **Ctrl+Alt+P** and choose **Current**.

To discard earlier rows, return to **Terminal**, press **Ctrl+Shift+P**, search for **Clear scrollback** and press **Enter**. This immediately removes the session’s retained rows for all viewers and returns the viewport to the live screen. The current screen, shell command history, Chat events and any copies already made in Search or the clipboard stay intact. The action sends no keystrokes to the running program. You need control of the session and the normal screen. You can bind `terminal.clear_scrollback` in Keyboard shortcuts.

For a single URL, path or commit ID, press **Alt+Q** in the **Terminal** search panel or choose [Quick Select](quick-select.md) in the command palette. **Enter** copies just the highlighted item.

## Input methods

Finish choosing a candidate or cancel composition before changing panes, switching views or sending a draft. If a yellow prompt appears, read the footer. A pending view switch may ask for plain **Esc** to confirm or **F6** to cancel. The input method may consume the first Esc. In a live terminal, Esc goes to the running program.

On X11, Fcitx5 can report when the input method is inactive. Hidden candidates or unavailable status may require an extra confirmation. On Wayland, a slow input method can also delay switching. If paste opens a review, inspect the target and text before clicking **Paste once**. Resume typing as indicated in the footer.

## Chat

Run `claude` or `codex` in a fresh default Bash or Zsh tab, then press **F6** to switch to Chat. For a recognized ACP program such as OpenCode, **Chat** opens a separate conversation in a new tab. Your original terminal stays open.

In Chat, **Enter** sends when enabled and **Shift+Enter** adds a line. See [agent setup](../agents.md) and [extensions](../extensions/README.md).
